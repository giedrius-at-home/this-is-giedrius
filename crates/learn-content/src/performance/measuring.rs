//! Lesson 1: measuring without fooling yourself.
//!
//! Its figures: a measurement turned into nanoseconds and cycles per
//! element with a verdict on whether it can be true, one benchmark run
//! again and again on a noisy machine, two versions compared over a
//! session in which the machine heats up, and the share of fanned-out
//! requests that meet a backend's slow tail.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![measuring()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "meas-units" => Box::new(Units::new(spec)),
        "meas-runs" => Box::new(Runs::new(spec)),
        "meas-compare" => Box::new(Compare::new(spec)),
        "meas-tail" => Box::new(Tail::new(spec)),
        _ => return None,
    })
}

fn measuring() -> Lesson {
    Lesson::new("performance", "measuring", "Measuring without fooling yourself", 22)
        .summary("Time a program so that the number means something: choose the clock, keep the compiler from deleting the work, turn the result into cycles per element, and say from the spread of the runs how sure you are.")
        .text(
            "A performance claim is a number: this loop takes 80 ms, the new version is 12% faster. The rest of this course rests on such numbers, and a number can be wrong without any visible mistake. The clock measured something else. The compiler removed the work. One lucky run was taken for the truth. Two versions were compared on a machine that changed in between. This lesson is the method that guards against each.

Start with the coarsest tool. `time` runs a command and prints three times:

```bash
time ./train_step
```

```
real    0m4.210s
user    0m7.930s
sys     0m0.310s
```

- **`real`** is **wall-clock time**: what a clock on the wall measured from the start to the exit.
- **`user`** is **CPU time** spent in the program's own code, added up over all its threads.
- **`sys`** is CPU time the kernel spent on its behalf, in system calls and page faults.

The two CPU times are the `utime` and `stime` counters you read from `/proc` in Fluent Linux. Compare them with `real`. Here user + sys = 8.24 s of CPU time in 4.21 s of wall time: 8.24 ÷ 4.21 ≈ 1.96, so nearly two cores were busy from start to end. When user + sys is far *below* real, the program spent the difference not running: waiting for a disk, the network, a lock, or for a core that another process held. `time sleep 1` shows one second of `real` and a few milliseconds of the other two.

Which of them you want depends on the question. Wall time is what a user or a training schedule feels. CPU time is what the code cost. Making a loop faster moves `user`; an input pipeline that waits for storage shows only in `real`.

> In bash, `time` is part of the shell and prints the three lines above. zsh, the default shell on macOS, prints one line: `./train_step  7.93s user 0.31s system 195% cpu 4.210 total`.",
        )
        .text(
            r#"Inside a program you time a region yourself, and the first choice is the clock. The **wall clock** (`CLOCK_REALTIME`, behind Python's `time.time()` and Rust's `SystemTime`) answers the question of what time it is, and it can be set: when the machine corrects its time over the network, the clock can step in the middle of your measurement. For an interval use the **monotonic clock** (`CLOCK_MONOTONIC`), which only counts forwards: `Instant::now()` in Rust, `time.perf_counter()` in Python.

Reading it is cheap, because `clock_gettime` goes through the vDSO (the system calls lesson) and never enters the kernel. But cheap is not free, and the clock is not infinitely fine. This program finds both numbers:

```rust
use std::time::Instant;

fn main() {
    // The smallest step the clock was seen to take.
    let mut step = u128::MAX;
    for _ in 0..1_000_000 {
        let a = Instant::now();
        let b = Instant::now();
        let d = (b - a).as_nanos();
        if d > 0 && d < step {
            step = d;
        }
    }
    // What one reading costs: ten million readings, timed as a whole.
    let n = 10_000_000u32;
    let start = Instant::now();
    let mut last = start;
    for _ in 0..n {
        last = Instant::now();
    }
    let per = (last - start).as_nanos() as f64 / f64::from(n);
    println!("smallest step: {step} ns, one reading: {per:.1} ns");
}
```

```bash
rustc -O clock.rs && ./clock
```

On the server it printed a smallest step of 40 ns, and about 40 ns for one reading (a timing on a shared machine: yours will differ). The kernel gives the clock's resolution as 1 ns, but the clock is computed from a hardware counter, and steps of 40 ns are what a counter ticking 25 million times a second gives.

So one pair of readings cannot time a call that takes 5 ns: the clock's own cost and its step are several times the thing measured. Put the call in a loop inside one timed region and divide. For a 40 ns step to be at most 1% of the region, the region must last 4 000 ns, which is 800 calls of 5 ns. Benchmark harnesses choose that count for you, by raising it until the region is long enough.

Dividing also gives the first unit that means something. A total of 1.3 s says nothing until you know what was done in it. Report one of these:

- **ns per element**: the time ÷ the elements processed.
- **cycles per element**: ns per element × the clock frequency in GHz, because a GHz is one cycle per nanosecond. Cycles are the processor's own currency: an integer add takes one, a floating-point add a few, and a load that misses every cache a few hundred, so a count in cycles can be checked against the hardware.
- **bytes per second**: elements per second × the bytes in each. This is the unit to set beside a disk's or a memory's speed."#,
        )
        .about(
            "cycles",
            "A loop over 2 000 000 elements takes 1.6 ms on a core running at 2.5 GHz. How many cycles does it spend per element?",
            2.0,
            0.05,
            "cycles",
            "1.6 ms is 1 600 000 ns, and 1 600 000 ÷ 2 000 000 = 0.8 ns per element. At 2.5 GHz the core runs 2.5 cycles every nanosecond, so 0.8 × 2.5 = 2 cycles per element.

Two cycles is a number you can judge: room for a load, an operation and a store on a core that runs several instructions per cycle. Had the answer been 200 cycles, you would look for a cache miss or a system call in every iteration. Had it been 0.02, you would look for a bug in the benchmark, which is the next step.",
        )
        .hint("First ns per element: 1.6 ms is 1 600 000 ns. Then multiply by the cycles in a nanosecond.")
        .text(
            r#"The second way to measure the wrong thing is to let the compiler remove it. An optimising compiler deletes work whose result is never used (**dead code**), and computes at compile time whatever follows from constants (**constant folding**). A benchmark is, by its nature, a computation whose result nobody uses.

```rust
use std::time::Instant;

fn main() {
    let n = 10_000_000usize;
    let data: Vec<f64> = (0..n).map(|i| i as f64).collect();

    let start = Instant::now();
    let total: f64 = data.iter().sum();
    let t = start.elapsed();

    println!("{t:?} in all, {:.3} ns per element", t.as_nanos() as f64 / n as f64);
}
```

Built with `rustc -O` on the server, the compiler gave a warning, and the program then printed one line:

```
warning: unused variable: `total`
```

```
80ns in all, 0.000 ns per element
```

Ten million additions in 80 ns, two steps of the clock. Nothing was summed: `total` is never read, so the loop is gone. The cure is `std::hint::black_box`, a function that returns its argument and that the optimiser is asked to treat as if it could do anything with it:

```rust
use std::hint::black_box;
```

```rust
    let total: f64 = black_box(&data).iter().sum();
    black_box(total);
```

Around an input it hides what the compiler knows about the value, so nothing can be folded. Around a result it counts as a use, so the work stays. With the two calls the same program printed `8.192577ms in all, 0.819 ns per element` on the server (again: a timing, yours will differ).

The check that catches a deleted benchmark needs no knowledge of the compiler: turn the answer into cycles. On a 3 GHz core, 0.819 ns is about 2.5 cycles per element, which is believable for one floating-point add each. **Less than one cycle per element** means that the core handled several elements per cycle (several instructions at once, or SIMD, later in this course), or that the work was not done. Far less than one, and it was not done.

> `black_box` is a best effort, as its documentation says, and it does not stop a clever rewrite. A loop adding i × i for every i below n, with `black_box` around both n and the result, still finished within two steps of the clock on the server for n = 100 million: the compiler had replaced the loop by a formula. The same check catches it.

The mistake has a GPU form as well. PyTorch's CUDA operations return as soon as the work is queued on the GPU, so a timer around `y = model(x)` measures the queueing. Call `torch.cuda.synchronize()` before each reading of the clock."#,
        )
        .figure(
            fig("meas-units").set("us", 10_000),
            "A measurement turned into units. It starts as a benchmark result that looks fine at first sight: 100 million elements in 10 ms on a 3.0 GHz core. Move the time, and see where the verdict changes.",
        )
        .goal(
            "predict",
            "Predict before you measure. A loop adds 100 million `f64` values into one sum on a 3.0 GHz core. Each add has to wait for the one before it, and an add takes 3 cycles. Set the figure to the time this run should take.",
            fig("meas-units").set("us", 10_000),
            "elements=100000000&ghz=3&cycles=3",
            "100 000 000 elements × 3 cycles = 300 million cycles, and the core runs 3 000 million cycles a second: 0.1 s, so 100 ms, or 1 ns per element.

Now a measurement has something to be compared with. If the benchmark reports 10 ms, it claims 0.3 cycles per element, and you check for a deleted loop before you celebrate. If it reports 1 s, that is 30 cycles per element: ten times the prediction, so something you did not think of is in the loop, and the usual suspects are a debug build or a cache miss per element. Either way the surprise is the useful part, and you only get it if you predicted first.",
        )
        .hint("Cycles in all = elements × 3. The core runs 3.0 × 10⁹ cycles a second.")
        .number(
            "gbs",
            "A query engine's filter scans a column of `i64` values at 500 million values a second on one core. How many GB/s of the column is that? (1 GB = 10⁹ bytes.)",
            4.0,
            "GB/s",
            "An `i64` is 8 bytes: 500 000 000 × 8 = 4 000 000 000 bytes a second, 4 GB/s.

In this unit the filter can be set beside the hardware. One core can pull roughly 10 GB/s or more out of RAM, so the filter is not yet limited by memory, and a faster comparison would still pay off. A fast NVMe drive delivers a few GB/s, so if the column comes straight from disk the drive is about as fast as the filter, and a second core of filtering would gain little. Values per second could not have told you either.",
        )
        .hint("How many bytes is one `i64`?")
        .text(
            "Run the repaired benchmark five times and you get five different numbers. Nothing is broken: the program is the same each time, the machine is not. What moves a measurement:

- **Warm-up.** The first run reads the program and its data from disk; later runs find them in the page cache (the memory lesson). Inside a run, the first pass over the data fills the processor's caches and trains its branch predictor, and a core that was idle takes a moment to raise its clock frequency. The first run, and the first iterations of any run, are slower than the steady state.
- **Other processes.** Anything else that is runnable takes a core for a time slice, and pushes your data out of the caches while it is there. On a virtual machine the hypervisor does the same to the whole machine: that is the `steal` column of `/proc/stat`, `st` in `top`. It is above zero on the server.
- **Frequency and heat.** A laptop may run slower on battery, and runs slower once it is hot (**thermal throttling**), so a benchmark that runs for a minute can end slower than it began. An Apple silicon Mac also has two kinds of core, and a run that lands on an efficiency core takes much longer.
- **Where things landed in memory.** The kernel puts the stack, the heap and the libraries at random addresses on every run, so data falls differently on cache lines and cache sets. Even the size of the environment variables shifts the stack. Mytkowicz and his co-authors showed in 2009, in a paper called \"Producing wrong data without doing anything obviously wrong!\", that this alone could decide whether `-O3` looked faster or slower than `-O2`.

Notice the direction. Most of these only make a run *slower* than the code could go. The exceptions are the last two kinds: a lucky layout, or a core still cool enough to boost, can make a run faster than usual.",
        )
        .text(
            "So a measurement is not a number but a **distribution**: run it n times and describe what came out.

- The **minimum** is the run that was disturbed least. For a deterministic, CPU-bound kernel (the same input, no I/O, no allocation in the loop) every disturbance adds time, so the minimum is the best estimate of what the code itself costs, and more runs only bring it closer.
- The **median** is the middle run: half were faster. Use it when the variation belongs to the thing measured: a program that does I/O, allocates, collects garbage or takes paths that depend on its data. A typical run is then the honest answer, and the minimum would describe a lucky one.
- The **mean** is the sum ÷ n. One run that was hit by a backup job drags it up, however many good runs stand beside it. The median hardly moves.
- **Percentiles** describe the slow end: the 99th percentile, p99, is the time that 99% of the runs stay under.

How far can you trust a mean of n runs? Take the **standard deviation** s of the runs, their typical distance from the mean. The mean of n runs is steadier than one run by a factor of √n:

```
standard error       = s ÷ √n
rough 95% interval   = mean ± 2 × s ÷ √n
```

Repeat the whole experiment many times, building an interval each time, and about 19 intervals in 20 contain the true mean: the time the program takes on this machine, averaged over its noise. (The rule is rough for a handful of runs and for lopsided distributions.) The √n is the expensive part: to halve the interval you need **four times** the runs.",
        )
        .figure(
            fig("meas-runs").set("noise", 4),
            "One program, timed again and again on a noisy machine. Undisturbed it would take 200 ms; each dot is one run. Run more, and watch which numbers settle and which keep moving. Then let another job take the core now and then.",
        )
        .goal(
            "tight",
            "Bring the interval's half-width under 1% of the median.",
            fig("meas-runs").set("noise", 4),
            "half_max=1",
            "There are two ways, and they do not cost the same.

More runs: at 4% noise, five runs give an interval of ± 4.67% of the median, and it first drops under 1% at 50 runs. That is ten times the work.

A quieter machine: at 1% noise, 10 runs are enough. On a real machine that means closing the browser, plugging the laptop in, or using a server that nobody else is on, and it is nearly always cheaper than more runs.

Now look at what the interval is around. After 50 runs at 4% noise the mean is 208.0 ± 1.9 ms. Undisturbed, the program takes 200 ms, which is far outside that interval. Nothing is wrong: the mean is a precise estimate of what a run takes *on this noisy machine*. The minimum, 200.0 ms, is the estimate of what the code costs. A narrow interval says that the mean is steady, not that the mean answers your question.",
        )
        .hint("There are two ways: more runs, or a quieter machine. Which is cheaper?")
        .number(
            "runs",
            "Ten runs of a benchmark give a mean of 250 ms and a standard deviation s of 10 ms. You want the rough 95% interval to be ± 2.5 ms, 1% of the mean. How many runs do you need, if s stays at 10 ms?",
            64.0,
            "runs",
            "The half-width is 2 × s ÷ √n. Set 2 × 10 ÷ √n = 2.5: √n = 8, so n = 64.

With the ten runs you have, the interval is 2 × 10 ÷ √10 = ± 6.3 ms. Getting to ± 2.5 ms makes it 2.53 times narrower and costs 6.4 times the runs, because 2.53² = 6.4. If the benchmark takes a minute, that is an hour. This is why the first thing to try is a smaller s: the same ten runs on a machine with half the noise give half the interval for nothing.",
        )
        .hint("Half-width = 2 × s ÷ √n. Solve for √n first.")
        .choice(
            "stat",
            "You time a pure function over a fixed array: no I/O, no allocation, the same work on every run. The server is shared, and other jobs took the core during a few of your 30 runs. Which number is the best estimate of what the function itself costs?",
            &[
                "The mean of the 30 runs",
                "The median",
                "The minimum",
                "The 99th percentile",
            ],
            2,
            "The minimum. Every disturbance from other work on the machine adds time and none takes any away, so when the work is the same on every run, the fastest run is the one closest to the function's own cost. In the figure, another job hit 3 of the 30 runs. They lift the mean from 209.6 to 219.5 ms. The median moves from 208.4 to 209.6 ms. The minimum stays at 200.2 ms, next to the undisturbed 200 (switch the other job off and on to see it).

The median is the tempting answer, and it is the right one when the variation belongs to the program: I/O, allocation, paths that depend on the data. Then a typical run is the honest number and the minimum describes a lucky one. The 99th percentile answers another question, how bad the slow runs are, which is the one a service has to ask.",
        )
        .with(fig("meas-runs").set("noise", 4).set("runs", 30).set("outliers", 1))
        .text(
            "Most measurements are comparisons: is version B faster than version A? Each has a distribution, so compare intervals, never two single runs. If A comes out at 200 ± 3 ms and B at 196 ± 3 ms, the intervals overlap, and the runs do not show a difference. That is not proof that the two are equal. It says you cannot tell yet, and the remedy is more runs or less noise. When the intervals stand clear of each other, report the difference together with them. That is a strict test: a difference is already shown when it exceeds 2 × √(SE_A² + SE_B²), which for two equal intervals is about 0.7 of their half-widths added together, so a slight overlap can still be a real difference.

An interval covers only the noise that varies from run to run. It cannot see a **bias**: something that pushes all of A's runs one way and all of B's the other. The commonest one is time. Run A ten times and then B ten times, and A met the cold caches while B found them warm: B wins without being faster. Or the laptop heated up in between, and B loses without being slower. A bias does not shrink with more runs. More runs give a narrower interval around the wrong number.

Two habits remove it:

- **Warm up.** Run each version a few times first and throw those runs away.
- **Interleave.** A B A B A B, not A A A B B B. Whatever the machine does during the session, both versions get the same share of it.",
        )
        .figure(
            fig("meas-compare"),
            "Versions A and B, timed on a laptop that heats up during the session and slows by up to 10%. The strip on top is the session: which version ran when, and how slow the machine had become by then. B's true speed-up is yours to set. Change the order, and watch which version gets the cool machine.",
        )
        .goal(
            "fooled",
            "A and B are the same program: B's true speed-up is 0%. Make the benchmark declare that they differ.",
            fig("meas-compare"),
            "fooled=1",
            "Run all of A first. A gets the cool machine and B the hot one: with 5 runs of each, A takes 201.1 ± 3.3 ms and B 208.7 ± 1.5 ms, the intervals are apart, and the verdict is that B is 3.8% slower. Every number on the screen is honest. The experiment is not.

Raise the runs to 40 of each: the intervals narrow and the verdict stays, 3.5% slower, now with more confidence. A bias does not average out.

Then take the same runs in turn. Both versions meet the same machine, and the intervals overlap at every number of runs. They are also wider, because the heating is now inside each version's spread, where the interval can see it.

The same mistake in the other direction is the common one: B runs second, on caches that A warmed, and a change that does nothing is reported as a speed-up.",
        )
        .hint("Which version should get the cool machine?")
        .goal(
            "establish",
            "Here B really is 3% faster, and this session fails to show it. Change the experiment, not B, until the verdict is that B is faster.",
            fig("meas-compare").set("gain", 3).set("noise", 2).set("order", "seq").set("each", 10),
            "gain=3&verdict=faster",
            "As the session stands, the hot machine cancels B's 3%: B runs second, takes 206.4 ms against A's 204.4 ms, and looks 1% *slower*. More runs do not rescue it: at 40 of each the two means are half a millisecond apart.

Take A and B in turn and the difference comes back: 1.8% at 10 runs of each, where the intervals still overlap, and 3.3% at 15, where they stand apart. Removing the bias was not enough by itself. The intervals also had to shrink until their two half-widths together were smaller than the difference, the strict form of the test.

Switching the heating off works too, in either order, from 15 runs of each. That is the same comparison on a machine that holds its speed: a server in place of a laptop.

So a small difference needs both: no bias, and enough runs. And 3% is small. Most of what this course does to a loop is worth far more, and you will see it in one run. The care is for the changes that are worth a few percent each.",
        )
        .hint("First remove the bias, then look at the width of the intervals.")
        .text(
            r#"You rarely write the loop of runs yourself. Three tools do the repeating and the statistics.

**`hyperfine`** times whole commands (`sudo apt install hyperfine`, or `brew install hyperfine` on the Mac):

```bash
hyperfine --warmup 3 './sum_v1 data.bin' './sum_v2 data.bin'
```

```
Benchmark 1: ./sum_v1 data.bin
  Time (mean ± σ):     412.6 ms ±   5.1 ms    [User: 398.2 ms, System: 13.1 ms]
  Range (min … max):   406.3 ms … 423.9 ms    10 runs

Benchmark 2: ./sum_v2 data.bin
  Time (mean ± σ):     371.9 ms ±   4.4 ms    [User: 357.0 ms, System: 13.6 ms]
  Range (min … max):   366.1 ms … 381.2 ms    10 runs

Summary
  ./sum_v2 data.bin ran
    1.11 ± 0.02 times faster than ./sum_v1 data.bin
```

`--warmup 3` runs each command three times before the runs that count. The ± is the standard deviation σ of the runs, not the standard error: for the interval of the mean, divide by √10 and double. It gives the minimum and the user and system time as well, so everything in this lesson is on the screen.

**Criterion** is the usual harness for functions inside a Rust crate. Stable Rust has no benchmark harness of its own, so it is a dependency (`criterion` under `[dev-dependencies]`, and a `[[bench]]` section with `name = "sum"` and `harness = false` in `Cargo.toml`). The benchmark goes in `benches/sum.rs`:

```rust
use std::hint::black_box;

use criterion::{criterion_group, criterion_main, Criterion};

fn bench_sum(c: &mut Criterion) {
    let data: Vec<f64> = (0..1_000_000).map(|i| i as f64).collect();
    c.bench_function("sum", |b| {
        b.iter(|| black_box(&data).iter().sum::<f64>())
    });
}

criterion_group!(benches, bench_sum);
criterion_main!(benches);
```

`cargo bench` builds it optimised, warms up, chooses how many calls go into one timed region, and prints a line such as `time:   [818.72 µs 820.15 µs 821.79 µs]`: the estimate in the middle, between the two ends of a 95% interval. On the next run it also says whether the time changed, and by how much. `b.iter` passes the closure's result through `black_box` for you.

**`perf stat -r 5 ./prog`** runs a program five times and gives the mean of its time and, after `+-`, the standard error of that mean (not the standard deviation of the runs: double it for the rough interval), and of whatever counters the machine lets it read. Its last line on the server, for the sum above:

```
       0.016016337 +- 0.000030912 seconds time elapsed  ( +-  0.19% )
```

The next lesson is about the lines above that one.

Python has the same in its standard library. `python3 -m timeit 'sum(range(1000))'` printed `10000 loops, best of 5: 12.2 usec per loop` on the server: it chose the loop count, repeated the region five times, and reported the minimum, for the reason you now know. IPython's `%timeit` reports a mean ± a standard deviation over 7 runs instead.

Whatever tool you use, a result is only worth passing on with what is needed to repeat it: the **machine** (processor, cores, memory, and for a laptop whether it was plugged in), the **compiler** with its version and flags, the **input sizes**, **what was timed** (wall or CPU time, which region, warm or cold), the **number of runs**, and the **statistic with its spread**. "About 2× faster on my machine" is none of these."#,
        )
        .text(
            "One case turns the choice of statistic round: a service. Nobody waits for the typical request, each user waits for their own. So latency is reported in percentiles (p50, p95, p99, p99.9), and the slow end, the **tail**, gets the attention. It has the same causes as before, with queueing and garbage collection added.

The tail matters more than its size suggests as soon as requests **fan out**. A search or a recommendation asks many backends at once, each holding a shard of the index or of the features, and has to wait for the slowest answer. Say a call to one backend is slower than its p99 one time in a hundred. A request that needs 100 of those calls finds every one of them fast with probability 0.99¹⁰⁰, and meets at least one slow call with probability 1 − 0.99¹⁰⁰.

Dean and Barroso made this argument in \"The Tail at Scale\" (2013): in a large system, the rare slow call is what the user usually gets.",
        )
        .about(
            "tail",
            "Work it out before the figure shows you. A backend call is slower than its p99 with probability 1%. A request fans out to 100 such calls and waits for all of them. What percentage of requests wait for at least one slow call?",
            63.0,
            1.0,
            "%",
            "All 100 calls are fast with probability 0.99¹⁰⁰ ≈ 0.366, so at least one is slow with probability 1 − 0.366 = 0.634: about 63%.

The tempting answers are 1%, which is the share of slow *calls*, and 100%, from adding 1% a hundred times. Adding is nearly right for a few calls (two calls: 1.99%) and wrong for many, because the calls that are slow together get counted twice. Multiply the chances of being fast instead. To estimate 0.99¹⁰⁰ without a calculator: (1 − 1/n)ⁿ is close to 1/e ≈ 0.37.",
        )
        .hint("What is the probability that all 100 are fast? The calls are independent.")
        .figure(
            fig("meas-tail").set("calls", 100),
            "200 requests, each waiting for all of its backend calls. A square is filled when at least one of its calls was slow. The curve is the formula; the squares are a simulation, so their count is a sample of it.",
        )
        .goal(
            "half",
            "A backend call is slow 1% of the time. Find the smallest fan-out at which more than half of all requests meet a slow call.",
            fig("meas-tail").set("calls", 10),
            "p=1&calls=69",
            "More than half are slow when 0.99ⁿ falls under 0.5: n > ln 0.5 ÷ ln 0.99 = 68.97, so 69 calls. A fan-out of 69 is ordinary for a service with a sharded index, and then the backend's p99 is the *median* experience of the service's users.

Look at what helps. Making the backend's typical call faster does nothing to this number. Fewer calls per request help. A shorter tail helps a great deal: switch to a call that is slow 0.1% of the time, and it takes 693 calls before half the requests suffer. The paper's own remedy is the hedged request: when a call has not answered by the time most do, send a second copy to another replica and take whichever returns first.

Notice also that the filled squares do not match the formula exactly: 200 requests are a sample, as your benchmark runs were.",
        )
        .hint("Step the fan-out up one call at a time near the 50% line and read the share.")
        .text(
            "**What you can do now**

- Read `real`, `user` and `sys`, and say whether a program computed or waited.
- Time a region with the monotonic clock, and make it long enough that the clock's step and cost do not matter.
- Keep the compiler from deleting a benchmark with `black_box`, and catch a deleted one by turning the result into cycles per element.
- Describe a set of runs by its minimum, its median and its spread, and work out a standard error and the runs an interval needs.
- Compare two versions with warm-up and interleaving, and say when a difference has been shown.
- Work out what a backend's tail does to a request that fans out.
- State what a result needs before someone else can repeat it.

Next: where the time goes, with `perf`, hardware counters and flame graphs.",
        )
}

