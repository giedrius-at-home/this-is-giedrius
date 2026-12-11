//! Lesson 1: races, and why they are hard to see.
//!
//! Its figures: every interleaving of a few increments by two or three
//! threads, counted by final value; a model of a race window inside a
//! period, with the runs it takes to see the bug; a step-by-step
//! ThreadSanitizer, with vector clocks and a shadow cell; and the repairs
//! of a shared counter, simulated with a cache line moving between cores.

use std::collections::HashMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![races()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "race-count" => Box::new(Count::new(spec)),
        "race-window" => Box::new(Window::new(spec)),
        "race-tsan" => Box::new(Tsan::new(spec)),
        "race-fix" => Box::new(Fix::new(spec)),
        _ => return None,
    })
}

/// The output of the Rust program, three runs on the server.
const RUN_OUTPUT: &str = "load + store: 1218757 of 2000000
fetch_add:    2000000 of 2000000
load + store: 1773449 of 2000000
fetch_add:    2000000 of 2000000
load + store: 1504535 of 2000000
fetch_add:    2000000 of 2000000";
/// What the first run counted with the load and the store.
const RUN_LOADSTORE: u64 = 1_218_757;
/// The increments it made.
const RUN_ALL: u64 = 2_000_000;

fn races() -> Lesson {
    let three = interleavings(3, 3);
    let three_right = outcomes(3, 1, Kind::Plain)[3];
    let ls5 = outcomes(2, 5, Kind::LoadStore);
    let ls6 = outcomes(2, 6, Kind::LoadStore);
    let ls5_share = ls5[10] as f64 / ls5.iter().sum::<u64>() as f64;
    let ls6_share = ls6[12] as f64 / ls6.iter().sum::<u64>() as f64;
    let two = fail_chance(2, 10.0, 1e6);
    let runs_two = runs_for(two, 0.99);
    let many = fail_chance(128, 10.0, 1e6);
    let runs_many = runs_for(many, 0.99);
    let runs_64 = runs_for(fail_chance(64, 10.0, 1e6), 0.99);
    let fix: Vec<FRun> = VARIANTS.iter().map(|(v, _, _)| f_run(*v, 8)).collect();
    let per = |i: usize| sig(fix[i].per_add(8));
    let lost = RUN_ALL - RUN_LOADSTORE;
    let lost_share = lost as f64 / RUN_ALL as f64 * 100.0;
    Lesson::new("parallel", "races", "Races, and why they are hard to see", 25)
    .summary("Count the interleavings that lose an update, tell a data race from a race condition, work out how many runs a race needs before it shows, find one with ThreadSanitizer, and repair it at the lowest cost.")
    .text(
        r#"
In *Threads, locks and channels* you were the scheduler. Two threads each ran `counter += 1` once, and of the 20 ways to interleave their six steps, 2 gave the right answer. That was a race slowed down until you could watch it. This lesson is about why, at full speed, you mostly cannot.

The race is the bug of this whole course. Every program in it shares a machine between many workers, and once two of them touch the same data, the answer can depend on who got there first. Such a bug passes every test on your laptop, fails now and then on 128 cores, and goes away when you add a `println!` to look at it. By the end of this lesson you can count how often a race should fail, say why it hid, find it with a tool that does not depend on luck, and pick a repair by what it costs.

Start by counting. `count += 1` on a plain integer is three steps for the processor: **load** the value into a register, **add** one, **store** it back. Two threads interleave at the boundaries of steps. With three steps each, an interleaving is a choice of which 3 of the 6 time slots belong to the first thread: C(6, 3) = 20.
"#,
    )
    .number(
        "interleave",
        "Three threads each run `count += 1` once, three steps each. In how many orders can the 9 steps interleave, when each thread keeps its own steps in order?",
        three as f64,
        "interleavings",
        &format!(
            "Choose the 3 slots of the first thread out of 9, then the 3 of the second out of the 6 left: C(9, 3) × C(6, 3) = 84 × 20 = {}. The same as 9! ÷ (3! × 3! × 3!) = 362 880 ÷ 216.

Only {three_right} of them end at 3: the orders that run each increment whole, one thread after another, and there are 3! = 6 of those. That is {} of the interleavings, where two threads had 2 of 20, 10%. Every thread you add multiplies the ways to come between the others.",
            whole(three),
            share(three_right as f64 / three as f64),
        ),
    )
    .hint("Place the threads one at a time: which 3 of the 9 slots does the first get, and which 3 of the remaining 6 the second?")
    .text(
        r#"
An increment is lost when another thread stores between its load and its store. Then its store writes back a value computed from a count that is no longer current, and whatever the other thread did in between is gone.

The figure counts every interleaving for more increments. It does not list them (two threads of six increments have 9 075 135 300) but walks through every state the threads can be in, one step at a time, and adds up the ways to reach each one. It offers three ways to write the increment:

- `count += 1` on a plain integer: load, add, store.
- An `AtomicU64` used as `let v = c.load(Relaxed); c.store(v + 1, Relaxed);`: two steps, each of them atomic, with a gap between them.
- `c.fetch_add(1, Relaxed)`: one step that nothing can come between (*Atomics and memory ordering*).

Before you look: as each thread makes more increments, does the lowest count the program can end with grow?
"#,
    )
    .figure(
        fig("race-count"),
        "Every interleaving of two or three threads that each add one to a shared counter n times, counted by the value the counter ends with, on a log scale of shares; the right value is green. Change how an increment is written, the threads and n. In this model every interleaving counts once. Real schedules are not equally likely, and the second half of the lesson is about which ones are.",
    )
    .goal(
        "fewright",
        "Write the increment as an atomic load and then an atomic store, with two threads. Find the fewest increments a thread at which fewer than one interleaving in a thousand ends right.",
        fig("race-count").set("kind", "loadstore"),
        "kind=loadstore&threads=2&right_max=0.1",
        &format!(
            "Six. At five increments {} of {} interleavings end right, {}; at six, {} of {}, {}.

The right ones are exactly the interleavings in which no increment is split, and those are the ways to order 2n whole increments, n from each thread: C(2n, n). Everything else, which is nearly everything, loses at least one. And the lowest count stays at 2 however many increments there are: a thread can load early and store late, undoing all the other did in between, as *Threads, locks and channels* showed for two increments each.

Atomic loads and stores did not help, because each step is atomic and the increment is not. Pick `fetch_add` and every interleaving ends right: the increment is one step.",
            whole(ls5[10]),
            whole(ls5.iter().sum()),
            share(ls5_share),
            whole(ls6[12]),
            whole(ls6.iter().sum()),
            share(ls6_share),
        ),
    )
    .hint("Move n up one at a time and read the share that ends right in the second line.")
    .text(
        &format!(
            r#"
Two words, then, that are easy to mix up.

A **data race** is a property of memory accesses. The Rustonomicon defines it as two or more threads accessing one location of memory at the same time, at least one of them writing, and at least one of them unsynchronised. The C11 standard (5.1.2.4, quoted from its final draft N1570) says the same in its own terms: two conflicting actions in different threads, at least one of them not atomic, neither happening before the other. And it adds: "Any such data race results in undefined behavior."

A **race condition** is a property of the result: it depends on the timing. The load-then-store above has no data race, because every access is atomic, and it is still a race condition. The Rustonomicon is plain about it: safe Rust guarantees an absence of data races, but "Rust does not prevent general race conditions."

Here is that program. It compiles in safe Rust without a warning:

```rust
use std::sync::atomic::{{AtomicU64, Ordering}};
use std::thread;

const N: u64 = 1_000_000;

fn main() {{
    let count = AtomicU64::new(0);
    thread::scope(|s| {{
        for _ in 0..2 {{
            s.spawn(|| {{
                for _ in 0..N {{
                    let v = count.load(Ordering::Relaxed);
                    count.store(v + 1, Ordering::Relaxed);
                }}
            }});
        }}
    }});
    println!("load + store: {{}} of {{}}", count.load(Ordering::Relaxed), 2 * N);

    let count = AtomicU64::new(0);
    thread::scope(|s| {{
        for _ in 0..2 {{
            s.spawn(|| {{
                for _ in 0..N {{
                    count.fetch_add(1, Ordering::Relaxed);
                }}
            }});
        }}
    }});
    println!("fetch_add:    {{}} of {{}}", count.load(Ordering::Relaxed), 2 * N);
}}
```

Built with `rustc -O` (Rust 1.99.1) and run three times on the 2-core ARM server:

```
{RUN_OUTPUT}
```
"#
        ),
    )
    .about(
        "lostshare",
        &format!(
            "In the first run, the load-then-store version counted {} of 2 000 000. What share of the increments was lost? Answer in percent.",
            whole(RUN_LOADSTORE)
        ),
        (lost_share * 100.0).round() / 100.0,
        0.05,
        "%",
        &format!(
            "2 000 000 − {} = {} increments lost, and {} ÷ 2 000 000 = {}%.

That is far more than the few nanoseconds of the window suggest, because here both threads do nothing *but* enter the window, a million times each, on two cores at once, and the line holding `count` moves between the cores all the time. A real program enters such a window far more rarely. The share also changes from run to run, and a run in which one thread happens to finish before the other starts loses nothing: the outcome is a race, and so is its size. `fetch_add` was right every time.",
            whole(RUN_LOADSTORE),
            whole(lost),
            whole(lost),
            tidy(lost_share, 2),
        ),
    )
    .hint("Subtract from 2 000 000, then divide by 2 000 000.")
    .text(
        r#"
A race condition needs no counter. The commonest one is **check, then act**: test a condition, then do something that is right only while the condition still holds. Here two threads fill a cache that sits behind a lock, and each lock is taken correctly:

```rust
let missing = !cache.lock().unwrap().contains_key("model");
if missing {
    let model = load_model();            // seconds of work
    cache.lock().unwrap().insert("model", model);
}
```

The guard of the first `lock()` is dropped at the end of its statement, so between the check and the insert the lock is free. Both threads can find the key missing and both load the model: twice the work, and the first insert overwritten. Nothing here is a data race, and the compiler is satisfied. A test that runs it with two threads on a fresh map 10 000 times, counting the loads, found both threads loading in 1 run of the 10 000 on the server, and again 1 when run a second time: a bug that a test passes 9 999 times in 10 000. The repair is to hold one guard across the check and the act, or to let the map do both at once: `cache.lock().unwrap().entry("model").or_insert_with(load_model)`.

So what safe Rust promises is narrow and exact. `Send` and `Sync` (*Threads, locks and channels*) make a data race a compile error, so the undefined behaviour of the next step cannot happen in safe code. What remains possible: race conditions like this one, deadlocks (the seventh lesson of this course), and atomics with too weak an ordering, which are no data race and still wrong (*Atomics and memory ordering*).
"#,
    )
    .multi(
        "whichrace",
        "Which of these contain a **data race**, in the sense of the C11 standard and the Rustonomicon? Tick every one.",
        &[
            "Two C threads run `count++` on a plain global `int`.",
            "Two Rust threads run `let v = c.load(Relaxed); c.store(v + 1, Relaxed);` on one `AtomicU64`.",
            "Two Rust threads each check a `Mutex<HashMap>` for a key while holding its lock, release it, and lock the same mutex again to insert the key if it was missing.",
            "In C, one thread sets a plain `int ready = 1`, and another spins in `while (!ready) {}`.",
            "Two C threads both read a plain global `int` that nobody writes after the threads start.",
            "Two C threads both run `count++` on a plain `int`, each holding the same `pthread_mutex_t` while it does.",
        ],
        &[0, 3],
        "A data race needs two accesses to one location from two threads, at least one a write, with nothing ordering them. The first and the fourth have exactly that: plain accesses, a writer, no lock, no atomic.

The second and third are race conditions without a data race: every access is atomic or under a lock, and the result still depends on timing. That is why safe Rust compiles them. The fifth has no writer, and reads never conflict. The sixth is the correct program: the mutex puts the increments in an order, one after the other.",
    )
    .hint("For each, ask: is there a write, and is there something (a lock, an atomic) that puts the two accesses in order?")
    .text(
        r#"
**Undefined behaviour is not a lost count.** In C and C++ the compiler may assume that a data race never happens, and it optimises on that assumption. Take the fourth program of the question:

```c
#include <pthread.h>
#include <stdio.h>

int ready = 0;

void *setter(void *arg) {
    ready = 1;
    return NULL;
}

int main(void) {
    pthread_t t;
    pthread_create(&t, NULL, setter, NULL);
    while (!ready) { }
    puts("saw the flag");
    pthread_join(t, NULL);
    return 0;
}
```

With GCC 15.2 on the server, `gcc -O0 -pthread flag.c` prints `saw the flag` and ends. Built with `-O2` and run under `timeout 2`, it prints nothing and is killed after two seconds, exit status 124. `gcc -O2 -S` shows why: the loop became

```
	adrp	x0, .LANCHOR0
	ldr	w0, [x0, #:lo12:.LANCHOR0]
	cbz	w0, .L5
	...
.L5:
	b	.L5
```

`ready` is loaded once. If it is 0, the program jumps to `.L5`, an instruction that jumps to itself, for ever. Nothing in the loop writes `ready` and there is no synchronisation, so a program without data races could not see it change: the compiler is entitled to read it once.

The same optimiser can also *hide* a race. This counter has two OpenMP threads and a plain `int`:

```c
#include <stdio.h>
#include <omp.h>

int count = 0;

int main(void) {
    #pragma omp parallel num_threads(2)
    for (int i = 0; i < 1000000; i++)
        count++;
    printf("count = %d of 2000000\n", count);
    return 0;
}
```

Built with `gcc -O0 -fopenmp`, three runs printed 1614045, 1471649 and 2000000. Built with `-O2`, three runs printed 2000000 every time. The race is still there: `-O2` compiled each thread's whole loop into one load, one add of 1 000 000 (as `add w0, w0, 999424` and `add w0, w0, 576`) and one store, so the window is entered once instead of a million times.
"#,
    )
    .choice(
        "hoist",
        "Why does the `-O2` build of the flag program never end?",
        &[
            "The setter thread never gets a core, because the main thread's loop keeps both busy.",
            "GCC loaded `ready` once before the loop. With no synchronisation it may assume no other thread changes it, so the loop became a jump to itself.",
            "The setter's store waits in its core's store buffer and never reaches memory.",
            "The main thread's core keeps a stale copy of `ready` in its cache and never sees the new value.",
        ],
        1,
        "The assembly settles it: there is no load inside the loop, only `b .L5`, so no hardware effect is involved. The compiler moved the load out of the loop (it **hoisted** it), which is allowed because a racing write is undefined behaviour and may be assumed away.

The tempting hardware answers are wrong for this program. A store leaves the store buffer within a short time, and caches are kept coherent (*False sharing and other parallel surprises*): a load that is actually made sees the new value soon after. The server has two cores, and the `-O0` build shows that the setter runs.

The repair is to make the flag atomic: `_Atomic int ready`, or `atomic_load_explicit(&ready, memory_order_acquire)` in the loop and a release store in the setter; in Rust, an `AtomicBool` with `Acquire` and `Release` (*Atomics and memory ordering*). Declaring it `volatile` happens to stop the hoisting, but under C11 a `volatile` access is not atomic, so the program still has a data race.",
    )
    .text(
        r#"
**Why a race hides.** A lost update needs one thread's store to land in the few nanoseconds between another thread's load and store. How often that happens is a matter of timing, and a model makes it concrete. Each of t threads goes through a window of w ns once in a run, at a moment that falls anywhere in a period of p ns. The run fails if two threads are in the window together, that is if two of the moments are less than w apart. For t moments spread at random over a stretch, every gap is at least w with probability (1 − (t − 1)w/p)^t, so

```
f = 1 − (1 − (t − 1)·w/p)^t       the chance that one run fails, about t(t − 1)·w/p
1 − (1 − f)^n                     the chance that n runs show it at least once
n = ln(0.01) ÷ ln(1 − f)          the runs for a 99% chance, about 4.6 ÷ f
```

Everything that makes a race appear or vanish moves w, p or t:

- **A `println!`** takes the lock on standard output and writes to it: microseconds, a thousand times the window, and the lock puts the threads in an order. The period grows and the threads stop meeting.
- **The optimiser** changes how often the window is entered and how wide it is, as `-O0` and `-O2` just did.
- **The cores.** On a laptop several threads may take turns on fewer cores. On a node of 128 cores, 128 threads run at once, and every pair of them is a chance to meet: f grows with t², not t.
- **The processor.** AArch64, the server's and the Mac's, reorders memory accesses that x86-64 keeps in order (*Atomics and memory ordering*), so a missing ordering that never shows on one may show on the other.
"#,
    )
    .figure(
        fig("race-window"),
        "A model, not a measurement: t threads each pass through a window of w ns once in a run, at a moment spread evenly over a period of p, and a run fails when two of them are within w of each other. The strip is one run (a failing one, if the last 1 000 had one), and the curve is the chance of having seen at least one failure after n runs. Press Run to draw 1 000 runs from a fixed generator.",
    )
    .about(
        "ninetynine",
        "Two threads, a window of 10 ns, once in 1 ms. How many runs give a 99% chance of seeing the failure at least once?",
        runs_two as f64,
        3000.0,
        "runs",
        &format!(
            "f = 1 − (1 − 10/10⁶)² ≈ 2.0 × 10⁻⁵, a failure in about 50 000 runs. Then n = ln(0.01) ÷ ln(1 − f) ≈ 4.605 ÷ (2.0 × 10⁻⁵) ≈ {} runs.

A test suite that runs this test 20 times a day would reach a 99% chance in about 31 years. A test that passed a thousand times has shown you almost nothing: 1 000 runs see this bug with a chance of 2%. Running a racy test until it fails is not a strategy; a tool that does not wait for the failure is.",
            whole(runs_two)
        ),
    )
    .with(fig("race-window"))
    .hint("First the chance of one failing run, f. Then solve (1 − f)ⁿ = 0.01 for n; when f is small, ln(1 − f) ≈ −f.")
    .goal(
        "manycores",
        "Keep the window at 10 ns and the period at 1 ms. With how many threads do 100 runs give a 99% chance of seeing the failure?",
        fig("race-window"),
        "window=10&period=1000000&runs99_max=100",
        &format!(
            "128 threads: a run fails with probability {}, and {} runs give 99%. At 64 threads it takes {}. The same code, the same window: on the laptop's two threads you would need {} runs, on a full node of 128 cores {}.

That is the bug that never shows on a laptop and shows every night on the cluster. Nothing about the code changed. The number of pairs of threads that can meet grew from 1 to 128 × 127 ÷ 2 = 8 128.",
            share(many),
            runs_many,
            runs_64,
            whole(runs_two),
            runs_many,
        ),
    )
    .hint("Leave window and period alone and move the threads up, reading the runs for 99% each time.")
    .text(
        r#"
**Finding a race without luck.** The tools that find races do not wait for the bad interleaving. They check every access against an order.

**ThreadSanitizer** (TSan) is built into GCC and Clang. The compiler puts a call before every load and store the program makes, and the run-time library behind those calls keeps two records:

- **Shadow memory.** For every 8 bytes of the program's memory, a shadow cell remembers the last few accesses to them: which thread, at which point of that thread's clock, a read or a write, atomic or not. In LLVM 21.1.0 (`tsan_defs.h`) a cell has 4 slots of 4 bytes, so the shadow takes twice the memory it watches.
- **Vector clocks.** Each thread keeps a clock with one entry for every thread: its own count of events, and the latest point of each other thread it has *heard of*. A thread hears of another only through synchronisation. Taking a lock, it takes in the clock the last holder left there when it unlocked; starting and joining a thread, and an atomic read that acquires what a write released, pass clocks on in the same way.

At every access, TSan looks in the shadow cell. If another thread made a conflicting access to those bytes (at least one of the two a write, not both atomic), and that access lies beyond what this thread's clock knows of the other, then nothing ordered the two, and TSan reports a data race. It does not need the bad interleaving: any run in which both accesses happen, in either order, is enough.

The price, from the Clang 21.1.0 documentation: a typical slowdown of 5x to 15x and a memory overhead of 5x to 10x. For C and C++ it is one flag, `-fsanitize=thread`, with `-g` for file names and line numbers in the report and `-O1` or more for speed (both from Clang's documentation; GCC 15.2's manual asks for `-g` too, "to produce more meaningful output").

The figure is that algorithm cut down to two threads and one counter.
"#,
    )
    .figure(
        fig("race-tsan"),
        "Two threads add one to `count`, under a model of ThreadSanitizer. Press a thread's marked line, or its button, to run its next step. Under each thread: its register and its vector clock. Below: `count`, the lock or the atomic and the clock it carries, and the shadow cell of `count` with the last access of each thread. Switch between a plain `int`, a mutex and an atomic.",
    )
    .goal(
        "tsanright",
        "With `count` a plain `int`, run both threads to the end so that `count` is right, 2, and ThreadSanitizer still reports a data race.",
        fig("race-tsan"),
        "guard=plain&done=1&value=2&reports_min=1",
        "Run all of A, then all of B. A's store leaves `A, epoch 3, write` in the shadow cell. When B loads, its clock is A:0 B:1: B has heard nothing of A, because nothing passed A's clock to it. Epoch 3 of A lies beyond the 0 that B knows, so the write and the read are unordered, and that is a report, although the interleaving was the lucky one and the answer is right.

Switch to the mutex and do the same: B's lock takes in the clock A left at its unlock, A:5 B:0, so by the time B loads it knows A up to epoch 5, and A's write at epoch 4 is in its past. No report. This is why TSan finds in one ordinary run what the window figure needed 230 000 runs to show.",
    )
    .hint("No need for a lost update. What does B's clock know of A when it loads, if nothing passed A's clock to B?")
    .text(
        r#"
The real thing, on the server: the counter of the last step written with two pthreads (`work` adds one a million times; the file is `counter.c`), built with GCC 15.2 and `gcc -O1 -g -fsanitize=thread -pthread counter.c -o counter_tsan`. Thread sanitizing works on this AArch64 machine. Paths and build ids are shortened:

```
==================
WARNING: ThreadSanitizer: data race (pid=828562)
  Read of size 4 at 0xaaaaaaac0014 by thread T2:
    #0 work counter.c:7 (counter_tsan+0xb48)

  Previous write of size 4 at 0xaaaaaaac0014 by thread T1:
    #0 work counter.c:7 (counter_tsan+0xb74)

  Location is global 'count' of size 4 at 0xaaaaaaac0014 (counter_tsan+0x20014)

  Thread T2 (tid=828566, running) created by main thread at:
    #0 pthread_create tsan_interceptors_posix.cpp:1078 (libtsan.so.2+0x5e83c)
    #1 main counter.c:15 (counter_tsan+0xbf8)

  Thread T1 (tid=828565, finished) created by main thread at:
    #0 pthread_create tsan_interceptors_posix.cpp:1078 (libtsan.so.2+0x5e83c)
    #1 main counter.c:14 (counter_tsan+0xbe0)

SUMMARY: ThreadSanitizer: data race counter.c:7 in work
==================
ThreadSanitizer: reported 1 warnings
count = 2000000 of 2000000
```

Read the last line and the word `finished`: in this run thread 1 had finished before thread 2 got going, the count is right, and the race is reported anyway, exactly as in the figure. The process exits with status 66, so a test run under TSan fails.

In Rust, safe code has no data races to find; TSan is for `unsafe` code and for C you call through FFI. It needs a nightly compiler: the sanitizer chapter of the Unstable Book gives `RUSTFLAGS=-Zsanitizer=thread cargo run -Zbuild-std --target x86_64-unknown-linux-gnu`, and lists `aarch64-unknown-linux-gnu` and `aarch64-apple-darwin` among its targets. This course keeps to the stable 1.99.1, so take it as something to know exists. Two more tools, both for Rust and both by name only here:

- **Miri** interprets the program and detects data races and some weak-memory effects. It runs one execution, choosing the next thread at random, and `-Zmiri-many-seeds` runs many; its README warns that it will miss bugs that only occur in a different possible execution. It needs nightly too.
- **loom** (0.7.3) runs a test under every interleaving of its threads, exhaustively by default and bounded by `LOOM_MAX_PREEMPTIONS`, using its own versions of `thread` and the atomics in builds with `--cfg loom`. It is the first figure of this lesson as a testing tool.
"#,
    )
    .text(
        r#"
**The repairs**, each with its price. Prices here are the model figures of *False sharing and other parallel surprises*: about 1 ns for an add to a line the core holds, 5 ns for an atomic add, 50 ns to bring a line from another core.

- **A lock.** With a `Mutex<u64>`, every increment takes the lock, an atomic read-modify-write on the lock's word, adds, and releases it, another. The word and the counter almost always sit in one line (the two are 16 bytes together), which moves to every core that takes the lock. A thread that finds the lock taken spins for a moment and then sleeps in the kernel, and waking it costs microseconds: *Threads, locks and channels* gave the ceiling, a speed-up of at most 1 ÷ s for a lock held a share s of the time.
- **An atomic.** `fetch_add` makes the increment one indivisible step. Right, no lock, and still one line that every core must own in its turn.
- **Data of its own, combined at the end.** Each thread counts in a variable of its own, and the counts are added once, after every thread has finished. Nothing is shared while the work runs, so there is nothing to race on and no line to move. Mind the layout: eight `u64` side by side in an array share one line, which is false sharing; give each its own line, or count in a local variable that lives in the thread's registers.
- **A channel.** Each worker sends its result to one receiver. A message for every increment is a lock with extra steps; one message from each worker at the end is the combining of the item before.

The third repair in Rust, counting the trips longer than 30 minutes:

```rust
use std::thread;

fn count_long(minutes: &[u32], threads: usize) -> u64 {
    let chunk = minutes.len().div_ceil(threads).max(1);
    thread::scope(|s| {
        let handles: Vec<_> = minutes
            .chunks(chunk)
            .map(|part| s.spawn(move || part.iter().filter(|&&m| m > 30).count() as u64))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    })
}
```

Each thread counts its own slice into a local value, and the only step that combines is the `sum` over the joined handles.
"#,
    )
    .figure(
        fig("race-fix"),
        "A model: 1 000 increments on each core, 1 ns for an add to a line the core holds, 5 ns for an atomic one, 50 ns to move a line from another core, and moves of one line made one at a time; a thread that waits for the lock spins instead of sleeping, which flatters the lock. Choose the counter and the number of cores. The bars compare all five on a log scale; a red one ended with the wrong total.",
    )
    .goal(
        "fastest",
        "At 8 threads, choose the fastest counter that ends with the right total.",
        fig("race-fix"),
        "threads=8&best=1",
        &format!(
            "The counters of their own, each on its own line: {} ns an increment, against {} for `fetch_add`, {} for the `Mutex` and {} for the counters of their own side by side. Each padded line moves at most twice, once to its core at the start and once to core 0 for the sum, where the shared line moves for nearly every one of the 8 000 increments.

The adjacent counters are right and barely faster than the atomic: the eight of them share one 64-byte line, which moves at every add, and that move, not the add, is the cost. That is false sharing, with the right answer. The plain `+=` is both slow and wrong: every load and every store wants the line, and stores overwrite each other's work. Raise the cores: the shared counters get no faster with more cores, while the private ones finish their work in the same time on any number of cores and pay only for the sum.",
            per(4),
            per(2),
            per(1),
            per(3),
        ),
    )
    .hint("At one thread the private counters and the plain one are all cheap. Which stays cheap and right when eight threads write at once?")
    .choice(
        "design",
        "Eight threads build a histogram of 80 million trips by the hour they started, 24 bins. Which design should you write?",
        &[
            "One shared `[AtomicU64; 24]`, with a `fetch_add` on the right bin for every trip.",
            "One `Mutex<[u64; 24]>`, locked for every trip.",
            "In each thread a `[u64; 24]` of its own, filled from its share of the trips; the eight arrays are added bin by bin after the threads are joined.",
            "Each thread sends the hour of every trip over an `mpsc` channel to one thread that keeps the histogram.",
        ],
        2,
        &format!(
            "Share nothing while working, combine at the end. Each thread fills 24 counters in its own memory, 10 million trips at about a nanosecond each, and the combining is 8 × 24 = 192 additions after the join.

The atomics are right, and 24 `u64` fill 192 bytes, three lines that every thread writes: in the figure's model a contended `fetch_add` costs about {} ns, and if every add moved a line, 80 million would take 80 × 10⁶ × {} ns, several seconds, where the private arrays take about a hundredth of a second. The mutex is worse still. The channel sends 80 million messages to one thread that does all the counting, so the work is no longer parallel at all; a channel is the right tool for the combining step, carrying each thread's finished array once.",
            per(2),
            per(2),
        ),
    )
    .text(
        r#"
**What you can do now**

- Count the interleavings of threads of a few steps, and the share that loses an update.
- Tell a data race from a race condition, and say which of them safe Rust rules out and which it does not.
- Explain why a data race in C is undefined behaviour, and read a loop the compiler hoisted.
- Work out from a window, a period and a number of threads how many runs a race needs before it shows, and why it shows on 128 cores and not on two.
- Say what ThreadSanitizer records and why it reports a race on a run that came out right; switch it on for C.
- Repair a shared counter with a lock, an atomic, private data or a channel, and say what each costs per increment.

The rule the rest of the course is built on: share nothing while working, combine at the end.

Next: Data parallelism with Rayon and OpenMP, making a loop parallel without writing a thread.
"#,
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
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

/// `value` to three significant digits: "4.17", "0.0694", "100".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value, places)
}

/// A share as a percentage to three significant digits: "0.649%".
fn share(p: f64) -> String {
    format!("{}%", sig(p * 100.0))
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// The index of the stop nearest `value`, on a logarithmic scale.
fn nearest(stops: &[f64], value: f64) -> usize {
    let v = value.max(1e-12).ln();
    (0..stops.len())
        .min_by(|a, b| {
            let da = (stops[*a].ln() - v).abs();
            let db = (stops[*b].ln() - v).abs();
            da.total_cmp(&db)
        })
        .unwrap_or(0)
}

/// A whole number with its thousands apart: "230 259".
fn whole(value: u64) -> String {
    grouped(u128::from(value))
}

// Every interleaving of a few increments, counted.

/// How one increment is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `count += 1` on a plain integer: load, add, store.
    Plain,
    /// An atomic `load`, then an atomic `store` of the value plus one.
    LoadStore,
    /// One atomic `fetch_add`.
    FetchAdd,
}

/// The kinds, as the figure offers them.
const KINDS: [(Kind, &str, &str); 3] = [
    (Kind::Plain, "plain", "count += 1"),
    (Kind::LoadStore, "loadstore", "load, store"),
    (Kind::FetchAdd, "fetchadd", "fetch_add"),
];

impl Kind {
    /// The steps an increment takes that another thread can come between.
    fn steps(self) -> usize {
        match self {
            Self::Plain => 3,
            Self::LoadStore => 2,
            Self::FetchAdd => 1,
        }
    }

    fn index(self) -> usize {
        KINDS.iter().position(|(k, _, _)| *k == self).unwrap_or(0)
    }

    fn name(self) -> &'static str {
        KINDS[self.index()].1
    }

    fn from_name(name: &str) -> Self {
        KINDS
            .iter()
            .find(|(_, n, _)| *n == name)
            .map_or(Self::Plain, |(k, _, _)| *k)
    }
}

