//! The atomics lesson: atomic operations and memory ordering.
//!
//! Its figures are small deterministic models in which the owner chooses
//! which thread steps next: a compare-exchange loop, two cores with store
//! buffers, a flag that publishes data on a weakly ordered machine, and a
//! lock-free stack's `pop` meeting the ABA problem. No figure starts a
//! thread.

use std::collections::BTreeSet;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![atomics()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "atom-cas" => Box::new(CasLoop::new(spec)),
        "atom-buffer" => Box::new(StoreBuffer::new(spec)),
        "atom-publish" => Box::new(Publish::new(spec)),
        "atom-aba" => Box::new(Aba::new(spec)),
        _ => return None,
    })
}

fn atomics() -> Lesson {
    Lesson::new("rust", "atomics", "Atomics and memory ordering", 16)
        .summary("Build an update from a compare-exchange loop, choose the memory ordering each atomic operation needs, and say what goes wrong on an ARM machine when it is too weak.")
        .text(
            "The threads lesson put a counter behind a `Mutex`. A lock is itself built from something smaller: an **atomic**, a value the processor reads and changes in one indivisible step. `Arc`, channels, and the thread pool and lock-free queue of this course's build all stand on atomics.

The types are in `std::sync::atomic`: `AtomicBool`, `AtomicU8` to `AtomicU64` and their signed twins, `AtomicUsize`, `AtomicPtr<T>`. Each is as large as the plain type inside it. Every operation takes `&self`, so an atomic can sit in a `static` or behind an `Arc` and be changed by many threads with no lock:

```rust
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread;

static ROWS: AtomicU64 = AtomicU64::new(0);

fn main() {
    thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                for _ in 0..100_000 {
                    ROWS.fetch_add(1, Relaxed);
                }
            });
        }
    });
    println!(\"{}\", ROWS.load(Relaxed)); // always 400000
}
```

The operations:

- `load` and `store` read and write the value;
- `swap` writes a value and returns the old one;
- `fetch_add`, `fetch_sub`, `fetch_and`, `fetch_or`, `fetch_xor`, `fetch_max` and `fetch_min` change the value and return the old one (`fetch_add` wraps on overflow, in a debug build too);
- `compare_exchange`, which is next.

Each takes an `Ordering`, here `Relaxed`. For the first half of this lesson you can ignore it: it never changes what an operation does to *its own* value.",
        )
        .text(
            "`fetch_add` is one step. A `load` followed by a `store` is two, and another thread can run between them: that is the lost update of the threads lesson, whichever ordering you write. When the change you need is not one of the ready-made ones, you build it from **compare-exchange**:

```rust
counter.compare_exchange(cur, new, Relaxed, Relaxed)
```

In one indivisible step: if the value is still `cur`, replace it with `new` and return `Ok(cur)`; otherwise change nothing and return `Err` holding the value found. (It takes two orderings: one for when it succeeds, one for when it fails.)

Around it goes a retry loop. Read, compute, try to put the result in; if another thread got there first, compute again from what it left:

```rust
fn increment(counter: &AtomicU64) {
    let mut cur = counter.load(Relaxed);
    loop {
        let new = cur + 1;
        match counter.compare_exchange(cur, new, Relaxed, Relaxed) {
            Ok(_) => return,
            Err(seen) => cur = seen,
        }
    }
}
```

This does what `fetch_add(1)` does, more slowly. The pattern earns its place when the middle line is something no single instruction does: add but never past a limit, or link a node into a list.

No thread ever waits for another here. In this loop a compare-exchange fails only because another thread's has succeeded, so at every moment somebody is getting work done. That property is called **lock-free**.",
        )
        .figure(
            fig("atom-cas"),
            "Two threads each run `increment` once. Step them in any order you like: the outlined line is the one a thread runs next.",
        )
        .goal(
            "fail",
            "Make one compare-exchange fail, and still finish with the counter at 2.",
            fig("atom-cas"),
            "done=1&total=2&failed=1",
            "Let both threads load 0 before either exchanges. The first exchange finds 0, as it expected, and writes 1. The second also expected 0, finds 1, and fails: it takes 1 as its new `cur`, computes 2, and succeeds. No update is lost, because the write happens only if nobody else wrote in between. With a plain `load` and `store` the second thread would have written 1 over 1 and the counter would have ended at 1.",
        )
        .hint("Step both threads through their load before either reaches the compare-exchange.")
        .number(
            "interleavings",
            "A thread's first attempt is three steps: load, compute, compare-exchange. Its own steps stay in order, but two threads can interleave theirs freely. In how many different orders can the six steps of two threads run?",
            20.0,
            "orders",
            "An order is decided by which three of the six places belong to thread A: 6! ÷ (3! × 3!) = 20. In only 2 of the 20 do both exchanges succeed at the first attempt, the two where one thread runs all three steps before the other loads; in the other 18 one exchange fails and is retried.

The count explodes: two threads of ten steps each have 184 756 orders. A test that passes a thousand times has walked a sliver of them, mostly the same few, which is why passing tests prove little about concurrent code. **Loom**, a Rust library, exists for this: it runs a test again and again and steers the threads through the possible executions, one after another.",
        )
        .hint("Choose which three of the six places are thread A's. The rest are thread B's, in order.")
        .number(
            "retries",
            "Now three threads each run `increment` once. Over every possible schedule, what is the largest number of compare-exchanges that can fail before all three are done?",
            3.0,
            "failures",
            "A compare-exchange fails only when another thread's succeeded since this thread last looked. There are three successes. The first can spoil the attempts of the two other threads, the second that of the one thread still running, the third nobody's: 2 + 1 + 0 = 3. To get there, let all three load 0, let A succeed, let B and C both fail, then let B succeed before C tries again.

Every failure is paid for by a success somewhere else, so the three threads together always finish in a bounded number of steps. One unlucky thread, though, can lose again and again while the others win: lock-free promises progress for the whole, not for each.",
        )
        .with(fig("atom-cas").set("threads", 3))
        .hint("Each success can make every thread that is still trying fail once. How many are still trying after the first success, and after the second?")
        .text(
            "What does the processor do to make an operation indivisible?

- **x86-64** has instructions that read, change and write memory in one go, and a `lock` prefix that makes one of them indivisible: `lock xadd` for `fetch_add` (`lock add` when the old value is not used), `lock cmpxchg` for compare-exchange. The core holds the cache line for itself for the length of the instruction.
- **ARM** started with a pair of instructions instead. `ldxr` (load exclusive) reads a value and marks the address; `stxr` (store exclusive) writes only if nothing has touched the address since, and reports whether it did. `fetch_add` is then a small loop: load, add, try to store, go round again if the store was refused. ARMv8.1 added single instructions for the same jobs, the **LSE** extension: `ldadd`, `cas`, `swp`.

Your server has LSE. It is the flag called `atomics`:

```bash
grep -m1 -o atomics /proc/cpuinfo
```

prints `atomics` there (`/proc` is Linux; a Mac has no such file). Because a program built for ARM Linux must also run on older cores, rustc by default turns `fetch_add` into a call to a small helper, `__aarch64_ldadd8_relax`, which picks one way or the other when it runs. Compile with `-C target-cpu=native` and the call becomes the one instruction, `ldadd`.

The pair explains `compare_exchange_weak`. A store-exclusive may be refused although the value was the expected one, for example when the core was interrupted between the two instructions. `compare_exchange` hides this with a loop of its own; `compare_exchange_weak` is allowed to return `Err` with the value unchanged, and saves that inner loop. Inside a retry loop, use `_weak`; for a single attempt, the strong one. On x86 the two are the same instruction.

**Cost.** Left alone with its cache line, a `fetch_add` takes a few nanoseconds. When several cores write the same atomic it is another matter. Only one core at a time can write a cache line (\"Many at once\" in How bits move), so before each increment the line must travel from the core that wrote last, and that costs about as much as a cache miss answered by another core: tens of nanoseconds. Four threads hammering one counter can get fewer increments done than one thread alone. It is false sharing, except that the sharing is real. Two *different* atomics written by different threads suffer the same way when they share a line; `#[repr(align(64))]` from the layout lesson gives each its own.",
        )
        .about(
            "contended",
            "Suppose a `fetch_add` takes 5 ns when its core already has the line, and 50 ns when the line must first come from another core. Four threads each count 10 million rows on one shared `AtomicU64`, and nearly every increment finds the line elsewhere. About how many seconds of processor time go into counting?",
            2.0,
            0.2,
            "s",
            "4 × 10 000 000 = 40 000 000 increments at 50 ns each: 2 seconds. One thread doing all 40 million alone would spend 40 000 000 × 5 ns = 0.2 s, so sharing the counter made the counting ten times as dear. The 5 and the 50 differ from machine to machine; the ratio is what to remember.

The cure is to share less. Let each thread count in a local variable and add its total to the atomic once, at the end or every few thousand rows: four `fetch_add`s in place of 40 million. For the same reason a counter that is bumped very often is usually kept as one count per thread, summed when somebody asks.",
        )
        .hint("Count the increments, then multiply by the time of a contended one.")
        .text(
            "Now the argument you have been ignoring. Within one thread a program behaves *as if* its lines ran in the order you wrote them. Only as if: the compiler and the processor both reorder work wherever one thread alone could not tell the difference. Another thread, watching the same memory, can tell.

The mildest case exists on every modern processor, x86 included. A store does not go straight to the cache. It waits first in the core's **store buffer**, so that the core need not stall until it owns the line. The core's own later loads of that location see the waiting value; other cores do not, until the store leaves the buffer. Meanwhile the core carries on, and may load *other* locations.

The **store-buffer test** makes this visible. `X` and `Y` start at 0:

```rust
static X: AtomicU64 = AtomicU64::new(0);
static Y: AtomicU64 = AtomicU64::new(0);

let t1 = thread::spawn(|| {
    X.store(1, Relaxed);
    Y.load(Relaxed) // r1
});
let t2 = thread::spawn(|| {
    Y.store(1, Relaxed);
    X.load(Relaxed) // r2
});
```

If the four operations took place one after another, in any order at all, the store that came first would be seen by the other thread's load: at least one of `r1` and `r2` would be 1.",
        )
        .figure(
            fig("atom-buffer"),
            "Two cores, each with a store buffer in front of the memory they share. Step the threads, and press a buffer to let its store through. Try different orders and watch which pairs of results you can produce.",
        )
        .goal(
            "both0",
            "Make both threads read 0.",
            fig("atom-buffer"),
            "r1=0&r2=0",
            "Run both stores, then both loads, and only then let the buffers drain. Each store is still waiting in its own core's buffer when the other core loads, so each load finds the old 0 in memory. No order of four operations, one after another, explains the result: for thread 1 to read 0 its load must come before thread 2's store, which comes before thread 2's load, which must come before thread 1's store, which comes before thread 1's load. The processor did nothing wrong. Each thread, by itself, saw exactly what it wrote.",
        )
        .hint("A buffer drains only when you press it. Do all four steps of the threads first.")
        .text(
            "What you produced is allowed by the language as well as by the processor. `Relaxed` promises that the operation is atomic and promises nothing about its order against operations on other memory.

`SeqCst`, **sequentially consistent**, is the strongest ordering: all the `SeqCst` operations of the whole program take place in one single order that every thread agrees with. With all four operations of the test `SeqCst`, \"one after another\" is true again, and both reading 0 is impossible.

It has a price. On x86 a `SeqCst` store is compiled to `xchg`, an instruction that does not finish until the store buffer is empty, where every other store and every load is a plain `mov`. The core waits where it would have carried on. The figure shows a `SeqCst` store the same way: it goes straight through to memory.",
        )
        .number(
            "outcomes",
            "With every operation `SeqCst`, how many different pairs of results (r1, r2) can a run of the test end with? Use the figure to find them.",
            3.0,
            "pairs",
            "Three: (0, 1) when thread 1 runs first, (1, 0) when thread 2 does, and (1, 1) when both stores come before both loads. With `Relaxed` there are four, the fourth being (0, 0).

`Release` stores with `Acquire` loads also allow all four. That pair orders what comes before a store and what comes after the load that reads it, never a thread's own store before its own later load. In the (0, 0) run neither load reads the other's store, so no happens-before forms at all. Nothing but `SeqCst` puts a store before a later load of something else. \"Raise my flag, then look at yours\" is the pattern that needs it; it is how two threads agree which of them may go first.",
        )
        .with(fig("atom-buffer").set("order", "seqcst"))
        .hint("Try thread 1 first, thread 2 first, and both stores before both loads.")
        .text(
            "x86 allows that one reordering and no other: a store may still be in the buffer when a later load of another location is done. Stores leave the buffer in the order they were made, and loads are seen in order. x86 is **strongly ordered**.

ARM, which means your server and any Mac with Apple silicon, is **weakly ordered**: two stores to different locations may become visible to other cores in either order, and two loads may be carried out in either order. Code that was right only by luck on an Intel laptop fails there.

The test for it is **message passing**. One thread writes data and then raises a flag; another checks the flag and then reads the data:

```rust
static DATA: AtomicU64 = AtomicU64::new(0);
static READY: AtomicBool = AtomicBool::new(false);

fn writer() {
    DATA.store(42, Relaxed);
    READY.store(true, Release);
}

fn reader() -> Option<u64> {
    if READY.load(Acquire) {
        Some(DATA.load(Relaxed))
    } else {
        None
    }
}
```

What the language guarantees is stated with one relation. **A happens-before B** means that B is certain to see everything A did. Within a thread, each statement happens-before the next. Between threads only a few things create it: spawning a thread and joining it, unlocking a mutex and the next locking of it, and this pair:

> If a load with `Acquire` reads the value written by a store with `Release`, then everything the storing thread did up to that store happens-before everything the loading thread does from that load on.

So when the reader gets `true`, the store of 42 happens-before its load of `DATA`, and it must read 42. Weaken either side to `Relaxed` and there is no happens-before: the reader may see the flag and the old data.",
        )
        .figure(
            fig("atom-publish"),
            "A weakly ordered machine, with both operations on the flag `Relaxed`. Press a line of code to run it, and a waiting store to make it visible to the other core. The last line counts, over every schedule, how many end badly.",
        )
        .goal(
            "stale",
            "Make the reader see `READY` as true and still read the old `DATA`, 0.",
            fig("atom-publish"),
            "stale=1",
            "There are two ways, one on each side. On the writer's side: run both stores, then let `READY = true` out of the buffer ahead of `DATA = 42`; the reader finds the flag up and the data not yet there. On the reader's side: let its core run the `DATA` load ahead, while memory still holds 0, and only then load the flag, by now true. The core guessed that the branch would be taken, fetched early, and nothing on a weakly ordered machine obliges it to fetch again.

If `DATA` were ordinary memory in place of an atomic, a buffer the writer fills for instance, this would be more than a stale value. It would be a data race, which is undefined behaviour.",
        )
        .hint("Run both of the writer's stores. Which of the two waiting stores can you make visible first?")
        .choice(
            "weakest",
            "On the ARM machine, which is the weakest choice for the two operations on `READY` that leaves no schedule with a stale read? Try each on the figure.",
            &[
                "Release on the store; the load can stay Relaxed",
                "Acquire on the load; the store can stay Relaxed",
                "Release on the store and Acquire on the load",
                "Nothing weaker than SeqCst on both",
            ],
            2,
            "It takes both ends. `Release` alone keeps the flag's store behind the data's, but the reader's core may still load `DATA` ahead of the flag. `Acquire` alone keeps the reader's loads in order, but the flag may become visible before the data. Only a `Release` store read by an `Acquire` load makes a happens-before. `SeqCst` would work too, and on x86 would pay for a promise this code does not use: nobody here stores one thing and then loads another. The operations on `DATA` itself can stay `Relaxed`; their order comes from the flag.

Switch the figure to x86: no setting fails, because that hardware keeps stores and loads in order anyway. That is exactly how a wrong `Relaxed` survives every test on an Intel laptop and then fails on an ARM server. (Even on x86 the compiler remains free to reorder two `Relaxed` stores, so the code is wrong there as well, only quieter.)",
        )
        .with(fig("atom-publish"))
        .hint("The figure counts the schedules that end with a stale read. Switch on one ordering at a time, and then both.")
        .text(
            "The whole list, as Rust defines it, following the C++ standard:

- `Relaxed`: the operation is atomic, and that is all. Even so, all threads agree on one order of the changes to any *one* atomic, and a thread never sees that atomic go back to an older value.
- `Release`, for an operation that stores, and `Acquire`, for one that loads: the happens-before pair above.
- `AcqRel`, for an operation that loads and stores at once (`swap`, `fetch_add`, a `compare_exchange` that succeeds): `Acquire` for its load and `Release` for its store.
- `SeqCst`: `Acquire`, `Release` or `AcqRel` according to the operation, and in addition one order of all `SeqCst` operations that every thread agrees with.

The compiler refuses the combinations that mean nothing. `c.store(1, Ordering::Acquire)` does not compile:

```
error: atomic stores cannot have `Acquire` or `AcqRel` ordering
```

Rules of thumb:

- A counter or a statistic that is only reported: `Relaxed`.
- A flag or a pointer that tells another thread \"the data is there\": `Release` to publish, `Acquire` to check.
- \"Store mine, then load yours\" between threads: `SeqCst`.
- In doubt: `SeqCst`. It is never wrong where a weaker ordering is right, only slower. Weaken it when you can write the reason in a comment.",
        )
        .text(
            "A **spin lock** shows the pair at work:

```rust
use std::hint;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};

pub struct SpinLock {
    locked: AtomicBool,
}

impl SpinLock {
    pub fn lock(&self) {
        while self
            .locked
            .compare_exchange_weak(false, true, Acquire, Relaxed)
            .is_err()
        {
            hint::spin_loop();
        }
    }

    pub fn unlock(&self) {
        self.locked.store(false, Release);
    }
}
```

`lock` goes round until it is the one that changes `false` to `true`. `unlock` is a `Release` store and the successful exchange that reads its `false` is an `Acquire` load, so everything the last owner did while it held the lock happens-before the next owner's work: the same promise a `Mutex` makes. `hint::spin_loop()` tells the processor that this is a busy wait (it is `pause` on x86 and `isb` on your ARM server). A spinning thread burns its core for as long as it waits, so reach for `Mutex` unless the lock is held for a handful of instructions and you have measured.

`Arc` uses three orderings for its count, each with a reason. In outline:

```rust
// Arc::clone
self.inner().strong.fetch_add(1, Relaxed);

// Arc::drop
if self.inner().strong.fetch_sub(1, Release) != 1 {
    return;
}
atomic::fence(Acquire);
// now drop the value; the allocation goes when the last Weak has gone too
```

- The increment is `Relaxed`: whoever clones already holds a reference, so the count cannot reach zero meanwhile, and the increment announces nothing.
- The decrement is `Release`: giving up a reference says \"I have finished with the value\".
- The one thread that takes the count to zero runs `fence(Acquire)`, which gives the load its `fetch_sub` just did the force of `Acquire`. Every other thread's last use of the value now happens-before the free. Only that one thread pays for it.",
        )
        .multi(
            "relaxed",
            "Tick every operation for which `Relaxed` is enough.",
            &[
                "`ROWS.fetch_add(1, …)` in the workers of a pipeline, where a progress bar loads the total now and then.",
                "The store that raises `READY` after the writer has filled a buffer the reader will go on to read.",
                "The loads of a `STOP` flag that worker loops check on every pass to know when to leave. Nothing else is handed over.",
                "The store of `false` that unlocks a spin lock.",
                "The increment of the count in `Arc::clone`.",
            ],
            &[0, 2, 4],
            "`Relaxed` is enough when the value of that one atomic is the whole message: a running total, a signal to stop, a count that only says how many references exist. Each of those is read as it is, and nobody draws a conclusion about other memory from it.

It is not enough when the operation tells another thread that *other* memory is ready. Raising `READY` says the buffer is filled; unlocking says the data behind the lock is in order. Both must be `Release`, and the thread that acts on them must read with `Acquire`.",
        )
        .hint("For each, ask: does the thread that sees this value go on to rely on other memory being ready?")
        .text(
            "An atomic can hold a pointer, and that is where lock-free data structures begin. The simplest is a stack: `head` is an `AtomicPtr<Node>`, each node holds a value and a `next` pointer, and `pop` is the retry loop you know:

```rust
pub fn pop(&self) -> Option<u64> {
    let mut head = self.head.load(Acquire);
    loop {
        if head.is_null() {
            return None;
        }
        // Not sound once a second thread pops: see below.
        let next = unsafe { (*head).next };
        match self.head.compare_exchange_weak(head, next, AcqRel, Acquire) {
            Ok(_) => return Some(unsafe { Box::from_raw(head) }.value),
            Err(seen) => head = seen,
        }
    }
}
```

With one thread popping, this is right. With two it is not, and the orderings are not at fault. The compare-exchange asks one question, \"is `head` still this address?\", and takes a yes to mean \"nothing has happened since I looked\".",
        )
        .goal(
            "aba",
            "The stack holds A, B and C, with A on top. Thread 1 runs `pop` a line at a time. Thread 2 pops twice, frees the second node and pushes the first one back. Step them so that thread 1's compare-exchange succeeds and leaves `head` pointing at freed memory.",
            fig("atom-aba"),
            "dangling=1",
            "Let thread 1 load `head` (A) and read `next` (B), and stop there. Now run all of thread 2: it pops A, pops B, frees B and pushes A back, with C beneath it. `head` holds A's address again. It was A, then B, then A, which is why this is called the **ABA problem**. Thread 1's compare-exchange compares addresses, finds the one it expected, and writes the `next` it read long ago: B, which is freed memory. C is still allocated and nothing points to it.

The same happens with no node pushed back at all, when the allocator gives a new node the address of one just freed, which allocators like to do.

Switch on the version counter and repeat. Now `head` carries a number that every change increases, and the exchange compares both. The addresses match, the versions do not, and thread 1 starts again and pops correctly.",
        )
        .hint("Thread 1 must load head and read next before thread 2 does anything, and exchange only after thread 2 has finished.")
        .text(
            "The version counter cures that failure and not the deeper one. Step the figure another way: let thread 2 pop A, let thread 1 load `head` (now B), let thread 2 pop B and free it, and then let thread 1 read `(*head).next`. It reads a freed node, a use after free, before any compare-exchange has had the chance to fail.

The root of it is **reclamation**: a thread may free a node only when no other thread still holds a pointer to it, and without a lock it cannot know. A language with a garbage collector has this solved for it, because a node cannot be reused while anyone can still reach it. Without one, the known answers are **hazard pointers** (each thread publishes the pointers it is using) and **epoch-based reclamation** (a free is put off until every thread has moved on). Both are beyond this lesson. The queues of this course's build sidestep the question: they are rings of slots allocated once and never freed while the queue lives.

Nobody checks such code by eye, or by running it a few times. Besides Loom there are **ThreadSanitizer**, which watches a real run and reports data races, and **Miri**, which interprets the program, reports undefined behaviour including data races, and can hand a `Relaxed` load an older value as a weak machine would. The build's README shows how to run them.",
        )
        .text(
            "**What you can do now**

- Build an update from `compare_exchange` and a retry loop, and count the orders in which two threads' steps can interleave.
- Say what the processor does for an atomic operation on x86 and on ARM, and why a contended counter is slow.
- State what each of the five orderings promises, and choose: `Relaxed` for a counter, `Release` and `Acquire` to publish, `SeqCst` for \"store mine, load yours\" and when in doubt.
- Predict the results of the store-buffer and the message-passing tests, and explain why a wrong `Relaxed` shows on ARM before it shows on x86.
- Recognise the ABA problem, and say why freeing memory is the hard part of lock-free code.

Next: async, with futures and the executors that run them.",
        )
}

// What the figures share.

/// `text` cut at its spaces into lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// What just happened, under a drawing: one or two centred lines from `y`.
fn told(svg: &mut Svg, y: f64, text: &str) {
    for (i, line) in wrap(text, 62).iter().take(2).enumerate() {
        svg.text((200.0, y + 15.0 * i as f64), "lf-mid lf-small", line);
    }
}

/// A line of code in a thread's box, outlined when it is the next to run.
fn code_row(svg: &mut Svg, (x, y, w): (f64, f64, f64), code: &str, next: bool) {
    svg.rect(
        (x, y, w, 20.0),
        4.0,
        if next { "lf-bit lf-chosen" } else { "lf-soft" },
    );
    svg.text((x + 5.0, y + 14.0), "lf-mono lf-small", code);
}

/// A value a thread may not have read yet.
fn or_unknown<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| "?".to_owned(), |v| v.to_string())
}

