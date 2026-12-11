//! Lesson 3: work stealing.
//!
//! Its figures: four workers with deques summing a range that splits as
//! it runs, stepped one moment at a time; the same pool run to the end
//! with thieves that take the oldest or the newest piece; a task graph
//! shaped by depth and fan-out, with its work, span and a greedy
//! schedule on P workers; and the base-case size of a recursion against
//! the time it takes on P workers.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![stealing()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "steal-deques" => Box::new(Deques::new(spec)),
        "steal-order" => Box::new(Order::new(spec)),
        "steal-dag" => Box::new(Dag::new(spec)),
        "steal-cutoff" => Box::new(Cutoff::new(spec)),
        _ => return None,
    })
}

/// The Rust program that spawns a thread for every split, run twice on
/// the server (rustc 1.99.1, `-O`).
const THREAD_RUN: &str =
    "cutoff 1048576:   0 threads spawned,   0 alive at once,   0.40 ms, sum 549755289600
cutoff  262144:   3 threads spawned,   2 alive at once,   0.89 ms, sum 549755289600
cutoff   65536:  15 threads spawned,   8 alive at once,   1.50 ms, sum 549755289600
cutoff    4096: 255 threads spawned, 122 alive at once,  18.50 ms, sum 549755289600
cutoff 1048576:   0 threads spawned,   0 alive at once,   0.51 ms, sum 549755289600
cutoff  262144:   3 threads spawned,   2 alive at once,   2.57 ms, sum 549755289600
cutoff   65536:  15 threads spawned,   8 alive at once,   1.66 ms, sum 549755289600
cutoff    4096: 255 threads spawned,  96 alive at once,  17.18 ms, sum 549755289600";

/// The OpenMP task version, GCC 15.2, `OMP_NUM_THREADS=2`, run twice.
const TASK_RUN: &str = "cutoff      1: 1048575 tasks, leaves run by thread 0: 524288, thread 1: 524288,  248.00 ms, sum 549755289600
cutoff     64:   16383 tasks, leaves run by thread 0:   8192, thread 1:   8192,    5.30 ms, sum 549755289600
cutoff   4096:     255 tasks, leaves run by thread 0:     41, thread 1:    215,    1.47 ms, sum 549755289600
cutoff  65536:      15 tasks, leaves run by thread 0:     16, thread 1:      0,    1.47 ms, sum 549755289600
cutoff      1: 1048575 tasks, leaves run by thread 0: 524288, thread 1: 524288,  280.00 ms, sum 549755289600
cutoff     64:   16383 tasks, leaves run by thread 0:   8192, thread 1:   8192,    6.16 ms, sum 549755289600
cutoff   4096:     255 tasks, leaves run by thread 0:    256, thread 1:      0,    1.49 ms, sum 549755289600
cutoff  65536:      15 tasks, leaves run by thread 0:      2, thread 1:     14,    1.04 ms, sum 549755289600";

/// `/proc/sys/kernel/threads-max` and `ulimit -u` on the server.
const THREADS_MAX: u64 = 86_725;
const USER_PROCS: u64 = 43_362;

/// The model price of one operation on a shared queue: the lock and its
/// line brought from another core, in ns.
const QUEUE_OP: f64 = 50.0;
/// The tasks of the queue question, in ns.
const QUEUE_TASK: f64 = 1000.0;

/// The cores one shared queue keeps busy, when every task is pushed once
/// and popped once and the queue does one operation at a time.
pub fn queue_cores(op: f64, task: f64) -> f64 {
    task / (2.0 * op)
}

/// How many pieces Rayon's splitter makes of `len` items on `threads`
/// threads when nothing is stolen, with pieces of at least `min`: the
/// logic of `Splitter` and `LengthSplitter` in `src/iter/plumbing/mod.rs`
/// of rayon 1.12.0.
pub fn pieces(len: u64, splits: u64, min: u64) -> u64 {
    if len / 2 >= min.max(1) && splits > 0 {
        let mid = len / 2;
        pieces(mid, splits / 2, min) + pieces(len - mid, splits / 2, min)
    } else {
        1
    }
}

/// The tasks a halving recursion over `items` makes with base case
/// `cutoff`: one for every split.
pub fn tasks(items: u64, cutoff: u64) -> u64 {
    if items <= cutoff.max(1) {
        0
    } else {
        let mid = items / 2;
        1 + tasks(mid, cutoff) + tasks(items - mid, cutoff)
    }
}

