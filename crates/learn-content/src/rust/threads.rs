//! The threads lesson: threads, locks and channels.
//!
//! Its figures are models of threads and start none: two threads racing
//! on a counter, two threads and two locks, a bounded channel between a
//! producer and a consumer, and a pool of workers sharing one lock. In
//! the first two the reader is the scheduler and chooses which thread
//! takes its next step.

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![threads()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "thr-race" => Box::new(Race::new(spec)),
        "thr-deadlock" => Box::new(Deadlock::new(spec)),
        "thr-channel" => Box::new(Pipe::new(spec)),
        "thr-pool" => Box::new(Pool::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn threads() -> Lesson {
    Lesson::new("rust", "threads", "Threads, locks and channels", 18)
        .summary("Start threads and share data between them with locks and channels, predict what a race or a deadlock does, and estimate what a thread, a lock and a full buffer cost.")
        .text(
            r#"A process has one address space. A **thread** is one more flow of control inside it: its own stack and its own registers, but the same heap, the same globals and the same open files. On Linux a thread is a task made by `clone` that shares its parent's memory (the processes lesson). Two threads can therefore work on the same `Vec` with no copy and no pipe between them. That sharing is the point of threads, and the source of every bug in this lesson.

```rust
use std::thread;

fn main() {
    let names = vec![String::from("ada"), String::from("grace")];
    let handle = thread::spawn(move || {
        // `names` now lives in this closure, on the new thread.
        names.len()
    });
    let count = handle.join().unwrap();
    println!("{count} names");
}
```

`thread::spawn` starts the closure on a new thread and returns at once with a `JoinHandle`. `join` waits for the thread and hands back what the closure returned, or an `Err` if it panicked (the errors lesson). A handle dropped without `join` leaves the thread running by itself, and when `main` returns the process exits and cuts off whatever threads are left.

Take the `move` away and the compiler stops you:

```
error[E0373]: closure may outlive the current function, but it borrows `names`, which is owned by the current function
help: to force the closure to take ownership of `names` (and any other referenced variables), use the `move` keyword
```

`spawn` demands a closure that is `'static`: one holding no borrow of anything that could be freed while the thread still runs. Nothing in the types says when the new thread ends, and it may well outlive the function that started it. With `move` the closure owns `names`: the 24-byte header moves into the closure, the closure moves to the new thread, and the heap bytes stay where they are."#,
        )
        .choice(
            "static",
            r"This function joins its thread before it returns, and still it does not compile. Why?

```rust
fn count(lines: &[String]) -> usize {
    let handle = thread::spawn(move || lines.len());
    handle.join().unwrap()
}
```",
            &[
                "A `&[String]` may not be sent to another thread.",
                "`move` moved the reference, and a reference is still a borrow: the closure is not `'static`, and the type of `spawn` knows nothing about the `join` that follows.",
                "The new thread could change the strings while the caller reads them.",
                "`lines.len()` runs on another thread, so its result cannot come back through `join`.",
            ],
            1,
            "`move` moves what the closure captures, and here that is a reference: the closure now owns a borrow of the caller's slice, which is not `'static`. The compiler says so as `E0521: borrowed data escapes outside of function`, pointing at the argument: `argument requires that '1 must outlive 'static`. You can see that the join comes before the return; the signature of `spawn` cannot. Sending the reference would be fine in itself: `&[String]` is `Send`, and a shared reference lets nobody change the strings. What is missing is a way to promise that the thread ends in time, and that is the next tool.",
        )
        .hint("What exactly does the closure capture, and for how long is that thing valid?")
        .text(
            r#"When threads only need to *borrow*, and finish before the function returns, say so with `thread::scope`:

```rust
let data = vec![3.0_f32, 1.0, 4.0, 1.0, 5.0, 9.0, 2.0, 6.0];
let (left, right) = data.split_at(data.len() / 2);
let (a, b) = thread::scope(|s| {
    let a = s.spawn(|| left.iter().sum::<f32>());
    let b = s.spawn(|| right.iter().sum::<f32>());
    (a.join().unwrap(), b.join().unwrap())
});
println!("{a} + {b} = {}", a + b); // 9 + 22 = 31
```

`scope` joins every thread spawned inside it before it returns, so the borrows of `data` end in time and no `'static` is needed.

What may cross to another thread at all is decided by two marker traits, which the compiler works out for your types from their fields:

- **`Send`**: a value of this type may be *moved* to another thread.
- **`Sync`**: a value of this type may be *shared* between threads. Exactly: `T` is `Sync` when `&T` is `Send`.

Nearly everything is both: numbers, `String`, `Vec<T>`, your structs built from them. The exceptions are types whose safety depends on staying in one thread. `Rc<T>` keeps its count in a plain integer, and two threads cloning it at once could lose a count (you are about to see how), so it is neither `Send` nor `Sync`:

```
error[E0277]: `Rc<Vec<i32>>` cannot be sent between threads safely
  = help: within `{closure@rc.rs:7:32: 7:39}`, the trait `Send` is not implemented for `Rc<Vec<i32>>`
```

`RefCell<T>` tracks its borrows in a plain flag. It may move to another thread, but two threads may not hold a `&RefCell` at once: it is `Send` and not `Sync`. Put one in an `Arc`, the atomically counted `Rc`, and hand a clone to a thread:

```
error[E0277]: `RefCell<i32>` cannot be shared between threads safely
  = help: the trait `Sync` is not implemented for `RefCell<i32>`
  = note: required for `Arc<RefCell<i32>>` to implement `Send`
```

`spawn` requires its closure to be `Send`, so these errors appear at the `spawn` call. This is all that fearless concurrency means: the rules for sharing are in the types, and breaking one is a compile error instead of a crash once a month."#,
        )
        .multi(
            "sendsync",
            "Which of these values may be captured by a `move` closure given to `thread::spawn`? Tick every one that compiles.",
            &[
                "`Vec<String>`",
                "`Rc<Vec<u8>>`",
                "`Arc<Vec<u8>>`",
                "`Arc<RefCell<u32>>`",
                "`Arc<Mutex<u32>>`",
                "`&'static str`",
            ],
            &[0, 2, 4, 5],
            "A `Vec<String>` owns plain data: `Send`. `Arc<T>` is `Send` when `T` is both `Send` and `Sync`, because every clone of the `Arc` reaches the same `T` by reference: `Vec<u8>` and `Mutex<u32>` qualify, `RefCell<u32>` does not, since it is not `Sync`. The `Mutex` is what makes shared *mutable* data `Sync`: it lets one thread in at a time. `Rc` is refused whatever it holds, because the count itself is unprotected. A `&'static str` is a shared reference to bytes that live for the whole run, and `str` is `Sync`, so the reference is `Send`.",
        )
        .hint("Ask of each: could two threads end up changing the same bytes, or the same count, with nothing in between?")
        .text(
            "Why is sharing dangerous? Take the smallest shared state there is, a counter, and the statement `counter += 1`. It looks like one step. For the processor it is three: **load** the value from memory into a register, **add** one in the register, **store** the register back to memory.

A thread can stop between any two of them, because the kernel's scheduler takes its core away, or simply because the other thread runs at the same moment on another core. Each thread has its own registers. Only the memory is shared.

A **data race** is two threads touching the same memory at the same time, at least one of them writing, with nothing to put them in order. In C and C++ it is undefined behaviour: the compiler may assume it never happens, and a lost count is the mildest result.

The figure is such a program slowed down, and you are the scheduler: you choose which thread takes its next step. It also has the two cures, a mutex and an atomic, which are explained right after it.",
        )
        .figure(
            fig("thr-race"),
            "Two threads each run `counter += 1` once. Press a thread's marked line, or its button, to run that step. Run thread A to its end and then thread B: the counter reaches 2. Then start again and look for an order that gives something else. Safe Rust refuses to compile this unsynchronised program; the figure shows what it is protecting you from.",
        )
        .goal(
            "lost",
            "With no synchronisation, make the two increments leave the counter at 1.",
            fig("thr-race"),
            "sync=none&done=1&value=1",
            "Both threads must load before either stores. Each then holds 0 in its register, adds one, and stores 1: the second store overwrites the first with the same value, and one increment is gone. This is a **lost update**. Count the orders: of the 20 ways to interleave two threads of three steps, only 2 give the right answer (one thread wholly before the other). On real hardware the window is a few nanoseconds wide, so the program is right almost every time, passes its tests, and loses counts under load. Now pick Mutex and try again: a thread that arrives while the other holds the lock waits, so load, add and store can no longer interleave. With Atomic there is nothing to interleave.",
        )
        .hint("Let thread A load, and then let thread B load before A has stored.")
        .number(
            "smallest",
            "Now each thread runs `counter += 1` **twice**, with no synchronisation: four increments in all. What is the smallest value the counter can end with?",
            2.0,
            "",
            "2, not 3. A loads 0. B then runs its whole first increment (the counter is 1) and A stores its stale 1 over it. Now B loads 1 for its second increment and stops. A runs its whole second increment: the counter is 2. Last, B adds one to the 1 it loaded long ago and stores 2. Each thread wiped out one increment of the other, so four increments left 2. The possible results are 2, 3 and 4, and 1 is out of reach: the last store of all is some thread's second, and that thread loaded for it after its own first store, when the counter was already at least 1, since no store ever writes 0. With n increments each the smallest is still 2, which is why a racy counter can be wrong by almost everything, not by one or two.",
        )
        .with(fig("thr-race").set("rounds", 2))
        .hint("A thread can load early and store late, undoing everything the other did in between. Try to make both threads do that once.")
        .text(
            r#"Safe Rust will not let you write that program. Two threads that both change `counter` need two `&mut` to it at once, and the borrow rule from the ownership lesson forbids exactly that:

```rust
let mut counter = 0;
thread::scope(|s| {
    s.spawn(|| counter += 1);
    s.spawn(|| counter += 1);
});
```

```
error[E0499]: cannot borrow `counter` as mutable more than once at a time
```

To share and change, the data goes *inside* a lock:

```rust
use std::sync::{Arc, Mutex};
use std::thread;

fn main() {
    let counter = Arc::new(Mutex::new(0_u64));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let counter = Arc::clone(&counter);
        handles.push(thread::spawn(move || {
            for _ in 0..1000 {
                let mut guard = counter.lock().unwrap();
                *guard += 1;
            } // the guard is dropped here: unlocked
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    println!("{}", *counter.lock().unwrap()); // 8000, every time
}
```

Three things differ from a lock in C or in Python's `threading`:

- **The lock owns the data.** A `Mutex<u64>` contains the `u64`, and the only way to the number is through `lock()`. You cannot forget to take the lock.
- **`lock()` returns a guard.** The `MutexGuard` gives you the data as a `&mut`, and its `Drop` unlocks. You cannot forget to unlock, not on an early return and not on a panic.
- **`Arc` shares the owner.** Each thread holds its own `Arc`, a pointer to the one `Mutex` with an atomic count; the last to be dropped frees it.

The stretch of code that runs while the guard is alive is the **critical section**. Keep it short: every other thread that wants the lock waits for as long as it lasts.

If a thread panics while it holds the guard, the data may be half changed. The `Mutex` is then **poisoned**: every later `lock()` returns `Err`, and the `.unwrap()` you see after `lock()` everywhere passes the panic on to the next thread. When you know how to repair the data, `err.into_inner()` still gives you the guard."#,
        )
        .text(
            r"Two relatives of `Mutex`:

- **`RwLock<T>`** lets in any number of readers *or* one writer: the borrow rule itself, checked at run time across threads. It pays when reads are many and long. For a short critical section a `Mutex` is as fast and simpler.
- **`Condvar`** lets a thread sleep until another says that something has changed. `condvar.wait(guard)` unlocks the mutex and goes to sleep as one step, and returns holding the lock again; the other thread changes the data and calls `notify_one()`. Wait in a loop that checks the condition again, or use `wait_while`, which is that loop: a thread can be woken with nothing changed. A queue of jobs behind a `Mutex`, with a `Condvar` to sleep on while it is empty, is how the thread pool of this course's build waits for work.

What the compiler rules out is the data race. Two other bugs remain yours.

A **race condition**: every access is locked and the result still depends on timing.

```rust
if *balance.lock().unwrap() >= 10 {
    *balance.lock().unwrap() -= 10;
}
```

This locks twice, and between the check and the change another thread can spend the money. The check and the change belong under one guard.

A **deadlock**: threads wait for each other in a circle, for ever. There is no error and no CPU use; the program just stops answering.

The classic one: a transfer locks the account it takes from, then the account it pays into. Thread 1 moves money from `a` to `b` while thread 2 moves money from `b` to `a`.",
        )
        .figure(
            fig("thr-deadlock"),
            "You are the scheduler again. Each thread locks two accounts, moves the money and drops its guards, the second one first. The arrows in the middle show which thread holds which lock and which waits for which. Run thread 1 to its end and then thread 2: nothing goes wrong.",
        )
        .goal(
            "deadlock",
            "Bring the two threads to a deadlock.",
            fig("thr-deadlock"),
            "deadlock=1",
            "Thread 1 holds `a` and waits for `b`; thread 2 holds `b` and waits for `a`. Follow the arrows: they close a circle, and neither thread can take the step that would let the other go on. Notice how narrow the window is. It takes thread 2 locking `b` in the instant between thread 1's two `lock()` calls, so a program like this passes every test and stops one night under load. And notice what Rust did not do: every access to both accounts was properly locked, so there is no data race and nothing for the compiler to refuse.",
        )
        .hint("Each thread must take its first lock before either takes its second.")
        .goal(
            "ordered",
            "Make the deadlock impossible. Change what thread 2 does, then run both threads to the end, and make one of them wait for a lock on the way.",
            fig("thr-deadlock"),
            "done=1&order=same&waited=1",
            "This is **lock ordering**: every thread takes the locks it needs in one agreed order, here `a` before `b` whatever the direction of the transfer. A thread that holds `b` then already holds `a`, so nobody holding `b` can be waiting for `a`, and the circle cannot close. The thread that came second waited, but waiting ends; a deadlock does not. In real code the order is a rule you write down: by account number, by address, or by a rank given to each lock. The other habits that keep you out of deadlocks: hold one lock at a time where you can, keep critical sections short, and never call code you do not know, such as a callback, while holding a lock.",
        )
        .hint("Pick the same order for thread 2. Then let thread 1 take `a` and try thread 2 before thread 1 has finished.")
        .text(
            r#"The other way to stay out of trouble is not to share at all: give each thread its own data, and let threads hand values to each other. A **channel** is a queue with a sending end and a receiving end.

```rust
use std::sync::mpsc;
use std::thread;

fn main() {
    let (tx, rx) = mpsc::channel::<String>();
    let mut workers = Vec::new();
    for id in 0..3 {
        let tx = tx.clone();
        workers.push(thread::spawn(move || {
            let line = format!("worker {id} is done");
            tx.send(line).unwrap();
            // `line` has moved into the channel: using it here does not compile.
        }));
    }
    drop(tx); // our own sender: while it lives, the loop below never ends
    for line in rx {
        println!("{line}");
    }
    for worker in workers {
        worker.join().unwrap();
    }
}
```

`mpsc` stands for multiple producers, single consumer: `tx` can be cloned, `rx` cannot. `send` **moves** the value. What crosses is the `String`'s 24-byte header, and the sender can no longer touch the text (`E0382: borrow of moved value`), so the two threads never share the heap bytes. The loop over `rx` ends when every sender has been dropped.

`mpsc::channel()` has no bound: `send` never waits, and when producers are faster than the consumer the queue grows until memory runs out. `mpsc::sync_channel(n)` holds at most `n` items, and `send` **blocks** while it is full. That is **backpressure**: a slow consumer slows its producers down instead of being buried by them. With `sync_channel(2)` and a consumer that needs 100 ms an item, a producer's first three sends return at once (two fill the buffer, one is already in the consumer's hands), and each later one returns about 100 ms after the one before.

You have met this before: a pipe in the shell is a bounded channel of bytes, and in `producer | consumer` the kernel puts the writer to sleep when the pipe's buffer is full. PyTorch's `DataLoader` works the same way: its workers load at most `prefetch_factor` batches each ahead of the training loop, and then wait."#,
        )
        .figure(
            fig("thr-channel"),
            "A producer sends a burst of items every 12 ticks, one a tick, and the consumer needs 3 ticks for each. Play it and watch the buffer fill and drain. Then make the burst larger than the consumer can keep up with, and see what a bigger buffer changes. Moving a slider starts again.",
        )
        .goal(
            "steady",
            "The producer sends 4 items every 12 ticks and the consumer handles one every 3 ticks: the same rate on average. Find the smallest capacity with which the sender is never blocked during the 48 ticks, and play it to the end.",
            fig("thr-channel").set("cap", 1),
            "done=1&burst=4&blocked=0&cap=3",
            "Capacity 3. The burst arrives at one item a tick while the consumer removes one every three ticks, so the queue grows during the burst and drains during the pause. Its highest point is 3, and a buffer of 3 never refuses a send. With less, the sender blocks during each burst, its next burst starts late, and the consumer then sits idle waiting for it: both sides lose time though their average rates match. That is what a buffer is for: it absorbs **bursts**. It does nothing for a difference in average rate. Set the burst to 6 and the producer offers 0.5 items a tick against the consumer's 0.33: every buffer fills, the largest on the slider at tick 39, and after that the sender keeps running into a full buffer. From capacity 2 up the consumer gets through the same 16 items in the 48 ticks, one every 3 ticks: the throughput is its own rate, whatever the capacity.",
        )
        .hint("Play it with capacity 1, then 2, then 3, and read the count of blocked ticks each time.")
        .about(
            "fill",
            "Eight decoder threads each send 50 images a second into one `sync_channel(64)`. The training loop takes 320 images a second out. The channel starts empty. After how many seconds does a `send` first block?",
            0.8,
            0.02,
            "s",
            "In: 8 × 50 = 400 images a second. Out: 320. The queue grows by 400 − 320 = 80 a second, so its 64 places are full after 64 ÷ 80 = 0.8 s. From then on the pipeline runs at 320 images a second, the rate of its slower stage, and each decoder spends a fifth of its time blocked in `send`. A buffer ten times larger would move that moment to 8 s and change nothing after it, except the memory held by the queue. Turn the numbers round, 320 decoded against a training loop that could take 400, and it is the consumer that waits: a GPU at 80% use is very often a GPU waiting for its input pipeline.",
        )
        .hint("How fast does the queue grow when 400 a second go in and 320 a second come out?")
        .text(
            "A thread is not free. Each one needs a stack, and Rust reserves **2 MiB** of address space for every spawned thread (the main thread's limit is 8 MiB, what `ulimit -s` prints). Reserved, not used: as with any mapping, only the pages the thread touches become real memory. `thread::Builder::new().stack_size(n)` or the environment variable `RUST_MIN_STACK` changes the size.

Starting one costs a `clone` system call, a mapping for the stack and a trip through the scheduler: **tens of microseconds**, around a hundred thousand clock cycles. (On a small ARM server with other work going on, starting and joining an empty thread took about 70 µs; expect 10 to 100.)

So a thread for each small task is a bad trade. Take 10 000 tasks of 5 µs each and 50 µs to start a thread: 10 000 × 50 µs = 0.5 s goes into starting threads that do 0.05 s of work. A **thread pool** starts a few threads once, as many as there are cores when the work is computing, and feeds them tasks through a queue. The cost of handing over a task falls to one push and one pop. You will write one in this course's build.",
        )
        .number(
            "stacks",
            "A server starts one thread for each of 1 000 open connections. How much address space do the stacks of those threads reserve, in MiB?",
            2000.0,
            "MiB",
            "1 000 × 2 MiB = 2 000 MiB, nearly 2 GiB of virtual address space. Real memory is far less: a thread that has touched 16 KiB of its stack costs 16 KiB of RAM, so the thousand stacks use about 16 MiB. This is why `top` shows a heavily threaded program with a huge VIRT and a modest RES. On a 64-bit machine the address space is not what runs out. What hurts is the start cost of each thread and, when many of them are runnable at once, the switching between them on a few cores. The lesson on async is about serving ten thousand connections without ten thousand stacks.",
        )
        .hint("Each spawned thread reserves 2 MiB, whether it uses it or not.")
        .text(
            "More threads do not always get more done. Go back to the counter behind one `Mutex`, with eight threads that do nothing but increment it. All of the work is inside the critical section, so only one thread makes progress at any moment: at best the eight are as fast as one. In practice they are usually slower, because

- the lock and the counter sit in one cache line and every `lock()` writes to it, so the line travels from core to core, as in false sharing, except that here the sharing is real;
- a thread that finds the lock taken soon goes to sleep in the kernel (the `futex` system call) and has to be woken: microseconds, against about 20 ns for a lock nobody else wants.

You will time this in the lab.

In general, split a task into private work, which threads do side by side, and its critical section, which is serial. The critical section plays the part of the serial fraction in Amdahl's law, with one difference: while one thread is inside, the others can go on with their private work. What cannot be exceeded is the lock itself, which is held at most 100% of the time. If a task holds the lock for a share s of the time it takes alone, n threads do at most **min(n, 1 ÷ s)** times the work of one. A critical section of 10% caps the speed-up at 10, on 16 cores or on 160.",
        )
        .figure(
            fig("thr-pool"),
            "A pool of workers runs tasks of 8 ticks each: private work, then a critical section. Each row is a worker and each column a tick. Add workers until one more stops helping. Then lengthen the critical section and find the new limit.",
        )
        .number(
            "ceiling",
            "Each task takes 8 ticks alone and holds the lock for 2 of them. What is the largest speed-up over one worker that any number of workers can reach?",
            4.0,
            "times",
            "The lock can serve one critical section every 2 ticks, so at most one task finishes every 2 ticks, however many workers there are. One worker finishes a task every 8 ticks. 8 ÷ 2 = 4. In the figure four workers reach it, taking the lock in turn with no gap, and a fifth only adds a row of waiting. Amdahl's formula with a serial fraction of 0.25 gives less for four threads, 1 ÷ (0.25 + 0.75 ÷ 4) = 2.29, because it assumes nothing else runs during the serial part; both agree on the limit, 1 ÷ 0.25 = 4. Real threads do not arrive in perfect turn, so expect to measure something under the best case. The cures all shrink the locked share: compute outside the lock and take it only to publish the result, give each thread its own counter and add them up at the end, split the data over several locks, or use an atomic.",
        )
        .with(fig("thr-pool").set("workers", 2).set("locked", 2))
        .hint("How often can the lock be handed over if each holder keeps it for 2 ticks?")
        .text(
            "Three things at the edges of this lesson.

**Rayon** is the pool you will use most. With it, `data.par_iter().map(f).sum()` cuts the slice in halves, again and again, and runs the pieces on a pool of one thread per core. Each worker has its own queue of pieces, and a worker that runs out **steals** from the far end of another's queue, so the load evens out with almost no lock shared by all. Its closures are held to `Send` and `Sync` as above: turning `iter()` into `par_iter()` either compiles and has no data race, or does not compile.

**Python** has real kernel threads too, but CPython's global interpreter lock lets only one of them run bytecode at a time. Threads there speed up waiting (I/O, or C code that releases the lock, as NumPy does inside its big loops) and not computing in Python. That is why `DataLoader(num_workers=8)` starts eight worker *processes*, each with its own interpreter, and pays to pass every batch back from one process to another. Free-threaded builds without the lock exist from Python 3.13, not yet as the default. Rust has no such lock: eight threads compute on eight cores, and the types keep them apart.

**Containers**: a CPU quota does not hide cores. In a container limited to 2 CPUs on a 64-core host, a pool sized from the machine starts 64 threads. The quota is 200 ms of CPU time in every 100 ms; 64 busy threads use it up in 200 ÷ 64 ≈ 3 ms, and then all of them are stopped for the other 97 ms. The work of 2 cores gets done at best, in bursts, with long stalls for anything that answers requests. Size a pool from the quota: Rust's `std::thread::available_parallelism()` reads the cgroup limit, and Rayon uses it. Python's `os.cpu_count()` does not, so set `num_workers` and `OMP_NUM_THREADS` yourself.",
        )
        .text(
            "**What you can do now**

- Start threads with `spawn` and `move`, or borrow from the stack with `thread::scope`, and read E0373 and E0277 as statements about who owns what.
- Say what `Send` and `Sync` promise, and why `Rc` and `RefCell` stay in one thread.
- Find the interleaving that loses an update, and guard shared data with `Arc<Mutex<T>>`.
- Tell a data race, which the compiler refuses, from a race condition and a deadlock, which it does not, and prevent deadlocks by lock ordering.
- Size a bounded channel for bursts, and compute a pipeline's throughput and the time until its buffer is full.
- Estimate what threads cost: 2 MiB of address space and tens of microseconds each, and a speed-up of at most 1 ÷ the locked share.

Next: atomics and memory ordering, which is what the processor does when load, add and store become one step.",
        )
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: usize, max: usize) -> usize {
    (min..=max)
        .min_by(|a, b| {
            let off = |stop: &usize| (*stop as f64 - value).abs();
            off(a).total_cmp(&off(b))
        })
        .unwrap_or(min)
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: usize, (min, max): (usize, usize)) -> usize {
    usize::try_from(spec.whole(name, default as i64))
        .unwrap_or(default)
        .clamp(min, max)
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A share as a whole percentage.
fn percent(part: usize, whole: usize) -> usize {
    (100 * part + whole / 2).checked_div(whole).unwrap_or(0)
}

// The race: two threads incrementing one counter.

/// What stands between the two threads and the counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protect {
    /// Nothing: load, add and store may interleave.
    None,
    /// A mutex around the three steps.
    Mutex,
    /// One atomic instruction in place of the three.
    Atomic,
}

/// One step of a thread that increments the counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Lock,
    Load,
    Add,
    Store,
    Unlock,
    FetchAdd,
}