/// How many interleavings of `threads` threads (2 or 3), each doing `n`
/// increments written as `kind`, end with each value of the counter (the
/// index is the value). Counted by walking every state the threads can be
/// in, one step at a time, and adding up the ways to reach it.
pub fn outcomes(threads: usize, n: usize, kind: Kind) -> Vec<u64> {
    let steps = kind.steps();
    let len = (n * steps) as u8;
    // Each thread's next step, its register, and the counter.
    type State = ([u8; 3], [u8; 3], u8);
    let mut start = [len; 3];
    for pc in start.iter_mut().take(threads) {
        *pc = 0;
    }
    let mut layer: HashMap<State, u64> = HashMap::new();
    layer.insert((start, [0; 3], 0), 1);
    for _ in 0..threads * n * steps {
        let mut next: HashMap<State, u64> = HashMap::new();
        for ((pcs, regs, mem), ways) in layer {
            for t in 0..threads {
                if pcs[t] == len {
                    continue;
                }
                let k = usize::from(pcs[t]) % steps;
                let (mut p, mut r, mut m) = (pcs, regs, mem);
                match (steps, k) {
                    (1, _) => m += 1,
                    (_, 0) => r[t] = mem,
                    (2, _) => {
                        m = regs[t] + 1;
                        r[t] = 0;
                    }
                    (_, 1) => r[t] = regs[t] + 1,
                    _ => {
                        m = regs[t];
                        r[t] = 0;
                    }
                }
                p[t] += 1;
                *next.entry((p, r, m)).or_insert(0) += ways;
            }
        }
        layer = next;
    }
    let mut out = vec![0; threads * n + 1];
    for ((_, _, mem), ways) in layer {
        out[usize::from(mem)] += ways;
    }
    out
}