// The compare-exchange loop.

/// Where a thread is in `increment`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Load,
    Compute,
    Exchange,
    Done,
}

/// One thread running `increment` once.
#[derive(Clone, Copy, Debug)]
struct Worker {
    phase: Phase,
    cur: Option<u64>,
    new: Option<u64>,
    failed: usize,
}

const THREADS: [&str; 3] = ["A", "B", "C"];

/// Two or three threads, each adding one to a shared counter through a
/// compare-exchange loop, stepped one line at a time.
#[derive(Clone, Debug)]
pub struct CasLoop {
    counter: u64,
    workers: Vec<Worker>,
    /// The thread that stepped last.
    last: Option<usize>,
    told: String,
}

impl CasLoop {
    /// `threads` is 2 or 3.
    pub fn new(spec: &FigureSpec) -> Self {
        let threads = if spec.whole("threads", 2) >= 3 { 3 } else { 2 };
        let mut me = Self {
            counter: 0,
            workers: Vec::new(),
            last: None,
            told: String::new(),
        };
        me.reset(threads);
        me
    }

    fn reset(&mut self, threads: usize) {
        self.counter = 0;
        self.workers = vec![
            Worker {
                phase: Phase::Load,
                cur: None,
                new: None,
                failed: 0,
            };
            threads
        ];
        self.last = None;
        self.told.clear();
    }