fn stealing() -> Lesson {
    let cores = queue_cores(QUEUE_OP, QUEUE_TASK);
    let three = Pool::new(deque_setup(3, 8)).run();
    let four16 = Pool::new(deque_setup(4, 16)).run();
    let four32 = Pool::new(deque_setup(4, 32)).run();
    let four8 = Pool::new(deque_setup(4, 8)).run();
    let bal_old = Pool::new(order_setup(8, true, false, ORDER_STEAL)).run();
    let bal_new = Pool::new(order_setup(8, false, false, ORDER_STEAL)).run();
    let unev_old = Pool::new(order_setup(8, true, true, ORDER_STEAL)).run();
    let unev_new = Pool::new(order_setup(8, false, true, ORDER_STEAL)).run();
    let grow: Vec<(usize, usize)> = [1024, 4096, 16_384]
        .iter()
        .map(|&items| {
            let run = |oldest| {
                Pool::new(Setup {
                    items,
                    ..order_setup(4, oldest, false, ORDER_STEAL)
                })
                .run()
                .steals
            };
            (run(true), run(false))
        })
        .collect();
    let rayon_pieces = pieces(1_000_000, 8, 1);
    let rayon_pieces_min = pieces(1_000_000, 8, 100_000);
    let big = Shape {
        depth: 10,
        fan: 2,
        leaf: 20,
        node: 1,
    };
    let (w_big, s_big) = (big.work(), big.span());
    let bound8 = w_big as f64 / 8.0 + s_big as f64;
    let sim8 = big.greedy(8);
    let small = Shape {
        depth: 5,
        fan: 2,
        leaf: 20,
        node: 1,
    };
    let knee = small.knee();
    let small_times: Vec<u64> = [8, 16, 32, 64].map(|p| small.greedy(p)).to_vec();
    let cut_tasks = tasks(1 << 20, 4096);
    let cut = Cutoff::new(&fig("steal-cutoff"));
    let (best_at, best) = cut.best();
    let near: Vec<u32> = (0..=CUT_MAX_LOG)
        .filter(|&b| cut.finishes[b as usize] as f64 <= 1.05 * best as f64)
        .map(|b| 1 << b)
        .collect();
    let dear = Cutoff::new(&fig("steal-cutoff").set("steal", "1000")).best();
    let alone = Cutoff::new(&fig("steal-cutoff").set("workers", "1")).best();
    Lesson::new("parallel", "stealing", "Work stealing", 25)
    .summary("Explain what a work-stealing pool does with a closure given to join, why the thief takes the oldest piece, and predict from work and span how fast a recursive program can go and where its base case belongs.")
    .text(
        r#"
*Data parallelism with Rayon and OpenMP* ended inside Rayon: a parallel iterator is cut in halves, and the halves in halves, into jobs that idle threads take from busy ones. This lesson is about that machinery, the **work-stealing pool**, which sits under Rayon, under Tokio and under most task systems you will meet.

The loops of the last lesson were easy to divide, because their iterations existed before the loop began: 16 iterations, 4 threads, deal them out. The hard case is **work that creates work**:

- quicksort partitions an array around a pivot and then sorts the two parts, whose sizes are known only after the partition;
- a walk over a tree (a directory of Parquet files partitioned by date, a decision tree) finds a subtree's size only by walking it;
- `par_iter` itself, which splits a range in two, and each half in two again, while it runs.

No schedule can be fixed in advance, because the pieces do not exist yet, and their sizes are unknown when they do. `static` is out, and `dynamic` needs a counter over a range known in advance. What is needed is a place where new pieces of work go when they are made, and where an idle thread finds them.
"#,
    )
    .text(
        r#"
The obvious place is **one shared queue**. Every worker pushes the tasks it creates onto it and takes its next task from it, behind one lock. It is correct and it balances perfectly: no worker idles while any task waits.

It is also a bottleneck, for the reason of *False sharing and other parallel surprises*. Every push and every pop takes the lock and writes the queue's head or tail, so the line holding them moves to the core that does it, one core at a time. With the model prices of the first lesson of this course, about 50 ns to bring a line from another core, the queue serves about one operation every 50 ns, however many cores wait for it. Adding cores adds waiting, not throughput.

And the order is wrong for the cache. A queue hands each worker whatever task is oldest anywhere in the pool, usually one that another core created and whose data sits in that core's cache.
"#,
    )
    .number(
        "queue",
        "A pool keeps all its tasks in one shared queue. Every task is pushed once and popped once, each operation costs 50 ns of the queue's time, and the queue does one operation at a time. The tasks take 1 µs each. At most how many cores can the queue keep busy?",
        cores,
        "cores",
        &format!(
            "Each task needs 2 × 50 = 100 ns of the queue. The queue can therefore hand out at most 1 task every 100 ns, 10 million a second. A core that finishes a 1 µs task every microsecond wants 1 million a second, so the queue feeds {} cores, and a 64-core node runs at the speed of {} of them.

Halve the tasks to 500 ns and the answer halves to 5. That is the trap: the finer you cut the work, which is what balancing needs, the more the one queue costs. Shrinking the 50 ns is not possible past a point, since it is the price of moving one line between cores.",
            tidy(cores, 0),
            tidy(cores, 0),
        ),
    )
    .hint("How long does the queue spend on one task? How many tasks a second is that, and how many does one busy core want?")
    .text(
        r#"
**Work stealing** removes the shared queue from the common case. Each worker owns a **deque**, a queue with two ends, called the **bottom** and the **top**:

- the owner pushes the tasks it creates onto the **bottom** and pops its next task from the **bottom**: newest first, like a call stack, so it continues with the work it just made, whose data is hot in its own cache;
- a worker with nothing to do becomes a **thief**: it picks another worker, the **victim**, and takes the task at the **top** of the victim's deque, the oldest one there.

That is the algorithm of Blumofe and Leiserson ("Scheduling Multithreaded Computations by Work Stealing", J. ACM 46(5), 1999), in their words: a processor "treats its ready deque like a call stack, pushing and popping from the bottom", threads that migrate "are removed from the top", and a thief takes the top thread of "a victim processor chosen uniformly at random". When every worker has work, nobody touches anyone else's deque, and nothing is shared.

Rayon does the same. In the source of rayon 1.12.0 (whose pool is the crate `rayon-core` 1.13.0, in `rayon-core/src/registry.rs`), each worker's deque is a `crossbeam_deque::Worker::new_lifo()`, and an idle worker looks first in its own deque, then steals from the others beginning at a random one, and last takes a job injected from outside the pool. The documentation of `rayon::scope` says it plainly: tasks are "prioritized in a LIFO order on the thread from which they were spawned", and "Other threads always steal from the other end of the deque, like FIFO order."

In the figure, worker 0 starts with the sum of 64 items, and the other three have nothing. Before you step it: which piece will the first thief take? And with leaves of 32 items, how many of the four workers will ever get work?
"#,
    )
    .figure(
        fig("steal-deques"),
        "A model of a pool summing 64 items. A worker holding a piece bigger than the leaf size splits it: it pushes the right half onto the bottom of its deque and keeps the left half, which is what Rayon's `join` does with its two closures. A leaf is summed at one item a tick; a split and a steal take one tick, a pop none. An idle worker pops the bottom of its own deque, or else steals the top of the first non-empty deque after its own number (Rayon starts at a random one). Press Step, or Play.",
    )
    .goal(
        "allbusy",
        "Find the largest leaf size at which all four workers are busy at the same moment, and step until they are.",
        fig("steal-deques"),
        "leaf=16&allbusy=1",
        &format!(
            "16. At tick 0 worker 0 splits 0–63 and worker 1 steals the half it pushed, 32–63. At tick 1 both split again, and workers 2 and 3 steal 16–31 and 48–63, the tops of their deques. Four leaves of 16, four workers.

With leaves of 32 there are only 2 leaves, and at most {} of the 4 workers ever has work: a program cannot run on more workers than it has pieces at once. With leaves of 8 all four are busy too, after {} in the whole run against {} at 16, and the sum ends at tick {} against {}: the extra splits cost more than they buy here, which is the question of the base case that comes back at the end of this lesson.",
            four32.most_busy,
            counted(four8.steals, "steal", "steals"),
            four16.steals,
            four8.finish,
            four16.finish,
        ),
    )
    .hint("Try each leaf size from the largest down. Two leaves can keep at most two workers busy.")
    .number(
        "steals",
        "Now three workers, leaves of 8, everything else as in the figure: worker 0 holds 0–63 at tick 0, and a thief tries the workers after its own number in turn (worker 2 tries 0, then 1). Follow the run to the end. How many steals are there?",
        three.steals as f64,
        "steals",
        &format!(
            "{}. Tick 0: worker 0 pushes 32–63 and worker 1 steals it; worker 2 finds nothing. Tick 1: worker 0 pushes 16–31, worker 1 pushes 48–63, and worker 2 steals 16–31 from the top of worker 0. Then all three split down to leaves of 8 and sum, popping their own deques, until worker 0 is empty at tick 19. It steals 48–63 from worker 1, the only deque with anything left, splits it at tick 20, and an idle worker steals the other half, 56–63. The sum ends at tick {}.

Four steals against {} splits: every other piece was pushed and popped by its owner, with nobody else touching its deque. The 64 items took {} ticks, against 64 ÷ 3 ≈ 21.3 if they were shared perfectly with no splits at all. Set the figure to 3 workers to see the same run.",
            three.steals,
            three.finish,
            three.tasks,
            three.finish,
        ),
    )
    .with(fig("steal-deques").set("workers", "3"))
    .hint("Write down the three deques after each tick. Steals happen only at ticks 0, 1, 19 and 20.")
    .text(
        r#"
**Why the thief takes the oldest piece.** In a recursion that halves its work, each push is half the size of the one before it: a deque reads 32–63, 16–31, 8–15 from top to bottom. The oldest piece is the largest, and it is larger than everything below it put together. So one steal moves as much work as possible, and the thief then splits that piece in its own deque, where it makes its own pieces to be stolen. So the steals grow with the workers and the depth of the recursion, not with the number of tasks, as the next figure shows. And thief and owner work at opposite ends, so they rarely touch the same element.

The classic deque for this is the design of David Chase and Yossi Lev ("Dynamic Circular Work-Stealing Deque", SPAA 2005). Its one idea, with the atomics of *Atomics and memory ordering*: the deque is an array with two indices, `bottom`, which only the owner writes, and `top`, which only grows. Thieves take the top with a **compare-and-swap** on `top`, so two thieves cannot take the same task. The owner pushes and pops at the bottom with plain loads and stores; in the paper's words, "the owner can pop inexpensively (without using a CAS operation) provided that doing so does not cause the deque to become empty". Only when it takes the last task, which a thief may be taking at the same moment, does the owner compare-and-swap `top` too, and one of them wins. The array is circular and grows when it fills.

Rayon's deque comes from `crossbeam-deque` (0.8, in the `Cargo.toml` of rayon 1.12.0). Its documentation (0.8.6) says a LIFO worker pushes and pops at the same end, and "Tasks are stolen from the end opposite to where they get pushed."
"#,
    )
    .figure(
        fig("steal-order").set("policy", "newest"),
        "A model run to the end: 4 096 items in leaves of 16, split as in the last figure, with items, splits and pops priced as there and a steal costing what you set. Choose whether a thief takes the oldest piece of its victim's deque or the newest, the load (halves, or splits at a quarter, as a quicksort with a bad pivot does) and the workers. The bars are the workers' leaves in the order they ran them; the short dark ones are steals; the dashed line is all the work shared evenly.",
    )
    .goal(
        "oldest",
        "Set the uneven load and 8 workers, and say before you look which policy needs fewer steals: pick it.",
        fig("steal-order").set("policy", "newest"),
        "load=uneven&workers=8&fewer=1",
        &format!(
            "Oldest first: {} steals against {}, and done at {} against {}. With halves on 8 workers it is {} against {}, done at {} against {}.

A thief that takes the newest piece gets the smallest there is, the one its victim has just pushed and was about to pop. It sums those few items and must steal again. So with the oldest first the steals stay nearly flat as the problem grows, and with the newest first they grow with it: on 4 workers with halves and steals of 5, the model counts {}, {} and {} steals for 1 024, 4 096 and 16 384 items taking the oldest, against {}, {} and {} taking the newest. A thief at the owner's end would also compete with the owner for every pop, which is what the Chase-Lev deque is built to avoid.

With cheap steals and few workers the two can tie: the first steals of a run find one piece in each deque, and then the oldest and the newest are the same piece.",
            unev_old.steals,
            unev_new.steals,
            unev_old.finish,
            unev_new.finish,
            bal_old.steals,
            bal_new.steals,
            bal_old.finish,
            bal_new.finish,
            grow[0].0,
            grow[1].0,
            grow[2].0,
            grow[0].1,
            grow[1].1,
            grow[2].1,
        ),
    )
    .hint("Which end of a deque holds the large pieces of a recursion that splits as it goes?")
    .text(
        r#"
**What `rayon::join` does.** Its signature in 1.12.0:

```rust
pub fn join<A, B, RA, RB>(oper_a: A, oper_b: B) -> (RA, RB)
where
    A: FnOnce() -> RA + Send,
    B: FnOnce() -> RB + Send,
    RA: Send,
    RB: Send,
```

A recursive sum with it, written from the documentation; Rayon cannot be built on the course's server, so this has not been run here (on your laptop: `cargo add rayon@1.12.0`, `cargo run --release`):

```rust
fn sum(v: &[u64]) -> u64 {
    if v.len() <= 4096 {
        return v.iter().sum(); // the sequential base case
    }
    let (left, right) = v.split_at(v.len() / 2);
    let (a, b) = rayon::join(|| sum(left), || sum(right));
    a + b
}
```

Step by step, from `join_context` in `rayon-core/src/join/mod.rs` at the tag v1.12.0, on a thread of the pool:

1. Wrap closure B in a job that lives on this thread's stack, with a latch to say when it is done, and push it onto the bottom of this worker's deque. It is now there to be stolen.
2. Run closure A on this thread. The comment in the source: "Execute task a; hopefully b gets stolen in the meantime."
3. Pop from the bottom of the deque, looking for B. If B is still there, nobody stole it: run it here, as an ordinary call.
4. If the deque runs out before B turns up, B was stolen. Wait on its latch, and while waiting, find other work: the worker's own deque, then stealing, as an idle worker does.
5. Return both results. If either closure panicked, the panic is passed on after both have finished.

When no thread is idle, step 3 always finds B, so the cost of `join` is a push and a pop of a job on the stack, with no allocation and no other core involved: a little more than calling A and B one after the other. The documentation of `scope` says `join` "can make exclusive use of the stack", where a task spawned in a scope must be allocated on the heap. Called from a thread outside the pool, `join` first hands itself to the pool through a global queue (the **injector**), and the caller blocks on a lock until the pool has run it.
"#,
    )
    .text(
        r#"
**`scope` and `spawn`** are the other way in: `rayon::scope(|s| { s.spawn(|_| ...); })` starts any number of tasks, which may spawn more, and `scope` returns only when all of them have finished. The documentation of 1.12.0 asks you to "Prefer `join()` (or, even better, parallel iterators) where possible", because each spawned task is a heap allocation.

**`par_iter` is `join` with a splitter.** In `src/iter/plumbing/mod.rs`, `bridge_producer_consumer` splits a producer in the middle and calls `join_context` on the two halves, recursively, until a **splitter** says stop. The splitter keeps a budget, `splits`, which starts at `current_num_threads()`. Each split halves it, and when it reaches 0 the piece is folded sequentially. The `LengthSplitter` also refuses a split that would leave a half shorter than `min_len` (1 unless you call `with_min_len`). And then the adaptive part, in the code itself:

```rust
if stolen {
    // This job was stolen!  Reset the number of desired splits to the
    // thread count, if that's more than we had remaining anyway.
    self.splits = Ord::max(crate::current_num_threads(), self.splits / 2);
    true
}
```

`stolen` is `context.migrated()`: true when the closure runs on another thread than the one that made it, which includes a job injected into the pool from a thread outside it. A piece that was stolen is evidence of idle threads, so it is cut finely again; a piece nobody stole is cut only as often as the first budget allows. The source's comment calls this **thief-splitting**.
"#,
    )
    .number(
        "pieces",
        "Inside `pool.install(|| (0..1_000_000).into_par_iter().for_each(...))`, so already on a worker of a pool of 8 threads, and with no piece ever stolen by luck, into how many pieces does Rayon 1.12.0 split the range?",
        rayon_pieces as f64,
        "pieces",
        &format!(
            "The budget starts at 8. The first split halves it to 4 in each half, the next to 2, then 1, then 0, and a piece with a budget of 0 is not split. That is 4 levels of halving, 2⁴ = {rayon_pieces} pieces of 62 500 items: twice the threads, so there is something left to steal. With `.with_min_len(100_000)` the length rule stops it one level earlier, at {rayon_pieces_min} pieces of 125 000.

Called from `main`, outside the pool, the count is another: the first two halves count as migrated, because the call was injected into the pool, so each starts again from a budget of 8 and the range ends in 32 pieces of 31 250 (read from the source of rayon-core 1.13.0; not run).

Every steal resets the stolen piece's budget to at least 8, so a real run makes more pieces where threads were idle, and the count changes from run to run. That is why the last lesson's `reduce` called its identity a number of times that depends on the run."
        ),
    )
    .hint("Halve the budget of 8 at each split. When does it reach 0?")
    .text(
        &format!(
            r#"
**How fast can it go?** Draw the program as a graph: every task a node with its cost, every spawn and every wait an edge. Two numbers describe it.

- **Work**, T₁: the sum of all the costs, which is the time on one worker.
- **Span**, T∞ (the **critical path**): the costliest path from start to end, which is the time on infinitely many workers, since the tasks on a path must run one after another.

No schedule on P workers beats either: T_P ≥ T₁/P and T_P ≥ T∞. Their ratio, the **parallelism** T₁/T∞, is the most speed-up the program can ever have, and you can work it out before running anything. Beyond P ≈ T₁/T∞, more workers find nothing to do.

The theorem that makes work stealing more than a heuristic is Blumofe and Leiserson's: for a fully strict computation (one whose tasks wait only for their own children, as `join` does), the expected time with their randomised work stealing is **T₁/P + O(T∞)**: the work divided among the workers, plus a constant times the critical path. Their paper also states the greedy-scheduling theorem it builds on: any schedule that never leaves a worker idle while a task is ready takes at most T₁/P + T∞. Each term is a lower bound, so this is within a factor of 2 of the best possible. When T₁/P is much larger than T∞, that is when the parallelism is much more than P, the first term wins and the speed-up is close to P.

Take a balanced binary recursion of depth 10: 1 024 leaves of 20 µs each, and 1 023 inner tasks, each with a split of 1 µs before its children and a combine of 1 µs after them. T₁ = 1 024 × 20 + 1 023 × 2 = {} µs. The critical path goes down one branch and back up: T∞ = 10 × 2 + 20 = {} µs. The parallelism is {}.
"#,
            grouped(u128::from(w_big)),
            s_big,
            tidy(w_big as f64 / s_big as f64, 1),
        ),
    )
    .about(
        "bound",
        "For that recursion, what is the greedy bound T₁/P + T∞ on 8 workers, in µs?",
        bound8,
        1.0,
        "µs",
        &format!(
            "{} ÷ 8 + {} = {} + {} = {} µs. The lower bound is T₁/8 = {} µs, so the bound promises {}% of the ideal speed-up of 8. The figure's greedy schedule of this graph on 8 workers takes {} µs.

With a parallelism of {}, 8 workers are far below the point where the span matters: the 40 µs of critical path is 1.4% of the time. It is the other way round with leaves of 2 000 µs and only 4 of them: the parallelism would be about 4, and 8 workers could not do better than 4.",
            grouped(u128::from(w_big)),
            s_big,
            tidy(w_big as f64 / 8.0, 2),
            s_big,
            tidy(bound8, 2),
            tidy(w_big as f64 / 8.0, 2),
            tidy(100.0 * (w_big as f64 / 8.0) / bound8, 1),
            sim8,
            tidy(w_big as f64 / s_big as f64, 0),
        ),
    )
    .hint("Divide the work by 8, then add the span. Both are in the last step.")
    .figure(
        fig("steal-dag"),
        "A model: a recursion of the depth and fan-out you choose, whose inner tasks split for 1 unit before their children and combine for 1 unit after, and whose leaves cost what you set. Above, the tasks at each level; below, the time on P workers on log scales: the solid line is a greedy schedule simulated (no worker idles while a task is ready, and steals are free), the dashed line the lower bound max(T₁/P, T∞), the thin one the bound T₁/P + T∞.",
    )
    .goal(
        "knee",
        "Keep depth 5, fan-out 2 and leaves of 20. Find the number of workers P from which doubling to 2P gains less than 5 percent, and set it.",
        fig("steal-dag"),
        "depth=5&fan=2&leaf=20&knee=1",
        &format!(
            "P = {knee}. The work is {} units and the span {}, a parallelism of {}. The simulated times at 8, 16, 32 and 64 workers are {}, {}, {} and {}. Going from 16 to 32 still pays, because 32 leaves on 16 workers take two rounds; going from 32 to 64 gains nothing, because there are only 32 leaves.

The parallelism said so before anything ran: about 23, so beyond a few tens of workers the program is its own critical path. Now make a graph whose parallelism is under 2. A fan-out of 1 is a chain, a loop written as a recursion, with no parallelism at all; depth 1 with leaves of 50 is two tasks after a split and before a combine, 1.96. A program that is to use a node of 128 cores needs a parallelism of many hundreds.",
            small.work(),
            small.span(),
            tidy(small.work() as f64 / small.span() as f64, 1),
            small_times[0],
            small_times[1],
            small_times[2],
            small_times[3],
        ),
    )
    .hint("Move P up and watch the simulated time. How many leaves can run at once?")
    .text(
        &format!(
            r#"
**Run here: a thread for every split.** Before pools, the direct way to write the recursive sum is to spawn a thread for one half at every split, with `thread::scope` from *Threads, locks and channels*:

```rust
fn sum(v: &[u64], cutoff: usize) -> u64 {{
    if v.len() <= cutoff {{
        return v.iter().sum();
    }}
    let (left, right) = v.split_at(v.len() / 2);
    thread::scope(|s| {{
        let other = s.spawn(|| sum(right, cutoff));
        let a = sum(left, cutoff);
        a + other.join().unwrap()
    }})
}}
```

The program sums 2²⁰ items with four cutoffs and counts the threads with atomics. Built with `rustc -O` (1.99.1) and run twice on the server:

```
{THREAD_RUN}
```

Every split is a thread: 2²⁰ ÷ 4096 = 256 leaves need 255 of them, and they cost about 70 µs each here (about, on two shared cores), where the whole sum takes under a millisecond. The program was not run with smaller cutoffs, on purpose: a cutoff of 1 spawns 1 048 575 threads over the run, and this server allows {} threads alive at once in all (`/proc/sys/kernel/threads-max`) and {} processes and threads for one user (`ulimit -u`). If more are alive at once than that, `Scope::spawn` panics, as its documentation says it does when the system cannot create a thread.

The same recursion as **OpenMP tasks**, which the 5.2 specification defines in 12.5 (`task`) and 15.5 (`taskwait`):

```c
long sum(const long *v, long n, long cutoff) {{
    if (n <= cutoff) {{
        long s = 0;
        for (long i = 0; i < n; i++) s += v[i];
        return s;
    }}
    long a, b;
    #pragma omp task shared(a)
    a = sum(v, n / 2, cutoff);
    b = sum(v + n / 2, n - n / 2, cutoff);
    #pragma omp taskwait
    return a + b;
}}
```

called once from `#pragma omp parallel` and `#pragma omp single`. With counters added (not shown), built with GCC 15.2 as `gcc -O2 -fopenmp` and run twice with `OMP_NUM_THREADS=2`:

```
{TASK_RUN}
```

A million tasks in about a quarter of a second: about 0.25 µs a task against about 70 µs a thread, which is why a pool runs tasks on a few threads instead of a thread for each. The specification leaves the order of tasks to the implementation (12.9, "which one is chosen is unspecified"), and GCC 15.2's libgomp does **not** steal: its `task.c` keeps one queue of ready tasks for the team behind one mutex, the design of the start of this lesson. It also has a cutoff of its own: when more than 64 × the team's threads tasks exist that have not finished, `GOMP_task` runs a new task at once, in place, instead of queuing it. LLVM's OpenMP library (`libomp`; `kmp_tasking.cpp` at LLVM 21.1.0) does steal: each thread has a deque of tasks, takes its own from the tail and takes from another thread's head. So look in the source of the library you run before you count on either.
"#,
            grouped(u128::from(THREADS_MAX)),
            grouped(u128::from(USER_PROCS)),
        ),
    )
    .number(
        "tasks",
        "A recursive sum over 2²⁰ items halves its range until a piece has at most 4 096 items, and creates one task at every split. How many tasks does it create?",
        cut_tasks as f64,
        "tasks",
        &format!(
            "2²⁰ ÷ 2¹² = 256 leaves. A binary tree with 256 leaves has 255 inner nodes, and each inner node is one split: {cut_tasks} tasks, which is what both programs counted. In general a halving recursion over n items with a cutoff b creates about n ÷ b − 1 tasks, so each halving of the cutoff doubles them: with a cutoff of 64 the OpenMP run made 16 383, and with a cutoff of 1, 1 048 575.

The count of tasks sets the overhead: tasks × the cost of making one. The count of leaves sets the parallelism. A good cutoff leaves more leaves than workers and far fewer tasks than items."
        ),
    )
    .hint("How many leaves of 4 096 make 2²⁰? How many splits does a binary tree with that many leaves have?")
    .figure(
        fig("steal-cutoff"),
        "A model: 16 384 items at 1 ns each, summed on the pool of the first figures by a recursion that splits each piece at a quarter, as a quicksort with a poor pivot does, so that the leaves differ in size; run to the end. Each split costs the task cost you set; a steal costs what you set. The curve is the time against the cutoff, the base-case size, on log scales; the dashed line is the items shared evenly with no overhead at all. Move the cutoff to read each point.",
    )
    .goal(
        "cutoff",
        "With 8 workers, tasks of 20 ns and steals of 200 ns, set the cutoff to within 5 percent of the fastest.",
        fig("steal-cutoff"),
        "workers=8&task=20&steal=200&near=1",
        &format!(
            "The fastest is a cutoff of {}, at {} ns; within 5 percent of it: {}. A cutoff of 1 takes {} ns, most of it spent making 16 383 tasks of 20 ns each, and a cutoff of 16 384, no parallelism at all, {} ns.

Too small, and the run is the cost of making tasks: each halving of the cutoff doubles them. Too large, and there are too few leaves, of uneven sizes, to keep 8 workers busy to the end: at the best cutoff there are {} leaves for 8 workers. The best depends on the prices. With steals of 1 000 ns it moves up to {}, because each steal must now buy a larger piece; with 1 worker it is {}, no split at all. The rule of thumb: leaves large enough that making a task costs a few percent of one (20 ns against about 1 µs here), and several times as many leaves as workers.",
            grouped(u128::from(best_at)),
            grouped(u128::from(best)),
            near.iter().map(|&b| grouped(u128::from(b))).collect::<Vec<_>>().join(", "),
            grouped(u128::from(cut.finishes[0])),
            grouped(u128::from(cut.finishes[CUT_MAX_LOG as usize])),
            cut.made[best_at.trailing_zeros() as usize] + 1,
            grouped(u128::from(dear.0)),
            grouped(u128::from(alone.0)),
        ),
    )
    .hint("Move the cutoff from 1 upwards and read the time. The curve is the whole answer.")
    .text(
        r#"
**What goes wrong.**

- **Blocking in a pool thread.** A pool has as many threads as cores, and a thread that waits on I/O, a lock or a channel `recv` holds a core's worth of the pool doing nothing. Rayon's documentation of `join` in 1.12.0 warns that the closures are assumed to be "CPU-bound tasks that do not perform I/O or other blocking operations", and that "if you cause one closure to be blocked waiting on another (for example, using a channel), that could lead to a deadlock": if the closure that would send is still in the deque of the thread that blocked, nobody runs it.
- **A thread that waits also steals.** Step 4 of `join` runs other work while it waits for a stolen half. That work can be anything in the pool, including a task that wants a lock the waiting thread holds.
- **Pools inside pools.** Every Rayon thread that calls a library with its own pool, an OpenMP BLAS for example, starts that library's threads too: 8 Rayon threads each running 8 OpenMP threads is 64 threads on 8 cores, **oversubscription**, and the cores spend their time switching. Rayon's own nesting is fine: a `par_iter` inside a `join` uses the same pool. `ThreadPool::install` from a thread of another pool "will try to keep busy while the `op` completes in its target pool", running other tasks meanwhile.
- **Tasks too small.** The last figure: without a sequential base case, the overhead of making tasks is the whole run.
"#,
    )
    .choice(
        "deadlock",
        "A closure in a Rayon pool takes a `std::sync::Mutex` guard, and while it holds the guard it calls `rayon::join` on two closures that do not touch the mutex. Other tasks in the pool lock the same mutex now and then. Which is true?",
        &[
            "It is safe: the two closures of the `join` do not touch the mutex, so nothing can wait for it while the guard is held.",
            "It can hang: if the second closure is stolen, the thread waits for it by running other tasks, and if one of those locks the same mutex, the thread waits on a lock it holds itself.",
            "It can hang only if the pool has a single thread.",
            "Rust rejects it at compile time, because a `MutexGuard` is not `Send`.",
        ],
        1,
        "While `join` waits for its stolen half, the thread looks for other work: its own deque, then stealing (step 4). It may pick up any task, including one that locks the mutex this thread already holds. The standard library's documentation for 1.99.1 says that locking a mutex in the thread that already holds it is unspecified, and that `lock` \"will not return on the second call (it might panic or deadlock, for example)\".

The first answer looks only at the two closures and forgets what the waiting thread does in between. The third is backwards: with one thread nothing is ever stolen, both closures run in place, and the thread never waits. The fourth confuses where the guard is used: the guard never moves to another thread, so `Send` does not come into it, and the program compiles. The repair is to hold no lock across a `join`, a `scope` or a parallel iterator.",
    )
    .text(
        r#"
**The same idea elsewhere**, one line each, from each project's own documentation or source:

- **Cilk** (MIT): the language whose runtime "employs the Work-Stealing Algorithm described in this paper", says Blumofe and Leiserson's conclusion. The idea is older (their paper traces it to Burton and Sleep and to Halstead's Multilisp); Blumofe and Leiserson made it provably good, and Cilk's runtime put it to work.
- **Tokio** (1.54.1): the multi-threaded runtime under async Rust (*Async: futures and executors*) gives each worker a local queue of at most 256 tasks and a global queue, and when both are empty takes half the tasks of another worker's local queue.
- **Go** (1.25.0): in `runtime/proc.go`, a P (a processor) with an empty run queue calls `runqsteal`, which steals "half of elements from local runnable queue of p2", and checks the global queue once every 61 scheduling rounds.
- **Java's ForkJoinPool** (Java SE 25): "employing *work-stealing*: all threads in the pool attempt to find and execute tasks submitted to the pool and/or created by other active tasks".
- **oneTBB** (its Developer Guide, the page "How Task Scheduler Works"): each thread pushes to and takes from the bottom of its deque, depth first, and when it runs out it steals "the oldest task spawned by another thread" from the top of a randomly chosen deque.
- **OpenMP tasks**: `#pragma omp task` and `taskwait` say what may run in parallel; whether the library steals is its own choice, and libgomp's is a shared queue.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say why a single shared queue limits a pool, and work out how many cores it can feed.
- Step a work-stealing pool by hand: push and pop at the bottom, steal from the top, and count the steals.
- Explain why a thief takes the oldest piece, and what the Chase-Lev deque does with a compare-and-swap only on the last task.
- Trace `rayon::join` from its source, and say how many pieces `par_iter` makes on P threads and what a steal changes.
- Compute work, span and parallelism of a recursion, and the bound T₁/P + T∞, before running it.
- Choose a base case, and recognise blocking, locks held across `join` and nested pools for the trouble they are.

Next: Message passing: ranks, sends, receives, for programs that share no memory at all.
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
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// A whole number with its thousands apart.
fn whole(value: u64) -> String {
    grouped(u128::from(value))
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is below `want`.
fn below(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have < w)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

// The pool: workers with deques, a range that splits as it runs.

/// The items `lo` to `hi` − 1 of the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub lo: u32,
    pub hi: u32,
}

impl Piece {
    pub fn size(self) -> u32 {
        self.hi - self.lo
    }

    fn name(self) -> String {
        format!("{}–{}", self.lo, self.hi - 1)
    }
}

/// How a pool is set up: the range, the leaf size, the workers, which
/// end a thief takes, how the range splits, and the prices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub items: u32,
    pub leaf: u32,
    pub workers: usize,
    /// Thieves take the oldest piece (the top); else the newest.
    pub oldest: bool,
    /// Split at a quarter instead of the middle.
    pub uneven: bool,
    /// The price of a split, of a steal and of one item.
    pub split: u64,
    pub steal: u64,
    pub item: u64,
    /// Keep a log of each step and the spans of each worker.
    pub trace: bool,
}