/// The number of interleavings of `threads` sequences of `len` steps:
/// (threads × len)! ÷ (len!)^threads.
pub fn interleavings(threads: usize, len: usize) -> u64 {
    // Multiply binomials: choose the places of each thread in turn.
    let mut total: u128 = 1;
    let mut placed = 0;
    for _ in 0..threads {
        placed += len;
        let mut c: u128 = 1;
        for i in 0..len {
            c = c * (placed - i) as u128 / (i + 1) as u128;
        }
        total *= c;
    }
    total as u64
}

/// Two or three threads, a few increments, every interleaving counted.
#[derive(Clone, Debug)]
pub struct Count {
    threads: usize,
    n: usize,
    kind: Kind,
    ends: Vec<u64>,
}

impl Count {
    /// `threads` (2 or 3), `n` increments each (1 to 6, or to 3 with three
    /// threads) and `kind` (`plain`, `loadstore`, `fetchadd`).
    pub fn new(spec: &FigureSpec) -> Self {
        let threads = stop(spec.number("threads", 2.0), 2, 3) as usize;
        let mut c = Self {
            threads,
            n: stop(spec.number("n", 1.0), 1, 6) as usize,
            kind: Kind::from_name(spec.text("kind", "plain")),
            ends: Vec::new(),
        };
        c.recount();
        c
    }

