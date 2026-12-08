//! The false sharing lesson: what a cache line shared between cores costs,
//! and the other ways in which more threads give less than was paid for.
//!
//! Its figures: one cache line followed through the MESI states of a few
//! cores, per-thread counters laid out on cache lines, the time of a
//! parallel job against its grain size, and the speed-up of threads on a
//! machine of cores and hardware threads.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![sharing()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "share-mesi" => Box::new(Mesi::new(spec)),
        "share-line" => Box::new(Counters::new(spec)),
        "share-grain" => Box::new(Grain::new(spec)),
        "share-threads" => Box::new(Threads::new(spec)),
        _ => return None,
    })
}

fn sharing() -> Lesson {
    Lesson::new(
        "performance",
        "sharing",
        "False sharing and other parallel surprises",
        24,
    )
    .summary("Follow a cache line from core to core, count what a layout of per-thread data costs and repair it, and recognise the other reasons more threads give less: locks, too many threads, tiny tasks, hardware threads, a falling clock and a full memory bus.")
    .text(
        r#"
"Many at once" in the first course gave false sharing one paragraph: a core that wants to write must own the whole cache line, and every other core's copy is thrown out first. Its lab let you time the effect. This lesson opens the mechanism, so that you can count what a layout will cost before you run it. Then it goes through the other ways in which more threads give you less than you paid for. Each has a **signature**, an observation that gives it away.

Every core has its own L1 and L2 caches, so one line of memory can be in several caches at once. The caches keep the copies consistent with a small protocol. A cache marks its copy of a line with one of four **states**:

- **Modified**: the only copy, and it has been written. Memory still holds the old value.
- **Exclusive**: the only copy, and it matches memory.
- **Shared**: other caches may hold the line as well. All the copies are the same.
- **Invalid**: no usable copy.

The protocol is called **MESI** after them. Two rules carry it:

1. A core may **read** a copy in any state but Invalid.
2. A core may **write** only when no other cache has a copy: its own must be Modified or Exclusive.

A core that lacks what it needs asks the other cores:

- A read of an Invalid line fetches a copy. If another core holds the line Modified, that core must supply it, because memory is out of date.
- A write to a Shared copy first sends an **invalidation** to the other holders.
- A write to an Invalid line does both in one request, a **read for ownership**: fetch the line, and make every other copy Invalid.

Exclusive exists for the commonest case, data that only one thread uses. Its core reads the line, gets it Exclusive because no other cache has it, and can write later without telling anyone.

> Real processors add a state or two to save traffic (AMD has an Owned state, Intel a Forward state), and many answer a read from the shared L3 cache where they can. The two rules hold in all of them.
"#,
    )
    .figure(
        fig("share-mesi"),
        "One cache line and three cores. No cache holds the line yet. Before each press, say what every state will become. Press read on core 0, read on core 1, then write on core 2. The number in a box is the value that copy holds, and every write adds 1.",
    )
    .goal(
        "twoshared",
        "Core 0 has written the line, so its copy is Modified and the other two are Invalid. Bring the line to Shared on core 1 and on core 2, and to Invalid on core 0.",
        fig("share-mesi").set("start", "modified"),
        "state0=i&state1=s&state2=s",
        "Two presses: write on core 1, then read on core 2 (or the two cores the other way round).

In the protocol a copy becomes Invalid only when another core writes (a real cache also loses a line by evicting it, which the figure leaves out). So one of the two must write first: a read for ownership, which moves the line out of core 0 and leaves core 0 Invalid. Then the other reads. The writer holds the line Modified, so it supplies the data, memory is brought up to date, and both copies end Shared.

Reads alone cannot do it. If core 1 and core 2 only read, core 0 drops from Modified to Shared and stays there: a read never takes a copy away from anyone. That is why data that is only read can be used by any number of threads at no cost.",
    )
    .hint("Only one kind of press ever makes another core's copy Invalid.")
    .text(
        r#"
Now let two cores write the same line in turn. Each write finds its copy Invalid, so each one is a read for ownership: the line travels over from the other core, and the other core's copy dies. The next write, on the other core, fetches it straight back. People say the line **ping-pongs**.

The cost is in that journey. A write to a line the core already owns takes a nanosecond or so, and about 5 ns for an atomic add. A write that must first fetch the line from another core costs about as much as a cache miss that the other core has to answer: **tens of nanoseconds**. Take about 50 ns between two cores of one chip, and more between two sockets. These are typical figures, not your machine's.

The caches work in whole lines. They do not know which bytes of a line a core wants. So two situations look the same to the hardware and different to you:

- **True sharing**: the threads write the same variable, one counter or one lock. The program really shares it. "Atomics and memory ordering" in the Rust course priced this case, and the cure is to share less often.
- **False sharing**: the threads write *different* variables that happen to lie in one line. The program shares nothing and its results are right. Only the layout is at fault, so the cure is a change of layout.

In Rust the classic form is a counter for each thread, side by side:

```rust
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread;

fn count_even(data: &[u32], threads: usize) -> u64 {
    let counts: Vec<AtomicU64> = (0..threads).map(|_| AtomicU64::new(0)).collect();
    let chunk = data.len().div_ceil(threads).max(1);
    thread::scope(|s| {
        for (part, count) in data.chunks(chunk).zip(&counts) {
            s.spawn(move || {
                for x in part {
                    if x % 2 == 0 {
                        count.fetch_add(1, Relaxed);
                    }
                }
            });
        }
    });
    counts.iter().map(|c| c.load(Relaxed)).sum()
}
```

It reads like the right design: no lock, and no counter that two threads touch. But an `AtomicU64` is 8 bytes, so eight of these counters fit in one 64-byte line, and every `fetch_add` needs the whole line.
"#,
    )
    .goal(
        "ping4",
        "Core 0 holds the line Modified. Make the line move from one cache to another four times, in four presses.",
        fig("share-mesi").set("start", "modified"),
        "transfers=4&presses_max=4",
        "Each press must come from a core whose copy is Invalid: only then does the line have to travel. The simplest way is two cores writing in turn: write on core 1, on core 0, on core 1, on core 0. Every one of them is a read for ownership that finds the line Modified in the other cache.

Presses that move nothing: a read by a core that already holds the line, a write by the owner, and a write to a Shared copy, which sends invalidations but needs no data. Two reads would have cost you the goal as well. Each brings the line in once, but after them every copy is Shared, and the next press moves nothing, whoever makes it.

This is the cost model of the lesson. A line that one core writes alone stays where it is, however often it is written. A line that two cores write moves at nearly every change of writer.",
    )
    .hint("A press moves the line only when the core that makes it has no valid copy. Start again if a press moved nothing.")
    .about(
        "lost",
        "Two threads each add 20 000 000 times to a counter of their own, and the two counters share a line. Suppose one add in five finds the line in the other core's cache, and such a transfer costs 50 ns. How many seconds of processor time do the transfers cost, both threads together?",
        0.4,
        0.005,
        "s",
        "40 000 000 adds, a fifth of them with a transfer: 8 000 000 × 50 ns = 0.4 s.

The useful work is 40 000 000 adds at about 5 ns: 0.2 s. So the run costs 0.6 s where 0.2 s would do, three times as much, and the totals are right, so no test notices. Three is about what the adjacent counters cost on your server in the first course's lab.

One add in five, not every add: a core that has the line gets a few adds done before the other core's request takes it away.",
    )
    .hint("How many adds are there in all, and how many of them pay 50 ns?")
    .text(
        r#"
Which variables share a line is arithmetic. With 64-byte lines, the byte at address a is in line a ÷ 64, rounded down. Counters of 8 bytes at offsets 0, 8, 16 and 24 of an array that starts on a line boundary are all in line 0.

To give each counter a line of its own, raise its alignment. The Rust course's lesson on what a value looks like in bytes gave the rule: a type's size is rounded up to a multiple of its alignment. So `#[repr(align(64))]` does two things at once. Every value starts at a multiple of 64, and takes 64 bytes:

```rust
use std::sync::atomic::AtomicU64;

#[repr(align(64))]
struct Padded(AtomicU64);

fn main() {
    let counters = [Padded(AtomicU64::new(0)), Padded(AtomicU64::new(0))];
    assert_eq!(size_of::<Padded>(), 64);
    assert_eq!(align_of::<Padded>(), 64);
    println!("{:p} {:p}", &counters[0].0, &counters[1].0);
}
```

It prints two addresses, different on every run, such as `0xfffff78e9900 0xfffff78e9940`: 0x40 = 64 bytes apart, and each a multiple of 64. The 56 bytes after each counter are **padding**: memory spent so that nothing else can live in that line.

Is 64 the right number? On x86 and on your ARM server a line is 64 bytes. On Apple silicon it is 128 (`sysctl hw.cachelinesize` on your Mac), so two counters 64 bytes apart still share a line there. And Intel's cores have a prefetcher that fetches lines in neighbouring pairs, which can drag the line next door along.

For these two reasons `CachePadded<T>` from the `crossbeam-utils` crate, the wrapper most Rust code uses for this, aligns to 128 bytes on both x86-64 and AArch64. Its documentation calls the number a reasonable guess, not a measurement of the machine it runs on.
"#,
    )
    .figure(
        fig("share-line"),
        "Four threads, each adding to an 8-byte counter of its own, on a machine with 64-byte lines. In the model the threads write in strict turn, which is the worst case. Change the alignment and see which lines have more than one writer. Then take two threads at alignment 8 and move the start of the array to byte 56: predict the transfers first.",
    )
    .goal(
        "mac",
        "This is your Mac: lines of 128 bytes. Four threads write four counters that lie side by side. Stop every transfer, with as little memory as that takes.",
        fig("share-line").set("line", 128).set("threads", 4).set("align", 8),
        "line=128&threads=4&transfers=0&bytes_max=512",
        "Alignment 128: four counters in four lines, 512 bytes of which 480 are padding.

Alignment 64 is the tempting answer, and on your server it is the right one. Here it puts the counters at bytes 0, 64, 128 and 192: two to a line. Threads 0 and 1 still pass one line back and forth, threads 2 and 3 another, and the model shows as many transfers as with no padding at all. Code that was padded to 64 bytes and tested on a 64-byte machine carries this bug to a Mac unseen.

If one source must be right everywhere, pad to 128. It wastes 64 bytes a counter on the server and is correct on all your machines.",
    )
    .hint("Where do counters 64 bytes apart fall when a line is 128 bytes?")
    .number(
        "padding",
        "A pool has 64 worker threads. Each gets a `u64` counter in a struct marked `#[repr(align(128))]`, and the 64 structs are one array. How many bytes of that array are padding?",
        7680.0,
        "bytes",
        "Each struct is 128 bytes, of which the counter uses 8: 120 bytes of padding each, and 64 × 120 = 7 680. The array is 64 × 128 = 8 192 bytes, two pages of 4 KiB, to hold 512 bytes of counters.

For 64 counters that is nothing. The same padding on a million small objects would be 120 MB, and it would hurt in a second way: the lesson on cache-friendly data counted how many useful values a line holds, and padding makes that one at most. Pad the few things that different threads write often. Leave the rest dense.",
    )
    .hint("How large is one padded struct, and how much of it is the counter?")
    .text(
        r"
**Finding it.** False sharing is in no line of the source. A profile shows time in the instructions that write the counters, which look innocent. Three ways to catch it:

- **A scaling test.** Give every thread the same amount of work on its own data, and run 1, 2, 4, … threads. The time for one item must stay the same. If it climbs with the number of threads, the threads share something: a line, a lock or the memory bus.
- **Addresses.** Print the addresses of the hot variables that different threads write (`{:p}` formats a reference as an address), and divide by the line size.
- **`perf c2c`**, for cache to cache. It samples loads and stores together with their data addresses:

```bash
perf c2c record ./counters
```

```bash
perf c2c report --stdio
```

The report lists the cache lines that were most often found Modified in another core's cache (it calls such an access a **HITM**; on ARM, perf calls it a Peer access). For each line it shows the offsets that were touched, the function at each, and the CPUs it ran on. Add `-c tid,iaddr` to split the rows by thread. One offset written by several threads is true sharing. Different offsets written by different threads is false sharing.

`perf c2c` needs a processor that can sample data addresses and a kernel that may use it. A virtual machine rarely passes that on: on your server it stops with `failed: no PMU supports the memory events`. macOS has nothing like it. There you have the scaling test.

**Fixing it**, best first.

**1. Keep shared memory out of the loop.** Count in a local variable and store once:

```rust
s.spawn(move || {
    let mut n = 0;
    for x in part {
        if x % 2 == 0 {
            n += 1;
        }
    }
    count.fetch_add(n, Relaxed);
});
```

The loop now writes no shared line at all, and the compiler can vectorise it. On the server, counting the even numbers among 16 million took about 43 ms with a `fetch_add` for every match on two adjacent counters, and about 5 ms this way (one run on a shared machine; yours will differ). The compiler will not make this change for you. With a plain `u64` reached through `&mut`, rustc 1.99 on the server still stores the count to memory at every match.

**2. Pad and align** what different threads must write often: per-thread statistics, the head and the tail of a queue, the state of each worker.

**3. Shard.** When many threads update one value, such as a request counter in a model server, keep one padded copy for each thread and add them up when somebody reads. The Linux kernel counts this way, with a counter for each CPU. It turns true sharing into no sharing.
",
    )
    .task(
        r#"
**See it, then remove it.** Save this as `counters.rs`. Every thread adds 20 million times to a counter of its own, first with the counters side by side, then with each in a struct aligned to 128 bytes. It prints the time of one add.

```rust
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::Instant;

const ADDS: u64 = 20_000_000;

/// A counter with 128 bytes to itself.
#[repr(align(128))]
struct Padded(AtomicU64);

/// Every thread adds to a counter of its own. Returns the nanoseconds
/// that one add took.
fn run(counters: &[&AtomicU64]) -> f64 {
    let start = Instant::now();
    thread::scope(|s| {
        for counter in counters {
            s.spawn(move || {
                for _ in 0..ADDS {
                    counter.fetch_add(1, Relaxed);
                }
            });
        }
    });
    start.elapsed().as_nanos() as f64 / ADDS as f64
}

fn main() {
    let cores = thread::available_parallelism().map_or(2, |n| n.get());
    let near: Vec<AtomicU64> = (0..cores).map(|_| AtomicU64::new(0)).collect();
    let apart: Vec<Padded> = (0..cores).map(|_| Padded(AtomicU64::new(0))).collect();
    println!(
        "counters {} and {} bytes apart",
        size_of::<AtomicU64>(),
        size_of::<Padded>()
    );
    println!("threads  side by side     padded");
    for threads in 1..=cores {
        let near: Vec<&AtomicU64> = near.iter().take(threads).collect();
        let apart: Vec<&AtomicU64> = apart.iter().take(threads).map(|p| &p.0).collect();
        println!("{threads:7}  {:9.1} ns  {:6.1} ns", run(&near), run(&apart));
    }
    let total: u64 = near.iter().map(|c| c.load(Relaxed)).sum();
    println!("{total} adds counted side by side");
}
```

Predict before you run it: which numbers stay the same from one thread to two, and which do not?

```bash
rustc -O counters.rs && ./counters
```

One run on your server, which has two cores:

```
counters 8 and 128 bytes apart
threads  side by side     padded
      1        4.7 ns     4.7 ns
      2       15.6 ns     5.0 ns
60000000 adds counted side by side
```

The padded column is the scaling test passed: an add costs the same whether the other thread runs or not. Side by side, an add takes 3.3 times as long once the second thread starts. Two threads then finish 2 adds every 15.6 ns, where one thread alone finished 1 every 4.7 ns: the second thread made the program slower in total.

The run needs a free core for every thread. When two threads take turns on one core the line never has to move, and the effect vanishes. On a shared machine the numbers move from run to run, and the shape stays. On your Mac expect other numbers and the same shape, since 128 bytes cover its line too.
"#,
    )
    .multi(
        "signs",
        "A parallel job scales badly. Which of these observations point to false sharing, and not to one of the other causes? Tick every one.",
        &[
            "Each thread writes only its own counter, yet one add takes three times as long with two threads as with one.",
            "Aligning each thread's counters to 128 bytes makes the slow-down disappear.",
            "`perf c2c` shows one cache line with HITM accesses from two threads at two different offsets.",
            "`perf c2c` shows one cache line with HITM accesses from every thread at the same offset.",
            "The threads use far less than a full core each, and context switches rise with the thread count.",
            "A loop that streams through 50 GB stops gaining after 4 of 16 cores, and each thread reads only its own part.",
        ],
        &[0, 1, 2],
        "The first three are the three ways to catch it: a scaling test that fails though nothing is shared in the source, a cure by layout alone, and a line whose hot offsets belong to different threads.

One offset used by every thread is true sharing: one variable, such as a shared counter or a lock word. Padding does nothing for it; the threads must write it less often.

Threads that use little CPU are waiting, and waiting is the mark of a contended lock. Threads caught in false sharing are busy the whole time: every core shows 100%, which is what makes it easy to miss.

The 50 GB stream has run out of memory bandwidth, the subject of the lesson before this one. Its threads write nothing in common, and no padding will help.",
    )
    .hint("In false sharing the threads are busy, the variables are different, and only the addresses are close.")
    .text(
        r#"
False sharing is one of a family: the program is correct, the speed-up is missing, and nothing in the source says why. Here are the others, each with its signature. The first three are about threads that wait.

**Lock contention.** "Threads, locks and channels" gave the ceiling: a lock held for a share s of a task's time caps the speed-up at 1 ÷ s. Waiting threads sleep, so the signature is idleness: the program uses well under one core for each thread, `perf stat` shows `context-switches` climbing with the thread count, and much of the CPU time that is used goes to the kernel, under `futex`. A **lock convoy** is the bad case. The scheduler takes the thread that holds the lock off its core, the other threads pile up behind a lock whose holder is not even running, and after that the lock is handed from sleeper to sleeper, with a wake-up between any two critical sections. Throughput collapses, and CPU use *falls* as the load rises.

**More runnable threads than cores.** The scheduler of "Processes, signals and the scheduler" gives them turns. Nothing is gained, each switch costs microseconds and a cold cache, and now and then the thread that is switched out is the one holding a lock. A common way to get there: eight worker processes that each start a BLAS or OpenMP pool of eight threads, 64 threads for 8 cores. Set `OMP_NUM_THREADS=1` in the workers. In a container with a CPU quota it is sharper, as "What a container is made of" worked out: the threads spend the quota in the first milliseconds of each period, and all of them stall for the rest. Signatures: a load average above the number of cores, and `nr_throttled` rising in the group's `cpu.stat`.

**The allocator.** `malloc` and `free` work on state that all the threads share. A simple allocator, like the free-list allocator of the Rust course's build, has one list for the whole process, so threads that allocate must take turns at it. Production allocators give every thread (or, in tcmalloc, every CPU) a cache of free blocks of its own, and most calls take no lock. What a thread's cache cannot serve still goes to shared structures, and fresh pages come from the kernel, which changes an address space that all the threads share. Signature: `malloc`, `free` or page-fault handling high in the profile of a loop that looked like pure arithmetic, and `sys` time that grows with the threads. The cure is to allocate outside the hot loop and reuse the buffer: `clear()` keeps a `Vec`'s capacity.
"#,
    )
    .text(
        r#"
**Tasks too small.** Handing a piece of work to a thread costs something. The cheapest way is one atomic add that claims the next piece:

```rust
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;

/// Sums `data` on `threads` threads that claim `grain` items at a time.
fn sum(data: &[u32], threads: usize, grain: usize) -> u64 {
    let next = AtomicUsize::new(0);
    thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut total = 0u64;
                    loop {
                        // Handing out work: one atomic add for each task.
                        let start = next.fetch_add(grain, Relaxed);
                        if start >= data.len() {
                            return total;
                        }
                        let end = (start + grain).min(data.len());
                        total += data[start..end].iter().map(|x| u64::from(*x)).sum::<u64>();
                    }
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    })
}
```

`grain` is the **grain size**: how many items make one task. Each thread returns its total, so no counter is shared. What is shared is `next`, which every worker writes once for each task: true sharing, tens of nanoseconds a task when the cores fight over it (the figure below takes 50). A pool with a queue behind a lock and a sleeping worker to wake costs one to a few microseconds a task. A task sent to another *process*, as Python's `multiprocessing` does by pickling it into a pipe, costs tens of microseconds.

Compare that with the work inside the task. With a grain of 1, adding one `u32` is under 1 ns of work bought with tens of nanoseconds of handing out. On the server this function took about 8 ns an item at a grain of 1 and 0.3 ns at a grain of 4 096 (one run): with tiny tasks, two threads were more than twenty times slower than a plain loop on one.

```
overhead share = overhead ÷ (grain × work per item + overhead)
```

So make tasks large. But not one task for each core. Then the cores finish together only if every task takes the same time, and real items are uneven: documents sorted by length, a few huge rows, one skewed key. The core that draws the long ones is still working when the others have been idle for a while. With many tasks, whoever is free takes the next one, and the load evens out. Rayon reaches the same end by **work stealing**, which you met in "Threads, locks and channels": it splits the work only as far as idle workers ask for it.

The knobs are called `with_min_len(n)` and `par_chunks(n)` in Rayon, `schedule(dynamic, n)` in OpenMP, and `chunksize` in Python's `Pool.imap`, where it defaults to 1.
"#,
    )
    .figure(
        fig("share-grain").set("grain", 0),
        "65 536 items of 1 ns each on 4 cores, with 50 ns to hand out a task. The curve is the model's time for every grain, and the point is the grain you chose. Start at 1 item a task and move right. Then make the last quarter of the items cost four times as much, and look at the right-hand end of the curve.",
    )
    .goal(
        "grain",
        "The last quarter of these items cost four times as much as the rest. The obvious split, one task of 16 384 items for each of the 4 cores, gives a speed-up of only 1.75. Find a grain whose time is within 5% of the best on the curve.",
        fig("share-grain").set("grain", 14).set("uneven", 1),
        "uneven=1&within=5",
        "Any grain from 512 to 4 096 items does it; 4 096 is the best, at 3.97 times one thread.

With one task for each core, three cores finish their cheap quarters and then watch the fourth work through the dear one, which holds 4 ÷ 7 of all the work. Speed-up: 7 ÷ 4 = 1.75. At 4 096 items there are 16 tasks, 4 of them dear, and every core ends up with three cheap ones and a dear one.

Going smaller costs little at first and then a lot. At 512 items the 50 ns of handing out are a tenth of a cheap task. At 1 item a task they are fifty times the work, which makes four cores slower than one thread. The valley between too few tasks and too small tasks is wide: you do not need the best grain, only one inside it.",
    )
    .hint("The time is too long because three cores sit idle at the end. More tasks let them help: move the grain down, but not all the way.")
    .about(
        "share",
        "A thread pool needs about 1 µs to hand out a task: a lock, a queue and a wake-up. Each item is 20 ns of work. With 50 items in a task, what percentage of the cores' busy time is overhead?",
        50.0,
        0.5,
        "%",
        "A task is 50 × 20 ns = 1 000 ns of work and 1 000 ns of overhead: 1 000 ÷ 2 000 = 50%. Half of every core goes into passing work around, so 8 cores can do the work of 4 at most.

Turn the formula round to choose a grain. For an overhead of 5%, the work in a task must be 19 times the overhead: 19 µs, which is 950 items. A useful habit: know what handing out a task costs in your pool, and make a task at least twenty times that.",
    )
    .hint("Work in one task: 50 items of 20 ns. Overhead for one task: 1 µs = 1 000 ns.")
    .text(
        r"
Three more surprises come from the machine and not from the program.

**Two hardware threads are not two cores.** Most x86 server processors, and many desktop ones, show each core to the operating system as two CPUs. The two share one core's arithmetic units, so the second adds typically 10 to 30%, and for some loops nothing. `lscpu` prints `Thread(s) per core`. It is 1 on your server, and Apple silicon has no such threads either, but on most x86 cloud machines a vCPU is one hardware thread: 16 vCPUs are 8 cores. Signature: the speed-up bends at half the number of CPUs the system reports.

**The clock slows when every core works.** A chip has a budget of power and heat. With one core busy it can run that core at its highest frequency, and with all of them busy it runs lower: on laptop and desktop chips the gap can be a fifth or more. So the one-thread baseline was measured on a faster machine than the eight-thread run, and the speed-up looks worse than the program is. A Mac adds a twist: threads beyond the number of performance cores land on the slower efficiency cores. To tell the machine from the program, start n copies of the *serial* program at once. If they slow each other down, sharing nothing, it is the machine.

**The memory bus is full.** This was the lesson before this one: a loop that streams through more data than the caches hold stops gaining once the memory channels are saturated. Signature: the speed-up goes flat after a few cores, and the same code on data that fits in the caches scales well.

And one that looks like good news. **A speed-up above the thread count**, say 5 on 4 threads, usually means the one-thread run was thrashing a cache: its working set did not fit in L2, and a quarter of it does. The gain is real, but it says the baseline was poor. Block the serial version, as in the lesson on loop order, and the miracle shrinks to what 4 cores can give. Treat a super-linear speed-up as a warning about the baseline.
",
    )
    .figure(
        fig("share-threads").set("cores", 8).set("threads", 4).set("smt", 1),
        "A machine with 8 cores, each with two hardware threads, in a model where the second thread on a core adds a quarter of a core. Slide the threads past 8 and past 16, and watch the curve bend twice. Then switch on the frequency boost and read the speed-up at 8 threads again.",
    )
    .number(
        "smt16",
        "A server has 8 cores with two hardware threads each. Take the second thread on a core to add 25% of a core, as in the figure, and the frequency to be the same at every load. What is the speed-up of 16 threads over 1?",
        10.0,
        "times",
        "8 cores give 8, and the 8 second threads add 8 × 0.25 = 2: 10 times one thread. The efficiency is 10 ÷ 16 = 62.5%, with nothing wrong in the program.

16 would be right for 16 cores. A scaling table that counts hardware threads as cores shows the efficiency falling off a cliff at exactly half the CPUs, and the cause is the machine. With 24 threads the answer is still 10: the extra threads only wait for a turn.

So say what your thread counts were measured on. On a cloud machine with 16 vCPUs, expect the curve of 8 cores.",
    )
    .hint("Count the cores first. Then add what the 8 second threads bring.")
    .text(
        r#"
A claim about scaling is a table. For each thread count n it gives the time T(n), the **speed-up** S = T(1) ÷ T(n), and the **efficiency** E = S ÷ n: the share of each core that turned into speed.

```
threads   time   speed-up   efficiency
      1   96 s       1.00         100%
      2   50 s       1.92          96%
      4   30 s       3.20          80%
      8   24 s       4.00          50%
```

Three things make such a table honest.

- **The baseline is the best serial program**, not the parallel one run with one thread. The parallel version carries its atomics and its task hand-outs even when alone, and a slow T(1) flatters every other row.
- **The machine is stated**: cores, hardware threads for each core, sockets, whether the threads were pinned, and whether other work was running.
- **Each time is a statistic of several runs**, as in "Measuring without fooling yourself", with the input size given.

Then read it. Efficiency that stays near 100% needs no explanation. Efficiency that falls as threads are added means something is shared, and this lesson is the list of suspects: a line, a lock, the cores themselves, the allocator, the hand-out of work, the clock and the memory bus. What such a table says about the part of a program that is not parallel at all is the subject of the lesson on scaling laws.
"#,
    )
    .number(
        "eff",
        "In the table above the run on 8 threads takes 24 s. Suppose a change of layout brings it down to 15 s, and the one-thread time stays 96 s. What is the efficiency at 8 threads then, in percent?",
        80.0,
        "%",
        "S = 96 ÷ 15 = 6.4, and E = 6.4 ÷ 8 = 80%. Before the change it was 96 ÷ 24 ÷ 8 = 50%: half of every core was lost.

The one-thread time did not move, and that is typical. Padding a counter or shortening a critical section does nothing for a thread that runs alone, so a benchmark on one thread never shows the problem or the cure. Only the rows further down the table do.",
    )
    .hint("First the speed-up: the one-thread time divided by the new time on 8 threads.")
    .text(
        "**What you can do now**

- Follow a cache line through Modified, Exclusive, Shared and Invalid, and say which reads and writes make it travel.
- Tell true sharing from false sharing, and estimate what the transfers cost.
- Work out which per-thread variables share a line for a given alignment and line size, and what the padding costs in bytes.
- Remove false sharing: count in a local, pad to 128 bytes, or shard.
- Recognise the other surprises by their signatures: a contended lock, too many threads, a quota, the allocator, tasks that are too small or too few, hardware threads, a falling clock and a full memory bus.
- Choose a grain size from the cost of handing out a task, and report scaling as a table of time, speed-up and efficiency.

Next: floating-point error and when it grows, which is also why a parallel sum can differ from the serial one in its last digits.",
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

/// The whole number `name` of a spec, kept between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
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

/// A time in nanoseconds as people say it: "850 ns", "17.2 µs", "1.31 ms".
fn span(ns: f64) -> String {
    let (value, unit) = if ns < 1e3 {
        (ns, "ns")
    } else if ns < 1e6 {
        (ns / 1e3, "µs")
    } else if ns < 1e9 {
        (ns / 1e6, "ms")
    } else {
        (ns / 1e9, "s")
    };
    let places = if value < 10.0 {
        2
    } else if value < 100.0 {
        1
    } else {
        0
    };
    format!("{} {unit}", tidy(value, places))
}

/// A count that may be large, with its noun: "1 task", "65 536 tasks".
fn many(n: u64, one: &str, more: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { more }
    )
}

/// "a", "a and b", "a, b and c".
fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// "core 1", "cores 0 and 2".
fn cores_named(cores: &[usize]) -> String {
    let numbers: Vec<String> = cores.iter().map(ToString::to_string).collect();
    match cores {
        [_] => format!("core {}", numbers[0]),
        _ => format!("cores {}", listed(&numbers)),
    }
}

// One cache line in the caches of a few cores.

/// What a cache knows about its copy of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Modified,
    Exclusive,
    Shared,
    Invalid,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Modified => "Modified",
            Self::Exclusive => "Exclusive",
            Self::Shared => "Shared",
            Self::Invalid => "Invalid",
        }
    }

    /// Its letter, as a goal names it.
    fn key(self) -> &'static str {
        match self {
            Self::Modified => "m",
            Self::Exclusive => "e",
            Self::Shared => "s",
            Self::Invalid => "i",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Modified => "lf-fill-warn",
            Self::Exclusive => "lf-fill-accent",
            Self::Shared => "lf-fill-good",
            Self::Invalid => "lf-box",
        }
    }

    /// What the core may do with the copy.
    fn may(self) -> &'static str {
        match self {
            Self::Modified | Self::Exclusive => "may read and write",
            Self::Shared => "may read only",
            Self::Invalid => "no usable copy",
        }
    }

    fn valid(self) -> bool {
        self != Self::Invalid
    }
}