/// Something a worker did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Split {
        w: usize,
        kept: Piece,
        pushed: Piece,
    },
    Start {
        w: usize,
        piece: Piece,
    },
    Done {
        w: usize,
        piece: Piece,
    },
    Pop {
        w: usize,
        piece: Piece,
    },
    Steal {
        w: usize,
        from: usize,
        piece: Piece,
    },
    Miss {
        w: usize,
    },
}

impl Event {
    fn worker(self) -> usize {
        match self {
            Self::Split { w, .. }
            | Self::Start { w, .. }
            | Self::Done { w, .. }
            | Self::Pop { w, .. }
            | Self::Steal { w, .. }
            | Self::Miss { w } => w,
        }
    }

    fn said(self) -> String {
        match self {
            Self::Split { kept, pushed, .. } => {
                format!("pushed {}, kept {}", pushed.name(), kept.name())
            }
            Self::Start { piece, .. } => format!("sums {}", piece.name()),
            Self::Done { piece, .. } => format!("done {}", piece.name()),
            Self::Pop { piece, .. } => format!("popped {}", piece.name()),
            Self::Steal { from, piece, .. } => format!("stole {} from W{from}", piece.name()),
            Self::Miss { .. } => "nothing to steal".to_owned(),
        }
    }
}

/// A stretch of a worker's time: a leaf summed, or a steal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub worker: usize,
    pub start: u64,
    pub end: u64,
    pub steal: bool,
}