    fn most(&self) -> usize {
        if self.threads == 2 { 6 } else { 3 }
    }

    fn recount(&mut self) {
        self.n = self.n.min(self.most());
        self.ends = outcomes(self.threads, self.n, self.kind);
    }

    fn total(&self) -> u64 {
        self.ends.iter().sum()
    }

    fn goal_value(&self) -> usize {
        self.threads * self.n
    }

    fn right(&self) -> u64 {
        self.ends[self.goal_value()]
    }

    /// The share of interleavings that end right.
    fn right_share(&self) -> f64 {
        self.right() as f64 / self.total() as f64
    }

    /// The smallest value any interleaving ends with.
    fn lowest(&self) -> usize {
        self.ends.iter().position(|w| *w > 0).unwrap_or(0)
    }

    /// The bar's top for a share, on a scale of ten decades.
    fn bar_y(p: f64) -> f64 {
        let (top, bottom) = (64.0, 254.0);
        if p <= 0.0 {
            return bottom;
        }
        top + (bottom - top) * (-p.log10()).clamp(0.0, 10.0) / 10.0
    }
}

impl Figure for Count {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let steps = self.kind.steps();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} threads, {} each, {}",
                self.threads,
                counted(self.n, "increment", "increments"),
                counted(steps, "step", "steps"),
            ),
        );
        svg.text(
            (8.0, 30.0),
            "lf-small",
            &format!(
                "{} interleavings; {} end right at {} ({})",
                whole(self.total()),
                whole(self.right()),
                self.goal_value(),
                share(self.right_share())
            ),
        );
        svg.text(
            (8.0, 46.0),
            "lf-small lf-muted",
            &format!(
                "share of interleavings by the final count; the lowest is {}",
                self.lowest()
            ),
        );
        for (d, word) in [
            (0.0, "1"),
            (2.0, "10⁻²"),
            (4.0, "10⁻⁴"),
            (6.0, "10⁻⁶"),
            (8.0, "10⁻⁸"),
            (10.0, "10⁻¹⁰"),
        ] {
            let y = Self::bar_y(10_f64.powf(-d));
            svg.line((44.0, y), (392.0, y), "lf-rule");
            svg.text((40.0, y + 4.0), "lf-end lf-small lf-muted", word);
        }
        let bars = self.goal_value();
        let width = 348.0 / bars as f64;
        let bottom = Self::bar_y(0.0);
        let total = self.total() as f64;
        for v in 1..=bars {
            let x = 44.0 + width * (v - 1) as f64;
            let ways = self.ends[v];
            if ways > 0 {
                let y = Self::bar_y(ways as f64 / total);
                let class = if v == bars { "lf-fill-good" } else { "lf-c2" };
                svg.rect((x + 2.0, y, width - 4.0, (bottom - y).max(1.0)), 2.0, class);
            }
            let mark = if v == bars {
                "lf-mid lf-small lf-bold"
            } else {
                "lf-mid lf-small"
            };
            svg.text((x + width / 2.0, 270.0), mark, &v.to_string());
        }
        svg.text(
            (218.0, 290.0),
            "lf-mid lf-small lf-muted",
            &format!("final count (right is {})", bars),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = KINDS.iter().map(|(_, _, shown)| *shown).collect();
        vec![
            pick("kind", "One increment", &names, self.kind.index()),
            slider(
                "threads",
                "Threads",
                (2.0, 3.0, 1.0),
                self.threads as f64,
                self.threads.to_string(),
            ),
            slider(
                "n",
                "Increments a thread",
                (1.0, 6.0, 1.0),
                self.n as f64,
                self.n.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("kind") {
            self.kind = KINDS[k.min(KINDS.len() - 1)].0;
        }
        if let Some(v) = action.set("threads") {
            self.threads = stop(v, 2, 3) as usize;
        }
        if let Some(v) = action.set("n") {
            self.n = stop(v, 1, 6) as usize;
        }
        self.recount();
    }

    fn readout(&self) -> String {
        format!(
            "With {} threads each making {} written as {}, {} interleavings end between {} and {}; {} of them, {}, end right at {}.",
            self.threads,
            counted(self.n, "increment", "increments"),
            KINDS[self.kind.index()].2,
            whole(self.total()),
            self.lowest(),
            self.goal_value(),
            whole(self.right()),
            share(self.right_share()),
            self.goal_value(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kind" => want == self.kind.name(),
            "threads" => is(want, self.threads as f64),
            "n" => is(want, self.n as f64),
            "right_max" => at_most(want, self.right_share() * 100.0),
            "right_min" => at_least(want, self.right_share() * 100.0),
            _ => false,
        })
    }
}

// A race window inside a period: how many runs before it shows.

/// The windows on offer, in nanoseconds.
const W_STOPS: [f64; 10] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0];
/// The periods on offer, in nanoseconds: 1 µs to 10 ms.
const P_STOPS: [f64; 5] = [1e3, 1e4, 1e5, 1e6, 1e7];
/// The thread counts on offer.
const T_STOPS: [f64; 7] = [2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0];
/// Runs made by one press.
const W_BATCH: u64 = 1000;

/// The chance that one run fails: `threads` threads each enter a window
/// of `w` ns once, at a moment spread evenly over a period of `p` ns, and
/// the run fails when two of them are within `w` of each other. For n
/// points on a stretch, all gaps are at least w with probability
/// (1 − (n − 1)w/p)ⁿ.
pub fn fail_chance(threads: usize, w: f64, p: f64) -> f64 {
    let room = 1.0 - (threads as f64 - 1.0) * w / p;
    if room <= 0.0 {
        return 1.0;
    }
    -(threads as f64 * room.ln()).exp_m1()
}

/// The runs it takes to see a failure of chance `f` a run with
/// probability `chance`: the least n with 1 − (1 − f)ⁿ ≥ chance.
pub fn runs_for(f: f64, chance: f64) -> u64 {
    if f >= 1.0 {
        return 1;
    }
    if f <= 0.0 {
        return u64::MAX;
    }
    ((-chance).ln_1p() / (-f).ln_1p()).ceil() as u64
}

/// A period as people say it: "1 ms", "10 µs".
fn period(ns: f64) -> String {
    if ns >= 1e6 {
        format!("{} ms", tidy(ns / 1e6, 1))
    } else if ns >= 1e3 {
        format!("{} µs", tidy(ns / 1e3, 1))
    } else {
        format!("{} ns", tidy(ns, 0))
    }
}

/// One run drawn: the moments the threads entered, and the first two
/// that met.
type Drawn = (Vec<f64>, Option<(usize, usize)>);

/// The window model, and runs drawn from it.
#[derive(Clone, Debug)]
pub struct Window {
    w: usize,
    p: usize,
    t: usize,
    runs: u64,
    fails: u64,
    /// The moments of the run shown, and the two that collided, if any.
    shown: Option<Drawn>,
}