impl Protect {
    const ALL: [Self; 3] = [Self::None, Self::Mutex, Self::Atomic];

    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Mutex => "mutex",
            Self::Atomic => "atomic",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::None => "No synchronisation",
            Self::Mutex => "A mutex",
            Self::Atomic => "An atomic",
        }
    }

    /// The steps of one `counter += 1`.
    fn ops(self) -> &'static [Op] {
        match self {
            Self::None => &[Op::Load, Op::Add, Op::Store],
            Self::Mutex => &[Op::Lock, Op::Load, Op::Add, Op::Store, Op::Unlock],
            Self::Atomic => &[Op::FetchAdd],
        }
    }

    /// A step as a line of code.
    fn code(self, op: Op) -> &'static str {
        match (op, self) {
            (Op::Lock, _) => "g = m.lock()",
            (Op::Load, Self::Mutex) => "r = *g",
            (Op::Load, _) => "r = counter",
            (Op::Add, _) => "r = r + 1",
            (Op::Store, Self::Mutex) => "*g = r",
            (Op::Store, _) => "counter = r",
            (Op::Unlock, _) => "drop(g)",
            (Op::FetchAdd, _) => "fetch_add(1)",
        }
    }
}

impl Op {
    /// The step in words, after "is about to".
    fn says(self) -> &'static str {
        match self {
            Self::Lock => "take the lock",
            Self::Load => "load the counter",
            Self::Add => "add 1 in its register",
            Self::Store => "store its register",
            Self::Unlock => "drop its guard",
            Self::FetchAdd => "add 1 to the counter in one step",
        }
    }
}

