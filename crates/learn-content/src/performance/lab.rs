//! The lab: ten experiments at a terminal, each predicted before it is run.
//!
//! Its material is the crate under `learn/labs/performance`. Every program
//! in it was built and run on the shared two-core ARM server (Neoverse N1,
//! rustc 1.99) with the load under 2, and the output quoted is that
//! server's. An ordinary user may not open a performance counter there, so
//! the `sudo perf` commands of experiments 2 and 3 were not run, and
//! nothing was run on macOS: the steps say so where it matters. No question
//! asks for a figure that depends on the machine.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    let lab = Lesson::new("performance", "lab", "Measure, predict, measure again", 90)
        .lab()
        .summary("Run ten experiments at a terminal, each predicted first: a harness and the benchmark the optimiser deletes, counters and a profile of a program with one hot function, an array of structs against separate arrays, a matrix walked both ways, one accumulator against eight, your own STREAM, a grain-size curve, a sum that stops at 2²⁴, and a scaling table worked out by hand.")
        .text(
            "The lessons gave you the models: what a timing has to survive before it means anything, where a profiler looks, what a cache line holds, why one accumulator is slow, how much memory a core can draw, what handing out work costs, what a float forgets, and what a scaling table hides. This lab makes you use them. There are ten experiments, and each time you **predict first**, then run, then explain the difference between the two.

The programs print times, and the times are your machine's. The questions never ask for them: every question gives its own numbers or asks for a reason, and its answer is the same on every machine. Where a step shows a time, it was measured on the shared two-core ARM server (Neoverse N1, a clock of about 3 GHz) at a quiet moment, and it is an illustration. Compare the pattern, not the digits.

Do the lab on both machines if you can. The server gives you Linux and `perf`, though an ordinary user is refused its counters there, and the second and third experiments say what to do about that. The Mac gives you another processor to explain: cache lines of 128 bytes, two kinds of core, and no `perf` at all. Everything else runs on both. You need Rust 1.88 or newer, and nothing is downloaded. With the default sizes no experiment takes more than 128 MiB of memory or more than a few seconds.",
        )
        .task(
            "**Get the lab.** From the root of the repository, copy it out, so that what you change is yours:

```bash
cp -r learn/labs/performance ~/perf-lab
```

```bash
cd ~/perf-lab
```

```bash
cargo build --release
```

The build ends with a line starting `Finished`. If `cargo` answers that it could not choose a version, `rustup default stable` sets a default toolchain.

```bash
cargo test
```

The first `test result` line reads `ok. 5 passed`: the lab's stopwatch, its random generator and its two sums do what they say. The lines after it report no tests for each of the ten programs.

```bash
uptime
```

The last three numbers are the load averages: how many processes wanted a core, averaged over the last 1, 5 and 15 minutes. When the first is near the number of cores or above it, your timings share their cores with something else. Wait, or expect them to move by tens of percent. Look again before each experiment that uses every core: the seventh, the eighth and the tenth.

`README.md` has a table of the ten experiments and the argument each program takes to enlarge its data. Every file under `src/bin/` is short, says at its top how it is run, and names its lesson. Read a file before you run it.",
        );
    let lab = measuring_part(lab);
    let lab = memory_part(lab);
    let lab = parallel_part(lab);
    numbers_part(lab).text(
        "**What you can do now**

- Time a piece of code so that the number means something: a release build, several runs, the minimum, `black_box`, and a check in cycles for each element.
- Get an IPC from `perf stat`, from `/usr/bin/time -l` on the Mac, or from a time and a count of instructions, and say what it tells you.
- Predict a profile's number of samples and its error before you record it, and hold it against the program's own clock.
- Explain a gap between two layouts or two loop orders in lines fetched and bytes for each nanosecond, and say when there will be no gap.
- Read a loop's assembly for its chains of adds, and say what more accumulators will buy and what they will not.
- Measure what one thread and all threads draw from memory, and turn the two rates into the largest speed-up a streaming loop can reach.
- Choose a grain from the cost of handing out a task.
- Say where an `f32` sum stops, what Kahan's four lines cost, and when a wider total is the cheaper cure.
- Turn a column of times into speed-up, efficiency and the Karp-Flatt fraction, and read the trend.

Keep the folder. Every program takes its size as an argument: change one, predict, and run it again.

Next: the course's build, a matrix multiply taken from the naive loop to near BLAS, with every step predicted before it is measured.",
    )
}