impl Window {
    /// `window` and `period` in ns, and `threads`, each set to the
    /// nearest stop.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            w: nearest(&W_STOPS, spec.number("window", 10.0)),
            p: nearest(&P_STOPS, spec.number("period", 1e6)),
            t: nearest(&T_STOPS, spec.number("threads", 2.0)),
            runs: 0,
            fails: 0,
            shown: None,
        }
    }

    fn window(&self) -> f64 {
        W_STOPS[self.w]
    }

    fn period(&self) -> f64 {
        P_STOPS[self.p]
    }

    fn threads(&self) -> usize {
        T_STOPS[self.t] as usize
    }

    fn chance(&self) -> f64 {
        fail_chance(self.threads(), self.window(), self.period())
    }

    fn runs99(&self) -> u64 {
        runs_for(self.chance(), 0.99)
    }

    /// Run `run`: the moments the threads enter, and the first two that
    /// collided.
    fn draw_run(&self, run: u64) -> Drawn {
        let p = self.period();
        let mut at: Vec<(f64, usize)> = (0..self.threads())
            .map(|i| {
                let r = mix(run.wrapping_mul(0x0001_0000_0001) ^ ((i as u64) << 40) ^ 0x5EED);
                ((r >> 11) as f64 / (1u64 << 53) as f64 * p, i)
            })
            .collect();
        at.sort_by(|a, b| a.0.total_cmp(&b.0));
        let hit = at
            .windows(2)
            .find(|pair| pair[1].0 - pair[0].0 < self.window())
            .map(|pair| (pair[0].1, pair[1].1));
        let mut moments = vec![0.0; self.threads()];
        for (time, i) in at {
            moments[i] = time;
        }
        (moments, hit)
    }

    fn batch(&mut self) {
        let mut first_fail = None;
        let mut last = None;
        for _ in 0..W_BATCH {
            self.runs += 1;
            let run = self.draw_run(self.runs);
            if run.1.is_some() {
                self.fails += 1;
                if first_fail.is_none() {
                    first_fail = Some(run.clone());
                }
            }
            last = Some(run);
        }
        self.shown = first_fail.or(last);
    }

    fn reset(&mut self) {
        self.runs = 0;
        self.fails = 0;
        self.shown = None;
    }

    /// The curve's point for a number of runs (1 to 10⁷).
    fn curve_xy(&self, runs: f64) -> (f64, f64) {
        let (left, right, top, bottom) = (44.0, 388.0, 112.0, 232.0);
        let x = left + (right - left) * runs.log10().clamp(0.0, 7.0) / 7.0;
        let seen = -(runs * (-self.chance()).ln_1p()).exp_m1();
        (x, bottom - (bottom - top) * seen)
    }
}

impl Figure for Window {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} threads each enter a window of {} ns once in {}",
                self.threads(),
                tidy(self.window(), 0),
                period(self.period())
            ),
        );
        // The period as a strip, and the moments of the run shown.
        let (left, width) = (8.0, 384.0);
        svg.rect((left, 26.0, width, 22.0), 3.0, "lf-box");
        svg.text((left, 62.0), "lf-small lf-muted", "0");
        svg.text(
            (left + width, 62.0),
            "lf-end lf-small lf-muted",
            &period(self.period()),
        );
        match &self.shown {
            None => {
                svg.text(
                    (200.0, 41.0),
                    "lf-mid lf-small lf-muted",
                    "press Run to draw the moments",
                );
            }
            Some((moments, hit)) => {
                for (i, m) in moments.iter().enumerate() {
                    let x = left + width * m / self.period();
                    let bad = hit.is_some_and(|(a, b)| a == i || b == i);
                    let class = if bad {
                        "lf-bad-line"
                    } else {
                        "lf-line lf-thin"
                    };
                    svg.line((x, 28.0), (x, 46.0), class);
                }
                let word = match hit {
                    Some(_) => "this run failed: two threads met in the window",
                    None => "this run passed",
                };
                let class = if hit.is_some() {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small lf-muted"
                };
                svg.text((200.0, 62.0), class, word);
            }
        }
        let runs99 = self.runs99();
        svg.text(
            (8.0, 84.0),
            "lf-small",
            &format!(
                "chance a run fails: {}; runs for a 99% chance: {}",
                share(self.chance()),
                whole(runs99)
            ),
        );
        svg.text(
            (8.0, 100.0),
            "lf-small lf-muted",
            "chance of having seen it at least once, by runs",
        );
        let (top, bottom) = (112.0, 232.0);
        for (p, word) in [(0.0, "0"), (0.5, "50%"), (0.99, "99%")] {
            let y = bottom - (bottom - top) * p;
            let class = if p > 0.9 {
                "lf-rule lf-dash"
            } else {
                "lf-rule"
            };
            svg.line((44.0, y), (388.0, y), class);
            svg.text((40.0, y + 4.0), "lf-end lf-small lf-muted", word);
        }
        let mut d = String::new();
        for i in 0..=140 {
            let runs = 10_f64.powf(7.0 * f64::from(i) / 140.0);
            let (x, y) = self.curve_xy(runs);
            d.push_str(&format!("{}{x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }));
        }
        svg.path(d.trim_end(), "lf-none lf-accent-line");
        if runs99 <= 10_000_000 {
            let (x, y) = self.curve_xy(runs99 as f64);
            svg.line((x, y), (x, bottom), "lf-accent-line lf-dash");
            svg.circle((x, y), 3.5, "lf-dot");
        }
        for (d, word) in [(0, "1"), (2, "100"), (4, "10 000"), (6, "1 000 000")] {
            let (x, _) = self.curve_xy(10_f64.powi(d));
            svg.text((x, 248.0), "lf-mid lf-small lf-muted", word);
        }
        svg.text(
            (216.0, 264.0),
            "lf-mid lf-small lf-muted",
            "runs (a log scale)",
        );
        let tally = if self.runs == 0 {
            "no runs drawn yet".to_owned()
        } else {
            format!(
                "drawn: {} runs, {}",
                whole(self.runs),
                counted(self.fails as usize, "failure", "failures")
            )
        };
        let class = if self.fails > 0 {
            "lf-small lf-bad"
        } else {
            "lf-small"
        };
        svg.text((8.0, 288.0), class, &tally);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "window",
                "Window",
                (0.0, (W_STOPS.len() - 1) as f64, 1.0),
                self.w as f64,
                format!("{} ns", tidy(self.window(), 0)),
            ),
            slider(
                "period",
                "Period",
                (0.0, (P_STOPS.len() - 1) as f64, 1.0),
                self.p as f64,
                period(self.period()),
            ),
            slider(
                "threads",
                "Threads",
                (0.0, (T_STOPS.len() - 1) as f64, 1.0),
                self.t as f64,
                self.threads().to_string(),
            ),
            button("run", "Run 1 000 times", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("window") {
            self.w = stop(v, 0, (W_STOPS.len() - 1) as u32) as usize;
            changed = true;
        }
        if let Some(v) = action.set("period") {
            self.p = stop(v, 0, (P_STOPS.len() - 1) as u32) as usize;
            changed = true;
        }
        if let Some(v) = action.set("threads") {
            self.t = stop(v, 0, (T_STOPS.len() - 1) as u32) as usize;
            changed = true;
        }
        if changed {
            self.reset();
        }
        if action.pressed() == Some("run") {
            self.batch();
        }
    }

    fn readout(&self) -> String {
        let mut out = format!(
            "With {} threads entering a window of {} ns once in {}, a run fails with probability {}, and {} runs give a 99% chance of seeing it at least once",
            self.threads(),
            tidy(self.window(), 0),
            period(self.period()),
            share(self.chance()),
            whole(self.runs99()),
        );
        if self.runs > 0 {
            out.push_str(&format!(
                "; of {} runs drawn, {}",
                whole(self.runs),
                counted(self.fails as usize, "failed", "failed")
            ));
        }
        out.push('.');
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "window" => is(want, self.window()),
            "period" => is(want, self.period()),
            "threads" => is(want, self.threads() as f64),
            "runs99_max" => at_most(want, self.runs99() as f64),
            "fails_min" => at_least(want, self.fails as f64),
            _ => false,
        })
    }
}

// ThreadSanitizer, one step at a time.

/// How the two threads are kept apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Guard {
    None,
    Mutex,
    Atomic,
}

const GUARDS: [(Guard, &str, &str); 3] = [
    (Guard::None, "plain", "plain int"),
    (Guard::Mutex, "mutex", "mutex"),
    (Guard::Atomic, "atomic", "atomic"),
];

/// One step of a thread's program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Lock,
    Load,
    Add,
    Store,
    Unlock,
    FetchAdd,
}

impl Op {
    fn code(self) -> &'static str {
        match self {
            Self::Lock => "pthread_mutex_lock(&m);",
            Self::Load => "int r = count;",
            Self::Add => "r = r + 1;",
            Self::Store => "count = r;",
            Self::Unlock => "pthread_mutex_unlock(&m);",
            Self::FetchAdd => "atomic_fetch_add(&count, 1);",
        }
    }
}

fn program(guard: Guard) -> &'static [Op] {
    match guard {
        Guard::None => &[Op::Load, Op::Add, Op::Store],
        Guard::Mutex => &[Op::Lock, Op::Load, Op::Add, Op::Store, Op::Unlock],
        Guard::Atomic => &[Op::FetchAdd],
    }
}

/// A vector clock of the two threads.
type Clock = [u32; 2];

fn join(a: Clock, b: Clock) -> Clock {
    [a[0].max(b[0]), a[1].max(b[1])]
}

/// One access remembered in the shadow cell of `count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Access {
    thread: usize,
    epoch: u32,
    write: bool,
    atomic: bool,
}

/// What ThreadSanitizer reports.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Report {
    now: Access,
    before: Access,
    /// What the thread of `now` knew of the other's clock.
    known: u32,
}

/// The slots of a shadow cell (`kShadowCnt` in LLVM 21.1.0).
const SLOTS: usize = 4;

const NAMES: [&str; 2] = ["A", "B"];

/// Two threads that add one to `count`, run by hand under a model of
/// ThreadSanitizer.
#[derive(Clone, Debug)]
pub struct Tsan {
    guard: Guard,
    pc: [usize; 2],
    reg: [u32; 2],
    clock: [Clock; 2],
    count: u32,
    shadow: Vec<Access>,
    /// The lock's holder and the clock it was last released with.
    holder: Option<usize>,
    lock_clock: Clock,
    /// The clock the atomic `count` carries from release to acquire.
    atomic_clock: Clock,
    reports: Vec<Report>,
    /// The thread that last tried to take a lock it could not get.
    blocked: Option<usize>,
}