// Helpers.

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A value to about three figures: "0.0003", "2.5", "30", "1 000".
fn sig(value: f64) -> String {
    if value.is_nan() || value <= 0.0 {
        "0".to_owned()
    } else if value >= 100.0 {
        grouped(value.round() as u128)
    } else if value >= 10.0 {
        tidy(value, 1)
    } else if value >= 1.0 {
        tidy(value, 2)
    } else {
        let places = (2.0 - value.log10().floor()).clamp(0.0, 9.0) as usize;
        tidy(value, places)
    }
}

/// A time in ms to one decimal: "200.0".
fn ms(value: f64) -> String {
    format!("{value:.1}")
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// Whether `value` is the number `want` names, to one part in a thousand.
fn near(value: f64, want: &str) -> bool {
    want.parse::<f64>()
        .is_ok_and(|want| (value - want).abs() <= want.abs().max(1.0) * 1e-3)
}

/// A whole number with its digits raised: 100 gives "¹⁰⁰".
fn raised(n: u32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    n.to_string()
        .chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| DIGITS[d as usize])
        .collect()
}

/// A number evenly spread over (0, 1) that `key` fixes: the figures'
/// stand-in for chance (the mixing steps of SplitMix64).
fn unit(key: u64) -> f64 {
    let mut x = key.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    ((x >> 11) as f64 + 0.5) / 9_007_199_254_740_992.0
}