/// The two threads of the race and of the deadlock: their names, and
/// their names in a control's or a hit's id.
const RACERS: [(&str, &str); 2] = [("A", "a"), ("B", "b")];

/// One thread of the race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Racer {
    /// How many of its increments are finished.
    round: usize,
    /// The step of the current increment it takes next.
    pc: usize,
    /// What it has loaded and not yet stored.
    reg: Option<u64>,
    /// It asked for the lock and did not get it.
    waiting: bool,
}

/// Two threads each incrementing one shared counter, stepped by hand.
#[derive(Clone, Debug)]
pub struct Race {
    protect: Protect,
    /// How many times each thread increments.
    rounds: usize,
    counter: u64,
    /// The thread that holds the mutex.
    holder: Option<usize>,
    threads: [Racer; 2],
    /// Increments carried through to their store.
    finished: u64,
    /// Some thread has had to wait for the lock.
    waited: bool,
    /// What the last step did.
    last: Option<String>,
}

impl Race {
    /// `sync` is `none`, `mutex` or `atomic`; `rounds` how many times
    /// each thread increments (1 to 3).
    pub fn new(spec: &FigureSpec) -> Self {
        let protect = Protect::ALL
            .into_iter()
            .find(|p| p.key() == spec.text("sync", "none"))
            .unwrap_or(Protect::None);
        Self {
            protect,
            rounds: whole(spec, "rounds", 1, (1, 3)),
            counter: 0,
            holder: None,
            threads: [Racer::default(); 2],
            finished: 0,
            waited: false,
            last: None,
        }
    }

    fn reset(&mut self) {
        self.counter = 0;
        self.holder = None;
        self.threads = [Racer::default(); 2];
        self.finished = 0;
        self.waited = false;
        self.last = None;
    }

    /// Whether thread `who` has done all its increments.
    fn over(&self, who: usize) -> bool {
        self.threads[who].round >= self.rounds
    }

    fn done(&self) -> bool {
        self.over(0) && self.over(1)
    }

    /// The step thread `who` takes next.
    fn next(&self, who: usize) -> Option<Op> {
        (!self.over(who)).then(|| self.protect.ops()[self.threads[who].pc])
    }

    /// Whether thread `who` waits for a lock that is still held.
    fn stuck(&self, who: usize) -> bool {
        self.threads[who].waiting && self.holder.is_some()
    }

    fn can_step(&self, who: usize) -> bool {
        !self.over(who) && !self.stuck(who)
    }

    /// Finished increments that the counter does not show.
    fn lost(&self) -> u64 {
        self.finished.saturating_sub(self.counter)
    }

    /// Runs the next step of thread `who`.
    fn step(&mut self, who: usize) {
        if !self.can_step(who) {
            return;
        }
        let Some(op) = self.next(who) else {
            return;
        };
        let name = RACERS[who].0;
        let told = match op {
            Op::Lock => {
                if let Some(other) = self.holder {
                    self.threads[who].waiting = true;
                    self.waited = true;
                    self.last = Some(format!(
                        "thread {name} finds the lock held by {} and waits",
                        RACERS[other].0
                    ));
                    return;
                }
                self.holder = Some(who);
                self.threads[who].waiting = false;
                format!("thread {name} takes the lock")
            }
            Op::Load => {
                self.threads[who].reg = Some(self.counter);
                format!("thread {name} loads {} into its register", self.counter)
            }
            Op::Add => {
                let sum = self.threads[who].reg.unwrap_or(0) + 1;
                self.threads[who].reg = Some(sum);
                format!("thread {name} adds 1 in its register: {sum}")
            }
            Op::Store => {
                let value = self.threads[who].reg.unwrap_or(0);
                let before = self.counter;
                self.counter = value;
                self.finished += 1;
                if before + 1 == value {
                    format!("thread {name} stores {value}")
                } else {
                    format!("thread {name} stores {value} over {before}: an update is lost")
                }
            }
            Op::Unlock => {
                self.holder = None;
                format!("thread {name} drops its guard: the lock is free")
            }
            Op::FetchAdd => {
                self.counter += 1;
                self.finished += 1;
                format!(
                    "thread {name} adds 1 in one step: the counter is {}",
                    self.counter
                )
            }
        };
        let me = &mut self.threads[who];
        me.pc += 1;
        if me.pc == self.protect.ops().len() {
            me.pc = 0;
            me.round += 1;
            me.reg = None;
        }
        self.last = Some(told);
    }

    /// What thread `who` is doing, after its name.
    fn state(&self, who: usize) -> String {
        match self.next(who) {
            None => "has finished".to_owned(),
            Some(_) if self.stuck(who) => "waits for the lock".to_owned(),
            Some(op) => match self.threads[who].reg {
                Some(reg) => format!("holds {reg} in its register and is about to {}", op.says()),
                None => format!("is about to {}", op.says()),
            },
        }
    }

    fn draw_thread(&self, svg: &mut Svg, who: usize) {
        let x = if who == 0 { 6.0 } else { 250.0 };
        let me = self.threads[who];
        let (name, key) = RACERS[who];
        let title = if self.rounds > 1 && !self.over(who) {
            format!("thread {name} · {} of {}", me.round + 1, self.rounds)
        } else {
            format!("thread {name}")
        };
        svg.text((x + 72.0, 14.0), "lf-mid lf-small lf-bold", &title);
        svg.rect((x, 22.0, 144.0, 30.0), 5.0, "lf-box");
        svg.text((x + 8.0, 41.0), "lf-small lf-muted", "its register r");
        svg.text(
            (x + 136.0, 44.0),
            "lf-end lf-digit",
            &me.reg.map_or_else(|| "–".to_owned(), |r| r.to_string()),
        );
        let ops = self.protect.ops();
        for (at, op) in ops.iter().enumerate() {
            let y = 60.0 + at as f64 * 22.0;
            let current = !self.over(who) && me.pc == at;
            let passed = self.over(who) || at < me.pc;
            let code = self.protect.code(*op);
            let class = match (current, passed) {
                (true, _) => "lf-mono lf-small lf-bold",
                (false, true) => "lf-mono lf-small lf-muted",
                (false, false) => "lf-mono lf-small",
            };
            let row = |s: &mut Svg, shape: &str| {
                s.rect((x, y, 144.0, 19.0), 4.0, shape);
                if current {
                    s.text((x + 7.0, y + 13.5), "lf-small lf-accent", "→");
                }
                s.text((x + 22.0, y + 13.5), class, code);
            };
            if current && self.can_step(who) {
                let label = format!("Thread {name}: {}", op.says());
                svg.hit(&format!("step:{key}"), &label, |s| {
                    row(s, "lf-bit lf-chosen");
                });
            } else if current {
                row(svg, "lf-fill-warn");
            } else {
                row(svg, "lf-box");
            }
        }
        let below = 60.0 + ops.len() as f64 * 22.0 + 12.0;
        if self.over(who) {
            svg.text((x + 72.0, below), "lf-mid lf-small lf-muted", "finished");
        } else if self.stuck(who) {
            svg.text(
                (x + 72.0, below),
                "lf-mid lf-small lf-warn",
                "waits for the lock",
            );
        }
    }
}