    fn finished(&self) -> usize {
        self.workers
            .iter()
            .filter(|w| w.phase == Phase::Done)
            .count()
    }

    fn done(&self) -> bool {
        self.finished() == self.workers.len()
    }

    fn failed(&self) -> usize {
        self.workers.iter().map(|w| w.failed).sum()
    }

    /// Runs the next line of thread `i`.
    fn step(&mut self, i: usize) {
        let Some(worker) = self.workers.get_mut(i) else {
            return;
        };
        let name = THREADS[i];
        let counter = self.counter;
        self.told = match worker.phase {
            Phase::Load => {
                worker.cur = Some(counter);
                worker.phase = Phase::Compute;
                format!("Thread {name} loads the counter: cur = {counter}")
            }
            Phase::Compute => {
                let new = worker.cur.unwrap_or(0) + 1;
                worker.new = Some(new);
                worker.phase = Phase::Exchange;
                format!("Thread {name} computes new = cur + 1 = {new}")
            }
            Phase::Exchange => {
                let (cur, new) = (worker.cur.unwrap_or(0), worker.new.unwrap_or(0));
                if counter == cur {
                    self.counter = new;
                    worker.phase = Phase::Done;
                    format!(
                        "Thread {name}: compare_exchange({cur}, {new}) succeeds, the counter is {new}"
                    )
                } else {
                    worker.failed += 1;
                    worker.cur = Some(counter);
                    worker.new = None;
                    worker.phase = Phase::Compute;
                    format!(
                        "Thread {name}: compare_exchange({cur}, {new}) fails, the counter is {counter}, so cur = {counter}"
                    )
                }
            }
            Phase::Done => return,
        };
        self.last = Some(i);
    }
}

impl Figure for CasLoop {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.rect((130.0, 4.0, 140.0, 44.0), 6.0, "lf-c2");
        svg.text(
            (200.0, 19.0),
            "lf-mid lf-small lf-muted",
            "the shared counter",
        );
        svg.text((200.0, 41.0), "lf-mid lf-digit", &self.counter.to_string());
        let n = self.workers.len();
        let width = (400.0 - 4.0 * (n as f64 + 1.0)) / n as f64;
        for (i, worker) in self.workers.iter().enumerate() {
            let x = 4.0 + i as f64 * (width + 4.0);
            let class = if self.last == Some(i) {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            };
            svg.rect((x, 56.0, width, 142.0), 6.0, class);
            svg.text(
                (x + width / 2.0, 73.0),
                "lf-mid lf-bold",
                &format!("Thread {}", THREADS[i]),
            );
            let rows = [
                (Phase::Load, "cur = load()"),
                (Phase::Compute, "new = cur + 1"),
                (Phase::Exchange, "compare_exchange"),
            ];
            for (row, (phase, code)) in rows.into_iter().enumerate() {
                code_row(
                    &mut svg,
                    (x + 4.0, 82.0 + 23.0 * row as f64, width - 8.0),
                    code,
                    worker.phase == phase,
                );
            }
            svg.text(
                (x + 10.0, 168.0),
                "lf-mono lf-small",
                &format!(
                    "cur = {}  new = {}",
                    or_unknown(worker.cur),
                    or_unknown(worker.new)
                ),
            );
            svg.text(
                (x + 10.0, 188.0),
                "lf-small lf-muted",
                &format!("failed: {}", worker.failed),
            );
            if worker.phase == Phase::Done {
                svg.text((x + width - 10.0, 188.0), "lf-end lf-small lf-good", "done");
            }
        }
        svg.text(
            (200.0, 222.0),
            "lf-mid lf-big",
            &format!(
                "{} of {} done · {}",
                self.finished(),
                n,
                counted(self.failed(), "failed exchange", "failed exchanges")
            ),
        );
        let event = if self.told.is_empty() {
            "nothing has run yet"
        } else {
            &self.told
        };
        told(&mut svg, 241.0, event);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls: Vec<Control> = self
            .workers
            .iter()
            .enumerate()
            .map(|(i, worker)| {
                let (id, label) = [("a", "Step A"), ("b", "Step B"), ("c", "Step C")][i];
                button(id, label, worker.phase != Phase::Done)
            })
            .collect();
        controls.push(button("again", "Start again", true));
        controls
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("a") => self.step(0),
            Some("b") => self.step(1),
            Some("c") => self.step(2),
            Some("again") => self.reset(self.workers.len()),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let n = self.workers.len();
        if self.told.is_empty() {
            return format!(
                "{n} threads are each about to add 1 to a shared counter of 0 through a compare-exchange loop; nothing has run yet."
            );
        }
        format!(
            "{}. The counter is {}, {} of {n} threads have finished and {} so far.",
            self.told,
            self.counter,
            self.finished(),
            counted(
                self.failed(),
                "compare-exchange has failed",
                "compare-exchanges have failed"
            )
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "total" => want.parse() == Ok(self.counter),
            "failed" => want.parse() == Ok(self.failed()),
            "threads" => want.parse() == Ok(self.workers.len()),
            _ => false,
        })
    }
}

// The store-buffer test.

/// The orderings the store-buffer test is run with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strength {
    Relaxed,
    ReleaseAcquire,
    SeqCst,
}

impl Strength {
    const ALL: [Self; 3] = [Self::Relaxed, Self::ReleaseAcquire, Self::SeqCst];

    fn key(self) -> &'static str {
        match self {
            Self::Relaxed => "relaxed",
            Self::ReleaseAcquire => "release",
            Self::SeqCst => "seqcst",
        }
    }

    fn store(self) -> &'static str {
        match self {
            Self::Relaxed => "Relaxed",
            Self::ReleaseAcquire => "Release",
            Self::SeqCst => "SeqCst",
        }
    }

    fn load(self) -> &'static str {
        match self {
            Self::Relaxed => "Relaxed",
            Self::ReleaseAcquire => "Acquire",
            Self::SeqCst => "SeqCst",
        }
    }
}

/// One thread of the test on its core.
#[derive(Clone, Copy, Debug, Default)]
struct Core {
    /// How many of its two operations have run.
    ran: u8,
    /// Its store is waiting in the store buffer.
    buffered: bool,
    /// What its load returned.
    read: Option<u8>,
}

const PLACES: [&str; 2] = ["X", "Y"];

/// The store-buffer test on two cores: thread 1 stores X and loads Y,
/// thread 2 stores Y and loads X, and each store waits in its core's
/// buffer until it is let through.
#[derive(Clone, Debug)]
pub struct StoreBuffer {
    order: Strength,
    /// X and Y as every core sees them.
    memory: [u8; 2],
    cores: [Core; 2],
    /// The results of the runs finished with these orderings.
    seen: BTreeSet<(u8, u8)>,
    told: String,
}

impl StoreBuffer {
    /// `order` is `relaxed`, `release` or `seqcst`.
    pub fn new(spec: &FigureSpec) -> Self {
        let order = Strength::ALL
            .into_iter()
            .find(|o| o.key() == spec.text("order", "relaxed"))
            .unwrap_or(Strength::Relaxed);
        Self {
            order,
            memory: [0; 2],
            cores: [Core::default(); 2],
            seen: BTreeSet::new(),
            told: String::new(),
        }
    }

    fn again(&mut self) {
        self.memory = [0; 2];
        self.cores = [Core::default(); 2];
        self.told.clear();
    }

    /// Both loads' results, once both have run.
    fn result(&self) -> Option<(u8, u8)> {
        Some((self.cores[0].read?, self.cores[1].read?))
    }

    /// Runs the next operation of thread `t` (0 or 1).
    fn step(&mut self, t: usize) {
        let (mine, other, n) = (PLACES[t], PLACES[1 - t], t + 1);
        match self.cores[t].ran {
            0 => {
                if self.order == Strength::SeqCst {
                    self.memory[t] = 1;
                    self.told = format!(
                        "Thread {n} stores {mine} = 1 with SeqCst: it is in memory before the thread goes on"
                    );
                } else {
                    self.cores[t].buffered = true;
                    self.told = format!(
                        "Thread {n}'s store {mine} = 1 waits in its buffer: memory still has {mine} = 0"
                    );
                }
                self.cores[t].ran = 1;
            }
            1 => {
                let value = self.memory[1 - t];
                self.cores[t].read = Some(value);
                self.cores[t].ran = 2;
                self.told = format!("Thread {n} loads {other} from memory: r{n} = {value}");
                if let Some(result) = self.result() {
                    self.seen.insert(result);
                    // The run is over: what still waits drains.
                    let mut drained = false;
                    for core in 0..2 {
                        if self.cores[core].buffered {
                            self.cores[core].buffered = false;
                            self.memory[core] = 1;
                            drained = true;
                        }
                    }
                    if drained {
                        self.told.push_str("; then the buffers drain");
                    }
                }
            }
            _ => {}
        }
    }