/// Where a core found the line it needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// In its own cache, in a state that allowed the access or needed
    /// only an invalidation.
    Own,
    /// No cache had it.
    Memory,
    /// Another core's cache supplied it; the state that copy was in.
    Core(usize, State),
}

/// What one read or write did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    core: usize,
    write: bool,
    /// The state of the core's own copy before.
    before: State,
    source: Source,
    /// The cores whose copies were made Invalid.
    dropped: Vec<usize>,
}

/// One cache line as the caches of a few cores hold it, by the textbook
/// MESI protocol, with no eviction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    states: Vec<State>,
    /// The value each cache last received or wrote, if it ever had one.
    held: Vec<Option<u32>>,
    /// The value in memory.
    memory: u32,
    /// The value after the latest write.
    newest: u32,
}

impl Line {
    /// A line that no cache holds.
    pub fn new(cores: usize) -> Self {
        Self {
            states: vec![State::Invalid; cores],
            held: vec![None; cores],
            memory: 0,
            newest: 0,
        }
    }

    /// The cache that answers a request for the line: the one that has it
    /// alone, or else the first that shares it.
    fn holder(&self) -> Option<usize> {
        self.states
            .iter()
            .position(|s| matches!(s, State::Modified | State::Exclusive))
            .or_else(|| self.states.iter().position(|s| *s == State::Shared))
    }