impl Tsan {
    /// `guard`: `plain`, `mutex` or `atomic`.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("guard", "plain");
        let guard = GUARDS
            .iter()
            .find(|(_, n, _)| *n == name)
            .map_or(Guard::None, |(g, _, _)| *g);
        Self::start(guard)
    }

    fn start(guard: Guard) -> Self {
        Self {
            guard,
            pc: [0; 2],
            reg: [0; 2],
            // Each thread starts at epoch 1 of its own and knows nothing
            // of the other.
            clock: [[1, 0], [0, 1]],
            count: 0,
            shadow: Vec::new(),
            holder: None,
            lock_clock: [0, 0],
            atomic_clock: [0, 0],
            reports: Vec::new(),
            blocked: None,
        }
    }

    fn guard_index(&self) -> usize {
        GUARDS
            .iter()
            .position(|(g, _, _)| *g == self.guard)
            .unwrap_or(0)
    }

    fn done(&self) -> bool {
        (0..2).all(|t| self.finished(t))
    }

    fn finished(&self, t: usize) -> bool {
        self.pc[t] >= program(self.guard).len()
    }

    /// Whether thread `t` can take its next step now.
    fn can_step(&self, t: usize) -> bool {
        if self.finished(t) {
            return false;
        }
        let op = program(self.guard)[self.pc[t]];
        !(op == Op::Lock && self.holder.is_some_and(|h| h != t))
    }

    /// The access by `t` checked against the shadow cell, then kept.
    fn access(&mut self, t: usize, write: bool, atomic: bool) {
        let now = Access {
            thread: t,
            epoch: self.clock[t][t],
            write,
            atomic,
        };
        for before in &self.shadow {
            let other = before.thread;
            if other == t || !(write || before.write) || (atomic && before.atomic) {
                continue;
            }
            let known = self.clock[t][other];
            if before.epoch > known {
                self.reports.push(Report {
                    now,
                    before: *before,
                    known,
                });
                break;
            }
        }
        if let Some(slot) = self.shadow.iter_mut().find(|a| a.thread == t) {
            *slot = now;
        } else if self.shadow.len() < SLOTS {
            self.shadow.push(now);
        } else {
            self.shadow[0] = now;
        }
    }

    fn step(&mut self, t: usize) {
        if !self.can_step(t) {
            if !self.finished(t) {
                self.blocked = Some(t);
            }
            return;
        }
        self.blocked = None;
        match program(self.guard)[self.pc[t]] {
            Op::Lock => {
                self.holder = Some(t);
                self.clock[t] = join(self.clock[t], self.lock_clock);
            }
            Op::Load => {
                self.access(t, false, false);
                self.reg[t] = self.count;
            }
            Op::Add => self.reg[t] += 1,
            Op::Store => {
                self.access(t, true, false);
                self.count = self.reg[t];
            }
            Op::Unlock => {
                self.lock_clock = self.clock[t];
                self.holder = None;
            }
            Op::FetchAdd => {
                self.clock[t] = join(self.clock[t], self.atomic_clock);
                self.access(t, true, true);
                self.count += 1;
                self.atomic_clock = self.clock[t];
            }
        }
        self.clock[t][t] += 1;
        self.pc[t] += 1;
    }

    fn clock_text(c: Clock) -> String {
        format!("A:{} B:{}", c[0], c[1])
    }

    fn report_text(&self) -> String {
        match self.reports.first() {
            None => "no race reported".to_owned(),
            Some(r) => format!(
                "data race: {} by {} at {}{} after {} by {} at {}{}; {} knew {} only to {}",
                if r.now.write { "write" } else { "read" },
                NAMES[r.now.thread],
                NAMES[r.now.thread],
                r.now.epoch,
                if r.before.write { "write" } else { "read" },
                NAMES[r.before.thread],
                NAMES[r.before.thread],
                r.before.epoch,
                NAMES[r.now.thread],
                NAMES[r.before.thread],
                r.known,
            ),
        }
    }
}

impl Figure for Tsan {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let ops = program(self.guard);
        for (t, name) in NAMES.iter().enumerate() {
            let x = 8.0 + 196.0 * t as f64;
            svg.text((x, 14.0), "lf-small lf-bold", &format!("thread {name}"));
            for (i, op) in ops.iter().enumerate() {
                let y = 22.0 + 20.0 * i as f64;
                let next = i == self.pc[t];
                let class = if i < self.pc[t] {
                    "lf-small lf-mono lf-muted"
                } else {
                    "lf-small lf-mono"
                };
                if next {
                    let label = format!("Run thread {name}: {}", op.code());
                    svg.hit(&format!("step:{t}"), &label, |s| {
                        s.rect((x - 4.0, y, 190.0, 18.0), 3.0, "lf-bit lf-chosen");
                        s.text((x, y + 13.0), class, op.code());
                    });
                } else {
                    svg.text((x, y + 13.0), class, op.code());
                }
            }
            let y = 132.0;
            svg.text((x, y), "lf-small", &format!("register r = {}", self.reg[t]));
            svg.text(
                (x, y + 16.0),
                "lf-small lf-mono",
                &format!("clock {}", Self::clock_text(self.clock[t])),
            );
            let state = if self.finished(t) {
                "finished"
            } else if self.blocked == Some(t) {
                "waits for the lock"
            } else {
                "runnable"
            };
            svg.text((x, y + 32.0), "lf-small lf-muted", state);
        }
        // Memory: the counter, and the lock when there is one.
        svg.rect((8.0, 176.0, 140.0, 26.0), 3.0, "lf-c1");
        svg.text(
            (78.0, 194.0),
            "lf-mid lf-small lf-bold",
            &format!("count = {}", self.count),
        );
        let lock = match self.guard {
            Guard::Mutex => format!(
                "m: {}, clock {}",
                self.holder
                    .map_or("free".to_owned(), |h| format!("held by {}", NAMES[h])),
                Self::clock_text(self.lock_clock)
            ),
            Guard::Atomic => format!(
                "atomic count carries {}",
                Self::clock_text(self.atomic_clock)
            ),
            Guard::None => "nothing orders A and B".to_owned(),
        };
        svg.text((156.0, 194.0), "lf-small", &lock);
        svg.text(
            (8.0, 222.0),
            "lf-small lf-muted",
            "shadow cell of count: the last accesses, one slot each",
        );
        for slot in 0..SLOTS {
            let x = 8.0 + 97.0 * slot as f64;
            svg.rect((x, 230.0, 91.0, 40.0), 3.0, "lf-box");
            match self.shadow.get(slot) {
                Some(a) => {
                    let kind = match (a.atomic, a.write) {
                        (true, _) => "atomic",
                        (false, true) => "write",
                        (false, false) => "read",
                    };
                    svg.text(
                        (x + 45.5, 246.0),
                        "lf-mid lf-small lf-bold",
                        &format!("{}, epoch {}", NAMES[a.thread], a.epoch),
                    );
                    svg.text((x + 45.5, 262.0), "lf-mid lf-small", kind);
                }
                None => {
                    svg.text((x + 45.5, 254.0), "lf-mid lf-small lf-muted", "empty");
                }
            }
        }
        let (class, line) = if self.reports.is_empty() {
            ("lf-small lf-good", self.report_text())
        } else {
            ("lf-small lf-bad", self.report_text())
        };
        // A report is long: split it at the semicolon.
        let mut parts = line.splitn(2, "; ");
        svg.text((8.0, 294.0), class, parts.next().unwrap_or(""));
        if let Some(rest) = parts.next() {
            svg.text((8.0, 312.0), class, rest);
        }
        if self.done() {
            svg.text(
                (392.0, 312.0),
                "lf-end lf-small lf-bold",
                &format!("done: count = {}", self.count),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = GUARDS.iter().map(|(_, _, shown)| *shown).collect();
        vec![
            pick("guard", "count is", &names, self.guard_index()),
            button("a", "Step A", self.can_step(0)),
            button("b", "Step B", self.can_step(1)),
            button("again", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(g) = action.picked("guard") {
            *self = Self::start(GUARDS[g.min(GUARDS.len() - 1)].0);
        }
        match action.pressed() {
            Some("a") => self.step(0),
            Some("b") => self.step(1),
            Some("again") => *self = Self::start(self.guard),
            _ => {}
        }
        if let Some(t) = action.hit("step:") {
            match t {
                "0" => self.step(0),
                "1" => self.step(1),
                _ => {}
            }
        }
    }

    fn readout(&self) -> String {
        format!(
            "With count as a {}, thread A has run {} and thread B {}, count is {}, A's clock is {} and B's is {}, and the sanitizer says: {}.",
            GUARDS[self.guard_index()].2,
            counted(self.pc[0], "step", "steps"),
            counted(self.pc[1], "step", "steps"),
            self.count,
            Self::clock_text(self.clock[0]),
            Self::clock_text(self.clock[1]),
            self.report_text(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "guard" => want == GUARDS[self.guard_index()].1,
            "done" => is(want, f64::from(u8::from(self.done()))),
            "value" => is(want, f64::from(self.count)),
            "reports" => is(want, self.reports.len() as f64),
            "reports_min" => at_least(want, self.reports.len() as f64),
            _ => false,
        })
    }
}

// The repairs of a shared counter, with the cache line moving.

/// Increments each thread makes.
const F_EACH: usize = 1000;
/// Nanoseconds to move a line from another core (the model's choice,
/// as in "False sharing and other parallel surprises").
const F_MOVE: f64 = 50.0;
/// An add to a line the core owns.
const F_ADD: f64 = 1.0;
/// An atomic read-modify-write on a line the core owns.
const F_RMW: f64 = 5.0;
/// Counters of 8 bytes in a line of 64.
const F_PER_LINE: usize = 8;
/// The most threads.
const F_THREADS: u32 = 16;

/// How the counter is shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Plain,
    Mutex,
    Atomic,
    Adjacent,
    Padded,
}

const VARIANTS: [(Variant, &str, &str); 5] = [
    (Variant::Plain, "plain", "plain +="),
    (Variant::Mutex, "mutex", "Mutex"),
    (Variant::Atomic, "atomic", "fetch_add"),
    (Variant::Adjacent, "adjacent", "own, adjacent"),
    (Variant::Padded, "padded", "own, padded"),
];

impl Variant {
    fn index(self) -> usize {
        VARIANTS
            .iter()
            .position(|(v, _, _)| *v == self)
            .unwrap_or(0)
    }

    fn shared(self) -> bool {
        matches!(self, Self::Plain | Self::Mutex | Self::Atomic)
    }
}

/// One step of an increment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// Read the shared counter into the register.
    Read,
    /// Write the register plus one back.
    WriteBack,
    Lock,
    /// Add one to the counter, owning its line.
    Add,
    Unlock,
    /// One atomic add.
    Rmw,
    /// Add one to the thread's own counter.
    Own,
}

fn steps_of(v: Variant) -> &'static [Step] {
    match v {
        Variant::Plain => &[Step::Read, Step::WriteBack],
        Variant::Mutex => &[Step::Lock, Step::Add, Step::Unlock],
        Variant::Atomic => &[Step::Rmw],
        Variant::Adjacent | Variant::Padded => &[Step::Own],
    }
}

/// A cache line: which cores hold a copy, when it is next free to move,
/// and how often it moved.
#[derive(Clone, Debug, Default)]
struct Line {
    holders: u32,
    free: f64,
    moves: u32,
    /// The cores it moved to, in order (the last few kept).
    path: Vec<usize>,
}