/// A number from a bell shape with mean 0 and standard deviation 1 that
/// `key` fixes (four even numbers added up; it uses `key` to `key` + 3).
fn bell(key: u64) -> f64 {
    let sum: f64 = (0..4).map(|j| unit(key + j)).sum();
    (sum - 2.0) * 3f64.sqrt()
}

/// What a set of runs comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub n: usize,
    pub min: f64,
    pub median: f64,
    pub mean: f64,
    /// The sample standard deviation (n − 1 below the line).
    pub sd: f64,
}

impl Summary {
    pub fn of(runs: &[f64]) -> Self {
        let n = runs.len();
        if n == 0 {
            return Self {
                n,
                min: 0.0,
                median: 0.0,
                mean: 0.0,
                sd: 0.0,
            };
        }
        let mut sorted = runs.to_vec();
        sorted.sort_by(f64::total_cmp);
        let median = if n % 2 == 1 {
            sorted[n / 2]
        } else {
            (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
        };
        let mean = runs.iter().sum::<f64>() / n as f64;
        let sd = if n < 2 {
            0.0
        } else {
            (runs.iter().map(|t| (t - mean).powi(2)).sum::<f64>() / (n - 1) as f64).sqrt()
        };
        Self {
            n,
            min: sorted[0],
            median,
            mean,
            sd,
        }
    }

    /// The standard error of the mean: s ÷ √n.
    pub fn error(&self) -> f64 {
        if self.n == 0 {
            0.0
        } else {
            self.sd / (self.n as f64).sqrt()
        }
    }

    /// Half the width of the rough 95% interval: 2 × s ÷ √n.
    pub fn half(&self) -> f64 {
        2.0 * self.error()
    }
}

/// Round values to label an axis from `lo` to `hi` with: about five.
fn ticks(lo: f64, hi: f64) -> Vec<f64> {
    let rough = (hi - lo) / 5.0;
    if rough.is_nan() || rough <= 0.0 {
        return vec![lo];
    }
    let power = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * power)
        .find(|step| *step >= rough)
        .unwrap_or(power * 10.0);
    let mut out = Vec::new();
    let mut at = (lo / step).ceil() * step;
    while at <= hi + step * 1e-9 && out.len() < 12 {
        out.push(at);
        at += step;
    }
    out
}

/// Dots at the positions `points` (x and class) on a strip whose lowest
/// row sits at `base`: a dot that would cover another goes above it, up
/// to `rows` high.
fn stack(svg: &mut Svg, points: &[(f64, &str)], base: f64, rows: usize, r: f64) {
    let pitch = 2.0 * r + 0.6;
    let mut filled: BTreeMap<i64, usize> = BTreeMap::new();
    for (x, class) in points {
        let bin = (x / pitch).floor() as i64;
        let row = filled.entry(bin).or_default();
        let level = (*row).min(rows.saturating_sub(1));
        *row += 1;
        svg.circle(
            ((bin as f64 + 0.5) * pitch, base - level as f64 * pitch),
            r,
            class,
        );
    }
}

// A measurement in units that can be checked.

/// What a count of cycles per element can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// One cycle or more: one element at a time can do it.
    Scalar,
    /// Under one cycle: several elements per instruction, or less work
    /// than was thought.
    Check,
    /// So far under one cycle that no processor does it.
    Gone,
}

impl Verdict {
    /// Under this many cycles per element (more than 200 elements a
    /// cycle), nothing explains the number but missing work: the widest
    /// registers hold 64 one-byte elements, and a core starts two or
    /// three such instructions a cycle.
    const FLOOR: f64 = 0.005;

    pub fn of(cycles: f64) -> Self {
        if cycles >= 1.0 {
            Self::Scalar
        } else if cycles >= Self::FLOOR {
            Self::Check
        } else {
            Self::Gone
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Scalar => "scalar",
            Self::Check => "check",
            Self::Gone => "gone",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Scalar => "At least one cycle per element: plausible for scalar code.",
            Self::Check => "Less than one cycle per element: check what was measured.",
            Self::Gone => "No core handles 200 elements a cycle: the work was not done.",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Scalar => "lf-good",
            Self::Check => "lf-warn",
            Self::Gone => "lf-bad",
        }
    }
}

/// A time in nanoseconds as people say it: "10 ms", "2 µs", "5 s".
fn span(ns: f64) -> String {
    if ns >= 1e9 {
        format!("{} s", tidy(ns / 1e9, 2))
    } else if ns >= 1e6 {
        format!("{} ms", tidy(ns / 1e6, 2))
    } else {
        format!("{} µs", tidy(ns / 1e3, 2))
    }
}

/// A large count in words: "10 billion", "500 thousand".
fn said(count: f64) -> String {
    for (size, name) in [
        (1e15, "quadrillion"),
        (1e12, "trillion"),
        (1e9, "billion"),
        (1e6, "million"),
        (1e3, "thousand"),
    ] {
        if count >= size {
            return format!("{} {name}", tidy(count / size, 1));
        }
    }
    tidy(count, 0)
}

/// A measured time, the elements it covered and the core's frequency,
/// turned into nanoseconds, cycles and bytes.
#[derive(Clone, Debug)]
pub struct Units {
    /// Which stop of the time ladder (1, 2, 5, 10, … from 1 µs to 10 s).
    time: u32,
    /// The elements, as a power of ten.
    exp: u32,
    /// The clock frequency, in tenths of a GHz.
    tenths: u32,
    /// Which of [`Units::WIDTHS`] an element is.
    width: usize,
}

impl Units {
    const STOPS: u32 = 22;
    /// The bytes of one element, with the type that has them.
    const WIDTHS: [(u32, &'static str); 3] = [(1, "u8"), (4, "f32"), (8, "f64")];

    /// `us` is the time in microseconds, `exp` the elements as a power of
    /// ten, `ghz` the clock frequency and `bytes` the size of an element.
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("us", 10_000.0) * 1e3;
        let time = (0..Self::STOPS)
            .min_by(|a, b| {
                let off = |s: &u32| (Self::ladder(*s).ln() - want.max(1.0).ln()).abs();
                off(a).total_cmp(&off(b))
            })
            .unwrap_or(0);
        let bytes = spec.whole("bytes", 8);
        Self {
            time,
            exp: whole(spec, "exp", 8, (6, 9)),
            tenths: stop(spec.number("ghz", 3.0) * 10.0, 10, 50),
            width: Self::WIDTHS
                .iter()
                .position(|(size, _)| i64::from(*size) == bytes)
                .unwrap_or(2),
        }
    }

    /// The time at a stop of the ladder, in nanoseconds.
    fn ladder(stop: u32) -> f64 {
        [1.0, 2.0, 5.0][(stop % 3) as usize] * 10f64.powi(3 + (stop / 3) as i32)
    }

    fn nanos(&self) -> f64 {
        Self::ladder(self.time)
    }

    fn elements(&self) -> u64 {
        10u64.pow(self.exp)
    }

    fn ghz(&self) -> f64 {
        f64::from(self.tenths) / 10.0
    }

    fn bytes(&self) -> u32 {
        Self::WIDTHS[self.width].0
    }

    /// Nanoseconds per element.
    pub fn each(&self) -> f64 {
        self.nanos() / self.elements() as f64
    }

    /// Cycles per element: nanoseconds × GHz.
    pub fn cycles(&self) -> f64 {
        self.each() * self.ghz()
    }

    /// Elements a second.
    fn rate(&self) -> f64 {
        self.elements() as f64 * 1e9 / self.nanos()
    }

    /// Bytes a second, in GB/s.
    pub fn gigabytes(&self) -> f64 {
        self.rate() * f64::from(self.bytes()) / 1e9
    }

    fn verdict(&self) -> Verdict {
        Verdict::of(self.cycles())
    }
}

impl Figure for Units {
    fn size(&self) -> (u32, u32) {
        (400, 222)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let elements = grouped(u128::from(self.elements()));
        let (each, cycles) = (self.each(), self.cycles());
        svg.text((8.0, 14.0), "lf-small lf-muted", "Measured");
        svg.text(
            (200.0, 36.0),
            "lf-mid lf-big",
            &format!("{elements} elements in {}", span(self.nanos())),
        );
        svg.line((8.0, 46.0), (392.0, 46.0), "lf-rule");
        let rows = [
            (
                format!("{} ÷ {elements} elements", span(self.nanos())),
                format!("= {} ns per element", sig(each)),
            ),
            (
                format!("{} ns × {:.1} GHz", sig(each), self.ghz()),
                format!("= {} cycles per element", sig(cycles)),
            ),
            (
                format!(
                    "{} elements a second × {}",
                    said(self.rate()),
                    counted(self.bytes() as usize, "byte", "bytes")
                ),
                format!("= {} GB/s", sig(self.gigabytes())),
            ),
        ];
        for (i, (sum, result)) in rows.iter().enumerate() {
            let y = 64.0 + 18.0 * i as f64;
            svg.text((8.0, y), "lf-small", sum);
            svg.text((392.0, y), "lf-end lf-small lf-bold", result);
        }

        // Cycles per element on a scale of tens, with what each stretch
        // of it can mean.
        svg.text(
            (8.0, 122.0),
            "lf-small lf-bold",
            "Cycles per element, each mark ten times the last",
        );
        let x = |c: f64| 8.0 + (c.max(1e-9).log10().clamp(-3.0, 3.0) + 3.0) * 64.0;
        for (i, label) in ["0.001", "0.01", "0.1", "1", "10", "100", "1 000"]
            .iter()
            .enumerate()
        {
            let at = 8.0 + 64.0 * i as f64;
            let class = match i {
                0 => "lf-tiny lf-muted",
                6 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((at, 136.0), class, label);
        }
        let zones = [
            (1e-3, Verdict::FLOOR, "lf-fill-bad", "gone"),
            (Verdict::FLOOR, 1.0, "lf-fill-warn", "SIMD, or deleted"),
            (1.0, 1e3, "lf-fill-good", "scalar code can do this"),
        ];
        for (from, to, class, name) in zones {
            svg.rect((x(from), 140.0, x(to) - x(from), 24.0), 2.0, class);
            svg.text(((x(from) + x(to)) / 2.0, 156.0), "lf-mid lf-small", name);
        }
        // The measurement, as a pointer under the scale.
        let at = x(cycles);
        svg.path(&format!("M{at:.1} 166 l-6 9 h12 z"), "lf-on");
        svg.text(
            (at.clamp(90.0, 310.0), 190.0),
            "lf-mid lf-small lf-bold",
            &format!("{} cycles per element", sig(cycles)),
        );
        let verdict = self.verdict();
        svg.text(
            (200.0, 212.0),
            &format!("lf-mid lf-small lf-bold {}", verdict.class()),
            verdict.says(),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "time",
                "Time measured",
                (0.0, f64::from(Self::STOPS - 1), 1.0),
                f64::from(self.time),
                span(self.nanos()),
            ),
            pick(
                "elements",
                "Elements",
                &["1 million", "10 million", "100 million", "1 billion"],
                (self.exp - 6) as usize,
            ),
            slider(
                "ghz",
                "Clock frequency",
                (1.0, 5.0, 0.1),
                self.ghz(),
                format!("{:.1} GHz", self.ghz()),
            ),
            pick(
                "bytes",
                "One element",
                &["1 byte (u8)", "4 bytes (f32)", "8 bytes (f64)"],
                self.width,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("time") {
            self.time = stop(value, 0, Self::STOPS - 1);
        }
        if let Some(option) = action.picked("elements") {
            self.exp = 6 + option.min(3) as u32;
        }
        if let Some(value) = action.set("ghz") {
            self.tenths = stop(value * 10.0, 10, 50);
        }
        if let Some(option) = action.picked("bytes") {
            self.width = option.min(Self::WIDTHS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} elements in {} is {} ns per element, which at {:.1} GHz is {} cycles per element, and {} GB/s of {}. {}",
            grouped(u128::from(self.elements())),
            span(self.nanos()),
            sig(self.each()),
            self.ghz(),
            sig(self.cycles()),
            sig(self.gigabytes()),
            Self::WIDTHS[self.width].1,
            self.verdict().says()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "elements" => want.parse() == Ok(self.elements()),
            "ghz" => near(self.ghz(), want),
            "ns" => near(self.each(), want),
            "cycles" => near(self.cycles(), want),
            "gbs" => near(self.gigabytes(), want),
            "bytes" => want.parse() == Ok(self.bytes()),
            "verdict" => want == self.verdict().key(),
            _ => false,
        })
    }
}

// One benchmark, run again and again.

/// A program timed over and over on a machine that disturbs it.
#[derive(Clone, Debug)]
pub struct Runs {
    /// What a run takes when nothing disturbs it, in ms.
    floor: f64,
    /// The typical disturbance, in percent of that.
    noise: u32,
    /// Whether another job takes the core during some runs.
    outliers: bool,
    /// The runs made so far.
    count: usize,
}

impl Runs {
    /// The runs a session starts with, and the most it holds.
    const START: usize = 5;
    const MOST: usize = 200;
    /// The share of runs another job hits, when it is about.
    const HIT: f64 = 0.1;
    /// Where this figure's chance starts in [`unit`].
    const STREAM: u64 = 1 << 40;