    /// Lets the store waiting in core `t`'s buffer reach memory.
    fn flush(&mut self, t: usize) {
        if t < 2 && self.cores[t].buffered {
            self.cores[t].buffered = false;
            self.memory[t] = 1;
            self.told = format!("Thread {}'s store reaches memory: {} = 1", t + 1, PLACES[t]);
        }
    }

    fn results(&self) -> String {
        format!(
            "r1 = {}, r2 = {}",
            or_unknown(self.cores[0].read),
            or_unknown(self.cores[1].read)
        )
    }

    fn seen_text(&self) -> String {
        self.seen
            .iter()
            .map(|(a, b)| format!("({a}, {b})"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl Figure for StoreBuffer {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (t, core) in self.cores.iter().enumerate() {
            let x = 4.0 + 198.0 * t as f64;
            let (mine, other, n) = (PLACES[t], PLACES[1 - t], t + 1);
            svg.rect((x, 4.0, 194.0, 86.0), 6.0, "lf-box");
            svg.text(
                (x + 97.0, 21.0),
                "lf-mid lf-bold",
                &format!("Thread {n}, on core {n}"),
            );
            code_row(
                &mut svg,
                (x + 5.0, 30.0, 184.0),
                &format!("{mine}.store(1, {})", self.order.store()),
                core.ran == 0,
            );
            code_row(
                &mut svg,
                (x + 5.0, 54.0, 184.0),
                &format!("r{n} = {other}.load({})", self.order.load()),
                core.ran == 1,
            );
            // The core's store buffer, pressed to let its store through.
            let place = (x + 17.0, 100.0, 160.0, 40.0);
            if core.buffered {
                let label =
                    format!("Core {n}'s store buffer holds {mine} = 1: let it reach memory");
                svg.hit(&format!("flush:{t}"), &label, |s| {
                    s.rect(place, 6.0, "lf-bit lf-fill-warn");
                    s.text(
                        (x + 97.0, 117.0),
                        "lf-mid lf-small",
                        &format!("store buffer: {mine} = 1"),
                    );
                    s.text(
                        (x + 97.0, 132.0),
                        "lf-mid lf-tiny lf-muted",
                        "press to let it reach memory",
                    );
                });
                svg.arrow((x + 97.0, 142.0), (x + 97.0, 160.0), "lf-accent-line");
            } else {
                svg.rect(place, 6.0, "lf-box");
                svg.text(
                    (x + 97.0, 124.0),
                    "lf-mid lf-small lf-muted",
                    "store buffer: empty",
                );
                svg.arrow((x + 97.0, 142.0), (x + 97.0, 160.0), "lf-line lf-thin");
            }
        }
        svg.rect((50.0, 162.0, 300.0, 46.0), 6.0, "lf-c2");
        svg.text(
            (200.0, 177.0),
            "lf-mid lf-small lf-muted",
            "memory, as every core sees it",
        );
        svg.text(
            (101.0, 199.0),
            "lf-mid lf-mono lf-bold",
            &format!("X = {}", self.memory[0]),
        );
        svg.text(
            (299.0, 199.0),
            "lf-mid lf-mono lf-bold",
            &format!("Y = {}", self.memory[1]),
        );
        let verdict = match self.result() {
            Some((0, 0)) => format!("{}: both read 0", self.results()),
            _ => self.results(),
        };
        svg.text((200.0, 234.0), "lf-mid lf-big", &verdict);
        let event = if self.told.is_empty() {
            "nothing has run yet"
        } else {
            &self.told
        };
        told(&mut svg, 254.0, event);
        svg.text(
            (200.0, 298.0),
            "lf-mid lf-small lf-muted",
            &if self.seen.is_empty() {
                "no run finished yet with these orderings".to_owned()
            } else {
                format!("results (r1, r2) seen so far: {}", self.seen_text())
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = Strength::ALL
            .iter()
            .position(|o| *o == self.order)
            .unwrap_or(0);
        vec![
            pick(
                "order",
                "Orderings",
                &["Relaxed", "Release, Acquire", "SeqCst"],
                chosen,
            ),
            button("t1", "Step thread 1", self.cores[0].ran < 2),
            button("t2", "Step thread 2", self.cores[1].ran < 2),
            button("again", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(order) = action.picked("order") {
            self.order = Strength::ALL[order.min(Strength::ALL.len() - 1)];
            self.seen.clear();
            self.again();
        }
        if let Some(core) = action.hit("flush:").and_then(|t| t.parse::<usize>().ok()) {
            self.flush(core);
        }
        match action.pressed() {
            Some("t1") => self.step(0),
            Some("t2") => self.step(1),
            Some("again") => self.again(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let setting = format!(
            "{} stores and {} loads",
            self.order.store(),
            self.order.load()
        );
        if self.told.is_empty() {
            return format!(
                "Thread 1 will store X and load Y, thread 2 will store Y and load X, with {setting}; nothing has run yet and {} seen.",
                counted(self.seen.len(), "result has been", "results have been")
            );
        }
        let seen = if self.seen.is_empty() {
            "No run has finished yet".to_owned()
        } else {
            format!(
                "Results (r1, r2) seen so far with {setting}: {}",
                self.seen_text()
            )
        };
        format!(
            "{}. Memory holds X = {} and Y = {}; {}. {seen}.",
            self.told,
            self.memory[0],
            self.memory[1],
            self.results()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "r1" => want.parse().ok() == self.cores[0].read && self.cores[0].read.is_some(),
            "r2" => want.parse().ok() == self.cores[1].read && self.cores[1].read.is_some(),
            "done" => (want == "1") == self.result().is_some(),
            "order" => want == self.order.key(),
            "seen" => want.parse() == Ok(self.seen.len()),
            _ => false,
        })
    }
}

// Message passing: a flag that publishes data.

/// Where one of the writer's two stores is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// Not run yet.
    Waiting,
    /// In the writer's store buffer: the reader's core cannot see it.
    Buffered,
    /// In memory.
    Visible,
}

/// One thing that can happen next in the message-passing test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    /// The writer runs its next store.
    Write,
    /// The store of DATA leaves the buffer.
    FlushData,
    /// The store of READY leaves the buffer.
    FlushFlag,
    /// The reader loads READY.
    LoadFlag,
    /// The reader loads DATA.
    LoadData,
}

impl Move {
    const ALL: [Self; 5] = [
        Self::Write,
        Self::FlushData,
        Self::FlushFlag,
        Self::LoadFlag,
        Self::LoadData,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::FlushData => "flush:data",
            Self::FlushFlag => "flush:flag",
            Self::LoadFlag => "load:flag",
            Self::LoadData => "load:data",
        }
    }
}

/// How the reader's run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// READY was false: it read nothing.
    NotReady,
    /// READY was true and DATA was 42.
    Fine,
    /// READY was true and DATA was still 0.
    Stale,
}

const PAYLOAD: u8 = 42;

/// The message-passing test: a writer stores DATA and then READY, a reader
/// loads READY and then DATA, on a machine that keeps their order (x86) or
/// one that need not (ARM), with the orderings of the two operations on
/// READY to choose.
#[derive(Clone, Debug)]
pub struct Publish {
    arm: bool,
    /// READY is stored with Release (else Relaxed).
    release: bool,
    /// READY is loaded with Acquire (else Relaxed).
    acquire: bool,
    data: Slot,
    flag: Slot,
    /// DATA as loaded ahead of the READY load.
    early: Option<u8>,
    /// What the READY load returned.
    saw: Option<bool>,
    /// The DATA the reader ended with.
    got: Option<u8>,
    /// Of every schedule with these settings, how many end stale, and how
    /// many there are.
    schedules: (usize, usize),
    told: String,
}

impl Publish {
    /// `machine` is `arm` or `x86`; `release` and `acquire` are flags.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            arm: spec.text("machine", "arm") != "x86",
            release: spec.flag("release"),
            acquire: spec.flag("acquire"),
            data: Slot::Waiting,
            flag: Slot::Waiting,
            early: None,
            saw: None,
            got: None,
            schedules: (0, 0),
            told: String::new(),
        };
        me.again();
        me
    }

    fn again(&mut self) {
        self.data = Slot::Waiting;
        self.flag = Slot::Waiting;
        self.early = None;
        self.saw = None;
        self.got = None;
        self.told.clear();
        self.schedules = self.count();
    }

    /// DATA as memory holds it.
    fn memory(&self) -> u8 {
        if self.data == Slot::Visible {
            PAYLOAD
        } else {
            0
        }
    }

    /// Whether the two stores may leave the buffer in either order.
    fn stores_reorder(&self) -> bool {
        self.arm && !self.release
    }

    /// Whether the DATA load may run ahead of the READY load.
    fn loads_reorder(&self) -> bool {
        self.arm && !self.acquire
    }

    fn outcome(&self) -> Option<Outcome> {
        match (self.saw, self.got) {
            (Some(false), _) => Some(Outcome::NotReady),
            (Some(true), Some(PAYLOAD)) => Some(Outcome::Fine),
            (Some(true), Some(_)) => Some(Outcome::Stale),
            _ => None,
        }
    }

    fn can(&self, step: Move) -> bool {
        match step {
            Move::Write => self.flag == Slot::Waiting,
            Move::FlushData => self.data == Slot::Buffered,
            Move::FlushFlag => {
                self.flag == Slot::Buffered && (self.data == Slot::Visible || self.stores_reorder())
            }
            Move::LoadFlag => self.saw.is_none(),
            Move::LoadData => {
                self.got.is_none()
                    && match self.saw {
                        Some(ready) => ready,
                        None => self.early.is_none() && self.loads_reorder(),
                    }
            }
        }
    }

    fn apply(&mut self, step: Move) {
        if !self.can(step) {
            return;
        }
        self.told = match step {
            Move::Write if self.data == Slot::Waiting => {
                self.data = Slot::Buffered;
                "The writer stores DATA = 42: it waits in the store buffer".to_owned()
            }
            Move::Write => {
                self.flag = Slot::Buffered;
                "The writer stores READY = true: it waits in the store buffer".to_owned()
            }
            Move::FlushData => {
                self.data = Slot::Visible;
                "DATA = 42 reaches memory".to_owned()
            }
            Move::FlushFlag => {
                self.flag = Slot::Visible;
                if self.data == Slot::Visible {
                    "READY = true reaches memory".to_owned()
                } else {
                    "READY = true reaches memory ahead of DATA = 42".to_owned()
                }
            }
            Move::LoadFlag => {
                let ready = self.flag == Slot::Visible;
                self.saw = Some(ready);
                match (ready, self.early.take()) {
                    (false, _) => {
                        "The reader loads READY: false, so it does not use DATA".to_owned()
                    }
                    (true, Some(value)) => {
                        self.got = Some(value);
                        format!(
                            "The reader loads READY: true, and keeps the DATA it loaded ahead, {value}"
                        )
                    }
                    (true, None) => "The reader loads READY: true".to_owned(),
                }
            }
            Move::LoadData => {
                let value = self.memory();
                if self.saw.is_some() {
                    self.got = Some(value);
                    format!("The reader loads DATA: {value}")
                } else {
                    self.early = Some(value);
                    format!(
                        "The reader's core runs the DATA load ahead of the READY load: it gets {value}"
                    )
                }
            }
        };
    }

    /// From here, over every order the remaining steps can be taken in
    /// until the reader has finished: how many end with a stale read, and
    /// how many orders there are.
    fn explore(&self) -> (usize, usize) {
        if let Some(outcome) = self.outcome() {
            return (usize::from(outcome == Outcome::Stale), 1);
        }
        let mut total = (0, 0);
        for step in Move::ALL {
            if self.can(step) {
                let mut next = self.clone();
                next.apply(step);
                let (stale, all) = next.explore();
                total.0 += stale;
                total.1 += all;
            }
        }
        total
    }

    /// [`Self::explore`] from the start, with these settings.
    fn count(&self) -> (usize, usize) {
        let mut start = self.clone();
        start.data = Slot::Waiting;
        start.flag = Slot::Waiting;
        start.early = None;
        start.saw = None;
        start.got = None;
        start.explore()
    }

    fn store_order(&self) -> &'static str {
        if self.release { "Release" } else { "Relaxed" }
    }

    fn load_order(&self) -> &'static str {
        if self.acquire { "Acquire" } else { "Relaxed" }
    }