/// Experiments 1 to 3: the harness, the counters, a profile.
fn measuring_part(lab: Lesson) -> Lesson {
    lab.choice(
        "deleted",
        "`src/bin/e1_harness.rs` times this, where `data` holds four million `f64`:

```rust
let start = Instant::now();
let _unused: f64 = data.iter().sum();
let t = start.elapsed();
```

Built with `--release`, the program reports `80ns in all, 0.000 ns per element` for it. What does the same line report in a debug build, made by `cargo run` without `--release`?",
        &[
            "About 80 ns again: a result that nobody uses is never computed, in any build",
            "A real time, several times longer than an honest release run: a debug build deletes nothing and optimises nothing",
            "A real time, the same as an honest release run: the two builds differ only in their checks",
            "A real time, shorter than an honest release run: a debug build skips the optimiser's passes, and those are what take the time",
        ],
        1,
        "In the release build the optimiser sees a sum whose result nobody reads, and removes the loop. The 80 ns are two readings of the clock with nothing between them: the server's clock moves in steps of 40 ns, so you will see a step or two there, or none. It is the easiest wrong benchmark to write, and the check from the measuring lesson catches it: 4 000 000 elements in 80 ns would be a fifty-thousandth of a nanosecond for each, and no core adds a number in a ten-thousandth of a cycle.

A debug build keeps every line as written. The sum is really done, by code that was not optimised: a function call for every element, to the closure that does the add, and every value stored to the stack and loaded again. On the shared two-core server it took about 6.7 ns for each element, against about 0.8 for the release build's honest run.

So a debug build makes the wrong benchmark look right, and every right one look bad. The last answer mixes up two times: the optimiser's passes cost time when you compile, and save it when you run. Time release builds, and put `black_box` round the input and round the result, which is the third thing the program does.",
    )
    .task(
        "**The harness, measured first.** Every later experiment trusts `src/lib.rs`, so read it first. `time` runs a piece of work once and passes its result through `black_box`. `bench` throws one warm-up run away and times the rest. `Runs` gives their minimum, median and maximum. Then read `src/bin/e1_harness.rs`, which uses the stopwatch on one sum over 4 000 000 numbers, and run it:

```bash
cargo run --release --bin e1_harness
```

```
build: release (optimised)
7 runs of a sum over 4000000 f64:
  run  1     3.092 ms
  run  2     3.104 ms
  run  3     3.215 ms
  run  4     3.257 ms
  run  5     3.233 ms
  run  6     3.255 ms
  run  7     3.237 ms
  min 3.092 ms, median 3.233 ms, max 3.257 ms
  0.773 ns per element, from the minimum
result unused:      80ns in all, 0.000 ns per element
through black_box:  3.252824ms in all, 0.813 ns per element
```

That is the shared two-core server at a quiet moment. Hold your output against it in three places.

- **The spread.** Here the slowest run is 5% above the fastest. The same seven runs a little earlier, with another job on the machine, went from 3.15 to 3.66 ms, which is 16%. Noise only ever adds time, so the minimum is the figure that moves least, and it is the one this lab reports everywhere. On the Mac, a run several times slower than its neighbours may have landed on an efficiency core.
- **`result unused`.** The question's line. Nothing was added, and the time says so.
- **`through black_box`.** One honest run again, in line with the seven above it.

Check the honest figure against the machine, as the measuring lesson taught. 0.773 ns at about 3 GHz is 2.3 cycles for each element, and a floating-point add on this core has a latency of 2 cycles. The sum runs at the pace of its one chain of additions. The sixth experiment breaks that chain.

Before the next command, say which of the three summary figures you expect to move most when there are 30 runs in place of 7.

```bash
cargo run --release --bin e1_harness -- 30
```

The maximum has the most to gain from more runs: one disturbance is enough to raise it. The minimum can only creep down, and the median hardly moves.

Now the debug build of the same file:

```bash
cargo run --bin e1_harness
```

```
build: debug (not optimised)
7 runs of a sum over 4000000 f64:
  run  1    27.175 ms
  run  2    27.056 ms
  run  3    27.018 ms
  run  4    26.987 ms
  run  5    27.107 ms
  run  6    27.671 ms
  run  7    26.930 ms
  min 26.930 ms, median 27.056 ms, max 27.671 ms
  6.733 ns per element, from the minimum
result unused:      27.002276ms in all, 6.751 ns per element
through black_box:  26.966316ms in all, 6.742 ns per element
```

The three figures agree now, because nothing was deleted, and they agree on a time nearly nine times the release build's. Neither build's number is wrong. Only one of them is about the program you would ship.",
    )
    .about(
        "ipc",
        "`e2_stat chase` builds a table of 32 MiB and then follows a chain of indices through it, every hop to a place it could not know before the hop before it returned. From start to end the program keeps one core busy for 0.9 s at 3 GHz, and executes 162 000 000 instructions. What is its IPC, the instructions for each cycle?",
        0.06,
        0.005,
        "",
        "0.9 s at 3 GHz are 2 700 000 000 cycles, and 162 000 000 ÷ 2 700 000 000 = 0.06: one instruction every 17 cycles.

The core is not slow. A hop is five instructions, and one of them loads from a place that is in no cache and whose address was not known until the hop before it returned. So the core can neither fetch ahead nor work on two hops at once, and it waits about 250 cycles for each. An IPC far below 1 is the mark of a program that waits for memory, as the lesson Where the time goes said.

`e2_stat lookup` is the opposite. It executes 9 000 000 000 instructions in about 0.8 s, which are 2 400 000 000 cycles: an IPC near 3.75. Its table is 2 KiB and stays in the first-level cache, and no lookup waits for the one before it.

The sum you just did is also what is left when the counters are not yours to read. A time and a clock rate give the cycles, and the instructions of a short loop can be counted in its disassembly.",
    )
    .hint("Cycles are seconds × cycles a second. IPC is instructions ÷ cycles.")
    .task(
        "**Count with `perf stat`.** Do this experiment on the server: `perf` is a Linux tool, and the end of the step says what the Mac has in its place. Read `src/bin/e2_stat.rs`: two loops that do nothing but look numbers up in a table. Run each plainly first.

```bash
./target/release/e2_stat chase
```

```
chase: 10000000 hops in 0.82 s, 82.46 ns a hop
```

```bash
./target/release/e2_stat lookup
```

```
lookup: 2000000000 lookups in 0.79 s, 0.40 ns a lookup
```

On the shared two-core server the two take the same time, and `lookup` does two hundred times as many steps in it. The counters say why, if you may read them. Ask the kernel:

```bash
cat /proc/sys/kernel/perf_event_paranoid
```

The server answers `4`. At 2 or less you may count your own processes as an ordinary user. At 4 you may not, and this is what the refusal looks like:

```bash
perf stat ./target/release/e2_stat chase
```

```
chase: 10000000 hops in 0.84 s, 84.10 ns a hop

 Performance counter stats for './target/release/e2_stat chase':

   <not supported>      cpu-cycles:u                     #      nan GHz  cycles_frequency

       0.921961444 seconds time elapsed

       0.908842000 seconds user
       0.008803000 seconds sys
```

There is no error, and the exit status is 0. But `<not supported>` stands where the cycles should be, none of the other counters is printed at all, and the three times at the bottom are all that is left. If your `perf stat` does print its counters, read the IPC from them and go on to the last paragraph. Otherwise there are three ways on. Take each one that is open to you.

**With root.** The kernel setting shuts out ordinary users only, so `sudo perf` may count. That is why these two commands need root. Leave the setting itself alone on a machine you share, since it decides what every user may observe.

```bash
sudo perf stat -e cycles,instructions ./target/release/e2_stat chase
```

```bash
sudo perf stat -e cycles,instructions ./target/release/e2_stat lookup
```

The lab was written without root, so these two were not run and there is no output to paste. You should see something like this: a line of `cycles` and a line of `instructions` for each program, with their ratio beside the instructions. Work the ratio out yourself as well. Expect an IPC below 0.1 for `chase` and between 3 and 4 for `lookup`. The counts take in the kernel's work and the building of the table, so they will be near the question's numbers and not equal to them. If root gets `<not supported>` too, the machine is a virtual one whose counters are hidden from it, and nothing you can set will change that.

**Without root.** Do what the question did. The `user` line is the CPU time, and times the clock rate it is the cycles. The instructions of loops this short can be counted in the disassembly: in the server's build `chase` executes 5 for each hop, and `lookup` 18 for every 4 lookups. That gives a calculated IPC in place of a counted one. It is the weaker evidence, and for two programs this far apart it is enough.

**On the Mac.** macOS has no `perf`, but its own `time` reads the same two counters. Give the full path, because the `time` built into the shell knows no `-l`:

```bash
/usr/bin/time -l ./target/release/e2_stat chase
```

Among the lines it prints after the times there should be `instructions retired` and `cycles elapsed` (this was not run for the lab either). Divide the first by the second, and do the same for `lookup`.

Whichever way you took, say in one sentence each why `chase` has the IPC it has and why `lookup` has its own, before you go on.",
    )
    .task(
        r#"**Find the hot function.** Read `src/bin/e3_hot.rs`. Each round calls `fill`, `checksum` and `tally` on one table, and the program times the three calls with its own clock. Two clock readings round a call of tens of microseconds cost nothing; round a call of a few nanoseconds they would be most of what is measured. Build the program the way a profiler wants it: optimised, with debug information (the `profiling` profile in `Cargo.toml`), and with frame pointers, so that every sample can be walked back to `main`.

```bash
RUSTFLAGS="-C force-frame-pointers=yes" cargo build --profile profiling --bin e3_hot
```

```bash
./target/profiling/e3_hot
```

```
4000 rounds over 65536 rows: checksum f7fce7c8b9ad8154, fullest tally 337
by the program's own clock, 2.57 s in all:
  fill       10.7%
  checksum   82.2%
  tally       7.1%
```

The first line is the same on every machine, since the generator is fixed. The shares are the shared two-core server's. On another processor they shift, and a profile taken there has to shift with them: the program's own clock is the truth you hold the profiler against.

Predict the profile before you take it. A profiler that samples at 99 Hz takes 99 samples for every second a core is busy. For the server's run that is 2.57 × 99, about 254 samples, of which about 209 should fall in `checksum`. The lesson's standard error for a share p out of n samples, √(p × (1 − p) ÷ n), is √(0.822 × 0.178 ÷ 254) = 0.024 here. So a profile that says anything from 77% to 87% agrees with the clock. Work out the same three numbers for your own run.

On the server, recording needs root for the same reason as counting:

```bash
sudo perf record -F 99 -g -- ./target/profiling/e3_hot
```

```bash
sudo perf report --stdio --no-children
```

Without root the first command is refused. Its last two lines are `Error:` and `Failure to open any events for recording.`, after a notice that suggests lowering `perf_event_paranoid`: leave that setting as it is. With root, neither command was run when the lab was written. You should see something like this: `perf record` lets the program print its lines and then says how many samples it wrote to `perf.data`, and the report lists the functions by their share of the samples, `checksum` at the top, each with the chain of callers that `-g` and the frame pointers made possible. Hold three things against your prediction: the number of samples, the share of `checksum`, and the order of `fill` and `tally`. A few samples will lie in the kernel and in the start of the program, which the program's own clock never saw.

```bash
rm -f perf.data
```

The file is root's, since root wrote it. The folder is yours, so you may remove it.

On the Mac the same kind of profile comes from Instruments (its Time Profiler), or from `samply`, which shows it in the browser. `samply` is a download (`cargo install samply`) and was not run for the lab:

```bash
samply record ./target/profiling/e3_hot
```

Where you may use no profiler at all, the program's three lines are a profile already, made by instrumenting. It answers only the question you built into it, while a sampling profiler also finds the function you did not think of."#,
    )
}