#[derive(Clone, Debug)]
struct Worker {
    /// Front is the top (oldest), back the bottom (newest).
    deque: VecDeque<Piece>,
    /// A piece to split or start next.
    held: Option<Piece>,
    /// A leaf being summed until `free_at`.
    working: Option<Piece>,
    free_at: u64,
    seq: u64,
    finished: bool,
}

/// A work-stealing pool summing a range, simulated event by event.
#[derive(Clone, Debug)]
pub struct Pool {
    pub setup: Setup,
    workers: Vec<Worker>,
    seq: u64,
    pub now: u64,
    pub steals: usize,
    pub misses: usize,
    pub tasks: usize,
    pub summed: u32,
    pub finish: u64,
    pub first_largest: Option<bool>,
    pub most_busy: usize,
    pub log: Vec<Event>,
    pub spans: Vec<Span>,
    pub ended: bool,
}

impl Pool {
    pub fn new(setup: Setup) -> Self {
        let workers = (0..setup.workers)
            .map(|k| Worker {
                deque: VecDeque::new(),
                held: (k == 0).then_some(Piece {
                    lo: 0,
                    hi: setup.items,
                }),
                working: None,
                free_at: 0,
                seq: k as u64,
                finished: false,
            })
            .collect();
        Self {
            setup,
            workers,
            seq: setup.workers as u64,
            now: 0,
            steals: 0,
            misses: 0,
            tasks: 0,
            summed: 0,
            finish: 0,
            first_largest: None,
            most_busy: 1,
            log: Vec::new(),
            spans: Vec::new(),
            ended: false,
        }
    }

    /// The workers holding a piece or summing one.
    pub fn busy(&self) -> usize {
        self.workers
            .iter()
            .filter(|w| w.held.is_some() || w.working.is_some())
            .count()
    }

    fn has_work(&self, k: usize) -> bool {
        let w = &self.workers[k];
        w.held.is_some() || w.working.is_some() || !w.deque.is_empty()
    }

    fn schedule(&mut self, k: usize, at: u64) {
        self.workers[k].free_at = at;
        self.workers[k].seq = self.seq;
        self.seq += 1;
    }

    fn next(&self) -> Option<usize> {
        self.workers
            .iter()
            .enumerate()
            .filter(|(_, w)| !w.finished)
            .min_by_key(|(_, w)| (w.free_at, w.seq))
            .map(|(k, _)| k)
    }

    fn note(&mut self, event: Event) {
        if self.setup.trace {
            self.log.push(event);
        }
    }

    /// What worker `k` does when it is next free.
    fn decide(&mut self, k: usize) {
        let t = self.workers[k].free_at;
        self.now = t;
        if let Some(piece) = self.workers[k].working.take() {
            self.summed += piece.size();
            self.note(Event::Done { w: k, piece });
        }
        if let Some(p) = self.workers[k].held.take() {
            if p.size() > self.setup.leaf {
                let mid = if self.setup.uneven {
                    p.lo + (p.size() / 4).max(1)
                } else {
                    p.lo + p.size() / 2
                };
                let kept = Piece { lo: p.lo, hi: mid };
                let pushed = Piece { lo: mid, hi: p.hi };
                self.workers[k].deque.push_back(pushed);
                self.workers[k].held = Some(kept);
                self.tasks += 1;
                self.note(Event::Split { w: k, kept, pushed });
                self.schedule(k, t + self.setup.split);
            } else {
                let end = t + u64::from(p.size()) * self.setup.item;
                self.workers[k].working = Some(p);
                self.finish = self.finish.max(end);
                if self.setup.trace {
                    self.spans.push(Span {
                        worker: k,
                        start: t,
                        end,
                        steal: false,
                    });
                }
                self.note(Event::Start { w: k, piece: p });
                self.schedule(k, end);
            }
        } else if let Some(piece) = self.workers[k].deque.pop_back() {
            self.workers[k].held = Some(piece);
            self.note(Event::Pop { w: k, piece });
            self.schedule(k, t);
        } else if self.summed == self.setup.items {
            self.workers[k].finished = true;
        } else {
            self.steal(k, t);
        }
        self.most_busy = self.most_busy.max(self.busy());
    }

    fn steal(&mut self, k: usize, t: u64) {
        let n = self.workers.len();
        let victim = (1..n)
            .map(|d| (k + d) % n)
            .find(|&v| !self.workers[v].deque.is_empty());
        if let Some(v) = victim {
            let largest = self
                .workers
                .iter()
                .flat_map(|w| w.deque.iter().map(|p| p.size()))
                .max()
                .unwrap_or(0);
            let taken = if self.setup.oldest {
                self.workers[v].deque.pop_front()
            } else {
                self.workers[v].deque.pop_back()
            };
            let Some(piece) = taken else { return };
            if self.first_largest.is_none() {
                self.first_largest = Some(piece.size() == largest);
            }
            self.steals += 1;
            self.workers[k].held = Some(piece);
            let end = t + self.setup.steal;
            if self.setup.trace {
                self.spans.push(Span {
                    worker: k,
                    start: t,
                    end,
                    steal: true,
                });
            }
            self.note(Event::Steal {
                w: k,
                from: v,
                piece,
            });
            self.schedule(k, end);
        } else {
            self.misses += 1;
            self.note(Event::Miss { w: k });
            let wake = (0..n)
                .filter(|&u| u != k && self.has_work(u))
                .map(|u| self.workers[u].free_at)
                .min();
            match wake {
                Some(at) => self.schedule(k, at.max(t)),
                None => self.workers[k].finished = true,
            }
        }
    }