    fn verdict(&self) -> &'static str {
        match self.outcome() {
            None => "The reader has not finished",
            Some(Outcome::NotReady) => "READY was false: nothing was read",
            Some(Outcome::Fine) => "The reader saw READY and DATA = 42",
            Some(Outcome::Stale) => "The reader saw READY and stale DATA = 0",
        }
    }

    fn counted_schedules(&self) -> String {
        match self.schedules {
            (0, all) => format!("none of the {all} schedules ends with a stale read"),
            (stale, all) => format!(
                "{stale} of the {all} schedules {} with a stale read",
                if stale == 1 { "ends" } else { "end" }
            ),
        }
    }

    /// A part of the drawing that is pressed when `step` is possible now.
    fn pressable(
        &self,
        svg: &mut Svg,
        step: Move,
        label: &str,
        inside: impl FnOnce(&mut Svg, bool),
    ) {
        if self.can(step) {
            svg.hit(step.key(), label, |s| inside(s, true));
        } else {
            inside(svg, false);
        }
    }

    fn draw_writer(&self, svg: &mut Svg) {
        svg.rect((4.0, 4.0, 194.0, 152.0), 6.0, "lf-box");
        svg.text((101.0, 21.0), "lf-mid lf-bold", "Writer, on core 1");
        let next_is_data = self.data == Slot::Waiting;
        let next_is_flag = !next_is_data && self.flag == Slot::Waiting;
        let rows = [
            (next_is_data, 30.0, "DATA.store(42, Relaxed)".to_owned()),
            (
                next_is_flag,
                54.0,
                format!("READY.store(true, {})", self.store_order()),
            ),
        ];
        for (next, y, code) in rows {
            if next {
                svg.hit(Move::Write.key(), "Run the writer's next store", |s| {
                    code_row(s, (8.0, y, 186.0), &code, true);
                });
            } else {
                code_row(svg, (8.0, y, 186.0), &code, false);
            }
        }
        svg.text(
            (101.0, 92.0),
            "lf-mid lf-small lf-muted",
            "store buffer: not yet visible",
        );
        let slots = [
            (Move::FlushData, self.data, 8.0, "DATA = 42"),
            (Move::FlushFlag, self.flag, 104.0, "READY = true"),
        ];
        for (step, slot, x, text) in slots {
            let place = (x, 98.0, 90.0, 26.0);
            if slot != Slot::Buffered {
                svg.rect(place, 5.0, "lf-soft");
                svg.text((x + 45.0, 115.0), "lf-mid lf-small lf-muted", "empty");
                continue;
            }
            let label = format!("Let {text} reach memory");
            self.pressable(svg, step, &label, |s, on| {
                s.rect(
                    place,
                    5.0,
                    if on { "lf-bit lf-fill-warn" } else { "lf-box" },
                );
                s.text((x + 45.0, 115.0), "lf-mid lf-mono lf-small", text);
            });
        }
        let note = if !self.arm {
            "x86: stores leave in order"
        } else if self.release {
            "Release: READY waits for DATA"
        } else {
            "ARM: either may leave first"
        };
        svg.text((101.0, 144.0), "lf-mid lf-small lf-muted", note);
    }

    fn draw_reader(&self, svg: &mut Svg) {
        svg.rect((202.0, 4.0, 194.0, 152.0), 6.0, "lf-box");
        svg.text((299.0, 21.0), "lf-mid lf-bold", "Reader, on core 2");
        self.pressable(
            svg,
            Move::LoadFlag,
            "Run the reader's load of READY",
            |s, on| {
                code_row(
                    s,
                    (206.0, 30.0, 186.0),
                    &format!("if READY.load({}) {{", self.load_order()),
                    on,
                );
            },
        );
        let label = if self.saw.is_none() {
            "Run the reader's load of DATA ahead of its load of READY"
        } else {
            "Run the reader's load of DATA"
        };
        self.pressable(svg, Move::LoadData, label, |s, on| {
            code_row(s, (206.0, 54.0, 186.0), "  d = DATA.load(Relaxed)", on);
        });
        svg.text(
            (212.0, 94.0),
            "lf-small",
            &format!("READY read as {}", or_unknown(self.saw)),
        );
        let data = match (self.got, self.early) {
            (Some(value), _) => format!("DATA read as {value}"),
            (None, Some(value)) => format!("DATA read ahead as {value}"),
            (None, None) => "DATA read as ?".to_owned(),
        };
        svg.text((212.0, 112.0), "lf-small", &data);
        let note = if !self.arm {
            "x86: loads are done in order"
        } else if self.acquire {
            "Acquire: DATA is loaded after"
        } else {
            "ARM: the DATA load may run ahead"
        };
        svg.text((299.0, 144.0), "lf-mid lf-small lf-muted", note);
    }
}

impl Figure for Publish {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_writer(&mut svg);
        self.draw_reader(&mut svg);
        svg.arrow((101.0, 158.0), (101.0, 172.0), "lf-line lf-thin");
        svg.arrow((299.0, 172.0), (299.0, 158.0), "lf-line lf-thin");
        svg.rect((50.0, 174.0, 300.0, 46.0), 6.0, "lf-c2");
        svg.text(
            (200.0, 189.0),
            "lf-mid lf-small lf-muted",
            "memory, as every core sees it",
        );
        svg.text(
            (120.0, 211.0),
            "lf-mid lf-mono lf-bold",
            &format!("DATA = {}", self.memory()),
        );
        svg.text(
            (270.0, 211.0),
            "lf-mid lf-mono lf-bold",
            &format!("READY = {}", self.flag == Slot::Visible),
        );
        let class = match self.outcome() {
            Some(Outcome::Stale) => "lf-mid lf-big lf-bad",
            Some(Outcome::Fine) => "lf-mid lf-big lf-good",
            _ => "lf-mid lf-big",
        };
        svg.text((200.0, 244.0), class, self.verdict());
        let event = if self.told.is_empty() {
            "press a line of code to run it"
        } else {
            &self.told
        };
        told(&mut svg, 262.0, event);
        svg.text(
            (200.0, 298.0),
            "lf-mid lf-small lf-muted",
            &self.counted_schedules(),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "machine",
                "Machine",
                &["ARM (weak)", "x86 (strong)"],
                usize::from(!self.arm),
            ),
            toggle("release", "Store READY with Release", self.release),
            toggle("acquire", "Load READY with Acquire", self.acquire),
            button("again", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(machine) = action.picked("machine") {
            self.arm = machine == 0;
            self.again();
        }
        match action.pressed() {
            Some("release") => {
                self.release = !self.release;
                self.again();
            }
            Some("acquire") => {
                self.acquire = !self.acquire;
                self.again();
            }
            Some("again") => self.again(),
            _ => {}
        }
        if let Action::Hit(id) = action
            && let Some(step) = Move::ALL.into_iter().find(|m| m.key() == id)
        {
            self.apply(step);
        }
    }

    fn readout(&self) -> String {
        let event = if self.told.is_empty() {
            "Nothing has run yet"
        } else {
            &self.told
        };
        format!(
            "{event}. {}. On {} with READY stored with {} and loaded with {}, {}.",
            self.verdict(),
            if self.arm { "ARM" } else { "x86" },
            self.store_order(),
            self.load_order(),
            self.counted_schedules()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "stale" => (want == "1") == (self.outcome() == Some(Outcome::Stale)),
            "outcome" => {
                self.outcome()
                    == match want {
                        "fine" => Some(Outcome::Fine),
                        "stale" => Some(Outcome::Stale),
                        "notready" => Some(Outcome::NotReady),
                        _ => return false,
                    }
            }
            "safe" => (want == "1") == (self.schedules.0 == 0),
            "machine" => want == if self.arm { "arm" } else { "x86" },
            "release" => (want == "1") == self.release,
            "acquire" => (want == "1") == self.acquire,
            _ => false,
        })
    }
}

// The ABA problem.

/// A node of the stack: where its `next` points, and whether its memory
/// has been freed.
#[derive(Clone, Copy, Debug)]
struct Node {
    next: Option<usize>,
    freed: bool,
}

const NODES: [(&str, &str); 3] = [("A", "0x10"), ("B", "0x20"), ("C", "0x30")];

/// A pointer to a node as its address, or `null`.
fn address(node: Option<usize>) -> &'static str {
    node.map_or("null", |i| NODES[i].1)
}

/// A pointer to a node as its address and name ("0x10, node A").
fn named(node: Option<usize>) -> String {
    node.map_or_else(
        || "null".to_owned(),
        |i| format!("{}, node {}", NODES[i].1, NODES[i].0),
    )
}

/// A lock-free stack of three nodes. Thread 1 runs `pop` a line at a
/// time; thread 2 pops twice, frees the second node and pushes the first
/// back, each as one step.
#[derive(Clone, Debug)]
pub struct Aba {
    /// `head` carries a version that every change increases, and the
    /// compare-exchange compares it too.
    tagged: bool,
    nodes: [Node; 3],
    head: Option<usize>,
    /// How many times `head` has changed.
    version: u32,
    /// Thread 1: lines of `pop` run so far (3 when it has returned).
    t1: u8,
    t1_head: Option<usize>,
    t1_version: u32,
    t1_next: Option<usize>,
    /// The node thread 1's `pop` returned.
    t1_took: Option<usize>,
    failed: usize,
    /// Thread 2: steps of its script run so far (4 when it is done).
    t2: u8,
    t2_a: Option<usize>,
    t2_b: Option<usize>,
    /// A compare-exchange succeeded although `head` had changed since
    /// thread 1 loaded it.
    aba: bool,
    /// Thread 1 read a node that had been freed.
    use_after_free: bool,
    told: String,
}