/// Experiments 4 to 6: layout, loop order, accumulators.
fn memory_part(lab: Lesson) -> Lesson {
    lab.number(
        "lines",
        "The fourth experiment's `Event` is 64 bytes long:

```rust
struct Event {
    user: u64,
    time: u64,
    amount: f32,
    kind: u32,
    payload: [u8; 40],
}
```

A loop adds up the `amount` of 1 000 000 events. When they are kept as a `Vec<Event>`, it has to load 1 000 000 cache lines of 64 bytes. When the amounts are kept in a `Vec<f32>` of their own, how many lines does it load?",
        62_500.0,
        "lines",
        "A line of 64 bytes holds 16 values of 4 bytes, so the loop loads 1 000 000 ÷ 16 = 62 500 lines: 4 MB through the cache in place of 64 MB. On your Mac a line is 128 bytes and holds two events or 32 amounts, and the ratio is 16 again. It is 64 ÷ 4, the bytes loaded for each byte used, and the line's size drops out of it.

Sixteen times fewer lines is not sixteen times less time, and the experiment shows the two ends of that. With few events everything is in the first-level cache, no line is fetched at all, and the two layouts tie. With many, the array of structs is held up by memory, and the separate array is held up by something else that memory never slowed down. On the shared two-core server the gap was about 4.5 times. Work out what you expect for the large case from the two limits before you read the step's account of it.",
    )
    .hint("How many `f32` fit in one line of 64 bytes?")
    .task(
        "**One field out of sixty-four bytes.** Read `src/bin/e4_layout.rs`: the `Event` of the question, a loop that adds up `amount` over a `Vec<Event>`, and the same loop over a `Vec<f32>` that holds the amounts and nothing else. Both are timed for 256 events and for 1 000 000.

```bash
cargo run --release --bin e4_layout
```

```
an Event is 64 bytes, its amount 4
   events  as structs   array of structs   separate arrays
      256       16 KiB           0.62 ns            0.63 ns   for each event
  1000000    62500 KiB           3.04 ns            0.67 ns   for each event
```

Four numbers from the shared two-core server, and each has a reason. Give yours before you read these.

- At 256 events the layouts tie. The structs take 16 KiB, which the first-level cache holds, so no line is fetched from anywhere. What is left is one add for each event at the pace of its chain, about 2 cycles.
- At 1 000 000 events the separate array is hardly slower than at 256, although its 4 MB no longer fit in the first level. It is read as a stream, the prefetcher keeps ahead of it, and the chain of adds stays the limit.
- The array of structs falls to 3.04 ns for each event: 4.5 times slower, not 16. Count its traffic. 64 bytes in 3.04 ns are 21 GB/s, about what one thread can draw from this machine's memory, as the seventh experiment will measure. The loop waits for bytes of which it uses one in sixteen.

So the gap is the ratio of two limits: what memory delivers, and what one accumulator can add. Both are different on your Mac. Work out the same two rates from your own large row, bytes for each nanosecond for the structs and cycles for each add for the column, and say which limit each loop is at.",
    )
    .choice(
        "walk",
        "`e5_walk` adds up an n × n matrix of `f64` twice: row after row, and column after column. The additions are the same, and only their order differs. It does this for n = 32, a matrix of 8 KiB, and for n = 4 096, a matrix of 128 MiB. What do you expect?",
        &[
            "By columns is many times slower at both sizes: it never reads two neighbours one after the other",
            "The two orders tie at n = 32, and by columns is many times slower at n = 4 096",
            "The two orders tie at both sizes: the same additions take the same time",
            "By columns is slower at n = 32 only: at n = 4 096 neither order fits in a cache, so both pay the same",
        ],
        1,
        "At n = 32 the whole matrix is in the first-level cache, and stays there whatever the order. An element costs one add either way.

At n = 4 096 nothing stays. By rows, the loop moves 8 bytes a step: a new line every eighth element, in a stream the prefetcher follows, so 128 MiB cost hardly more for each element than 8 KiB did. By columns, one step is a whole row further on, 32 768 bytes: a new line at every element, and a new page as well, so the address translation misses too. On the shared two-core server that was about 0.8 ns an element by rows and 9.6 by columns, twelve times.

The last answer has it backwards. Not fitting in a cache is cheap for the loop that reads in order and dear for the one that jumps, which is the whole of the loop-order lesson.",
    )
    .task(
        "**The same additions in two orders.** Read `src/bin/e5_walk.rs`: `by_rows` and `by_columns` differ only in which index the inner loop moves.

```bash
cargo run --release --bin e5_walk
```

```
    n      matrix    by rows   by columns
   32       8 KiB    0.67 ns      0.72 ns   for each element
 4096  131072 KiB    0.81 ns      9.62 ns   for each element
```

Work out your own two ratios: across the large row, and down the `by rows` column. The first is the price of the wrong order. The second is the price of leaving the cache when the order is right, and on the shared two-core server it is small.

Now a matrix that is a little smaller. Predict whether `by columns` gets faster, slower or stays as it is:

```bash
cargo run --release --bin e5_walk -- 4000
```

```
    n      matrix    by rows   by columns
   32       8 KiB    0.67 ns      0.73 ns   for each element
 4000  125000 KiB    0.81 ns      5.41 ns   for each element
```

1.8 times as fast, for 5% less data. No counter was read for this, so take the reason as likely and not as shown. With n = 4 096 one step down a column is 32 768 bytes, a power of two, and all the lines of a column compete for the same few sets of each cache: the warning about sets in the loop-order lesson. Eight columns share those lines, and each of the eight has to fetch them again from further out. With n = 4 000 the lines of a column spread over the sets and stay in the second-level cache, and seven columns in eight find them there. What remains is a new page at every step.

A size that is a power of two is the worst case for a walk like this, and the size people reach for first. When a benchmark looks too bad, time the size beside it as well. Your Mac has larger caches, pages of 16 KiB and lines of 128 bytes, so its two tables will differ from these: explain your own.",
    )
    .number(
        "chains",
        "A core adds floats with a latency of 2 cycles, can start 2 such adds in every cycle, and has registers that hold 4 lanes of `f32`. A sum with one accumulator therefore adds one element every 2 cycles. `sum_eight` keeps eight accumulators, and the compiler puts them in two registers. While the data is in the first-level cache, how many times faster than the one accumulator is it?",
        8.0,
        "times",
        "Each register is a chain of its own: one add every 2 cycles, and each add takes in 4 elements. Two chains make 8 elements every 2 cycles, against 1. Eight times.

That is not yet the core's limit. It can start 2 adds a cycle, which with 4 lanes is 8 elements a cycle, or 16 times the one accumulator. Two chains with a latency of 2 start only one add in each cycle. Reaching the limit takes 4 registers, sixteen accumulators, as the vectorisation lesson worked out with its latency and its adds for each cycle.

On the shared two-core server the two measured 0.667 ns and 0.085 ns for each element, 7.8 times apart, and 0.667 ns is 2 cycles at 3 GHz. You will see the two chains in the assembly.",
    )
    .hint("How many elements does one register take in with each add, and how often can each register add?")
    .task(
        "**One chain, and two chains of four.** Read `src/sums.rs`: `sum_one` is the plain loop, and `sum_eight` adds element i to accumulator i mod 8. `src/bin/e6_sum.rs` times both, over 4 096 values and over 16 000 000.

```bash
cargo run --release --bin e6_sum
```

```
  elements     memory   one accumulator   eight accumulators
      4096      16 KiB         0.667 ns            0.085 ns   for each element, 7.8 times faster
  16000000   62500 KiB         0.706 ns            0.261 ns   for each element, 2.7 times faster
```

The first row is the question, on the shared two-core server. Now look at what the compiler made of the two functions. The file stands alone, so `rustc` can be asked for its assembly directly:

```bash
rustc --edition 2024 -O --crate-type lib --emit asm=sums.s src/sums.rs
```

```bash
grep -n 'fadd' sums.s
```

Open `sums.s` at the lines the search names. On the server the loop of `sum_one` is this:

```
.LBB1_3:
        ldp     s1, s2, [x12, #-8]
        subs    x13, x13, #4
        fadd    s0, s0, s1
        fadd    s0, s0, s2
        ldp     s1, s2, [x12], #16
        fadd    s0, s0, s1
        fadd    s0, s0, s2
        b.ne    .LBB1_3
```

Four adds in a turn, and every one of them is `fadd s0, s0, …`: each needs the `s0` that the add before it made. The compiler unrolled the loop and gained nothing by it, because it may not reorder floating-point additions, as the vectorisation lesson explained. The loop of `sum_eight`:

```
.LBB0_2:
        ldp     q2, q3, [x10], #32
        cmp     x10, x9
        fadd    v1.4s, v2.4s, v1.4s
        fadd    v0.4s, v3.4s, v0.4s
        b.ne    .LBB0_2
```

Two adds in a turn, into `v1.4s` and `v0.4s`: four lanes each, and neither waits for the other. Those are the question's two chains. The scalar `fadd` lines that the search shows after this loop add up the eight totals and the elements left over, once, at the end.

Your Mac is an ARM machine too, so its file uses the same instructions. Its labels are spelt differently and its loops may be unrolled differently, so read the registers: `s` for one float, `v` with `.4s` for four.

Then the second row of the table. Over 64 MB the one accumulator is nearly as fast as in the cache: it never asked memory for much. The eight accumulators fall from 0.085 ns to 0.261 ns, because they can add faster than this memory delivers: 4 bytes in 0.261 ns are 15 GB/s. In the words of the roofline lesson, the first loop is compute-bound at both sizes, and the second is compute-bound in the cache and memory-bound outside it. A faster kernel pays only while its data arrives fast enough.",
    )
}