    /// Everything that happens at the next moment anything happens.
    pub fn step(&mut self) {
        self.log.clear();
        let Some(first) = self.next() else {
            self.ended = true;
            return;
        };
        let t = self.workers[first].free_at;
        let mut guard = 0;
        while let Some(k) = self.next() {
            if self.workers[k].free_at != t || guard > 10_000 {
                break;
            }
            self.decide(k);
            guard += 1;
        }
        if self.next().is_none() {
            self.ended = true;
        }
    }

    /// The pool run to the end.
    #[must_use]
    pub fn run(mut self) -> Self {
        let mut guard = 0_u64;
        while let Some(k) = self.next() {
            self.decide(k);
            guard += 1;
            if guard > 20_000_000 {
                break;
            }
        }
        self.ended = true;
        self
    }

    /// The pieces in worker `k`'s deque, top first.
    pub fn deque(&self, k: usize) -> Vec<Piece> {
        self.workers[k].deque.iter().copied().collect()
    }

    /// The work of the run: every item and every split.
    pub fn work(&self) -> u64 {
        u64::from(self.setup.items) * self.setup.item + self.tasks as u64 * self.setup.split
    }
}

// The pool stepped by hand.

/// The range of the first figure.
const DEQUE_ITEMS: u32 = 64;
/// Its leaf sizes.
const LEAVES: [u32; 4] = [4, 8, 16, 32];

fn deque_setup(workers: usize, leaf: u32) -> Setup {
    Setup {
        items: DEQUE_ITEMS,
        leaf,
        workers,
        oldest: true,
        uneven: false,
        split: 1,
        steal: 1,
        item: 1,
        trace: true,
    }
}

/// Up to four workers with deques, stepped one moment at a time.
#[derive(Clone, Debug)]
pub struct Deques {
    pool: Pool,
    workers: usize,
    leaf: usize,
    playing: bool,
    steps: usize,
}

impl Deques {
    /// `workers` (2 to 4) and `leaf` (4, 8, 16 or 32).
    pub fn new(spec: &FigureSpec) -> Self {
        let workers = stop(spec.number("workers", 4.0), 2, 4) as usize;
        let want = spec.whole("leaf", 8);
        let leaf = LEAVES
            .iter()
            .position(|&l| i64::from(l) == want)
            .unwrap_or(1);
        Self {
            pool: Pool::new(deque_setup(workers, LEAVES[leaf])),
            workers,
            leaf,
            playing: false,
            steps: 0,
        }
    }

    fn restart(&mut self) {
        self.pool = Pool::new(deque_setup(self.workers, LEAVES[self.leaf]));
        self.playing = false;
        self.steps = 0;
    }

    fn step(&mut self) {
        if !self.pool.ended {
            self.pool.step();
            self.steps += 1;
        }
        if self.pool.ended {
            self.playing = false;
        }
    }

    /// The step's events, one line for each worker that did something.
    fn lines(&self) -> Vec<String> {
        (0..self.workers)
            .filter_map(|k| {
                let mut said: Vec<String> = Vec::new();
                for e in self.pool.log.iter().filter(|e| e.worker() == k) {
                    let s = e.said();
                    if !said.contains(&s) {
                        said.push(s);
                    }
                }
                (!said.is_empty()).then(|| format!("W{k}: {}", said.join(", ")))
            })
            .collect()
    }
}