impl Aba {
    /// `tag` switches the version counter on.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            tagged: spec.flag("tag"),
            nodes: [Node {
                next: None,
                freed: false,
            }; 3],
            head: None,
            version: 0,
            t1: 0,
            t1_head: None,
            t1_version: 0,
            t1_next: None,
            t1_took: None,
            failed: 0,
            t2: 0,
            t2_a: None,
            t2_b: None,
            aba: false,
            use_after_free: false,
            told: String::new(),
        };
        me.again();
        me
    }

    fn again(&mut self) {
        let tagged = self.tagged;
        *self = Self {
            tagged,
            nodes: [
                Node {
                    next: Some(1),
                    freed: false,
                },
                Node {
                    next: Some(2),
                    freed: false,
                },
                Node {
                    next: None,
                    freed: false,
                },
            ],
            head: Some(0),
            version: 0,
            t1: 0,
            t1_head: None,
            t1_version: 0,
            t1_next: None,
            t1_took: None,
            failed: 0,
            t2: 0,
            t2_a: None,
            t2_b: None,
            aba: false,
            use_after_free: false,
            told: String::new(),
        };
    }

    /// The nodes reached from `head`, stopping at one that has been freed.
    fn chain(&self) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut at = self.head;
        while let Some(i) = at {
            if chain.len() == self.nodes.len() {
                break;
            }
            chain.push(i);
            if self.nodes[i].freed {
                break;
            }
            at = self.nodes[i].next;
        }
        chain
    }

    /// Whether following `head` leads into freed memory.
    fn dangling(&self) -> bool {
        self.chain().iter().any(|i| self.nodes[*i].freed)
    }

    /// Whether thread 2 has popped node `i` and still holds it.
    fn held(&self, i: usize) -> bool {
        (self.t2_a == Some(i) && self.t2 < 4) || (self.t2_b == Some(i) && self.t2 < 3)
    }

    /// What has become of node `i`, and the class to draw it in.
    fn state(&self, i: usize) -> (&'static str, &'static str) {
        if self.nodes[i].freed {
            ("freed", "lf-fill-bad")
        } else if self.t1_took == Some(i) {
            ("thread 1 took it", "lf-c3")
        } else if self.held(i) {
            ("held by thread 2", "lf-c4")
        } else if self.chain().contains(&i) {
            ("in the stack", "lf-c1")
        } else {
            ("lost: no pointer", "lf-fill-warn")
        }
    }

    fn lost(&self) -> usize {
        (0..self.nodes.len())
            .filter(|i| self.state(*i).0.starts_with("lost"))
            .count()
    }

    fn done(&self) -> bool {
        self.t1 >= 3 && self.t2 >= 4
    }

    /// Takes the top node off the stack in one step, as thread 2 does.
    fn pop_whole(&mut self) -> Option<usize> {
        let top = self.head?;
        self.head = self.nodes[top].next;
        self.version += 1;
        Some(top)
    }

    /// Runs the next line of thread 1's `pop`.
    fn step_one(&mut self) {
        match self.t1 {
            0 => {
                self.t1_head = self.head;
                self.t1_version = self.version;
                self.t1_next = None;
                if self.head.is_none() {
                    self.t1 = 3;
                    self.told = "Thread 1 loads head: null, so pop returns None".to_owned();
                } else {
                    self.t1 = 1;
                    self.told = format!("Thread 1 loads head: {}", named(self.head));
                }
            }
            1 => {
                let Some(at) = self.t1_head else { return };
                self.t1_next = self.nodes[at].next;
                self.t1 = 2;
                self.told = format!(
                    "Thread 1 reads {}.next: {}",
                    NODES[at].0,
                    address(self.t1_next)
                );
                if self.nodes[at].freed {
                    self.use_after_free = true;
                    self.told
                        .push_str(". That node has been freed: a use after free");
                }
            }
            2 => {
                let exchange = format!(
                    "compare_exchange({}, {})",
                    address(self.t1_head),
                    address(self.t1_next)
                );
                let same_pointer = self.head == self.t1_head;
                let same_version = self.version == self.t1_version;
                if same_pointer && (same_version || !self.tagged) {
                    self.aba |= !same_version;
                    self.head = self.t1_next;
                    self.version += 1;
                    self.t1_took = self.t1_head;
                    self.t1 = 3;
                    self.told = format!(
                        "Thread 1: {exchange} succeeds: head = {}",
                        address(self.head)
                    );
                    if self.dangling() {
                        self.told.push_str(", which is freed memory");
                    }
                } else {
                    self.failed += 1;
                    self.t1 = 0;
                    self.told = if same_pointer {
                        format!(
                            "Thread 1: {exchange} fails: the address matches, but head is at version {} and it saw {}",
                            self.version, self.t1_version
                        )
                    } else {
                        format!(
                            "Thread 1: {exchange} fails: head is {}. It starts again",
                            address(self.head)
                        )
                    };
                }
            }
            _ => {}
        }
    }

    /// Runs the next step of thread 2's script.
    fn step_two(&mut self) {
        match self.t2 {
            0 | 1 => {
                let popped = self.pop_whole();
                if self.t2 == 0 {
                    self.t2_a = popped;
                } else {
                    self.t2_b = popped;
                }
                self.told = match popped {
                    Some(i) => format!(
                        "Thread 2 pops {} and keeps it: head = {}",
                        NODES[i].0,
                        address(self.head)
                    ),
                    None => "Thread 2 pops, and the stack is empty".to_owned(),
                };
            }
            2 => {
                self.told = match self.t2_b {
                    Some(i) => {
                        self.nodes[i].freed = true;
                        format!(
                            "Thread 2 frees {}: {} is no longer a node",
                            NODES[i].0, NODES[i].1
                        )
                    }
                    None => "Thread 2 has no second node to free".to_owned(),
                };
            }
            3 => {
                self.told = match self.t2_a {
                    Some(i) => {
                        self.nodes[i].next = self.head;
                        self.head = Some(i);
                        self.version += 1;
                        format!(
                            "Thread 2 pushes {} back: {}.next = {}, head = {}",
                            NODES[i].0,
                            NODES[i].0,
                            address(self.nodes[i].next),
                            NODES[i].1
                        )
                    }
                    None => "Thread 2 has no node to push back".to_owned(),
                };
            }
            _ => return,
        }
        self.t2 += 1;
    }

    fn verdict(&self) -> &'static str {
        match (self.dangling(), self.use_after_free, self.done()) {
            (true, true, _) => "freed memory read, and head dangles",
            (true, false, _) => "head points at freed memory",
            (false, true, _) => "thread 1 read freed memory",
            (false, false, true) => "both finished, the stack is sound",
            (false, false, false) => "nothing has gone wrong so far",
        }
    }
}