    /// `true` is the undisturbed time in ms, `noise` the typical
    /// disturbance in percent, `runs` how many are made at the start, and
    /// `outliers` whether another job is about.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            floor: spec.number("true", 200.0).clamp(1.0, 10_000.0),
            noise: whole(spec, "noise", 4, (1, 8)),
            outliers: spec.flag("outliers"),
            count: whole(spec, "runs", 5, (5, 200)) as usize,
        }
    }

    /// Whether another job took the core during run `i`.
    fn hit(&self, i: usize) -> bool {
        self.outliers && unit(Self::STREAM + 4 * i as u64 + 1) < Self::HIT
    }

    /// What run `i` took, in ms. Every disturbance adds time: the usual
    /// small ones are spread exponentially around the noise level, and
    /// another job adds 30% to 80%.
    fn time(&self, i: usize) -> f64 {
        let key = Self::STREAM + 4 * i as u64;
        let small = -unit(key).ln() * f64::from(self.noise) / 100.0;
        let large = if self.hit(i) {
            0.3 + 0.5 * unit(key + 2)
        } else {
            0.0
        };
        self.floor * (1.0 + small + large)
    }

    fn times(&self) -> Vec<f64> {
        (0..self.count).map(|i| self.time(i)).collect()
    }

    fn summary(&self) -> Summary {
        Summary::of(&self.times())
    }

    /// The interval's half-width, in percent of the median.
    fn width(&self) -> f64 {
        let sum = self.summary();
        100.0 * sum.half() / sum.median
    }
}

impl Figure for Runs {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let times = self.times();
        let sum = Summary::of(&times);
        let top = times.iter().copied().fold(self.floor, f64::max);
        let reach = (self.floor * f64::from(self.noise) / 100.0 * 5.0).max(top - self.floor) * 1.04;
        let (lo, hi) = (self.floor - reach * 0.03, self.floor + reach);
        let x = |t: f64| 12.0 + (t - lo) / (hi - lo) * 376.0;

        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!("{} of one program", counted(sum.n, "run", "runs")),
        );
        svg.text(
            (392.0, 14.0),
            "lf-end lf-small lf-muted",
            &format!("dashed line: undisturbed, {} ms", tidy(self.floor, 1)),
        );
        svg.line(
            (x(self.floor), 22.0),
            (x(self.floor), 116.0),
            "lf-line lf-thin lf-dash",
        );
        let points: Vec<(f64, &str)> = times
            .iter()
            .enumerate()
            .map(|(i, t)| (x(*t), if self.hit(i) { "lf-fill-bad" } else { "lf-dot" }))
            .collect();
        stack(&mut svg, &points, 111.0, 16, 2.4);
        svg.line((12.0, 116.0), (388.0, 116.0), "lf-line lf-thin");
        for tick in ticks(lo.max(self.floor), hi) {
            if x(tick) > 362.0 {
                continue;
            }
            svg.line((x(tick), 116.0), (x(tick), 120.0), "lf-line lf-thin");
            svg.text((x(tick), 131.0), "lf-mid lf-tiny lf-muted", &tidy(tick, 1));
        }
        svg.text((392.0, 131.0), "lf-end lf-tiny lf-muted", "ms");

        // The three middles, each on its own line so that they never
        // cover one another.
        for (y, name, value) in [(146.0, "minimum", sum.min), (161.0, "median", sum.median)] {
            svg.line((x(value), y - 9.0), (x(value), y + 2.0), "lf-line");
            let label = format!("{name} {} ms", ms(value));
            if x(value) < 270.0 {
                svg.text((x(value) + 6.0, y), "lf-small", &label);
            } else {
                svg.text((x(value) - 6.0, y), "lf-end lf-small", &label);
            }
        }
        let (left, right) = (
            x(sum.mean - sum.half()).max(8.0),
            x(sum.mean + sum.half()).min(392.0),
        );
        svg.line((left, 173.0), (right, 173.0), "lf-accent-line");
        svg.line((x(sum.mean), 167.0), (x(sum.mean), 179.0), "lf-line");
        let label = format!(
            "mean {} ± {} ms (2 × the standard error)",
            ms(sum.mean),
            ms(sum.half())
        );
        if x(sum.mean) < 200.0 {
            svg.text((left, 191.0), "lf-small", &label);
        } else {
            svg.text((right, 191.0), "lf-end lf-small", &label);
        }

        svg.text(
            (8.0, 210.0),
            "lf-small",
            &format!(
                "s = {:.2} ms, standard error = s ÷ √{} = {:.2} ms",
                sum.sd,
                sum.n,
                sum.error()
            ),
        );
        let width = self.width();
        svg.text(
            (8.0, 227.0),
            &format!(
                "lf-small lf-bold {}",
                if width < 1.0 { "lf-good" } else { "" }
            ),
            &format!(
                "interval: mean ± {:.2} ms, which is {width:.2}% of the median",
                sum.half()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "noise",
                "Noise of the machine (a new session)",
                (1.0, 8.0, 1.0),
                f64::from(self.noise),
                format!("{}%", self.noise),
            ),
            toggle(
                "outliers",
                "Another job takes the core now and then",
                self.outliers,
            ),
            button("more", "Run 5 more", self.count < Self::MOST),
            button("many", "Run 20 more", self.count < Self::MOST),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("noise") {
            let noise = stop(value, 1, 8);
            if noise != self.noise {
                self.noise = noise;
                self.count = Self::START;
            }
        }
        match action.pressed() {
            Some("outliers") => self.outliers = !self.outliers,
            Some("more") => self.count = (self.count + 5).min(Self::MOST),
            Some("many") => self.count = (self.count + 20).min(Self::MOST),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let sum = self.summary();
        format!(
            "{}: the minimum is {} ms, the median {} ms and the mean {} ms; s is {:.2} ms, so the standard error is {:.2} ms and the rough 95% interval is the mean ± {:.2} ms, which is {:.2}% of the median.",
            counted(sum.n, "run", "runs"),
            ms(sum.min),
            ms(sum.median),
            ms(sum.mean),
            sum.sd,
            sum.error(),
            sum.half(),
            self.width()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "half_max" => want.parse::<f64>().is_ok_and(|most| self.width() < most),
            "runs_max" => want.parse::<usize>().is_ok_and(|most| self.count <= most),
            "runs_min" => want.parse::<usize>().is_ok_and(|least| self.count >= least),
            "noise" => want.parse() == Ok(self.noise),
            "outliers" => (want == "1") == self.outliers,
            _ => false,
        })
    }
}

// Two versions, compared over one session.

/// What a comparison of two sets of runs shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// The intervals are apart and B's is the lower.
    Faster,
    /// The intervals are apart and B's is the higher.
    Slower,
    /// The intervals overlap.
    Nothing,
}

impl Shown {
    /// What two sets of runs show about the second against the first.
    pub fn of(a: &Summary, b: &Summary) -> Self {
        if b.mean + b.half() < a.mean - a.half() {
            Self::Faster
        } else if b.mean - b.half() > a.mean + a.half() {
            Self::Slower
        } else {
            Self::Nothing
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Faster => "faster",
            Self::Slower => "slower",
            Self::Nothing => "unclear",
        }
    }
}

/// Versions A and B of a program, timed in one session on a machine that
/// may slow down as it heats.
#[derive(Clone, Debug)]
pub struct Compare {
    /// How much less time B truly takes than A, in half percents.
    gain: u32,
    /// Whether the runs alternate (A B A B) or all of A come first.
    mixed: bool,
    /// Whether the machine heats up during the session.
    heats: bool,
    /// The run-to-run noise: a standard deviation, in percent.
    noise: f64,
    /// The runs of each version.
    each: usize,
}

impl Compare {
    /// What A takes on a cool machine, in ms.
    const BASE: f64 = 200.0;
    /// How much slower the hot machine is, and after how many runs it has
    /// got about two thirds of the way there.
    const HEAT: f64 = 0.10;
    const SETTLE: f64 = 20.0;
    /// Where this figure's chance starts in [`unit`].
    const STREAM: u64 = 2 << 40;