impl Figure for Race {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((200.0, 14.0), "lf-mid lf-small lf-muted", "shared memory");
        svg.rect((160.0, 22.0, 80.0, 58.0), 6.0, "lf-c2");
        svg.text((200.0, 40.0), "lf-mid lf-small", "counter");
        svg.text((200.0, 68.0), "lf-mid lf-digit", &self.counter.to_string());
        if self.protect == Protect::Mutex {
            let (shape, state) = match self.holder {
                Some(who) => ("lf-fill-warn", format!("held by {}", RACERS[who].0)),
                None => ("lf-box", "free".to_owned()),
            };
            svg.rect((160.0, 88.0, 80.0, 42.0), 6.0, shape);
            svg.text((200.0, 105.0), "lf-mid lf-small", "the lock m");
            svg.text((200.0, 122.0), "lf-mid lf-small lf-bold", &state);
        }
        self.draw_thread(&mut svg, 0);
        self.draw_thread(&mut svg, 1);
        let total = 2 * self.rounds;
        let (class, counts) = if !self.done() {
            (
                "lf-mid lf-big",
                format!(
                    "{} of {total} increments done · counter {}",
                    self.finished, self.counter
                ),
            )
        } else if self.lost() == 0 {
            (
                "lf-mid lf-big lf-good",
                format!(
                    "counter {} after {total} increments: none lost",
                    self.counter
                ),
            )
        } else {
            (
                "lf-mid lf-big lf-bad",
                format!(
                    "counter {} after {total} increments: {} lost",
                    self.counter,
                    self.lost()
                ),
            )
        };
        svg.text((200.0, 204.0), class, &counts);
        svg.text(
            (200.0, 226.0),
            "lf-mid lf-small",
            self.last
                .as_deref()
                .unwrap_or("press a marked line to run that step"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = Protect::ALL
            .iter()
            .position(|p| *p == self.protect)
            .unwrap_or(0);
        vec![
            pick("sync", "Protection", &["None", "Mutex", "Atomic"], chosen),
            button("a", "Step thread A", self.can_step(0)),
            button("b", "Step thread B", self.can_step(1)),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("sync") {
            self.protect = Protect::ALL[option.min(Protect::ALL.len() - 1)];
            self.reset();
        }
        let stepped = action.pressed().or_else(|| action.hit("step:"));
        match stepped {
            Some("a") => self.step(0),
            Some("b") => self.step(1),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "{}, {} for each thread: thread A {}, thread B {}; the counter holds {} after {}{}.",
            self.protect.name(),
            counted(self.rounds, "increment", "increments"),
            self.state(0),
            self.state(1),
            self.counter,
            counted(
                usize::try_from(self.finished).unwrap_or(0),
                "finished increment",
                "finished increments"
            ),
            match self.lost() {
                0 => String::new(),
                lost => format!(", {lost} of them lost"),
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sync" => want == self.protect.key(),
            "rounds" => want.parse() == Ok(self.rounds),
            "done" => (want == "1") == self.done(),
            "value" => want.parse() == Ok(self.counter),
            "lost" => want.parse() == Ok(self.lost()),
            "waited" => (want == "1") == self.waited,
            _ => false,
        })
    }
}

// The deadlock: two threads, two locks.

/// The names of the two locks.
const LOCKS: [&str; 2] = ["a", "b"];

/// One step of a thread that moves money between two accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    Lock(usize),
    Work,
    Unlock(usize),
}

/// One thread of the deadlock figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Locker {
    /// The step of its script it takes next.
    pc: usize,
    /// It asked for a lock and did not get it.
    waiting: bool,
}

/// Two threads that each need both of two locks, stepped by hand.
#[derive(Clone, Debug)]
pub struct Deadlock {
    /// Whether thread 2 takes the locks in thread 1's order.
    same: bool,
    threads: [Locker; 2],
    /// Who holds each lock.
    locks: [Option<usize>; 2],
    /// Some thread has had to wait.
    waited: bool,
    last: Option<String>,
}

impl Deadlock {
    const STEPS: usize = 5;

    /// `order` is `opposite` (thread 2 takes `b` first) or `same`.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            same: spec.text("order", "opposite") == "same",
            threads: [Locker::default(); 2],
            locks: [None; 2],
            waited: false,
            last: None,
        }
    }

    fn reset(&mut self) {
        self.threads = [Locker::default(); 2];
        self.locks = [None; 2];
        self.waited = false;
        self.last = None;
    }

    /// What thread `who` does, in order: both locks, the work, and the
    /// guards dropped in reverse.
    fn script(&self, who: usize) -> [Move; Self::STEPS] {
        let (first, second) = if who == 0 || self.same {
            (0, 1)
        } else {
            (1, 0)
        };
        [
            Move::Lock(first),
            Move::Lock(second),
            Move::Work,
            Move::Unlock(second),
            Move::Unlock(first),
        ]
    }

    fn code(step: Move) -> String {
        match step {
            Move::Lock(lock) => format!("g{0} = {0}.lock()", LOCKS[lock]),
            Move::Work => "move the money".to_owned(),
            Move::Unlock(lock) => format!("drop(g{})", LOCKS[lock]),
        }
    }

    fn over(&self, who: usize) -> bool {
        self.threads[who].pc >= Self::STEPS
    }

    fn done(&self) -> bool {
        self.over(0) && self.over(1)
    }

    fn next(&self, who: usize) -> Option<Move> {
        self.script(who).get(self.threads[who].pc).copied()
    }

    /// The lock thread `who` waits for, while another thread holds it.
    fn waits_for(&self, who: usize) -> Option<usize> {
        match self.next(who) {
            Some(Move::Lock(lock))
                if self.threads[who].waiting && self.locks[lock].is_some_and(|h| h != who) =>
            {
                Some(lock)
            }
            _ => None,
        }
    }

    /// Both threads wait, each for a lock the other holds.
    fn deadlocked(&self) -> bool {
        self.waits_for(0).is_some() && self.waits_for(1).is_some()
    }

    fn can_step(&self, who: usize) -> bool {
        !self.over(who) && self.waits_for(who).is_none()
    }

    fn step(&mut self, who: usize) {
        if !self.can_step(who) {
            return;
        }
        let Some(step) = self.next(who) else {
            return;
        };
        let name = who + 1;
        let told = match step {
            Move::Lock(lock) => {
                if let Some(holder) = self.locks[lock] {
                    self.threads[who].waiting = true;
                    self.waited = true;
                    self.last = Some(format!(
                        "thread {name} wants {}, which thread {} holds: it waits",
                        LOCKS[lock],
                        holder + 1
                    ));
                    return;
                }
                self.locks[lock] = Some(who);
                self.threads[who].waiting = false;
                format!("thread {name} locks {}", LOCKS[lock])
            }
            Move::Work => format!("thread {name} moves the money, holding both locks"),
            Move::Unlock(lock) => {
                self.locks[lock] = None;
                format!("thread {name} drops its guard: {} is free", LOCKS[lock])
            }
        };
        self.threads[who].pc += 1;
        self.last = Some(told);
    }

    /// The locks thread `who` holds, as words.
    fn holding(&self, who: usize) -> String {
        let held: Vec<&str> = (0..2)
            .filter(|lock| self.locks[*lock] == Some(who))
            .map(|lock| LOCKS[lock])
            .collect();
        match held.as_slice() {
            [] => "holds no lock".to_owned(),
            [one] => format!("holds {one}"),
            _ => "holds a and b".to_owned(),
        }
    }

    /// What thread `who` is doing, after its name.
    fn state(&self, who: usize) -> String {
        if self.over(who) {
            return "has finished".to_owned();
        }
        match self.waits_for(who) {
            Some(lock) => format!("{} and waits for {}", self.holding(who), LOCKS[lock]),
            None => self.holding(who),
        }
    }

    /// The two halves of the circle, when there is one.
    fn circle(&self) -> Option<[String; 2]> {
        let (first, second) = (self.waits_for(0)?, self.waits_for(1)?);
        Some([
            format!("thread 1 waits for {}, which thread 2 holds;", LOCKS[first]),
            format!(
                "thread 2 waits for {}, which thread 1 holds: a circle",
                LOCKS[second]
            ),
        ])
    }

    fn draw_thread(&self, svg: &mut Svg, who: usize) {
        let x = if who == 0 { 4.0 } else { 278.0 };
        let me = self.threads[who];
        let name = who + 1;
        svg.text(
            (x + 59.0, 14.0),
            "lf-mid lf-small lf-bold",
            &format!("thread {name}"),
        );
        for (at, step) in self.script(who).into_iter().enumerate() {
            let y = 24.0 + at as f64 * 24.0;
            let current = me.pc == at;
            let code = Self::code(step);
            let class = match (current, at < me.pc) {
                (true, _) => "lf-mono lf-small lf-bold",
                (false, true) => "lf-mono lf-small lf-muted",
                (false, false) => "lf-mono lf-small",
            };
            let row = |s: &mut Svg, shape: &str| {
                s.rect((x, y, 118.0, 21.0), 4.0, shape);
                if current {
                    s.text((x + 5.0, y + 14.5), "lf-small lf-accent", "→");
                }
                s.text((x + 19.0, y + 14.5), class, &code);
            };
            if current && self.can_step(who) {
                let label = format!("Thread {name}: {code}");
                svg.hit(&format!("step:{name}"), &label, |s| {
                    row(s, "lf-bit lf-chosen");
                });
            } else if current {
                row(svg, "lf-fill-bad");
            } else {
                row(svg, "lf-box");
            }
        }
        let (class, state) = if self.over(who) {
            ("lf-mid lf-small lf-muted", "finished".to_owned())
        } else if let Some(lock) = self.waits_for(who) {
            (
                "lf-mid lf-small lf-bad",
                format!("waits for {}", LOCKS[lock]),
            )
        } else {
            ("lf-mid lf-small lf-muted", self.holding(who))
        };
        svg.text((x + 59.0, 160.0), class, &state);
    }

    /// The waits-for graph: a lock points at the thread that holds it, a
    /// waiting thread at the lock it wants.
    fn draw_graph(&self, svg: &mut Svg) {
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            "who waits for whom",
        );
        for (lock, y) in [(0, 26.0), (1, 122.0)] {
            let shape = if self.locks[lock].is_some() {
                "lf-fill-warn"
            } else {
                "lf-box"
            };
            svg.rect((172.0, y, 56.0, 26.0), 5.0, shape);
            svg.text(
                (200.0, y + 17.0),
                "lf-mid lf-small",
                &format!("lock {}", LOCKS[lock]),
            );
        }
        for who in 0..2 {
            let x = if who == 0 { 130.0 } else { 218.0 };
            svg.rect((x, 74.0, 52.0, 26.0), 5.0, "lf-c1");
            svg.text(
                (x + 26.0, 91.0),
                "lf-mid lf-small",
                &format!("thread {}", who + 1),
            );
        }
        for who in 0..2 {
            for lock in 0..2 {
                // From the thread's box to the lock's, up or down.
                let at_thread = (
                    if who == 0 { 160.0 } else { 240.0 },
                    if lock == 0 { 74.0 } else { 100.0 },
                );
                let at_lock = (
                    if who == 0 { 184.0 } else { 216.0 },
                    if lock == 0 { 52.0 } else { 122.0 },
                );
                let label_x = if who == 0 { 161.0 } else { 239.0 };
                let label_y = if lock == 0 { 62.0 } else { 116.0 };
                let side = if who == 0 { "lf-end" } else { "" };
                if self.locks[lock] == Some(who) {
                    svg.arrow(at_lock, at_thread, "lf-line");
                    svg.text(
                        (label_x, label_y),
                        &format!("{side} lf-tiny lf-muted"),
                        "held by",
                    );
                } else if self.waits_for(who) == Some(lock) {
                    svg.arrow(at_thread, at_lock, "lf-bad-line lf-dash");
                    svg.text(
                        (label_x, label_y),
                        &format!("{side} lf-tiny lf-bad"),
                        "waits",
                    );
                }
            }
        }
    }
}