impl Figure for Deques {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = &self.pool;
        let status = if p.ended {
            format!("done at tick {}", p.finish)
        } else if self.steps == 0 {
            "tick 0, no step yet".to_owned()
        } else {
            format!("tick {}", p.now)
        };
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{status} · {} · {} of {} busy · {} of {} items summed",
                counted(p.steals, "steal", "steals"),
                p.busy(),
                self.workers,
                p.summed,
                DEQUE_ITEMS
            ),
        );
        let cw = 392.0 / self.workers as f64;
        let stolen: Vec<Piece> = p
            .log
            .iter()
            .filter_map(|e| match e {
                Event::Steal { piece, .. } => Some(*piece),
                _ => None,
            })
            .collect();
        let pushed: Vec<Piece> = p
            .log
            .iter()
            .filter_map(|e| match e {
                Event::Split { pushed, .. } => Some(*pushed),
                _ => None,
            })
            .collect();
        for k in 0..self.workers {
            let x = 4.0 + cw * k as f64;
            let w = cw - 8.0;
            let mid = x + w / 2.0;
            svg.text(
                (mid, 38.0),
                "lf-mid lf-small lf-bold",
                &format!("worker {k}"),
            );
            let wk = &p.workers[k];
            let (class, label) = if let Some(leaf) = wk.working {
                ("lf-c1", format!("sums {}", leaf.name()))
            } else if let Some(held) = wk.held {
                let class = if stolen.contains(&held) {
                    "lf-c2 lf-flash"
                } else {
                    "lf-c2"
                };
                (class, format!("has {}", held.name()))
            } else if wk.finished {
                ("lf-box", "done".to_owned())
            } else {
                ("lf-box", "idle".to_owned())
            };
            svg.rect((x, 46.0, w, 28.0), 4.0, class);
            svg.text((mid, 64.0), "lf-mid lf-small", &label);
            svg.text((mid, 92.0), "lf-mid lf-tiny lf-muted", "top, oldest");
            let cells = p.deque(k);
            for (i, piece) in cells.iter().enumerate() {
                let y = 98.0 + 27.0 * i as f64;
                let class = if pushed.contains(piece) {
                    "lf-box lf-flash"
                } else {
                    "lf-box"
                };
                svg.rect((x + 4.0, y, w - 8.0, 23.0), 3.0, class);
                svg.text(
                    (mid, y + 16.0),
                    "lf-mid lf-small",
                    &format!("{} ({})", piece.name(), piece.size()),
                );
            }
            let end = 98.0 + 27.0 * cells.len() as f64;
            if cells.is_empty() {
                svg.text((mid, 114.0), "lf-mid lf-small lf-muted", "empty");
            } else {
                svg.text(
                    (mid, end + 10.0),
                    "lf-mid lf-tiny lf-muted",
                    "bottom, newest",
                );
            }
        }
        svg.line((4.0, 238.0), (396.0, 238.0), "lf-rule");
        let lines = self.lines();
        if lines.is_empty() {
            svg.text(
                (8.0, 256.0),
                "lf-small lf-muted",
                "Press Step: each worker splits, sums, pops or steals.",
            );
        }
        for (i, line) in lines.iter().take(4).enumerate() {
            svg.text((8.0, 256.0 + 17.0 * i as f64), "lf-small", line);
        }
        let first = match p.first_largest {
            None => "no steal yet".to_owned(),
            Some(true) => "the first steal took the largest piece in any deque".to_owned(),
            Some(false) => "the first steal did not take the largest piece".to_owned(),
        };
        svg.text((8.0, 324.0), "lf-small lf-muted", &first);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let leaves: Vec<String> = LEAVES.iter().map(ToString::to_string).collect();
        let leaves: Vec<&str> = leaves.iter().map(String::as_str).collect();
        vec![
            button("step", "Step", !self.pool.ended),
            button(
                "play",
                if self.playing { "Pause" } else { "Play" },
                !self.pool.ended,
            ),
            button("reset", "Start again", true),
            pick("leaf", "Leaf size", &leaves, self.leaf),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("step") => {
                self.playing = false;
                self.step();
            }
            Some("play") => self.playing = !self.playing && !self.pool.ended,
            Some("reset") => self.restart(),
            _ => {}
        }
        if let Some(l) = action.picked("leaf") {
            self.leaf = l.min(LEAVES.len() - 1);
            self.restart();
        }
        if *action == Action::Tick && self.playing {
            self.step();
        }
    }

    fn readout(&self) -> String {
        let p = &self.pool;
        let pieces: usize = (0..self.workers).map(|k| p.deque(k).len()).sum();
        format!(
            "{} workers summing {} items in leaves of {}: at tick {}, {} busy, {} so far, {} pieces waiting in the deques and {} of {} items summed{}.",
            self.workers,
            DEQUE_ITEMS,
            LEAVES[self.leaf],
            p.now,
            p.busy(),
            counted(p.steals, "steal", "steals"),
            pieces,
            p.summed,
            DEQUE_ITEMS,
            if p.ended {
                format!(", finished at tick {}", p.finish)
            } else {
                String::new()
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let p = &self.pool;
        all_wanted(goal, |key, want| match key {
            "leaf" => is(want, f64::from(LEAVES[self.leaf])),
            "workers" => is(want, self.workers as f64),
            "allbusy" => flag(want, p.most_busy == self.workers),
            "steals" => is(want, p.steals as f64),
            "done" => flag(want, p.ended),
            "first_largest" => flag(want, p.first_largest == Some(true)),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.pool.ended).then_some(700)
    }
}

// Oldest against newest.

/// The range and leaf of the second figure.
const ORDER_ITEMS: u32 = 4096;
const ORDER_LEAF: u32 = 16;
/// The price of a steal in the lesson's question.
const ORDER_STEAL: u64 = 5;

fn order_setup(workers: usize, oldest: bool, uneven: bool, steal: u64) -> Setup {
    Setup {
        items: ORDER_ITEMS,
        leaf: ORDER_LEAF,
        workers,
        oldest,
        uneven,
        split: 1,
        steal,
        item: 1,
        trace: true,
    }
}

/// The same pool run to the end with thieves taking the oldest piece or
/// the newest.
#[derive(Clone, Debug)]
pub struct Order {
    workers: usize,
    oldest: bool,
    uneven: bool,
    steal: u64,
    runs: [Pool; 2],
}

impl Order {
    /// `policy` (`oldest`, `newest`), `load` (`halves`, `uneven`),
    /// `workers` (2 to 8) and `steal` (1 to 20).
    pub fn new(spec: &FigureSpec) -> Self {
        let workers = stop(spec.number("workers", 4.0), 2, 8) as usize;
        let oldest = spec.text("policy", "oldest") != "newest";
        let uneven = spec.text("load", "halves") == "uneven";
        let steal = u64::from(stop(spec.number("steal", ORDER_STEAL as f64), 1, 20));
        let runs = Self::both(workers, uneven, steal);
        Self {
            workers,
            oldest,
            uneven,
            steal,
            runs,
        }
    }

    fn both(workers: usize, uneven: bool, steal: u64) -> [Pool; 2] {
        [true, false].map(|oldest| Pool::new(order_setup(workers, oldest, uneven, steal)).run())
    }

    fn refresh(&mut self) {
        self.runs = Self::both(self.workers, self.uneven, self.steal);
    }

    fn mine(&self) -> &Pool {
        &self.runs[usize::from(!self.oldest)]
    }

    fn other(&self) -> &Pool {
        &self.runs[usize::from(self.oldest)]
    }
}

fn policy_name(oldest: bool) -> &'static str {
    if oldest { "oldest" } else { "newest" }
}

impl Figure for Order {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.mine();
        let scale = self.runs.iter().map(|r| r.finish).max().unwrap_or(1).max(1) as f64;
        let (left, right) = (40.0, 392.0);
        let x = |t: f64| left + (right - left) * t / scale;
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} load, {} workers, a steal costs {}",
                if self.uneven { "uneven" } else { "halves" },
                self.workers,
                self.steal
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-small lf-bold",
            &format!(
                "thief takes the {}: {}, done at {}",
                policy_name(self.oldest),
                counted(run.steals, "steal", "steals"),
                run.finish
            ),
        );
        let row = (200.0 / self.workers as f64).min(26.0);
        let top = 42.0;
        for k in 0..self.workers {
            let y = top + row * k as f64;
            svg.text((8.0, y + row / 2.0 + 4.0), "lf-small", &format!("W{k}"));
            svg.rect((left, y + 2.0, right - left, row - 4.0), 2.0, "lf-soft");
        }
        let mut count = vec![0usize; self.workers];
        for s in &run.spans {
            let y = top + row * s.worker as f64 + 3.0;
            let h = row - 6.0;
            let w = (x(s.end as f64) - x(s.start as f64)).max(1.0);
            let class = if s.steal {
                "lf-on"
            } else {
                count[s.worker] += 1;
                if count[s.worker].is_multiple_of(2) {
                    "lf-c1"
                } else {
                    "lf-c2"
                }
            };
            let (y, h) = if s.steal {
                (y + h / 4.0, h / 2.0)
            } else {
                (y, h)
            };
            svg.rect((x(s.start as f64), y, w, h), 1.0, class);
        }
        let bottom = top + row * self.workers as f64;
        let ideal = run.work() as f64 / self.workers as f64;
        svg.line(
            (x(ideal), top - 4.0),
            (x(ideal), bottom + 2.0),
            "lf-accent-line lf-dash",
        );
        svg.line((left, bottom + 6.0), (right, bottom + 6.0), "lf-rule");
        svg.text((left, bottom + 18.0), "lf-small lf-muted", "0");
        svg.text(
            (right, bottom + 18.0),
            "lf-end lf-small lf-muted",
            &format!("{} ticks", scale as u64),
        );
        for (i, oldest) in [true, false].into_iter().enumerate() {
            let r = &self.runs[i];
            let mark = if oldest == self.oldest {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text(
                (8.0, 272.0 + 18.0 * i as f64),
                mark,
                &format!(
                    "{} first: {}, {} tasks, done at {}",
                    policy_name(oldest),
                    counted(r.steals, "steal", "steals"),
                    r.tasks,
                    r.finish
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "policy",
                "A thief takes",
                &["the oldest", "the newest"],
                usize::from(!self.oldest),
            ),
            pick(
                "load",
                "Load",
                &["halves", "uneven"],
                usize::from(self.uneven),
            ),
            slider(
                "workers",
                "Workers",
                (2.0, 8.0, 1.0),
                self.workers as f64,
                self.workers.to_string(),
            ),
            slider(
                "steal",
                "Cost of a steal",
                (1.0, 20.0, 1.0),
                self.steal as f64,
                self.steal.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("policy") {
            self.oldest = p == 0;
        }
        let mut changed = false;
        if let Some(l) = action.picked("load") {
            self.uneven = l == 1;
            changed = true;
        }
        if let Some(v) = action.set("workers") {
            self.workers = stop(v, 2, 8) as usize;
            changed = true;
        }
        if let Some(v) = action.set("steal") {
            self.steal = u64::from(stop(v, 1, 20));
            changed = true;
        }
        if changed {
            self.refresh();
        }
    }

    fn readout(&self) -> String {
        let (o, n) = (&self.runs[0], &self.runs[1]);
        format!(
            "With the {} load on {} workers and steals costing {}, thieves that take the oldest piece make {} and finish at {}; thieves that take the newest make {} and finish at {}; the work shared evenly would take {}.",
            if self.uneven { "uneven" } else { "halved" },
            self.workers,
            self.steal,
            counted(o.steals, "steal", "steals"),
            o.finish,
            counted(n.steals, "steal", "steals"),
            n.finish,
            tidy(self.mine().work() as f64 / self.workers as f64, 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "load" => want == if self.uneven { "uneven" } else { "halves" },
            "workers" => is(want, self.workers as f64),
            "policy" => want == policy_name(self.oldest),
            "fewer" => flag(want, self.mine().steals < self.other().steals),
            "faster" => flag(want, self.mine().finish < self.other().finish),
            _ => false,
        })
    }
}

// Work, span and a greedy schedule.

/// A recursion of `depth` levels with `fan` children for each inner
/// task; each inner task splits for `node` before its children and
/// combines for `node` after; each leaf costs `leaf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub depth: u32,
    pub fan: u32,
    pub leaf: u64,
    pub node: u64,
}

/// At most this many leaves.
const MAX_LEAVES: u64 = 4096;

impl Shape {
    pub fn leaves(self) -> u64 {
        u64::from(self.fan).pow(self.depth)
    }

    pub fn inner(self) -> u64 {
        (0..self.depth).map(|i| u64::from(self.fan).pow(i)).sum()
    }

    /// T₁.
    pub fn work(self) -> u64 {
        self.inner() * 2 * self.node + self.leaves() * self.leaf
    }

    /// T∞.
    pub fn span(self) -> u64 {
        u64::from(self.depth) * 2 * self.node + self.leaf
    }

    /// The deepest the recursion may go with this fan-out.
    pub fn max_depth(fan: u32) -> u32 {
        (1..=12)
            .take_while(|&d| u64::from(fan).pow(d) <= MAX_LEAVES)
            .last()
            .unwrap_or(1)
    }

    /// The graph: each node's cost, its successors and how many
    /// predecessors it waits for.
    fn graph(self) -> (Vec<u64>, Vec<Vec<usize>>, Vec<u32>) {
        let mut cost = Vec::new();
        let mut succ: Vec<Vec<usize>> = Vec::new();
        fn build(
            s: Shape,
            level: u32,
            cost: &mut Vec<u64>,
            succ: &mut Vec<Vec<usize>>,
        ) -> (usize, usize) {
            let add = |c: u64, cost: &mut Vec<u64>, succ: &mut Vec<Vec<usize>>| {
                cost.push(c);
                succ.push(Vec::new());
                cost.len() - 1
            };
            if level == s.depth {
                let id = add(s.leaf, cost, succ);
                return (id, id);
            }
            let split = add(s.node, cost, succ);
            let join = add(s.node, cost, succ);
            for _ in 0..s.fan {
                let (entry, exit) = build(s, level + 1, cost, succ);
                succ[split].push(entry);
                succ[exit].push(join);
            }
            (split, join)
        }
        build(self, 0, &mut cost, &mut succ);
        let mut preds = vec![0u32; cost.len()];
        for list in &succ {
            for &t in list {
                preds[t] += 1;
            }
        }
        (cost, succ, preds)
    }

    /// The time of a greedy schedule on `p` workers: whenever a worker is
    /// free and a task is ready, it starts the newest ready task.
    pub fn greedy(self, p: u32) -> u64 {
        let (cost, succ, mut preds) = self.graph();
        let mut ready: Vec<usize> = (0..cost.len()).filter(|&i| preds[i] == 0).collect();
        let mut running: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
        let mut now = 0;
        let mut free = p.max(1) as usize;
        loop {
            while free > 0 {
                let Some(task) = ready.pop() else { break };
                running.push(Reverse((now + cost[task], task)));
                free -= 1;
            }
            let Some(Reverse((end, task))) = running.pop() else {
                break;
            };
            now = end;
            free += 1;
            for &t in &succ[task] {
                preds[t] -= 1;
                if preds[t] == 0 {
                    ready.push(t);
                }
            }
        }
        now
    }

    /// The fewest workers P from which doubling gains under 5 percent.
    pub fn knee(self) -> u32 {
        (1..=32)
            .find(|&p| (self.greedy(p) as f64) < 1.05 * self.greedy(2 * p) as f64)
            .unwrap_or(32)
    }
}

/// A recursion you shape, with its work, span and schedule.
#[derive(Clone, Debug)]
pub struct Dag {
    shape: Shape,
    workers: u32,
    /// The greedy time at 1, 2, 4, …, 64 workers.
    curve: Vec<u64>,
    time: u64,
    knee: u32,
}

impl Dag {
    /// `depth` (1 to 12), `fan` (1 to 4), `leaf` (1 to 50) and `workers`
    /// (1 to 64).
    pub fn new(spec: &FigureSpec) -> Self {
        let fan = stop(spec.number("fan", 2.0), 1, 4);
        let depth = stop(spec.number("depth", 5.0), 1, Shape::max_depth(fan));
        let mut d = Self {
            shape: Shape {
                depth,
                fan,
                leaf: u64::from(stop(spec.number("leaf", 20.0), 1, 50)),
                node: 1,
            },
            workers: stop(spec.number("workers", 4.0), 1, 64),
            curve: Vec::new(),
            time: 0,
            knee: 1,
        };
        d.refresh();
        d
    }

    fn refresh(&mut self) {
        self.shape.depth = self.shape.depth.min(Shape::max_depth(self.shape.fan));
        self.curve = (0..=6).map(|i| self.shape.greedy(1 << i)).collect();
        self.time = self.shape.greedy(self.workers);
        self.knee = self.shape.knee();
    }

    fn parallelism(&self) -> f64 {
        self.shape.work() as f64 / self.shape.span() as f64
    }
}

impl Figure for Dag {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = self.shape;
        let (w1, span) = (s.work(), s.span());
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "depth {}, fan-out {}, leaves cost {}; splits and combines cost 1",
                s.depth, s.fan, s.leaf
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-small lf-bold",
            &format!(
                "T₁ = {}, T∞ = {}, parallelism {}",
                whole(w1),
                span,
                tidy(self.parallelism(), 1)
            ),
        );
        let rows = s.depth + 1;
        let rh = (92.0 / f64::from(rows)).min(14.0);
        for level in 0..rows {
            let y = 44.0 + rh * f64::from(level) + rh / 2.0;
            let count = u64::from(s.fan).pow(level);
            let shown = count.min(40);
            for i in 0..shown {
                let x = 20.0 + 300.0 * (i as f64 + 0.5) / shown as f64;
                svg.circle((x, y), (rh / 3.0).min(3.0), "lf-dot");
            }
            if count > shown {
                svg.text((332.0, y + 4.0), "lf-small lf-muted", "…");
            }
            svg.text((396.0, y + 4.0), "lf-end lf-small lf-muted", &whole(count));
        }
        // The chart.
        let (left, right, top, bottom) = (52.0, 388.0, 150.0, 268.0);
        let lo = (w1 as f64 / 64.0)
            .max(span as f64)
            .min(*self.curve.last().unwrap_or(&1) as f64);
        let (ly0, ly1) = ((lo * 0.8).max(1.0).log10(), (w1 as f64 * 1.25).log10());
        let px = |p: f64| left + (right - left) * p.log2() / 6.0;
        let py = |t: f64| bottom - (bottom - top) * (t.max(1.0).log10() - ly0) / (ly1 - ly0);
        svg.line((left, bottom), (right, bottom), "lf-rule");
        svg.line((left, top), (left, bottom), "lf-rule");
        let path = |f: &dyn Fn(f64) -> f64| {
            (0..=6)
                .map(|i| {
                    let p = f64::from(1u32 << i);
                    format!(
                        "{}{:.1} {:.1}",
                        if i == 0 { "M" } else { "L" },
                        px(p),
                        py(f(p))
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let w = w1 as f64;
        let sp = span as f64;
        svg.path(&path(&|p| (w / p).max(sp)), "lf-none lf-line lf-dash");
        svg.path(&path(&|p| w / p + sp), "lf-none lf-line lf-thin");
        let curve = self.curve.clone();
        svg.path(
            &path(&move |p| curve[p.log2().round() as usize] as f64),
            "lf-none lf-accent-line",
        );
        svg.circle(
            (px(f64::from(self.workers)), py(self.time as f64)),
            4.5,
            "lf-on",
        );
        for i in 0..=6 {
            let p = 1u32 << i;
            svg.text(
                (px(f64::from(p)), bottom + 14.0),
                "lf-mid lf-small lf-muted",
                &p.to_string(),
            );
        }
        svg.text(
            (left - 4.0, py(w) + 4.0),
            "lf-end lf-small lf-muted",
            &whole(w1),
        );
        svg.text(
            (left - 4.0, py(sp) + 4.0),
            "lf-end lf-small lf-muted",
            &span.to_string(),
        );
        svg.text(
            (right, top - 4.0),
            "lf-end lf-small lf-muted",
            "time against workers P",
        );
        let next = self.shape.greedy(self.workers * 2);
        svg.text(
            (8.0, 302.0),
            "lf-small",
            &format!(
                "P = {}: simulated {}, bound T₁/P + T∞ = {}",
                self.workers,
                whole(self.time),
                tidy(w / f64::from(self.workers) + sp, 1)
            ),
        );
        svg.text(
            (8.0, 320.0),
            "lf-small",
            &format!(
                "doubling to {} gains {}%",
                self.workers * 2,
                tidy(100.0 * (self.time as f64 / next as f64 - 1.0), 1)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "depth",
                "Depth",
                (1.0, 12.0, 1.0),
                f64::from(self.shape.depth),
                self.shape.depth.to_string(),
            ),
            slider(
                "fan",
                "Fan-out",
                (1.0, 4.0, 1.0),
                f64::from(self.shape.fan),
                self.shape.fan.to_string(),
            ),
            slider(
                "leaf",
                "Leaf cost",
                (1.0, 50.0, 1.0),
                self.shape.leaf as f64,
                self.shape.leaf.to_string(),
            ),
            slider(
                "workers",
                "Workers P",
                (1.0, 64.0, 1.0),
                f64::from(self.workers),
                self.workers.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("depth") {
            self.shape.depth = stop(v, 1, 12);
            changed = true;
        }
        if let Some(v) = action.set("fan") {
            self.shape.fan = stop(v, 1, 4);
            changed = true;
        }
        if let Some(v) = action.set("leaf") {
            self.shape.leaf = u64::from(stop(v, 1, 50));
            changed = true;
        }
        if let Some(v) = action.set("workers") {
            self.workers = stop(v, 1, 64);
            changed = true;
        }
        if changed {
            self.refresh();
        }
    }

    fn readout(&self) -> String {
        format!(
            "A recursion of depth {} and fan-out {} with leaves of {} has work T₁ = {} and span T∞ = {}, a parallelism of {}; on {} workers the greedy schedule takes {} against the bound {}, and from {} workers on, doubling gains under 5%.",
            self.shape.depth,
            self.shape.fan,
            self.shape.leaf,
            whole(self.shape.work()),
            self.shape.span(),
            tidy(self.parallelism(), 1),
            self.workers,
            whole(self.time),
            tidy(
                self.shape.work() as f64 / f64::from(self.workers) + self.shape.span() as f64,
                1
            ),
            self.knee,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "depth" => is(want, f64::from(self.shape.depth)),
            "fan" => is(want, f64::from(self.shape.fan)),
            "leaf" => is(want, self.shape.leaf as f64),
            "workers" => is(want, f64::from(self.workers)),
            "knee" => flag(want, self.workers == self.knee),
            "par_below" => below(want, self.parallelism()),
            _ => false,
        })
    }
}

// The base case.

/// The items of the last figure, and the largest cutoff as a power of 2.
const CUT_ITEMS: u32 = 1 << 14;
const CUT_MAX_LOG: u32 = 14;

/// A recursion's time on P workers against its cutoff.
#[derive(Clone, Debug)]
pub struct Cutoff {
    workers: usize,
    task: u64,
    steal: u64,
    /// The cutoff is 2 to this.
    log: u32,
    /// The time at every cutoff 1, 2, 4, … 16 384, and the tasks.
    finishes: Vec<u64>,
    made: Vec<usize>,
}

impl Cutoff {
    /// `workers` (1 to 16), `task` (1 to 100 ns), `steal` (10 to 1 000
    /// ns) and `cutoff` (a power of 2 up to 16 384).
    pub fn new(spec: &FigureSpec) -> Self {
        let cutoff = spec.number("cutoff", 1.0).max(1.0);
        let mut c = Self {
            workers: stop(spec.number("workers", 8.0), 1, 16) as usize,
            task: u64::from(stop(spec.number("task", 20.0), 1, 100)),
            steal: u64::from(stop(spec.number("steal", 200.0) / 10.0, 1, 100)) * 10,
            log: stop(cutoff.log2(), 0, CUT_MAX_LOG),
            finishes: Vec::new(),
            made: Vec::new(),
        };
        c.refresh();
        c
    }

    fn setup(&self, log: u32) -> Setup {
        Setup {
            items: CUT_ITEMS,
            leaf: 1 << log,
            workers: self.workers,
            oldest: true,
            uneven: true,
            split: self.task,
            steal: self.steal,
            item: 1,
            trace: false,
        }
    }

    fn refresh(&mut self) {
        let runs: Vec<Pool> = (0..=CUT_MAX_LOG)
            .map(|b| Pool::new(self.setup(b)).run())
            .collect();
        self.finishes = runs.iter().map(|r| r.finish).collect();
        self.made = runs.iter().map(|r| r.tasks).collect();
    }

    /// The best cutoff and its time.
    pub fn best(&self) -> (u32, u64) {
        let (b, t) = self
            .finishes
            .iter()
            .enumerate()
            .min_by_key(|(_, t)| **t)
            .map_or((0, 0), |(b, t)| (b, *t));
        (1 << b, t)
    }

    fn time(&self) -> u64 {
        self.finishes[self.log as usize]
    }

    fn near(&self) -> bool {
        self.time() as f64 <= 1.05 * self.best().1 as f64
    }
}

impl Figure for Cutoff {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (best_at, best) = self.best();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "16 384 items of 1 ns, a task costs {} ns, a steal {} ns, {} workers",
                self.task, self.steal, self.workers
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-small lf-bold",
            &format!(
                "cutoff {}: {} ns; the best, cutoff {}: {} ns",
                whole(1 << self.log),
                whole(self.time()),
                whole(u64::from(best_at)),
                whole(best)
            ),
        );
        let ideal = f64::from(CUT_ITEMS) / self.workers as f64;
        let most = self.finishes.iter().copied().max().unwrap_or(1) as f64;
        let (ly0, ly1) = ((ideal * 0.7).log10(), (most * 1.3).log10());
        let (left, right, top, bottom) = (56.0, 388.0, 50.0, 240.0);
        let px = |b: f64| left + (right - left) * b / f64::from(CUT_MAX_LOG);
        let py = |t: f64| bottom - (bottom - top) * (t.max(1.0).log10() - ly0) / (ly1 - ly0);
        svg.line((left, bottom), (right, bottom), "lf-rule");
        svg.line((left, top), (left, bottom), "lf-rule");
        svg.line(
            (left, py(ideal)),
            (right, py(ideal)),
            "lf-accent-line lf-dash",
        );
        svg.text(
            (right, py(ideal) - 5.0),
            "lf-end lf-small lf-muted",
            "items ÷ workers",
        );
        let d = self
            .finishes
            .iter()
            .enumerate()
            .map(|(b, &t)| {
                format!(
                    "{}{:.1} {:.1}",
                    if b == 0 { "M" } else { "L" },
                    px(b as f64),
                    py(t as f64)
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        svg.path(&d, "lf-none lf-line");
        for (b, &t) in self.finishes.iter().enumerate() {
            let class = if (t as f64) <= 1.05 * best as f64 {
                "lf-fill-good"
            } else {
                "lf-dot"
            };
            svg.circle((px(b as f64), py(t as f64)), 3.0, class);
        }
        svg.circle(
            (px(f64::from(self.log)), py(self.time() as f64)),
            6.0,
            "lf-none lf-accent-line",
        );
        for b in [0u32, 4, 8, 12, 14] {
            // The last label ends at its point, inside the figure.
            let (x, class) = if b == 14 {
                (px(f64::from(b)) + 4.0, "lf-end lf-small lf-muted")
            } else {
                (px(f64::from(b)), "lf-mid lf-small lf-muted")
            };
            svg.text((x, bottom + 14.0), class, &whole(1 << b));
        }
        svg.text(
            (right, bottom + 30.0),
            "lf-end lf-small lf-muted",
            "cutoff, items in a leaf",
        );
        svg.text(
            (left - 4.0, py(most) + 4.0),
            "lf-end lf-small lf-muted",
            &whole(most as u64),
        );
        svg.text(
            (8.0, 292.0),
            "lf-small",
            &format!(
                "{} made, {} ns of splitting; green: within 5% of the best",
                counted(self.made[self.log as usize], "task", "tasks"),
                whole(self.made[self.log as usize] as u64 * self.task)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cutoff",
                "Cutoff (log₂)",
                (0.0, f64::from(CUT_MAX_LOG), 1.0),
                f64::from(self.log),
                whole(1 << self.log),
            ),
            slider(
                "task",
                "Cost of a task, ns",
                (1.0, 100.0, 1.0),
                self.task as f64,
                self.task.to_string(),
            ),
            slider(
                "steal",
                "Cost of a steal, ns",
                (10.0, 1000.0, 10.0),
                self.steal as f64,
                self.steal.to_string(),
            ),
            slider(
                "workers",
                "Workers",
                (1.0, 16.0, 1.0),
                self.workers as f64,
                self.workers.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("cutoff") {
            self.log = stop(v, 0, CUT_MAX_LOG);
        }
        let mut changed = false;
        if let Some(v) = action.set("task") {
            self.task = u64::from(stop(v, 1, 100));
            changed = true;
        }
        if let Some(v) = action.set("steal") {
            self.steal = u64::from(stop(v / 10.0, 1, 100)) * 10;
            changed = true;
        }
        if let Some(v) = action.set("workers") {
            self.workers = stop(v, 1, 16) as usize;
            changed = true;
        }
        if changed {
            self.refresh();
        }
    }

    fn readout(&self) -> String {
        let (best_at, best) = self.best();
        format!(
            "With a cutoff of {} the recursion makes {} and takes {} ns on {} workers; the best cutoff here is {}, at {} ns, and the items shared evenly with no overhead would take {} ns.",
            whole(1 << self.log),
            counted(self.made[self.log as usize], "task", "tasks"),
            whole(self.time()),
            self.workers,
            whole(u64::from(best_at)),
            whole(best),
            tidy(f64::from(CUT_ITEMS) / self.workers as f64, 0),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "workers" => is(want, self.workers as f64),
            "task" => is(want, self.task as f64),
            "steal" => is(want, self.steal as f64),
            "cutoff" => is(want, f64::from(1u32 << self.log)),
            "near" => flag(want, self.near()),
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
        let lesson = stealing();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert!((9..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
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
        let answer = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .map(|q| q.answer.clone())
        };
        let num = |key: &str| match answer(key) {
            Some(Answer::Number { value, .. }) => value,
            other => panic!("{key}: {other:?}"),
        };
        assert_eq!(num(".queue"), 10.0);
        assert_eq!(num(".steals"), 4.0);
        assert_eq!(num(".pieces"), 16.0);
        assert!((num(".bound") - 2855.75).abs() < 1e-9);
        assert_eq!(num(".tasks"), 255.0);
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_quoted_runs_say_what_the_text_says() {
        assert_eq!(
            THREAD_RUN
                .lines()
                .filter(|l| l.contains("255 threads spawned"))
                .count(),
            2
        );
        assert!(THREAD_RUN.lines().all(|l| l.ends_with("sum 549755289600")));
        assert_eq!(
            TASK_RUN
                .lines()
                .filter(|l| l.contains("1048575 tasks"))
                .count(),
            2
        );
        assert_eq!(
            TASK_RUN
                .lines()
                .filter(|l| l.contains("    255 tasks"))
                .count(),
            2
        );
        assert!(TASK_RUN.lines().all(|l| l.ends_with("sum 549755289600")));
        // The sum of 0 to 2²⁰ − 1.
        let n: u64 = 1 << 20;
        assert_eq!(n * (n - 1) / 2, 549_755_289_600);
        // The tasks both programs counted are the splits of the model.
        assert_eq!(tasks(1 << 20, 4096), 255);
        assert_eq!(tasks(1 << 20, 64), 16_383);
        assert_eq!(tasks(1 << 20, 1), 1_048_575);
        assert_eq!(tasks(1 << 20, 65_536), 15);
        const { assert!(1_048_575 > THREADS_MAX && THREADS_MAX > USER_PROCS) };
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(queue_cores(QUEUE_OP, QUEUE_TASK), 10.0);
        assert_eq!(queue_cores(QUEUE_OP, 500.0), 5.0);
        assert_eq!(pieces(1_000_000, 8, 1), 16);
        assert_eq!(pieces(1_000_000, 8, 100_000), 8);
        let big = Shape {
            depth: 10,
            fan: 2,
            leaf: 20,
            node: 1,
        };
        assert_eq!(big.leaves(), 1024);
        assert_eq!(big.inner(), 1023);
        assert_eq!(big.work(), 22_526);
        assert_eq!(big.span(), 40);
        let sim = big.greedy(8);
        assert!(sim as f64 <= 2855.75 && sim >= 22_526 / 8, "{sim}");
        // Two leaves of 50 after one split: parallelism under 2.
        let two = Shape {
            depth: 1,
            fan: 2,
            leaf: 50,
            node: 1,
        };
        assert_eq!((two.work(), two.span()), (102, 52));
        assert!(two.work() as f64 / two.span() as f64 > 1.96 - 0.01);
        let small = Shape {
            depth: 5,
            fan: 2,
            leaf: 20,
            node: 1,
        };
        assert_eq!(small.work(), 702);
        assert_eq!(small.span(), 30);
        assert_eq!(small.knee(), 32);
        assert!(small.greedy(16) > small.greedy(32));
        assert_eq!(small.greedy(32), small.greedy(64));
    }

    #[test]
    fn the_pool_follows_the_hand_trace() {
        let mut p = Pool::new(deque_setup(3, 8));
        p.step();
        assert_eq!(p.now, 0);
        assert_eq!(p.steals, 1);
        assert_eq!(p.deque(0), vec![]);
        p.step();
        assert_eq!(p.now, 1);
        assert_eq!(p.steals, 2);
        assert_eq!(p.deque(1), vec![Piece { lo: 48, hi: 64 }]);
        assert_eq!(p.first_largest, Some(true));
        let p = p.run();
        assert_eq!(p.steals, 4);
        assert_eq!(p.finish, 29);
        assert_eq!(p.summed, 64);
        assert_eq!(p.tasks, 7);
        // Every split is one task: 8 leaves, 7 splits.
        let two = Pool::new(deque_setup(2, 8)).run();
        assert_eq!(two.steals, 1);
        assert_eq!(two.finish, 36);
    }

    #[test]
    fn the_pool_balances_and_ends() {
        for workers in 1..=8 {
            for uneven in [false, true] {
                for oldest in [true, false] {
                    let p = Pool::new(order_setup(workers, oldest, uneven, 5)).run();
                    assert_eq!(p.summed, ORDER_ITEMS);
                    assert!(p.finish as f64 >= p.work() as f64 / workers as f64 - 1e-9);
                }
            }
        }
        let leaves32 = Pool::new(deque_setup(4, 32)).run();
        assert_eq!(leaves32.most_busy, 2);
        let leaves16 = Pool::new(deque_setup(4, 16)).run();
        assert_eq!(leaves16.most_busy, 4);
        let leaves8 = Pool::new(deque_setup(4, 8)).run();
        assert_eq!(leaves8.most_busy, 4);
    }

    #[test]
    fn oldest_first_steals_less() {
        for workers in 2..=8 {
            for steal in [1, 5, 10, 20] {
                for uneven in [false, true] {
                    let o = Pool::new(order_setup(workers, true, uneven, steal)).run();
                    let n = Pool::new(order_setup(workers, false, uneven, steal)).run();
                    let what = format!("{workers} {steal} {uneven}: {} {}", o.steals, n.steals);
                    assert!(o.steals <= n.steals && o.finish <= n.finish, "{what}");
                    if uneven {
                        assert!(o.steals < n.steals, "{what}");
                    }
                }
            }
        }
        let grow: Vec<(usize, usize)> = [1024, 4096, 16_384]
            .iter()
            .map(|&items| {
                let run = |oldest| {
                    Pool::new(Setup {
                        items,
                        ..order_setup(4, oldest, false, ORDER_STEAL)
                    })
                    .run()
                    .steals
                };
                (run(true), run(false))
            })
            .collect();
        assert_eq!(grow, vec![(11, 14), (11, 31), (11, 47)]);
    }

    #[test]
    fn the_deques_goal_is_reached_by_stepping() {
        let mut d = Deques::new(&fig("steal-deques"));
        let goal = "leaf=16&allbusy=1";
        assert!(!d.reached(goal));
        d.act(&choose("leaf", 3));
        while !d.pool.ended {
            d.act(&press("step"));
        }
        assert!(!d.reached(goal), "leaves of 32 keep two busy");
        d.act(&choose("leaf", 2));
        d.act(&press("step"));
        assert!(!d.reached(goal));
        let shown = d.draw();
        assert!(shown.contains("W0: pushed 32–63, kept 0–31"), "{shown}");
        assert!(shown.contains("W1: stole 32–63 from W0"), "{shown}");
        assert!(shown.contains("the first steal took the largest piece"));
        d.act(&press("step"));
        assert!(d.reached(goal));
        assert!(d.reached("first_largest=1"));
        assert!(d.readout().contains("4 busy"));
        // Play runs it to the end and stops.
        d.act(&press("play"));
        assert!(d.ticking().is_some());
        for _ in 0..100 {
            d.act(&Action::Tick);
        }
        assert!(d.pool.ended && d.ticking().is_none());
        assert!(d.reached("done=1"));
        let three = Deques::new(&fig("steal-deques").set("workers", "3"));
        let mut three = three;
        while !three.pool.ended {
            three.act(&press("step"));
        }
        assert!(three.reached("steals=4"));
    }

    #[test]
    fn the_order_goal() {
        let mut o = Order::new(&fig("steal-order").set("policy", "newest"));
        let goal = "load=uneven&workers=8&fewer=1";
        assert!(!o.reached(goal));
        o.act(&choose("load", 1));
        o.act(&set("workers", 8.0));
        assert!(!o.reached(goal), "newest is not the one");
        o.act(&choose("policy", 0));
        assert!(o.reached(goal));
        assert!(o.reached("faster=1"));
        let shown = o.draw();
        assert!(shown.contains("oldest first:") && shown.contains("newest first:"));
        assert!(o.readout().contains("8 workers"));
    }

    #[test]
    fn the_dag_goal() {
        let mut d = Dag::new(&fig("steal-dag"));
        let goal = "depth=5&fan=2&leaf=20&knee=1";
        assert!(!d.reached(goal));
        d.act(&set("workers", 32.0));
        assert!(d.reached(goal));
        assert!(d.draw().contains("T₁ = 702, T∞ = 30"));
        d.act(&set("fan", 1.0));
        assert!(d.reached("par_below=2"));
        d.act(&set("fan", 4.0));
        d.act(&set("depth", 12.0));
        assert_eq!(d.shape.depth, 6, "4⁶ = 4 096 leaves at most");
        assert!(d.readout().contains("fan-out 4"));
        for p in [1u32, 2, 3, 8, 64] {
            let s = d.shape;
            let t = s.greedy(p) as f64;
            let (w, sp) = (s.work() as f64, s.span() as f64);
            assert!(t >= (w / f64::from(p)).max(sp) - 1e-9);
            assert!(t <= w / f64::from(p) + sp + 1e-9);
        }
        assert_eq!(d.shape.greedy(1), d.shape.work());
    }

    #[test]
    fn the_cutoff_goal() {
        let mut c = Cutoff::new(&fig("steal-cutoff"));
        let goal = "workers=8&task=20&steal=200&near=1";
        assert!(!c.reached(goal));
        let (best_at, best) = c.best();
        assert!(best_at > 1 && best_at < CUT_ITEMS, "{best_at}");
        assert!(c.finishes[0] > 10 * best);
        c.act(&set("cutoff", f64::from(best_at).log2()));
        assert!(c.reached(goal));
        assert!(c.draw().contains("green: within 5% of the best"));
        assert_eq!(c.made[0], (CUT_ITEMS - 1) as usize);
        assert_eq!(c.made[CUT_MAX_LOG as usize], 0);
        assert_eq!(c.finishes[CUT_MAX_LOG as usize], u64::from(CUT_ITEMS));
        // The model's numbers the text gives.
        assert_eq!((best_at, best), (1024, 3912));
        assert_eq!(c.made[10] + 1, 26);
        let dear = Cutoff::new(&fig("steal-cutoff").set("steal", "1000")).best();
        assert_eq!(dear.0, 4096);
        let alone = Cutoff::new(&fig("steal-cutoff").set("workers", "1")).best();
        assert_eq!(alone, (16_384, 16_384));
    }
}