    /// `core` reads the line.
    pub fn read(&mut self, core: usize) -> Event {
        let before = self.states[core];
        let source = if before.valid() {
            Source::Own
        } else if let Some(from) = self.holder() {
            let was = self.states[from];
            if was == State::Modified {
                // A Shared line matches memory.
                self.memory = self.newest;
            }
            self.states[from] = State::Shared;
            self.states[core] = State::Shared;
            self.held[core] = Some(self.newest);
            Source::Core(from, was)
        } else {
            self.states[core] = State::Exclusive;
            self.held[core] = Some(self.memory);
            Source::Memory
        };
        Event {
            core,
            write: false,
            before,
            source,
            dropped: Vec::new(),
        }
    }

    /// `core` writes the line: the value goes up by one.
    pub fn write(&mut self, core: usize) -> Event {
        let before = self.states[core];
        let source = match before {
            State::Invalid => match self.holder() {
                Some(from) => Source::Core(from, self.states[from]),
                None => Source::Memory,
            },
            _ => Source::Own,
        };
        let mut dropped = Vec::new();
        for other in 0..self.states.len() {
            if other != core && self.states[other].valid() {
                self.states[other] = State::Invalid;
                dropped.push(other);
            }
        }
        self.states[core] = State::Modified;
        self.newest += 1;
        self.held[core] = Some(self.newest);
        Event {
            core,
            write: true,
            before,
            source,
            dropped,
        }
    }

    fn count(&self, state: State) -> usize {
        self.states.iter().filter(|s| **s == state).count()
    }

    /// The core whose cache has the only up-to-date copy, when memory
    /// does not have it.
    fn only_in(&self) -> Option<usize> {
        (self.memory != self.newest)
            .then(|| self.states.iter().position(|s| *s == State::Modified))
            .flatten()
    }
}

/// How the line starts in the figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// No cache holds it.
    Empty,
    /// Core 0 has written it.
    Modified,
    /// Every core has read it.
    Shared,
}

/// A cache line in two or three cores: each press is a read or a write by
/// one core, and the states follow the protocol.
#[derive(Clone, Debug)]
pub struct Mesi {
    start: Start,
    line: Line,
    presses: u32,
    /// Times the line went from one core's cache to another's.
    transfers: u32,
    /// Copies made Invalid.
    invalidations: u32,
    /// Times the line came from memory.
    fetches: u32,
    last: Option<Event>,
}

impl Mesi {
    /// `cores` is 2 or 3; `start` is "empty", "modified" (core 0 has
    /// written the line) or "shared" (every core has read it).
    pub fn new(spec: &FigureSpec) -> Self {
        let start = match spec.text("start", "empty") {
            "modified" => Start::Modified,
            "shared" => Start::Shared,
            _ => Start::Empty,
        };
        let cores = whole(spec, "cores", 3, (2, 3)) as usize;
        Self {
            start,
            line: Self::begun(start, cores),
            presses: 0,
            transfers: 0,
            invalidations: 0,
            fetches: 0,
            last: None,
        }
    }

    fn begun(start: Start, cores: usize) -> Line {
        let mut line = Line::new(cores);
        match start {
            Start::Empty => {}
            Start::Modified => {
                line.write(0);
            }
            Start::Shared => {
                for core in 0..cores {
                    line.read(core);
                }
            }
        }
        line
    }

    fn cores(&self) -> usize {
        self.line.states.len()
    }

    fn restart(&mut self, cores: usize) {
        self.line = Self::begun(self.start, cores);
        self.presses = 0;
        self.transfers = 0;
        self.invalidations = 0;
        self.fetches = 0;
        self.last = None;
    }

    fn press(&mut self, core: usize, write: bool) {
        if core >= self.cores() {
            return;
        }
        let event = if write {
            self.line.write(core)
        } else {
            self.line.read(core)
        };
        self.presses += 1;
        match event.source {
            Source::Core(..) => self.transfers += 1,
            Source::Memory => self.fetches += 1,
            Source::Own => {}
        }
        self.invalidations += event.dropped.len() as u32;
        self.last = Some(event);
    }

    /// The last press in a few words, for the drawing.
    fn brief(event: &Event) -> String {
        let core = event.core;
        match (event.write, event.source, event.before) {
            (false, Source::Own, _) => format!("core {core} read its own copy"),
            (false, Source::Core(from, _), _) => {
                format!("core {core} read: a copy came from core {from}")
            }
            (false, Source::Memory, _) => format!("core {core} read: the line came from memory"),
            (true, Source::Own, State::Shared) => {
                format!("core {core} wrote a Shared copy: invalidation first")
            }
            (true, Source::Own, _) => format!("core {core} wrote the copy it owns"),
            (true, Source::Core(..), _) => format!("core {core} wrote: a read for ownership"),
            (true, Source::Memory, _) => format!("core {core} wrote: the line came from memory"),
        }
    }

    /// The last press as a sentence.
    fn told(event: &Event) -> String {
        let core = event.core;
        let dropped = cores_named(&event.dropped);
        let copies = if event.dropped.len() == 1 {
            "its copy"
        } else {
            "their copies"
        };
        let invalidations = counted(event.dropped.len(), "invalidation", "invalidations");
        match (event.write, event.source, event.before) {
            (false, Source::Own, before) => format!(
                "Core {core} read its {} copy, and no message was needed.",
                before.name()
            ),
            (false, Source::Core(from, State::Modified), _) => format!(
                "Core {core} read with no valid copy: core {from} supplied its Modified line, memory was brought up to date, and both copies are now Shared (1 transfer)."
            ),
            (false, Source::Core(from, _), _) => format!(
                "Core {core} read with no valid copy: core {from} supplied the line, and the copies are Shared (1 transfer)."
            ),
            (false, Source::Memory, _) => format!(
                "Core {core} read with no valid copy, and no other cache had one: the line came from memory and is Exclusive."
            ),
            (true, Source::Own, State::Shared) => format!(
                "Core {core} wrote a Shared copy: it first told {dropped} to drop {copies} ({invalidations}, no data moved), and its own copy became Modified."
            ),
            (true, Source::Own, State::Exclusive) => format!(
                "Core {core} wrote its Exclusive copy, which became Modified, and no message was needed."
            ),
            (true, Source::Own, _) => {
                format!("Core {core} wrote its Modified copy again, and no message was needed.")
            }
            (true, Source::Core(from, was), _) => format!(
                "Core {core} wrote with no valid copy, a read for ownership: core {from} handed over its {} line, and {dropped} dropped {copies} (1 transfer, {invalidations}).",
                was.name()
            ),
            (true, Source::Memory, _) => format!(
                "Core {core} wrote with no valid copy, and no other cache had one: the line came from memory and is Modified."
            ),
        }
    }
}