impl Line {
    /// Core `c` touches the line at `now` for `cost`, wanting it for
    /// itself when `own`. Returns when the access ends.
    fn touch(&mut self, c: usize, now: f64, cost: f64, own: bool) -> f64 {
        let bit = 1u32 << c;
        let have = if own {
            self.holders == bit
        } else {
            self.holders & bit != 0
        };
        let end = if have {
            now + cost
        } else {
            self.moves += 1;
            self.path.push(c);
            if self.path.len() > 12 {
                self.path.remove(0);
            }
            now.max(self.free) + F_MOVE + cost
        };
        self.holders = if own { bit } else { self.holders | bit };
        self.free = self.free.max(end);
        end
    }
}

/// What one run of the model gives.
#[derive(Clone, Debug)]
pub struct FRun {
    /// Nanoseconds from the start to the total read at the end.
    pub elapsed: f64,
    /// The total the program reads at the end.
    pub total: u64,
    /// The lines the counters live on.
    lines: Vec<Line>,
}

impl FRun {
    /// Nanoseconds of wall time for each increment, all threads together.
    pub fn per_add(&self, threads: usize) -> f64 {
        self.elapsed / (threads * F_EACH) as f64
    }

    pub fn right(&self, threads: usize) -> bool {
        self.total == (threads * F_EACH) as u64
    }
}

/// Runs `threads` cores of `F_EACH` increments each under `v`. Cores take
/// their steps in the order of their clocks; a line that is not held
/// costs a move, and moves of one line wait for each other.
pub fn f_run(v: Variant, threads: usize) -> FRun {
    let steps = steps_of(v);
    let line_count = match v {
        Variant::Adjacent => threads.div_ceil(F_PER_LINE),
        Variant::Padded => threads,
        _ => 1,
    };
    let mut lines = vec![Line::default(); line_count];
    let line_of = |c: usize| match v {
        Variant::Adjacent => c / F_PER_LINE,
        Variant::Padded => c,
        _ => 0,
    };
    let mut time = vec![0.0_f64; threads];
    let mut done = vec![0usize; threads];
    let mut at = vec![0usize; threads];
    let mut reg = vec![0u64; threads];
    let mut own = vec![0u64; threads];
    let mut shared = 0u64;
    let mut holder: Option<usize> = None;
    loop {
        let ready = (0..threads)
            .filter(|c| done[*c] < F_EACH)
            .filter(|c| !(steps[at[*c]] == Step::Lock && holder.is_some_and(|h| h != *c)))
            .min_by(|a, b| time[*a].total_cmp(&time[*b]).then(a.cmp(b)));
        let Some(c) = ready else { break };
        let line = &mut lines[line_of(c)];
        let now = time[c];
        time[c] = match steps[at[c]] {
            Step::Read => {
                reg[c] = shared;
                line.touch(c, now, F_ADD, false)
            }
            Step::WriteBack => {
                shared = reg[c] + 1;
                line.touch(c, now, F_ADD, true)
            }
            Step::Lock => {
                holder = Some(c);
                line.touch(c, now, F_RMW, true)
            }
            Step::Add => {
                shared += 1;
                line.touch(c, now, F_ADD, true)
            }
            Step::Unlock => {
                holder = None;
                let end = line.touch(c, now, F_RMW, true);
                // Those who waited for the lock see it free from here.
                for (d, t) in time.iter_mut().enumerate() {
                    if d != c && done[d] < F_EACH && steps[at[d]] == Step::Lock {
                        *t = t.max(end);
                    }
                }
                // The releasing thread's loop takes a nanosecond before it
                // asks again, so a waiter is first in line.
                end + F_ADD
            }
            Step::Rmw => {
                shared += 1;
                line.touch(c, now, F_RMW, true)
            }
            Step::Own => {
                own[c] += 1;
                line.touch(c, now, F_ADD, true)
            }
        };
        at[c] += 1;
        if at[c] == steps.len() {
            at[c] = 0;
            done[c] += 1;
        }
    }
    // Thread 0 reads the result once every thread has finished.
    let mut end = time.iter().copied().fold(0.0, f64::max);
    let total = if v.shared() {
        end = lines[0].touch(0, end, F_ADD, false);
        shared
    } else {
        for c in 0..threads {
            end = lines[line_of(c)].touch(0, end, F_ADD, false);
        }
        own.iter().sum()
    };
    FRun {
        elapsed: end,
        total,
        lines,
    }
}

/// A shared counter and its repairs, on 1 to 16 cores.
#[derive(Clone, Debug)]
pub struct Fix {
    variant: Variant,
    threads: usize,
    runs: Vec<FRun>,
}

impl Fix {
    /// `variant` (`plain`, `mutex`, `atomic`, `adjacent`, `padded`) and
    /// `threads` (1 to 16).
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("variant", "mutex");
        let variant = VARIANTS
            .iter()
            .find(|(_, n, _)| *n == name)
            .map_or(Variant::Mutex, |(v, _, _)| *v);
        let mut f = Self {
            variant,
            threads: stop(spec.number("threads", 2.0), 1, F_THREADS) as usize,
            runs: Vec::new(),
        };
        f.rerun();
        f
    }

    fn rerun(&mut self) {
        self.runs = VARIANTS
            .iter()
            .map(|(v, _, _)| f_run(*v, self.threads))
            .collect();
    }

    fn run(&self) -> &FRun {
        &self.runs[self.variant.index()]
    }

    /// Whether the chosen variant is right and no right one is faster.
    fn best(&self) -> bool {
        let t = self.threads;
        let mine = self.run();
        mine.right(t)
            && self
                .runs
                .iter()
                .filter(|r| r.right(t))
                .all(|r| r.elapsed >= mine.elapsed - 1e-9)
    }

    fn bar_x(ns: f64) -> f64 {
        // 0.1 ns to 1 000 ns, four decades.
        let (left, right) = (112.0, 330.0);
        left + (right - left) * ((ns.log10() + 1.0) / 4.0).clamp(0.0, 1.0)
    }

    fn moved(run: &FRun) -> u32 {
        run.lines.iter().map(|l| l.moves).sum()
    }
}