impl Figure for Deadlock {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_thread(&mut svg, 0);
        self.draw_thread(&mut svg, 1);
        self.draw_graph(&mut svg);
        if let Some([first, second]) = self.circle() {
            svg.text((200.0, 186.0), "lf-mid lf-big lf-bad", "Deadlock");
            svg.text((200.0, 206.0), "lf-mid lf-small", &first);
            svg.text((200.0, 224.0), "lf-mid lf-small", &second);
        } else {
            let (class, headline) = if self.done() {
                ("lf-mid lf-big lf-good", "Both threads have finished")
            } else if self.waits_for(0).is_some() || self.waits_for(1).is_some() {
                ("lf-mid lf-big", "One thread waits: no circle")
            } else {
                ("lf-mid lf-big", "Both threads can run")
            };
            svg.text((200.0, 192.0), class, headline);
            svg.text(
                (200.0, 216.0),
                "lf-mid lf-small",
                self.last
                    .as_deref()
                    .unwrap_or("press a marked line to run that step"),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "Thread 2 locks",
                &["b, then a", "a, then b"],
                usize::from(self.same),
            ),
            button("t1", "Step thread 1", self.can_step(0)),
            button("t2", "Step thread 2", self.can_step(1)),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("order") {
            self.same = option >= 1;
            self.reset();
        }
        match action.pressed().or_else(|| action.hit("step:")) {
            Some("t1" | "1") => self.step(0),
            Some("t2" | "2") => self.step(1),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let order = if self.same {
            "Both threads lock a, then b"
        } else {
            "Thread 1 locks a, then b, and thread 2 locks b, then a"
        };
        let verdict = if self.deadlocked() {
            " This is a deadlock: each waits for a lock the other holds."
        } else if self.done() {
            " Both have finished."
        } else {
            ""
        };
        format!(
            "{order}: thread 1 {}, thread 2 {}.{verdict}",
            self.state(0),
            self.state(1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "deadlock" => (want == "1") == self.deadlocked(),
            "done" => (want == "1") == self.done(),
            "order" => want == if self.same { "same" } else { "opposite" },
            "waited" => (want == "1") == self.waited,
            _ => false,
        })
    }
}

// The channel: a bursty producer, a bounded buffer and a consumer.

/// What one tick of the channel figure left behind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Beat {
    /// Items in the buffer after the producer's turn, before the
    /// consumer takes one: the most it held during the tick.
    waiting: usize,
    /// The producer had an item and the buffer was full.
    blocked: bool,
    /// The consumer was free and the buffer was empty.
    idle: bool,
}

/// A producer that sends a burst of items every [`Pipe::PERIOD`] ticks,
/// one a tick, into a bounded channel, and a consumer that needs a fixed
/// number of ticks for each item.
///
/// A tick runs in this order: the producer sends, if it has an item and
/// the buffer has room; the consumer, if it is free, takes the oldest
/// item; the consumer works for one tick. A blocked producer's cycle
/// stands still: the rest of its burst and its pause come later.
#[derive(Clone, Debug)]
pub struct Pipe {
    cap: usize,
    /// Items in a burst.
    burst: usize,
    /// Ticks the consumer needs for an item.
    work: usize,
    tick: usize,
    /// Where the producer is in its cycle.
    phase: usize,
    /// Items in the buffer, oldest first, by number.
    queue: VecDeque<usize>,
    /// The item the consumer works on, and the ticks it still needs.
    busy: Option<(usize, usize)>,
    sent: usize,
    received: usize,
    blocked: usize,
    idle: usize,
    history: Vec<Beat>,
    playing: bool,
}

impl Pipe {
    /// The producer's cycle, in ticks.
    const PERIOD: usize = 12;
    /// How long a run is.
    const TICKS: usize = 48;
    const CAP: (usize, usize) = (1, 8);
    const BURST: (usize, usize) = (1, 6);

    /// `cap` is the channel's capacity (1 to 8), `burst` the items the
    /// producer sends every 12 ticks (1 to 6), `work` the ticks the
    /// consumer needs for one (1 to 6).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cap: whole(spec, "cap", 2, Self::CAP),
            burst: whole(spec, "burst", 4, Self::BURST),
            work: whole(spec, "work", 3, (1, 6)),
            tick: 0,
            phase: 0,
            queue: VecDeque::new(),
            busy: None,
            sent: 0,
            received: 0,
            blocked: 0,
            idle: 0,
            history: Vec::new(),
            playing: false,
        }
    }

    fn reset(&mut self) {
        self.tick = 0;
        self.phase = 0;
        self.queue.clear();
        self.busy = None;
        self.sent = 0;
        self.received = 0;
        self.blocked = 0;
        self.idle = 0;
        self.history.clear();
        self.playing = false;
    }

    fn done(&self) -> bool {
        self.tick >= Self::TICKS
    }

    /// One tick.
    fn step(&mut self) {
        if self.done() {
            return;
        }
        let mut beat = Beat::default();
        if self.phase < self.burst {
            if self.queue.len() < self.cap {
                self.sent += 1;
                self.queue.push_back(self.sent);
                self.phase += 1;
            } else {
                self.blocked += 1;
                beat.blocked = true;
            }
        } else {
            self.phase += 1;
        }
        if self.phase >= Self::PERIOD {
            self.phase = 0;
        }
        beat.waiting = self.queue.len();
        if self.busy.is_none() {
            match self.queue.pop_front() {
                Some(item) => self.busy = Some((item, self.work)),
                None => {
                    self.idle += 1;
                    beat.idle = true;
                }
            }
        }
        if let Some((item, left)) = self.busy {
            if left <= 1 {
                self.received += 1;
                self.busy = None;
            } else {
                self.busy = Some((item, left - 1));
            }
        }
        self.history.push(beat);
        self.tick += 1;
        if self.done() {
            self.playing = false;
        }
    }

    /// What the producer does on the next tick.
    fn producer(&self) -> String {
        if self.phase < self.burst {
            if self.queue.len() >= self.cap {
                "blocked: full".to_owned()
            } else {
                format!("sends item {}", self.sent + 1)
            }
        } else {
            format!(
                "rests {}",
                counted(Self::PERIOD - self.phase, "tick", "ticks")
            )
        }
    }

    /// What the consumer does on the next tick.
    fn consumer(&self) -> String {
        match (self.busy, self.queue.front()) {
            (Some((item, left)), _) => format!("item {item}: {left} to go"),
            (None, Some(item)) => format!("takes item {item}"),
            (None, None) if self.phase < self.burst => "takes the next".to_owned(),
            (None, None) => "waits: empty".to_owned(),
        }
    }

    /// Items a tick, to two places.
    fn rate(items: usize, ticks: usize) -> String {
        if ticks == 0 {
            "0".to_owned()
        } else {
            tidy(items as f64 / ticks as f64, 2)
        }
    }

    fn draw_stages(&self, svg: &mut Svg) {
        let full = self.queue.len() >= self.cap;
        let blocked = self.phase < self.burst && full;
        svg.rect(
            (8.0, 24.0, 112.0, 44.0),
            6.0,
            if blocked { "lf-fill-bad" } else { "lf-c1" },
        );
        svg.text((16.0, 41.0), "lf-small lf-bold", "producer");
        svg.text((16.0, 58.0), "lf-small", &self.producer());
        svg.rect((280.0, 24.0, 112.0, 44.0), 6.0, "lf-c3");
        svg.text((288.0, 41.0), "lf-small lf-bold", "consumer");
        svg.text((288.0, 58.0), "lf-small", &self.consumer());
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-mono lf-small",
            &format!("sync_channel({})", self.cap),
        );
        // The buffer, its oldest item nearest the consumer.
        let slot = 17.0;
        let left = 200.0 - self.cap as f64 * slot / 2.0;
        for place in 0..self.cap {
            let x = left + (self.cap - 1 - place) as f64 * slot;
            match self.queue.get(place) {
                Some(item) => {
                    svg.rect((x + 1.0, 30.0, slot - 2.0, 30.0), 3.0, "lf-c2");
                    svg.text((x + slot / 2.0, 49.0), "lf-mid lf-tiny", &item.to_string());
                }
                None => {
                    svg.rect((x + 1.0, 30.0, slot - 2.0, 30.0), 3.0, "lf-box");
                }
            }
        }
        svg.arrow((121.0, 46.0), (131.0, 46.0), "lf-line");
        svg.arrow((269.0, 46.0), (279.0, 46.0), "lf-line");
    }

    fn draw_history(&self, svg: &mut Svg) {
        let (left, base, wide, high) = (8.0, 150.0, 8.0, 7.0);
        svg.text(
            (left, 88.0),
            "lf-small lf-muted",
            "most items in the channel during each tick",
        );
        let top = base - self.cap as f64 * high;
        svg.line(
            (left, top),
            (left + Self::TICKS as f64 * wide, top),
            "lf-rule lf-dash",
        );
        svg.text(
            (392.0, top - 3.0),
            "lf-end lf-tiny lf-muted",
            &format!("capacity {}", self.cap),
        );
        svg.line(
            (left, base),
            (left + Self::TICKS as f64 * wide, base),
            "lf-line lf-thin",
        );
        for (at, beat) in self.history.iter().enumerate() {
            let x = left + at as f64 * wide;
            if beat.waiting > 0 {
                let height = beat.waiting as f64 * high;
                svg.rect(
                    (x + 0.5, base - height, wide - 1.0, height),
                    1.0,
                    if beat.waiting >= self.cap {
                        "lf-c2 lf-chosen"
                    } else {
                        "lf-c2"
                    },
                );
            }
            if beat.blocked {
                svg.rect((x + 0.5, base + 4.0, wide - 1.0, 7.0), 1.0, "lf-fill-bad");
            }
            if beat.idle {
                svg.rect((x + 0.5, base + 13.0, wide - 1.0, 7.0), 1.0, "lf-fill-warn");
            }
        }
        for mark in (0..=Self::TICKS).step_by(Self::PERIOD) {
            let x = left + mark as f64 * wide;
            let class = match mark {
                0 => "lf-tiny lf-muted",
                Self::TICKS => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            let label = if mark == 0 {
                "tick 0".to_owned()
            } else {
                mark.to_string()
            };
            svg.text((x, base + 32.0), class, &label);
        }
        svg.rect((8.0, 190.0, 9.0, 9.0), 2.0, "lf-fill-bad");
        svg.text(
            (22.0, 198.5),
            "lf-small",
            &format!("sender blocked: {}", counted(self.blocked, "tick", "ticks")),
        );
        svg.rect((208.0, 190.0, 9.0, 9.0), 2.0, "lf-fill-warn");
        svg.text(
            (222.0, 198.5),
            "lf-small",
            &format!("receiver idle: {}", counted(self.idle, "tick", "ticks")),
        );
    }
}