    /// `gain` is B's true speed-up in percent, `order` is `seq` (all of A,
    /// then all of B) or `mix`, `heat` whether the machine heats up,
    /// `noise` the run-to-run noise in percent and `each` the runs of
    /// each version.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            gain: stop(spec.number("gain", 0.0) * 2.0, 0, 10),
            mixed: spec.text("order", "mix") != "seq",
            heats: spec.text("heat", "1") != "0",
            noise: spec.number("noise", 1.0).clamp(0.25, 5.0),
            each: (whole(spec, "each", 5, (5, 40)) / 5 * 5) as usize,
        }
    }

    /// B's true speed-up, in percent.
    fn truth(&self) -> f64 {
        f64::from(self.gain) / 2.0
    }

    /// The session: which version (false for A, true for B) ran at each
    /// place in it.
    fn session(&self) -> Vec<bool> {
        if self.mixed {
            (0..2 * self.each).map(|k| k % 2 == 1).collect()
        } else {
            (0..2 * self.each).map(|k| k >= self.each).collect()
        }
    }

    /// How much slower the machine is by the session's run `k`.
    fn slowed(&self, k: usize) -> f64 {
        if self.heats {
            Self::HEAT * (1.0 - (-(k as f64) / Self::SETTLE).exp())
        } else {
            0.0
        }
    }

    /// The times of A's runs and of B's, in ms.
    fn times(&self) -> (Vec<f64>, Vec<f64>) {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for (k, is_b) in self.session().into_iter().enumerate() {
            let (runs, own, stream) = if is_b {
                (&mut b, Self::BASE * (1.0 - self.truth() / 100.0), 1 << 20)
            } else {
                (&mut a, Self::BASE, 0)
            };
            let chance = bell(Self::STREAM + stream + 8 * runs.len() as u64);
            runs.push(own * (1.0 + self.slowed(k)) * (1.0 + self.noise / 100.0 * chance));
        }
        (a, b)
    }

    fn summaries(&self) -> (Summary, Summary) {
        let (a, b) = self.times();
        (Summary::of(&a), Summary::of(&b))
    }

    fn shown(&self) -> Shown {
        let (a, b) = self.summaries();
        Shown::of(&a, &b)
    }

    /// How much less time B took than A by the means, in percent
    /// (negative when B took more).
    fn measured(&self) -> f64 {
        let (a, b) = self.summaries();
        100.0 * (a.mean - b.mean) / a.mean
    }

    /// Whether the benchmark declares a difference that is not there.
    fn fooled(&self) -> bool {
        self.gain == 0 && self.shown() != Shown::Nothing
    }

    fn order(&self) -> &'static str {
        if self.mixed {
            "A and B in turn"
        } else {
            "all of A, then all of B"
        }
    }

    /// What the runs show, in words.
    fn verdict(&self) -> String {
        let by = format!("{:.1}", self.measured().abs());
        match self.shown() {
            Shown::Faster => format!("The intervals are apart: B is {by}% faster."),
            Shown::Slower => format!("The intervals are apart: B is {by}% slower."),
            Shown::Nothing => "The intervals overlap: no difference is shown.".to_owned(),
        }
    }

    /// What is true, in words.
    fn in_truth(&self) -> String {
        if self.gain == 0 {
            "In truth A and B are the same program.".to_owned()
        } else {
            format!("In truth B is {}% faster.", tidy(self.truth(), 1))
        }
    }
}

impl Figure for Compare {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let session = self.session();
        let (a, b) = self.times();
        let (sum_a, sum_b) = (Summary::of(&a), Summary::of(&b));

        // The session: who ran when, and how slow the machine was.
        svg.text(
            (8.0, 13.0),
            "lf-small lf-bold",
            &format!("The session, {} runs from left to right", session.len()),
        );
        for (at, class, name) in [(340.0, "lf-c1", "A"), (372.0, "lf-c2", "B")] {
            svg.rect((at, 4.0, 10.0, 10.0), 1.5, class);
            svg.text((at + 14.0, 13.0), "lf-small", name);
        }
        let wide = 376.0 / session.len() as f64;
        for (k, is_b) in session.iter().enumerate() {
            let at = 12.0 + wide * k as f64;
            svg.rect(
                (at + 0.5, 20.0, wide - 1.0, 14.0),
                1.5,
                if *is_b { "lf-c2" } else { "lf-c1" },
            );
            if wide >= 9.0 {
                svg.text(
                    (at + wide / 2.0, 31.0),
                    "lf-mid lf-tiny",
                    if *is_b { "B" } else { "A" },
                );
            }
        }
        let mut heat = String::new();
        for k in 0..session.len() {
            let at = 12.0 + wide * (k as f64 + 0.5);
            let y = 62.0 - self.slowed(k) / Self::HEAT * 20.0;
            heat.push_str(&format!(
                "{}{at:.1} {y:.1}",
                if k == 0 { "M" } else { " L" }
            ));
        }
        svg.path(&heat, "lf-none lf-bad-line lf-thin");
        let last = 100.0 * self.slowed(session.len() - 1);
        svg.text(
            (200.0, 76.0),
            "lf-mid lf-tiny lf-muted",
            &if self.heats {
                format!(
                    "the line: the machine slows as it heats, by {}% at the last run",
                    tidy(last, 1)
                )
            } else {
                "the line: the machine keeps its speed through the session".to_owned()
            },
        );
        svg.line((8.0, 84.0), (392.0, 84.0), "lf-rule");

        // The runs of each version on one axis, with its interval (which
        // can reach past the runs when they are few).
        let ends = [&sum_a, &sum_b]
            .into_iter()
            .flat_map(|sum| [sum.mean - sum.half(), sum.mean + sum.half()]);
        let all = a.iter().chain(&b).copied().chain(ends);
        let (least, most) = all.fold((f64::MAX, f64::MIN), |(lo, hi), t| (lo.min(t), hi.max(t)));
        let pad = ((most - least) * 0.06).max(0.5);
        let (lo, hi) = (least - pad, most + pad);
        let x = |t: f64| 30.0 + (t - lo) / (hi - lo) * 358.0;
        for (name, times, sum, class, base) in [
            ("A", &a, &sum_a, "lf-c1", 112.0),
            ("B", &b, &sum_b, "lf-c2", 150.0),
        ] {
            svg.text((8.0, base - 2.0), "lf-bold", name);
            let points: Vec<(f64, &str)> = times.iter().map(|t| (x(*t), class)).collect();
            stack(&mut svg, &points, base - 3.0, 4, 2.2);
            svg.line(
                (x(sum.mean - sum.half()), base + 6.0),
                (x(sum.mean + sum.half()), base + 6.0),
                "lf-accent-line",
            );
            svg.line(
                (x(sum.mean), base + 1.0),
                (x(sum.mean), base + 11.0),
                "lf-line",
            );
        }
        svg.line((30.0, 166.0), (388.0, 166.0), "lf-line lf-thin");
        for tick in ticks(lo, hi) {
            svg.line((x(tick), 166.0), (x(tick), 170.0), "lf-line lf-thin");
            svg.text((x(tick), 181.0), "lf-mid lf-tiny lf-muted", &tidy(tick, 1));
        }
        svg.text(
            (392.0, 192.0),
            "lf-end lf-tiny lf-muted",
            "ms; the bars are mean ± 2 × s ÷ √n",
        );

        for (at, name, sum) in [(8.0, "A", &sum_a), (140.0, "B", &sum_b)] {
            svg.text(
                (at, 206.0),
                "lf-small",
                &format!("{name}: {} ± {} ms", ms(sum.mean), ms(sum.half())),
            );
        }
        let shown = self.shown();
        let wrong = self.fooled() || (self.gain > 0 && shown == Shown::Slower);
        svg.text(
            (8.0, 226.0),
            &format!(
                "lf-bold {}",
                match (wrong, shown) {
                    (true, _) => "lf-bad",
                    (false, Shown::Nothing) => "",
                    (false, _) => "lf-good",
                }
            ),
            &self.verdict(),
        );
        svg.text(
            (8.0, 244.0),
            "lf-small lf-muted",
            &format!(
                "{}{}",
                self.in_truth(),
                if wrong { " The verdict is wrong." } else { "" }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "gain",
                "B's true speed-up",
                (0.0, 5.0, 0.5),
                self.truth(),
                format!("{}%", tidy(self.truth(), 1)),
            ),
            slider(
                "each",
                "Runs of each version",
                (5.0, 40.0, 5.0),
                self.each as f64,
                format!("{} runs", self.each),
            ),
            pick(
                "order",
                "Order",
                &["All A, then all B", "A B A B …"],
                usize::from(self.mixed),
            ),
            toggle("heat", "The machine heats up", self.heats),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("gain") {
            self.gain = stop(value * 2.0, 0, 10);
        }
        if let Some(value) = action.set("each") {
            self.each = (stop(value / 5.0, 1, 8) * 5) as usize;
        }
        if let Some(option) = action.picked("order") {
            self.mixed = option == 1;
        }
        if action.pressed() == Some("heat") {
            self.heats = !self.heats;
        }
    }

    fn readout(&self) -> String {
        let (a, b) = self.summaries();
        format!(
            "{} of each version, {}: A took {} ± {} ms and B took {} ± {} ms. {} {}",
            counted(self.each, "run", "runs"),
            self.order(),
            ms(a.mean),
            ms(a.half()),
            ms(b.mean),
            ms(b.half()),
            self.verdict(),
            self.in_truth()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gain" => near(self.truth(), want),
            "verdict" => want == self.shown().key(),
            "order" => (want == "mix") == self.mixed,
            "heat" => (want == "1") == self.heats,
            "fooled" => (want == "1") == self.fooled(),
            "each_max" => want.parse::<usize>().is_ok_and(|most| self.each <= most),
            _ => false,
        })
    }
}

// A slow tail, met by requests that fan out.

/// The probability that at least one of `calls` independent calls is
/// slow, when each is slow with probability `slow`.
pub fn any_slow(slow: f64, calls: u32) -> f64 {
    1.0 - (1.0 - slow).powi(calls as i32)
}

/// Requests that each wait for all of their backend calls.
#[derive(Clone, Debug)]
pub struct Tail {
    /// The backend calls one request makes.
    calls: u32,
    /// Which of [`Tail::SLOW`] the backend is.
    slow: usize,
}

impl Tail {
    const MOST: u32 = 200;
    const REQUESTS: usize = 200;
    /// How often a call is slow: the share, the same in percent as it is
    /// written, and the percentile that share lies beyond.
    const SLOW: [(f64, &'static str, &'static str); 3] = [
        (0.05, "5", "p95"),
        (0.01, "1", "p99"),
        (0.001, "0.1", "p99.9"),
    ];
    /// Where this figure's chance starts in [`unit`].
    const STREAM: u64 = 3 << 40;

    /// `calls` is the fan-out, and `slow` the percentage of calls that
    /// are slow: 5, 1 or 0.1.
    pub fn new(spec: &FigureSpec) -> Self {
        let slow = spec.text("slow", "1");
        Self {
            calls: whole(spec, "calls", 10, (1, Self::MOST)),
            slow: Self::SLOW
                .iter()
                .position(|(_, percent, _)| *percent == slow)
                .unwrap_or(1),
        }
    }

    fn chance(&self) -> f64 {
        Self::SLOW[self.slow].0
    }

    /// The share of requests that meet at least one slow call.
    pub fn share(&self) -> f64 {
        any_slow(self.chance(), self.calls)
    }

    /// Whether the simulated request `r` met a slow call.
    fn met(&self, r: usize) -> bool {
        (0..u64::from(self.calls))
            .any(|call| unit(Self::STREAM + 256 * r as u64 + call) < self.chance())
    }

    /// How many of the simulated requests met a slow call.
    fn simulated(&self) -> usize {
        (0..Self::REQUESTS).filter(|r| self.met(*r)).count()
    }

    /// The formula with this figure's numbers: "1 − 0.99¹⁰⁰".
    fn formula(&self) -> String {
        format!("1 − {}{}", tidy(1.0 - self.chance(), 3), raised(self.calls))
    }

    fn percent(&self) -> String {
        format!("{:.1}", 100.0 * self.share())
    }
}