impl Figure for Fix {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.threads;
        let run = self.run();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} cores, {} increments each: {}",
                t,
                whole(F_EACH as u64),
                VARIANTS[self.variant.index()].2
            ),
        );
        let cell = (384.0 / t as f64).min(48.0);
        let core_x = |c: usize| 8.0 + cell * c as f64;
        for c in 0..t {
            svg.rect((core_x(c) + 1.0, 24.0, cell - 2.0, 20.0), 3.0, "lf-c3");
            svg.text(
                (core_x(c) + cell / 2.0, 38.0),
                "lf-mid lf-small",
                &c.to_string(),
            );
        }
        // The lines the counters live on, under the cores that use them.
        let spans: Vec<(usize, usize)> = match self.variant {
            Variant::Adjacent => (0..t.div_ceil(F_PER_LINE))
                .map(|i| (i * F_PER_LINE, ((i + 1) * F_PER_LINE).min(t)))
                .collect(),
            Variant::Padded => (0..t).map(|c| (c, c + 1)).collect(),
            _ => vec![(0, t)],
        };
        for (i, (a, b)) in spans.iter().enumerate() {
            let x = core_x(*a) + 1.0;
            let w = cell * (b - a) as f64 - 2.0;
            for c in *a..*b {
                svg.line(
                    (core_x(c) + cell / 2.0, 44.0),
                    (core_x(c) + cell / 2.0, 56.0),
                    "lf-line lf-thin",
                );
            }
            svg.rect((x, 56.0, w, 22.0), 3.0, "lf-c1");
            let moves = run.lines[i].moves;
            let word = if spans.len() == 1 {
                format!("one line, moved {} times", whole(u64::from(moves)))
            } else if w >= 150.0 {
                format!("line {i}, moved {} times", whole(u64::from(moves)))
            } else {
                moves.to_string()
            };
            if spans.len() == 1 && w < 150.0 {
                // Too long for a line under two or three cores: beside it.
                svg.text((x + w + 6.0, 71.0), "lf-small", &word);
            } else {
                svg.text((x + w / 2.0, 71.0), "lf-mid lf-small", &word);
            }
        }
        let path = if self.variant.shared() || self.variant == Variant::Adjacent {
            let p: Vec<String> = run.lines[0].path.iter().map(ToString::to_string).collect();
            format!("line 0 last went to cores {}", p.join(", "))
        } else {
            "each line moves to its core once, and to core 0 at the end".to_owned()
        };
        svg.text((8.0, 96.0), "lf-small lf-muted", &path);
        // The five variants, by wall time an increment.
        svg.text(
            (8.0, 120.0),
            "lf-small lf-muted",
            "wall time an increment, all cores together (log scale)",
        );
        for (d, word) in [(-1, "0.1"), (0, "1"), (1, "10"), (2, "100 ns")] {
            let x = Self::bar_x(10_f64.powi(d));
            svg.line((x, 128.0), (x, 300.0), "lf-rule");
            svg.text((x, 316.0), "lf-mid lf-small lf-muted", word);
        }
        for (i, (v, _, shown)) in VARIANTS.iter().enumerate() {
            let r = &self.runs[i];
            let y = 134.0 + 34.0 * i as f64;
            let chosen = *v == self.variant;
            let name_class = if chosen {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.hit(&format!("variant:{i}"), &format!("Choose {shown}"), |s| {
                s.rect((4.0, y - 2.0, 104.0, 28.0), 3.0, "lf-clear");
                s.text((8.0, y + 16.0), name_class, shown);
            });
            let ns = r.per_add(self.threads);
            let x = Self::bar_x(ns);
            let mut class = if r.right(t) { "lf-c2" } else { "lf-fill-bad" }.to_owned();
            if chosen {
                class.push_str(" lf-chosen");
            }
            svg.rect((112.0, y, (x - 112.0).max(2.0), 24.0), 2.0, &class);
            let verdict = if r.right(t) {
                format!("{} ns", sig(ns))
            } else {
                format!("{} ns, wrong", sig(ns))
            };
            let word_class = if r.right(t) {
                "lf-small"
            } else {
                "lf-small lf-bad"
            };
            svg.text((x + 4.0, y + 16.0), word_class, &verdict);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = VARIANTS.iter().map(|(_, _, shown)| *shown).collect();
        vec![
            pick("variant", "Counter", &names, self.variant.index()),
            slider(
                "threads",
                "Threads",
                (1.0, f64::from(F_THREADS), 1.0),
                self.threads as f64,
                self.threads.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("variant") {
            self.variant = VARIANTS[i.min(VARIANTS.len() - 1)].0;
        }
        if let Some(i) = action.hit("variant:").and_then(|i| i.parse::<usize>().ok()) {
            self.variant = VARIANTS[i.min(VARIANTS.len() - 1)].0;
        }
        if let Some(v) = action.set("threads") {
            let t = stop(v, 1, F_THREADS) as usize;
            if t != self.threads {
                self.threads = t;
                self.rerun();
            }
        }
    }

    fn readout(&self) -> String {
        let t = self.threads;
        let r = self.run();
        let result = if r.right(t) {
            format!("the right total of {}", whole(r.total))
        } else {
            format!(
                "a total of {} where {} was right",
                whole(r.total),
                whole((t * F_EACH) as u64)
            )
        };
        format!(
            "With {} and {} increments on each, the {} counter takes {} ns, {} ns an increment, moves its lines {} times and reads {}.",
            counted(t, "thread", "threads"),
            whole(F_EACH as u64),
            VARIANTS[self.variant.index()].2,
            whole(r.elapsed.round() as u64),
            sig(r.per_add(t)),
            whole(u64::from(Self::moved(r))),
            result,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "variant" => want == VARIANTS[self.variant.index()].1,
            "threads" => is(want, self.threads as f64),
            "best" => is(want, f64::from(u8::from(self.best()))),
            "right" => is(want, f64::from(u8::from(self.run().right(self.threads)))),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = races();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert!((9..=10).contains(&questions.len()));
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        // The numbers quoted from the server's run.
        assert!(RUN_OUTPUT.starts_with("load + store: 1218757 of 2000000"));
        let lost = questions
            .iter()
            .find(|q| q.id.ends_with(".lostshare"))
            .map(|q| q.answer.clone());
        assert!(matches!(lost, Some(Answer::Number { value, .. }) if (value - 39.06).abs() < 1e-9));
        let runs = questions
            .iter()
            .find(|q| q.id.ends_with(".ninetynine"))
            .map(|q| q.answer.clone());
        assert!(
            matches!(runs, Some(Answer::Number { value, .. }) if (value - 230_258.0).abs() < 0.5)
        );
    }

    #[test]
    fn interleavings_are_counted() {
        assert_eq!(interleavings(2, 3), 20);
        assert_eq!(interleavings(3, 3), 1680);
        assert_eq!(interleavings(2, 6), 924);
        assert_eq!(interleavings(2, 18), 9_075_135_300);
        assert_eq!(outcomes(2, 1, Kind::Plain), vec![0, 18, 2]);
        assert_eq!(outcomes(2, 2, Kind::Plain), vec![0, 0, 702, 216, 6]);
        assert_eq!(outcomes(3, 1, Kind::Plain), vec![0, 1404, 270, 6]);
        let six = outcomes(2, 6, Kind::Plain);
        assert_eq!(six.iter().sum::<u64>(), 9_075_135_300);
        assert_eq!((six[2], six[12]), (4050, 924));
        let ls = outcomes(2, 5, Kind::LoadStore);
        assert_eq!((ls[10], ls.iter().sum::<u64>()), (252, 184_756));
        let ls = outcomes(2, 6, Kind::LoadStore);
        assert_eq!((ls[12], ls.iter().sum::<u64>()), (924, 2_704_156));
        for n in 1..=6 {
            let f = outcomes(2, n, Kind::FetchAdd);
            assert_eq!(f[2 * n], f.iter().sum::<u64>());
        }
        let three = outcomes(3, 3, Kind::Plain);
        assert_eq!(three.iter().sum::<u64>(), interleavings(3, 9));
        assert_eq!(three[9], 1680);
    }

    #[test]
    fn the_lowest_count_is_two_for_two_increments_or_more() {
        for kind in [Kind::Plain, Kind::LoadStore] {
            for n in 2..=6 {
                let ends = outcomes(2, n, kind);
                assert_eq!(ends.iter().position(|w| *w > 0), Some(2), "{kind:?} {n}");
            }
        }
        // The right ones are the interleavings that keep each increment
        // whole: C(2n, n) of them.
        for n in 1..=6 {
            assert_eq!(outcomes(2, n, Kind::Plain)[2 * n], interleavings(2, n));
        }
    }

    #[test]
    fn the_count_goal_needs_six_increments() {
        let mut c = Count::new(&fig("race-count").set("kind", "loadstore"));
        let goal = "kind=loadstore&threads=2&right_max=0.1";
        assert!(!c.reached(goal));
        for n in 1..=5 {
            c.act(&set("n", f64::from(n)));
            assert!(!c.reached(goal), "{n}");
        }
        assert!((c.right_share() - 252.0 / 184_756.0).abs() < 1e-12);
        c.act(&set("n", 6.0));
        assert!(c.reached(goal));
        assert!(c.readout().contains("0.0342%"), "{}", c.readout());
        // Three threads stop at three increments.
        c.act(&set("threads", 3.0));
        assert_eq!(c.n, 3);
        c.act(&choose("kind", 2));
        assert!((c.right_share() - 1.0).abs() < 1e-12);
        assert!(c.draw().contains("final count"));
    }

    #[test]
    fn the_window_model_matches_its_formula_and_its_runs() {
        let two = fail_chance(2, 10.0, 1e6);
        assert!((two - 1.99999e-5).abs() < 1e-10);
        assert_eq!(runs_for(two, 0.99), 230_258);
        let many = fail_chance(128, 10.0, 1e6);
        assert!((many - 0.150_1).abs() < 1e-3, "{many}");
        assert_eq!(runs_for(many, 0.99), 29);
        assert_eq!(runs_for(fail_chance(64, 10.0, 1e6), 0.99), 115);
        // Drawn runs agree with the formula.
        let mut w = Window::new(&fig("race-window").set("threads", 128));
        for _ in 0..10 {
            w.act(&press("run"));
        }
        let rate = w.fails as f64 / w.runs as f64;
        assert!((rate - many).abs() < 0.015, "{rate}");
        assert!(w.draw().contains("this run failed"));
    }

    #[test]
    fn the_window_goal_takes_128_threads() {
        let mut w = Window::new(&fig("race-window"));
        let goal = "window=10&period=1000000&runs99_max=100";
        assert!(!w.reached(goal));
        assert!(w.readout().replace('\u{202f}', " ").contains("230 258"));
        for t in 0..6 {
            w.act(&set("threads", f64::from(t)));
            assert!(!w.reached(goal));
        }
        w.act(&set("threads", 6.0));
        assert!(w.reached(goal));
        // A wider window would do it too, but not under the goal's terms.
        let mut v = Window::new(&fig("race-window"));
        v.act(&set("window", 9.0));
        assert!(!v.reached(goal));
    }

    #[test]
    fn tsan_reports_a_race_even_when_the_count_is_right() {
        let mut t = Tsan::new(&fig("race-tsan"));
        let goal = "guard=plain&done=1&value=2&reports_min=1";
        assert!(!t.reached(goal));
        for _ in 0..3 {
            t.act(&press("a"));
        }
        assert!(t.reports.is_empty());
        for _ in 0..3 {
            t.act(&press("b"));
        }
        assert_eq!(t.count, 2);
        assert!(t.reached(goal));
        assert!(
            t.report_text()
                .starts_with("data race: read by B at B1 after write by A at A3")
        );
        // The lost update is reported as well.
        let mut t = Tsan::new(&fig("race-tsan"));
        for id in ["a", "b", "a", "a", "b", "b"] {
            t.act(&press(id));
        }
        assert_eq!(t.count, 1);
        assert!(!t.reports.is_empty());
    }

    #[test]
    fn a_mutex_or_an_atomic_orders_the_accesses() {
        let mut t = Tsan::new(&fig("race-tsan").set("guard", "mutex"));
        t.act(&press("a"));
        // B cannot take the lock while A holds it.
        t.act(&press("b"));
        assert_eq!(t.pc[1], 0);
        assert_eq!(t.blocked, Some(1));
        for _ in 0..4 {
            t.act(&press("a"));
        }
        for _ in 0..5 {
            t.act(&press("b"));
        }
        assert!(t.done());
        assert!(t.reached("guard=mutex&done=1&value=2&reports=0"));
        assert_eq!(t.clock[1], [5, 6]);
        let mut t = Tsan::new(&fig("race-tsan"));
        t.act(&choose("guard", 2));
        t.act(&press("b"));
        t.act(&Action::Hit("step:0".to_owned()));
        assert!(t.reached("guard=atomic&done=1&value=2&reports=0"));
        assert!(t.draw().contains("count = 2"));
    }

    #[test]
    fn the_repairs_cost_what_the_line_costs() {
        // One thread: no moves but the first.
        let one = f_run(Variant::Atomic, 1);
        assert!(one.right(1));
        assert!((one.per_add(1) - 5.0).abs() < 0.2, "{}", one.per_add(1));
        // Eight threads.
        let t = 8;
        let runs: Vec<FRun> = VARIANTS.iter().map(|(v, _, _)| f_run(*v, t)).collect();
        let per: Vec<f64> = runs.iter().map(|r| r.per_add(t)).collect();
        assert!(!runs[0].right(t), "the plain counter loses updates");
        assert!(runs[1..].iter().all(|r| r.right(t)));
        assert!((per[2] - 55.0).abs() < 1.0, "fetch_add {}", per[2]);
        assert!((per[1] - 61.0).abs() < 2.0, "mutex {}", per[1]);
        assert!((per[3] - 51.0).abs() < 1.0, "adjacent {}", per[3]);
        assert!(per[4] < 0.2, "padded {}", per[4]);
        // Padded: each line moves once to its core and once to core 0.
        assert_eq!(runs[4].lines.iter().map(|l| l.moves).sum::<u32>(), 15);
    }

    #[test]
    fn the_fix_goal_is_the_padded_counter() {
        let mut f = Fix::new(&fig("race-fix"));
        let goal = "threads=8&best=1";
        assert!(!f.reached(goal));
        f.act(&set("threads", 8.0));
        for i in 0..4 {
            f.act(&choose("variant", i));
            assert!(!f.reached(goal), "{i}");
        }
        f.act(&Action::Hit("variant:4".to_owned()));
        assert!(f.reached(goal));
        let shown = f.draw().replace('\u{202f}', " ");
        assert!(shown.contains("each line moves to its core once"));
        // Adjacent counters at 16 threads use two lines.
        f.act(&set("threads", 16.0));
        f.act(&choose("variant", 3));
        assert_eq!(f.run().lines.len(), 2);
        assert!(f.draw().contains("line 1, moved"));
    }
}