impl Figure for Mesi {
    fn size(&self) -> (u32, u32) {
        (400, 282)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let cores = self.cores();
        let wide = (384.0 - 8.0 * (cores as f64 - 1.0)) / cores as f64;
        let left = |core: usize| 8.0 + core as f64 * (wide + 8.0);
        let mid = |core: usize| left(core) + wide / 2.0;
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "one cache line, as the cache of each core holds it",
        );
        let touched = |core: usize| {
            self.last.as_ref().is_some_and(|event| {
                event.core == core
                    || event.dropped.contains(&core)
                    || matches!(event.source, Source::Core(from, _) if from == core)
            })
        };
        for core in 0..cores {
            let state = self.line.states[core];
            let (x, centre) = (left(core), mid(core));
            let class = if touched(core) {
                format!("{} lf-flash", state.class())
            } else {
                state.class().to_owned()
            };
            svg.rect((x, 22.0, wide, 82.0), 6.0, &class);
            svg.text(
                (centre, 38.0),
                "lf-mid lf-small lf-bold",
                &format!("core {core}"),
            );
            svg.text((centre, 62.0), "lf-mid lf-big", state.name());
            svg.text((centre, 79.0), "lf-mid lf-small", state.may());
            let holding = match (state.valid(), self.line.held[core]) {
                (true, Some(value)) => format!("holds {value}"),
                (false, Some(value)) => format!("stale copy of {value}"),
                _ => "nothing yet".to_owned(),
            };
            svg.text((centre, 95.0), "lf-mid lf-small lf-muted", &holding);
            let half = (wide - 6.0) / 2.0;
            for (at, verb) in ["read", "write"].into_iter().enumerate() {
                let bx = x + at as f64 * (half + 6.0);
                svg.hit(
                    &format!("{verb}:{core}"),
                    &format!("Core {core}: {verb} the line"),
                    |s| {
                        s.rect((bx, 110.0, half, 26.0), 5.0, "lf-bit");
                        s.text((bx + half / 2.0, 127.0), "lf-mid lf-small", verb);
                    },
                );
            }
        }
        // What the last press sent between the caches.
        match self.last.as_ref().map(|event| (event, event.source)) {
            Some((event, Source::Core(from, _))) => {
                svg.arrow(
                    (mid(from), 160.0),
                    (mid(event.core), 160.0),
                    "lf-accent-line",
                );
                svg.text(
                    ((mid(from) + mid(event.core)) / 2.0, 153.0),
                    "lf-mid lf-small lf-accent",
                    "the line moves",
                );
            }
            Some((event, Source::Memory)) => {
                let x = mid(event.core);
                svg.arrow((x, 178.0), (x, 142.0), "lf-accent-line");
                if x > 200.0 {
                    svg.text((x - 8.0, 164.0), "lf-end lf-small lf-accent", "from memory");
                } else {
                    svg.text((x + 8.0, 164.0), "lf-small lf-accent", "from memory");
                }
            }
            Some((event, Source::Own)) => {
                svg.text(
                    (200.0, 162.0),
                    "lf-mid lf-small lf-muted",
                    if event.dropped.is_empty() {
                        "no message needed"
                    } else {
                        "an invalidation went out: no data moved"
                    },
                );
            }
            None => {
                svg.text(
                    (200.0, 162.0),
                    "lf-mid lf-small lf-muted",
                    "press read or write under a core",
                );
            }
        }
        svg.rect((8.0, 178.0, 384.0, 28.0), 5.0, "lf-box");
        match self.line.only_in() {
            Some(core) => svg.text(
                (200.0, 196.0),
                "lf-mid lf-small lf-warn",
                &format!(
                    "memory holds {}, out of date: only core {core} has the newest, {}",
                    self.line.memory, self.line.newest
                ),
            ),
            None => svg.text(
                (200.0, 196.0),
                "lf-mid lf-small",
                &format!("memory holds {}, the newest value", self.line.memory),
            ),
        };
        svg.text(
            (200.0, 232.0),
            "lf-mid lf-big",
            &format!(
                "{} · {}",
                counted(self.transfers as usize, "transfer", "transfers"),
                counted(self.invalidations as usize, "invalidation", "invalidations")
            ),
        );
        svg.text(
            (200.0, 252.0),
            "lf-mid lf-small",
            &format!(
                "{} · {} from memory",
                counted(self.presses as usize, "press", "presses"),
                counted(self.fetches as usize, "fetch", "fetches")
            ),
        );
        if let Some(event) = &self.last {
            svg.text(
                (200.0, 272.0),
                "lf-mid lf-small lf-muted",
                &format!("last press: {}", Self::brief(event)),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("cores", "Cores", &["2", "3"], self.cores() - 2),
            button("reset", "Start again", self.presses > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(core) = action.hit("read:").and_then(|c| c.parse().ok()) {
            self.press(core, false);
        }
        if let Some(core) = action.hit("write:").and_then(|c| c.parse().ok()) {
            self.press(core, true);
        }
        if let Some(option) = action.picked("cores") {
            self.restart(option.min(1) + 2);
        }
        if action.pressed() == Some("reset") {
            self.restart(self.cores());
        }
    }

    fn readout(&self) -> String {
        let states: Vec<String> = self
            .line
            .states
            .iter()
            .enumerate()
            .map(|(core, state)| format!("core {core} is {}", state.name()))
            .collect();
        let Some(event) = &self.last else {
            let opening = match self.start {
                Start::Empty => {
                    "No cache holds the line yet: every copy is Invalid, and memory has the newest value."
                }
                Start::Modified => {
                    "Core 0 has written the line: its copy is Modified, the others are Invalid, and memory still holds the old value."
                }
                Start::Shared => {
                    "Every core has read the line: all the copies are Shared and equal to memory."
                }
            };
            return format!("{opening} Press read or write under a core.");
        };
        format!(
            "{} Now {}. So far: {}, {}, {} and {} from memory.",
            Self::told(event),
            listed(&states),
            counted(self.presses as usize, "press", "presses"),
            counted(self.transfers as usize, "transfer", "transfers"),
            counted(self.invalidations as usize, "invalidation", "invalidations"),
            counted(self.fetches as usize, "fetch", "fetches"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let is = |want: &str, have: u32| want.parse() == Ok(have);
        let count = |want: &str, state: State| want.parse() == Ok(self.line.count(state));
        all_wanted(goal, |key, want| match key {
            "cores" => want.parse() == Ok(self.cores()),
            "state0" | "state1" | "state2" => key[5..]
                .parse::<usize>()
                .ok()
                .and_then(|core| self.line.states.get(core))
                .is_some_and(|state| state.key() == want),
            "modified" => count(want, State::Modified),
            "exclusive" => count(want, State::Exclusive),
            "shared" => count(want, State::Shared),
            "invalid" => count(want, State::Invalid),
            "memory" => (want == "stale") == self.line.only_in().is_some(),
            "transfers" => is(want, self.transfers),
            "transfers_min" => want.parse().is_ok_and(|w: u32| self.transfers >= w),
            "invalidations" => is(want, self.invalidations),
            "fetches" => is(want, self.fetches),
            "presses" => is(want, self.presses),
            "presses_max" => want.parse().is_ok_and(|w: u32| self.presses <= w),
            _ => false,
        })
    }
}

// Per-thread counters on cache lines.

/// A counter, in bytes.
const COUNTER: u64 = 8;
/// The alignments the figure offers for a counter.
const ALIGNS: [u64; 3] = [8, 64, 128];
/// The cache line sizes it offers.
const LINES: [u64; 2] = [64, 128];
/// The memory the figure draws, from the start of the array's first line.
const DRAWN: u64 = 512;
/// The most threads it takes.
const MOST_THREADS: u32 = 4;
/// An atomic add to a line the core owns, in the model.
const HOME_NS: f64 = 5.0;
/// What fetching the line from another core adds, in the model.
const TRANSFER_NS: f64 = 50.0;

/// Where the counters of some threads lie: one counter for each thread,
/// in an array.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    threads: u32,
    /// The alignment of one counter, and so the distance between two.
    align: u64,
    /// The size of a cache line.
    line: u64,
    /// Where an array that asks for no alignment happens to start,
    /// counted from the start of a line.
    start: u64,
}

impl Layout {
    /// From one counter to the next.
    pub fn stride(self) -> u64 {
        self.align.max(COUNTER)
    }

    /// The byte of its line at which the array starts: an aligned array
    /// starts on a multiple of its alignment.
    pub fn offset(self) -> u64 {
        self.start / self.align * self.align % self.line
    }

    /// The first byte of a thread's counter, from the start of the line
    /// the array begins in.
    pub fn at(self, thread: u32) -> u64 {
        self.offset() + u64::from(thread) * self.stride()
    }

    /// The line a thread's counter is in.
    pub fn line_of(self, thread: u32) -> u64 {
        self.at(thread) / self.line
    }

    /// The bytes the array takes.
    pub fn bytes(self) -> u64 {
        u64::from(self.threads) * self.stride()
    }

    /// How many of them hold no counter.
    pub fn padding(self) -> u64 {
        self.bytes() - u64::from(self.threads) * COUNTER
    }

    /// The threads that write to `line`.
    pub fn writers(self, line: u64) -> Vec<u32> {
        (0..self.threads)
            .filter(|thread| self.line_of(*thread) == line)
            .collect()
    }

    /// The lines that hold a counter.
    pub fn lines(self) -> Vec<u64> {
        let mut lines: Vec<u64> = (0..self.threads).map(|t| self.line_of(t)).collect();
        lines.dedup();
        lines
    }

    /// The transfers of a line from one core to another while every
    /// thread writes its counter `rounds` times, in strict turn, after a
    /// first round that brings the lines into the caches.
    pub fn transfers(self, rounds: u64) -> u64 {
        let mut owner: Vec<(u64, u32)> = Vec::new();
        let mut transfers = 0;
        for round in 0..=rounds {
            for thread in 0..self.threads {
                let line = self.line_of(thread);
                match owner.iter_mut().find(|(held, _)| *held == line) {
                    Some((_, by)) => {
                        if *by != thread && round > 0 {
                            transfers += 1;
                        }
                        *by = thread;
                    }
                    None => owner.push((line, thread)),
                }
            }
        }
        transfers
    }

    /// Transfers for every thousand writes.
    pub fn per_thousand(self) -> f64 {
        self.transfers(1000) as f64 / f64::from(self.threads)
    }

    /// The modelled time of one write, in nanoseconds.
    pub fn write_ns(self) -> f64 {
        HOME_NS + TRANSFER_NS * self.per_thousand() / 1000.0
    }
}

/// Counters of a few threads drawn on the cache lines they fall in.
#[derive(Clone, Debug)]
pub struct Counters {
    threads: u32,
    /// Which of [`ALIGNS`].
    align: usize,
    /// Which of [`LINES`].
    line: usize,
    /// The slider for the start of the array: eighths of 64 bytes.
    start: u32,
}

impl Counters {
    /// `threads` (1 to 4), `align` (8, 64 or 128), `line` (64 or 128) and
    /// `start`, the byte of a line at which an unaligned array begins (a
    /// multiple of 8 under 64).
    pub fn new(spec: &FigureSpec) -> Self {
        let nearest = |stops: &[u64], want: i64| {
            let want = u64::try_from(want).unwrap_or(0);
            (0..stops.len())
                .min_by_key(|i| stops[*i].abs_diff(want))
                .unwrap_or(0)
        };
        Self {
            threads: whole(spec, "threads", 4, (1, MOST_THREADS)),
            align: nearest(&ALIGNS, spec.whole("align", 8)),
            line: nearest(&LINES, spec.whole("line", 64)),
            start: whole(spec, "start", 0, (0, 56)) / 8,
        }
    }

    fn layout(&self) -> Layout {
        Layout {
            threads: self.threads,
            align: ALIGNS[self.align],
            line: LINES[self.line],
            start: u64::from(self.start) * 8,
        }
    }

    /// The transfers for every thousand writes, as a whole number.
    fn rate(&self) -> String {
        grouped(self.layout().per_thousand().round() as u128)
    }

    /// Which lines have more than one writer, in words.
    fn verdict(&self) -> String {
        let layout = self.layout();
        let shared: Vec<String> = layout
            .lines()
            .into_iter()
            .filter(|line| layout.writers(*line).len() > 1)
            .map(|line| {
                format!(
                    "line {line} is written by {} threads",
                    layout.writers(line).len()
                )
            })
            .collect();
        if shared.is_empty() {
            "no line has more than one writer".to_owned()
        } else {
            listed(&shared)
        }
    }
}

impl Figure for Counters {
    fn size(&self) -> (u32, u32) {
        (400, 274)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 40.0;
        const WIDE: f64 = 240.0;
        const TOP: f64 = 24.0;
        let mut svg = Svg::new();
        let layout = self.layout();
        let rows = DRAWN / layout.line;
        let high = 176.0 / rows as f64;
        let unit = WIDE / layout.line as f64;
        svg.text(
            (LEFT, 14.0),
            "lf-small lf-muted",
            &format!(
                "memory in lines of {} bytes: the array of counters",
                layout.line
            ),
        );
        for row in 0..rows {
            let top = TOP + high * row as f64;
            let (from, to) = (row * layout.line, (row + 1) * layout.line);
            let x = |byte: u64| LEFT + unit * (byte - from) as f64;
            let base = top + high / 2.0 + 4.0;
            svg.text((4.0, base), "lf-small", &format!("line {row}"));
            svg.rect((LEFT, top + 1.0, WIDE, high - 2.0), 3.0, "lf-box");
            let mut padded = false;
            for thread in 0..layout.threads {
                let at = layout.at(thread);
                // The padding that follows the counter, where it crosses
                // this line.
                let (pad_from, pad_to) = ((at + COUNTER).max(from), (at + layout.stride()).min(to));
                if pad_to > pad_from {
                    padded = true;
                    let room = unit * (pad_to - pad_from) as f64;
                    svg.rect((x(pad_from), top + 3.0, room, high - 6.0), 2.0, "lf-soft");
                    if room >= 60.0 {
                        svg.text(
                            (x(pad_from) + room / 2.0, base),
                            "lf-mid lf-small lf-muted",
                            "padding",
                        );
                    }
                }
                if (from..to).contains(&at) {
                    let room = unit * COUNTER as f64;
                    svg.rect(
                        (x(at), top + 3.0, room, high - 6.0),
                        2.0,
                        &format!("lf-c{}", thread + 1),
                    );
                    svg.text(
                        (x(at) + room / 2.0, base),
                        if room >= 24.0 {
                            "lf-mid lf-small"
                        } else {
                            "lf-mid lf-tiny"
                        },
                        &format!("t{thread}"),
                    );
                }
            }
            let writers = layout.writers(row).len();
            let (class, status) = match writers {
                0 if padded => ("lf-small lf-muted", "no writer".to_owned()),
                0 => continue,
                1 => ("lf-small lf-good", "1 writer: stays".to_owned()),
                n => ("lf-small lf-bad", format!("{n} writers: moves")),
            };
            svg.text((LEFT + WIDE + 6.0, base), class, &status);
        }
        let stride = layout.stride();
        svg.text(
            (200.0, 220.0),
            "lf-mid lf-small",
            &format!(
                "{} × {stride} bytes = {} bytes, {}",
                counted(layout.threads as usize, "counter", "counters"),
                layout.bytes(),
                if layout.padding() == 0 {
                    "no padding".to_owned()
                } else {
                    format!("{} of them padding", layout.padding())
                }
            ),
        );
        svg.text(
            (200.0, 244.0),
            "lf-mid lf-big",
            &format!(
                "{} line transfers per {} writes",
                self.rate(),
                grouped(1000)
            ),
        );
        let ns = layout.write_ns();
        svg.text(
            (200.0, 264.0),
            "lf-mid lf-small",
            &if ns > HOME_NS {
                format!(
                    "about {} ns a write in this model, against {} ns at home",
                    tidy(ns, 1),
                    tidy(HOME_NS, 0)
                )
            } else {
                format!(
                    "about {} ns a write: no line ever leaves its core",
                    tidy(HOME_NS, 0)
                )
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let layout = self.layout();
        vec![
            slider(
                "threads",
                "Threads",
                (1.0, f64::from(MOST_THREADS), 1.0),
                f64::from(self.threads),
                counted(self.threads as usize, "thread", "threads"),
            ),
            pick(
                "align",
                "Alignment of a counter",
                &["8", "64", "128"],
                self.align,
            ),
            pick("line", "Cache line", &["64 bytes", "128 bytes"], self.line),
            slider(
                "start",
                "Where the array starts",
                (0.0, 7.0, 1.0),
                f64::from(self.start),
                if layout.align > COUNTER {
                    "byte 0 of a line: the alignment decides".to_owned()
                } else {
                    format!("byte {} of a line", layout.offset())
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("threads") {
            self.threads = stop(value, 1, MOST_THREADS);
        }
        if let Some(option) = action.picked("align") {
            self.align = option.min(ALIGNS.len() - 1);
        }
        if let Some(option) = action.picked("line") {
            self.line = option.min(LINES.len() - 1);
        }
        if let Some(value) = action.set("start") {
            self.start = stop(value, 0, 7);
        }
    }

    fn readout(&self) -> String {
        let layout = self.layout();
        let lines = layout.lines().len();
        let cost = if layout.write_ns() > HOME_NS {
            format!(
                "With the threads writing in strict turn, {} of every {} writes must fetch the line from another core: about {} ns a write in this model, against {} ns for a line that stays at home.",
                self.rate(),
                grouped(1000),
                tidy(layout.write_ns(), 1),
                tidy(HOME_NS, 0)
            )
        } else {
            format!(
                "No write ever has to fetch a line from another core, so a write costs about {} ns however many threads run.",
                tidy(HOME_NS, 0)
            )
        };
        format!(
            "{} of 8 bytes, aligned to {} bytes and starting at byte {} of a line, take {} bytes ({} of padding) in {} of {} bytes: {}. {cost}",
            counted(layout.threads as usize, "counter", "counters"),
            layout.align,
            layout.offset(),
            layout.bytes(),
            layout.padding(),
            counted(lines, "cache line", "cache lines"),
            layout.line,
            self.verdict(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let layout = self.layout();
        let is = |want: &str, have: u64| want.parse() == Ok(have);
        all_wanted(goal, |key, want| match key {
            "threads" => is(want, u64::from(layout.threads)),
            "align" => is(want, layout.align),
            "line" => is(want, layout.line),
            "start" => is(want, layout.offset()),
            "bytes" => is(want, layout.bytes()),
            "bytes_max" => want.parse().is_ok_and(|w: u64| layout.bytes() <= w),
            "padding" => is(want, layout.padding()),
            "lines" => is(want, layout.lines().len() as u64),
            "transfers" => want
                .parse::<f64>()
                .is_ok_and(|w| (w - layout.per_thousand()).abs() < 0.5),
            _ => false,
        })
    }
}

// The time of a parallel job against its grain size.

/// The items of the job: 2 to the power 16.
const ITEMS: u64 = 1 << 16;
/// The largest grain, as a power of two: one task for the whole job.
const GRAINS: u32 = 16;
/// The work in one item, in nanoseconds.
const WORKS: [u64; 4] = [1, 10, 100, 1000];
/// What handing out one task costs, in nanoseconds.
const OVERHEADS: [u64; 3] = [50, 1000, 50_000];
/// How many times a cheap item one of the last quarter costs, when the
/// items are uneven.
const DEAR: u64 = 4;

/// A job of [`ITEMS`] items for a few cores that take tasks as they come
/// free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    cores: u32,
    /// Nanoseconds of work in a cheap item.
    work: u64,
    /// Nanoseconds to hand out a task.
    overhead: u64,
    /// The last quarter of the items cost [`DEAR`] times as much.
    uneven: bool,
}

/// What a job took at one grain size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    tasks: u64,
    /// Until the last core has finished, in nanoseconds.
    ns: u64,
    /// The work of all the items.
    work_ns: u64,
    /// The handing out of all the tasks.
    overhead_ns: u64,
}

impl Job {
    /// The work in items `from` up to `to`, in cheap items.
    fn units(self, from: u64, to: u64) -> u64 {
        if !self.uneven {
            return to - from;
        }
        let edge = ITEMS / 4 * 3;
        let cheap = to.min(edge) - from.min(edge);
        cheap + DEAR * (to - from - cheap)
    }

    /// One thread doing every item, with no tasks.
    pub fn serial_ns(self) -> u64 {
        self.units(0, ITEMS) * self.work
    }

    /// The job cut into tasks of `grain` items. Each task goes to the
    /// core that is free first.
    pub fn run(self, grain: u64) -> Run {
        // When each core comes free, the earliest first (and of two that
        // are free together, the one with the lower number).
        let mut free: BinaryHeap<Reverse<(u64, u32)>> =
            (0..self.cores).map(|core| Reverse((0, core))).collect();
        let (mut tasks, mut from, mut end) = (0, 0, 0);
        while from < ITEMS {
            let to = (from + grain).min(ITEMS);
            let Some(Reverse((at, core))) = free.pop() else {
                break;
            };
            let done = at + self.units(from, to) * self.work + self.overhead;
            end = end.max(done);
            free.push(Reverse((done, core)));
            tasks += 1;
            from = to;
        }
        Run {
            tasks,
            ns: end,
            work_ns: self.serial_ns(),
            overhead_ns: tasks * self.overhead,
        }
    }

    /// The run at every grain from 1 item to all of them, by powers of two.
    pub fn curve(self) -> Vec<Run> {
        (0..=GRAINS).map(|power| self.run(1 << power)).collect()
    }
}

impl Run {
    /// The share of the cores' busy time that is handing out, from 0 to 1.
    pub fn overhead_share(self) -> f64 {
        self.overhead_ns as f64 / (self.work_ns + self.overhead_ns) as f64
    }
}

/// A job's time for every grain size, with the grain chosen.
#[derive(Clone, Debug)]
pub struct Grain {
    /// The grain is 2 to this power.
    grain: u32,
    /// Which of [`WORKS`].
    work: usize,
    /// Which of [`OVERHEADS`].
    overhead: usize,
    uneven: bool,
    cores: u32,
    /// The run at every grain, for the settings above.
    curve: Vec<Run>,
}

impl Grain {
    /// `grain` as a power of two (0 to 16), `work` and `overhead` as
    /// places in their lists, `uneven` for dear items in the last
    /// quarter, and `cores` (1 to 16).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut figure = Self {
            grain: whole(spec, "grain", 10, (0, GRAINS)),
            work: whole(spec, "work", 0, (0, WORKS.len() as u32 - 1)) as usize,
            overhead: whole(spec, "overhead", 0, (0, OVERHEADS.len() as u32 - 1)) as usize,
            uneven: spec.flag("uneven"),
            cores: whole(spec, "cores", 4, (1, 16)),
            curve: Vec::new(),
        };
        figure.curve = figure.job().curve();
        figure
    }

    fn job(&self) -> Job {
        Job {
            cores: self.cores,
            work: WORKS[self.work],
            overhead: OVERHEADS[self.overhead],
            uneven: self.uneven,
        }
    }

    fn run(&self) -> Run {
        self.curve[self.grain as usize]
    }

    /// The shortest time on the curve.
    fn best(&self) -> u64 {
        self.curve.iter().map(|run| run.ns).min().unwrap_or(1)
    }

    /// How much longer than the best grain this one takes, in percent.
    fn over_best(&self) -> f64 {
        100.0 * (self.run().ns as f64 / self.best() as f64 - 1.0)
    }

    fn speedup(&self) -> f64 {
        self.job().serial_ns() as f64 / self.run().ns as f64
    }
}

impl Figure for Grain {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 48.0;
        const RIGHT: f64 = 392.0;
        const TOP: f64 = 22.0;
        const FOOT: f64 = 160.0;
        let mut svg = Svg::new();
        let job = self.job();
        let curve = &self.curve;
        let run = self.run();
        let serial = job.serial_ns() as f64;
        let ideal = serial / f64::from(job.cores);
        let longest = curve.iter().map(|r| r.ns).max().unwrap_or(1) as f64;
        // Whole factors of ten around everything that is drawn.
        let low = ideal.min(serial).log10().floor();
        let mut high = longest.max(serial).log10().ceil();
        if high <= low {
            high = low + 1.0;
        }
        let px = |power: f64| LEFT + (RIGHT - LEFT) * power / f64::from(GRAINS);
        let py = |ns: f64| FOOT - (FOOT - TOP) * (ns.log10() - low) / (high - low);
        let mut decade = low;
        while decade <= high {
            let ns = 10f64.powf(decade);
            svg.line((LEFT, py(ns)), (RIGHT, py(ns)), "lf-rule");
            svg.text(
                (LEFT - 4.0, py(ns) + 3.0),
                "lf-end lf-tiny lf-muted",
                &span(ns),
            );
            decade += 1.0;
        }
        for power in [0u32, 4, 8, 12, 16] {
            let x = px(f64::from(power));
            svg.line((x, FOOT), (x, FOOT + 4.0), "lf-rule");
            svg.text(
                (x, FOOT + 14.0),
                if power == GRAINS {
                    "lf-end lf-tiny lf-muted"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                &grouped(1 << power),
            );
        }
        svg.text(
            (200.0, FOOT + 26.0),
            "lf-mid lf-tiny lf-muted",
            "items in a task: each mark is 16 times the one before",
        );
        svg.line(
            (LEFT, py(serial)),
            (RIGHT, py(serial)),
            "lf-line lf-thin lf-dash",
        );
        svg.line(
            (LEFT, py(ideal)),
            (RIGHT, py(ideal)),
            "lf-good-line lf-thin lf-dash",
        );
        let mut path = String::new();
        for (power, at) in curve.iter().enumerate() {
            path.push_str(&format!(
                "{}{:.1} {:.1}",
                if path.is_empty() { "M" } else { " L" },
                px(power as f64),
                py(at.ns as f64)
            ));
        }
        svg.path(&path, "lf-none lf-accent-line");
        let (x, y) = (px(f64::from(self.grain)), py(run.ns as f64));
        svg.circle((x, y), 4.5, "lf-fill-accent");
        // Beside the point, on the side where the curve is not: to the
        // right while the curve falls, to the left once it is flat or
        // rises.
        let label = span(run.ns as f64);
        let falling = self.grain == 0 || curve[self.grain as usize - 1].ns > run.ns;
        if falling && x > 330.0 {
            // Under the point, unless that is where the axis is written.
            let at = if y + 16.0 <= FOOT - 4.0 {
                y + 16.0
            } else {
                y - 14.0
            };
            svg.text((x - 6.0, at), "lf-end lf-small lf-bold", &label);
        } else if falling || x < 110.0 {
            svg.text((x + 6.0, y - 8.0), "lf-small lf-bold", &label);
        } else {
            svg.text((x - 6.0, y - 8.0), "lf-end lf-small lf-bold", &label);
        }
        // What the lines are.
        svg.line((8.0, 198.0), (26.0, 198.0), "lf-accent-line");
        svg.text((30.0, 202.0), "lf-tiny", "this job");
        svg.line((84.0, 198.0), (102.0, 198.0), "lf-line lf-thin lf-dash");
        svg.text((106.0, 202.0), "lf-tiny", "one thread, no tasks");
        svg.line(
            (214.0, 198.0),
            (232.0, 198.0),
            "lf-good-line lf-thin lf-dash",
        );
        svg.text(
            (236.0, 202.0),
            "lf-tiny",
            &format!(
                "one thread's time ÷ {} {}",
                job.cores,
                if job.cores == 1 { "core" } else { "cores" }
            ),
        );
        // Where the cores' time went: work, handing out, idle.
        let all = (u64::from(job.cores) * run.ns) as f64;
        let idle = all - (run.work_ns + run.overhead_ns) as f64;
        let mut left = 8.0;
        for (part, class, name) in [
            (run.work_ns as f64, "lf-fill-good", "work"),
            (run.overhead_ns as f64, "lf-fill-bad", "handing out"),
            (idle, "lf-soft", "idle"),
        ] {
            let width = 384.0 * part / all;
            if width >= 0.5 {
                svg.rect((left, 210.0, width, 16.0), 3.0, class);
            }
            if width >= 66.0 {
                svg.text((left + width / 2.0, 222.0), "lf-mid lf-small", name);
            }
            left += width;
        }
        svg.text(
            (200.0, 242.0),
            "lf-mid lf-small",
            &format!(
                "the cores' time: work {}% · handing out {}% · idle {}%",
                tidy(100.0 * run.work_ns as f64 / all, 1),
                tidy(100.0 * run.overhead_ns as f64 / all, 1),
                tidy(100.0 * idle / all, 1)
            ),
        );
        svg.text(
            (200.0, 264.0),
            "lf-mid lf-big",
            &format!(
                "{}: {} times one thread",
                many(u64::from(job.cores), "core", "cores"),
                tidy(self.speedup(), 2)
            ),
        );
        svg.text(
            (200.0, 283.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} of {} · {} · best grain {}",
                many(run.tasks, "task", "tasks"),
                many(1 << self.grain, "item", "items"),
                span(run.ns as f64),
                span(self.best() as f64)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "grain",
                "Items in a task",
                (0.0, f64::from(GRAINS), 1.0),
                f64::from(self.grain),
                grouped(1 << self.grain),
            ),
            pick(
                "work",
                "Work in an item",
                &["1 ns", "10 ns", "100 ns", "1 µs"],
                self.work,
            ),
            pick(
                "overhead",
                "Handing out a task",
                &["50 ns", "1 µs", "50 µs"],
                self.overhead,
            ),
            toggle(
                "uneven",
                "The last quarter of the items cost 4 times as much",
                self.uneven,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("grain") {
            self.grain = stop(value, 0, GRAINS);
        }
        let before = self.job();
        if let Some(option) = action.picked("work") {
            self.work = option.min(WORKS.len() - 1);
        }
        if let Some(option) = action.picked("overhead") {
            self.overhead = option.min(OVERHEADS.len() - 1);
        }
        if action.pressed() == Some("uneven") {
            self.uneven = !self.uneven;
        }
        if self.job() != before {
            self.curve = self.job().curve();
        }
    }

    fn readout(&self) -> String {
        let job = self.job();
        let run = self.run();
        let tasks = grouped(u128::from(run.tasks));
        let items = grouped(1 << self.grain);
        let uneven = if self.uneven {
            ", the last quarter costing 4 times as much,"
        } else {
            ""
        };
        let over = self.over_best();
        let best = span(self.best() as f64);
        let against = if over <= 0.0 {
            "no grain on this curve is faster".to_owned()
        } else if over < 100.0 {
            format!(
                "that is {}% longer than the best grain on this curve, which takes {best}",
                tidy(over, 1)
            )
        } else {
            format!(
                "that is {} times as long as the best grain on this curve, which takes {best}",
                tidy(1.0 + over / 100.0, 1)
            )
        };
        format!(
            "{} items of {}{uneven} cut into tasks of {items} make {tasks} {}; handing one out costs {}, which comes to {}% of the cores' busy time. {} finish in {}, {} times the speed of one thread with no tasks ({}); {against}.",
            grouped(u128::from(ITEMS)),
            span(job.work as f64),
            if run.tasks == 1 { "task" } else { "tasks" },
            span(job.overhead as f64),
            tidy(100.0 * run.overhead_share(), 1),
            if job.cores == 1 {
                "One core".to_owned()
            } else {
                format!("{} cores", job.cores)
            },
            span(run.ns as f64),
            tidy(self.speedup(), 2),
            span(job.serial_ns() as f64),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        let least = |want: &str, have: f64| want.parse::<f64>().is_ok_and(|w| have >= w);
        let most = |want: &str, have: f64| want.parse::<f64>().is_ok_and(|w| have <= w);
        all_wanted(goal, |key, want| match key {
            "grain" => want.parse() == Ok(self.grain),
            "work" => want.parse() == Ok(self.work),
            "overhead" => want.parse() == Ok(self.overhead),
            "uneven" => (want == "1") == self.uneven,
            "cores" => want.parse() == Ok(self.cores),
            "tasks" => want.parse() == Ok(run.tasks),
            "within" => most(want, self.over_best()),
            "speedup_min" => least(want, self.speedup()),
            "speedup_max" => most(want, self.speedup()),
            "share_max" => most(want, 100.0 * run.overhead_share()),
            _ => false,
        })
    }
}

// Threads on a machine of cores and hardware threads.

/// What a second hardware thread on a core adds, in cores, in the model.
const SECOND_THREAD: f64 = 0.25;
/// How much faster one busy core runs than a core of a machine with every
/// core busy, when the frequency boost is on.
const BOOST: f64 = 1.25;
/// The most threads the figure takes.
const MOST: u32 = 32;

/// A machine as the model sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Machine {
    cores: u32,
    /// Two hardware threads on each core.
    twin: bool,
    /// The frequency falls as more cores are busy.
    boost: bool,
}

impl Machine {
    /// The threads the hardware can run at one moment.
    pub fn hardware(self) -> u32 {
        if self.twin {
            2 * self.cores
        } else {
            self.cores
        }
    }

    /// The clock with `busy` cores at work, against the clock with all of
    /// them at work.
    pub fn frequency(self, busy: u32) -> f64 {
        if !self.boost || self.cores < 2 {
            return 1.0;
        }
        let busy = busy.clamp(1, self.cores);
        BOOST - (BOOST - 1.0) * f64::from(busy - 1) / f64::from(self.cores - 1)
    }

    /// The work `threads` busy threads get done, in cores running at the
    /// all-core clock.
    pub fn capacity(self, threads: u32) -> f64 {
        let first = threads.min(self.cores);
        let second = if self.twin {
            (threads - first).min(self.cores)
        } else {
            0
        };
        (f64::from(first) + SECOND_THREAD * f64::from(second)) * self.frequency(first)
    }

    /// How many times the work of one thread `threads` threads do.
    pub fn speedup(self, threads: u32) -> f64 {
        self.capacity(threads) / self.capacity(1)
    }

    /// The threads with a core each, those that run as a second hardware
    /// thread, and those that wait for a turn.
    pub fn placed(self, threads: u32) -> (u32, u32, u32) {
        let first = threads.min(self.cores);
        let second = threads.min(self.hardware()) - first;
        (first, second, threads - first - second)
    }
}

/// The speed-up of n threads on a machine, drawn against n.
#[derive(Clone, Debug)]
pub struct Threads {
    threads: u32,
    cores: u32,
    twin: bool,
    boost: bool,
}

impl Threads {
    /// `threads` (1 to 32), `cores` (2 to 16), `smt` for two hardware
    /// threads on a core, and `boost` for a clock that is faster with
    /// fewer cores busy.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            threads: whole(spec, "threads", 4, (1, MOST)),
            cores: whole(spec, "cores", 8, (2, 16)),
            twin: spec.flag("smt"),
            boost: spec.flag("boost"),
        }
    }

    fn machine(&self) -> Machine {
        Machine {
            cores: self.cores,
            twin: self.twin,
            boost: self.boost,
        }
    }

    fn speedup(&self) -> f64 {
        self.machine().speedup(self.threads)
    }

    fn efficiency(&self) -> f64 {
        100.0 * self.speedup() / f64::from(self.threads)
    }

    /// The machine in words: "8 cores with 2 hardware threads each".
    fn described(&self) -> String {
        format!(
            "{} cores with {} each",
            self.cores,
            if self.twin {
                "2 hardware threads"
            } else {
                "1 hardware thread"
            }
        )
    }
}

impl Figure for Threads {
    fn size(&self) -> (u32, u32) {
        (400, 266)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 36.0;
        const RIGHT: f64 = 392.0;
        const TOP: f64 = 22.0;
        const FOOT: f64 = 176.0;
        let mut svg = Svg::new();
        let machine = self.machine();
        let peak = (1..=MOST).map(|n| machine.speedup(n)).fold(1.0, f64::max);
        let step = if peak <= 4.0 {
            1.0
        } else if peak <= 10.0 {
            2.0
        } else if peak <= 20.0 {
            4.0
        } else {
            8.0
        };
        let top = (peak * 1.15 / step).ceil() * step;
        let px = |n: f64| LEFT + (RIGHT - LEFT) * (n - 1.0) / f64::from(MOST - 1);
        let py = |s: f64| FOOT - (FOOT - TOP) * s / top;
        svg.text((4.0, 13.0), "lf-tiny lf-muted", "speed-up over one thread");
        let mut mark = 0.0;
        while mark <= top {
            svg.line((LEFT, py(mark)), (RIGHT, py(mark)), "lf-rule");
            svg.text(
                (LEFT - 5.0, py(mark) + 3.0),
                "lf-end lf-tiny lf-muted",
                &tidy(mark, 0),
            );
            mark += step;
        }
        for n in [1u32, 8, 16, 24, 32] {
            let x = px(f64::from(n));
            svg.line((x, FOOT), (x, FOOT + 4.0), "lf-rule");
            svg.text(
                (x, FOOT + 14.0),
                if n == MOST {
                    "lf-end lf-tiny lf-muted"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                &n.to_string(),
            );
        }
        svg.text((RIGHT, FOOT + 26.0), "lf-end lf-tiny lf-muted", "threads");
        // The ideal: n threads, n times.
        let end = top.min(f64::from(MOST));
        svg.line(
            (px(1.0), py(1.0)),
            (px(end), py(end)),
            "lf-line lf-thin lf-dash",
        );
        // Where the machine runs out of cores, and of hardware threads.
        let mut edges = vec![(self.cores, format!("{} cores", self.cores), 170.0)];
        if self.twin {
            edges.push((
                machine.hardware(),
                format!("{} hardware threads", machine.hardware()),
                158.0,
            ));
        }
        for (n, name, y) in edges {
            let x = px(f64::from(n));
            svg.line((x, TOP), (x, FOOT), "lf-rule lf-dash");
            if x > 290.0 {
                svg.text((x - 4.0, y), "lf-end lf-tiny lf-muted", &name);
            } else {
                svg.text((x + 4.0, y), "lf-tiny lf-muted", &name);
            }
        }
        let mut path = String::new();
        for n in 1..=MOST {
            path.push_str(&format!(
                "{}{:.1} {:.1}",
                if n == 1 { "M" } else { " L" },
                px(f64::from(n)),
                py(machine.speedup(n))
            ));
        }
        svg.path(&path, "lf-none lf-accent-line");
        let (x, y) = (px(f64::from(self.threads)), py(self.speedup()));
        svg.line((x, y), (x, FOOT), "lf-accent-line lf-thin");
        svg.circle((x, y), 4.5, "lf-fill-accent");
        svg.line((8.0, 212.0), (26.0, 212.0), "lf-accent-line");
        svg.text((30.0, 216.0), "lf-tiny", "this machine");
        svg.line((104.0, 212.0), (122.0, 212.0), "lf-line lf-thin lf-dash");
        svg.text(
            (126.0, 216.0),
            "lf-tiny",
            "the ideal: n threads, n times the speed",
        );
        svg.text(
            (200.0, 238.0),
            "lf-mid lf-big",
            &format!(
                "speed-up {} · efficiency {}%",
                tidy(self.speedup(), 2),
                tidy(self.efficiency(), 1)
            ),
        );
        let (first, second, waiting) = machine.placed(self.threads);
        svg.text(
            (200.0, 257.0),
            "lf-mid lf-small",
            &format!(
                "{first} with a core each · {second} as a second hardware thread · {waiting} waiting"
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "threads",
                "Threads",
                (1.0, f64::from(MOST), 1.0),
                f64::from(self.threads),
                counted(self.threads as usize, "thread", "threads"),
            ),
            slider(
                "cores",
                "Cores",
                (2.0, 16.0, 1.0),
                f64::from(self.cores),
                format!("{} cores", self.cores),
            ),
            toggle("smt", "Two hardware threads on each core", self.twin),
            toggle(
                "boost",
                "One busy core runs 25% faster than all busy",
                self.boost,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("threads") {
            self.threads = stop(value, 1, MOST);
        }
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 2, 16);
        }
        match action.pressed() {
            Some("smt") => self.twin = !self.twin,
            Some("boost") => self.boost = !self.boost,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let machine = self.machine();
        let (first, second, waiting) = machine.placed(self.threads);
        let mut placed = vec![format!(
            "{first} {} a core to {}",
            if first == 1 { "has" } else { "have" },
            if first == 1 { "itself" } else { "themselves" }
        )];
        if second > 0 {
            placed.push(format!(
                "{second} {} as a second hardware thread, worth {} of a core",
                if second == 1 { "runs" } else { "run" },
                tidy(SECOND_THREAD, 2)
            ));
        }
        if waiting > 0 {
            placed.push(format!(
                "{waiting} {} for a turn at any moment",
                if waiting == 1 { "waits" } else { "wait" }
            ));
        }
        let clock = if self.boost {
            format!(
                " The clock is {} times as fast with one core busy as with all {} busy, so the one-thread baseline is a fast one.",
                tidy(BOOST, 2),
                self.cores
            )
        } else {
            String::new()
        };
        format!(
            "{} on {}: {}. The model gives {} times the speed of one thread, an efficiency of {}%.{clock}",
            counted(self.threads as usize, "thread", "threads"),
            self.described(),
            listed(&placed),
            tidy(self.speedup(), 2),
            tidy(self.efficiency(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let near =
            |want: &str, have: f64| want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 0.005);
        all_wanted(goal, |key, want| match key {
            "threads" => want.parse() == Ok(self.threads),
            "cores" => want.parse() == Ok(self.cores),
            "smt" => (want == "1") == self.twin,
            "boost" => (want == "1") == self.boost,
            "speedup" => near(want, self.speedup()),
            "efficiency" => near(want, self.efficiency()),
            "speedup_min" => want.parse::<f64>().is_ok_and(|w| self.speedup() >= w),
            "waiting" => want.parse() == Ok(self.machine().placed(self.threads).2),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU64;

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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.sharing.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// The presses of `code`, six choices a press: a read or a write by
    /// one of three cores.
    fn presses(mut code: u32, count: u32) -> Vec<(usize, bool)> {
        (0..count)
            .map(|_| {
                let press = ((code % 3) as usize, code % 6 >= 3);
                code /= 6;
                press
            })
            .collect()
    }

    #[test]
    fn the_protocol_keeps_its_rules() {
        use State::{Exclusive, Invalid, Modified, Shared};
        // By hand: the presses of the first figure's caption, and on.
        let mut line = Line::new(3);
        let event = line.read(0);
        assert_eq!((event.source, event.before), (Source::Memory, Invalid));
        assert_eq!(line.states, [Exclusive, Invalid, Invalid]);
        let event = line.read(1);
        assert_eq!(event.source, Source::Core(0, Exclusive));
        assert_eq!(line.states, [Shared, Shared, Invalid]);
        let event = line.write(2);
        assert_eq!(event.source, Source::Core(0, Shared));
        assert_eq!(event.dropped, [0, 1]);
        assert_eq!(line.states, [Invalid, Invalid, Modified]);
        assert_eq!((line.newest, line.memory, line.only_in()), (1, 0, Some(2)));
        // The owner writes again: nothing to ask for.
        let event = line.write(2);
        assert_eq!((event.source, event.dropped.len()), (Source::Own, 0));
        assert_eq!(line.newest, 2);
        // A read takes the data from the Modified copy, and memory gets it.
        let event = line.read(0);
        assert_eq!(event.source, Source::Core(2, Modified));
        assert_eq!(line.states, [Shared, Invalid, Shared]);
        assert_eq!((line.memory, line.only_in()), (2, None));
        assert_eq!(line.held, [Some(2), Some(0), Some(2)]);
        // A write to a Shared copy invalidates and moves no data.
        let event = line.write(0);
        assert_eq!((event.source, event.before), (Source::Own, Shared));
        assert_eq!(event.dropped, [2]);
        assert_eq!(line.states, [Modified, Invalid, Invalid]);
        // Exclusive becomes Modified without a word.
        let mut line = Line::new(2);
        line.read(1);
        let event = line.write(1);
        assert_eq!((event.source, event.before), (Source::Own, Exclusive));
        assert!(event.dropped.is_empty());
        assert_eq!(line.states, [Invalid, Modified]);

        // Every run of six presses on three cores keeps the rules.
        for code in 0..6u32.pow(6) {
            let mut line = Line::new(3);
            for (core, write) in presses(code, 6) {
                let before = line.clone();
                let event = if write {
                    line.write(core)
                } else {
                    line.read(core)
                };
                // One writer, or any number of readers.
                let alone = line.count(Modified) + line.count(Exclusive);
                assert!(alone <= 1, "{code}");
                if alone == 1 {
                    assert_eq!(line.count(Invalid), 2, "{code}");
                }
                // Every usable copy holds the newest value, and so does
                // memory unless a core has it Modified.
                for other in 0..3 {
                    if line.states[other].valid() {
                        assert_eq!(line.held[other], Some(line.newest), "{code}");
                    }
                }
                assert_eq!(
                    line.memory == line.newest,
                    line.count(Modified) == 0,
                    "{code}"
                );
                // The core got what it asked for.
                assert!(line.states[core].valid(), "{code}");
                if write {
                    assert_eq!(line.states[core], Modified);
                    assert_eq!(line.newest, before.newest + 1);
                } else {
                    assert_eq!(line.newest, before.newest);
                    assert!(event.dropped.is_empty());
                }
                // Data moves between caches only to a core that had no
                // valid copy, and a read takes no copy away.
                if matches!(event.source, Source::Core(..)) {
                    assert_eq!(before.states[core], Invalid, "{code}");
                }
                if !write {
                    for other in 0..3 {
                        assert!(
                            line.states[other].valid() || !before.states[other].valid(),
                            "{code}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_mesi_figure_counts_and_draws() {
        let mut f = Mesi::new(&fig("share-mesi"));
        assert!(f.reached("cores=3&invalid=3&presses=0&memory=current"));
        assert!(told(&f).contains("No cache holds the line yet"));
        let drawn = picture(&f);
        for core in 0..3 {
            assert!(drawn.contains(&format!(">core {core}<")));
            assert!(drawn.contains(&format!(r#"data-hit="read:{core}""#)));
            assert!(drawn.contains(&format!(r#"data-hit="write:{core}""#)));
        }
        assert_eq!(drawn.matches(">Invalid<").count(), 3);
        assert!(drawn.contains("memory holds 0, the newest value"));
        // The presses of the caption.
        f.act(&hit("read:0"));
        assert!(f.reached("state0=e&invalid=2&fetches=1&transfers=0"));
        assert!(told(&f).contains("the line came from memory and is Exclusive"));
        assert!(picture(&f).contains("from memory"));
        f.act(&hit("read:1"));
        assert!(f.reached("state0=s&state1=s&state2=i&transfers=1&invalidations=0"));
        assert!(told(&f).contains("core 0 supplied the line"));
        assert!(picture(&f).contains("the line moves"));
        f.act(&hit("write:2"));
        assert!(f.reached("state2=m&invalid=2&transfers=2&invalidations=2&memory=stale&presses=3"));
        let said = told(&f);
        assert!(said.contains("a read for ownership"), "{said}");
        assert!(said.contains("cores 0 and 1 dropped their copies (1 transfer, 2 invalidations)"));
        assert!(said.contains("core 0 is Invalid, core 1 is Invalid and core 2 is Modified"));
        assert!(said.contains("3 presses, 2 transfers, 2 invalidations and 1 fetch from memory"));
        let drawn = picture(&f);
        assert!(drawn.contains("only core 2 has the newest, 1"));
        assert!(drawn.contains("2 transfers · 2 invalidations"));
        assert!(drawn.contains("3 presses · 1 fetch from memory"));
        assert_eq!(drawn.matches("stale copy of 0").count(), 2);
        assert!(drawn.contains("holds 1") && drawn.contains("lf-flash"));
        // The owner writes again, and nothing moves.
        f.act(&hit("write:2"));
        assert!(f.reached("transfers=2&invalidations=2&presses=4"));
        assert!(told(&f).contains("wrote its Modified copy again, and no message was needed"));
        assert!(picture(&f).contains("no message needed"));
        // A core that is not there is not pressed.
        f.act(&hit("write:7"));
        assert!(f.reached("presses=4"));
        // Two cores, and the line starts again.
        f.act(&choose("cores", 0));
        assert!(f.reached("cores=2&presses=0&invalid=2"));
        f.act(&hit("read:2"));
        assert!(f.reached("presses=0"));
        assert!(!picture(&f).contains("core 2"));
        // Exclusive to Modified, without a message.
        f.act(&hit("read:0"));
        f.act(&hit("write:0"));
        assert!(f.reached("state0=m&transfers=0&invalidations=0&fetches=1"));
        assert!(told(&f).contains("Exclusive copy, which became Modified"));
        f.act(&press("reset"));
        assert!(f.reached("cores=2&presses=0&invalid=2"));

        // Every core has read: a write sends invalidations and no data.
        let mut f = Mesi::new(&fig("share-mesi").set("start", "shared"));
        assert!(f.reached("shared=3&presses=0&transfers=0"));
        assert!(told(&f).contains("all the copies are Shared"));
        f.act(&hit("write:1"));
        assert!(f.reached("state1=m&invalid=2&transfers=0&invalidations=2"));
        assert!(told(&f).contains("told cores 0 and 2 to drop their copies"));
        assert!(picture(&f).contains("an invalidation went out"));
    }

    #[test]
    fn the_goals_of_the_mesi_figure_are_reached() {
        let lesson = sharing();
        let (mut f, wanted) = goal(&lesson, "twoshared");
        assert!(!f.reached(&wanted));
        assert!(f.reached("state0=m&state1=i&state2=i&memory=stale&presses=0"));
        assert!(told(f.as_ref()).contains("Core 0 has written the line"));
        // Reads alone leave core 0 with a copy.
        f.act(&hit("read:1"));
        f.act(&hit("read:2"));
        assert!(f.reached("shared=3") && !f.reached(&wanted));
        f.act(&press("reset"));
        f.act(&hit("write:1"));
        assert!(f.reached("state0=i&state1=m") && !f.reached(&wanted));
        f.act(&hit("read:2"));
        assert!(f.reached(&wanted) && f.reached("presses=2&memory=current"));
        // The two cores the other way round.
        f.act(&press("reset"));
        f.act(&hit("write:2"));
        f.act(&hit("read:1"));
        assert!(f.reached(&wanted));

        let (mut f, wanted) = goal(&lesson, "ping4");
        for core in [1, 0, 1, 0] {
            assert!(!f.reached(&wanted));
            f.act(&hit(&format!("write:{core}")));
        }
        assert!(f.reached(&wanted) && f.reached("transfers=4&invalidations=4&presses=4"));
        // One press more is one too many.
        f.act(&hit("write:1"));
        assert!(!f.reached(&wanted));
        // Two reads cost the goal: after them nothing can move.
        f.act(&press("reset"));
        for part in ["read:1", "read:2", "write:0", "read:1"] {
            f.act(&hit(part));
        }
        assert!(f.reached("transfers=3&presses=4") && !f.reached(&wanted));
        // Of all runs of four presses, exactly those in which every press
        // is made by a core with no valid copy reach the goal.
        let mut ways = 0;
        for code in 0..6u32.pow(4) {
            f.act(&press("reset"));
            let mut line = Mesi::begun(Start::Modified, 3);
            let mut always_invalid = true;
            for (core, write) in presses(code, 4) {
                always_invalid &= !line.states[core].valid();
                if write {
                    line.write(core);
                } else {
                    line.read(core);
                }
                f.act(&hit(&format!(
                    "{}:{core}",
                    if write { "write" } else { "read" }
                )));
            }
            assert_eq!(f.reached(&wanted), always_invalid, "{code}");
            ways += usize::from(always_invalid);
        }
        assert!(ways > 1);
    }

    #[test]
    fn counters_fall_in_the_lines_the_arithmetic_says() {
        let at = |threads, align, line, start| Layout {
            threads,
            align,
            line,
            start,
        };
        // Four counters side by side: one line, and every write in turn
        // finds it elsewhere.
        let near = at(4, 8, 64, 0);
        assert_eq!((near.bytes(), near.padding()), (32, 0));
        assert_eq!(near.lines(), [0]);
        assert_eq!(near.writers(0), [0, 1, 2, 3]);
        assert_eq!(near.transfers(2), 8);
        assert_eq!(near.per_thousand(), 1000.0);
        assert_eq!(near.write_ns(), HOME_NS + TRANSFER_NS);
        // A line each.
        let own = at(4, 64, 64, 0);
        assert_eq!((own.bytes(), own.padding()), (256, 224));
        assert_eq!(own.lines(), [0, 1, 2, 3]);
        assert_eq!((own.per_thousand(), own.write_ns()), (0.0, HOME_NS));
        // 64 bytes apart on 128-byte lines: two to a line.
        let pairs = at(4, 64, 128, 0);
        assert_eq!(pairs.lines(), [0, 1]);
        assert_eq!(
            (pairs.writers(0), pairs.writers(1)),
            (vec![0, 1], vec![2, 3])
        );
        assert_eq!(pairs.per_thousand(), 1000.0);
        let three = at(3, 64, 128, 0);
        assert_eq!(three.writers(1), [2]);
        assert!((three.per_thousand() - 2000.0 / 3.0).abs() < 1e-9);
        let wide = at(4, 128, 128, 0);
        assert_eq!((wide.bytes(), wide.padding()), (512, 480));
        assert_eq!(wide.per_thousand(), 0.0);
        assert_eq!(at(4, 128, 64, 0).lines(), [0, 2, 4, 6]);
        // One thread shares with nobody.
        assert_eq!(at(1, 8, 64, 0).per_thousand(), 0.0);
        // Luck: two unpadded counters on either side of a line boundary.
        let lucky = at(2, 8, 64, 56);
        assert_eq!((lucky.at(0), lucky.at(1)), (56, 64));
        assert_eq!(lucky.lines(), [0, 1]);
        assert_eq!(lucky.per_thousand(), 0.0);
        assert_eq!(at(2, 8, 64, 48).per_thousand(), 1000.0);
        let split = at(4, 8, 64, 56);
        assert_eq!(
            (split.writers(0), split.writers(1)),
            (vec![0], vec![1, 2, 3])
        );
        assert_eq!(split.per_thousand(), 750.0);
        // An aligned array starts where its alignment says.
        assert_eq!(at(4, 64, 64, 56).offset(), 0);
        assert_eq!(at(4, 128, 128, 56).offset(), 0);
        // The count of the simulation is the threads that share their
        // line, whatever the setting; and all of it fits the drawing.
        for threads in 1..=MOST_THREADS {
            for align in ALIGNS {
                for line in LINES {
                    for start in (0..64).step_by(8) {
                        let layout = at(threads, align, line, start);
                        let sharing = (0..threads)
                            .filter(|t| layout.writers(layout.line_of(*t)).len() > 1)
                            .count();
                        let by_hand = 1000.0 * sharing as f64 / f64::from(threads);
                        assert!((layout.per_thousand() - by_hand).abs() < 1e-9);
                        assert!(layout.at(threads - 1) + layout.stride() <= DRAWN);
                        assert_eq!(layout.offset() % align, 0);
                    }
                }
            }
        }

        // The compiler agrees about the sizes.
        #[repr(align(64))]
        struct Padded(#[allow(dead_code)] AtomicU64);
        #[repr(align(128))]
        struct Wide(#[allow(dead_code)] u64);
        assert_eq!((size_of::<Padded>(), align_of::<Padded>()), (64, 64));
        assert_eq!(size_of::<[Padded; 4]>() as u64, own.bytes());
        assert_eq!(size_of::<[Wide; 4]>() as u64, wide.bytes());
        assert_eq!(size_of::<AtomicU64>() as u64, COUNTER);
        assert_eq!(64 / size_of::<AtomicU64>(), 8);
    }

    #[test]
    fn the_counters_figure_reads_its_layout() {
        let mut f = Counters::new(&fig("share-line"));
        assert!(f.reached("threads=4&align=8&line=64&start=0&bytes=32&padding=0&lines=1"));
        assert!(f.reached("transfers=1000"));
        let said = told(&f);
        assert!(said.contains("4 counters of 8 bytes, aligned to 8 bytes"));
        assert!(said.contains("take 32 bytes (0 of padding) in 1 cache line of 64 bytes"));
        assert!(said.contains("line 0 is written by 4 threads"));
        assert!(said.contains("1 000 of every 1 000 writes"));
        assert!(said.contains("about 55 ns a write"));
        let drawn = picture(&f);
        for row in 0..8 {
            assert!(drawn.contains(&format!(">line {row}<")));
        }
        for thread in 0..4 {
            assert!(drawn.contains(&format!(">t{thread}<")));
            assert!(drawn.contains(&format!("lf-c{}", thread + 1)));
        }
        assert!(drawn.contains("4 writers: moves") && !drawn.contains(">padding<"));
        assert!(drawn.contains("4 counters × 8 bytes = 32 bytes, no padding"));
        assert!(drawn.contains("1 000 line transfers per 1 000 writes"));
        // A line each.
        f.act(&choose("align", 1));
        assert!(f.reached("align=64&bytes=256&padding=224&lines=4&transfers=0"));
        let drawn = picture(&f);
        assert_eq!(drawn.matches("1 writer: stays").count(), 4);
        assert_eq!(drawn.matches(">padding<").count(), 4);
        assert!(drawn.contains("4 counters × 64 bytes = 256 bytes, 224 of them padding"));
        assert!(drawn.contains("0 line transfers") && drawn.contains("no line ever leaves"));
        assert!(told(&f).contains("no line has more than one writer"));
        assert!(told(&f).contains("No write ever has to fetch a line"));
        // 128 bytes on 64-byte lines: a line of padding after each.
        f.act(&choose("align", 2));
        assert!(f.reached("bytes=512&padding=480&lines=4&transfers=0"));
        let drawn = picture(&f);
        assert_eq!(drawn.matches("no writer").count(), 4);
        assert_eq!(drawn.matches("1 writer: stays").count(), 4);
        // The same 64-byte alignment on 128-byte lines.
        f.act(&choose("align", 1));
        f.act(&choose("line", 1));
        assert!(f.reached("line=128&lines=2&transfers=1000"));
        let drawn = picture(&f);
        assert!(!drawn.contains(">line 4<") && drawn.contains(">line 3<"));
        assert_eq!(drawn.matches("2 writers: moves").count(), 2);
        assert!(
            told(&f).contains("line 0 is written by 2 threads and line 1 is written by 2 threads")
        );
        // Three threads: one of them has a line alone.
        f.act(&set("threads", 3.0));
        assert!(f.reached("threads=3&transfers=667"));
        assert!(picture(&f).contains("667 line transfers"));
        assert!(told(&f).contains("about 38.3 ns a write"));
        // The caption's experiment: two unpadded counters, moved.
        let mut f = Counters::new(&fig("share-line"));
        f.act(&set("threads", 2.0));
        assert!(f.reached("transfers=1000&bytes=16"));
        f.act(&set("start", 7.0));
        assert!(f.reached("start=56&transfers=0&bytes=16&lines=2"));
        assert!(told(&f).contains("starting at byte 56 of a line"));
        f.act(&set("start", 6.0));
        assert!(f.reached("start=48&transfers=1000"));
        // The start of an aligned array is not the slider's to choose.
        f.act(&choose("align", 1));
        assert!(f.reached("start=0"));
        let Some(Control::Slider { shown, .. }) = f.controls().into_iter().nth(3) else {
            panic!("the fourth control is the start");
        };
        assert!(shown.contains("the alignment decides"));
        // One thread.
        f.act(&set("threads", 1.0));
        assert!(told(&f).contains("1 counter of 8 bytes"));
        // Parameters go to the nearest stop.
        let f = Counters::new(
            &fig("share-line")
                .set("threads", 9)
                .set("align", 100)
                .set("line", 200)
                .set("start", 56),
        );
        assert!(f.reached("threads=4&align=128&line=128&start=0"));
    }

    #[test]
    fn the_goal_of_the_counters_is_reached_by_128_bytes() {
        let lesson = sharing();
        let (mut f, wanted) = goal(&lesson, "mac");
        assert!(!f.reached(&wanted));
        assert!(f.reached("line=128&threads=4&align=8&transfers=1000"));
        // The tempting answer: as many transfers as before.
        f.act(&choose("align", 1));
        assert!(f.reached("transfers=1000&bytes=256") && !f.reached(&wanted));
        // No start of the array helps four counters.
        for start in 0..=7 {
            f.act(&choose("align", 0));
            f.act(&set("start", f64::from(start)));
            assert!(!f.reached(&wanted), "{start}");
        }
        f.act(&choose("align", 2));
        assert!(f.reached(&wanted) && f.reached("bytes=512&padding=480"));
        // Fewer threads, or the other machine, is not what was asked.
        f.act(&set("threads", 2.0));
        assert!(!f.reached(&wanted));
        f.act(&set("threads", 4.0));
        f.act(&choose("line", 0));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn the_grain_model_adds_up() {
        let even = Job {
            cores: 4,
            work: 1,
            overhead: 50,
            uneven: false,
        };
        assert_eq!(even.serial_ns(), 65_536);
        // By hand. One item a task: 65 536 tasks of 51 ns, a quarter of
        // them on each core.
        let tiny = even.run(1);
        assert_eq!((tiny.tasks, tiny.ns), (65_536, 16_384 * 51));
        assert_eq!(tiny.overhead_share(), 50.0 / 51.0);
        assert!(tiny.ns > even.serial_ns());
        // 1 024 items: 64 tasks of 1 074 ns, 16 on each core.
        assert_eq!(even.run(1024).ns, 16 * 1074);
        // A task for each core, then for half of them, then one task.
        assert_eq!(even.run(16_384).ns, 16_384 + 50);
        assert_eq!(even.run(32_768).ns, 32_768 + 50);
        assert_eq!(even.run(65_536).ns, 65_536 + 50);
        assert_eq!(even.run(65_536).tasks, 1);
        assert_eq!(even.curve().len(), 17);
        // A grain that does not divide the items leaves a short task.
        assert_eq!(even.run(60_000).tasks, 2);

        // The last quarter four times as dear: 49 152 + 4 × 16 384.
        let uneven = Job {
            uneven: true,
            ..even
        };
        assert_eq!(uneven.units(0, 49_152), 49_152);
        assert_eq!(uneven.units(49_152, 65_536), 4 * 16_384);
        assert_eq!(uneven.units(40_960, 57_344), 8_192 + 4 * 8_192);
        assert_eq!(uneven.serial_ns(), 114_688);
        // A task for each core: one core has the dear quarter.
        assert_eq!(uneven.run(16_384).ns, 4 * 16_384 + 50);
        // Eight tasks: two cores take two cheap ones each, the other two
        // a cheap one and a dear one.
        assert_eq!(uneven.run(8192).ns, 8242 + 32_818);
        // Sixteen: three cheap and a dear one on every core.
        assert_eq!(uneven.run(4096).ns, 3 * 4146 + 16_434);
        assert_eq!(uneven.run(512).ns, 24 * 562 + 8 * 2098);
        // Nothing beats the work shared out evenly, and one core never
        // beats itself.
        for job in [even, uneven] {
            for run in job.curve() {
                assert!(run.ns * 4 >= job.serial_ns());
                assert!(run.ns * 4 >= run.work_ns + run.overhead_ns);
            }
            let alone = Job { cores: 1, ..job };
            for run in alone.curve() {
                assert_eq!(run.ns, job.serial_ns() + run.overhead_ns);
            }
        }
    }

    #[test]
    fn the_grain_figure_reads_its_point() {
        // The figure of the lesson: one item a task.
        let mut f = Grain::new(&fig("share-grain").set("grain", 0));
        assert!(f.reached("grain=0&work=0&overhead=0&uneven=0&cores=4&tasks=65536"));
        let said = told(&f);
        assert!(said.contains("65 536 items of 1 ns cut into tasks of 1 make 65 536 tasks"));
        assert!(said.contains("handing one out costs 50 ns, which comes to 98% of"));
        assert!(said.contains("4 cores finish in 836 µs, 0.08 times the speed of one thread"));
        assert!(said.contains("which takes 16.4 µs"), "{said}");
        let drawn = picture(&f);
        assert!(drawn.contains("4 cores: 0.08 times one thread"));
        assert!(drawn.contains("65 536 tasks of 1 item · 836 µs · best grain 16.4 µs"));
        assert!(drawn.contains("handing out 98%"));
        assert!(drawn.contains(">836 µs<") && drawn.contains(">10 µs<"));
        assert!(drawn.contains("one thread's time ÷ 4 cores"));
        for mark in ["1", "16", "256", "4 096", "65 536"] {
            assert!(drawn.contains(&format!(">{mark}<")), "{mark}");
        }
        assert!(!f.reached("within=5") && f.reached("speedup_max=0.1"));
        // 1 024 items: within 5% of the best.
        f.act(&set("grain", 10.0));
        assert!(f.reached("tasks=64&within=5&speedup_min=3.8&share_max=5"));
        assert!(told(&f).contains("3.81 times the speed of one thread with no tasks (65.5 µs)"));
        assert!(picture(&f).contains("4 cores: 3.81 times one thread"));
        assert!(picture(&f).contains("64 tasks of 1 024 items · 17.2 µs"));
        // The valley for even items: 1 024 to 16 384 items.
        for power in 0..=GRAINS {
            f.act(&set("grain", f64::from(power)));
            assert_eq!(f.reached("within=5"), (10..=14).contains(&power), "{power}");
        }
        f.act(&set("grain", 14.0));
        assert!(told(&f).contains("no grain on this curve is faster"));
        // Two tasks for four cores: half of them idle.
        f.act(&set("grain", 15.0));
        assert!(picture(&f).contains("work 49.9% · handing out 0.1% · idle 50%"));
        // A dearer hand-out moves the valley's left edge.
        f.act(&choose("overhead", 1));
        f.act(&set("grain", 10.0));
        assert!(!f.reached("within=5"));
        assert!(told(&f).contains("handing one out costs 1 µs"));
        // Dearer items make the same hand-out small.
        f.act(&choose("work", 3));
        assert!(f.reached("within=5&work=3&overhead=1"));
        assert!(told(&f).contains("items of 1 µs"));
        // The largest and the smallest of everything still draws.
        f.act(&choose("overhead", 2));
        f.act(&set("grain", 0.0));
        assert!(picture(&f).contains("handing out"));
        let one = Grain::new(&fig("share-grain").set("cores", 1).set("grain", 16));
        assert!(told(&one).contains("One core finishes") || told(&one).contains("One core finish"));
        assert!(picture(&one).contains("÷ 1 core<"));
        assert!(picture(&one).contains("1 core: 1 times one thread"));
        assert!(picture(&one).contains("1 task of 65 536 items"));
    }

    #[test]
    fn the_goal_of_the_grain_is_a_valley() {
        let lesson = sharing();
        let (mut f, wanted) = goal(&lesson, "grain");
        assert!(!f.reached(&wanted));
        // What the question says: a task for each core gives 1.75.
        assert!(f.reached("grain=14&uneven=1&tasks=4&cores=4"));
        assert!(told(f.as_ref()).contains("1.75 times the speed"));
        assert!(told(f.as_ref()).contains("the last quarter costing 4 times as much"));
        // What the explanation says: 512 to 4 096 items, and 3.97 at best.
        for power in 0..=GRAINS {
            f.act(&set("grain", f64::from(power)));
            assert_eq!(f.reached(&wanted), (9..=12).contains(&power), "{power}");
        }
        f.act(&set("grain", 12.0));
        assert!(f.reached("tasks=16"));
        assert!(told(f.as_ref()).contains("3.97 times the speed"));
        assert!(told(f.as_ref()).contains("no grain on this curve is faster"));
        // One item a task: four cores slower than one thread.
        f.act(&set("grain", 0.0));
        assert!(f.reached("speedup_max=0.99"));
        // With even items the same grain is not asked for.
        f.act(&set("grain", 12.0));
        f.act(&press("uneven"));
        assert!(!f.reached(&wanted) && f.reached("within=5"));
        // The dear quarter holds 4 ÷ 7 of the work.
        assert_eq!(4 * 16_384 * 7, 114_688 * 4);
    }

    #[test]
    fn the_machine_model_bends_where_it_should() {
        let plain = Machine {
            cores: 8,
            twin: true,
            boost: false,
        };
        assert_eq!(plain.hardware(), 16);
        assert_eq!(plain.speedup(1), 1.0);
        assert_eq!(plain.speedup(8), 8.0);
        assert_eq!(plain.speedup(12), 9.0);
        assert_eq!(plain.speedup(16), 10.0);
        assert_eq!(plain.speedup(24), 10.0);
        assert_eq!(plain.placed(4), (4, 0, 0));
        assert_eq!(plain.placed(12), (8, 4, 0));
        assert_eq!(plain.placed(24), (8, 8, 8));
        let single = Machine {
            twin: false,
            ..plain
        };
        assert_eq!((single.hardware(), single.speedup(16)), (8, 8.0));
        assert_eq!(single.placed(16), (8, 0, 8));
        // The clock: 1.25 with one core busy, 1 with all of them.
        let boosted = Machine {
            boost: true,
            ..plain
        };
        assert_eq!(boosted.frequency(1), BOOST);
        assert_eq!(boosted.frequency(8), 1.0);
        assert!((boosted.speedup(8) - 6.4).abs() < 1e-12);
        assert!((boosted.speedup(16) - 8.0).abs() < 1e-12);
        // More threads never do less in this model.
        for cores in 2..=16 {
            for (twin, boost) in [(false, false), (true, false), (false, true), (true, true)] {
                let machine = Machine { cores, twin, boost };
                for n in 1..MOST {
                    assert!(machine.capacity(n + 1) >= machine.capacity(n) - 1e-12);
                    assert!(machine.speedup(n) <= f64::from(n) + 1e-12);
                }
            }
        }
    }

    #[test]
    fn the_threads_figure_reads_its_machine() {
        // The figure of the lesson.
        let mut f = Threads::new(
            &fig("share-threads")
                .set("cores", 8)
                .set("threads", 4)
                .set("smt", 1),
        );
        assert!(f.reached("threads=4&cores=8&smt=1&boost=0&speedup=4&efficiency=100"));
        let said = told(&f);
        assert!(said.contains("4 threads on 8 cores with 2 hardware threads each"));
        assert!(said.contains("4 have a core to themselves"));
        assert!(said.contains("4 times the speed of one thread, an efficiency of 100%"));
        let drawn = picture(&f);
        assert!(drawn.contains(">8 cores<") && drawn.contains(">16 hardware threads<"));
        assert!(drawn.contains("speed-up 4 · efficiency 100%"));
        assert!(drawn.contains("4 with a core each · 0 as a second hardware thread · 0 waiting"));
        // Past the cores, and past the hardware threads.
        f.act(&set("threads", 16.0));
        assert!(f.reached("speedup=10&efficiency=62.5&waiting=0"));
        assert!(told(&f).contains(
            "8 have a core to themselves and 8 run as a second hardware thread, worth 0.25 of a core"
        ));
        assert!(picture(&f).contains("speed-up 10 · efficiency 62.5%"));
        f.act(&set("threads", 24.0));
        assert!(f.reached("speedup=10&waiting=8"));
        assert!(told(&f).contains("8 wait for a turn at any moment"));
        // The caption's last step: the boost at 8 threads.
        f.act(&set("threads", 8.0));
        assert!(f.reached("speedup=8"));
        f.act(&press("boost"));
        assert!(f.reached("boost=1&speedup=6.4&efficiency=80"));
        assert!(
            told(&f)
                .contains("The clock is 1.25 times as fast with one core busy as with all 8 busy")
        );
        // Without second threads the curve is flat after the cores.
        f.act(&press("boost"));
        f.act(&press("smt"));
        f.act(&set("threads", 32.0));
        assert!(f.reached("smt=0&speedup=8&waiting=24"));
        assert!(!picture(&f).contains("hardware threads<"));
        assert!(told(&f).contains("8 cores with 1 hardware thread each"));
        // One thread, and the smallest and largest machines.
        f.act(&set("threads", 1.0));
        assert!(told(&f).contains("1 thread on 8 cores"));
        assert!(told(&f).contains("1 has a core to itself"));
        f.act(&set("cores", 2.0));
        f.act(&set("threads", 3.0));
        assert!(f.reached("cores=2&speedup=2&waiting=1"));
        assert!(told(&f).contains("1 waits for a turn"));
        f.act(&set("cores", 16.0));
        f.act(&press("smt"));
        f.act(&set("threads", 32.0));
        assert!(f.reached("speedup=20&waiting=0"));
        assert!(picture(&f).contains(">32 hardware threads<"));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = sharing();
        assert_eq!(lesson.id, "performance.sharing");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let mut figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        figures.dedup();
        assert_eq!(
            figures,
            ["share-mesi", "share-line", "share-grain", "share-threads"]
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 5));
        // Never more than two text steps in a row, a figure is followed
        // by a question, and the lesson ends on text.
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: floating-point error"));
        // Every figure and every key carries the lesson's prefix or id.
        for q in lesson.questions() {
            assert!(q.id.starts_with("performance.sharing."));
            assert!(!q.hint.is_empty(), "{} has no hint", q.id);
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("share-"));
            }
        }

        // 40 million adds, one in five with a transfer of 50 ns.
        let adds = 2.0 * 20_000_000.0;
        let lost = adds / 5.0 * TRANSFER_NS * 1e-9;
        assert!((asked(&lesson, "lost") - lost).abs() < 1e-12);
        let useful = adds * HOME_NS * 1e-9;
        assert!((useful - 0.2).abs() < 1e-12);
        assert!(((useful + lost) / useful - 3.0).abs() < 1e-9);
        // 64 counters in structs of 128 bytes.
        #[repr(align(128))]
        struct Wide(#[allow(dead_code)] u64);
        let array = size_of::<[Wide; 64]>();
        assert_eq!(array, 8192);
        assert_eq!(
            asked(&lesson, "padding"),
            (array - 64 * size_of::<u64>()) as f64
        );
        assert_eq!(1_000_000 * (128 - 8) / 1_000_000, 120);
        // 50 items of 20 ns for 1 µs of handing out; and the grain for 5%.
        let (work, overhead) = (50.0 * 20.0, 1000.0);
        assert_eq!(
            asked(&lesson, "share"),
            100.0 * overhead / (work + overhead)
        );
        let grain = 950.0;
        assert!((overhead / (grain * 20.0 + overhead) - 0.05).abs() < 1e-12);
        assert_eq!(19.0 * overhead / 20.0, grain);
        // 16 threads on 8 cores with two hardware threads each.
        let server = Machine {
            cores: 8,
            twin: true,
            boost: false,
        };
        assert_eq!(asked(&lesson, "smt16"), server.speedup(16));
        assert_eq!(server.speedup(16) / 16.0, 0.625);
        assert_eq!(server.speedup(24), server.speedup(16));
        // The table, and the row the question changes.
        let times = [(1.0, 96.0), (2.0, 50.0), (4.0, 30.0), (8.0, 24.0)];
        let rows: Vec<(String, String)> = times
            .iter()
            .map(|(n, t)| {
                let speedup = 96.0 / t;
                (
                    format!("{speedup:.2}"),
                    format!("{:.0}%", 100.0 * speedup / n),
                )
            })
            .collect();
        let Some(Step::Text { body }) = lesson
            .steps
            .iter()
            .find(|s| matches!(s, Step::Text { body } if body.contains("threads   time")))
        else {
            panic!("the table is in a text step");
        };
        for ((n, t), (speedup, efficiency)) in times.iter().zip(&rows) {
            let row = format!("{n:7}   {t:2} s   {speedup:>8}   {efficiency:>10}");
            assert!(body.contains(&row), "{row}");
        }
        assert_eq!(asked(&lesson, "eff"), 100.0 * (96.0 / 15.0) / 8.0);
        assert!((96.0_f64 / 15.0 - 6.4).abs() < 1e-12);

        // The run that the task quotes: 3.3 times as long, and two
        // threads slower in total than one.
        let Some(Step::Do { body }) = lesson.steps.iter().find(|s| matches!(s, Step::Do { .. }))
        else {
            panic!("the lesson has a task");
        };
        let printed: Vec<Vec<f64>> = body
            .lines()
            .map(|line| {
                line.split_whitespace()
                    .filter_map(|word| word.parse().ok())
                    .collect()
            })
            .filter(|numbers: &Vec<f64>| numbers.len() == 3)
            .collect();
        assert_eq!(printed, [[1.0, 4.7, 4.7], [2.0, 15.6, 5.0]]);
        let (alone, together) = (printed[0][1], printed[1][1]);
        assert_eq!(format!("{:.1}", together / alone), "3.3");
        assert!(2.0 / together < 1.0 / alone);
        assert_eq!(20_000_000 * (1 + 2), 60_000_000);
        assert!(body.contains("60000000 adds"));

        // The observations that are false sharing.
        let Answer::Multi { options, correct } = &question(&lesson, "signs").answer else {
            panic!("signs is a multi");
        };
        assert_eq!(correct, &[0, 1, 2]);
        assert!(options[2].contains("different offsets") && options[3].contains("same offset"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = sharing();
        let mut all = vec![lesson.summary.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Figure { caption, .. } => all.push(caption.clone()),
                Step::Question(q) => {
                    all.push(q.prompt.clone());
                    all.push(q.explain.clone());
                    all.push(q.hint.clone());
                }
            }
        }
        for text in &all {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining mark in: {text}"
            );
            // A code fence that is opened is closed.
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
        }
        // The figures' own words follow them too.
        let specs = [
            fig("share-mesi"),
            fig("share-mesi").set("start", "modified"),
            fig("share-line"),
            fig("share-grain"),
            fig("share-threads"),
        ];
        for spec in specs {
            let f = figure(&spec).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{}", spec.id);
            assert!(f.controls().len() <= 4, "{}", spec.id);
            let said = told(f.as_ref());
            assert!(said.ends_with('.') && !said.contains('—'), "{said}");
            assert!(!f.draw().contains("NaN"), "{}", spec.id);
        }
        assert!(figure(&fig("share-nothing")).is_none());
    }

    /// Every number a figure draws stays inside its box, whatever the
    /// controls are set to.
    #[test]
    fn the_drawings_stay_in_their_boxes() {
        fn check(f: &dyn Figure, what: &str) {
            let (width, height) = f.size();
            let drawn = f.draw();
            assert!(!drawn.contains("NaN") && !drawn.contains("inf"), "{what}");
            for attribute in ["x", "y", "x1", "x2", "y1", "y2", "cx", "cy"] {
                let limit = if attribute.contains('y') {
                    height
                } else {
                    width
                };
                let key = format!(" {attribute}=\"");
                for part in drawn.split(&key).skip(1) {
                    let value: f64 = part
                        .split('"')
                        .next()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or_else(|| panic!("{what}: a bad {attribute}"));
                    assert!(
                        (0.0..=f64::from(limit)).contains(&value),
                        "{what}: {attribute} = {value}"
                    );
                }
            }
        }
        for cores in [2, 3] {
            for code in 0..6u32.pow(3) {
                let mut f = Mesi::new(&fig("share-mesi").set("cores", cores));
                for (core, write) in presses(code, 3) {
                    f.act(&hit(&format!(
                        "{}:{core}",
                        if write { "write" } else { "read" }
                    )));
                }
                check(&f, "share-mesi");
            }
        }
        for threads in 1..=MOST_THREADS {
            for align in 0..ALIGNS.len() {
                for line in 0..LINES.len() {
                    for start in 0..=7 {
                        let mut f = Counters::new(&fig("share-line"));
                        f.act(&set("threads", f64::from(threads)));
                        f.act(&choose("align", align));
                        f.act(&choose("line", line));
                        f.act(&set("start", f64::from(start)));
                        check(&f, "share-line");
                        assert!(told(&f).ends_with('.'));
                    }
                }
            }
        }
        for cores in [1, 3, 4, 16] {
            for work in 0..WORKS.len() {
                for overhead in 0..OVERHEADS.len() {
                    for uneven in [0, 1] {
                        let mut f = Grain::new(
                            &fig("share-grain")
                                .set("cores", cores)
                                .set("work", work)
                                .set("overhead", overhead)
                                .set("uneven", uneven),
                        );
                        for power in 0..=GRAINS {
                            f.act(&set("grain", f64::from(power)));
                            check(&f, "share-grain");
                        }
                    }
                }
            }
        }
        for cores in 2..=16 {
            for (twin, boost) in [(false, false), (true, false), (false, true), (true, true)] {
                let mut f = Threads::new(&fig("share-threads").set("cores", cores));
                if twin {
                    f.act(&press("smt"));
                }
                if boost {
                    f.act(&press("boost"));
                }
                for threads in [1, 2, cores, 2 * cores, MOST] {
                    f.act(&set("threads", f64::from(threads)));
                    check(&f, "share-threads");
                }
            }
        }
    }
}