/// Experiments 7 and 8: memory bandwidth, and the grain of a parallel loop.
fn parallel_part(lab: Lesson) -> Lesson {
    lab.number(
        "stream",
        "A triad, `a[i] = b[i] + q * c[i]` over arrays far larger than the caches, moves 12 GB/s when it runs on one thread. The machine's memory delivers at most 18 GB/s to all its cores together. What speed-up over one thread does the triad reach on 4 threads?",
        1.5,
        "times",
        "The bandwidth lesson's rule: speed-up = min(n, B ÷ d) = min(4, 18 ÷ 12) = 1.5. Each thread would like 12 GB/s. Two of them already ask for 24 and get 18, and the third and the fourth add nothing. The efficiency is 75% on two threads and 37.5% on four, with no fault anywhere in the program.

The experiment measures the two numbers of that rule on your own machines: d from the row for one thread, and B from the row after which the rate stops rising. On the shared two-core server the rate was about 23 GB/s on one thread and 41.5 on two. It was still rising, so two cores do not reach that machine's B.",
    )
    .hint("Each thread asks for 12 GB/s. How many times does that go into what the memory delivers?")
    .task(
        "**Your own STREAM.** Read `src/bin/e7_triad.rs`. It runs the triad over three arrays of 4 000 000 `f64`, 96 MB in all, on 1, 2, 4, … threads up to every core the machine has, and prints the best of ten passes as a rate. The rate is counted as STREAM counts it: 24 bytes for each element, two values read and one written. Look at `uptime` first. This experiment and the next need the cores to themselves.

```bash
cargo run --release --bin e7_triad
```

```
triad over 3 arrays of 4000000 f64 (96 MB), the best of 10 passes
threads   best pass   GB/s as STREAM counts
      1     4.17 ms    23.0
      2     2.31 ms    41.5
```

Check one row by hand: 4 000 000 elements of 24 bytes are 96 MB, and 96 MB in 4.17 ms are 23.0 GB/s. On the shared two-core server the second thread adds 80%. A run at a busy moment gave 13.7 and 24.0 GB/s for the same two rows: this measurement feels everything else that uses the memory.

Your Mac has more rows. Find the row after which the rate stops rising. That rate is its B, the first row is its d, and B ÷ d is the largest speed-up a loop of this kind will reach there, however many threads you give it. Two things to keep in mind as you read the Mac's rows. The thread counts beyond its number of performance cores take in the efficiency cores, which are slower. And if its caches are large, enlarge the arrays, so that the triad measures memory and not a cache:

```bash
cargo run --release --bin e7_triad -- 8
```

That is 192 MB. Wherever the store to `a` first reads the line it is about to overwrite, the write-allocate read of the lesson, the true traffic is a third above the rate printed: 32 bytes move for every 24 counted.",
    )
    .number(
        "grain",
        "A parallel sum hands out its work in tasks of `grain` items. Handing out one task costs 20 ns, and adding one item costs 0.25 ns. What is the smallest grain for which the handing out takes no more than 5% of the time?",
        1520.0,
        "items",
        "The share of the handing out is 20 ÷ (grain × 0.25 + 20). For that to be 0.05 or less, grain × 0.25 + 20 has to be 400 or more: grain × 0.25 ≥ 380, so the grain is at least 1 520 items. With a grain of 1 the same sum gives 20 ÷ 20.25, and 99% of the time goes to handing out.

Read the result as a rule about time, not about items: a task has to hold some hundreds of nanoseconds of work before a hand-out of 20 ns stops showing, and more where the hand-out is dearer. Past that point a coarser grain buys almost nothing, and it starts to cost when the work is uneven or the cores are, because a few large tasks cannot be shared out again. The curve you are about to draw falls steeply, goes flat, and has nothing to offer at its far end.",
    )
    .hint("The share is 20 ÷ (grain × 0.25 + 20). Set it to 0.05 and solve for the grain.")
    .task(
        "**The grain-size curve.** Read `src/bin/e8_grain.rs`. Its `sum` is the function of the false-sharing lesson: every thread claims `grain` items with one `fetch_add` on a shared counter, adds them up, and comes back for more. The program times a plain loop as the baseline, and then `sum` on every core at each grain from 1 item to one task for each thread. It prints the best of three runs, in nanoseconds for each item.

```bash
cargo run --release --bin e8_grain
```

```
16000000 items, summed by one plain loop: 0.28 ns an item
on 2 threads, the best of 3 runs:
     grain      tasks   ns an item
         1   16000000      12.01
         4    4000000       3.15
        16    1000000       1.03
        64     250000       0.57
       256      62500       0.47
      1024      15625       0.29
      4096       3907       0.20
     16384        977       0.16
     65536        245       0.16
    262144         62       0.15
   1048576         16       0.16
   4194304          4       0.16
   8000000          2       0.15
```

Read the shared two-core server's curve from the top.

- At a grain of 1 an item costs 12 ns, against 0.28 for the plain loop: two threads are some forty times slower than one. Every item pays for a `fetch_add` on a counter that both cores write, so the counter's cache line travels between them for the whole run.
- Each row has a quarter of the tasks of the row above it, and at first the time falls by nearly as much: 12.01, 3.15, 1.03. The handing out is still almost all of the time.
- Near a grain of 1 024 the two threads draw level with the plain loop, at 0.29. Every row above that one is a parallel program that loses to a serial one.
- From 16 384 on the curve is flat at 0.15 or 0.16, which is 1.8 to 1.9 times the plain loop on two cores. Coarser tasks buy nothing more.

Find the same four places in your own curve. Two of them move with the machine. The grain at which the curve goes flat is higher where the hand-out is dearer, and more threads at one counter make it dearer. And the last row, one task for each thread, is the one that cannot be shared out again. On the Mac its tasks are equal and its cores are not, so if that row is slower than the rows above it, say why.",
    )
}