impl Figure for Pipe {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_stages(&mut svg);
        self.draw_history(&mut svg);
        svg.text(
            (200.0, 226.0),
            "lf-mid lf-big",
            &format!(
                "tick {} of {} · {} sent · {} received",
                self.tick,
                Self::TICKS,
                self.sent,
                self.received
            ),
        );
        svg.text(
            (200.0, 247.0),
            "lf-mid lf-small",
            &format!(
                "offered {} a tick · consumer can do {} · got through {}",
                Self::rate(self.burst, Self::PERIOD),
                Self::rate(1, self.work),
                Self::rate(self.received, self.tick)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cap",
                "Capacity",
                (Self::CAP.0 as f64, Self::CAP.1 as f64, 1.0),
                self.cap as f64,
                counted(self.cap, "item", "items"),
            ),
            slider(
                "burst",
                "Burst",
                (Self::BURST.0 as f64, Self::BURST.1 as f64, 1.0),
                self.burst as f64,
                format!(
                    "{} every {} ticks",
                    counted(self.burst, "item", "items"),
                    Self::PERIOD
                ),
            ),
            button("step", "One tick", !self.done()),
            button(
                "play",
                if self.done() {
                    "Start again"
                } else if self.playing {
                    "Pause"
                } else {
                    "Play"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("cap") {
            self.cap = stop(value, Self::CAP.0, Self::CAP.1);
            self.reset();
        }
        if let Some(value) = action.set("burst") {
            self.burst = stop(value, Self::BURST.0, Self::BURST.1);
            self.reset();
        }
        match action {
            Action::Press(id) if id == "step" => {
                self.playing = false;
                self.step();
            }
            Action::Press(id) if id == "play" => {
                if self.done() {
                    self.reset();
                } else {
                    self.playing = !self.playing;
                }
            }
            Action::Tick if self.playing => self.step(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let setting = format!(
            "A channel of capacity {}, a producer sending {} every {} ticks and a consumer needing {} for each",
            self.cap,
            counted(self.burst, "item", "items"),
            Self::PERIOD,
            counted(self.work, "tick", "ticks")
        );
        if self.tick == 0 {
            return format!("{setting}: none of the {} ticks run yet.", Self::TICKS);
        }
        format!(
            "{setting}: after {} of {} ticks, {} sent and {} received, {} waiting in the channel; the sender was blocked for {} and the receiver idle for {}.",
            self.tick,
            Self::TICKS,
            self.sent,
            self.received,
            self.queue.len(),
            counted(self.blocked, "tick", "ticks"),
            counted(self.idle, "tick", "ticks")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "cap" => want.parse() == Ok(self.cap),
            "burst" => want.parse() == Ok(self.burst),
            "tick" => want.parse() == Ok(self.tick),
            "sent" => want.parse() == Ok(self.sent),
            "received" => want.parse() == Ok(self.received),
            "blocked" => want.parse() == Ok(self.blocked),
            "idle" => want.parse() == Ok(self.idle),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.done()).then_some(220)
    }
}

// The pool: workers sharing one lock.

/// What a worker does during one tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// Work that needs nothing shared.
    Private,
    /// Asked for the lock, and another worker holds it.
    Waiting,
    /// Inside the critical section.
    Locked,
}

/// A pool's first [`Schedule::SPAN`] ticks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schedule {
    /// What each worker did in each tick.
    cells: Vec<Vec<Cell>>,
    /// Whether a worker finished a task at the end of a tick.
    ends: Vec<Vec<bool>>,
}

impl Schedule {
    /// A task alone takes this many ticks.
    const TASK: usize = 8;
    /// The ticks simulated.
    const SPAN: usize = 48;
    /// Tasks are counted from this tick on, when the start has settled.
    const FROM: usize = 24;

    /// `workers` threads take tasks from an endless queue. A task is
    /// `TASK − locked` ticks of private work and then `locked` ticks
    /// holding the one lock, which is handed on in the order asked for.
    pub fn run(workers: usize, locked: usize) -> Self {
        #[derive(Clone, Copy)]
        enum Doing {
            Private(usize),
            Waiting,
            Locked(usize),
        }
        let locked = locked.min(Self::TASK);
        let private = Self::TASK - locked;
        let mut queue = VecDeque::new();
        let begin = |who: usize, queue: &mut VecDeque<usize>| {
            if private > 0 {
                Doing::Private(private)
            } else {
                queue.push_back(who);
                Doing::Waiting
            }
        };
        let mut doing: Vec<Doing> = (0..workers).map(|who| begin(who, &mut queue)).collect();
        let mut holder = None;
        let mut cells = vec![Vec::with_capacity(Self::SPAN); workers];
        let mut ends = vec![Vec::with_capacity(Self::SPAN); workers];
        for _tick in 0..Self::SPAN {
            if holder.is_none()
                && let Some(who) = queue.pop_front()
            {
                holder = Some(who);
                doing[who] = Doing::Locked(locked);
            }
            for who in 0..workers {
                let mut ended = false;
                doing[who] = match doing[who] {
                    Doing::Private(left) => {
                        cells[who].push(Cell::Private);
                        if left > 1 {
                            Doing::Private(left - 1)
                        } else if locked > 0 {
                            queue.push_back(who);
                            Doing::Waiting
                        } else {
                            ended = true;
                            begin(who, &mut queue)
                        }
                    }
                    Doing::Waiting => {
                        cells[who].push(Cell::Waiting);
                        Doing::Waiting
                    }
                    Doing::Locked(left) => {
                        cells[who].push(Cell::Locked);
                        if left > 1 {
                            Doing::Locked(left - 1)
                        } else {
                            holder = None;
                            ended = true;
                            begin(who, &mut queue)
                        }
                    }
                };
                ends[who].push(ended);
            }
        }
        Self { cells, ends }
    }

    /// Tasks finished in the counted ticks.
    pub fn tasks(&self) -> usize {
        self.ends
            .iter()
            .map(|row| row[Self::FROM..].iter().filter(|end| **end).count())
            .sum()
    }

    /// Worker-ticks spent as `kind` in the counted ticks.
    fn spent(&self, kind: Cell) -> usize {
        self.cells
            .iter()
            .map(|row| row[Self::FROM..].iter().filter(|c| **c == kind).count())
            .sum()
    }

    /// The tasks one worker finishes in the counted ticks.
    const fn alone() -> usize {
        (Self::SPAN - Self::FROM) / Self::TASK
    }
}

/// A pool of workers whose tasks end in a critical section.
#[derive(Clone, Debug)]
pub struct Pool {
    workers: usize,
    /// Which of [`Pool::LOCKED`].
    locked: usize,
}

impl Pool {
    /// The lengths of critical section on offer, in ticks of a task's 8.
    const LOCKED: [usize; 5] = [0, 1, 2, 4, 8];
    const WORKERS: (usize, usize) = (1, 8);

    /// `workers` is the size of the pool (1 to 8), `locked` the ticks of
    /// a task spent holding the lock (0, 1, 2, 4 or 8).
    pub fn new(spec: &FigureSpec) -> Self {
        let want = whole(spec, "locked", 1, (0, Schedule::TASK));
        Self {
            workers: whole(spec, "workers", 2, Self::WORKERS),
            locked: Self::LOCKED
                .iter()
                .position(|ticks| *ticks >= want)
                .unwrap_or(0),
        }
    }

    fn locked(&self) -> usize {
        Self::LOCKED[self.locked]
    }

    fn schedule(&self) -> Schedule {
        Schedule::run(self.workers, self.locked())
    }

    /// The speed-up over one worker, as text.
    fn times(tasks: usize) -> String {
        tidy(tasks as f64 / Schedule::alone() as f64, 2)
    }

    /// The limit the lock sets, in words.
    fn ceiling(&self) -> String {
        match self.locked() {
            0 => "no lock, so no limit".to_owned(),
            locked => format!(
                "the lock allows {} ÷ {locked} = {}×",
                Schedule::TASK,
                tidy(Schedule::TASK as f64 / locked as f64, 2)
            ),
        }
    }

    fn task(&self) -> String {
        let locked = self.locked();
        match (Schedule::TASK - locked, locked) {
            (private, 0) => format!("a task: {private} ticks of private work, no lock"),
            (0, locked) => format!("a task: all {locked} ticks holding the lock"),
            (private, locked) => format!(
                "a task: {} of private work, then {locked} holding the lock",
                counted(private, "tick", "ticks")
            ),
        }
    }
}

impl Figure for Pool {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.schedule();
        svg.text((200.0, 14.0), "lf-mid lf-small lf-muted", &self.task());
        let (left, top, wide, high) = (30.0, 22.0, 7.5, 17.0);
        // A faint place for each worker the pool does not have.
        for who in self.workers..Self::WORKERS.1 {
            svg.rect(
                (
                    left,
                    top + who as f64 * high + 1.0,
                    Schedule::SPAN as f64 * wide - 1.0,
                    high - 2.0,
                ),
                2.0,
                "lf-soft",
            );
        }
        for (who, row) in run.cells.iter().enumerate() {
            let y = top + who as f64 * high;
            svg.text(
                (6.0, y + 12.5),
                "lf-small lf-muted",
                &format!("w{}", who + 1),
            );
            // One box for each stretch of the same kind within a task.
            let mut from = 0;
            for tick in 0..row.len() {
                let last = tick + 1 == row.len();
                if last || row[tick + 1] != row[from] || run.ends[who][tick] {
                    let class = match row[from] {
                        Cell::Private => "lf-c1",
                        Cell::Waiting => "lf-fill-bad",
                        Cell::Locked => "lf-on",
                    };
                    svg.rect(
                        (
                            left + from as f64 * wide,
                            y + 1.0,
                            (tick + 1 - from) as f64 * wide - 1.0,
                            high - 2.0,
                        ),
                        2.0,
                        class,
                    );
                    from = tick + 1;
                }
            }
        }
        let below = top + Pool::WORKERS.1 as f64 * high;
        let (x1, x2) = (
            left + Schedule::FROM as f64 * wide,
            left + Schedule::SPAN as f64 * wide - 1.0,
        );
        svg.path(
            &format!("M{x1} {} v5 H{x2} v-5", below + 3.0),
            "lf-none lf-line",
        );
        svg.text((left, below + 14.0), "lf-tiny lf-muted", "tick 0");
        svg.text(
            ((x1 + x2) / 2.0, below + 21.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "counted: ticks {} to {}",
                Schedule::FROM,
                Schedule::SPAN - 1
            ),
        );
        for (x, class, name) in [
            (8.0, "lf-c1", "private work"),
            (112.0, "lf-fill-bad", "waits for the lock"),
            (252.0, "lf-on", "holds the lock"),
        ] {
            svg.rect((x, 191.0, 10.0, 10.0), 2.0, class);
            svg.text((x + 14.0, 200.0), "lf-small", name);
        }
        let tasks = run.tasks();
        svg.text(
            (200.0, 228.0),
            "lf-mid lf-big",
            &format!(
                "{} in {} ticks · {}× one worker",
                counted(tasks, "task", "tasks"),
                Schedule::SPAN - Schedule::FROM,
                Self::times(tasks)
            ),
        );
        svg.text(
            (200.0, 250.0),
            "lf-mid lf-small",
            &format!(
                "workers wait {}% of their time · {}",
                percent(
                    run.spent(Cell::Waiting),
                    self.workers * (Schedule::SPAN - Schedule::FROM)
                ),
                self.ceiling()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let locked = self.locked();
        vec![
            slider(
                "workers",
                "Workers",
                (Self::WORKERS.0 as f64, Self::WORKERS.1 as f64, 1.0),
                self.workers as f64,
                counted(self.workers, "worker", "workers"),
            ),
            slider(
                "locked",
                "Critical section",
                (0.0, (Self::LOCKED.len() - 1) as f64, 1.0),
                self.locked as f64,
                format!(
                    "{locked} of {} ticks ({}%)",
                    Schedule::TASK,
                    percent(locked, Schedule::TASK)
                ),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("workers") {
            self.workers = stop(value, Self::WORKERS.0, Self::WORKERS.1);
        }
        if let Some(value) = action.set("locked") {
            self.locked = stop(value, 0, Self::LOCKED.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let run = self.schedule();
        let tasks = run.tasks();
        let counted_ticks = Schedule::SPAN - Schedule::FROM;
        format!(
            "{}, each task {} ticks of which {} holding the lock: in ticks {} to {} they finish {}, {} times what one worker does; the lock is held {}% of the time and the workers spend {}% of theirs waiting for it.",
            counted(self.workers, "worker", "workers"),
            Schedule::TASK,
            self.locked(),
            Schedule::FROM,
            Schedule::SPAN - 1,
            counted(tasks, "task", "tasks"),
            Self::times(tasks),
            percent(run.spent(Cell::Locked), counted_ticks),
            percent(run.spent(Cell::Waiting), self.workers * counted_ticks)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.schedule();
        all_wanted(goal, |key, want| match key {
            "workers" => want.parse() == Ok(self.workers),
            "locked" => want.parse() == Ok(self.locked()),
            "tasks" => want.parse() == Ok(run.tasks()),
            "speedup_min" => want
                .parse::<usize>()
                .is_ok_and(|times| run.tasks() >= times * Schedule::alone()),
            "waiting" => (want == "1") == (run.spent(Cell::Waiting) > 0),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn lesson() -> Lesson {
        lessons().remove(0)
    }

    /// The number a question of the lesson asks for.
    fn asked(key: &str) -> f64 {
        let id = format!("rust.threads.{key}");
        let lesson = lesson();
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.threads.{key}");
        let lesson = lesson();
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Plays a figure until it stops by itself.
    fn play(figure: &mut dyn Figure) {
        figure.act(&press("play"));
        let mut ticks = 0;
        while figure.ticking().is_some() {
            figure.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 1000, "it never stops");
        }
    }

    #[test]
    fn the_lesson_has_the_shape_asked_for() {
        let lesson = lesson();
        assert_eq!(lesson.id, "rust.threads");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let mut figures = BTreeSet::new();
        let mut texts = 0;
        for step in &lesson.steps {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row");
                    assert!(!body.contains('—'), "an em dash");
                }
                Step::Figure { figure, .. } => {
                    texts = 0;
                    assert!(figure.id.starts_with("thr-"));
                    figures.insert(figure.id.clone());
                }
                Step::Question(q) => {
                    texts = 0;
                    assert!(!q.explain.contains('—') && !q.prompt.contains('—'));
                    if let Some(figure) = &q.figure {
                        assert!(figure.id.starts_with("thr-"));
                    }
                }
                Step::Do { .. } => texts = 0,
            }
        }
        assert_eq!(figures.len(), 4);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && numbers >= 3);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**") && body.contains("Next:"));
    }

    /// Every final value of the counter, over every order of steps.
    fn finals(race: &Race, seen: &mut BTreeSet<u64>) {
        if race.done() {
            seen.insert(race.counter);
            return;
        }
        let mut moved = false;
        for who in 0..2 {
            if race.can_step(who) {
                let mut next = race.clone();
                next.step(who);
                moved = true;
                finals(&next, seen);
            }
        }
        assert!(moved, "the race is stuck: {}", race.readout());
    }

    fn all_finals(sync: &str, rounds: usize) -> Vec<u64> {
        let race = Race::new(&fig("thr-race").set("sync", sync).set("rounds", rounds));
        let mut seen = BTreeSet::new();
        finals(&race, &mut seen);
        seen.into_iter().collect()
    }

    #[test]
    fn a_racy_counter_ends_anywhere_from_two_up() {
        assert_eq!(all_finals("none", 1), [1, 2]);
        assert_eq!(all_finals("none", 2), [2, 3, 4]);
        assert_eq!(all_finals("none", 3), [2, 3, 4, 5, 6]);
        // The lesson asks for the smallest after two increments each.
        assert_eq!(asked("smallest"), 2.0);
        // A mutex or an atomic leaves one result, whatever the order.
        for sync in ["mutex", "atomic"] {
            assert_eq!(all_finals(sync, 1), [2], "{sync}");
            assert_eq!(all_finals(sync, 2), [4], "{sync}");
        }
    }

    /// The orders of two threads of `steps` steps each: the lesson says
    /// 20 for three steps, of which 2 keep the threads apart.
    #[test]
    fn two_threads_of_three_steps_interleave_twenty_ways() {
        fn orders(race: &Race, right: &mut (u32, u32)) {
            if race.done() {
                right.0 += 1;
                right.1 += u32::from(race.counter == 2);
                return;
            }
            for who in 0..2 {
                if race.can_step(who) {
                    let mut next = race.clone();
                    next.step(who);
                    orders(&next, right);
                }
            }
        }
        let mut count = (0, 0);
        orders(&Race::new(&fig("thr-race")), &mut count);
        assert_eq!(count, (20, 2));
    }

    #[test]
    fn an_update_is_lost_when_both_load_first() {
        let (mut race, goal) = goal("lost");
        assert!(!race.reached(&goal));
        for id in ["a", "b", "a", "a", "b"] {
            race.act(&press(id));
        }
        assert!(!race.reached(&goal), "B has not stored yet");
        race.act(&hit("step:b"));
        assert!(race.reached(&goal), "{}", race.readout());
        assert!(race.reached("lost=1&waited=0&rounds=1"));
        assert!(race.readout().contains("1 of them lost"));
        let drawn = race.draw();
        assert!(drawn.contains("counter 1 after 2 increments: 1 lost"));
        assert!(drawn.contains("stores 1 over 1: an update is lost"));
        // One thread after the other is right.
        race.act(&press("reset"));
        for id in ["a", "a", "a", "b", "b", "b"] {
            race.act(&press(id));
        }
        assert!(race.reached("done=1&value=2&lost=0"));
        assert!(race.draw().contains("none lost"));
        // Nothing runs past the end.
        race.act(&press("a"));
        assert!(race.reached("value=2"));
    }

    #[test]
    fn four_increments_can_leave_two() {
        let mut race = Race::new(&fig("thr-race").set("rounds", 2));
        // A loads 0; B increments once; A stores its stale 1; B loads 1;
        // A increments once more; B stores 2.
        for id in ["a", "b", "b", "b", "a", "a", "b", "a", "a", "a", "b", "b"] {
            race.act(&press(id));
        }
        assert!(race.reached("done=1&value=2&lost=2"), "{}", race.readout());
        assert!(race.draw().contains("counter 2 after 4 increments: 2 lost"));
    }

    #[test]
    fn a_mutex_makes_the_second_thread_wait() {
        let mut race = Race::new(&fig("thr-race"));
        race.act(&choose("sync", 1));
        assert!(race.reached("sync=mutex") && race.draw().contains("the lock m"));
        race.act(&press("a"));
        race.act(&press("a"));
        assert!(race.draw().contains("held by A"));
        race.act(&press("b"));
        assert!(race.reached("waited=1"));
        assert!(race.readout().contains("thread B waits for the lock"));
        assert!(race.draw().contains("waits for the lock"));
        // B cannot move until A lets go.
        assert_eq!(race.controls()[2], button("b", "Step thread B", false));
        race.act(&press("b"));
        for _ in 0..3 {
            race.act(&press("a"));
        }
        assert!(race.reached("value=1"));
        for _ in 0..5 {
            race.act(&press("b"));
        }
        assert!(race.reached("done=1&value=2&lost=0"), "{}", race.readout());
        // An atomic is one step for each thread.
        race.act(&choose("sync", 2));
        assert!(race.draw().contains("fetch_add(1)"));
        race.act(&press("a"));
        race.act(&press("b"));
        assert!(race.reached("sync=atomic&done=1&value=2"));
        // A pick starts again.
        race.act(&choose("sync", 0));
        assert!(race.reached("sync=none&done=0&value=0"));
        assert!(race.draw().contains(r#"data-hit="step:a""#));
    }

    /// Whether some order of steps reaches a deadlock, and whether every
    /// order that does not can finish.
    fn explore(state: &Deadlock, found: &mut bool) {
        if state.deadlocked() {
            *found = true;
            return;
        }
        if state.done() {
            return;
        }
        let mut moved = false;
        for who in 0..2 {
            if state.can_step(who) {
                let mut next = state.clone();
                next.step(who);
                moved = true;
                explore(&next, found);
            }
        }
        assert!(moved, "stuck with no circle: {}", state.readout());
    }

    #[test]
    fn opposite_orders_can_deadlock_and_one_order_cannot() {
        let mut found = false;
        explore(&Deadlock::new(&fig("thr-deadlock")), &mut found);
        assert!(found, "opposite orders never deadlock");
        let mut found = false;
        explore(
            &Deadlock::new(&fig("thr-deadlock").set("order", "same")),
            &mut found,
        );
        assert!(!found, "one order deadlocks");
    }

    #[test]
    fn a_deadlock_is_reached_and_named() {
        let (mut locks, goal) = goal("deadlock");
        assert!(!locks.reached(&goal));
        locks.act(&press("t1"));
        locks.act(&press("t2"));
        locks.act(&hit("step:1"));
        assert!(!locks.reached(&goal), "one thread waits: not yet a circle");
        assert!(locks.draw().contains("One thread waits: no circle"));
        locks.act(&hit("step:2"));
        assert!(locks.reached(&goal), "{}", locks.readout());
        assert!(locks.reached("done=0&order=opposite&waited=1"));
        let drawn = locks.draw();
        assert!(drawn.contains("Deadlock"));
        assert!(drawn.contains("thread 1 waits for b, which thread 2 holds;"));
        assert!(drawn.contains("thread 2 waits for a, which thread 1 holds: a circle"));
        assert!(drawn.contains(">waits<") && drawn.contains(">held by<"));
        assert!(locks.readout().contains("This is a deadlock"));
        // Neither thread can take a step now.
        let controls = locks.controls();
        assert_eq!(controls[1], button("t1", "Step thread 1", false));
        assert_eq!(controls[2], button("t2", "Step thread 2", false));
        locks.act(&press("t1"));
        locks.act(&press("t2"));
        assert!(locks.reached(&goal));
        locks.act(&press("reset"));
        assert!(locks.reached("deadlock=0&done=0&waited=0"));
        // With luck the opposite orders finish too.
        for _ in 0..5 {
            locks.act(&press("t1"));
        }
        for _ in 0..5 {
            locks.act(&press("t2"));
        }
        assert!(locks.reached("done=1&deadlock=0&order=opposite&waited=0"));
        assert!(locks.draw().contains("Both threads have finished"));
    }

    #[test]
    fn one_order_lets_both_finish_after_a_wait() {
        let (mut locks, goal) = goal("ordered");
        assert!(!locks.reached(&goal));
        locks.act(&choose("order", 1));
        locks.act(&press("t1"));
        locks.act(&press("t2"));
        assert!(locks.reached("waited=1&deadlock=0"));
        assert!(
            locks
                .readout()
                .contains("thread 2 holds no lock and waits for a")
        );
        for _ in 0..4 {
            locks.act(&press("t1"));
        }
        assert!(!locks.reached(&goal));
        for _ in 0..5 {
            locks.act(&press("t2"));
        }
        assert!(locks.reached(&goal), "{}", locks.readout());
        // Finishing without a wait is not what was asked.
        locks.act(&press("reset"));
        for id in ["t1", "t2"] {
            for _ in 0..5 {
                locks.act(&press(id));
            }
        }
        assert!(locks.reached("done=1&order=same") && !locks.reached(&goal));
    }

    /// A whole run of the channel figure.
    fn ran(cap: usize, burst: usize) -> Pipe {
        let mut pipe = Pipe::new(&fig("thr-channel").set("cap", cap).set("burst", burst));
        play(&mut pipe);
        assert!(pipe.done());
        pipe
    }

    #[test]
    fn a_buffer_absorbs_a_burst_and_not_a_rate() {
        // Four every 12 ticks against one every 3: equal on average. The
        // smallest buffer that never blocks the sender is the one the
        // lesson's goal names.
        let smallest = (1..=8)
            .find(|cap| ran(*cap, 4).blocked == 0)
            .expect("some buffer is enough");
        assert_eq!(smallest, 3);
        let (_, goal) = goal("steady");
        assert!(goal.contains(&format!("cap={smallest}")));
        for cap in 1..=8 {
            let pipe = ran(cap, 4);
            assert_eq!(pipe.blocked == 0, cap >= smallest, "{cap}");
            // Nothing is made or lost on the way.
            let held = usize::from(pipe.busy.is_some());
            assert_eq!(pipe.sent, pipe.received + pipe.queue.len() + held);
            assert_eq!(pipe.history.len(), Pipe::TICKS);
        }
        // With room for the burst the pipeline runs at the common rate:
        // 4 items every 12 ticks, 16 sent in 48.
        assert_eq!(ran(3, 4).sent, 16);
        // Too small a buffer delays the sender, and so both sides.
        assert!(ran(1, 4).sent < 16 && ran(1, 4).idle > ran(3, 4).idle);
        // The chart's highest bar is the capacity that was needed.
        let peak = |pipe: &Pipe| pipe.history.iter().map(|beat| beat.waiting).max();
        assert_eq!(peak(&ran(8, 4)), Some(smallest));
        // Six every 12 ticks is more than the consumer's one in 3: every
        // buffer fills, and from capacity 2 up the throughput is the
        // consumer's, one item every 3 ticks.
        for cap in 1..=8 {
            let pipe = ran(cap, 6);
            assert!(pipe.blocked > 0, "{cap}");
            assert_eq!(peak(&pipe), Some(cap));
            if cap >= 2 {
                assert_eq!((pipe.received, pipe.idle), (Pipe::TICKS / 3, 0), "{cap}");
            }
        }
        let first = ran(8, 6).history.iter().position(|beat| beat.blocked);
        assert_eq!(first, Some(39), "the tick the lesson names");
    }

    #[test]
    fn the_channel_figure_steps_plays_and_starts_again() {
        let (mut pipe, goal) = goal("steady");
        assert!(pipe.readout().contains("none of the 48 ticks"));
        play(pipe.as_mut());
        assert!(pipe.reached("done=1&cap=1&burst=4") && !pipe.reached(&goal));
        pipe.act(&set("cap", 2.0));
        assert!(pipe.reached("tick=0&sent=0"), "a slider starts again");
        play(pipe.as_mut());
        assert!(!pipe.reached(&goal));
        pipe.act(&set("cap", 3.0));
        assert!(!pipe.reached(&goal), "not before it has run");
        play(pipe.as_mut());
        assert!(pipe.reached(&goal), "{}", pipe.readout());
        // More room is not the smallest.
        pipe.act(&set("cap", 8.0));
        play(pipe.as_mut());
        assert!(pipe.reached("done=1&blocked=0") && !pipe.reached(&goal));

        let mut pipe = Pipe::new(&fig("thr-channel"));
        for _ in 0..4 {
            pipe.act(&press("step"));
        }
        // Ticks 0 to 3 with capacity 2: three sent, the fourth refused.
        assert!(
            pipe.reached("tick=4&sent=3&blocked=1&received=1"),
            "{}",
            pipe.readout()
        );
        let drawn = pipe.draw();
        assert!(drawn.contains("sync_channel(2)") && drawn.contains("sender blocked: 1 tick<"));
        assert!(drawn.contains("producer") && drawn.contains("consumer"));
        assert!(drawn.contains("tick 4 of 48 · 3 sent · 1 received"));
        pipe.act(&press("play"));
        assert_eq!(pipe.ticking(), Some(220));
        pipe.act(&Action::Tick);
        pipe.act(&press("play"));
        assert_eq!(pipe.ticking(), None, "paused");
        pipe.act(&Action::Tick);
        assert!(pipe.reached("tick=5"));
        play(&mut pipe);
        pipe.act(&press("step"));
        pipe.act(&Action::Tick);
        assert!(pipe.reached("tick=48"), "nothing past the end");
        pipe.act(&press("play"));
        assert!(pipe.reached("tick=0&done=0"));
        pipe.act(&set("burst", 6.0));
        assert!(pipe.reached("burst=6") && pipe.draw().contains("offered 0.5 a tick"));
    }

    #[test]
    fn a_lock_caps_a_pool_at_one_over_its_share() {
        let alone = Schedule::alone();
        assert_eq!(alone, 3);
        for workers in 1..=8 {
            for locked in Pool::LOCKED {
                let run = Schedule::run(workers, locked);
                // In step, the pool does what its workers or its lock
                // allow, whichever is less.
                let by_lock = (Schedule::SPAN - Schedule::FROM)
                    .checked_div(locked)
                    .unwrap_or(usize::MAX);
                assert_eq!(
                    run.tasks(),
                    (workers * alone).min(by_lock),
                    "{workers} workers, {locked} locked"
                );
                for row in &run.cells {
                    assert_eq!(row.len(), Schedule::SPAN);
                }
                // Never two workers in the critical section at once.
                for tick in 0..Schedule::SPAN {
                    let inside = run.cells.iter().filter(|r| r[tick] == Cell::Locked).count();
                    assert!(inside <= 1, "{workers} workers, tick {tick}");
                }
                // Nobody waits when the lock is asked for less than all
                // the time.
                if workers * locked <= Schedule::TASK {
                    assert_eq!(run.spent(Cell::Waiting), 0, "{workers}, {locked}");
                }
            }
        }
        // The lesson's question: 2 ticks of 8 under the lock.
        let most = (1..=8)
            .map(|workers| Schedule::run(workers, 2).tasks())
            .max()
            .expect("eight runs");
        assert_eq!(most as f64 / alone as f64, asked("ceiling"));
        // And the comparison its explanation makes with Amdahl's formula.
        let amdahl = 1.0 / (0.25 + 0.75 / 4.0);
        assert_eq!(format!("{amdahl:.2}"), "2.29");
    }

    #[test]
    fn the_pool_figure_shows_the_limit() {
        let mut pool = Pool::new(&fig("thr-pool").set("workers", 2).set("locked", 2));
        assert!(pool.reached("workers=2&locked=2&tasks=6&waiting=0"));
        assert!(pool.draw().contains("6 tasks in 24 ticks · 2× one worker"));
        pool.act(&set("workers", 4.0));
        assert!(pool.reached("tasks=12&speedup_min=4&waiting=0"));
        pool.act(&set("workers", 5.0));
        assert!(pool.reached("tasks=12&waiting=1") && !pool.reached("speedup_min=5"));
        let drawn = pool.draw();
        assert!(drawn.contains("12 tasks in 24 ticks · 4× one worker"));
        assert!(drawn.contains("the lock allows 8 ÷ 2 = 4×"));
        assert!(drawn.contains("workers wait 20% of their time"));
        assert!(drawn.contains("w5") && !drawn.contains("w6"));
        assert!(drawn.contains("holds the lock") && drawn.contains("lf-fill-bad"));
        assert!(pool.readout().contains("the lock is held 100% of the time"));
        // The whole task under the lock: eight workers do one's work.
        pool.act(&set("workers", 8.0));
        pool.act(&set("locked", 4.0));
        assert!(pool.reached("locked=8&tasks=3"));
        assert!(pool.draw().contains("all 8 ticks holding the lock"));
        assert!(pool.draw().contains("3 tasks in 24 ticks · 1× one worker"));
        // No lock: every worker counts.
        pool.act(&set("locked", 0.0));
        assert!(pool.reached("locked=0&tasks=24&speedup_min=8&waiting=0"));
        assert!(pool.draw().contains("no lock, so no limit"));
        // A parameter between two stops takes the next one up.
        assert!(Pool::new(&fig("thr-pool").set("locked", 3)).reached("locked=4"));
    }

    #[test]
    fn the_numbers_in_the_lesson_are_computed() {
        // The time until a buffer is full: its size over the difference
        // of the rates.
        let (into, out, room) = (8.0 * 50.0, 320.0, 64.0);
        assert_eq!(room / (into - out), asked("fill"));
        // Stacks of 2 MiB each.
        assert_eq!(1000.0 * 2.0, asked("stacks"));
        let text: String = lesson()
            .steps
            .iter()
            .map(|step| match step {
                Step::Text { body } => body.clone(),
                Step::Question(q) => q.explain.clone(),
                _ => String::new(),
            })
            .collect();
        // A thread for each small task: 10 000 starts of 50 µs, in
        // seconds, against the work.
        let (starts_us, work_us) = (10_000 * 50, 10_000 * 5);
        assert_eq!((starts_us, work_us), (500_000, 50_000));
        assert!(text.contains("10 000 × 50 µs = 0.5 s") && text.contains("0.05 s of work"));
        // A quota of 2 CPUs is 200 ms of CPU time in each 100 ms.
        let burnt = 200.0_f64 / 64.0;
        assert_eq!(burnt.round(), 3.0);
        assert!(text.contains("200 ÷ 64 ≈ 3 ms") && text.contains("the other 97 ms"));
        // 16 KiB touched by each of 1 000 threads.
        assert_eq!(crate::kit::bytes(1000.0 * 16.0 * 1024.0), "15.6 MiB");
        assert!(text.contains("about 16 MiB"));
        // The fill question's explanation.
        assert!(text.contains("64 ÷ 80 = 0.8 s"));
        assert_eq!((into - out) / into, 0.2, "a fifth of the time blocked");
        assert_eq!(320.0 / 400.0, 0.8, "a GPU at 80%");
    }
}