impl Figure for Aba {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The nodes, at fixed addresses, and where head points.
        let centre = |i: usize| 68.0 + 132.0 * i as f64;
        let head = if self.tagged {
            format!("head · version {}", self.version)
        } else {
            "head".to_owned()
        };
        match self.head {
            Some(i) => {
                svg.text((centre(i), 13.0), "lf-mid lf-small lf-bold", &head);
                svg.arrow((centre(i), 17.0), (centre(i), 31.0), "lf-accent-line");
            }
            None => {
                svg.text(
                    (200.0, 13.0),
                    "lf-mid lf-small lf-bold",
                    &format!("{head} = null"),
                );
            }
        }
        for (i, node) in self.nodes.iter().enumerate() {
            let (state, class) = self.state(i);
            let x = centre(i) - 60.0;
            svg.rect((x, 32.0, 120.0, 62.0), 6.0, class);
            svg.text(
                (centre(i), 49.0),
                "lf-mid lf-bold",
                &format!("{} at {}", NODES[i].0, NODES[i].1),
            );
            svg.text(
                (centre(i), 66.0),
                "lf-mid lf-mono lf-small",
                &format!("next = {}", address(node.next)),
            );
            svg.text((centre(i), 84.0), "lf-mid lf-small", state);
        }
        // Thread 1: pop, a line at a time.
        svg.rect((4.0, 104.0, 216.0, 134.0), 6.0, "lf-box");
        svg.text((112.0, 121.0), "lf-mid lf-bold", "Thread 1 runs pop()");
        let lines = [
            "head = HEAD.load()",
            "next = (*head).next",
            "compare_exchange(head, next)",
        ];
        for (row, code) in lines.into_iter().enumerate() {
            code_row(
                &mut svg,
                (8.0, 130.0 + 23.0 * row as f64, 208.0),
                code,
                usize::from(self.t1) == row,
            );
        }
        let known = |from: u8, node: Option<usize>| {
            if self.t1 >= from { address(node) } else { "?" }
        };
        let locals = format!(
            "head = {}  next = {}",
            known(1, self.t1_head),
            known(2, self.t1_next)
        );
        svg.text((13.0, 213.0), "lf-mono lf-small", &locals);
        svg.text(
            (13.0, 230.0),
            "lf-small lf-muted",
            &if self.t1 >= 3 {
                match self.t1_took {
                    Some(i) => format!("returned node {}", NODES[i].0),
                    None => "returned None".to_owned(),
                }
            } else {
                format!("failed: {}", self.failed)
            },
        );
        // Thread 2: its script, a whole operation at a time.
        svg.rect((224.0, 104.0, 172.0, 134.0), 6.0, "lf-box");
        svg.text((310.0, 121.0), "lf-mid lf-bold", "Thread 2");
        let script = ["a = pop()", "b = pop()", "drop(b)  // frees", "push(a)"];
        for (row, code) in script.into_iter().enumerate() {
            code_row(
                &mut svg,
                (228.0, 130.0 + 23.0 * row as f64, 164.0),
                code,
                usize::from(self.t2) == row,
            );
        }
        let name = |node: Option<usize>| node.map_or("?", |i| NODES[i].0);
        svg.text(
            (233.0, 232.0),
            "lf-mono lf-small",
            &format!("a = {}  b = {}", name(self.t2_a), name(self.t2_b)),
        );
        let class = if self.dangling() || self.use_after_free {
            "lf-mid lf-big lf-bad"
        } else {
            "lf-mid lf-big"
        };
        svg.text((200.0, 262.0), class, self.verdict());
        let event = if self.told.is_empty() {
            "the stack is A, then B, then C"
        } else {
            &self.told
        };
        told(&mut svg, 282.0, event);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("t1", "Step thread 1", self.t1 < 3),
            button("t2", "Step thread 2", self.t2 < 4),
            toggle("tag", "Version counter in head", self.tagged),
            button("again", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("t1") => self.step_one(),
            Some("t2") => self.step_two(),
            Some("tag") => {
                self.tagged = !self.tagged;
                self.again();
            }
            Some("again") => self.again(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let event = if self.told.is_empty() {
            "The stack holds A, B and C with A on top, and neither thread has run"
        } else {
            &self.told
        };
        let stack: Vec<&str> = self
            .chain()
            .into_iter()
            .map(|i| {
                if self.nodes[i].freed {
                    "freed memory"
                } else {
                    NODES[i].0
                }
            })
            .collect();
        let stack = if stack.is_empty() {
            "nothing".to_owned()
        } else {
            stack.join(", then ")
        };
        format!(
            "{event}. From head the stack now reads: {stack}; {}, and {}{}.",
            counted(self.lost(), "node is lost", "nodes are lost"),
            self.verdict(),
            if self.tagged {
                ", with a version counter in head"
            } else {
                ""
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "dangling" => (want == "1") == self.dangling(),
            "aba" => (want == "1") == self.aba,
            "uaf" => (want == "1") == self.use_after_free,
            "done" => (want == "1") == self.done(),
            "tag" => (want == "1") == self.tagged,
            "lost" => want.parse() == Ok(self.lost()),
            "failed" => want.parse() == Ok(self.failed),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// Does each action in turn.
    fn run(figure: &mut dyn Figure, actions: &[Action]) {
        for action in actions {
            figure.act(action);
        }
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("rust.atomics.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.atomics.{key}");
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

    /// n choose k.
    fn choose_of(n: u64, k: u64) -> u64 {
        (0..k).fold(1, |acc, i| acc * (n - i) / (i + 1))
    }

    /// Every order of `a` steps of thread 0 and `b` steps of thread 1.
    fn orders(a: usize, b: usize) -> Vec<Vec<usize>> {
        if a == 0 && b == 0 {
            return vec![Vec::new()];
        }
        let mut all = Vec::new();
        if a > 0 {
            for mut rest in orders(a - 1, b) {
                rest.insert(0, 0);
                all.push(rest);
            }
        }
        if b > 0 {
            for mut rest in orders(a, b - 1) {
                rest.insert(0, 1);
                all.push(rest);
            }
        }
        all
    }

    /// The fewest and the most failed exchanges over every schedule from
    /// `start` to all threads done.
    fn failures(start: &CasLoop) -> (usize, usize) {
        if start.done() {
            return (start.failed(), start.failed());
        }
        let mut range = (usize::MAX, 0);
        for i in 0..start.workers.len() {
            if start.workers[i].phase != Phase::Done {
                let mut next = start.clone();
                next.step(i);
                let (low, high) = failures(&next);
                range = (range.0.min(low), range.1.max(high));
            }
        }
        range
    }

    #[test]
    fn a_compare_exchange_writes_only_what_nobody_overtook() {
        let mut cas = CasLoop::new(&fig("atom-cas"));
        assert_eq!(cas.controls().len(), 3);
        // A alone: load, compute, exchange.
        run(&mut cas, &[press("a"), press("a"), press("a")]);
        assert!(cas.reached("total=1&failed=0&done=0"));
        assert!(cas.readout().contains("compare_exchange(0, 1) succeeds"));
        // Pressing a finished thread changes nothing.
        cas.act(&press("a"));
        assert!(cas.reached("total=1"));
        run(&mut cas, &[press("b"), press("b"), press("b")]);
        assert!(cas.reached("total=2&failed=0&done=1"));
        cas.act(&press("again"));
        assert!(cas.reached("total=0&done=0"));

        // Both load 0: the second exchange fails and takes the new value.
        run(
            &mut cas,
            &[press("a"), press("b"), press("a"), press("b"), press("a")],
        );
        cas.act(&press("b"));
        assert!(cas.reached("total=1&failed=1"), "{}", cas.readout());
        assert!(cas.readout().contains("fails, the counter is 1"));
        assert_eq!(cas.workers[1].cur, Some(1));
        assert_eq!(cas.workers[1].phase, Phase::Compute);
        run(&mut cas, &[press("b"), press("b")]);
        assert!(cas.reached("total=2&failed=1&done=1"));

        let drawn = cas.draw();
        assert!(drawn.contains("Thread A") && drawn.contains("Thread B"));
        assert!(!drawn.contains("Thread C"));
        assert!(drawn.contains("the shared counter") && drawn.contains("compare_exchange"));
        assert!(drawn.contains("2 of 2 done · 1 failed exchange"));
    }

    #[test]
    fn the_orders_of_two_threads_are_counted() {
        let all = orders(3, 3);
        assert_eq!(all.len(), 20);
        assert_eq!(choose_of(6, 3), 20);
        assert_eq!(choose_of(20, 10), 184_756);
        // In how many do both exchanges succeed at the first attempt?
        let clean = all
            .iter()
            .filter(|order| {
                let mut cas = CasLoop::new(&fig("atom-cas"));
                for thread in *order {
                    cas.step(*thread);
                }
                cas.failed() == 0
            })
            .count();
        assert_eq!((clean, all.len() - clean), (2, 18));
        // No schedule loses an update, and the failures are bounded.
        let two = CasLoop::new(&fig("atom-cas"));
        assert_eq!(failures(&two), (0, 1));
        let three = CasLoop::new(&fig("atom-cas").set("threads", 3));
        assert_eq!(three.controls().len(), 4);
        assert_eq!(failures(&three), (0, 3));
        // The schedule the explanation gives reaches three.
        let mut cas = three;
        let schedule = "abcabc" // all load 0 and compute 1
            .chars()
            .chain("abc".chars()) // A succeeds, B and C fail
            .chain("bcbc".chars()) // B succeeds before C tries again
            .chain("cc".chars());
        for thread in schedule {
            cas.act(&press(&thread.to_string()));
        }
        assert!(cas.reached("done=1&total=3&failed=3"), "{}", cas.readout());
        assert!(cas.draw().contains("Thread C"));
    }

    /// Every pair of results the store-buffer model can end with.
    fn results(start: &StoreBuffer) -> BTreeSet<(u8, u8)> {
        if let Some(result) = start.result() {
            return BTreeSet::from([result]);
        }
        let mut all = BTreeSet::new();
        for t in 0..2 {
            if start.cores[t].ran < 2 {
                let mut next = start.clone();
                next.step(t);
                all.extend(results(&next));
            }
            if start.cores[t].buffered {
                let mut next = start.clone();
                next.flush(t);
                all.extend(results(&next));
            }
        }
        all
    }

    #[test]
    fn only_seqcst_rules_out_both_reading_zero() {
        let every = BTreeSet::from([(0, 0), (0, 1), (1, 0), (1, 1)]);
        let ordered = BTreeSet::from([(0, 1), (1, 0), (1, 1)]);
        for (key, want) in [
            ("relaxed", &every),
            ("release", &every),
            ("seqcst", &ordered),
        ] {
            let start = StoreBuffer::new(&fig("atom-buffer").set("order", key));
            assert!(start.reached(&format!("order={key}")));
            assert_eq!(&results(&start), want, "{key}");
        }
        assert_eq!((every.len(), ordered.len()), (4, 3));
    }

    #[test]
    fn a_store_waits_in_its_buffer_until_it_is_let_through() {
        let mut sb = StoreBuffer::new(&fig("atom-buffer"));
        assert!(!sb.reached("r1=0") && !sb.reached("done=1"));
        assert!(!sb.draw().contains("data-hit"));
        sb.act(&press("t1"));
        assert_eq!((sb.memory, sb.cores[0].buffered), ([0, 0], true));
        let drawn = sb.draw();
        assert!(drawn.contains(r#"data-hit="flush:0""#) && drawn.contains("store buffer: X = 1"));
        assert!(drawn.contains("X.store(1, Relaxed)") && drawn.contains("r2 = X.load(Relaxed)"));
        sb.act(&hit("flush:0"));
        assert_eq!((sb.memory, sb.cores[0].buffered), ([1, 0], false));
        // Thread 2 now sees X = 1; thread 1 still reads Y = 0.
        run(&mut sb, &[press("t2"), press("t2"), press("t1")]);
        assert!(sb.reached("r1=0&r2=1&done=1&seen=1"), "{}", sb.readout());
        assert_eq!(sb.memory, [1, 1], "the last buffer drains");
        assert!(sb.readout().contains("(0, 1)"));
        // A second run, the other way round, is remembered too.
        sb.act(&press("again"));
        assert!(sb.reached("done=0&seen=1"));
        run(
            &mut sb,
            &[
                press("t2"),
                hit("flush:1"),
                press("t1"),
                press("t1"),
                press("t2"),
            ],
        );
        assert!(sb.reached("r1=1&r2=0&seen=2"));
        // Another ordering starts the list again.
        sb.act(&choose("order", 2));
        assert!(sb.reached("order=seqcst&seen=0&done=0"));
        sb.act(&press("t1"));
        assert_eq!(sb.memory, [1, 0], "a SeqCst store goes straight through");
        assert!(sb.draw().contains("X.store(1, SeqCst)"));
        assert!(!sb.draw().contains("data-hit"));
        sb.act(&choose("order", 1));
        assert!(sb.draw().contains("r1 = Y.load(Acquire)"));
    }

    #[test]
    fn a_stale_read_needs_a_weak_machine_and_a_weak_ordering() {
        // (machine, release, acquire) and whether any schedule goes stale.
        for (machine, release, acquire, stale) in [
            ("arm", 0, 0, true),
            ("arm", 1, 0, true),
            ("arm", 0, 1, true),
            ("arm", 1, 1, false),
            ("x86", 0, 0, false),
            ("x86", 1, 0, false),
            ("x86", 0, 1, false),
            ("x86", 1, 1, false),
        ] {
            let spec = fig("atom-publish")
                .set("machine", machine)
                .set("release", release)
                .set("acquire", acquire);
            let start = Publish::new(&spec);
            let (bad, all) = start.schedules;
            assert!(all > 0 && bad < all);
            assert_eq!(bad > 0, stale, "{machine} {release} {acquire}");
            assert_eq!(start.reached("safe=1"), !stale);
            assert!(start.reached(&format!(
                "machine={machine}&release={release}&acquire={acquire}"
            )));
        }
        // The strong machine and the right orderings allow the same
        // schedules, in which the stores leave and the loads run in order.
        let strong = Publish::new(&fig("atom-publish").set("machine", "x86"));
        let right = Publish::new(&fig("atom-publish").set("release", 1).set("acquire", 1));
        assert_eq!(strong.schedules, right.schedules);
    }

    #[test]
    fn the_flag_can_overtake_the_data_and_the_load_can_run_ahead() {
        // The writer's side: READY leaves the buffer first.
        let mut mp = Publish::new(&fig("atom-publish"));
        assert!(mp.draw().contains(r#"data-hit="write""#));
        assert!(!mp.draw().contains(r#"data-hit="flush:flag""#));
        run(&mut mp, &[hit("write"), hit("write")]);
        assert!(!mp.draw().contains(r#"data-hit="write""#));
        run(&mut mp, &[hit("flush:flag"), hit("load:flag")]);
        assert!(!mp.reached("stale=1"));
        mp.act(&hit("load:data"));
        assert!(mp.reached("stale=1&outcome=stale"), "{}", mp.readout());
        assert!(mp.draw().contains("stale DATA = 0"));
        // Nothing more for the reader to do.
        assert!(!mp.draw().contains(r#"data-hit="load:"#));

        // With Release the flag must wait for the data.
        mp.act(&press("release"));
        run(&mut mp, &[hit("write"), hit("write"), hit("flush:flag")]);
        assert_eq!(mp.flag, Slot::Buffered);
        assert!(mp.draw().contains("Release: READY waits for DATA"));
        // The reader's side: the DATA load runs ahead.
        run(
            &mut mp,
            &[hit("load:data"), hit("flush:data"), hit("flush:flag")],
        );
        assert_eq!(mp.early, Some(0));
        mp.act(&hit("load:flag"));
        assert!(
            mp.reached("stale=1&release=1&acquire=0"),
            "{}",
            mp.readout()
        );

        // With Acquire as well, no press makes it stale.
        mp.act(&press("acquire"));
        assert!(mp.reached("safe=1"));
        run(
            &mut mp,
            &[
                hit("load:data"),
                hit("write"),
                hit("write"),
                hit("flush:flag"),
            ],
        );
        assert_eq!((mp.early, mp.flag), (None, Slot::Buffered));
        run(
            &mut mp,
            &[hit("flush:data"), hit("flush:flag"), hit("load:flag")],
        );
        mp.act(&hit("load:data"));
        assert!(mp.reached("outcome=fine&stale=0"), "{}", mp.readout());

        // A reader that comes too early reads nothing.
        mp.act(&press("again"));
        mp.act(&hit("load:flag"));
        assert!(mp.reached("outcome=notready"));
        // And the load read ahead is thrown away when the flag is down.
        let mut mp = Publish::new(&fig("atom-publish"));
        run(&mut mp, &[hit("load:data"), hit("load:flag")]);
        assert!(mp.reached("outcome=notready") && mp.early.is_none() && mp.got.is_none());
        // On x86 neither trick can be pressed.
        mp.act(&choose("machine", 1));
        run(
            &mut mp,
            &[
                hit("load:data"),
                hit("write"),
                hit("write"),
                hit("flush:flag"),
            ],
        );
        assert_eq!((mp.early, mp.flag), (None, Slot::Buffered));
        assert!(mp.draw().contains("x86: stores leave in order"));
    }

    /// Whether some schedule from `start` leads to a state `bad` holds in.
    fn somewhere(start: &Aba, bad: fn(&Aba) -> bool) -> bool {
        if bad(start) {
            return true;
        }
        // A thread that keeps failing could go round for ever only if
        // the other kept changing head, and thread 2 has four steps.
        let mut found = false;
        if start.t1 < 3 {
            let mut next = start.clone();
            next.step_one();
            found |= somewhere(&next, bad);
        }
        if !found && start.t2 < 4 {
            let mut next = start.clone();
            next.step_two();
            found |= somewhere(&next, bad);
        }
        found
    }

    #[test]
    fn the_same_address_is_not_the_same_stack() {
        let mut aba = Aba::new(&fig("atom-aba"));
        assert!(aba.reached("dangling=0&aba=0&uaf=0&done=0&lost=0"));
        // Thread 1 loads head and next, then thread 2 runs to its end.
        run(&mut aba, &[press("t1"), press("t1")]);
        assert_eq!((aba.t1_head, aba.t1_next), (Some(0), Some(1)));
        run(
            &mut aba,
            &[press("t2"), press("t2"), press("t2"), press("t2")],
        );
        assert_eq!((aba.head, aba.nodes[0].next), (Some(0), Some(2)));
        assert!(aba.nodes[1].freed && aba.reached("dangling=0"));
        aba.act(&press("t1"));
        assert!(
            aba.reached("dangling=1&aba=1&uaf=0&done=1&lost=1"),
            "{}",
            aba.readout()
        );
        let drawn = aba.draw();
        assert!(drawn.contains("head points at freed memory"));
        assert!(drawn.contains("freed") && drawn.contains("lost: no pointer"));
        assert!(drawn.contains("thread 1 took it") && drawn.contains("A at 0x10"));
        assert!(aba.readout().contains("freed memory"));

        // The version counter makes the exchange fail, and the retry pops
        // A properly.
        aba.act(&press("tag"));
        assert!(aba.reached("tag=1&dangling=0&done=0"));
        run(&mut aba, &[press("t1"), press("t1")]);
        run(
            &mut aba,
            &[press("t2"), press("t2"), press("t2"), press("t2")],
        );
        aba.act(&press("t1"));
        assert!(
            aba.reached("failed=1&dangling=0&aba=0"),
            "{}",
            aba.readout()
        );
        assert!(aba.readout().contains("the address matches"));
        run(&mut aba, &[press("t1"), press("t1"), press("t1")]);
        assert!(aba.reached("done=1&dangling=0&lost=0&uaf=0"));
        assert_eq!((aba.t1_took, aba.head), (Some(0), Some(2)));
        assert!(aba.draw().contains("both finished, the stack is sound"));
        assert!(aba.draw().contains("head · version"));
    }

    #[test]
    fn a_version_counter_stops_aba_but_not_the_read_of_freed_memory() {
        let plain = Aba::new(&fig("atom-aba"));
        let tagged = Aba::new(&fig("atom-aba").set("tag", 1));
        assert!(somewhere(&plain, Aba::dangling));
        assert!(!somewhere(&tagged, Aba::dangling));
        assert!(!somewhere(&tagged, |a| a.aba));
        assert!(somewhere(&plain, |a| a.use_after_free));
        assert!(somewhere(&tagged, |a| a.use_after_free));

        // The schedule the lesson gives for the use after free.
        let mut aba = tagged;
        run(
            &mut aba,
            &[press("t2"), press("t1"), press("t2"), press("t2")],
        );
        assert!(aba.reached("uaf=0"));
        aba.act(&press("t1"));
        assert!(aba.reached("uaf=1&dangling=0"), "{}", aba.readout());
        assert!(aba.draw().contains("thread 1 read freed memory"));
        // Its exchange then fails, as it should.
        aba.act(&press("t1"));
        assert!(aba.reached("failed=1"));

        // Either thread alone leaves a sound stack.
        let mut alone = Aba::new(&fig("atom-aba"));
        run(&mut alone, &[press("t1"), press("t1"), press("t1")]);
        assert_eq!((alone.t1_took, alone.head), (Some(0), Some(1)));
        run(
            &mut alone,
            &[press("t2"), press("t2"), press("t2"), press("t2")],
        );
        assert!(alone.reached("done=1&dangling=0&uaf=0&lost=0&aba=0"));
        assert_eq!(alone.chain(), [1]);
    }

    #[test]
    fn long_lines_are_cut_at_spaces() {
        let lines = wrap("one two three four", 9);
        assert_eq!(lines, ["one two", "three", "four"]);
        assert_eq!(wrap("short", 62), ["short"]);
        // What a figure says under its drawing fits two lines.
        let mut aba = Aba::new(&fig("atom-aba").set("tag", 1));
        let mut longest = 0;
        for id in ["t1", "t1", "t2", "t2", "t2", "t2", "t1", "t1", "t1", "t1"] {
            aba.act(&press(id));
            longest = longest.max(wrap(&aba.told, 62).len());
        }
        assert!((1..=2).contains(&longest));
    }

    #[test]
    fn every_goal_of_the_lesson_can_be_reached() {
        let lesson = atomics();
        let goals: Vec<&str> = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .filter_map(|q| q.id.rsplit('.').next())
            .collect();
        assert_eq!(goals, ["fail", "both0", "stale", "aba"]);

        let (mut fail, want) = goal(&lesson, "fail");
        assert!(!fail.reached(&want));
        // One thread after the other finishes with no failure: not this.
        for id in ["a", "a", "a", "b", "b", "b"] {
            fail.act(&press(id));
        }
        assert!(!fail.reached(&want));
        fail.act(&press("again"));
        for id in ["a", "b", "a", "b", "a", "b", "b"] {
            fail.act(&press(id));
            assert!(!fail.reached(&want));
        }
        fail.act(&press("b"));
        assert!(fail.reached(&want), "{}", fail.readout());

        let (mut both, want) = goal(&lesson, "both0");
        assert!(!both.reached(&want));
        for id in ["t1", "t2", "t1"] {
            both.act(&press(id));
            assert!(!both.reached(&want));
        }
        both.act(&press("t2"));
        assert!(both.reached(&want), "{}", both.readout());
        assert!(both.draw().contains("both read 0"));
        // Under SeqCst the same presses do not get there.
        both.act(&choose("order", 2));
        for id in ["t1", "t2", "t1", "t2"] {
            both.act(&press(id));
        }
        assert!(both.reached("done=1&r1=1&r2=1") && !both.reached(&want));

        let (mut stale, want) = goal(&lesson, "stale");
        assert!(!stale.reached(&want));
        for id in ["write", "write", "flush:flag", "load:flag", "load:data"] {
            assert!(!stale.reached(&want));
            stale.act(&hit(id));
        }
        assert!(stale.reached(&want), "{}", stale.readout());

        let (mut aba, want) = goal(&lesson, "aba");
        assert!(!aba.reached(&want));
        for id in ["t1", "t1", "t2", "t2", "t2", "t2"] {
            aba.act(&press(id));
            assert!(!aba.reached(&want));
        }
        aba.act(&press("t1"));
        assert!(aba.reached(&want), "{}", aba.readout());
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = atomics();
        assert_eq!(lesson.id, "rust.atomics");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        match lesson.steps.last() {
            Some(Step::Text { body }) => assert!(body.starts_with("**What you can do now**")),
            other => panic!("the lesson ends with {other:?}"),
        }
        // Never more than two texts running, and a figure is followed by
        // a question.
        for run in lesson.steps.windows(3) {
            assert!(!run.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let mut figures = BTreeSet::new();
        for step in &lesson.steps {
            let (spec, texts): (Option<&FigureSpec>, Vec<&str>) = match step {
                Step::Text { body } | Step::Do { body } => (None, vec![body]),
                Step::Figure { figure, caption } => (Some(figure), vec![caption]),
                Step::Question(q) => (q.figure.as_ref(), vec![&q.prompt, &q.explain, &q.hint]),
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("atom-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                let readout = drawn.readout();
                assert!(
                    readout.ends_with('.') && !readout.ends_with(".."),
                    "{readout}"
                );
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                figures.insert(spec.id.clone());
            }
            for text in texts {
                assert!(!text.contains('—'), "an em dash in: {text}");
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("atom-nothing")).is_none());

        // The numbers asked for, worked out here.
        assert_eq!(asked(&lesson, "interleavings"), orders(3, 3).len() as f64);
        let three = CasLoop::new(&fig("atom-cas").set("threads", 3));
        assert_eq!(asked(&lesson, "retries"), failures(&three).1 as f64);
        let ordered = StoreBuffer::new(&fig("atom-buffer").set("order", "seqcst"));
        assert_eq!(asked(&lesson, "outcomes"), results(&ordered).len() as f64);
        let increments = 4.0 * 10_000_000.0;
        assert!((asked(&lesson, "contended") - increments * 50e-9).abs() < 1e-9);
        assert!((increments * 5e-9 - 0.2).abs() < 1e-9);
        // The choice: only Release with Acquire leaves no stale schedule.
        let safe = |release: u8, acquire: u8| {
            let spec = fig("atom-publish")
                .set("release", release)
                .set("acquire", acquire);
            Publish::new(&spec).reached("safe=1&machine=arm")
        };
        assert_eq!(
            (safe(1, 0), safe(0, 1), safe(1, 1), safe(0, 0)),
            (false, false, true, false)
        );
        let id = "rust.atomics.weakest";
        let weakest = lesson.questions().find(|q| q.id == id).map(|q| &q.answer);
        assert!(matches!(weakest, Some(Answer::Choice { correct: 2, .. })));
    }

    #[test]
    fn every_figure_says_what_it_shows_at_each_step() {
        // Each figure, pressed through a full run: the readout stays one
        // sentence-ended line and the drawing stays whole.
        let runs: [(&str, &[&str]); 3] = [
            (
                "atom-cas",
                &["a", "b", "a", "b", "a", "b", "b", "b", "again"],
            ),
            ("atom-buffer", &["t1", "t2", "t1", "t2", "again"]),
            (
                "atom-aba",
                &["t1", "t1", "t2", "t2", "t2", "t2", "t1", "tag"],
            ),
        ];
        for (id, presses) in runs {
            let mut drawn = figure(&fig(id)).expect("the figure exists");
            for id in presses {
                drawn.act(&press(id));
                let readout = drawn.readout();
                assert!(
                    readout.ends_with('.') && !readout.contains(".."),
                    "{readout}"
                );
                assert!(drawn.draw().contains("lf-big"));
            }
        }
        let mut publish = Publish::new(&fig("atom-publish"));
        for id in [
            "write",
            "load:data",
            "write",
            "flush:data",
            "flush:flag",
            "load:flag",
        ] {
            publish.act(&hit(id));
            let readout = publish.readout();
            assert!(
                readout.ends_with('.') && !readout.contains(".."),
                "{readout}"
            );
        }
        assert!(publish.reached("stale=1"));
        assert!(publish.draw().contains("DATA read as 0"));
        assert!(publish.draw().contains("schedules end with a stale read"));
    }
}