impl Figure for Tail {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-bold",
            &format!(
                "{}: {}% of requests meet a slow call",
                counted(self.calls as usize, "call", "calls"),
                self.percent()
            ),
        );
        // The formula as a curve over the fan-out.
        let x = |calls: f64| 44.0 + calls / f64::from(Self::MOST) * 344.0;
        let y = |share: f64| 120.0 - share * 96.0;
        for (share, label) in [(0.0, "0%"), (0.5, "50%"), (1.0, "100%")] {
            svg.line(
                (44.0, y(share)),
                (388.0, y(share)),
                if share == 0.5 {
                    "lf-line lf-thin lf-dash"
                } else {
                    "lf-rule"
                },
            );
            svg.text((38.0, y(share) + 3.5), "lf-end lf-tiny lf-muted", label);
        }
        let mut curve = String::new();
        for calls in 0..=Self::MOST {
            let (at, up) = (x(f64::from(calls)), y(any_slow(self.chance(), calls)));
            curve.push_str(&format!(
                "{}{at:.1} {up:.1}",
                if calls == 0 { "M" } else { " L" }
            ));
        }
        svg.path(&curve, "lf-none lf-accent-line");
        for calls in [0u32, 50, 100, 150, 200] {
            svg.text(
                (x(f64::from(calls)), 133.0),
                "lf-mid lf-tiny lf-muted",
                &calls.to_string(),
            );
        }
        svg.text(
            (216.0, 146.0),
            "lf-mid lf-tiny lf-muted",
            "backend calls per request",
        );
        let (at, up) = (x(f64::from(self.calls)), y(self.share()));
        svg.line((at, 120.0), (at, up), "lf-line lf-thin");
        svg.circle((at, up), 4.5, "lf-on");

        // The same thing as a sample of requests.
        let hit = self.simulated();
        svg.text(
            (8.0, 164.0),
            "lf-small",
            &format!(
                "{} simulated requests; filled: it met a slow call",
                Self::REQUESTS
            ),
        );
        for r in 0..Self::REQUESTS {
            let (column, row) = (r % 25, r / 25);
            svg.rect(
                (
                    8.0 + 11.0 * column as f64,
                    172.0 + 11.0 * row as f64,
                    9.0,
                    9.0,
                ),
                1.5,
                if self.met(r) { "lf-fill-bad" } else { "lf-box" },
            );
        }
        svg.text(
            (292.0, 186.0),
            "lf-bold",
            &format!("{hit} of {}", Self::REQUESTS),
        );
        svg.text((292.0, 200.0), "lf-tiny lf-muted", "met a slow call");
        svg.text((292.0, 224.0), "lf-small", "The formula:");
        svg.text((292.0, 240.0), "lf-small lf-bold", &self.formula());
        // Two decimals here, so that just over a half can be told from
        // just under.
        svg.text(
            (292.0, 256.0),
            "lf-small lf-bold",
            &format!("= {:.2}%", 100.0 * self.share()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "calls",
                "Backend calls per request",
                (1.0, f64::from(Self::MOST), 1.0),
                f64::from(self.calls),
                counted(self.calls as usize, "call", "calls"),
            ),
            pick(
                "slow",
                "A call is slow",
                &["5% of the time", "1%", "0.1%"],
                self.slow,
            ),
            button("fewer", "− 1 call", self.calls > 1),
            button("more", "+ 1 call", self.calls < Self::MOST),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("calls") {
            self.calls = stop(value, 1, Self::MOST);
        }
        if let Some(option) = action.picked("slow") {
            self.slow = option.min(Self::SLOW.len() - 1);
        }
        match action.pressed() {
            Some("fewer") => self.calls = (self.calls - 1).max(1),
            Some("more") => self.calls = (self.calls + 1).min(Self::MOST),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (_, percent, percentile) = Self::SLOW[self.slow];
        format!(
            "With {} per request, each slower than the backend's {percentile} {percent}% of the time, {}% of requests meet at least one slow call ({}), which is {} than half; {} of the {} simulated requests did.",
            counted(self.calls as usize, "call", "calls"),
            self.percent(),
            self.formula(),
            if self.share() > 0.5 { "more" } else { "less" },
            self.simulated(),
            Self::REQUESTS
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "calls" => want.parse() == Ok(self.calls),
            "calls_max" => want.parse::<u32>().is_ok_and(|most| self.calls <= most),
            "p" => want == Self::SLOW[self.slow].1,
            "share_min" => want
                .parse::<f64>()
                .is_ok_and(|least| 100.0 * self.share() > least),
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

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.measuring.{key}");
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

    /// Everything the lesson says: its texts, captions, prompts, hints and
    /// explanations, joined.
    fn words(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{}\n{}\n{}", q.prompt, q.hint, q.explain),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The smallest fan-out at which more than half of all requests meet
    /// a slow call.
    fn calls_for_half(slow: f64) -> u32 {
        (1..)
            .find(|calls| any_slow(slow, *calls) > 0.5)
            .expect("there is one")
    }

    /// Every text of a drawing, as where it starts and ends across the
    /// drawing (by a generous guess at its width), its baseline and what
    /// it says.
    fn texts(drawn: &str) -> Vec<(f64, f64, f64, String)> {
        let mut out = Vec::new();
        for piece in drawn.split("<text ").skip(1) {
            let attribute = |name: &str| {
                let from = piece.find(&format!("{name}=\"")).expect(name) + name.len() + 2;
                let len = piece[from..].find('"').expect("a closing quote");
                &piece[from..from + len]
            };
            let (x, y): (f64, f64) = (
                attribute("x").parse().expect("x is a number"),
                attribute("y").parse().expect("y is a number"),
            );
            let class = attribute("class");
            let from = piece.find('>').expect("the tag closes") + 1;
            let said = &piece[from..from + piece[from..].find("</text>").expect("it ends")];
            let said = said
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">");
            let each = if class.contains("lf-tiny") {
                5.2
            } else if class.contains("lf-small") {
                6.0
            } else if class.contains("lf-big") {
                9.6
            } else {
                7.1
            } * if class.contains("lf-bold") { 1.06 } else { 1.0 };
            let wide = each * said.chars().count() as f64;
            let start = if class.contains("lf-mid") {
                x - wide / 2.0
            } else if class.contains("lf-end") {
                x - wide
            } else {
                x
            };
            out.push((start, start + wide, y, said));
        }
        out
    }

    /// A drawing keeps inside its frame, has no number that is not one,
    /// and no two of its texts on one line run into each other.
    fn sound(figure: &dyn Figure) {
        let (width, height) = figure.size();
        let drawn = figure.draw();
        assert!(width <= 400 && height <= 340);
        assert!(!drawn.contains("NaN") && !drawn.contains("inf"), "{drawn}");
        let texts = texts(&drawn);
        assert!(!texts.is_empty());
        for (start, end, y, said) in &texts {
            assert!(
                *start >= 0.0 && *end <= f64::from(width) && *y >= 9.0 && *y <= f64::from(height),
                "\"{said}\" runs from {start} to {end} at {y}: {}",
                figure.readout()
            );
        }
        for (i, a) in texts.iter().enumerate() {
            for b in &texts[i + 1..] {
                let apart = a.1 <= b.0 || b.1 <= a.0 || (a.2 - b.2).abs() >= 9.0;
                assert!(
                    apart,
                    "\"{}\" and \"{}\" meet: {}",
                    a.3,
                    b.3,
                    figure.readout()
                );
            }
        }
        // Every shape is inside the frame too, and no dot sits on the
        // heading.
        for (name, most) in [
            (" x=\"", width),
            (" x1=\"", width),
            (" x2=\"", width),
            (" cx=\"", width),
            (" y=\"", height),
            (" y1=\"", height),
            (" y2=\"", height),
            (" cy=\"", height),
        ] {
            for piece in drawn.split(name).skip(1) {
                let value: f64 = piece[..piece.find('"').expect("a closing quote")]
                    .parse()
                    .expect("a number");
                assert!(
                    (0.0..=f64::from(most)).contains(&value),
                    "{name}{value}: {}",
                    figure.readout()
                );
                assert!(name != " cy=\"" || value > 16.0);
            }
        }
        assert!(figure.readout().ends_with('.'));
    }

    #[test]
    fn every_state_draws_inside_its_frame() {
        // Units: every time, count, frequency and width.
        for time in 0..Units::STOPS {
            for elements in 0..4 {
                for (ghz, bytes) in [(1.0, 0), (3.0, 2), (5.0, 1)] {
                    let mut units = Units::new(&fig("meas-units"));
                    units.act(&set("time", f64::from(time)));
                    units.act(&choose("elements", elements));
                    units.act(&set("ghz", ghz));
                    units.act(&choose("bytes", bytes));
                    sound(&units);
                }
            }
        }
        // Runs: every noise, with and without the other job, at every
        // count the buttons reach.
        for noise in 1..=8 {
            for outliers in [0, 1] {
                let mut runs = Runs::new(
                    &fig("meas-runs")
                        .set("noise", noise)
                        .set("outliers", outliers),
                );
                loop {
                    sound(&runs);
                    if runs.count >= Runs::MOST {
                        break;
                    }
                    runs.act(&press("more"));
                }
            }
        }
        // Compare: every setting of the four controls, at two noises.
        for gain in 0..=10 {
            for each in (5..=40).step_by(5) {
                for order in ["seq", "mix"] {
                    for heat in [0, 1] {
                        for noise in [1, 3] {
                            let mut session = compare(0, noise, order, heat, each);
                            session.act(&set("gain", f64::from(gain) / 2.0));
                            sound(&session);
                        }
                    }
                }
            }
        }
        // Tail: every fan-out and backend.
        for calls in 1..=Tail::MOST {
            for slow in ["5", "1", "0.1"] {
                sound(&Tail::new(
                    &fig("meas-tail").set("calls", calls).set("slow", slow),
                ));
            }
        }
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = measuring();
        assert_eq!(lesson.id, "performance.measuring");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let keys: Vec<&str> = lesson
            .questions()
            .map(|q| q.id.trim_start_matches("performance.measuring."))
            .collect();
        assert_eq!(
            keys,
            [
                "cycles",
                "predict",
                "gbs",
                "tight",
                "runs",
                "stat",
                "fooled",
                "establish",
                "tail",
                "half"
            ]
        );
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(numbers >= 3 && goals >= 2, "{numbers} {goals}");
        assert!(lesson.questions().all(|q| !q.explain.is_empty()));

        // Never more than two texts running, and a figure is followed by
        // a question.
        let mut texts = 0;
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
        }
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: where the time goes"));

        // Four figures, all under this lesson's prefix.
        let ids: BTreeSet<String> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids.iter().map(String::as_str).collect::<Vec<_>>(),
            ["meas-compare", "meas-runs", "meas-tail", "meas-units"]
        );
        assert!(figure(&fig("meas-nothing")).is_none());
        assert!(figure(&fig("cache-sim")).is_none());

        // No em dashes, no combining marks, and no stand-in left behind.
        let words = words(&lesson);
        assert!(!words.contains('\u{2014}'));
        assert!(!words.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        for left in ["TIGHT", "STAT", "FOOLED", "ESTABLISH", "\\\""] {
            assert!(!words.contains(left), "{left}");
        }
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        let lesson = measuring();
        let words = words(&lesson);
        let has = |part: &str| assert!(words.contains(part), "the lesson does not say {part}");

        // `time`: CPU time over wall time is the cores that were busy.
        let (real, user, sys) = (4.21, 7.93, 0.31);
        assert_eq!(format!("{:.2}", user + sys), "8.24");
        assert_eq!(format!("{:.2}", (user + sys) / real), "1.96");
        has("8.24 ÷ 4.21 ≈ 1.96");
        assert_eq!((100.0 * (user + sys) / real) as u32, 195);
        has("7.93s user 0.31s system 195% cpu 4.210 total");

        // A region long enough for the clock's step to be 1% of it.
        let (step, call) = (40.0, 5.0);
        assert_eq!(step / 0.01, 4000.0);
        assert_eq!(step / 0.01 / call, 800.0);
        has("the region must last 4 000 ns, which is 800 calls of 5 ns");
        assert_eq!(1e9 / step, 25e6);
        has("25 million times a second");

        // Cycles per element.
        let ns = 1.6e6 / 2e6;
        assert_eq!(ns, 0.8);
        assert_eq!(asked(&lesson, "cycles"), ns * 2.5);
        assert_eq!(format!("{:.1}", 0.819 * 3.0), "2.5");
        has("0.819 ns is about 2.5 cycles per element");

        // The prediction, and the two surprises.
        let seconds = 1e8 * 3.0 / 3e9;
        assert_eq!(seconds, 0.1);
        assert_eq!(0.010 * 3e9 / 1e8, 0.3);
        assert_eq!(1.0 * 3e9 / 1e8, 30.0);
        has("it claims 0.3 cycles per element");
        has("that is 30 cycles per element");

        // Bytes a second.
        assert_eq!(asked(&lesson, "gbs"), 500e6 * 8.0 / 1e9);

        // The runs an interval needs.
        let (s, want) = (10.0f64, 2.5f64);
        let runs = (2.0 * s / want).powi(2);
        assert_eq!(asked(&lesson, "runs"), runs);
        assert_eq!(runs, 64.0);
        let now = 2.0 * s / 10f64.sqrt();
        assert_eq!(format!("{now:.1}"), "6.3");
        assert_eq!(format!("{:.2}", now / want), "2.53");
        assert_eq!(format!("{:.1}", (now / want).powi(2)), "6.4");
        assert_eq!(runs / 10.0, 6.4);
        has("± 6.3 ms");

        // The tail.
        let share = any_slow(0.01, 100);
        assert!((asked(&lesson, "tail") - 100.0 * share).abs() < 1.0);
        assert_eq!(format!("{:.3}", 1.0 - share), "0.366");
        assert_eq!(format!("{:.3}", share), "0.634");
        assert_eq!(format!("{:.2}", 100.0 * any_slow(0.01, 2)), "1.99");
        assert_eq!(calls_for_half(0.01), 69);
        assert_eq!(format!("{:.2}", 0.5f64.ln() / 0.99f64.ln()), "68.97");
        assert_eq!(calls_for_half(0.001), 693);
        has("n > ln 0.5 ÷ ln 0.99 = 68.97, so 69 calls");
        has("it takes 693 calls");

        // The summary line of the `hyperfine` example.
        let (a, sa, b, sb) = (412.6f64, 5.1f64, 371.9f64, 4.4f64);
        let ratio = a / b;
        let spread = ratio * ((sa / a).powi(2) + (sb / b).powi(2)).sqrt();
        assert_eq!(format!("{ratio:.2} ± {spread:.2}"), "1.11 ± 0.02");
        has("1.11 ± 0.02 times faster");
    }

    #[test]
    fn chance_is_fixed_and_even() {
        assert_eq!(unit(7).to_bits(), unit(7).to_bits());
        let draws: Vec<f64> = (0..10_000).map(unit).collect();
        assert!(draws.iter().all(|u| *u > 0.0 && *u < 1.0));
        let mean = draws.iter().sum::<f64>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.01, "{mean}");
        let bells: Vec<f64> = (0..10_000).map(|i| bell(8 * i)).collect();
        let sum = Summary::of(&bells);
        assert!(
            sum.mean.abs() < 0.03 && (sum.sd - 1.0).abs() < 0.03,
            "{sum:?}"
        );
    }

    #[test]
    fn a_summary_is_the_usual_statistics() {
        let sum = Summary::of(&[4.0, 2.0, 9.0, 5.0]);
        assert_eq!((sum.n, sum.min, sum.median, sum.mean), (4, 2.0, 4.5, 5.0));
        // The squares of the distances add up to 26, over n − 1 = 3.
        assert!((sum.sd - (26.0f64 / 3.0).sqrt()).abs() < 1e-12);
        assert!((sum.error() - sum.sd / 2.0).abs() < 1e-12);
        assert!((sum.half() - sum.sd).abs() < 1e-12);
        assert_eq!(Summary::of(&[3.0, 1.0, 2.0]).median, 2.0);
        // One wild run moves the mean, not the median.
        let calm = Summary::of(&[10.0, 11.0, 12.0, 13.0, 14.0]);
        let hit = Summary::of(&[10.0, 11.0, 12.0, 13.0, 64.0]);
        assert_eq!((calm.median, hit.median), (12.0, 12.0));
        assert_eq!((calm.mean, hit.mean), (12.0, 22.0));
        // Four times the runs halve the interval, for the same spread.
        let few: Vec<f64> = (0..16).map(|i| f64::from(i % 4)).collect();
        let many: Vec<f64> = (0..64).map(|i| f64::from(i % 4)).collect();
        let (few, many) = (Summary::of(&few), Summary::of(&many));
        assert!((few.half() / many.half() - 2.0).abs() < 0.05);
        // Nothing, and one run, do not divide by zero.
        assert_eq!(Summary::of(&[]).half(), 0.0);
        assert_eq!(Summary::of(&[5.0]).sd, 0.0);
    }

    #[test]
    fn axes_get_round_labels() {
        assert_eq!(ticks(200.0, 241.0), [200.0, 210.0, 220.0, 230.0, 240.0]);
        assert_eq!(ticks(198.3, 203.9), [200.0, 202.0]);
        assert_eq!(ticks(0.0, 1.0).len(), 6);
        assert_eq!(ticks(200.0, 361.0), [200.0, 250.0, 300.0, 350.0]);
        assert_eq!(ticks(5.0, 5.0), [5.0]);
    }

    #[test]
    fn numbers_are_written_to_be_read() {
        assert_eq!(sig(0.3), "0.3");
        assert_eq!(sig(0.000_001), "0.000001");
        assert_eq!(sig(2.457), "2.46");
        assert_eq!(sig(30.0), "30");
        assert_eq!(sig(1000.0), "1\u{202f}000");
        assert_eq!(sig(0.0), "0");
        assert_eq!(span(1e7), "10 ms");
        assert_eq!(span(2e3), "2 µs");
        assert_eq!(span(5e9), "5 s");
        assert_eq!(said(1e10), "10 billion");
        assert_eq!(said(5e5), "500 thousand");
        assert_eq!(raised(100), "¹⁰⁰");
        assert_eq!(ms(200.03), "200.0");
        assert!(near(3.0, "3") && near(0.3, "0.3") && !near(3.1, "3"));
    }

    #[test]
    fn units_turn_a_time_into_cycles() {
        let lesson = measuring();
        let (mut units, want) = goal(&lesson, "predict");
        assert!(!units.reached(&want));
        // 100 million elements in 10 ms at 3.0 GHz.
        let start = Units::new(&fig("meas-units").set("us", 10_000));
        assert_eq!(start.nanos(), 1e7);
        assert_eq!(start.elements(), 100_000_000);
        assert!((start.each() - 0.1).abs() < 1e-12);
        assert!((start.cycles() - 0.3).abs() < 1e-12);
        assert!((start.gigabytes() - 80.0).abs() < 1e-9);
        assert_eq!(start.verdict(), Verdict::Check);
        let drawn = start.draw();
        for part in [
            "100\u{202f}000\u{202f}000 elements in 10 ms",
            "= 0.1 ns per element",
            "0.1 ns × 3.0 GHz",
            "= 0.3 cycles per element",
            "10 billion elements a second × 8 bytes",
            "= 80 GB/s",
            "SIMD, or deleted",
            "scalar code can do this",
            "Less than one cycle per element: check what was measured.",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(start.readout().contains("0.3 cycles per element"));
        assert!(start.readout().contains("80 GB/s of f64"));

        // The goal: 3 cycles each is 100 ms, the eighteenth stop of the
        // ladder.
        let stop = (0..Units::STOPS)
            .find(|s| Units::ladder(*s) == 1e8)
            .expect("100 ms is on the ladder");
        units.act(&set("time", f64::from(stop)));
        assert!(units.reached(&want), "{}", units.readout());
        assert!(units.readout().contains("1 ns per element"));
        assert!(units.readout().contains("plausible for scalar code"));
        // Another frequency, or another count, is another answer.
        units.act(&set("ghz", 2.5));
        assert!(!units.reached(&want) && units.reached("cycles=2.5"));
        units.act(&set("ghz", 3.0));
        units.act(&choose("elements", 3));
        assert!(!units.reached(&want) && units.reached("elements=1000000000&cycles=0.3"));

        // The ladder goes 1, 2, 5 from 1 µs to 10 s.
        assert_eq!(Units::ladder(0), 1e3);
        assert_eq!(Units::ladder(1), 2e3);
        assert_eq!(Units::ladder(2), 5e3);
        assert_eq!(Units::ladder(Units::STOPS - 1), 1e10);
        // The lesson's question, on the figure: 2 million elements in
        // 1.6 ms is not on the ladder, but 10 million in 8 ms would be
        // the same 0.8 ns; 2 ms over 1 million at 2.5 GHz is 5 cycles.
        let mut other = Units::new(
            &fig("meas-units")
                .set("us", 2000)
                .set("exp", 6)
                .set("ghz", 2.5),
        );
        assert!(other.reached("ns=2&cycles=5&verdict=scalar"));
        // Far under a cycle, the work is gone.
        other.act(&set("time", 0.0));
        other.act(&choose("elements", 3));
        assert_eq!(other.verdict(), Verdict::Gone);
        assert!(other.draw().contains("the work was not done"));
        assert!(other.reached("verdict=gone"));
        assert_eq!(Verdict::of(1.0), Verdict::Scalar);
        assert_eq!(Verdict::of(0.999), Verdict::Check);
        assert_eq!(Verdict::of(0.005), Verdict::Check);
        assert_eq!(Verdict::of(0.004), Verdict::Gone);
        // The size of an element changes the bytes, not the cycles.
        let wide = other.gigabytes();
        other.act(&choose("bytes", 0));
        assert!((wide / other.gigabytes() - 8.0).abs() < 1e-9);
        assert!(other.reached("bytes=1"));
    }

    #[test]
    fn runs_settle_as_the_statistics_say() {
        let mut runs = Runs::new(&fig("meas-runs").set("noise", 4));
        assert_eq!(runs.count, 5);
        // No run is faster than the undisturbed program.
        runs.count = Runs::MOST;
        let times = runs.times();
        assert!(times.iter().all(|t| *t >= 200.0));
        let all = Summary::of(&times);
        // Exponential disturbances of 4%: the mean sits 4% above the
        // floor, the median 4% × ln 2 above it, and s is 4% of it.
        assert!((all.mean - 208.0).abs() < 1.5, "{all:?}");
        assert!((all.median - 200.0 * (1.0 + 0.04 * 2f64.ln())).abs() < 1.5);
        assert!((all.sd - 8.0).abs() < 1.5);
        assert!(all.min < 200.2);
        // More runs never raise the minimum.
        let mut least = f64::MAX;
        for count in (5..=200).step_by(5) {
            runs.count = count;
            let now = runs.summary().min;
            assert!(now <= least);
            least = now;
        }

        // Another job hits about one run in ten, and lifts the mean far
        // more than the median; the minimum does not move.
        let calm = Runs::new(&fig("meas-runs").set("noise", 4).set("runs", 30));
        let mut hit = calm.clone();
        hit.act(&press("outliers"));
        assert_eq!((0..30).filter(|i| hit.hit(*i)).count(), 3);
        assert_eq!((0..30).filter(|i| calm.hit(*i)).count(), 0);
        let (calm, hit) = (calm.summary(), hit.summary());
        assert_eq!(calm.min, hit.min);
        assert!(hit.mean - calm.mean > 5.0 * (hit.median - calm.median));
        let lesson = measuring();
        let explain = &question(&lesson, "stat").explain;
        for part in [
            format!(
                "lift the mean from {} to {} ms",
                ms(calm.mean),
                ms(hit.mean)
            ),
            format!("moves from {} to {} ms", ms(calm.median), ms(hit.median)),
            format!("stays at {} ms", ms(hit.min)),
            "another job hit 3 of the 30 runs".to_owned(),
        ] {
            assert!(explain.contains(&part), "{part}");
        }
        // The question's own figure is the one with the other job about.
        let spec = question(&lesson, "stat").figure.clone().expect("a figure");
        let shown = Runs::new(&spec);
        assert!(shown.outliers && shown.count == 30);
        assert!(shown.draw().contains("lf-fill-bad"));
        assert!(
            shown
                .readout()
                .starts_with("30 runs: the minimum is 200.2 ms")
        );
    }

    #[test]
    fn a_tight_interval_takes_runs_or_quiet() {
        let lesson = measuring();
        let explain = &question(&lesson, "tight").explain;
        // More runs, five at a time: it takes 50.
        let (mut runs, want) = goal(&lesson, "tight");
        assert!(!runs.reached(&want));
        assert!(runs.readout().contains("4.67% of the median"));
        let mut presses = 0;
        while !runs.reached(&want) {
            runs.act(&press("more"));
            presses += 1;
            assert!(presses <= 40, "it never gets there");
        }
        assert_eq!(presses, 9);
        assert!(
            runs.readout()
                .starts_with("50 runs: the minimum is 200.0 ms")
        );
        assert!(runs.readout().contains("the mean 208.0 ms"));
        assert!(runs.readout().contains("the mean ± 1.93 ms"));
        assert!(explain.contains("± 4.67% of the median"));
        assert!(explain.contains("first drops under 1% at 50 runs"));
        assert!(explain.contains("the mean is 208.0 ± 1.9 ms"));
        assert!(explain.contains("The minimum, 200.0 ms"));
        assert!(runs.draw().contains("lf-good"));
        // Twenty at a time.
        let (mut runs, _) = goal(&lesson, "tight");
        for _ in 0..3 {
            assert!(!runs.reached(&want));
            runs.act(&press("many"));
        }
        assert!(runs.reached(&want) && runs.reached("runs_min=65&runs_max=65"));
        // Or a quieter machine: a new session of five runs, and five more.
        let (mut runs, _) = goal(&lesson, "tight");
        runs.act(&press("many"));
        runs.act(&set("noise", 1.0));
        assert!(runs.reached("runs_max=5&noise=1") && !runs.reached(&want));
        runs.act(&press("more"));
        assert!(runs.reached(&want) && runs.reached("runs_max=10"));
        assert!(explain.contains("at 1% noise, 10 runs are enough"));
        // Setting the slider where it stands does not start again.
        runs.act(&set("noise", 1.0));
        assert!(runs.reached("runs_min=10"));

        // The session stops at 200 runs.
        for _ in 0..20 {
            runs.act(&press("many"));
        }
        assert!(runs.reached("runs_min=200&runs_max=200"));
        assert!(matches!(
            runs.controls().as_slice(),
            [
                Control::Slider { id: "noise", .. },
                Control::Toggle { id: "outliers", .. },
                Control::Button {
                    id: "more",
                    enabled: false,
                    ..
                },
                Control::Button {
                    id: "many",
                    enabled: false,
                    ..
                },
            ]
        ));
        let drawn = runs.draw();
        for part in [
            "200 runs of one program",
            "dashed line: undisturbed, 200 ms",
            "minimum 200.0 ms",
            "median ",
            "(2 × the standard error)",
            "standard error = s ÷ √200",
            "% of the median",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        assert_eq!(drawn.matches("<circle").count(), 200);
    }

    /// A comparison set up as the parameters say.
    fn compare(gain: u32, noise: u32, order: &str, heat: u32, each: usize) -> Compare {
        Compare::new(
            &fig("meas-compare")
                .set("gain", gain)
                .set("noise", noise)
                .set("order", order)
                .set("heat", heat)
                .set("each", each),
        )
    }

    #[test]
    fn a_session_gives_each_version_its_place() {
        let seq = compare(0, 1, "seq", 1, 5);
        assert_eq!(
            seq.session(),
            [
                false, false, false, false, false, true, true, true, true, true
            ]
        );
        let mix = compare(0, 1, "mix", 1, 5);
        assert_eq!(
            mix.session(),
            [
                false, true, false, true, false, true, false, true, false, true
            ]
        );
        // The machine starts cool and heats towards 10% slower.
        assert_eq!(seq.slowed(0), 0.0);
        assert!(seq.slowed(5) > seq.slowed(4));
        assert!((seq.slowed(20) - 0.1 * (1.0 - (-1f64).exp())).abs() < 1e-12);
        assert!(seq.slowed(10_000) <= 0.1);
        assert_eq!(compare(0, 1, "seq", 0, 5).slowed(50), 0.0);
        // With no heating the order changes nothing at all.
        for each in (5..=40).step_by(5) {
            assert_eq!(
                compare(3, 2, "seq", 0, each).times(),
                compare(3, 2, "mix", 0, each).times()
            );
        }
        // B's own time is lower by its true speed-up: with no noise to
        // speak of, the means say so.
        let mut clean = compare(3, 1, "mix", 0, 40);
        clean.noise = 0.0;
        let (a, b) = clean.summaries();
        assert!((a.mean - 200.0).abs() < 1e-9 && (b.mean - 194.0).abs() < 1e-9);
        assert!((clean.measured() - 3.0).abs() < 1e-9);
        assert_eq!(clean.shown(), Shown::Faster);

        // The verdict is about the two intervals.
        let at = |mean: f64, sd: f64| Summary {
            n: 4,
            min: mean,
            median: mean,
            mean,
            sd,
        };
        assert_eq!(Shown::of(&at(200.0, 3.0), &at(196.0, 3.0)), Shown::Nothing);
        assert_eq!(Shown::of(&at(200.0, 1.0), &at(196.0, 1.0)), Shown::Faster);
        assert_eq!(Shown::of(&at(196.0, 1.0), &at(200.0, 1.0)), Shown::Slower);
    }

    #[test]
    fn one_version_after_the_other_fools_the_benchmark() {
        let lesson = measuring();
        let explain = &question(&lesson, "fooled").explain;
        let (mut session, want) = goal(&lesson, "fooled");
        assert!(!session.reached(&want));
        assert!(session.readout().contains("no difference is shown"));
        // All of A first, on the heating machine.
        session.act(&choose("order", 0));
        assert!(session.reached(&want), "{}", session.readout());
        let readout = session.readout();
        for part in [
            "5 runs of each version, all of A, then all of B",
            "A took 201.1 ± 3.3 ms and B took 208.7 ± 1.5 ms",
            "The intervals are apart: B is 3.8% slower.",
            "In truth A and B are the same program.",
        ] {
            assert!(readout.contains(part), "{part} is not in {readout}");
        }
        assert!(explain.contains("A takes 201.1 ± 3.3 ms and B 208.7 ± 1.5 ms"));
        assert!(explain.contains("B is 3.8% slower"));
        let drawn = session.draw();
        for part in [
            "The session, 10 runs from left to right",
            "by 3.6% at the last run",
            "A: 201.1 ± 3.3 ms",
            "B: 208.7 ± 1.5 ms",
            "The verdict is wrong.",
            "lf-bad",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        // More runs do not cure it.
        for each in (5..=40).step_by(5) {
            session.act(&set("each", f64::from(each)));
            assert!(session.reached(&want), "{each}");
        }
        assert!(session.readout().contains("B is 3.5% slower"));
        assert!(explain.contains("3.5% slower"));
        // In turn, or on a machine that keeps its speed, nothing is
        // shown at any number of runs, in either order.
        for each in (5..=40).step_by(5) {
            for (order, heat) in [("mix", 1), ("mix", 0), ("seq", 0)] {
                let honest = compare(0, 1, order, heat, each);
                assert_eq!(honest.shown(), Shown::Nothing, "{order} {heat} {each}");
                assert!(!honest.reached(&want));
            }
        }
        session.act(&choose("order", 1));
        assert!(!session.reached(&want));
        session.act(&choose("order", 0));
        session.act(&press("heat"));
        assert!(!session.reached(&want));
        assert!(session.draw().contains("keeps its speed"));
        // A true difference that is found is not being fooled.
        session.act(&set("gain", 5.0));
        assert!(session.reached("verdict=faster&gain=5") && !session.reached(&want));
    }

    #[test]
    fn a_small_gain_needs_no_bias_and_enough_runs() {
        let lesson = measuring();
        let explain = &question(&lesson, "establish").explain;
        let (mut session, want) = goal(&lesson, "establish");
        assert!(!session.reached(&want));
        let readout = session.readout();
        assert!(
            readout.contains("A took 204.4 ± 3.9 ms and B took 206.4 ± 2.7 ms"),
            "{readout}"
        );
        assert!(explain.contains("takes 206.4 ms against A's 204.4 ms"));
        // One after the other, no number of runs shows it.
        for each in (5..=40).step_by(5) {
            session.act(&set("each", f64::from(each)));
            assert!(session.reached("verdict=unclear"), "{each}");
        }
        let (a, b) = compare(3, 2, "seq", 1, 40).summaries();
        assert!((a.mean - b.mean).abs() < 0.75, "half a millisecond apart");
        // In turn: not at 10 runs of each, but from 15.
        session.act(&choose("order", 1));
        session.act(&set("each", 10.0));
        assert!(!session.reached(&want));
        assert_eq!(
            format!("{:.1}", compare(3, 2, "mix", 1, 10).measured()),
            "1.8"
        );
        session.act(&set("each", 15.0));
        assert!(session.reached(&want), "{}", session.readout());
        assert!(session.readout().contains("B is 3.3% faster"));
        assert!(explain.contains("1.8% at 10 runs of each"));
        assert!(explain.contains("3.3% at 15"));
        for each in (15..=40).step_by(5) {
            session.act(&set("each", f64::from(each)));
            assert!(session.reached(&want), "{each}");
        }
        assert!(session.draw().contains("lf-good"));
        // Or on a machine that keeps its speed, in either order.
        for order in ["seq", "mix"] {
            assert_eq!(compare(3, 2, order, 0, 10).shown(), Shown::Nothing);
            for each in (15..=40).step_by(5) {
                assert_eq!(compare(3, 2, order, 0, each).shown(), Shown::Faster);
            }
        }
        let (mut session, _) = goal(&lesson, "establish");
        session.act(&press("heat"));
        session.act(&set("each", 15.0));
        assert!(session.reached(&want));
        // Changing B is not the task.
        session.act(&set("gain", 5.0));
        assert!(!session.reached(&want));

        // Long sessions have no letters in the strip, short ones do.
        let long = compare(0, 1, "mix", 1, 40).draw();
        assert!(long.contains("The session, 80 runs") && !long.contains("lf-tiny\">A<"));
        let short = compare(0, 1, "mix", 1, 20).draw();
        assert_eq!(short.matches("lf-tiny\">A<").count(), 20);
        assert_eq!(short.matches("lf-tiny\">B<").count(), 20);
        assert_eq!(long.matches("<circle").count(), 80);
    }

    #[test]
    fn the_tail_grows_with_the_fan_out() {
        assert_eq!(any_slow(0.01, 1), 1.0 - 0.99);
        assert!((any_slow(0.01, 100) - 0.633_967_658_726_770_9).abs() < 1e-12);
        assert_eq!(any_slow(0.5, 2), 0.75);
        // The simulated requests follow the formula, as a sample does,
        // and a request that met a slow call keeps it as calls are added.
        for slow in ["5", "1", "0.1"] {
            let mut before = 0;
            for calls in 1..=Tail::MOST {
                let tail = Tail::new(&fig("meas-tail").set("calls", calls).set("slow", slow));
                let hit = tail.simulated();
                assert!(hit >= before);
                before = hit;
                let expected = tail.share() * Tail::REQUESTS as f64;
                assert!(
                    (hit as f64 - expected).abs() < 25.0,
                    "{slow} {calls}: {hit}"
                );
            }
        }

        let lesson = measuring();
        let (mut tail, want) = goal(&lesson, "half");
        assert!(!tail.reached(&want));
        assert!(tail.readout().contains("9.6% of requests"));
        // Slide close, then step.
        tail.act(&set("calls", 66.0));
        let mut presses = 0;
        while !tail.reached("share_min=50") {
            assert!(!tail.reached(&want));
            tail.act(&press("more"));
            presses += 1;
        }
        assert_eq!(presses, 3);
        assert!(tail.reached(&want), "{}", tail.readout());
        assert!(tail.readout().contains("which is more than half"));
        tail.act(&press("fewer"));
        assert!(!tail.reached(&want) && tail.readout().contains("which is less than half"));
        // Another backend is another answer.
        tail.act(&press("more"));
        tail.act(&choose("slow", 0));
        assert!(!tail.reached(&want) && tail.reached("p=5&calls=69"));
        assert_eq!(calls_for_half(0.05), 14);
        tail.act(&choose("slow", 2));
        tail.act(&set("calls", 200.0));
        assert!(tail.reached("p=0.1&calls_max=200") && !tail.reached("share_min=50"));

        // The figure as the lesson shows it.
        let shown = Tail::new(&fig("meas-tail").set("calls", 100));
        let drawn = shown.draw();
        for part in [
            "100 calls: 63.4% of requests meet a slow call",
            "1 − 0.99¹⁰⁰",
            "= 63.40%",
            "200 simulated requests",
            "backend calls per request",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        // Just under and just over a half read differently.
        let at = |calls: u32| Tail::new(&fig("meas-tail").set("calls", calls)).draw();
        assert!(at(68).contains("= 49.51%") && at(69).contains("= 50.02%"));
        assert_eq!(drawn.matches("lf-fill-bad").count(), shown.simulated());
        assert!(drawn.contains(&format!("{} of 200", shown.simulated())));
        // The buttons stop at the ends.
        let mut edge = Tail::new(&fig("meas-tail").set("calls", 1));
        edge.act(&press("fewer"));
        assert!(edge.reached("calls=1"));
        assert!(edge.readout().starts_with("With 1 call per request"));
        edge.act(&set("calls", 500.0));
        edge.act(&press("more"));
        assert!(edge.reached("calls=200"));
    }
}
