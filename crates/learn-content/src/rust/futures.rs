//! Async: futures and executors.
//!
//! Its figures: what ten thousand connections cost as threads and as
//! tasks, an `async fn` as the state machine it is compiled to, one
//! executor thread running three tasks, and a `select!` that drops a
//! half-finished read.
//!
//! The sizes and messages quoted in the text were taken from rustc 1.99.1
//! on AArch64 Linux, and the Tokio behaviour from Tokio 1.54.1.

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![futures()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "async-memory" => Box::new(Memory::new(spec)),
        "async-machine" => Box::new(Machine::new(spec)),
        "async-executor" => Box::new(Executor::new(spec)),
        "async-select" => Box::new(Select::new(spec)),
        _ => return None,
    })
}

fn futures() -> Lesson {
    Lesson::new("rust", "futures", "Async: futures and executors", 16)
        .summary("Say what a future, a waker and an executor are, predict what a blocking call does to every task on a thread, and choose between join!, spawn and select! knowing what each one drops.")
        .text(
            "A model server, an API gateway, a client pulling ten thousand Parquet objects from object storage: each holds many connections, and at any moment nearly all of them are waiting, for the network, for a disk, for the GPU's batch queue.

The threads lesson gave you one way to wait: a thread per connection, each blocked in `read`. Up to a few thousand connections it is the simplest design, and often the right one. It has two costs that grow with the count:

- **Memory.** A spawned Rust thread reserves a 2 MiB stack (the layout lesson). The reservation is address space, not RAM: only the pages the thread has touched are backed by memory (the virtual memory lesson). An idle thread still touches about 8 KiB of its stack, a working one every page its deepest call ever reached, and the kernel keeps a 16 KiB stack of its own for each thread, which is never swapped out.
- **Switching.** When a packet arrives the kernel must wake that connection's thread: a context switch (the processes lesson), which costs a microsecond or more plus the cache misses that follow, and ten thousand threads make work for the scheduler.

The other design uses a few threads. Each asks the kernel one question, *which of these ten thousand sockets are ready?*, which is what `epoll_wait` answers (the system calls lesson), and then runs each ready connection's work until it would have to wait again. A connection is then not a thread but a small value that remembers where it stopped: a **task**. This lesson is about how Rust builds that value, and what runs it.",
        )
        .figure(
            fig("async-memory"),
            "One connection on the left, all of them on the right, on a scale where each mark is 1 024 times the one before. Take the connections up to a million, then give each a task in place of a thread.",
        )
        .about(
            "reserved",
            "A server spawns one thread per connection, each with Rust's default stack of 2 MiB. How much address space do the stacks of 10 000 threads reserve, in GiB?",
            19.5,
            0.6,
            "GiB",
            "10 000 × 2 MiB = 20 000 MiB, and 20 000 ÷ 1 024 = 19.5 GiB. That is more than the RAM of many servers, and the process still starts: reserved is not touched. What it does use up is the memory the threads touch, and the limits on a process's threads and mappings. The stack size is a choice: `std::thread::Builder::new().stack_size(256 * 1024)` reserves an eighth of it, at the price of an overflow if a call chain goes deeper than you planned.",
        )
        .hint("Multiply, then turn MiB into GiB: 1 GiB is 1 024 MiB.")
        .goal(
            "under100",
            "Ten thousand connections, a thread each. Change what you must so that they touch less than 100 MiB of memory.",
            fig("async-memory").set("conns", 10000),
            "conns=10000&touched_max=100",
            "No stack setting gets there with threads: even an idle one touches about 8 KiB of stack and has its 16 KiB kernel stack, so 10 000 of them cost 10 000 × 24 KiB = 234 MiB, and threads that do work touch more. A task is a heap allocation holding about 100 bytes of Tokio's bookkeeping and the future itself, rounded up to a multiple of 128 bytes: 128 bytes for an empty future, in effect 128 bytes on top of a small one. With a 1 KiB future that is 10 000 × 1 152 bytes, 11 MiB.

A task is not small by decree, though. Slide the future up to 16 KiB and the same 10 000 tasks touch 157.5 MiB. What decides a future's size is the next thing to understand.",
        )
        .hint("Try the stack slider first, and read the total. Then change what each connection gets.")
        .text(
            "In Rust a piece of work that may have to wait is a **future**: a value of a type that implements one trait, with one method.

```rust
pub trait Future {
    type Output;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output>;
}

pub enum Poll<T> {
    Ready(T),
    Pending,
}
```

`poll` means: *run as far as you can without waiting*. It returns `Ready(value)` when the work is finished, and `Pending` when it has reached something that is not there yet. Either way it returns quickly; it never blocks. (`Pin` and `Context` get their turn below.)

Calling an `async fn` runs none of its body. It builds the future and returns it, and the body runs only inside `poll`. Futures are **lazy**:

```rust
async fn hello() {
    println!(\"hello\");
}

fn main() {
    hello();
    println!(\"end of main\");
}
```

This prints only `end of main`, and rustc says why:

```
warning: unused implementer of `Future` that must be used
 --> main.rs:6:5
  |
6 |     hello();
  |     ^^^^^^^
  |
  = note: futures do nothing unless you `.await` or poll them
```

Python agrees so far: calling a coroutine function gives a coroutine object and runs nothing, and its warning reads `coroutine 'hello' was never awaited`.",
        )
        .text(
            "What is that value? The compiler turns every `async fn` into a **state machine**: an enum with a variant for the start, one for each `.await`, and one for the end. A variant holds the variables that are alive across that wait. They cannot stay in a stack frame, because `poll` returns to its caller each time and its frame is gone.

```rust
async fn handle(conn: &Conn) -> usize {
    let mut head = [0u8; 16];
    conn.read(&mut head).await; // await 1
    let mut body = vec![0u8; head[0] as usize];
    conn.read(&mut body).await; // await 2
    body.len()
}
```

`conn.read(buf)` returns a small future of its own, a reference to the connection and one to the buffer, 24 bytes, which is `Ready` once bytes have arrived. `.await` means: poll that inner future; if it says `Pending`, note where we are and return `Pending` too; if it says `Ready`, carry on. So one call of `poll` runs from wherever the machine stands to the next thing that is not ready.

An enum is as large as its largest variant (the layout lesson), so a future is as large as its fattest wait. At await 2 this one holds `head` (16 bytes, still in scope), `body` (a `Vec`: 24 bytes here, its contents on the heap) and the read future (24 bytes): 64 bytes. With the argument, a tag and padding, `size_of_val(&handle(&conn))` is 88 with rustc 1.99. Make `head` a `[u8; 8192]` and it is 8 264: **whatever lives across an `.await` is inside the future**.",
        )
        .figure(
            fig("async-machine"),
            "`handle` as the state machine it is compiled to. Press Poll before any bytes have arrived, and then again: the second poll changes nothing. Let bytes arrive and poll on. Then change what `head` is and watch the size.",
        )
        .number(
            "polls",
            "A fresh `handle` future. The bytes of the head are already in the socket when it is polled for the first time; the bytes of the body arrive later, and the executor polls only when the future has been woken. How many times is `poll` called, counting the call that returns `Ready`?",
            2.0,
            "polls",
            "Two. The first poll starts the body of the function, finds the head already there at await 1, so it does not stop, runs on to await 2, finds nothing and returns `Pending`. When the body's bytes arrive the future is woken, and the second poll reads them and runs to the end: `Ready`. Three is the tempting answer, one poll for each stretch of code, but a poll never stops at an `.await` whose future is ready.",
        )
        .with(fig("async-machine").set("arrived", 1))
        .hint("A poll runs until it meets something that is not ready. Is the first read ready?")
        .goal(
            "onepoll",
            "Make the future return `Ready` from its very first poll.",
            fig("async-machine"),
            "state=ready&polls=1",
            "Let both lots of bytes arrive first. Then each read is `Ready` the moment it is polled, neither `.await` suspends, and one call of `poll` runs the whole function. An `.await` is a place where a task *may* give up its thread, not a place where it must. Keep that in mind for the stall a few steps on: a loop that only ever awaits things that are ready never gives the thread back.",
        )
        .hint("Poll runs through every await that is ready. What has to be true of both reads before you press Poll?")
        .text(
            "Who calls `poll`? An **executor**: a loop that owns the top-level futures, called **tasks**, and a queue of the tasks that are ready to be polled. It takes a task from the queue and polls it once. If the answer is `Pending` the task is simply not in the queue any more, and the executor moves on. It does not poll again on a guess: the wasted poll you made in the figure is exactly what it avoids.

So something must put the task back when its bytes arrive. That is the **waker**, which travels in the `cx` argument of `poll`. A future that returns `Pending` first leaves a clone of `cx.waker()` with whatever it is waiting for. For a socket that is the runtime's **reactor**, which registers the socket with `epoll` and keeps the waker beside it. When `epoll_wait` reports the socket readable, the reactor calls `waker.wake()`, and all `wake` does is push the task back on the ready queue. The contract of `poll` in one line: *return `Pending` only after arranging for `wake` to be called*.

The smallest executor runs one future on the current thread, and its ready queue is the thread itself, asleep or awake. This is complete, and needs only `std`:

```rust
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, Thread};

struct ThreadWaker(Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(fut: F) -> F::Output {
    let mut fut = pin!(fut);
    let waker = Waker::from(Arc::new(ThreadWaker(thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(out) => return out,
            Poll::Pending => thread::park(),
        }
    }
}
```

`thread::park()` sleeps until someone calls `unpark()`, and an `unpark` that comes first is remembered, so a wake that lands between the poll and the park is not lost. You write this yourself in the lab, with a future to feed it. Tokio's executor is the same loop with a real queue, a worker thread per core and a reactor.",
        )
        .order(
            "wake",
            "A task reads from a socket that has no bytes yet. Put what happens in order.",
            &[
                "The executor takes the task from the ready queue and polls it",
                "The read future leaves the task's waker with the reactor and returns `Pending`",
                "The executor polls other tasks, or sleeps in `epoll_wait`",
                "Bytes arrive, and `epoll_wait` reports the socket readable",
                "The reactor calls `wake()`: the task is back on the ready queue",
                "The executor polls the task again, and this time the read is `Ready`",
            ],
            "Between the `Pending` and the `wake()` the task costs nothing but its bytes: no thread is parked for it and nobody polls it. The waker is the only link back, which is why a future that returns `Pending` without storing it hangs for ever, and why a hand-written future is the place async bugs of that kind live.",
        )
        .text(
            "Notice what is missing: nothing can interrupt a task. The kernel **pre-empts** a thread when its time slice ends (the processes lesson). An executor cannot: a task keeps its thread from the moment `poll` is called until it reaches an `.await` that is not ready. Scheduling is **co-operative**.

So one task that does not return starves every other task on that thread. Two things do it:

- a **blocking call**: `std::thread::sleep`, `std::fs::read`, a synchronous database driver, a `std::sync::Mutex` that someone holds for long. The thread sleeps in the kernel, inside `poll`;
- a **long computation**: parsing a 200 MB JSON body, hashing a password, tokenizing a large batch.

The ways out:

- `tokio::task::spawn_blocking(|| work())` runs the closure on a separate pool of threads kept for the purpose and returns a handle to `.await`. It is meant for blocking calls that finish; for heavy computation a Rayon pool with a channel back does the same job with one thread per core;
- `tokio::task::yield_now().await` inside a long loop returns `Pending` once and hands its waker to the scheduler, which wakes it after the other ready tasks have had their turn. It bounds the stall to one slice of the work. It does not take the work off the thread.

Measured with Tokio 1.54 on one thread of a small ARM server: while another task sat in `std::thread::sleep` for 50 ms, a task's `sleep(Duration::from_millis(5)).await` took 50 ms. With the same call inside `spawn_blocking` it took 6 ms.",
        )
        .figure(
            fig("async-executor"),
            "One executor thread and three tasks. A and B wake every few milliseconds and need the thread for 1 or 2 ms. At 20 ms a request gives C 50 ms of work. Play it, and read how long a woken task had to wait for the thread.",
        )
        .number(
            "stall",
            "A server on one executor thread receives 1 000 requests a second, evenly spaced. One handler makes a blocking call that takes 50 ms. How many requests arrive while the thread is stuck in it?",
            50.0,
            "requests",
            "1 000 a second is one every millisecond, so 50 arrive in 50 ms, and the first of them waits nearly the whole 50 ms before a single line of its handler runs. The damage outlasts the call: if a request needs 0.5 ms of the thread, the server can do 2 000 a second, so with 1 000 a second still arriving it works the queue down by 1 000 a second, and the 50 take another 50 ms to clear. One blocking call, a tenth of a second of bad latency for a hundred requests.",
        )
        .hint("How many milliseconds apart do the requests arrive?")
        .goal(
            "offload",
            "C's 50 ms of work must still be done. Make a full run end with no task having waited more than 5 ms for the thread.",
            fig("async-executor"),
            "done=1&worst_max=5",
            "Inline, C's poll runs from 20 to 70 ms and A, woken at 22 ms, waits 48 ms. With `yield_now` every 10 ms the others get in between the slices and the worst wait falls to 8 ms: better, but bounded by the slice, and C now finishes later because it keeps giving way. With `spawn_blocking` C's poll takes 1 ms to hand the work to a pool thread, and the worst wait is 1 ms, the time A and B spend behind each other. The work runs beside the executor instead of on it, which needs a second core to be a real gain.",
        )
        .hint("Try each way of doing C's work and play the run to the end. Which one takes the work off the executor thread?")
        .text(
            "Two rules the compiler enforces on futures, and where they come from.

**`Pin`.** Look at await 1 in `handle`: the read future holds `&mut head`, and `head` is stored in the same state machine. The future contains a pointer into itself. An ordinary move copies the bytes to a new address (the ownership lesson), and that pointer would go on aiming at the old one. So `poll` takes `Pin<&mut Self>`: a pointer wrapped in a promise that the value will not be moved again before it is dropped. Before its first poll a future has no such pointers and moves freely, which is why you can return one, store it or hand it to `spawn`.

You meet `Pin` in three places. `pin!(fut)` pins a future in the current stack frame, as `block_on` did. `Box::pin(fut)` pins it on the heap, and `Pin<Box<dyn Future<Output = T> + Send>>` is how a future is stored when its type has to be erased. Most types are `Unpin`, and for them `Pin` restricts nothing. The futures that `async fn` and async blocks build are not, whatever they hold, and the compiler error that a future `cannot be unpinned` is cured by one of the first two.

**`Send`.** Tokio's default runtime has a worker thread per core, and an idle worker steals ready tasks from a busy one (the threads lesson), so a task can stop at an `.await` on one thread and carry on on another. `tokio::spawn` therefore asks for `F: Future + Send + 'static`. A future is `Send` when everything it holds across an `.await` is, since that is what is stored in the state machine:

```rust
spawn(async {
    let count = Rc::new(1);
    let n = fetch().await;
    println!(\"{}\", *count + n);
});
```

```
error: future cannot be sent between threads safely
   = help: within `{async block@main.rs:10:11: 10:16}`, the trait `Send` is not implemented for `Rc<u32>`
note: future is not `Send` as this value is used across an await
   |
11 |         let count = Rc::new(1);
   |             ----- has type `Rc<u32>` which is not `Send`
12 |         let n = fetch().await;
   |                         ^^^^^ await occurs here, with `count` maybe used later
```

(Shortened. The `spawn` compiled here is a plain function with the bound Tokio's has.) The usual offenders are `Rc`, a `RefCell` borrow and a `std::sync::MutexGuard`. A guard held across an `.await` is a bug in its own right as well: the task may sleep for seconds with the lock held. The cure is to end the value's scope before the `.await`, with a block. With rustc 1.99 a bare `drop(count)` before the await does not satisfy this check.",
        )
        .multi(
            "send",
            "Each line is the body of an `async move` block given to `tokio::spawn` on the multi-threaded runtime. `fetch()` is an async function returning a `u32`, and `total` is an `Arc<std::sync::Mutex<u32>>`. Tick every one that compiles.",
            &[
                "let c = Arc::new(1); let n = fetch().await; println!(\"{}\", *c + n);",
                "let c = Rc::new(1); let n = fetch().await; println!(\"{}\", *c + n);",
                "let first = { let c = Rc::new(1); *c }; let n = fetch().await; println!(\"{}\", first + n);",
                "let mut g = total.lock().unwrap(); *g += fetch().await;",
                "let n = fetch().await; *total.lock().unwrap() += n;",
            ],
            &[0, 2, 4],
            "What matters is what is alive across the `.await`. In the first it is an `Arc`, which is `Send`. In the second it is an `Rc`, which is not: the error above. In the third the `Rc` lives and dies inside the block, before the await, and only a `u32` crosses it. In the fourth the `MutexGuard` is alive while `fetch()` is awaited, and a guard is not `Send` (some systems require a lock to be released by the thread that took it). In the fifth the lock is taken after the await and released at the end of the statement, so the future holds no guard at any wait. All five were compiled against that bound to check.",
        )
        .hint("For each one, list the variables that are created before the `.await` and still in scope after it.")
        .text(
            "**Tokio** is the runtime most Rust services are built on: the executor, the reactor (over `epoll` on Linux and `kqueue` on macOS), timers, and async versions of sockets, channels and locks. The pieces you will use every day:

```rust
use std::time::Duration;

async fn fetch(name: &'static str) -> u32 {
    tokio::time::sleep(Duration::from_millis(100)).await;
    name.len() as u32
}

#[tokio::main]
async fn main() {
    // A new task: it starts now, on any worker thread.
    let job = tokio::spawn(fetch(\"a\"));

    // Two futures inside this task, polled in turn: done when both are.
    let (b, c) = tokio::join!(fetch(\"b\"), fetch(\"c\"));

    // Give up after two seconds: the inner future is dropped.
    let d = tokio::time::timeout(Duration::from_secs(2), fetch(\"d\")).await;

    let a = job.await.unwrap();
    println!(\"{a} {b} {c} {d:?}\");
}
```

`spawn` is the one that makes a task: the unit the executor schedules, and the only one of the three that can run in parallel with its parent. `join!` makes no task. It builds one bigger future that holds the others, so they wait at the same time but never run at the same time.

Awaiting in sequence is waiting in sequence. Nothing about `async` makes two requests overlap; `join!` or `spawn` does.

For backpressure the tool is the one the threads lesson used, in its async form: `tokio::sync::mpsc::channel(100)` holds at most 100 messages, and `tx.send(msg).await` waits while it is full, so a fast producer is slowed to the consumer's pace instead of filling memory.",
        )
        .about(
            "join",
            "`fetch` takes 100 ms, nearly all of it spent waiting for the network. Three calls awaited one after another take about 300 ms. About how long does `tokio::join!(fetch(\"a\"), fetch(\"b\"), fetch(\"c\"))` take, in ms?",
            100.0,
            10.0,
            "ms",
            "About 100 ms: the three waits overlap, and the whole is as long as the longest. Measured with Tokio on a small server, 308 ms in turn against 103 ms with the three spawned as tasks (`join!` overlaps the waits in the same way); Python's `asyncio.gather` gave 301 ms against 100 ms on the same machine. The gain is in the waiting only. Were each call 100 ms of computation, `join!` would still take 300 ms, because the three share one task and so one thread; only `spawn` on a runtime with several workers, or a thread pool, runs them at once.",
        )
        .hint("What are the three futures doing for most of those 100 ms, and does one of them waiting stop another?")
        .text(
            "The third combinator races futures:

```rust
loop {
    tokio::select! {
        msg = read_msg(&mut sock) => handle(msg?),
        _ = ticker.tick() => report(),
    }
}
```

`select!` polls its branches inside the current task, runs the handler of the first that is ready, and **drops the others**. That is all cancellation is in Rust: a future is cancelled by dropping it. Its destructors run (the errors lesson), so buffers are freed and locks released, but none of its remaining code does: it stops for good at the `.await` it was suspended on. `timeout` cancels in the same way. A spawned task is the exception: dropping its `JoinHandle` only lets it go on alone, and `abort()` is what cancels it.

Whatever the dropped future had done *halfway* goes with it. Say `read_msg` reads a 4-byte message into a buffer of its own with `read_exact`: the buffer and the count of bytes filled so far both live inside `read_msg`'s future. If the ticker fires when two bytes have been taken, those two have left the socket and now vanish, and the next `read_msg` starts in the middle of a message. A future is **cancel safe** when dropping it unfinished and making a fresh one loses nothing. Tokio's documentation says which of its own are: `mpsc::Receiver::recv` and `AsyncReadExt::read` are cancel safe; `read_exact` and `write_all` are not.

Python differs here. `task.cancel()` raises `CancelledError` inside the coroutine at its `await`, so the coroutine can catch it and its `finally` blocks run. A Rust future gets no such notice, only its `Drop`.",
        )
        .figure(
            fig("async-select"),
            "You are the network and the clock. Let 2 bytes arrive, fire the timer, then let the rest arrive, and read what was handled. Then choose another home for the half-read bytes and press the same again.",
        )
        .goal(
            "safe",
            "Get all three messages handled intact, in a run where the timer fires at least once while a message is half read.",
            fig("async-select"),
            "intact=3&cancels_min=1",
            "With the bytes in the future it cannot be done: one timer at the wrong moment drops two bytes, and every later message is read out of step, for good. The repair is to keep the progress where the drop cannot reach it. Either read with the cancel-safe `sock.read(&mut msg[filled..])` and keep `msg` and `filled` in the loop, outside any future; or give the socket to a reader task that calls `read_exact` undisturbed and sends whole messages down an `mpsc` channel, and select on `rx.recv()`. In both, the timer still wins its race and a future is still dropped. It just holds nothing that matters.",
        )
        .hint("Pick a home for the bytes that is not the future. Then: bytes, timer, and bytes until the stream ends.")
        .text(
            "**Where async belongs.** Anything that waits on many things at once: a server with thousands of connections, a client fetching thousands of objects from S3-compatible storage, a proxy in front of model replicas. The work per event is small and the waiting is long, so tasks of a kilobyte beat threads of megabytes.

**Where it does not.** Work that computes: decoding Parquet, tokenizing, matrix arithmetic. A task that computes is not waiting, so an executor has nothing to interleave, and it starves its neighbours. Use threads or Rayon (the threads lesson) and join the two worlds with `spawn_blocking` or a channel. A program with a handful of connections does not need async either: threads are simpler to read and to debug.

**Against Python.** `asyncio` is the same design: a coroutine is a lazy state machine, the event loop is an executor with a reactor on `epoll`, `await` is the only place a task can be switched out, and a blocking call stalls everything (its `spawn_blocking` is `asyncio.to_thread`). The differences are in the costs. An asyncio loop runs on one thread and never uses a second core; Tokio runs tasks on all of them, which is why it demands `Send`. A Rust future is one value of known size, with no allocation per `.await` and a poll that is a plain function call, so each event costs far less. For a service that spends its life waiting on a database, asyncio is often enough. When the processor time per request or the memory per connection matters, Rust earns its place.",
        )
        .text(
            "**What you can do now**

- Estimate what N connections cost as threads (reserved against touched) and as tasks.
- Read an `async fn` as a state machine, say what it holds at each `.await`, and predict how many polls it takes.
- Explain how a waker gets a pending task back on the ready queue, and write `block_on` with `std` alone.
- Spot the blocking call or long computation in async code, say what it does to the other tasks, and move it.
- Read a \"future is not `Send`\" error, choose between `spawn`, `join!` and `select!`, and judge whether a branch is cancel safe.

Next: the lab, where the compiler is your pair and you write this executor yourself, and then the build: an allocator, a thread pool and a lock-free queue.",
        )
}

/// A slider's value as one of `count` stops.
fn stop(value: f64, count: usize) -> usize {
    if value.is_nan() {
        return 0;
    }
    value.round().clamp(0.0, (count - 1) as f64) as usize
}

/// The stop nearest to `want`.
fn nearest(stops: &[u64], want: i64) -> usize {
    stops
        .iter()
        .enumerate()
        .min_by_key(|(_, stop)| (i128::from(**stop) - i128::from(want)).abs())
        .map_or(0, |(at, _)| at)
}

// What ten thousand connections cost.

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;

/// The stack a spawned Rust thread reserves by default.
const STACK_RESERVED: u64 = 2 * MIB;
/// The kernel's own stack for each thread, on x86-64 and AArch64 Linux.
const KERNEL_STACK: u64 = 16 * KIB;
/// What Tokio 1.54 allocates for a task beside its future: spawning an
/// empty future made one allocation of 128 bytes, and one holding 1 KiB
/// across an await one of 1 152.
const TASK_HEADER: u64 = 128;

/// The stops of the three sliders.
const CONNS: [u64; 5] = [100, 1_000, 10_000, 100_000, 1_000_000];
/// A thread's touched stack, in KiB. An idle Rust thread measured 8.
const STACKS: [u64; 6] = [8, 16, 32, 64, 128, 256];
/// A task's future, in bytes.
const FUTURES: [u64; 9] = [128, 256, 512, 1024, 2048, 4096, 8192, 16_384, 65_536];

/// The address space reserved and the memory touched, in bytes, by
/// `conns` connections with a thread each that touches `stack` bytes of
/// its stack.
pub fn threads_memory(conns: u64, stack: u64) -> (u64, u64) {
    (conns * STACK_RESERVED, conns * (stack + KERNEL_STACK))
}

/// The same for a task each, with a future of `future` bytes, on one
/// thread that touches `stack` bytes of its stack.
pub fn tasks_memory(conns: u64, future: u64, stack: u64) -> (u64, u64) {
    let tasks = conns * (TASK_HEADER + future);
    (tasks + STACK_RESERVED, tasks + stack + KERNEL_STACK)
}

/// Connections, each a thread or each a task: reserved and touched memory.
#[derive(Clone, Debug)]
pub struct Memory {
    /// Which of [`CONNS`], [`STACKS`] and [`FUTURES`].
    conns: usize,
    stack: usize,
    future: usize,
    /// A task each, and not a thread each.
    tasks: bool,
}

impl Memory {
    /// `conns` connections, `model` `thread` or `task`, `stack` KiB of
    /// stack touched by a thread, `future` bytes in a task's future (the
    /// nearest stop of each slider is taken).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            conns: nearest(&CONNS, spec.whole("conns", 1000)),
            stack: nearest(&STACKS, spec.whole("stack", 16)),
            future: nearest(&FUTURES, spec.whole("future", 1024)),
            tasks: spec.text("model", "thread") == "task",
        }
    }

    fn count(&self) -> u64 {
        CONNS[self.conns]
    }

    fn stack_bytes(&self) -> u64 {
        STACKS[self.stack] * KIB
    }

    fn future_bytes(&self) -> u64 {
        FUTURES[self.future]
    }

    /// Reserved and touched bytes, with a task each or a thread each.
    fn memory(&self, tasks: bool) -> (u64, u64) {
        if tasks {
            tasks_memory(self.count(), self.future_bytes(), self.stack_bytes())
        } else {
            threads_memory(self.count(), self.stack_bytes())
        }
    }

    fn reserved(&self) -> u64 {
        self.memory(self.tasks).0
    }

    fn touched(&self) -> u64 {
        self.memory(self.tasks).1
    }

    /// The sum that gives the touched memory.
    fn sum(&self) -> String {
        if self.tasks {
            format!(
                "{} × ({} + {}) + one thread = {}",
                grouped(self.count().into()),
                size(TASK_HEADER),
                size(self.future_bytes()),
                size(self.touched())
            )
        } else {
            format!(
                "{} × ({} of stack + {} in the kernel) = {}",
                grouped(self.count().into()),
                size(self.stack_bytes()),
                size(KERNEL_STACK),
                size(self.touched())
            )
        }
    }

    fn draw_one(&self, svg: &mut Svg) {
        svg.text((8.0, 36.0), "lf-small lf-bold", "One connection");
        if self.tasks {
            svg.rect((8.0, 46.0, 46.0, 24.0), 4.0, "lf-fill-warn");
            svg.text((31.0, 62.0), "lf-mid lf-small", "task");
            svg.text(
                (62.0, 54.0),
                "lf-small",
                &format!("{} header", size(TASK_HEADER)),
            );
            svg.text(
                (62.0, 68.0),
                "lf-small",
                &format!("+ {} future", size(self.future_bytes())),
            );
            svg.text((62.0, 84.0), "lf-small lf-muted", "one heap allocation");
            svg.rect((8.0, 104.0, 46.0, 88.0), 4.0, "lf-box");
            svg.text((31.0, 152.0), "lf-mid lf-small lf-muted", "stack");
            svg.text((62.0, 132.0), "lf-small", "one thread");
            svg.text((62.0, 146.0), "lf-small", "polls them all");
            svg.text((62.0, 162.0), "lf-small lf-muted", "its stack: 2 MiB");
        } else {
            // The reservation, with the touched part to scale at its top.
            let (top, height) = (46.0, 124.0);
            svg.rect((8.0, top, 46.0, height), 4.0, "lf-box");
            let touched = (height * self.stack_bytes() as f64 / STACK_RESERVED as f64).max(2.0);
            svg.rect((8.0, top, 46.0, touched), 1.0, "lf-fill-warn");
            svg.text((31.0, 116.0), "lf-mid lf-small lf-muted", "stack");
            svg.text((62.0, 58.0), "lf-small", "2 MiB reserved");
            svg.text(
                (62.0, 74.0),
                "lf-small lf-warn",
                &format!("{} touched:", size(self.stack_bytes())),
            );
            svg.text((62.0, 88.0), "lf-small lf-muted", "the strip, to scale");
            svg.rect((8.0, 178.0, 46.0, 16.0), 3.0, "lf-c4");
            svg.text((62.0, 184.0), "lf-small", "kernel stack");
            svg.text((62.0, 197.0), "lf-small", &size(KERNEL_STACK));
        }
    }

    fn draw_all(&self, svg: &mut Svg) {
        // Bars on a scale of doublings, from 32 KiB to 2 TiB.
        let (left, width) = (186.0, 204.0);
        let at = |count: u64| {
            let doublings = (count.max(1) as f64).log2();
            left + width * ((doublings - 15.0) / 26.0).clamp(0.0, 1.0)
        };
        svg.text((left, 36.0), "lf-small lf-bold", "All of them");
        // The marks run through the bars only: each stops short of the
        // line of text that names the next row.
        const BANDS: [(f64, f64); 3] = [(60.0, 86.0), (102.0, 128.0), (144.0, 168.0)];
        for (name, mark) in [("1 MiB", MIB), ("1 GiB", 1024 * MIB), ("1 TiB", MIB * MIB)] {
            for (from, to) in BANDS {
                svg.line((at(mark), from), (at(mark), to), "lf-rule");
            }
            svg.text((at(mark), 180.0), "lf-mid lf-tiny lf-muted", name);
        }
        let bound = at(100 * MIB);
        for (row, (from, to)) in BANDS.into_iter().enumerate() {
            let to = if row == 2 { 184.0 } else { to };
            svg.line((bound, from), (bound, to), "lf-line lf-thin lf-dash");
        }
        svg.text((bound, 196.0), "lf-mid lf-tiny", "100 MiB");
        let (reserved, touched) = self.memory(self.tasks);
        let (_, other) = self.memory(!self.tasks);
        let rows = [
            (
                "reserved (address space)",
                reserved,
                56.0,
                16.0,
                "lf-c1",
                "",
            ),
            ("touched (memory)", touched, 98.0, 16.0, "lf-fill-warn", ""),
            (
                if self.tasks {
                    "touched, a thread each"
                } else {
                    "touched, a task each"
                },
                other,
                140.0,
                10.0,
                "lf-soft",
                " lf-muted",
            ),
        ];
        for (name, count, y, height, class, ink) in rows {
            svg.text((left, y), &format!("lf-small{ink}"), name);
            svg.text(
                (left + width, y),
                &format!("lf-end lf-small lf-bold{ink}"),
                &size(count),
            );
            svg.rect(
                (left, y + 5.0, (at(count) - left).max(2.0), height),
                2.0,
                class,
            );
        }
    }
}

/// A count of bytes as people say it ("312.5 MiB").
fn size(count: u64) -> String {
    bytes(count as f64)
}

impl Figure for Memory {
    fn size(&self) -> (u32, u32) {
        (400, 268)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} connections, {}",
                grouped(self.count().into()),
                if self.tasks {
                    "a task each on one thread"
                } else {
                    "a thread each"
                }
            ),
        );
        self.draw_one(&mut svg);
        self.draw_all(&mut svg);
        svg.text(
            (200.0, 226.0),
            "lf-mid lf-big",
            &format!(
                "{} touched, {} reserved",
                size(self.touched()),
                size(self.reserved())
            ),
        );
        svg.text((200.0, 248.0), "lf-mid lf-small", &self.sum());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "conns",
                "Connections",
                (0.0, (CONNS.len() - 1) as f64, 1.0),
                self.conns as f64,
                grouped(self.count().into()),
            ),
            pick(
                "model",
                "Each gets",
                &["A thread", "A task"],
                usize::from(self.tasks),
            ),
            slider(
                "stack",
                "Stack a thread touches",
                (0.0, (STACKS.len() - 1) as f64, 1.0),
                self.stack as f64,
                size(self.stack_bytes()),
            ),
            slider(
                "future",
                "A task's future",
                (0.0, (FUTURES.len() - 1) as f64, 1.0),
                self.future as f64,
                size(self.future_bytes()),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("conns") {
            self.conns = stop(value, CONNS.len());
        }
        if let Some(value) = action.set("stack") {
            self.stack = stop(value, STACKS.len());
        }
        if let Some(value) = action.set("future") {
            self.future = stop(value, FUTURES.len());
        }
        if let Some(model) = action.picked("model") {
            self.tasks = model == 1;
        }
    }

    fn readout(&self) -> String {
        let each = if self.tasks {
            format!(
                "each task is one allocation of {} for its header and {} for its future, and one thread polls them all",
                size(TASK_HEADER),
                size(self.future_bytes())
            )
        } else {
            format!(
                "each thread reserves a stack of {}, touches {} of it, and has a kernel stack of {}",
                size(STACK_RESERVED),
                size(self.stack_bytes()),
                size(KERNEL_STACK)
            )
        };
        format!(
            "{} connections with {} each reserve {} of address space and touch {} of memory: {each}.",
            grouped(self.count().into()),
            if self.tasks { "a task" } else { "a thread" },
            size(self.reserved()),
            size(self.touched())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        // A bound in whole MiB.
        let bound = |want: &str| want.parse::<u64>().ok().map(|mib| mib * MIB);
        all_wanted(goal, |key, want| match key {
            "conns" => want.parse() == Ok(self.count()),
            "model" => (want == "task") == self.tasks,
            "touched_max" => bound(want).is_some_and(|b| self.touched() < b),
            "touched_min" => bound(want).is_some_and(|b| self.touched() >= b),
            _ => false,
        })
    }
}

// An `async fn` as its state machine.

/// What `head` can be: how it is written, how its read is written, and
/// the bytes of it that sit inside the future.
const HEADS: [(&str, &str, &str, u64); 4] = [
    ("16 B", "[0u8; 16]", "&mut head", 16),
    ("1 KiB", "[0u8; 1024]", "&mut head", 1024),
    ("8 KiB", "[0u8; 8192]", "&mut head", 8192),
    ("8 KiB boxed", "Box::new([0u8; 8192])", "&mut head[..]", 8),
];

/// A `Vec`'s three words.
const BODY: u64 = 24;
/// The read future: a reference to the connection and one to a slice.
const READ: u64 = 24;
/// The reference the function was called with.
const CONN: u64 = 8;

/// `size_of_val(&handle(&conn))` for a `head` that takes `head` bytes of
/// the future, as rustc 1.99.1 lays it out (`-Zprint-type-sizes`): the
/// argument, a second slot for it while it is used, `head`, the tag
/// padded to 8, `body` and the read future. Measured: 88, 1 096, 8 264,
/// and 80 with the head in a `Box`.
pub fn future_size(head: u64) -> u64 {
    CONN + CONN + head + 8 + BODY + READ
}

/// Where `handle` stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Unresumed,
    Head,
    Body,
    Returned,
}

impl At {
    const ALL: [Self; 4] = [Self::Unresumed, Self::Head, Self::Body, Self::Returned];

    fn key(self) -> &'static str {
        match self {
            Self::Unresumed => "unresumed",
            Self::Head => "await1",
            Self::Body => "await2",
            Self::Returned => "ready",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Unresumed => "not started",
            Self::Head => "at await 1",
            Self::Body => "at await 2",
            Self::Returned => "returned",
        }
    }
}

/// The last thing that happened to the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Nothing,
    Polled { from: At, to: At },
    Arrived { woke: bool },
}

/// `handle`, polled by hand.
#[derive(Clone, Debug)]
pub struct Machine {
    /// Which of [`HEADS`].
    head: usize,
    at: At,
    /// Lots of bytes in the socket: arrived in all, and not yet read.
    arrived: u8,
    unread: u8,
    polls: u32,
    /// Polls that found nothing and left the machine where it was.
    wasted: u32,
    /// The read future has left a waker with the socket.
    waker: bool,
    /// The waker has been called since the last poll.
    woken: bool,
    last: Event,
}

impl Machine {
    /// `head` picks what `head` is (0 to 3), and `arrived` how many lots
    /// of bytes are in the socket at the start (0 to 2).
    pub fn new(spec: &FigureSpec) -> Self {
        let arrived = u8::try_from(spec.whole("arrived", 0).clamp(0, 2)).unwrap_or(0);
        Self {
            head: usize::try_from(spec.whole("head", 0).clamp(0, 3)).unwrap_or(0),
            at: At::Unresumed,
            arrived,
            unread: arrived,
            polls: 0,
            wasted: 0,
            waker: false,
            woken: false,
            last: Event::Nothing,
        }
    }

    fn future_bytes(&self) -> u64 {
        future_size(HEADS[self.head].3)
    }

    /// One call of `poll`: run until something is not ready.
    fn poll(&mut self) {
        let from = self.at;
        if from == At::Returned {
            return;
        }
        if self.at == At::Unresumed {
            self.at = At::Head;
        }
        if self.at == At::Head && self.unread > 0 {
            self.unread -= 1;
            self.at = At::Body;
        }
        if self.at == At::Body && self.unread > 0 {
            self.unread -= 1;
            self.at = At::Returned;
        }
        self.polls += 1;
        if self.at == from {
            self.wasted += 1;
        }
        self.waker = self.at != At::Returned;
        self.woken = false;
        self.last = Event::Polled { from, to: self.at };
    }

    fn arrive(&mut self) {
        if self.arrived >= 2 {
            return;
        }
        self.arrived += 1;
        self.unread += 1;
        if self.waker {
            self.woken = true;
        }
        self.last = Event::Arrived { woke: self.waker };
    }

    /// The last event, as a headline and a line under it.
    fn told(&self) -> (String, String) {
        match self.last {
            Event::Nothing => (
                "A future, not yet polled".to_owned(),
                "calling handle(&conn) ran none of its body".to_owned(),
            ),
            Event::Arrived { woke: true } => (
                "Bytes arrive: wake() is called".to_owned(),
                "the task is back on the ready queue, to be polled".to_owned(),
            ),
            Event::Arrived { woke: false } => (
                "Bytes arrive".to_owned(),
                "no waker is waiting on the socket, so nothing else happens".to_owned(),
            ),
            Event::Polled { from, to } => {
                let result = if to == At::Returned {
                    "Ready(n)"
                } else {
                    "Pending"
                };
                let what = match (from, to) {
                    (At::Unresumed, At::Head) => {
                        "started the body; at await 1 there is nothing to read"
                    }
                    (At::Unresumed, At::Body) => {
                        "started, read the head without stopping, waits at await 2"
                    }
                    (At::Unresumed, At::Returned) => {
                        "ran the whole function: neither await had to wait"
                    }
                    (At::Head, At::Body) => "read the head, ran on, waits at await 2",
                    (At::Head, At::Returned) => "read the head and the body, ran to the end",
                    (At::Body, At::Returned) => "read the body, ran to the end",
                    _ => "nothing to read: the state did not change, a wasted poll",
                };
                (format!("poll {} → {result}", self.polls), what.to_owned())
            }
        }
    }

    /// What a state holds, in at most two short lines.
    fn holds(&self, at: At) -> [String; 2] {
        let head = HEADS[self.head].3;
        let head = if self.head == 3 {
            format!("head {head} B (a Box)")
        } else {
            format!("head {} B", grouped(head.into()))
        };
        match at {
            At::Unresumed => [format!("conn {CONN} B"), String::new()],
            At::Head => [head, format!("read future {READ} B")],
            At::Body => [head, format!("body {BODY} · read {READ} B")],
            At::Returned => ["nothing left".to_owned(), String::new()],
        }
    }

    fn code(&self) -> [String; 7] {
        let (_, made, read, _) = HEADS[self.head];
        [
            "async fn handle(conn: &Conn) -> usize {".to_owned(),
            format!("  let mut head = {made};"),
            format!("  conn.read({read}).await;"),
            "  let mut body = vec![0u8; head[0] as usize];".to_owned(),
            "  conn.read(&mut body).await;".to_owned(),
            "  body.len()".to_owned(),
            "}".to_owned(),
        ]
    }
}

impl Figure for Machine {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The four states, the present one filled.
        for (i, at) in At::ALL.into_iter().enumerate() {
            let x = 3.0 + i as f64 * 100.0;
            let here = at == self.at;
            svg.rect(
                (x, 8.0, 94.0, 30.0),
                6.0,
                if here { "lf-on" } else { "lf-box" },
            );
            svg.text(
                (x + 47.0, 28.0),
                if here {
                    "lf-mid lf-small lf-bold lf-on-ink"
                } else {
                    "lf-mid lf-small"
                },
                at.name(),
            );
            if i > 0 {
                svg.line((x - 6.0, 23.0), (x, 23.0), "lf-line");
            }
            for (row, line) in self.holds(at).iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                svg.text(
                    (x + 47.0, 52.0 + row as f64 * 12.0),
                    "lf-mid lf-tiny lf-muted",
                    line,
                );
            }
        }
        // The code, with the line it stands on marked.
        let line = match self.at {
            At::Unresumed => 0,
            At::Head => 2,
            At::Body => 4,
            At::Returned => 5,
        };
        for (i, text) in self.code().iter().enumerate() {
            let y = 92.0 + i as f64 * 14.0;
            if i == line {
                svg.rect((3.0, y - 10.0, 262.0, 14.0), 3.0, "lf-fill-accent");
            }
            svg.text((7.0, y), "lf-mono lf-tiny", text);
        }
        // The socket and the waker.
        svg.rect((272.0, 80.0, 124.0, 46.0), 6.0, "lf-box");
        svg.text((334.0, 98.0), "lf-mid lf-small lf-bold", "socket");
        svg.text(
            (334.0, 114.0),
            "lf-mid lf-small",
            &format!("{} unread, {} of 2 sent", self.unread, self.arrived),
        );
        let (class, state, note) = match (self.waker, self.woken) {
            (true, true) => ("lf-fill-accent", "woken", "wake() called: poll me"),
            (true, false) => ("lf-c2", "left with the socket", "task sleeps until wake()"),
            (false, _) => ("lf-box", "none stored", "nobody would be told"),
        };
        svg.rect((272.0, 132.0, 124.0, 50.0), 6.0, class);
        svg.text((334.0, 150.0), "lf-mid lf-small lf-bold", "waker");
        svg.text((334.0, 164.0), "lf-mid lf-small", state);
        svg.text((334.0, 176.0), "lf-mid lf-tiny lf-muted", note);
        let (headline, detail) = self.told();
        svg.text((200.0, 216.0), "lf-mid lf-big", &headline);
        svg.text((200.0, 236.0), "lf-mid lf-small", &detail);
        svg.text(
            (200.0, 264.0),
            "lf-mid lf-small",
            &format!(
                "{}, {} wasted · size_of_val(&future) = {} bytes",
                counted(self.polls as usize, "poll", "polls"),
                self.wasted,
                grouped(self.future_bytes().into())
            ),
        );
        svg.text(
            (200.0, 284.0),
            "lf-mid lf-tiny lf-muted",
            "the size: the fattest state, the argument, a tag and padding (rustc 1.99)",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("poll", "Poll", self.at != At::Returned),
            button("arrive", "Bytes arrive", self.arrived < 2),
            pick("head", "head is", &HEADS.map(|(name, ..)| name), self.head),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(head) = action.picked("head") {
            self.head = head.min(HEADS.len() - 1);
        }
        match action.pressed() {
            Some("poll") => self.poll(),
            Some("arrive") => self.arrive(),
            Some("reset") => {
                *self = Self {
                    head: self.head,
                    ..Self::new(&fig("async-machine"))
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (headline, detail) = self.told();
        format!(
            "The future is {} after {}, {} of them wasted; {} of the 2 lots of bytes have reached the socket and {} of those are unread; the waker is {}. Last: {headline}, {detail}. The future is {} bytes.",
            self.at.name(),
            counted(self.polls as usize, "poll", "polls"),
            self.wasted,
            self.arrived,
            self.unread,
            match (self.waker, self.woken) {
                (true, true) => "stored, and has been called",
                (true, false) => "stored and silent",
                (false, _) => "not stored",
            },
            grouped(self.future_bytes().into())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" => want == self.at.key(),
            "polls" => want.parse() == Ok(self.polls),
            "wasted" => want.parse() == Ok(self.wasted),
            "wasted_min" => want.parse::<u32>().is_ok_and(|w| self.wasted >= w),
            "arrived" => want.parse() == Ok(self.arrived),
            "size" => want.parse() == Ok(self.future_bytes()),
            _ => false,
        })
    }
}

// One executor thread and three tasks.

/// The run stops at this many milliseconds.
const HORIZON: u32 = 100;
/// C's work, the slice it yields after, and when its request comes.
const WORK: u32 = 50;
const SLICE: u32 = 10;
const REQUEST: u32 = 20;
/// The tasks: a name, what it is, and its colour.
const TASKS: [(&str, &str, &str); 3] = [
    ("A", "A ping", "lf-c1"),
    ("B", "B api", "lf-c2"),
    ("C", "C job", "lf-c5"),
];
/// A and B: how long a poll runs, and how long they then wait.
const BEATS: [(u32, u32); 2] = [(1, 10), (2, 14)];

/// How C does its work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Inline,
    Yield,
    Offload,
}

impl How {
    const ALL: [Self; 3] = [Self::Inline, Self::Yield, Self::Offload];

    fn key(self) -> &'static str {
        match self {
            Self::Inline => "inline",
            Self::Yield => "yield",
            Self::Offload => "offload",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Inline => "inline, in one poll",
            Self::Yield => "inline, with yield_now every 10 ms",
            Self::Offload => "in spawn_blocking",
        }
    }
}

/// One poll: who, when it was woken, and when it had the thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    task: usize,
    woken: u32,
    start: u32,
    end: u32,
}

impl Span {
    /// How long the task waited in the ready queue.
    fn wait(&self) -> u32 {
        self.start - self.woken
    }
}

/// What a task does when its poll ends.
enum Then {
    /// It awaits something that wakes it after this long.
    Wait(u32),
    /// It goes to the back of the ready queue.
    Yield,
    Finish,
}

/// A single-threaded executor, stepped one poll at a time.
#[derive(Clone, Debug)]
pub struct Executor {
    how: How,
    now: u32,
    /// The tasks ready to be polled, each with when it was woken.
    queue: VecDeque<(usize, u32)>,
    /// When each waiting task will be woken.
    wakes: [Option<u32>; 3],
    /// How much of C's work is done, in milliseconds.
    worked: u32,
    /// When the pool thread has C's work, from and to.
    pool: Option<(u32, u32)>,
    spans: Vec<Span>,
    over: bool,
    playing: bool,
}

impl Executor {
    /// `how` is `inline`, `yield` or `offload`.
    pub fn new(spec: &FigureSpec) -> Self {
        let how = How::ALL
            .into_iter()
            .find(|h| h.key() == spec.text("how", "inline"))
            .unwrap_or(How::Inline);
        Self::with(how)
    }

    fn with(how: How) -> Self {
        Self {
            how,
            now: 0,
            queue: VecDeque::new(),
            wakes: [Some(0), Some(0), Some(REQUEST)],
            worked: 0,
            pool: None,
            spans: Vec::new(),
            over: false,
            playing: false,
        }
    }

    /// Moves every task woken by `time` to the ready queue, in the order
    /// they were woken.
    fn admit(&mut self, time: u32) {
        let mut woken: Vec<(u32, usize)> = self
            .wakes
            .iter()
            .enumerate()
            .filter_map(|(task, at)| at.filter(|at| *at <= time).map(|at| (at, task)))
            .collect();
        woken.sort_unstable();
        for (at, task) in woken {
            self.wakes[task] = None;
            self.queue.push_back((task, at));
        }
    }

    /// When the next poll can start, if there is one before the end.
    fn next_start(&self) -> Option<u32> {
        let start = if self.queue.is_empty() {
            self.wakes.iter().flatten().min().copied()?.max(self.now)
        } else {
            self.now
        };
        (start < HORIZON).then_some(start)
    }

    /// How long this poll of `task` runs, and what the task does then.
    fn run(&mut self, task: usize) -> (u32, Then) {
        if let Some((length, wait)) = BEATS.get(task) {
            return (*length, Then::Wait(*wait));
        }
        match self.how {
            How::Inline => {
                self.worked = WORK;
                (WORK, Then::Finish)
            }
            How::Yield => {
                self.worked += SLICE;
                if self.worked >= WORK {
                    (SLICE, Then::Finish)
                } else {
                    (SLICE, Then::Yield)
                }
            }
            How::Offload if self.pool.is_none() => (1, Then::Wait(WORK)),
            How::Offload => {
                self.worked = WORK;
                (1, Then::Finish)
            }
        }
    }

    /// One poll, after sleeping until a task is ready if none is.
    fn step(&mut self) {
        let Some(start) = self.next_start() else {
            self.over = true;
            self.playing = false;
            return;
        };
        self.now = start;
        self.admit(start);
        let Some((task, woken)) = self.queue.pop_front() else {
            return;
        };
        let (length, then) = self.run(task);
        let end = start + length;
        self.spans.push(Span {
            task,
            woken,
            start,
            end,
        });
        self.now = end;
        // Tasks woken during this poll are ahead of one that yields.
        self.admit(end);
        match then {
            Then::Wait(after) => {
                if task == 2 {
                    self.pool = Some((end, end + after));
                }
                self.wakes[task] = Some(end + after);
            }
            Then::Yield => self.queue.push_back((task, end)),
            Then::Finish => {}
        }
        if self.next_start().is_none() {
            self.over = true;
            self.playing = false;
        }
    }

    /// The longest any poll waited for the thread, and whose it was.
    fn worst(&self) -> Option<Span> {
        // The first of the longest, so that a tie names who waited first.
        self.spans
            .iter()
            .rev()
            .max_by_key(|span| span.wait())
            .copied()
    }

    fn worst_wait(&self) -> u32 {
        self.worst().map_or(0, |span| span.wait())
    }

    /// What the last poll was, in words.
    fn told(&self) -> String {
        let Some(span) = self.spans.last() else {
            return format!("C's 50 ms of work: {}", self.how.name());
        };
        let name = TASKS[span.task].0;
        let length = span.end - span.start;
        if length >= SLICE {
            format!(
                "{name} kept the thread from {} to {} ms: no await, no one else runs",
                span.start, span.end
            )
        } else if span.wait() == 0 {
            format!(
                "{name} was polled at {} ms, the moment it was woken",
                span.start
            )
        } else {
            format!(
                "{name} was woken at {} ms and polled at {} ms: it waited {} ms",
                span.woken,
                span.start,
                span.wait()
            )
        }
    }
}

/// Where a time is on the chart.
fn chart(time: u32) -> f64 {
    70.0 + f64::from(time) * 3.2
}

impl Figure for Executor {
    fn size(&self) -> (u32, u32) {
        (400, 282)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let rows = [26.0, 62.0, 90.0, 118.0, 150.0];
        svg.text((4.0, 41.0), "lf-small lf-bold", "thread");
        for (task, (_, name, _)) in TASKS.iter().enumerate() {
            svg.text((4.0, rows[task + 1] + 15.0), "lf-small", name);
        }
        svg.text((4.0, rows[4] + 15.0), "lf-small lf-muted", "pool");
        for y in rows {
            svg.line((70.0, y + 11.0), (chart(HORIZON), y + 11.0), "lf-rule");
        }
        svg.text(
            (chart(HORIZON), 16.0),
            "lf-end lf-tiny lf-muted",
            "bar before a poll: woken, waiting for the thread",
        );
        for span in &self.spans {
            let class = TASKS[span.task].2;
            let (x, width) = (
                chart(span.start),
                (chart(span.end) - chart(span.start)).max(2.0),
            );
            // On the thread, and on the task's own row with its wait.
            svg.rect((x, rows[0], width, 22.0), 2.0, class);
            if width >= 12.0 {
                svg.text(
                    (x + width / 2.0, rows[0] + 15.0),
                    "lf-mid lf-small lf-bold",
                    TASKS[span.task].0,
                );
            }
            let y = rows[span.task + 1];
            if span.wait() > 0 {
                let from = chart(span.woken);
                svg.rect((from, y + 4.0, x - from, 14.0), 2.0, "lf-fill-bad");
                if x - from >= 44.0 {
                    svg.text(
                        ((from + x) / 2.0, y + 15.0),
                        "lf-mid lf-tiny",
                        &format!("waits {} ms", span.wait()),
                    );
                }
            }
            svg.rect((x, y, width, 22.0), 2.0, class);
        }
        if let Some((from, to)) = self.pool {
            let done = to.min(self.now.max(from));
            if done > from {
                let (x, width) = (chart(from), chart(done) - chart(from));
                svg.rect((x, rows[4], width, 22.0), 2.0, TASKS[2].2);
                if width >= 60.0 {
                    svg.text(
                        (x + width / 2.0, rows[4] + 15.0),
                        "lf-mid lf-tiny",
                        "C's work",
                    );
                }
            }
        }
        // The clock.
        let now = chart(self.now.min(HORIZON));
        svg.line((now, 22.0), (now, 176.0), "lf-accent-line lf-thin");
        for time in (0..=HORIZON).step_by(20) {
            svg.line(
                (chart(time), 176.0),
                (chart(time), 180.0),
                "lf-line lf-thin",
            );
            let last = time == HORIZON;
            svg.text(
                (chart(time) + if last { 6.0 } else { 0.0 }, 192.0),
                if last {
                    "lf-end lf-tiny lf-muted"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                &if last {
                    format!("{time} ms")
                } else {
                    time.to_string()
                },
            );
        }
        let queue: Vec<&str> = self.queue.iter().map(|(task, _)| TASKS[*task].0).collect();
        svg.text(
            (200.0, 212.0),
            "lf-mid lf-small",
            &format!(
                "at {} ms · ready queue: {}",
                self.now,
                if queue.is_empty() {
                    "empty".to_owned()
                } else {
                    queue.join(", ")
                }
            ),
        );
        let headline = match self.worst() {
            None => "nothing has run yet".to_owned(),
            Some(span) if span.wait() == 0 => "nobody has waited for the thread".to_owned(),
            Some(span) => format!(
                "longest wait for the thread: {} ms ({})",
                span.wait(),
                TASKS[span.task].0
            ),
        };
        svg.text((200.0, 238.0), "lf-mid lf-big", &headline);
        svg.text((200.0, 260.0), "lf-mid lf-small", &self.told());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let how = How::ALL.iter().position(|h| *h == self.how).unwrap_or(0);
        vec![
            pick(
                "how",
                "C's 50 ms of work",
                &["Inline", "yield_now", "spawn_blocking"],
                how,
            ),
            button("step", "One poll", !self.over),
            button(
                "play",
                if self.over {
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
        if let Some(how) = action.picked("how") {
            *self = Self::with(How::ALL[how.min(How::ALL.len() - 1)]);
        }
        match action {
            Action::Press(id) if id == "step" => {
                self.playing = false;
                self.step();
            }
            Action::Press(id) if id == "play" => {
                if self.over {
                    *self = Self::with(self.how);
                } else {
                    self.playing = !self.playing;
                }
            }
            Action::Tick if self.playing => self.step(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let setting = format!("C does its 50 ms of work {}", self.how.name());
        let Some(worst) = self.worst() else {
            return format!("{setting}: no task has been polled yet.");
        };
        format!(
            "{setting}: {} by {} ms{}, and the longest a woken task waited for the thread is {} ms ({}). Last, {}.",
            counted(self.spans.len(), "poll", "polls"),
            self.now,
            if self.over {
                ", the end of the run"
            } else {
                ""
            },
            worst.wait(),
            TASKS[worst.task].0,
            self.told()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let wait = |want: &str, holds: fn(u32, u32) -> bool| {
            want.parse::<u32>()
                .is_ok_and(|bound| holds(self.worst_wait(), bound))
        };
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.over,
            "how" => want == self.how.key(),
            "polls" => want.parse() == Ok(self.spans.len()),
            "worst" => wait(want, |worst, bound| worst == bound),
            "worst_max" => wait(want, |worst, bound| worst <= bound),
            "worst_min" => wait(want, |worst, bound| worst >= bound),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.over).then_some(260)
    }
}

// A read raced against a timer.

/// The bytes sent down the socket: three messages of four.
const STREAM: &[u8; 12] = b"LOADSTEPSAVE";
/// How many bytes come at a time, and how long a message is.
const LOT: usize = 2;
const MESSAGE: usize = 4;

/// Where the bytes of a half-read message are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keep {
    /// In a local of the future that `select!` drops.
    Future,
    /// In a buffer the loop owns.
    Buffer,
    /// In a task of its own, which sends whole messages down a channel.
    Task,
}

impl Keep {
    const ALL: [Self; 3] = [Self::Future, Self::Buffer, Self::Task];

    fn key(self) -> &'static str {
        match self {
            Self::Future => "future",
            Self::Buffer => "buffer",
            Self::Task => "task",
        }
    }

    /// The read branch as it is written, and whose the bytes are.
    fn branch(self) -> (&'static str, &'static str) {
        match self {
            Self::Future => ("read_msg(&mut sock)", "a local of this future"),
            Self::Buffer => ("sock.read(&mut msg[filled..])", "msg, owned by the loop"),
            Self::Task => ("rx.recv()", "msg, in the reader task"),
        }
    }
}

/// What a press last did.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Raced {
    Nothing,
    /// Bytes came; the message they completed, if they did.
    Read(Option<String>),
    /// The timer won, with this many bytes of a message read.
    Timer(usize),
}

/// A loop of `select!` over a read and a timer, with the owner as the
/// network and the clock.
#[derive(Clone, Debug)]
pub struct Select {
    keep: Keep,
    /// How many bytes of [`STREAM`] have arrived.
    arrived: usize,
    /// The bytes (by their place in the stream) read and not yet handled.
    partial: Vec<usize>,
    /// The messages handled, each by the places of its bytes.
    handled: Vec<Vec<usize>>,
    /// The bytes dropped with a future.
    lost: Vec<usize>,
    ticks: u32,
    /// Times the timer won while a message was half read.
    cancels: u32,
    last: Raced,
}

/// The bytes at these places of the stream, as text.
fn letters(places: &[usize]) -> String {
    places.iter().map(|at| char::from(STREAM[*at])).collect()
}

/// Whether these are the bytes of one message as it was sent.
fn whole(places: &[usize]) -> bool {
    places.len() == MESSAGE
        && places[0].is_multiple_of(MESSAGE)
        && places.windows(2).all(|pair| pair[1] == pair[0] + 1)
}

impl Select {
    /// `keep` is `future`, `buffer` or `task`.
    pub fn new(spec: &FigureSpec) -> Self {
        let keep = Keep::ALL
            .into_iter()
            .find(|k| k.key() == spec.text("keep", "future"))
            .unwrap_or(Keep::Future);
        Self::with(keep)
    }

    fn with(keep: Keep) -> Self {
        Self {
            keep,
            arrived: 0,
            partial: Vec::new(),
            handled: Vec::new(),
            lost: Vec::new(),
            ticks: 0,
            cancels: 0,
            last: Raced::Nothing,
        }
    }

    fn done(&self) -> bool {
        self.arrived >= STREAM.len()
    }

    fn intact(&self) -> usize {
        self.handled.iter().filter(|m| whole(m)).count()
    }

    fn garbled(&self) -> usize {
        self.handled.len() - self.intact()
    }

    /// Two more bytes arrive: the read is woken and takes them.
    fn bytes(&mut self) {
        if self.done() {
            return;
        }
        self.partial.extend(self.arrived..self.arrived + LOT);
        self.arrived += LOT;
        let mut message = None;
        if self.partial.len() == MESSAGE {
            message = Some(letters(&self.partial));
            self.handled.push(std::mem::take(&mut self.partial));
        }
        self.last = Raced::Read(message);
    }

    /// The timer fires first: `select!` drops the read branch's future.
    fn timer(&mut self) {
        self.ticks += 1;
        let held = self.partial.len();
        if held > 0 {
            self.cancels += 1;
            if self.keep == Keep::Future {
                self.lost.append(&mut self.partial);
            }
        }
        self.last = Raced::Timer(held);
    }

    fn told(&self) -> String {
        match &self.last {
            Raced::Nothing => "nothing has arrived, and the timer has not fired".to_owned(),
            Raced::Read(Some(message)) => {
                format!("4 bytes read: {message} goes to the handler, and the loop turns")
            }
            Raced::Read(None) => format!(
                "the read is woken and takes 2 bytes: {} of 4, so it waits again",
                self.partial.len()
            ),
            Raced::Timer(0) => {
                "the timer wins; the read held nothing, so nothing is lost".to_owned()
            }
            Raced::Timer(held) => match self.keep {
                Keep::Future => {
                    format!("the timer wins: the future is dropped with {held} bytes in it")
                }
                Keep::Buffer => {
                    format!("the timer wins: the future is dropped, its {held} bytes stay in msg")
                }
                Keep::Task => {
                    format!("the timer wins: recv() is dropped, the reader keeps its {held} bytes")
                }
            },
        }
    }

    fn verdict(&self) -> String {
        if !self.lost.is_empty() {
            format!(
                "{} lost: the stream is out of step",
                counted(self.lost.len(), "byte", "bytes")
            )
        } else if self.done() && self.intact() == STREAM.len() / MESSAGE {
            "all 3 messages intact".to_owned()
        } else {
            "nothing lost so far".to_owned()
        }
    }
}

impl Figure for Select {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            "the socket's stream: three messages of 4 bytes",
        );
        // Every byte of the stream, by what became of it.
        for (at, byte) in STREAM.iter().enumerate() {
            let x = 11.0 + at as f64 * 31.0 + (at / MESSAGE) as f64 * 4.0;
            let (class, ink) = if at >= self.arrived {
                ("lf-box", "lf-muted")
            } else if self.lost.contains(&at) {
                ("lf-fill-bad", "lf-bad")
            } else if self.partial.contains(&at) {
                ("lf-fill-warn", "")
            } else if self.handled.iter().any(|m| whole(m) && m.contains(&at)) {
                ("lf-fill-good", "")
            } else {
                ("lf-c5", "")
            };
            svg.rect((x, 22.0, 29.0, 28.0), 4.0, class);
            svg.text(
                (x + 14.5, 41.0),
                &format!("lf-mid lf-mono lf-bold {ink}"),
                &char::from(*byte).to_string(),
            );
        }
        svg.text(
            (200.0, 64.0),
            "lf-mid lf-tiny lf-muted",
            &format!("{} of 12 bytes have arrived", self.arrived),
        );
        // The two branches of the select.
        let (branch, home) = self.keep.branch();
        svg.rect((6.0, 74.0, 240.0, 76.0), 6.0, "lf-box");
        svg.text((14.0, 90.0), "lf-mono lf-small lf-bold", branch);
        for slot in 0..MESSAGE {
            let x = 14.0 + slot as f64 * 27.0;
            let held = self.partial.get(slot);
            svg.rect(
                (x, 98.0, 25.0, 24.0),
                3.0,
                if held.is_some() {
                    "lf-fill-warn"
                } else {
                    "lf-box"
                },
            );
            if let Some(at) = held {
                svg.text(
                    (x + 12.5, 115.0),
                    "lf-mid lf-mono lf-bold",
                    &char::from(STREAM[*at]).to_string(),
                );
            }
        }
        svg.text((126.0, 108.0), "lf-tiny", home);
        svg.text(
            (126.0, 120.0),
            if self.keep == Keep::Future {
                "lf-tiny lf-bad"
            } else {
                "lf-tiny lf-good"
            },
            if self.keep == Keep::Future {
                "dropped with the future"
            } else {
                "survives the drop"
            },
        );
        svg.text(
            (14.0, 141.0),
            "lf-tiny lf-muted",
            &format!("holds {} of 4 bytes", self.partial.len()),
        );
        svg.rect((254.0, 74.0, 140.0, 76.0), 6.0, "lf-box");
        svg.text(
            (324.0, 90.0),
            "lf-mid lf-mono lf-small lf-bold",
            "ticker.tick()",
        );
        svg.text(
            (324.0, 112.0),
            "lf-mid lf-small",
            &format!("fired {}", counted(self.ticks as usize, "time", "times")),
        );
        svg.text(
            (324.0, 128.0),
            "lf-mid lf-tiny lf-muted",
            &format!("{} of them mid-message", self.cancels),
        );
        // What reached the handler, and what was dropped.
        svg.text((6.0, 176.0), "lf-small lf-bold", "handled");
        for (i, message) in self.handled.iter().enumerate() {
            let x = 66.0 + i as f64 * 110.0;
            let ok = whole(message);
            svg.rect(
                (x, 160.0, 104.0, 24.0),
                4.0,
                if ok { "lf-fill-good" } else { "lf-fill-bad" },
            );
            svg.text(
                (x + 52.0, 176.0),
                "lf-mid lf-small",
                &format!(
                    "{} {}",
                    letters(message),
                    if ok { "intact" } else { "garbled" }
                ),
            );
        }
        if self.handled.is_empty() {
            svg.text((66.0, 176.0), "lf-small lf-muted", "no message yet");
        }
        svg.text(
            (6.0, 206.0),
            if self.lost.is_empty() {
                "lf-small lf-muted"
            } else {
                "lf-small lf-bad"
            },
            &if self.lost.is_empty() {
                "dropped with a future: nothing".to_owned()
            } else {
                format!("dropped with a future: {}", letters(&self.lost))
            },
        );
        svg.text((200.0, 240.0), "lf-mid lf-big", &self.verdict());
        svg.text((200.0, 264.0), "lf-mid lf-small", &self.told());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let keep = Keep::ALL.iter().position(|k| *k == self.keep).unwrap_or(0);
        vec![
            button("bytes", "2 bytes arrive", !self.done()),
            button("timer", "Timer fires", true),
            pick(
                "keep",
                "Half-read bytes live in",
                &["The future", "The loop's buffer", "A reader task"],
                keep,
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(keep) = action.picked("keep") {
            *self = Self::with(Keep::ALL[keep.min(Keep::ALL.len() - 1)]);
        }
        match action.pressed() {
            Some("bytes") => self.bytes(),
            Some("timer") => self.timer(),
            Some("reset") => *self = Self::with(self.keep),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let handled: Vec<String> = self
            .handled
            .iter()
            .map(|m| {
                format!(
                    "{} {}",
                    letters(m),
                    if whole(m) { "intact" } else { "garbled" }
                )
            })
            .collect();
        format!(
            "With half-read bytes kept in {}, {} of 12 bytes have arrived and the timer has fired {}, {} of them mid-message: handled {}; {}; the read holds {} of 4 bytes. Last, {}.",
            match self.keep {
                Keep::Future => "the future",
                Keep::Buffer => "the loop's buffer",
                Keep::Task => "a reader task",
            },
            self.arrived,
            counted(self.ticks as usize, "time", "times"),
            self.cancels,
            if handled.is_empty() {
                "nothing".to_owned()
            } else {
                handled.join(", ")
            },
            self.verdict(),
            self.partial.len(),
            self.told()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let count = |want: &str| want.parse::<usize>().ok();
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "keep" => want == self.keep.key(),
            "intact" => count(want) == Some(self.intact()),
            "garbled" => count(want) == Some(self.garbled()),
            "garbled_min" => count(want).is_some_and(|n| self.garbled() >= n),
            "lost" => count(want) == Some(self.lost.len()),
            "lost_min" => count(want).is_some_and(|n| self.lost.len() >= n),
            "cancels_min" => count(want).is_some_and(|n| self.cancels as usize >= n),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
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

    /// The number a question of the lesson asks for, and its tolerance.
    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        let id = format!("rust.futures.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number {
                value, tolerance, ..
            }) => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.futures.{key}");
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

    #[test]
    fn the_lesson_has_the_shape_asked_for() {
        let lesson = futures();
        assert_eq!(lesson.id, "rust.futures");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let mut figures = std::collections::BTreeSet::new();
        let mut texts = 0;
        for step in &lesson.steps {
            match step {
                Step::Figure { figure, .. } => {
                    assert!(figure.id.starts_with("async-"));
                    figures.insert(figure.id.clone());
                    texts = 0;
                }
                Step::Text { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three text steps in a row");
                }
                _ => texts = 0,
            }
        }
        assert_eq!(figures.len(), 4);
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let sums = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && sums >= 3, "{goals} goals, {sums} sums");
        for question in &questions {
            if let Some(spec) = &question.figure {
                assert!(spec.id.starts_with("async-"), "{}", question.id);
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**") && body.contains("Next: the lab"));
        // No em dash and no combining mark anywhere.
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                }
            }
        }
        assert!(!all.contains('\u{2014}'));
        assert!(!all.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
    }

    #[test]
    fn threads_and_tasks_cost_what_the_text_says() {
        let lesson = futures();
        // The stacks of 10 000 threads.
        let (reserved, touched) = threads_memory(10_000, 16 * KIB);
        assert_eq!(reserved, 20_000 * MIB);
        let (answer, tolerance) = asked(&lesson, "reserved");
        let gib = reserved as f64 / (1024.0 * MIB as f64);
        assert!((gib - answer).abs() <= tolerance, "{gib}");
        assert!((gib - 19.53).abs() < 0.01);
        // 10 000 × 32 KiB is 312.5 MiB.
        assert_eq!(touched, 320_000 * KIB);
        assert_eq!(size(touched), "312.5 MiB");
        // The explanation of the goal: idle threads, and tasks.
        let (_, idle) = threads_memory(10_000, 8 * KIB);
        assert_eq!(idle, 240_000 * KIB);
        assert_eq!((idle as f64 / MIB as f64).round(), 234.0);
        let (_, tasks) = tasks_memory(10_000, 1024, 16 * KIB);
        assert_eq!(tasks, 10_000 * 1152 + 32 * KIB);
        assert_eq!((tasks as f64 / MIB as f64).round(), 11.0);
        let (_, fat) = tasks_memory(10_000, 16_384, 16 * KIB);
        assert_eq!(size(fat), "157.5 MiB");
    }

    #[test]
    fn ten_thousand_connections_fit_only_as_tasks() {
        let lesson = futures();
        let (mut memory, goal) = goal(&lesson, "under100");
        assert!(!memory.reached(&goal));
        assert!(memory.reached("conns=10000&model=thread&touched_min=100"));
        // No stack a thread touches gets there.
        for stack in 0..STACKS.len() {
            memory.act(&set("stack", stack as f64));
            assert!(!memory.reached(&goal), "{}", memory.readout());
        }
        memory.act(&choose("model", 1));
        assert!(memory.reached(&goal), "{}", memory.readout());
        assert!(memory.reached("model=task"));
        // A fat future does not: 16 KiB each is over, 8 KiB under.
        memory.act(&set("future", 7.0));
        assert!(!memory.reached(&goal));
        memory.act(&set("future", 6.0));
        assert!(memory.reached(&goal));
        // The other connection counts are not the goal.
        memory.act(&set("conns", 1.0));
        assert!(!memory.reached(&goal) && memory.reached("conns=1000"));
    }

    #[test]
    fn the_memory_figure_says_what_it_computes() {
        let mut memory = Memory::new(&fig("async-memory").set("conns", 10000));
        let drawn = memory.draw();
        assert!(drawn.contains("312.5 MiB touched, 19.5 GiB reserved"));
        assert!(
            drawn.contains("10\u{202f}000 × (16 KiB of stack + 16 KiB in the kernel) = 312.5 MiB")
        );
        assert!(drawn.contains("2 MiB reserved") && drawn.contains("kernel stack"));
        assert!(drawn.contains("100 MiB") && drawn.contains("touched, a task each"));
        assert!(
            memory
                .readout()
                .contains("reserve 19.5 GiB of address space")
        );
        memory.act(&choose("model", 1));
        let drawn = memory.draw();
        assert!(drawn.contains("128 B header") && drawn.contains("+ 1 KiB future"));
        assert!(drawn.contains("touched, a thread each"));
        assert!(drawn.contains("10\u{202f}000 × (128 B + 1 KiB) + one thread = 11.0 MiB"));
        // A million threads: the largest bar stays inside the drawing.
        memory.act(&choose("model", 0));
        memory.act(&set("conns", 4.0));
        memory.act(&set("stack", 5.0));
        assert!(memory.draw().contains("1.9 TiB"));
        assert!(
            memory
                .readout()
                .contains("1\u{202f}000\u{202f}000 connections")
        );
        // Parameters take the nearest stop.
        let near = Memory::new(
            &fig("async-memory")
                .set("conns", 90000)
                .set("model", "task")
                .set("future", 8264),
        );
        assert!(near.reached("conns=100000&model=task"));
        assert_eq!(near.future_bytes(), 8192);
    }

    #[test]
    fn the_future_is_as_big_as_rustc_makes_it() {
        // Measured with `size_of_val` on rustc 1.99.1, AArch64 Linux.
        let measured = [88, 1096, 8264, 80];
        for (head, bytes) in HEADS.iter().zip(measured) {
            assert_eq!(future_size(head.3), bytes, "{}", head.0);
        }
        // The fattest state of the text: head, body and the read future.
        assert_eq!(16 + BODY + READ, 64);
        let mut machine = Machine::new(&fig("async-machine"));
        assert!(machine.reached("size=88"));
        assert!(
            machine
                .draw()
                .contains("size_of_val(&amp;future) = 88 bytes")
        );
        machine.act(&choose("head", 2));
        assert!(machine.reached("size=8264"));
        let drawn = machine.draw();
        assert!(
            drawn.contains("8\u{202f}264 bytes") && drawn.contains("let mut head = [0u8; 8192];")
        );
        assert!(drawn.contains("head 8\u{202f}192 B"));
        machine.act(&choose("head", 3));
        let drawn = machine.draw();
        assert!(drawn.contains("= 80 bytes") && drawn.contains("head 8 B (a Box)"));
        assert!(drawn.contains("conn.read(&amp;mut head[..]).await;"));
    }

    #[test]
    fn a_poll_runs_until_something_is_not_ready() {
        // As the real `handle` did under a waker that does nothing:
        // Pending, Pending, then one lot of bytes at a time.
        let mut machine = Machine::new(&fig("async-machine"));
        assert!(machine.reached("state=unresumed&polls=0"));
        machine.act(&press("poll"));
        assert!(machine.reached("state=await1&polls=1&wasted=0"));
        assert!(machine.readout().contains("stored and silent"));
        machine.act(&press("poll"));
        assert!(machine.reached("state=await1&polls=2&wasted=1&wasted_min=1"));
        assert!(machine.draw().contains("a wasted poll"));
        machine.act(&press("arrive"));
        assert!(machine.draw().contains("wake() called: poll me"));
        machine.act(&press("poll"));
        assert!(machine.reached("state=await2&polls=3&wasted=1"));
        machine.act(&press("arrive"));
        machine.act(&press("poll"));
        assert!(machine.reached("state=ready&polls=4&arrived=2"));
        assert!(machine.draw().contains("poll 4 → Ready(n)"));
        // Nothing more: a finished future is not polled again.
        machine.act(&press("poll"));
        machine.act(&press("arrive"));
        assert!(machine.reached("state=ready&polls=4&arrived=2"));
        machine.act(&press("reset"));
        assert!(machine.reached("state=unresumed&polls=0&arrived=0"));
        // Bytes that come before any poll wake nobody.
        machine.act(&press("arrive"));
        assert!(machine.draw().contains("no waker is waiting"));
    }

    #[test]
    fn the_polls_asked_for_are_counted() {
        let lesson = futures();
        // The head is there, the body comes later, polled only when woken.
        let id = "rust.futures.polls";
        let question = lesson.questions().find(|q| q.id == id).expect("asked");
        let mut machine = figure(question.figure.as_ref().expect("a figure")).expect("it exists");
        machine.act(&press("poll"));
        assert!(machine.reached("state=await2&polls=1"));
        machine.act(&press("arrive"));
        machine.act(&press("poll"));
        assert!(machine.reached("state=ready&wasted=0"));
        let (answer, _) = asked(&lesson, "polls");
        assert!(machine.reached(&format!("polls={answer}")));
        // One poll when everything is there first.
        let (mut machine, goal) = goal(&lesson, "onepoll");
        assert!(!machine.reached(&goal));
        machine.act(&press("arrive"));
        machine.act(&press("arrive"));
        assert!(!machine.reached(&goal));
        machine.act(&press("poll"));
        assert!(machine.reached(&goal), "{}", machine.readout());
        assert!(machine.draw().contains("neither await had to wait"));
    }

    /// A whole run, and the longest wait in it.
    fn run(how: How) -> Executor {
        let mut executor = Executor::with(how);
        while !executor.over {
            executor.step();
        }
        executor
    }

    #[test]
    fn the_executor_runs_one_poll_at_a_time() {
        for how in How::ALL {
            let executor = run(how);
            // The thread does one thing at a time, in order.
            for pair in executor.spans.windows(2) {
                assert!(pair[0].end <= pair[1].start, "{how:?}: {pair:?}");
            }
            for span in &executor.spans {
                assert!(span.woken <= span.start && span.start < span.end);
                assert!(span.start < HORIZON);
            }
            // C's work is all done, on the thread or on the pool.
            assert_eq!(executor.worked, WORK, "{how:?}");
            let on_thread: u32 = executor
                .spans
                .iter()
                .filter(|s| s.task == 2)
                .map(|s| s.end - s.start)
                .sum();
            match how {
                How::Offload => {
                    assert_eq!(on_thread, 2);
                    assert_eq!(executor.pool, Some((21, 71)));
                }
                _ => assert_eq!(on_thread, WORK),
            }
        }
    }

    /// By hand, inline: A polls at 0 and 11 and sleeps until 22; B polls
    /// at 1 and 17 and waits until 33; C takes the thread from 20 to 70.
    /// A is polled at 70, 48 ms late, and B at 71, 38 ms late.
    ///
    /// With a yield every 10 ms: C runs 20 to 30; A, woken at 22, runs at
    /// 30, 8 ms late; C runs 31 to 41; B, woken at 33, runs at 41, 8 ms
    /// late. Nobody waits longer.
    ///
    /// Offloaded: C's two polls take 1 ms each, and the only waits are A
    /// and B behind each other, 1 ms.
    #[test]
    fn a_blocking_poll_makes_the_others_wait() {
        let inline = run(How::Inline);
        assert_eq!(inline.worst_wait(), 48);
        let worst = inline.worst().expect("polls ran");
        assert_eq!((worst.task, worst.woken, worst.start), (0, 22, 70));
        assert!(inline.spans.contains(&Span {
            task: 2,
            woken: 20,
            start: 20,
            end: 70
        }));
        assert!(inline.spans.contains(&Span {
            task: 1,
            woken: 33,
            start: 71,
            end: 73
        }));
        let yielding = run(How::Yield);
        assert_eq!(yielding.worst_wait(), 8);
        assert!(yielding.spans.contains(&Span {
            task: 0,
            woken: 22,
            start: 30,
            end: 31
        }));
        // C finishes later than it would inline.
        let last = |executor: &Executor| {
            executor
                .spans
                .iter()
                .filter(|s| s.task == 2)
                .map(|s| s.end)
                .max()
        };
        assert_eq!(last(&inline), Some(70));
        assert!(last(&yielding) > Some(70));
        let offloaded = run(How::Offload);
        assert_eq!(offloaded.worst_wait(), 1);
        assert_eq!(last(&offloaded), Some(72));
    }

    #[test]
    fn only_moving_the_work_meets_the_bound() {
        let lesson = futures();
        let (mut executor, goal) = goal(&lesson, "offload");
        assert!(!executor.reached(&goal));
        play(&mut *executor);
        assert!(executor.reached("done=1&how=inline&worst=48&worst_min=48"));
        assert!(!executor.reached(&goal));
        executor.act(&choose("how", 1));
        assert!(executor.reached("done=0&polls=0"));
        play(&mut *executor);
        assert!(executor.reached("done=1&how=yield&worst=8") && !executor.reached(&goal));
        executor.act(&choose("how", 2));
        assert!(!executor.reached(&goal), "not before the run is over");
        play(&mut *executor);
        assert!(executor.reached(&goal), "{}", executor.readout());
        assert!(executor.reached("how=offload&worst=1&worst_max=1"));
        // The stall asked about: requests that arrive during the call.
        let (answer, _) = asked(&lesson, "stall");
        assert_eq!(answer, 1000.0 * 50.0 / 1000.0);
        // And the backlog is worked off at the spare 1 000 a second.
        let spare = 1.0 / 0.0005 - 1000.0;
        assert_eq!(answer / spare * 1000.0, 50.0);
        let (answer, tolerance) = asked(&lesson, "join");
        assert!((answer - 100.0).abs() <= tolerance && tolerance < 100.0);
    }

    #[test]
    fn the_executor_steps_pauses_and_starts_again() {
        let mut executor = Executor::new(&fig("async-executor"));
        assert!(executor.readout().contains("no task has been polled yet"));
        assert!(executor.draw().contains("nothing has run yet"));
        executor.act(&press("step"));
        executor.act(&press("step"));
        // A at 0, then B at 1, which waited 1 ms behind A.
        assert!(executor.reached("polls=2&worst=1&done=0"));
        assert!(
            executor
                .draw()
                .contains("B was woken at 0 ms and polled at 1 ms: it waited 1 ms")
        );
        executor.act(&press("play"));
        assert_eq!(executor.ticking(), Some(260));
        executor.act(&Action::Tick);
        executor.act(&press("play"));
        assert_eq!(executor.ticking(), None, "paused");
        executor.act(&Action::Tick);
        assert!(executor.reached("polls=3"));
        play(&mut executor);
        assert!(executor.reached("done=1&worst=48"));
        let drawn = executor.draw();
        assert!(drawn.contains("longest wait for the thread: 48 ms (A)"));
        assert!(drawn.contains("waits 48 ms") && drawn.contains("lf-fill-bad"));
        assert!(drawn.contains("thread") && drawn.contains("C job") && drawn.contains("100 ms"));
        let polls = executor.spans.len();
        executor.act(&press("step"));
        executor.act(&Action::Tick);
        assert_eq!(executor.spans.len(), polls, "nothing past the end");
        executor.act(&press("play"));
        assert!(executor.reached("done=0&polls=0&how=inline"));
        assert_eq!(executor.ticking(), None);
        // The long poll is told, and the pool is drawn when it is used.
        let mut executor = Executor::new(&fig("async-executor").set("how", "offload"));
        play(&mut executor);
        assert!(executor.draw().contains("C's work"));
        let mut executor = Executor::new(&fig("async-executor"));
        for _ in 0..5 {
            executor.act(&press("step"));
        }
        assert!(
            executor
                .draw()
                .contains("C kept the thread from 20 to 70 ms")
        );
        assert!(executor.draw().contains("ready queue: A, B"));
    }

    #[test]
    fn a_dropped_read_loses_its_bytes() {
        let mut select = Select::new(&fig("async-select"));
        assert!(select.draw().contains("read_msg(&amp;mut sock)"));
        select.act(&press("bytes"));
        assert!(select.draw().contains("holds 2 of 4 bytes"));
        select.act(&press("timer"));
        assert!(select.reached("lost=2&lost_min=1&cancels_min=1&garbled=0"));
        assert!(select.draw().contains("dropped with a future: LO"));
        assert!(
            select
                .draw()
                .contains("the future is dropped with 2 bytes in it")
        );
        while !select.done() {
            select.act(&press("bytes"));
        }
        // Everything after is read out of step: AD ST, EP SA, and VE waits.
        assert!(select.reached("done=1&intact=0&garbled=2&garbled_min=1"));
        let drawn = select.draw();
        assert!(drawn.contains("ADST garbled") && drawn.contains("EPSA garbled"));
        assert!(drawn.contains("2 bytes lost: the stream is out of step"));
        assert!(select.readout().contains("the read holds 2 of 4 bytes"));
        select.act(&press("bytes"));
        assert!(select.reached("garbled=2"), "the stream has ended");
        // A timer between messages costs nothing.
        select.act(&press("reset"));
        assert!(select.reached("done=0&lost=0&intact=0&keep=future"));
        select.act(&press("timer"));
        select.act(&press("bytes"));
        select.act(&press("bytes"));
        select.act(&press("timer"));
        assert!(select.reached("intact=1&lost=0") && !select.reached("cancels_min=1"));
        assert!(select.draw().contains("LOAD intact"));
    }

    #[test]
    fn bytes_kept_outside_the_future_survive() {
        let lesson = futures();
        for keep in [1, 2] {
            let (mut select, goal) = goal(&lesson, "safe");
            assert!(!select.reached(&goal));
            select.act(&choose("keep", keep));
            select.act(&press("bytes"));
            select.act(&press("timer"));
            assert!(select.reached("lost=0&cancels_min=1"));
            for _ in 0..5 {
                assert!(!select.reached(&goal));
                select.act(&press("bytes"));
            }
            assert!(select.reached(&goal), "{}", select.readout());
            let drawn = select.draw();
            assert!(drawn.contains("all 3 messages intact") && drawn.contains("SAVE intact"));
            assert!(drawn.contains("survives the drop"));
        }
        let buffer = Select::new(&fig("async-select").set("keep", "buffer"));
        assert!(buffer.draw().contains("sock.read(&amp;mut msg[filled..])"));
        let task = Select::new(&fig("async-select").set("keep", "task"));
        assert!(task.draw().contains("rx.recv()") && task.reached("keep=task"));
    }

    /// Every order of up to twelve presses of the two buttons, with the
    /// bytes kept in the future: none ends with three whole messages
    /// after a timer that fell inside one.
    #[test]
    fn the_future_cannot_be_made_safe_by_timing() {
        let lesson = futures();
        let (_, goal) = goal(&lesson, "safe");
        for presses in 0..=12 {
            for order in 0..(1_u32 << presses) {
                let mut select = Select::with(Keep::Future);
                for press_at in 0..presses {
                    if order >> press_at & 1 == 1 {
                        select.act(&press("timer"));
                    } else {
                        select.act(&press("bytes"));
                    }
                }
                assert!(!select.reached(&goal), "{}", select.readout());
                // What is handled and what is lost are bytes that arrived.
                let seen = select.handled.iter().flatten().count()
                    + select.lost.len()
                    + select.partial.len();
                assert_eq!(seen, select.arrived);
            }
        }
    }
}