/// Experiments 9 and 10: a sum that stops, and a scaling table.
fn numbers_part(lab: Lesson) -> Lesson {
    lab.number(
        "ones",
        "A loop starts with an `f32` total of 0 and adds 1.0 to it twenty million times. What is the total at the end?",
        16_777_216.0,
        "",
        "An `f32` has 24 significant bits, so every whole number up to 2²⁴ = 16 777 216 is exact. Above it the neighbours are 2 apart. 16 777 216 + 1 lies exactly half-way between two of them, a tie goes to the neighbour whose last bit is 0, and that is 16 777 216 itself. From then on every add changes nothing, without an error and without a warning: the last 3 222 784 additions are lost.

The total is the same on every machine that follows IEEE 754, which is why this question can ask for it.

The program also does the sum with Kahan's four lines from the lesson on floating-point error, and gets 20 000 000 exactly, with the same 24 bits. When the total sticks, the 1.0 that was lost goes into the compensation, the next term is 2.0, and 2.0 is a step this total can take. (When a tie rounds up instead, the compensation holds the excess and the next term is 0. Either way nothing is lost for good.)",
    )
    .hint("How many significant bits does an `f32` have, and what is the gap between neighbouring values just above 2²⁴?")
    .task(
        "**A sum that stops.** Read `src/bin/e9_precision.rs`: `plain` adds one number to an `f32` total again and again, `kahan` does the same with the four lines of the compensated sum, and `wide` keeps its total in an `f64`.

```bash
cargo run --release --bin e9_precision
```

```
1.0 added 20000000 times:
  plain f32        16777216.000    0.68 ns an add
  Kahan f32        20000000.000    2.70 ns an add
  plain f64        20000000.000    0.67 ns an add
0.1 added 10000000 times:
  plain f32         1087937.000    0.67 ns an add
  Kahan f32         1000000.000    2.69 ns an add
  plain f64         1000000.015    0.68 ns an add
```

The six totals are the same wherever you run this, your Mac included. The times are the shared two-core server's.

- **The plain sum of 0.1** is 8.8% too large, which is stranger than a sum that stops. Once the total has passed 524 288, neighbouring `f32` values are 0.0625 apart, and total + 0.1 is rounded to the nearest of them: every add becomes 0.125. Between 131 072 and 524 288 it was the other way: every add was rounded down to 0.09375. The two errors do not cancel.
- **Kahan** is right to the last digit both times, and costs four times the plain loop. Its four operations hang on one another through `c` and `sum`, so a turn takes 4 × 2 cycles, and 8 cycles at 3 GHz are 2.7 ns. The compiler may not simplify the four lines to the one they equal on paper, for the reason it could not vectorise `sum_one`: it does not reorder floating-point arithmetic.
- **The `f64` total** costs what the plain `f32` one costs, and is right here. Its `1000000.015` is what ten million copies of the `f32` nearest to 0.1 add up to, since that value is a little more than 0.1: the error that is left came in with the input. A wider total is often the cheapest cure. Kahan is for when the widest type you have is not enough.

Now a prediction of your own. In `main`, change the first case from `(1.0f32, 20_000_000u32)` to `(2.0f32, 40_000_000u32)`, and say where the plain `f32` sum of twos will stop. Then run the command again. It stops at 33 554 432, which is 2²⁵: the neighbours above it are 4 apart, and 2.0 is exactly half of that.",
    )
    .about(
        "karp",
        "A parallel job is timed on 1, 2, 4 and 8 threads:

```
threads   time
      1   96 s
      2   50 s
      4   30 s
      8   24 s
```

What is the Karp-Flatt fraction e of the row for 4 threads, in percent?",
        8.33,
        0.05,
        "%",
        "S = 96 ÷ 30 = 3.2, so 1/S = 0.3125, and 1/p = 0.25. Then e = (0.3125 − 0.25) ÷ (1 − 0.25) = 0.0625 ÷ 0.75 = 0.0833, or 8.33%.

The other rows give 4.17% for 2 threads and 14.29% for 8. One row says no more than its efficiency does. The three together say what kind of loss this is: e rises from row to row, and a serial part would give the same e in every row. Something grows with the number of threads, which the lesson on scaling laws called overhead. This is the table of the false-sharing lesson, and that lesson is the list of suspects.

The last experiment hands you times and leaves the columns to you. Its job has a serial part that you set, so Amdahl's law says what to expect. For a serial fraction of 0.10 it gives 1 ÷ (0.10 + 0.90 ÷ 2) = 1.82 on two threads, 3.08 on four and 4.71 on eight, and never 10.",
    )
    .hint("S = 96 ÷ 30. Then e = (1/S − 1/p) ÷ (1 − 1/p), with p = 4.")
    .task(
        "**A scaling table of your own.** Read `src/bin/e10_scaling.rs`. The job is 500 000 passes of `sum_eight` over 16 KiB that stay in each core's cache. A share of the passes, 10% unless you say otherwise, is done by the main thread alone, and the rest is split evenly over the threads. Check `uptime`, and then:

```bash
cargo run --release --bin e10_scaling
```

```
500000 passes, 10% of them serial, the best of 5 runs
threads     time
      1    175 ms
      2     97 ms
```

The program prints times and nothing else. On paper, give every row below the first three more columns: the speed-up S = T(1) ÷ T(p), the efficiency E = S ÷ p, and e = (1/S − 1/p) ÷ (1 − 1/p). For the one such row of the shared two-core server, S = 175 ÷ 97 = 1.80, E = 90%, and e = (0.5543 − 0.5) ÷ 0.5 = 0.109. Amdahl's law promised 1.82 for a serial fraction of 0.10, and e gives back the tenth that was put in and a little more. Let the program check your columns:

```bash
cargo run --release --bin e10_scaling -- 10 table
```

```
500000 passes, 10% of them serial, the best of 5 runs
threads     time   speed-up   efficiency   Karp-Flatt e
      1    176 ms       1.00         100%
      2     98 ms       1.80          90%          0.111
```

Where does the little more come from? Take the serial part out and see what is left:

```bash
cargo run --release --bin e10_scaling -- 0 table
```

```
500000 passes, 0% of them serial, the best of 5 runs
threads     time   speed-up   efficiency   Karp-Flatt e
      1    175 ms       1.00         100%
      2     90 ms       1.95          97%          0.028
```

Nothing is serial now, and e is not 0. Starting the threads, and whatever else the machine was doing, cost about 3%. So e collects everything that is not speed-up, and only its course down the table tells a serial part, with the same e in every row, from the other losses. The server has one row to offer. Your Mac has several. Is its e the same in each? Look hardest at the first row that needs the efficiency cores, and decide whether what you see there is the program or the machine.

One prediction more. What does Amdahl's law give on two threads when half of the passes are serial? Work it out, and then run:

```bash
cargo run --release --bin e10_scaling -- 50 table
```

It gives 1 ÷ (0.5 + 0.5 ÷ 2) = 1.33, and the server measured 1.31.

Two cautions go with every such table. The row for one thread here is the same job with one thread started for it, which costs far less than a millisecond. Where the parallel version carries real overhead even when it runs alone, the baseline has to be the plain serial program, as the false-sharing lesson said. And the machine has to be quiet. When another job held one of the server's two cores, the second command above printed 176 ms and 192 ms: a speed-up of 0.92, and an e of 1.175, a serial fraction greater than the whole job.

Last, do the same arithmetic on the table of the seventh experiment, where a rate stands in for a time: S = 41.5 ÷ 23.0 = 1.80, and e = 0.11 again. No part of that loop is serial either. What e collects there is the memory the two threads share and the cost of starting them for every pass, and one row cannot tell the two apart.",
    )
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("performance.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// The option the choice `key` marks as right.
    fn chosen(key: &str) -> String {
        match answer(key) {
            Answer::Choice { options, correct } => options[correct].clone(),
            other => panic!("{key} is not a choice: {other:?}"),
        }
    }

    /// The text of every task, joined.
    fn tasks() -> String {
        let steps = lab().steps;
        let bodies = steps.iter().filter_map(|s| match s {
            Step::Do { body } => Some(body.as_str()),
            _ => None,
        });
        bodies.collect::<Vec<_>>().join("\n")
    }

    /// The prompt of every question, joined.
    fn prompts() -> String {
        let lab = lab();
        let prompts: Vec<&str> = lab.questions().map(|q| q.prompt.as_str()).collect();
        prompts.join("\n")
    }

    /// Everything the lab says: texts, tasks, prompts and explanations.
    fn all() -> String {
        let mut out = String::new();
        for step in lab().steps {
            match step {
                Step::Text { body } | Step::Do { body } => out.push_str(&body),
                Step::Question(q) => {
                    out.push_str(&q.prompt);
                    out.push('\n');
                    out.push_str(&q.explain);
                }
                Step::Figure { .. } => {}
            }
            out.push('\n');
        }
        out
    }

    /// The lab's material.
    fn material() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../learn/labs/performance")
    }

    /// One file of the material, as text.
    fn read(file: &str) -> String {
        std::fs::read_to_string(material().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
    }

    /// The ten programs, in the order of the experiments.
    const PROGRAMS: [&str; 10] = [
        "e1_harness",
        "e2_stat",
        "e3_hot",
        "e4_layout",
        "e5_walk",
        "e6_sum",
        "e7_triad",
        "e8_grain",
        "e9_precision",
        "e10_scaling",
    ];

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "performance.lab");
        assert_eq!(lab.title, "Measure, predict, measure again");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lab.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let mut tasks = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    tasks += 1;
                    assert!(body.starts_with("**"), "a task with no name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                    // One command to a block.
                    for block in body.split("```bash\n").skip(1) {
                        let command = block.split("```").next().unwrap_or_default();
                        assert_eq!(command.trim_end().lines().count(), 1, "{command}");
                    }
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => {
                    assert!(q.figure.is_none());
                    assert_eq!(q.prompt.matches("```").count() % 2, 0, "an open fence");
                    for text in [&q.prompt, &q.explain, &q.hint] {
                        assert!(!text.contains('\u{2014}'), "an em dash in {}", q.id);
                        assert!(!text.contains('\t'), "a tab in {}", q.id);
                    }
                }
            }
            let (Step::Text { body } | Step::Do { body }) = step else {
                continue;
            };
            assert!(!body.contains('\u{2014}'), "an em dash");
            assert!(!body.contains('\t'), "a tab");
        }
        // Getting the lab, and the ten experiments.
        assert_eq!(tasks, 11);
    }

    /// Every question is a prediction: the step after it is the task that
    /// runs what was predicted.
    #[test]
    fn a_prediction_comes_before_its_task() {
        let lab = lab();
        for pair in lab.steps.windows(2) {
            if let [Step::Question(q), next] = pair {
                assert!(matches!(next, Step::Do { .. }), "{} predicts no task", q.id);
            }
        }
    }

    #[test]
    fn the_material_is_there() {
        let dir = material();
        let tasks = tasks();
        assert!(tasks.contains("cp -r learn/labs/performance ~/perf-lab"));
        for file in [
            "README.md",
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "src/lib.rs",
            "src/sums.rs",
        ] {
            assert!(dir.join(file).is_file(), "{file}");
        }
        assert!(tasks.contains("`README.md`"));
        assert!(tasks.contains("`src/lib.rs`") && tasks.contains("`src/sums.rs`"));
        // Every program is there, is read in a step, is named in the
        // README, and names its lesson.
        let readme = read("README.md");
        for program in PROGRAMS {
            let file = format!("src/bin/{program}.rs");
            assert!(dir.join(&file).is_file(), "{file}");
            assert!(tasks.contains(&format!("`{file}`")), "{file} is never read");
            assert!(readme.contains(program), "{program} is not in the README");
            assert!(read(&file).contains("//! Lesson: "), "{file}");
        }
        // Every program is run by a step, as the step says.
        for run in [
            "cargo run --release --bin e1_harness\n",
            "cargo run --release --bin e1_harness -- 30\n",
            "cargo run --bin e1_harness\n",
            "./target/release/e2_stat chase\n",
            "./target/release/e2_stat lookup\n",
            "perf stat ./target/release/e2_stat chase\n",
            "./target/profiling/e3_hot\n",
            "cargo run --release --bin e4_layout\n",
            "cargo run --release --bin e5_walk\n",
            "cargo run --release --bin e5_walk -- 4000\n",
            "cargo run --release --bin e6_sum\n",
            "cargo run --release --bin e7_triad\n",
            "cargo run --release --bin e7_triad -- 8\n",
            "cargo run --release --bin e8_grain\n",
            "cargo run --release --bin e9_precision\n",
            "cargo run --release --bin e10_scaling\n",
            "cargo run --release --bin e10_scaling -- 10 table\n",
            "cargo run --release --bin e10_scaling -- 0 table\n",
            "cargo run --release --bin e10_scaling -- 50 table\n",
        ] {
            assert!(tasks.contains(&format!("```bash\n{run}```")), "{run}");
        }
        // Build output and what the steps make stay out of the repository.
        let ignored = read(".gitignore");
        for made in ["target", "sums.s", "perf.data"] {
            assert!(ignored.lines().any(|l| l == made), "{made} is not ignored");
        }
        // The profile of the third experiment is defined, and the command
        // that uses it is the one the manifest and the program give.
        let manifest = read("Cargo.toml");
        assert!(manifest.contains("[profile.profiling]\ninherits = \"release\"\ndebug = true"));
        assert!(manifest.contains("[workspace]") && manifest.contains("[dependencies]\n\n"));
        let build = "RUSTFLAGS=\"-C force-frame-pointers=yes\" cargo build --profile profiling --bin e3_hot";
        assert!(tasks.contains(&format!("```bash\n{build}\n```")));
        assert!(manifest.contains(build) && read("src/bin/e3_hot.rs").contains(build));
        assert!(readme.contains(build));
        // The lab needs the Rust that `as_chunks` came with.
        assert!(read("src/sums.rs").contains("as_chunks::<8>()"));
        assert!(all().contains("Rust 1.88 or newer") && readme.contains("Rust 1.88 or newer"));
    }

    /// What the steps quote from the material is what the material says.
    #[test]
    fn the_quotes_match_the_material() {
        let tasks = tasks();
        let prompts = prompts();

        // Lines the programs print as they stand, and the steps show.
        for (file, printed) in [
            (
                "src/bin/e4_layout.rs",
                "   events  as structs   array of structs   separate arrays",
            ),
            (
                "src/bin/e5_walk.rs",
                "    n      matrix    by rows   by columns",
            ),
            (
                "src/bin/e6_sum.rs",
                "  elements     memory   one accumulator   eight accumulators",
            ),
            (
                "src/bin/e7_triad.rs",
                "threads   best pass   GB/s as STREAM counts",
            ),
            ("src/bin/e8_grain.rs", "     grain      tasks   ns an item"),
            (
                "src/bin/e10_scaling.rs",
                "threads     time   speed-up   efficiency   Karp-Flatt e",
            ),
            ("src/bin/e10_scaling.rs", "println!(\"threads     time\");"),
        ] {
            assert!(read(file).contains(printed), "{printed} is not in {file}");
            let shown = printed
                .trim_start_matches("println!(\"")
                .trim_end_matches("\");");
            assert!(tasks.contains(&format!("\n{shown}\n")), "{shown}");
        }

        // Lines with a number in them: the format in the file, and the
        // line the default arguments make of it in the step.
        for (file, format, default, shown) in [
            (
                "src/bin/e1_harness.rs",
                "{runs} runs of a sum over {N} f64:",
                "const N: usize = 4_000_000;",
                "7 runs of a sum over 4000000 f64:",
            ),
            (
                "src/bin/e1_harness.rs",
                "result unused:      {t:?} in all, {:.3} ns per element",
                "arg(1, 7)",
                "result unused:      80ns in all, 0.000 ns per element",
            ),
            (
                "src/bin/e2_stat.rs",
                "{which}: {steps} {unit}s in {seconds:.2} s, {:.2} ns a {unit}",
                "arg(2, 10_000_000)",
                "chase: 10000000 hops in 0.82 s, 82.46 ns a hop",
            ),
            (
                "src/bin/e2_stat.rs",
                "(steps, seconds, \"lookup\")",
                "arg(2, 2_000_000_000)",
                "lookup: 2000000000 lookups in 0.79 s, 0.40 ns a lookup",
            ),
            (
                "src/bin/e3_hot.rs",
                "{rounds} rounds over {ROWS} rows: checksum {sum:016x}, fullest tally {most}",
                "const ROWS: usize = 65_536;",
                "4000 rounds over 65536 rows: checksum f7fce7c8b9ad8154, fullest tally 337",
            ),
            (
                "src/bin/e3_hot.rs",
                "by the program's own clock, {all:.2} s in all:",
                "arg(1, 4000)",
                "by the program's own clock, 2.57 s in all:",
            ),
            (
                "src/bin/e4_layout.rs",
                "an Event is {} bytes, its amount 4",
                "for n in [256, arg(1, 1_000_000)]",
                "an Event is 64 bytes, its amount 4",
            ),
            (
                "src/bin/e5_walk.rs",
                "for each element",
                "for n in [32, arg(1, 4096)]",
                " 4096  131072 KiB ",
            ),
            (
                "src/bin/e6_sum.rs",
                "for each element, {:.1} times faster",
                "for n in [4096, arg(1, 16_000_000)]",
                "  16000000   62500 KiB ",
            ),
            (
                "src/bin/e7_triad.rs",
                "the best of 10 passes",
                "let n = arg(1, 4) * 1_000_000;",
                "triad over 3 arrays of 4000000 f64 (96 MB), the best of 10 passes",
            ),
            (
                "src/bin/e8_grain.rs",
                "{n} items, summed by one plain loop: {:.2} ns an item",
                "let n = arg(1, 16) * 1_000_000;",
                "16000000 items, summed by one plain loop: 0.28 ns an item",
            ),
            (
                "src/bin/e8_grain.rs",
                "on {threads} threads, the best of 3 runs:",
                "let start = next.fetch_add(grain, Relaxed);",
                "on 2 threads, the best of 3 runs:",
            ),
            (
                "src/bin/e9_precision.rs",
                "{x:?} added {n} times:",
                "(1.0f32, 20_000_000u32), (0.1, 10_000_000)",
                "0.1 added 10000000 times:",
            ),
            (
                "src/bin/e10_scaling.rs",
                "{PASSES} passes, {serial_percent}% of them serial, the best of 5 runs",
                "const PASSES: usize = 500_000;",
                "500000 passes, 10% of them serial, the best of 5 runs",
            ),
            (
                "src/bin/e10_scaling.rs",
                "let data: Vec<f32> = (0..4096)",
                "arg(1, 10)",
                "500000 passes, 0% of them serial, the best of 5 runs",
            ),
        ] {
            let text = read(file);
            assert!(text.contains(format), "{format} is not in {file}");
            assert!(text.contains(default), "{default} is not in {file}");
            assert!(tasks.contains(shown), "{shown} is not shown");
        }

        // The code of the first question is the code of the file.
        let harness = read("src/bin/e1_harness.rs");
        let unused = "let start = Instant::now();\n    let _unused: f64 = data.iter().sum();\n    let t = start.elapsed();";
        assert!(harness.contains(unused));
        assert!(prompts.contains(&unused.replace("\n    ", "\n")));
        // The struct of the question is the struct of the file.
        let layout = read("src/bin/e4_layout.rs");
        let at = layout.find("struct Event {").expect("the struct");
        let event = &layout[at..at + layout[at..].find("\n}").expect("its end") + 2];
        assert_eq!(event.lines().count(), 7);
        assert!(prompts.contains(event), "the fields of Event");
        // The functions the steps name are in the files.
        for (file, name) in [
            ("src/lib.rs", "pub fn time<R>("),
            ("src/lib.rs", "pub fn bench<R>("),
            ("src/lib.rs", "pub struct Runs("),
            ("src/bin/e3_hot.rs", "fn fill("),
            ("src/bin/e3_hot.rs", "fn checksum("),
            ("src/bin/e3_hot.rs", "fn tally("),
            ("src/bin/e5_walk.rs", "fn by_rows("),
            ("src/bin/e5_walk.rs", "fn by_columns("),
            ("src/sums.rs", "pub fn sum_one("),
            ("src/sums.rs", "pub fn sum_eight("),
            (
                "src/bin/e8_grain.rs",
                "fn sum(data: &[u32], threads: usize, grain: usize) -> u64",
            ),
            ("src/bin/e9_precision.rs", "fn plain("),
            ("src/bin/e9_precision.rs", "fn kahan("),
            ("src/bin/e9_precision.rs", "fn wide("),
            ("src/bin/e10_scaling.rs", "sum_eight(black_box(data))"),
        ] {
            assert!(read(file).contains(name), "{name} is not in {file}");
            let name = name
                .trim_start_matches("pub ")
                .trim_start_matches("fn ")
                .trim_start_matches("struct ");
            let name = name.split(['(', '<']).next().unwrap_or_default();
            assert!(tasks.contains(&format!("`{name}`")), "{name} is not named");
        }
        // The command for the assembly is the one the file gives.
        let emit = "rustc --edition 2024 -O --crate-type lib --emit asm=sums.s src/sums.rs";
        assert!(read("src/sums.rs").contains(emit));
        assert!(tasks.contains(&format!("```bash\n{emit}\n```")));
        // The case the ninth step has changed is in the file as quoted.
        assert!(tasks.contains("`(1.0f32, 20_000_000u32)`"));
        // The two programs of the second experiment, and their sizes.
        let stat = read("src/bin/e2_stat.rs");
        assert!(stat.contains("const ENTRIES: usize = 1 << 23;"));
        assert_eq!((1usize << 23) * size_of::<u32>(), 32 << 20);
        assert!(stat.contains("fn lookup(table: &[u64; 256], steps: usize)"));
        assert_eq!(256 * size_of::<u64>(), 2 << 10);
        assert!(prompts.contains("a table of 32 MiB"));
    }

    /// Experiments 1 to 3: every figure the steps work out.
    #[test]
    fn the_measuring_arithmetic_holds() {
        let all = all();
        assert!(chosen("deleted").contains("deletes nothing and optimises nothing"));
        // 80 ns for four million elements.
        let each = 80.0 / 4_000_000.0;
        assert!((1.0 / each - 50_000.0_f64).abs() < 1e-6);
        assert!(all.contains("a fifty-thousandth of a nanosecond"));
        // The spread of the runs shown, and of the earlier ones.
        assert_eq!(((3.257_f64 / 3.092 - 1.0) * 100.0).round(), 5.0);
        assert_eq!(((3.66_f64 / 3.15 - 1.0) * 100.0).round(), 16.0);
        // Cycles for each element, and debug against release.
        assert_eq!((0.773_f64 * 3.0 * 10.0).round() / 10.0, 2.3);
        let slower = 6.733_f64 / 0.773;
        assert!((8.5..9.0).contains(&slower), "nearly nine times: {slower}");

        // The IPC of the question, and of the other program.
        let cycles = 0.9 * 3e9_f64;
        assert_eq!(cycles, 2_700_000_000.0);
        let ipc = 162_000_000.0 / cycles;
        assert!((ipc - 0.06).abs() < 1e-12);
        assert!(right("ipc", "0.06") && right("ipc", "0.06 "));
        assert!(!right("ipc", "0.6") && !right("ipc", "16.7") && !right("ipc", "0.18"));
        assert_eq!((1.0 / ipc).round(), 17.0);
        // 18 instructions for every 4 lookups, two thousand million of them.
        let instructions = 2_000_000_000.0 / 4.0 * 18.0;
        assert_eq!(instructions, 9_000_000_000.0);
        assert_eq!(instructions / (0.8 * 3e9), 3.75);
        // About 80 ns a hop is about 250 cycles; 5 instructions a hop.
        assert_eq!((82.46_f64 * 3.0 / 10.0).round() * 10.0, 250.0);
        let in_the_hops = 5.0 * 10_000_000.0_f64;
        assert!(in_the_hops < 162_000_000.0, "{in_the_hops}");
        assert_eq!(2_000_000_000 / 10_000_000, 200);

        // The profile that is predicted for the server's run.
        let samples = (2.57_f64 * 99.0).round();
        assert_eq!(samples, 254.0);
        assert_eq!((samples * 0.822).round(), 209.0);
        let se = (0.822_f64 * 0.178 / samples).sqrt();
        assert_eq!((se * 1000.0).round(), 24.0);
        assert_eq!(((0.822 - 2.0 * se) * 100.0).round(), 77.0);
        assert_eq!(((0.822 + 2.0 * se) * 100.0).round(), 87.0);
        let shares = 10.7_f64 + 82.2 + 7.1;
        assert!((shares - 100.0).abs() < 1e-9, "{shares}");
        assert!(all.contains("√(0.822 × 0.178 ÷ 254) = 0.024"));
    }

    /// Experiments 4 to 6: lines, traffic and chains.
    #[test]
    fn the_memory_arithmetic_holds() {
        let tasks = tasks();
        // Lines loaded, with lines of 64 bytes and of 128.
        let per_line = 64 / size_of::<f32>();
        assert_eq!(per_line, 16);
        assert_eq!(1_000_000 / per_line, 62_500);
        assert!(right("lines", "62500") && right("lines", "62 500"));
        assert!(!right("lines", "1000000") && !right("lines", "16"));
        assert_eq!((128 / 64, 128 / size_of::<f32>()), (2, 32));
        assert_eq!((1_000_000 * 4, 1_000_000 * 64), (4_000_000, 64_000_000));
        // The rows of the table: sizes in KiB.
        assert_eq!((256 * 64 / 1024, 1_000_000 * 64 / 1024), (16, 62_500));
        // 4.5 times, and 21 GB/s.
        assert_eq!((3.04_f64 / 0.67 * 10.0).round() / 10.0, 4.5);
        assert_eq!((64.0_f64 / 3.04).round(), 21.0);

        // The walk: sizes, strides and ratios.
        assert!(chosen("walk").starts_with("The two orders tie at n = 32"));
        assert_eq!(32 * 32 * 8, 8 << 10);
        assert_eq!(4096 * 4096 * 8, 128 << 20);
        assert_eq!(4096 * 4096 * 8 / 1024, 131_072);
        assert_eq!(4000 * 4000 * 8 / 1024, 125_000);
        assert_eq!(4096 * 8, 32_768);
        let stride: u32 = 4096 * 8;
        assert!(stride.is_power_of_two());
        assert_eq!((9.62_f64 / 0.81).round(), 12.0);
        let less = 1.0 - (4000.0_f64 * 4000.0) / (4096.0 * 4096.0);
        assert_eq!((less * 100.0).round(), 5.0);
        assert_eq!((9.62_f64 / 5.41 * 10.0).round() / 10.0, 1.8);
        // A column of 4 000 lines fits in a second-level cache of 1 MiB,
        // and 8 `f64` share a line.
        let column = 4000 * 64;
        assert!(column < 1 << 20, "{column}");
        assert_eq!(64 / size_of::<f64>(), 8);

        // Chains: elements for each cycle.
        let (latency, starts, lanes) = (2.0_f64, 2.0_f64, 4.0_f64);
        let one = 1.0 / latency;
        let eight = 2.0 * lanes / latency;
        assert_eq!(eight / one, 8.0);
        assert!(right("chains", "8") && !right("chains", "16") && !right("chains", "4"));
        let limit = starts * lanes;
        assert_eq!((limit, limit / one), (8.0, 16.0));
        // Registers needed to keep `starts` adds in flight every cycle.
        assert_eq!(starts * latency, 4.0);
        assert_eq!((0.667_f64 * 3.0).round(), 2.0);
        assert_eq!((0.667_f64 / 0.085 * 10.0).round() / 10.0, 7.8);
        assert_eq!((4.0_f64 / 0.261).round(), 15.0);
        assert_eq!(16_000_000 * 4 / 1024, 62_500);
        // The loops shown hold the adds the text counts.
        let shown = |label: &str| {
            let at = tasks.find(label).expect("the loop");
            tasks[at..at + tasks[at..].find("```").expect("its end")].to_owned()
        };
        assert_eq!(shown(".LBB1_3:\n").matches("fadd    s0, s0, ").count(), 4);
        assert_eq!(shown(".LBB0_2:\n").matches(".4s, ").count(), 4);
        assert_eq!(shown(".LBB0_2:\n").matches("fadd").count(), 2);
    }

    /// Experiments 7 and 8: bandwidth and grain.
    #[test]
    fn the_parallel_arithmetic_holds() {
        let tasks = tasks();
        // The rule of the bandwidth lesson.
        let (d, b) = (12.0_f64, 18.0_f64);
        let speed_up = |n: f64| n.min(b / d);
        assert_eq!(speed_up(4.0), 1.5);
        assert!(right("stream", "1.5") && right("stream", "3/2") && !right("stream", "4"));
        assert_eq!((speed_up(2.0) / 2.0, speed_up(4.0) / 4.0), (0.75, 0.375));
        // The rows shown, as STREAM counts them.
        let megabytes = 4_000_000.0 * 24.0 / 1e6_f64;
        assert_eq!(megabytes, 96.0);
        assert_eq!((megabytes / 4.17 * 10.0).round() / 10.0, 23.0);
        // 2.31 ms is rounded, so the second rate is right to a tenth.
        let second = megabytes / 2.31;
        assert!((second - 41.5).abs() < 0.1, "{second}");
        assert_eq!(((41.5_f64 / 23.0 - 1.0) * 100.0).round(), 80.0);
        assert_eq!(3 * 8_000_000 * 8, 192_000_000);
        let more = 32.0_f64 / 24.0 - 1.0;
        assert!((more - 1.0 / 3.0).abs() < 1e-12, "{more}");

        // The grain of the question.
        let share = |grain: f64| 20.0 / (grain * 0.25 + 20.0);
        assert!(share(1520.0) <= 0.05 && share(1519.0) > 0.05);
        assert!(right("grain", "1520") && right("grain", "1 520"));
        assert!(!right("grain", "1519") && !right("grain", "380") && !right("grain", "1600"));
        assert_eq!((share(1.0) * 100.0).round(), 99.0);
        assert_eq!(1520.0 * 0.25, 380.0);
        // The rows of the curve: the grains and the tasks the program
        // makes of 16 million items on two threads.
        let (n, threads) = (16_000_000_usize, 2);
        let whole = n.div_ceil(threads);
        let mut grains: Vec<usize> = (0..)
            .map(|k| 1 << (2 * k))
            .take_while(|g| *g < whole)
            .collect();
        grains.push(whole);
        assert_eq!(grains.len(), 13);
        for grain in grains {
            let row = format!("\n{grain:10} {:10}   ", n.div_ceil(grain));
            assert!(tasks.contains(&row), "{row}");
        }
        // What the text reads off the curve.
        let slower = 12.01_f64 / 0.28;
        assert!((38.0..45.0).contains(&slower), "some forty times: {slower}");
        assert_eq!((0.28_f64 / 0.15 * 10.0).round() / 10.0, 1.9);
        let falls = [12.01_f64 / 3.15, 3.15 / 1.03];
        assert!(falls.iter().all(|f| (3.0..4.0).contains(f)), "{falls:?}");
    }

    /// `x` added `n` times, as the ninth program's `plain` does it.
    fn plain(x: f32, n: u32) -> f32 {
        let mut sum = 0.0f32;
        for _ in 0..n {
            sum += x;
        }
        sum
    }

    /// The same with the four lines of the program's `kahan`.
    fn kahan(x: f32, n: u32) -> f32 {
        let mut sum = 0.0f32;
        let mut c = 0.0f32;
        for _ in 0..n {
            let y = x - c;
            let t = sum + y;
            c = (t - sum) - y;
            sum = t;
        }
        sum
    }

    /// The same with a total in `f64`, as the program's `wide`.
    fn wide(x: f32, n: u32) -> f64 {
        let mut sum = 0.0f64;
        for _ in 0..n {
            sum += f64::from(x);
        }
        sum
    }

    /// Experiment 9: the totals, added up here as the program adds them.
    #[test]
    fn the_sums_stop_where_the_lab_says() {
        let tasks = tasks();
        // The four lines are the program's.
        let program = read("src/bin/e9_precision.rs");
        for line in [
            "let y = x - c;",
            "let t = sum + y;",
            "c = (t - sum) - y;",
            "sum = t;",
            "sum += f64::from(x);",
        ] {
            assert!(program.contains(line), "{line}");
        }

        let (x, n) = (std::hint::black_box(1.0f32), 20_000_000);
        assert_eq!(plain(x, n), 16_777_216.0);
        assert_eq!(16_777_216_u32, 1 << 24);
        assert_eq!(f32::MANTISSA_DIGITS, 24);
        assert!(right("ones", "16777216") && right("ones", "16 777 216"));
        assert!(!right("ones", "20000000") && !right("ones", "16777217"));
        assert_eq!(20_000_000 - 16_777_216, 3_222_784);
        // The neighbours above 2²⁴ are 2 apart, and the tie goes down.
        assert_eq!(16_777_216.0f32.to_bits() + 1, 16_777_218.0f32.to_bits());
        assert_eq!(16_777_216.0f32 + x, 16_777_216.0);
        assert_eq!(16_777_216.0f32 + 2.0 * x, 16_777_218.0);
        // The six totals, as the program prints them.
        let shown = |name: &str, total: f64| format!("  {name}  {total:>18.3}   ");
        assert!(tasks.contains(&shown("plain f32", f64::from(plain(x, n)))));
        assert!(tasks.contains(&shown("Kahan f32", f64::from(kahan(x, n)))));
        assert!(tasks.contains(&shown("plain f64", wide(x, n))));
        assert_eq!((kahan(x, n), wide(x, n)), (20_000_000.0, 20_000_000.0));

        let (x, n) = (std::hint::black_box(0.1f32), 10_000_000);
        let (a, b, c) = (plain(x, n), kahan(x, n), wide(x, n));
        assert_eq!((a, b), (1_087_937.0, 1_000_000.0));
        assert!(tasks.contains(&shown("plain f32", f64::from(a))));
        assert!(tasks.contains(&shown("Kahan f32", f64::from(b))));
        assert!(tasks.contains(&shown("plain f64", c)));
        assert!(tasks.contains("  plain f64         1000000.015   "));
        assert_eq!(((f64::from(a) / 1e6 - 1.0) * 1000.0).round(), 88.0);
        // What one add of 0.1 becomes, by the size of the total.
        let next = f32::from_bits(524_288.0f32.to_bits() + 1);
        assert_eq!(next - 524_288.0, 0.0625);
        assert_eq!(600_000.0f32 + x - 600_000.0, 0.125);
        assert_eq!(2_000_000.0f32 + x - 2_000_000.0, 0.125);
        assert_eq!(300_000.0f32 + x - 300_000.0, 0.09375);
        assert_eq!(140_000.0f32 + x - 140_000.0, 0.09375);
        assert_eq!(500_000.0f32 + x - 500_000.0, 0.09375);
        // The `f32` nearest to 0.1 is a little more than 0.1.
        assert!(f64::from(x) > 0.1 && f64::from(x) * 1e7 - 1e6 < 0.016);

        // Kahan's chain, in cycles and in nanoseconds at 3 GHz.
        assert_eq!((4.0_f64 * 2.0 / 3.0 * 10.0).round() / 10.0, 2.7);
        assert_eq!((2.70_f64 / 0.68).round(), 4.0);

        // The sum of twos of the step's last prediction.
        let twos = plain(std::hint::black_box(2.0), 40_000_000);
        assert_eq!(twos, 33_554_432.0);
        assert_eq!(33_554_432_u32, 1 << 25);
        assert_eq!(33_554_432.0f32.to_bits() + 1, 33_554_436.0f32.to_bits());
        assert!(tasks.contains("It stops at 33 554 432, which is 2²⁵"));
    }

    /// The Karp-Flatt fraction of a speed-up `s` on `p` threads.
    fn karp_flatt(s: f64, p: f64) -> f64 {
        (1.0 / s - 1.0 / p) / (1.0 - 1.0 / p)
    }

    /// Amdahl's speed-up for a serial fraction `s` on `p` threads.
    fn amdahl(s: f64, p: f64) -> f64 {
        1.0 / (s + (1.0 - s) / p)
    }

    /// Experiment 10: the columns of every table the lab shows.
    #[test]
    fn the_scaling_columns_are_worked_out() {
        let all = all();
        let two = |x: f64| (x * 100.0).round() / 100.0;
        let three = |x: f64| (x * 1000.0).round() / 1000.0;

        // The table of the question.
        let times = [(1.0, 96.0), (2.0, 50.0), (4.0, 30.0), (8.0, 24.0)];
        let e: Vec<f64> = times[1..]
            .iter()
            .map(|(p, t)| two(100.0 * karp_flatt(96.0 / t, *p)))
            .collect();
        assert_eq!(e, [4.17, 8.33, 14.29]);
        assert_eq!(96.0 / 30.0, 3.2);
        assert_eq!((1.0 / 3.2, 0.3125 - 0.25), (0.3125, 0.0625));
        assert!(right("karp", "8.33") && right("karp", "8.3") && right("karp", "25/3"));
        assert!(!right("karp", "6.25") && !right("karp", "20") && !right("karp", "0.083"));
        for (p, t) in times {
            assert!(all.contains(&format!("{p:7}   {t} s\n")), "{p} {t}");
        }

        // Amdahl's promise for a tenth and for a half.
        let promised: Vec<f64> = [2.0, 4.0, 8.0]
            .iter()
            .map(|p| two(amdahl(0.1, *p)))
            .collect();
        assert_eq!(promised, [1.82, 3.08, 4.71]);
        assert!(amdahl(0.1, 1e12) < 10.0 && two(amdahl(0.1, 1e12)) == 10.0);
        assert_eq!(two(amdahl(0.5, 2.0)), 1.33);
        let back = karp_flatt(amdahl(0.1, 2.0), 2.0);
        assert!((back - 0.1).abs() < 1e-12, "{back}");

        // The server's row, by hand, and the rows the program worked out.
        let s = 175.0_f64 / 97.0;
        assert_eq!((two(s), (100.0 * s / 2.0).round()), (1.80, 90.0));
        assert_eq!((97.0_f64 / 175.0 * 1e4).round() / 1e4, 0.5543);
        assert_eq!(three(0.0543 / 0.5), 0.109);
        assert_eq!(three(karp_flatt(s, 2.0)), 0.109);
        let plain = format!("{:7}  {:5.0} ms\n{:7}  {:5.0} ms\n", 1, 175.0, 2, 97.0);
        assert!(all.contains(&plain), "{plain}");
        for (serial, one, both, s, percent, e) in [
            (10, 176.0, 98.0, 1.80, 90.0, 0.111),
            (0, 175.0, 90.0, 1.95, 97.0, 0.028),
        ] {
            assert!(all.contains(&format!("{serial}% of them serial")));
            // The two rows, as the program lays them out.
            let first = format!("{:7}  {one:5.0} ms  {:9.2}  {:10.0}%\n", 1, 1.0, 100.0);
            let second = format!(
                "{:7}  {both:5.0} ms  {s:9.2}  {percent:10.0}%  {e:13.3}\n",
                2
            );
            assert!(all.contains(&first), "{first}");
            assert!(all.contains(&second), "{second}");
            // The times are printed to the millisecond, so the columns
            // can be off by the rounding and no more.
            let from_ms: f64 = one / both;
            assert!((from_ms - s).abs() < 0.011, "{from_ms} {s}");
            assert!((100.0 * from_ms / 2.0 - percent).abs() < 0.8);
            assert!((karp_flatt(from_ms, 2.0) - e).abs() < 0.012);
        }
        // The disturbed run.
        let disturbed = 176.0_f64 / 192.0;
        assert!((disturbed - 0.92).abs() < 0.005, "{disturbed}");
        assert!((karp_flatt(176.0 / 192.0, 2.0) - 1.175).abs() < 0.012);
        // The seventh experiment's table.
        let s = 41.5_f64 / 23.0;
        assert_eq!((two(s), two(karp_flatt(s, 2.0))), (1.80, 0.11));
        // 500 000 passes over 4 096 values of 4 bytes.
        assert_eq!(4096 * size_of::<f32>(), 16 << 10);
    }
}
