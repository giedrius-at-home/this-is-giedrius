//! Lesson 2: perf, counters and flame graphs.
//!
//! Its figures: a sampling profiler ticking over a program's timeline, a
//! flame graph built from a fixed set of stack samples, a `perf stat`
//! report computed from a cost model of one core, and a data loader's
//! step as the wall clock and as a CPU profile see it.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![profiling()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "perf-sample" => Box::new(Sampler::new(spec)),
        "perf-flame" => Box::new(Flame::new(spec)),
        "perf-stat" => Box::new(Stat::new(spec)),
        "perf-offcpu" => Box::new(OffCpu::new(spec)),
        _ => return None,
    })
}

fn profiling() -> Lesson {
    Lesson::new("performance", "profiling", "Where the time goes", 24)
        .summary("Record a profile with perf, say how far to trust it, read a flame graph and a perf stat report, and put a price on an optimisation before you start it.")
        .text(
            "The measuring lesson gave you a number you can trust: this run takes 6.0 s, give or take. It does not say where the 6 seconds go, and guessing is a poor method: even people who know a program well are regularly wrong about where its time goes. A **profile** answers the question with a measurement.

The standard tool is a **sampling profiler**. It does not follow the program. It interrupts it at a steady rate, and at each interrupt writes down two things: the **instruction pointer** (which instruction was about to run) and the **call stack** (which function called this one, and which called that, back to `main`). Then it lets the program go on. One such record is a **sample**.

A function that takes 30% of the CPU time is the one caught in about 30% of the samples. So a profile is a poll, not a recording: cheap, because between interrupts the program runs at full speed, and approximate, like any poll.

On Linux the profiler is `perf`, which is developed with the kernel. The running example of this lesson is `etl`, a program that reads a compressed CSV file, groups its rows and writes the result:

```bash
perf record -F 99 -g -- ./etl data.csv.gz
perf report
```

- `-F 99`: take 99 samples for every second a thread of the program spends running on a CPU.
- `-g`: record the call stack with each sample, not only the instruction pointer.
- `--`: what follows is the command to run. `-p <pid>` in its place attaches to a process that is already running.

`perf record` writes the samples to a file `perf.data` in the current directory; `perf report` reads it and counts. `perf top` does both live for the whole machine, like `top` with functions in place of processes.

> On your server an ordinary user is refused: `perf record` answers `Access to performance monitoring and observability operations is limited.` Run these commands with `sudo`; the setting behind the refusal comes with `perf stat` below.

> macOS has no `perf`. The same kind of profile comes from Instruments (its Time Profiler, part of Xcode) or from `samply record ./etl`, which shows the result in the Firefox Profiler's viewer. Do the parts about hardware counters on the server.",
        )
        .figure(
            fig("perf-sample").set("program", "uneven").set("rate", 20),
            "One second of a program that spends its time in three functions, in turns of uneven length. Each line through the strip is a sample. The bars compare what the samples say with the truth.",
        )
        .goal(
            "enough",
            "At 20 samples a second for one second the profile is off by many points. Leave the program as it is, and collect enough samples that every function's measured share is within 2 points of its true share.",
            fig("perf-sample").set("program", "uneven").set("rate", 20),
            "program=uneven&within=2",
            "Twenty samples cannot even state a share more finely than in steps of 5 points, and each sample is a draw: twenty draws scatter. Raise the rate and the duration. What counts is their product, the number of samples. Around a hundred samples most settings still miss some share by more than 2 points. With about a thousand the largest error is close to 2 points, sometimes inside and sometimes not. In this figure every setting that collects 1 200 samples or more is within 2.

Watch the lower chart as you do it: the measured share of `parse` swings wildly over the first samples and then settles towards the dashed line. It never stops moving. It only moves less, in proportion to 1 ÷ √n, and the next step puts a number on that.",
        )
        .hint("The error depends on the number of samples: the rate times the seconds. Move both sliders up.")
        .text(
            "How far off can a profile be? Treat each sample as a draw that lands in a given function with probability p, its true share. Over n samples the share you measure has a **standard error** of

```
SE = √( p × (1 − p) ÷ n )
```

For p = 0.5 and n = 20 that is √(0.25 ÷ 20) = 0.11: eleven points. About two times in three the measured share is within one standard error of the truth, and nearly always within two (the same reasoning as for run times in the measuring lesson). The error shrinks with √n, so four times the samples halve it.

The number of samples is not something you set directly:

```
samples = rate × seconds spent on a CPU, added up over the threads
```

A thread that is asleep is not interrupted, so it adds nothing. One busy thread sampled at 99 Hz for 10 s gives 990 samples.

What this means in practice:

- a thousand samples place a function that takes a fifth of the time to within a point or two, which is plenty for deciding where to look;
- they cannot tell a 2% function from a 3% one, and a function absent from the profile may still take a fraction of a percent;
- for a program that runs for a second, raise the rate (`-F 999`) or run the work in a loop. Do not read meaning into 40 samples.

The formula assumes that when a sample falls has nothing to do with what the program is doing. After two questions you will see what happens when that fails.",
        )
        .about(
            "stderr",
            "A profile holds 1 000 samples. A function's true share of the CPU time is 20%. What is the standard error of its measured share, in percentage points?",
            1.26,
            0.05,
            "points",
            "√(0.2 × 0.8 ÷ 1 000) = √0.00016 = 0.0126, which is 1.26 points. So a function that truly takes 20% will usually show as something between 18.7% and 21.3%, and nearly always between 17.5% and 22.5%.

Note what the formula does not contain: the rate, or the length of the run. Only the number of samples matters. A thousand samples taken in 10 s say as much as a thousand taken in an hour.",
        )
        .hint("p = 0.2 and n = 1 000 in √(p × (1 − p) ÷ n). Then times 100 for points.")
        .number(
            "samples",
            "A job keeps 4 threads busy on 4 cores for 10 s. You record it with `perf record -F 99 -g`. How many samples does `perf.data` hold, near enough?",
            3960.0,
            "samples",
            "99 samples a second on each busy core: 99 × 4 × 10 = 3 960. For a function with a true share of 20% that gives a standard error of √(0.2 × 0.8 ÷ 3 960) = 0.64 points.

Had the four threads spent half of the 10 s waiting for a disk, there would be about 1 980 samples, all of them from the half in which the threads ran. Samples measure CPU time, not elapsed time: the last part of this lesson comes back to that.",
        )
        .hint("Each thread is sampled 99 times for every second it runs.")
        .text(
            "Why 99, and not the round 100? Because a great deal of work in a computer is periodic at round rates: a timer that fires every 10 ms, a service that wakes once a second, a loop that handles one frame or one batch per tick. If the sampler ticks at the same rate, or at any rate whose interval is a whole number of the program's periods, every sample falls at the same instant of a period. It sees the same function every time, as a strobe light makes a spinning wheel stand still. This is **lock-step sampling**, a case of aliasing, and no number of samples cures it.

At 99 Hz the interval is 10.101 ms. Against a 10 ms period each sample falls 0.101 ms later in the period than the one before, so 99 samples walk once through the whole of it. That is why the customary rates are 49, 99 and 999: close to a round number, never on one.

Left to itself, `perf record` samples 4 000 times a second. For a program that runs for minutes that means a large file and some slow-down, for accuracy you do not need: 99 Hz for 30 s on a few busy cores is already thousands of samples.",
        )
        .goal(
            "vanish",
            "This program is a loop that takes exactly 10 ms a turn: `parse` for 5 ms, `compute` for 3 ms, `flush` for 2 ms. At 99 Hz the profile is right. Now make `parse`, half of the program's time, vanish from the profile.",
            fig("perf-sample").set("program", "loop").set("rate", 99),
            "gone=parse",
            "Sample at 100 Hz, one sample every 10 ms, and move the first sample to 5 ms or later. Every sample then falls at the same place in the turn, inside `compute` or `flush`, and `parse` is never seen. With the first sample at 0 ms it is the other way round: `parse` reads 100% and the other two vanish. 50, 20 and 10 Hz do the same, because their intervals are 2, 5 and 10 whole turns. 200 Hz looks at two places in the turn, 5 ms apart, and one of the two is always in `parse`.

The profile gives no warning. A hundred samples all in one function look like strong evidence, and the standard error formula, fed with a measured share of 100%, gives an error of zero. The formula assumes the samples are independent of the program. Here they are locked to it.

At 99 or 101 Hz the samples drift through the turn and the shares come out right to within a point.",
        )
        .hint("First pick a rate whose interval is a whole number of 10 ms turns. Then the place in the turn is set by when the first sample falls.")
        .text(
            "`perf report` lists the functions with two percentages. (Its first seven lines, trimmed to three of the columns. It is the profile of `etl` that you are about to see as a picture.)

```
  Children      Self  Symbol
   100.00%     1.00%  [.] main
    46.00%     0.00%  [.] load
    30.00%    30.00%  [.] memcpy
    28.00%     6.00%  [.] parse_csv
    28.00%     0.00%  [.] write
    25.00%     4.00%  [.] group
    18.00%    18.00%  [.] inflate
```

- **Self** is the share of samples in which the instruction pointer was in that function's own code: it was the top of the stack. This is where the CPU actually was.
- **Children** is the share of samples in which the function was anywhere on the stack: its self time plus everything it called. Other tools call this **total** or inclusive time.

`main` is in every sample and does almost nothing itself. `load` has no self time at all: every sample that passed through it was in something it called. The list is sorted by the Children column; `perf report --no-children` sorts by Self, which is the quicker way to the hot code. `[.]` marks code of the program, `[k]` code of the kernel.

A profile is only as good as what the build lets the profiler see.

**Names and lines.** A release build keeps the names of its functions (unless its profile says `strip = true`), but source lines and the names of inlined functions need debug information. It makes the file larger and the code no slower:

```toml
[profile.release]
debug = true
```

**Stacks.** `-g` finds the callers by following the **frame pointer**, a register that links each stack frame to the one below it. An optimising compiler may use that register for something else, and then the stacks come out broken or short. On x86-64 an optimised Rust build does this unless you forbid it:

```bash
RUSTFLAGS=\"-C force-frame-pointers=yes\" cargo build --release
```

On your ARM server `rustc -O` already keeps the frame pointer in every function that calls another, and the flag adds it to the rest, the innermost functions: use it there as well. Where you cannot rebuild, `perf record --call-graph dwarf` copies a piece of the stack (8 192 bytes by default) with every sample and unwinds it afterwards from the debug information: whole stacks, and a far larger `perf.data`.

**Inlining.** A small function inlined into its caller has no frame and no code of its own. Its time is counted as the caller's self time, unless debug information lets the tool name it. A function with a surprisingly large self time is often hiding an inlined callee.",
        )
        .text(
            "A sorted list hides the shape of the program: *who* called `memcpy` so often? A **flame graph**, Brendan Gregg's invention, draws every sampled stack at once. The classic recipe uses the two scripts of his FlameGraph repository (`cargo install flamegraph` and the `inferno` crate give the same picture from Rust tools):

```bash
perf script | stackcollapse-perf.pl | flamegraph.pl > flame.svg
```

`perf script` prints every sample with its stack. The second step folds identical stacks into one line with a count, such as `main;load;parse_csv;to_f64 60`. The third draws them. Four rules read any flame graph:

- Each box is a function on the stack, and the box **below** it is its caller. So **height is stack depth**: tall does not mean slow.
- **Width is the share of samples** in which the function was on the stack at that place: its total time there.
- **The x axis is not time.** Under each caller the callees are sorted by name, so that equal stacks merge into one box. Left to right means nothing.
- The CPU was in a function's own code wherever its box has **nothing on top**. Those flat top edges are the self time, and they are where to look first.

One trap remains. A function called from many places is drawn as many narrow towers, one for each caller, and none of them looks important. Merging the stacks from the top frame downwards gives the **reversed** flame graph (`flamegraph.pl --reverse`): its bottom row is self time by function, with the callers above.

For Python the same picture comes from `py-spy`, a sampling profiler that reads the interpreter's stacks from outside the process:

```bash
py-spy record -o flame.svg -- python train.py
```

It needs no change to the program, and `--pid` attaches it to one that is running (with `sudo` on your server, where `kernel.yama.ptrace_scope` is 1). `--native` adds the frames inside compiled extensions, which is where a NumPy or PyTorch program spends most of its time; it is not available on every platform, so check `py-spy record --help` on the ARM server. The standard library's `cProfile` works the other way, by **instrumentation**: the interpreter calls it at every function call and return. That gives exact call counts, and it slows code made of many small Python calls a great deal while hardly touching one long call into NumPy, so the profile it draws is of a differently balanced program. Sample first.",
        )
        .figure(
            fig("perf-flame"),
            "500 samples of `etl` as a flame graph. Press a box to select its function: every box of that function is outlined and counted. Note that `group` is drawn left of `load`, although the program loads first. Before you press anything: which function has the most self time?",
        )
        .goal(
            "selftime",
            "Select the function in whose own code the CPU spends the most time. It is not the widest box, and it is not the widest flat top either.",
            fig("perf-flame"),
            "top_self=1",
            "`memcpy`. The widest box is `main`, with 100% total and 1% self: every stack starts there. `load` is next at 46% and has no self time at all. The widest flat top is `inflate`, at 18%. But `memcpy` is drawn three times, 10% under each of `parse_csv`, `group` and `encode`, and all three boxes are flat on top: 30% self.

Switch to the reversed graph and it is plain: the bottom row is self time, `memcpy` is its widest box, and the three callers stand on it.

The cure is seldom inside `memcpy`, which the C library has already tuned by hand for the processor. The towers say who copies: `parse_csv` copies every field into a new string, `group` clones every key, `encode` copies every value into a buffer. Fewer copies is a change to those three callers.",
        )
        .hint("A function's self time is the sum of the flat tops of all its boxes. One function has more than one box. The reversed graph adds them up for you.")
        .text(
            "A profile is also a price list. If a function takes a share p of the time and you make it k times faster, the whole program speeds up by Amdahl's law from the first course, applied to one function in place of one processor:

```
speed-up = 1 ÷ ( (1 − p) + p ÷ k )
```

Doubling the speed of a function that takes 20% gives 1 ÷ (0.8 + 0.1) = 1.11: an 11% gain, for what may be a week of work. Deleting it altogether gives at most 1 ÷ 0.8 = 1.25. So read p before you start: nothing you do to a 5% function is worth more than 5%.

Use the total time for the question \"what if this whole step were faster?\" (`load` and everything under it: 46%) and the self time for \"what if this code were faster?\". And profile again after each change: the shares of everything else have grown.",
        )
        .about(
            "amdahl",
            "In this profile `memcpy` has 30% of the samples as self time. You remove copies until the program spends half as long in `memcpy`. By what factor does the whole program get faster?",
            1.176,
            0.01,
            "times",
            "1 ÷ (0.7 + 0.3 ÷ 2) = 1 ÷ 0.85 = 1.176. The run time falls by 15%, half of 30%, and a program that takes 0.85 of the time is 1.176 times as fast: the two numbers describe the same change, so say which one you mean.

Even with no copying left at all the limit is 1 ÷ 0.7 = 1.43. And in the new profile `inflate`, untouched, has grown from 18% to 18 ÷ 0.85 = 21% of a shorter run.",
        )
        .with(fig("perf-flame").set("selected", "memcpy"))
        .hint("p = 0.3 and k = 2. The part you did not touch, 0.7, stays as it is.")
        .text(
            "Sampling says *where*. The processor can also help with *why*. Every core has a **performance monitoring unit** (PMU): a handful of hardware counters, each of which can be set to count one kind of event, such as cycles, instructions completed, branches, mispredicted branches or cache misses. `perf stat` sets them up, runs your program and prints the totals:

```bash
perf stat ./etl data.csv.gz
```

```
 Performance counter stats for './etl data.csv.gz':

          6,000.00 msec task-clock            #    0.996 CPUs utilized
                41      context-switches      #    6.833 /sec
                 0      cpu-migrations        #    0.000 /sec
             2,153      page-faults           #  358.833 /sec
    18,000,000,000      cycles                #    3.000 GHz
     9,000,000,000      instructions          #    0.50  insn per cycle
     1,800,000,000      branches              #  300.000 M/sec
        90,000,000      branch-misses         #    5.00% of all branches

       6.024096386 seconds time elapsed

       5.951000000 seconds user
       0.049000000 seconds sys
```

The counts here are made round so that the arithmetic shows. The layout is the one perf has had for years; the perf 7 on your server names its metrics in the right-hand column (`insn_per_cycle`, `branch_miss_rate`, `cycles_frequency`), and the numbers mean the same. The digits are grouped only where the locale has a separator.

- `task-clock`: the CPU time the program used, over all its threads. Divided by the time elapsed it gives `CPUs utilized`.
- `context-switches`, `cpu-migrations`, `page-faults`: counted by the kernel, not by the PMU. How often the program was taken off a core, moved to another core, or touched a page that was not mapped yet.
- `cycles` and `instructions`: the two that matter most. cycles ÷ task-clock is the clock rate the core really ran at, and cycles ÷ clock rate is time.
- `branches` and `branch-misses`: the branch predictor of the first course, counted.

`cache-misses` is not in the default list. Name the events you want with `-e`, and repeat the run with `-r` for a mean and its spread:

```bash
perf stat -r 5 -e cycles,instructions,branches,branch-misses,cache-misses ./etl data.csv.gz
```",
        )
        .text(
            "Two ratios turn the counts into a diagnosis.

**IPC**, instructions per cycle, is instructions ÷ cycles. A current core can complete four or more instructions in a cycle when nothing holds it up, so:

- an IPC of 2 to 4 is a core that is computing. To go faster, give it fewer instructions (a better algorithm, SIMD) or use more cores;
- an IPC around 1 is a core that stalls part of the time;
- an IPC well under 1 is a core that spends most of its cycles waiting, nearly always for memory. Faster arithmetic will not help it; fewer cache misses will, and that is the next lesson.

IPC compares runs of the same code. It is not a score: a version that does the work in half the instructions at a lower IPC can be the faster one. Time is what counts, and time = instructions ÷ IPC ÷ clock rate.

**Misses per thousand instructions** (MPKI) is misses ÷ instructions × 1 000. It is the useful way to state a miss count, because it turns into a cost. A miss that has to be fetched from memory stalls the core for about 100 ns (the first course), which is about 300 cycles at 3 GHz. One such miss in every thousand instructions therefore adds about 0.3 cycles to each instruction. A mispredicted branch costs about 15 cycles. Treat such a product as an upper estimate: a core can wait for several misses at once. And which cache `cache-misses` counts depends on the processor; `perf list` shows the more precise events it offers.

Hardware counters need two things that you may not have.

**Permission.** The kernel setting `kernel.perf_event_paranoid` decides what an ordinary user may do. At 2, the kernel's own default, you may count and sample your own processes. Ubuntu adds stricter levels, and on your server `cat /proc/sys/kernel/perf_event_paranoid` prints 4: every `perf record` by an ordinary user is refused with `Access to performance monitoring and observability operations is limited.`, and a plain `perf stat` prints `<not supported>` where the cycles should be and none of its other counters, not even the ones the kernel keeps without the PMU: only the elapsed, user and sys times are left. Use `sudo perf`, or lower the setting until the next boot with `sudo sysctl kernel.perf_event_paranoid=2`. On a machine you share, ask first: it changes what every user may observe.

**A PMU the kernel can reach.** A virtual machine has one only if its hypervisor passes it through. Where it does not, the hardware lines read `<not supported>` for root as well, and `perf record` falls back to a plain timer, the `cpu-clock` event: you still get a profile, but no counts of cycles or misses. Your server is a virtual machine that does have one (`ls /sys/bus/event_source/devices` lists `armv8_pmuv3_0`), so permission should be all that stands in the way. A rented cloud machine may have none.",
        )
        .about(
            "ipc",
            "`perf stat -e cycles,instructions,cache-misses` on a tokeniser prints 10 000 000 000 cycles, 8 000 000 000 instructions and 16 000 000 cache-misses. What is its IPC?",
            0.8,
            0.005,
            "",
            "8 000 000 000 ÷ 10 000 000 000 = 0.8 instructions per cycle. That is under 1: for much of the time this core is not computing but waiting.

The cycles also give the time. If the core ran at 2.5 GHz, 10 000 000 000 cycles are 10 ÷ 2.5 = 4 s on the CPU, and `task-clock` would read about 4 000 msec.",
        )
        .hint("Instructions over cycles, not the other way round: more is better.")
        .number(
            "mpki",
            "The same run: 16 000 000 cache-misses in 8 000 000 000 instructions. How many misses is that per thousand instructions?",
            2.0,
            "MPKI",
            "16 000 000 ÷ 8 000 000 000 × 1 000 = 2. Two misses in a thousand instructions sounds like nothing: 99.8% of the instructions miss nothing.

Now price it. At about 300 cycles a miss, 2 misses cost up to 600 cycles per thousand instructions, 0.6 cycles each. The whole run takes 1 ÷ 0.8 = 1.25 cycles an instruction, so close to half of all cycles are spent waiting for those few misses. This is why a miss rate is never judged as a percentage of anything: it is multiplied by its price.",
        )
        .hint("Divide the misses by the instructions, then multiply by 1 000.")
        .figure(
            fig("perf-stat"),
            "A model of one core at 3 GHz running `etl`. One instruction in five is a branch, a mispredicted branch costs 15 cycles and a cache miss 300. The report is computed from the four sliders, and the bar under it shows where the cycles of an average instruction go. Before you move anything: which slider do you expect to matter most?",
        )
        .goal(
            "onefix",
            "The run takes 6.0 s. You have time for one fix, and the work stays the same: 9 billion instructions. Bring the run under 3 s by moving one slider only.",
            fig("perf-stat"),
            "instr=9&moved=1&time_under=3",
            "Only the cache misses can do it. An average instruction costs 0.50 cycles of computing, 0.15 for mispredicted branches (0.2 × 5% × 15) and 1.35 for cache misses (4.5 ÷ 1 000 × 300): 2.00 cycles, an IPC of 0.50, and 9 000 000 000 × 2 ÷ 3 GHz = 6.0 s.

- Double the core's own speed, a base IPC of 4: 0.25 + 0.15 + 1.35 = 1.75 cycles, 5.25 s.
- Remove every misprediction: 0.50 + 1.35 = 1.85 cycles, 5.55 s.
- Cut the misses from 4.5 to 1 per thousand: 0.50 + 0.15 + 0.30 = 0.95 cycles, 2.85 s.

This is Amdahl's law in the counters' own units: two thirds of the cycles are waiting for memory, so everything else put together is worth a third at most. The IPC of 0.50 said so before any arithmetic. Code that computes twice as fast, the first of the three, would have saved an eighth of the time.",
        )
        .hint("An IPC of 0.50 says the core is mostly waiting. The bar under the report shows what for.")
        .text(
            "Everything so far counts time **on a CPU**. A thread that waits (for a disk, a reply from the network, a lock, a `sleep`) is not running, is not interrupted, and leaves no samples. A CPU profile of a job that spends 90% of its life waiting describes the other 10% in fine detail, and its percentages still add up to 100.

`perf stat` gives it away in its first line: `task-clock` against the time elapsed. For a program with one thread, `0.100 CPUs utilized` means it was off the CPU for 90% of the run. With several threads, compare with their number: 8 threads at `2.1 CPUs utilized` are mostly waiting too. `time` shows the same as `real` far above `user` + `sys`.

To see *what* it waits for you need a tool that follows events instead of sampling the CPU:

- `strace -c -f ./etl data.csv.gz` counts the system calls and the time spent in each (the system calls lesson), and `perf trace -s` does the same more cheaply;
- off-CPU profilers record the stack each time a thread is taken off its core, and for how long: `offcputime` from the BCC tools, or `perf record --off-cpu` where perf was built with it (the one on your server was not: `perf record -h` says so);
- for Python, `py-spy dump --pid <pid>` prints what every thread is doing now. Run it three times: a thread found in the same `read` or `acquire` each time is waiting there.

These tools **trace**: they record every event of some kind, where a sampler looks at fixed intervals. Tracing misses nothing and costs something at each event, so a program that makes a million system calls a second is slowed many times over by `strace`. Every measurement disturbs what it measures, the **observer effect**. Sampling keeps the disturbance small and spreads it evenly, which is why it comes first.",
        )
        .figure(
            fig("perf-offcpu"),
            "One step of a data loader's worker: `fetch` waits for storage, then `decode` and `collate` compute. The upper bars show where the wall clock goes, the lower ones what a CPU profile of the same run reports. Lengthen the wait and see which of the two pictures changes.",
        )
        .choice(
            "offcpu",
            "`perf stat` on a data loader's worker shows `0.100 CPUs utilized`, and its flame graph is 80% `decode`. You rewrite `decode` to run twice as fast. What happens to the time a step takes?",
            &[
                "It falls by about 40%: `decode` is 80% of the profile, and half of that is saved.",
                "It falls by about 8%: `decode` is 8% of the wall time.",
                "It falls by about 4%: `decode` is 8% of the wall time, and half of that is saved.",
                "It does not change: a program that mostly waits cannot be made faster.",
            ],
            2,
            "The flame graph's 80% is 80% of the time on the CPU, and that is a tenth of the step. Of a 100 ms step, 90 ms are spent waiting in `fetch`, 8 ms in `decode` and 2 ms in `collate`. Halving `decode` saves 4 ms: the step takes 96 ms, 4% less. By Amdahl, 1 ÷ (0.92 + 0.08 ÷ 2) = 1.04.

The first answer reads a CPU profile as if it were the wall clock, which is the mistake this figure is for. The last is wrong too: the job can be made much faster, only not in `decode`. The 90 ms are the place to work: fetch several files at once, read from a local disk instead of a network filesystem, or pack small files into large ones (the inspecting lesson of the Linux course diagnoses the same case from the kernel's side).",
        )
        .with(fig("perf-offcpu").set("wait", 90).set("decode", 8).set("collate", 2))
        .hint("First turn 80% of the CPU time into a share of the whole step, using the CPUs utilized.")
        .text(
            "**What you can do now**

- Record a profile with `perf record -F 99 -g`, and say how many samples to expect and how far a share can be off: √(p × (1 − p) ÷ n).
- Explain why profilers sample at 99 Hz, and recognise lock-step when a profile looks too clean.
- Read `perf report` and a flame graph: self against total, width, depth, flat tops, and why left to right is not time.
- Build so that the profiler can see: debug information, frame pointers, and what inlining hides.
- Read `perf stat`: time from cycles, IPC, misses per thousand instructions, and what each says about the cause.
- Tell from `CPUs utilized` when a CPU profile is the wrong tool, and what to reach for instead.
- Put a price on an optimisation before doing it: 1 ÷ ((1 − p) + p ÷ k).

Next: cache-friendly data, where the misses that `perf stat` counted are designed away.",
        )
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
    stop(spec.number(name, f64::from(default)), min, max)
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" { "0".to_owned() } else { text }
}

/// A count as `perf` prints it in an English locale: "18,000,000,000".
fn commas(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// `part` as a percentage of `whole`.
fn percent(part: f64, whole: f64) -> f64 {
    if whole > 0.0 {
        100.0 * part / whole
    } else {
        0.0
    }
}

/// The standard error of a share `p` measured from `n` independent
/// samples, as a fraction.
pub fn standard_error(p: f64, n: f64) -> f64 {
    (p * (1.0 - p) / n).sqrt()
}

// A sampling profiler over a program's timeline.

/// The three functions the sampled program runs, in the order of a turn,
/// and the tint of each.
const WORK: [&str; 3] = ["parse", "compute", "flush"];
const TINT: [&str; 3] = ["lf-c1", "lf-c2", "lf-c3"];
/// How long each takes in one turn of the loop, in microseconds.
const TURN: [u64; 3] = [5_000, 3_000, 2_000];
/// One turn of the loop, in microseconds.
const PERIOD: u64 = 10_000;
/// The sampling rates the slider stops at, in samples a second.
const RATES: [u32; 10] = [10, 20, 49, 50, 99, 100, 101, 200, 499, 999];
const MICROS: u64 = 1_000_000;

/// What the sampled program is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// The same 10 ms turn, over and over.
    Loop,
    /// Turns whose three parts vary in length, from a fixed generator.
    Uneven,
}

impl Program {
    fn name(self) -> &'static str {
        match self {
            Self::Loop => "loop",
            Self::Uneven => "uneven",
        }
    }
}

/// A stretch of one function: which of [`WORK`], and when it ends, in
/// microseconds from the start.
pub type Stretch = (usize, u64);

/// What `program` runs during its first `window` microseconds.
pub fn timeline(program: Program, window: u64) -> Vec<Stretch> {
    let mut out = Vec::new();
    let mut now = 0;
    let mut seed: u32 = 2_463_534_242;
    while now < window {
        for (which, fixed) in TURN.into_iter().enumerate() {
            if now >= window {
                break;
            }
            let length = match program {
                Program::Loop => fixed,
                Program::Uneven => {
                    // Between a fifth and nine fifths of the loop's length.
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    fixed / 5 + u64::from(seed >> 8) % (fixed * 8 / 5 + 1)
                }
            };
            now = (now + length).min(window);
            out.push((which, now));
        }
    }
    out
}

/// The samples a profiler takes of `stretches` at `rate` a second, the
/// first one `phase` microseconds after the start: for each, its time in
/// units of 1/`rate` microseconds (so that it is exact) and the function
/// it found.
pub fn samples(stretches: &[Stretch], rate: u32, phase: u64, window: u64) -> Vec<(u64, usize)> {
    let rate = u64::from(rate.max(1));
    let mut out = Vec::new();
    let mut at = 0;
    let mut time = phase * rate;
    while time < window * rate {
        while at < stretches.len() && stretches[at].1 * rate <= time {
            at += 1;
        }
        let Some(&(which, _)) = stretches.get(at) else {
            break;
        };
        out.push((time, which));
        time += MICROS;
    }
    out
}

/// One recording: the program's timeline and the samples taken of it.
#[derive(Clone, Debug)]
struct Recording {
    stretches: Vec<Stretch>,
    samples: Vec<(u64, usize)>,
    window: u64,
}

impl Recording {
    /// The samples that found each function.
    fn counts(&self) -> [usize; 3] {
        let mut counts = [0; 3];
        for &(_, which) in &self.samples {
            counts[which] += 1;
        }
        counts
    }

    /// Each function's true share of the window, in percent.
    fn truth(&self) -> [f64; 3] {
        let mut spent = [0_u64; 3];
        let mut from = 0;
        for &(which, until) in &self.stretches {
            spent[which] += until - from;
            from = until;
        }
        spent.map(|s| percent(s as f64, self.window as f64))
    }

    /// Each function's share of the samples, in percent.
    fn measured(&self) -> [f64; 3] {
        let n = self.samples.len();
        self.counts().map(|c| percent(c as f64, n as f64))
    }

    /// The largest distance between a measured and a true share, in
    /// points.
    fn worst(&self) -> f64 {
        let truth = self.truth();
        let measured = self.measured();
        (0..3)
            .map(|i| (measured[i] - truth[i]).abs())
            .fold(0.0, f64::max)
    }

    /// The functions that take time and were never sampled.
    fn gone(&self) -> Vec<usize> {
        let counts = self.counts();
        let truth = self.truth();
        (0..3)
            .filter(|&i| counts[i] == 0 && truth[i] > 0.0)
            .collect()
    }
}

/// A sampling profiler set on a program of three functions.
#[derive(Clone, Debug)]
pub struct Sampler {
    program: Program,
    /// Which of [`RATES`].
    rate: usize,
    /// When the first sample falls, in microseconds.
    phase: u64,
    /// How long the recording runs, in seconds.
    secs: u32,
}

impl Sampler {
    /// `program` is `loop` or `uneven`, `rate` one of the rates in hertz,
    /// `phase` the first sample's time in milliseconds and `secs` the
    /// length of the recording.
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted = whole(spec, "rate", 99, (1, 999));
        Self {
            program: if spec.text("program", "loop") == "uneven" {
                Program::Uneven
            } else {
                Program::Loop
            },
            rate: RATES.iter().position(|r| *r == wanted).unwrap_or(4),
            phase: u64::from(stop(spec.number("phase", 0.0) * 2.0, 0, 19)) * 500,
            secs: whole(spec, "secs", 1, (1, 10)),
        }
    }

    fn hertz(&self) -> u32 {
        RATES[self.rate]
    }

    fn record(&self) -> Recording {
        let window = u64::from(self.secs) * MICROS;
        let stretches = timeline(self.program, window);
        let samples = samples(&stretches, self.hertz(), self.phase, window);
        Recording {
            stretches,
            samples,
            window,
        }
    }

    /// The first 100 ms: the stretches as tinted boxes, the samples as
    /// lines through them.
    fn strip(&self, svg: &mut Svg, recording: &Recording) {
        const SHOWN: f64 = 100_000.0;
        let x_of = |micros: f64| 8.0 + 384.0 * micros / SHOWN;
        let rate = f64::from(self.hertz());
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "The first 100 ms of the run",
        );
        svg.text(
            (392.0, 14.0),
            "lf-end lf-small",
            &format!("a sample every {} ms", tidy(1000.0 / rate, 3)),
        );
        let mut from = 0.0;
        for &(which, until) in &recording.stretches {
            if from >= SHOWN {
                break;
            }
            let end = (until as f64).min(SHOWN);
            svg.rect(
                (x_of(from), 28.0, x_of(end) - x_of(from), 18.0),
                0.0,
                TINT[which],
            );
            from = until as f64;
        }
        for &(time, _) in &recording.samples {
            let micros = time as f64 / rate;
            if micros >= SHOWN {
                break;
            }
            let x = x_of(micros);
            svg.line((x, 21.0), (x, 49.0), "lf-accent-line lf-thin");
            if self.hertz() <= 200 {
                svg.circle((x, 21.0), 2.0, "lf-dot");
            }
        }
        for (i, name) in WORK.into_iter().enumerate() {
            let x = 8.0 + 84.0 * i as f64;
            svg.rect((x, 55.0, 10.0, 10.0), 2.0, TINT[i]);
            svg.text((x + 14.0, 64.0), "lf-small", name);
        }
        svg.text(
            (392.0, 64.0),
            "lf-end lf-small lf-accent",
            "each line: one sample",
        );
    }

    /// One turn of the loop, with every sample of the recording at the
    /// place in the turn where it fell.
    fn folded(&self, svg: &mut Svg, recording: &Recording) {
        svg.text(
            (8.0, 84.0),
            "lf-small lf-bold",
            "One 10 ms turn, each sample where it fell in it",
        );
        let x_of = |micros: f64| 8.0 + 384.0 * micros / PERIOD as f64;
        let mut x = 8.0;
        for (which, length) in TURN.into_iter().enumerate() {
            let width = 384.0 * length as f64 / PERIOD as f64;
            svg.rect((x, 108.0, width, 24.0), 2.0, TINT[which]);
            svg.text(
                (x + width / 2.0, 124.0),
                "lf-mid lf-small",
                &format!("{} {} ms", WORK[which], length / 1000),
            );
            x += width;
        }
        let rate = u64::from(self.hertz());
        let mut places: BTreeMap<u64, usize> = BTreeMap::new();
        for &(time, _) in &recording.samples {
            *places.entry(time % (PERIOD * rate)).or_default() += 1;
        }
        if places.len() <= 8 {
            for (&place, &count) in &places {
                let x = x_of(place as f64 / rate as f64);
                svg.line((x, 102.0), (x, 134.0), "lf-accent-line");
                svg.circle((x, 102.0), 3.0, "lf-dot");
                svg.text(
                    (x.clamp(46.0, 354.0), 97.0),
                    "lf-mid lf-tiny lf-accent",
                    &format!("{} here", counted(count, "sample", "samples")),
                );
            }
        } else {
            let mut last = f64::NEG_INFINITY;
            for &place in places.keys() {
                let x = x_of(place as f64 / rate as f64);
                if x - last >= 1.5 {
                    svg.line((x, 100.0), (x, 108.0), "lf-accent-line lf-thin");
                    last = x;
                }
            }
            svg.text(
                (392.0, 97.0),
                "lf-end lf-tiny lf-accent",
                &format!("the samples fell in {} different places", places.len()),
            );
        }
        for (ms, class, x) in [
            (0, "", 8.0),
            (5, "lf-mid", x_of(5000.0)),
            (8, "lf-mid", x_of(8000.0)),
            (10, "lf-end", 392.0),
        ] {
            svg.text(
                (x, 145.0),
                &format!("{class} lf-tiny lf-muted"),
                &format!("{ms} ms"),
            );
        }
    }

    /// The measured share of `parse` after each sample, against its true
    /// share.
    fn running(svg: &mut Svg, recording: &Recording) {
        const MIDDLE: f64 = 122.0;
        const PER_POINT: f64 = 1.1;
        let truth = recording.truth()[0];
        let n = recording.samples.len();
        svg.text(
            (8.0, 84.0),
            "lf-small lf-bold",
            "The measured share of parse, sample by sample",
        );
        svg.rect(
            (8.0, MIDDLE - 2.0 * PER_POINT, 384.0, 4.0 * PER_POINT),
            0.0,
            "lf-soft",
        );
        svg.line((8.0, MIDDLE), (392.0, MIDDLE), "lf-rule lf-dash");
        let every = n.div_ceil(192).max(1);
        let mut found = 0;
        let mut d = String::new();
        for (i, &(_, which)) in recording.samples.iter().enumerate() {
            if which == 0 {
                found += 1;
            }
            let taken = i + 1;
            if taken % every == 0 || taken == n {
                let share = percent(f64::from(found), taken as f64);
                let x = 8.0 + 384.0 * taken as f64 / n as f64;
                let y = (MIDDLE - PER_POINT * (share - truth)).clamp(102.0, 142.0);
                let _ = write!(d, "{}{x:.1} {y:.1}", if d.is_empty() { "M" } else { " L" });
            }
        }
        svg.path(&d, "lf-none lf-accent-line");
        svg.text(
            (8.0, 97.0),
            "lf-tiny lf-muted",
            &format!(
                "dashed: its true share, {}%; shaded: within 2 points of it",
                tidy(truth, 1)
            ),
        );
        svg.text((8.0, 154.0), "lf-tiny lf-muted", "sample 1");
        svg.text(
            (392.0, 154.0),
            "lf-end lf-tiny lf-muted",
            &format!("sample {}", grouped(n as u128)),
        );
    }
}

impl Figure for Sampler {
    fn size(&self) -> (u32, u32) {
        (400, 304)
    }

    fn draw(&self) -> String {
        let recording = self.record();
        let mut svg = Svg::new();
        self.strip(&mut svg, &recording);
        match self.program {
            Program::Loop => self.folded(&mut svg, &recording),
            Program::Uneven => Self::running(&mut svg, &recording),
        }
        let n = recording.samples.len();
        let counts = recording.counts();
        let truth = recording.truth();
        let measured = recording.measured();
        for i in 0..3 {
            let y = 164.0 + 30.0 * i as f64;
            svg.text((8.0, y + 13.0), "lf-small lf-bold", WORK[i]);
            svg.rect((64.0, y, 1.6 * truth[i], 8.0), 1.0, TINT[i]);
            svg.text(
                (232.0, y + 8.0),
                "lf-tiny lf-muted",
                &format!("true share {}%", tidy(truth[i], 1)),
            );
            svg.rect((64.0, y + 11.0, 1.6 * measured[i], 8.0), 1.0, "lf-on");
            let (class, said) = if counts[i] == 0 && truth[i] > 0.0 {
                ("lf-tiny lf-bad", "sampled 0%: never seen".to_owned())
            } else {
                (
                    "lf-tiny",
                    format!(
                        "sampled {}%: {} of {}",
                        tidy(measured[i], 1),
                        grouped(counts[i] as u128),
                        grouped(n as u128)
                    ),
                )
            };
            svg.text((232.0, y + 19.0), class, &said);
        }
        let worst = recording.worst();
        svg.text(
            (200.0, 274.0),
            if worst <= 2.0 {
                "lf-mid lf-big lf-good"
            } else {
                "lf-mid lf-big lf-bad"
            },
            &format!(
                "Largest error: {} {}",
                tidy(worst, 1),
                if tidy(worst, 1) == "1" {
                    "point"
                } else {
                    "points"
                }
            ),
        );
        svg.text(
            (200.0, 294.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "The formula's standard error for parse: {} points",
                tidy(100.0 * standard_error(truth[0] / 100.0, n as f64), 1)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "program",
                "Program",
                &["A 10 ms loop", "Uneven turns"],
                usize::from(self.program == Program::Uneven),
            ),
            slider(
                "rate",
                "Sampling rate",
                (0.0, (RATES.len() - 1) as f64, 1.0),
                self.rate as f64,
                format!("{} Hz", self.hertz()),
            ),
            slider(
                "phase",
                "First sample at",
                (0.0, 9.5, 0.5),
                self.phase as f64 / 1000.0,
                format!("{} ms", tidy(self.phase as f64 / 1000.0, 1)),
            ),
            slider(
                "secs",
                "Recorded for",
                (1.0, 10.0, 1.0),
                f64::from(self.secs),
                format!("{} s", self.secs),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("program") {
            self.program = if option == 1 {
                Program::Uneven
            } else {
                Program::Loop
            };
        }
        if let Some(value) = action.set("rate") {
            self.rate = stop(value, 0, RATES.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("phase") {
            self.phase = u64::from(stop(value * 2.0, 0, 19)) * 500;
        }
        if let Some(value) = action.set("secs") {
            self.secs = stop(value, 1, 10);
        }
    }

    fn readout(&self) -> String {
        let recording = self.record();
        let truth = recording.truth();
        let measured = recording.measured();
        let shares: Vec<String> = (0..3)
            .map(|i| {
                format!(
                    "{} {}% (true {}%)",
                    WORK[i],
                    tidy(measured[i], 1),
                    tidy(truth[i], 1)
                )
            })
            .collect();
        let gone: Vec<&str> = recording.gone().into_iter().map(|i| WORK[i]).collect();
        let missing = match gone.as_slice() {
            [] => String::new(),
            [one] => format!(" and {one} is missing from the profile"),
            many => format!(" and {} are missing from the profile", many.join(" and ")),
        };
        format!(
            "Sampling {} {} times a second for {} s, the first sample at {} ms, took {}: {}; the largest error is {} points{missing}.",
            match self.program {
                Program::Loop => "the 10 ms loop",
                Program::Uneven => "the program with uneven turns",
            },
            self.hertz(),
            self.secs,
            tidy(self.phase as f64 / 1000.0, 1),
            counted(recording.samples.len(), "sample", "samples"),
            shares.join(", "),
            tidy(recording.worst(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let recording = self.record();
        all_wanted(goal, |key, want| match key {
            "program" => want == self.program.name(),
            "within" => want
                .parse::<f64>()
                .is_ok_and(|points| recording.worst() <= points),
            "gone" => WORK
                .iter()
                .position(|name| *name == want)
                .is_some_and(|i| recording.gone().contains(&i)),
            "rate" => want.parse() == Ok(self.hertz()),
            _ => false,
        })
    }
}

// A flame graph from a fixed set of stack samples.

/// The stacks `perf script` would print for 500 samples of `etl`, folded:
/// each from `main` up to the function the CPU was in, with how many
/// samples had exactly that stack.
const STACKS: &[(&[&str], u32)] = &[
    (&["main"], 5),
    (&["main", "group"], 20),
    (&["main", "group", "hash"], 55),
    (&["main", "group", "memcpy"], 50),
    (&["main", "load", "inflate"], 90),
    (&["main", "load", "parse_csv"], 30),
    (&["main", "load", "parse_csv", "memcpy"], 50),
    (&["main", "load", "parse_csv", "to_f64"], 60),
    (&["main", "write", "deflate"], 60),
    (&["main", "write", "encode"], 30),
    (&["main", "write", "encode", "memcpy"], 50),
];

/// Every sample of [`STACKS`].
pub fn all_samples() -> u32 {
    STACKS.iter().map(|(_, count)| count).sum()
}

/// The samples in which `name` was the top of the stack: its self time.
pub fn self_samples(name: &str) -> u32 {
    STACKS
        .iter()
        .filter(|(stack, _)| stack.last() == Some(&name))
        .map(|(_, count)| count)
        .sum()
}

/// The samples in which `name` was anywhere on the stack: its total time.
pub fn total_samples(name: &str) -> u32 {
    STACKS
        .iter()
        .filter(|(stack, _)| stack.contains(&name))
        .map(|(_, count)| count)
        .sum()
}

/// The function with the most self time.
pub fn hottest() -> &'static str {
    let mut best = ("", 0);
    for (stack, _) in STACKS {
        for name in *stack {
            let own = self_samples(name);
            if own > best.1 {
                best = (name, own);
            }
        }
    }
    best.0
}

/// A box of a flame graph: a function at one place in the stacks, the
/// samples that pass through it there, and the boxes drawn on it.
#[derive(Clone, Debug, Default)]
struct Frame {
    name: &'static str,
    samples: u32,
    above: Vec<Frame>,
}

impl Frame {
    fn add(&mut self, stack: &[&'static str], count: u32) {
        self.samples += count;
        let Some((first, rest)) = stack.split_first() else {
            return;
        };
        let at = self
            .above
            .iter()
            .position(|frame| frame.name == *first)
            .unwrap_or_else(|| {
                self.above.push(Self {
                    name: first,
                    ..Self::default()
                });
                self.above.len() - 1
            });
        self.above[at].add(rest, count);
    }

    /// Boxes side by side are in the order of their names, as in every
    /// flame graph.
    fn sort(&mut self) {
        self.above.sort_by_key(|frame| frame.name);
        for frame in &mut self.above {
            frame.sort();
        }
    }
}

/// A box as it is drawn.
#[derive(Clone, Debug, PartialEq)]
struct Placed {
    name: &'static str,
    /// The function of the box it stands on, if any.
    below: Option<&'static str>,
    /// Its row, counted from the bottom.
    row: usize,
    /// Its left edge and width, in samples.
    from: u32,
    samples: u32,
    /// The samples with nothing drawn above them.
    flat: u32,
}

/// The boxes of the flame graph of [`STACKS`]. Reversed, each stack is
/// merged from its top frame down, so the bottom row is self time.
fn boxes(reversed: bool) -> Vec<Placed> {
    let mut root = Frame::default();
    for (stack, count) in STACKS {
        if reversed {
            let turned: Vec<&'static str> = stack.iter().rev().copied().collect();
            root.add(&turned, *count);
        } else {
            root.add(stack, *count);
        }
    }
    root.sort();
    let mut out = Vec::new();
    fn place(
        frame: &Frame,
        below: Option<&'static str>,
        row: usize,
        from: u32,
        out: &mut Vec<Placed>,
    ) {
        let mut x = from;
        for above in &frame.above {
            out.push(Placed {
                name: above.name,
                below,
                row,
                from: x,
                samples: above.samples,
                flat: above.samples - above.above.iter().map(|f| f.samples).sum::<u32>(),
            });
            place(above, Some(above.name), row + 1, x, out);
            x += above.samples;
        }
    }
    place(&root, None, 0, 0, &mut out);
    out
}

/// A name as it fits in a box `width` units wide, if any of it does.
fn fitted(name: &str, width: f64) -> Option<String> {
    let room = ((width - 4.0) / 5.2).max(0.0) as usize;
    if room >= name.len() {
        Some(name.to_owned())
    } else if room >= 4 {
        Some(format!("{}..", &name[..room - 2]))
    } else {
        None
    }
}

/// A flame graph of [`STACKS`] with one function selected.
#[derive(Clone, Debug)]
pub struct Flame {
    reversed: bool,
    selected: Option<&'static str>,
}

impl Flame {
    /// `reversed` merges the stacks from the top frame; `selected` names a
    /// function to start with.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            reversed: spec.flag("reversed"),
            selected: known(spec.text("selected", "")),
        }
    }
}

/// The function of [`STACKS`] called `name`, if there is one.
fn known(name: &str) -> Option<&'static str> {
    STACKS
        .iter()
        .flat_map(|(stack, _)| stack.iter())
        .find(|known| **known == name)
        .copied()
}

impl Figure for Flame {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    fn draw(&self) -> String {
        let all = all_samples();
        let unit = 384.0 / f64::from(all);
        let boxes = boxes(self.reversed);
        let mut svg = Svg::new();
        let (title, under) = if self.reversed {
            (
                format!("The same {all} samples, merged from the top frame"),
                "bottom row: where the CPU was; above each box: its callers",
            )
        } else {
            (
                format!("etl: {all} samples as a flame graph"),
                "main at the bottom; above each box: what it called",
            )
        };
        svg.text((8.0, 14.0), "lf-small lf-bold", &title);
        svg.text((8.0, 29.0), "lf-small lf-muted", under);
        for placed in &boxes {
            let x = 8.0 + unit * f64::from(placed.from);
            let y = 124.0 - 26.0 * placed.row as f64;
            let width = unit * f64::from(placed.samples);
            let label = match (placed.below, self.reversed) {
                (None, false) => format!(
                    "{}, the bottom of every stack: {} samples",
                    placed.name, placed.samples
                ),
                (None, true) => format!(
                    "{} on top of the stack: {}",
                    placed.name,
                    counted(placed.samples as usize, "sample", "samples")
                ),
                (Some(below), false) => format!(
                    "{}, called from {below}: {} samples",
                    placed.name, placed.samples
                ),
                (Some(below), true) => format!(
                    "{}, a caller of {below}: {} samples",
                    placed.name, placed.samples
                ),
            };
            let chosen = self.selected == Some(placed.name);
            svg.hit(&format!("frame:{}", placed.name), &label, |s| {
                s.rect(
                    (x, y, width, 24.0),
                    2.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                if let Some(text) = fitted(placed.name, width) {
                    s.text(
                        (x + width / 2.0, y + 16.0),
                        if chosen {
                            "lf-mid lf-tiny lf-bold"
                        } else {
                            "lf-mid lf-tiny"
                        },
                        &text,
                    );
                }
            });
        }
        svg.text(
            (200.0, 164.0),
            "lf-mid lf-tiny lf-muted",
            &format!(
                "width: share of the {all} samples. Left to right: sorted by name, not by time."
            ),
        );
        let Some(name) = self.selected else {
            svg.text(
                (200.0, 208.0),
                "lf-mid lf-small lf-muted",
                "Press a box to select its function.",
            );
            return svg.done();
        };
        let places = boxes.iter().filter(|b| b.name == name).count();
        let (own, total) = (self_samples(name), total_samples(name));
        svg.text(
            (8.0, 186.0),
            "lf-small lf-bold",
            &format!("{name}: {} in this graph", counted(places, "box", "boxes")),
        );
        for (i, (word, count, class)) in [("total", total, "lf-c4"), ("self", own, "lf-on")]
            .into_iter()
            .enumerate()
        {
            let y = 196.0 + 17.0 * i as f64;
            svg.text((8.0, y + 9.0), "lf-small", word);
            svg.rect(
                (
                    46.0,
                    y,
                    2.0 * percent(f64::from(count), f64::from(all)),
                    10.0,
                ),
                1.0,
                class,
            );
            svg.text(
                (254.0, y + 9.0),
                "lf-small",
                &format!(
                    "{} samples, {}%",
                    count,
                    tidy(percent(f64::from(count), f64::from(all)), 1)
                ),
            );
        }
        svg.text(
            (8.0, 244.0),
            "lf-mono lf-tiny lf-muted",
            &format!(
                "perf report: {:>7.2}% {:>7.2}%  [.] {name}",
                percent(f64::from(total), f64::from(all)),
                percent(f64::from(own), f64::from(all))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![toggle(
            "reversed",
            "Merge from the top frame (reversed)",
            self.reversed,
        )]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("reversed") {
            self.reversed = !self.reversed;
        }
        if let Some(name) = action.hit("frame:") {
            let name = known(name);
            self.selected = if self.selected == name { None } else { name };
        }
    }

    fn readout(&self) -> String {
        let all = all_samples();
        let graph = if self.reversed {
            "The reversed flame graph"
        } else {
            "The flame graph"
        };
        let Some(name) = self.selected else {
            return format!("{graph} of {all} samples of etl; no function is selected.");
        };
        let (own, total) = (self_samples(name), total_samples(name));
        format!(
            "{graph} of {all} samples of etl, with {name} selected: it is the top of the stack in {own} samples ({}% self) and somewhere on the stack in {total} ({}% total), drawn as {}.",
            tidy(percent(f64::from(own), f64::from(all)), 1),
            tidy(percent(f64::from(total), f64::from(all)), 1),
            counted(
                boxes(self.reversed)
                    .iter()
                    .filter(|b| b.name == name)
                    .count(),
                "box",
                "boxes"
            ),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "selected" => self.selected == Some(want),
            "top_self" => (want == "1") == (self.selected == Some(hottest())),
            "reversed" => (want == "1") == self.reversed,
            _ => false,
        })
    }
}

// A `perf stat` report from a cost model of one core.

/// The model core's clock rate, in GHz.
const GHZ: f64 = 3.0;
/// One instruction in this many is a branch.
const BRANCH_EVERY: u64 = 5;
/// What a mispredicted branch and a cache miss cost, in cycles.
const BRANCH_PENALTY: u64 = 15;
const MISS_PENALTY: u64 = 300;

/// A run of a program on the model core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// Instructions, in billions.
    pub instr: u32,
    /// The instructions per cycle it would reach with no misses, in
    /// quarters.
    pub base: u32,
    /// Branches mispredicted, in half percents of all branches.
    pub branch: u32,
    /// Cache misses per thousand instructions, in halves.
    pub cache: u32,
}

impl Run {
    pub fn instructions(&self) -> u64 {
        u64::from(self.instr) * 1_000_000_000
    }

    pub fn branches(&self) -> u64 {
        self.instructions() / BRANCH_EVERY
    }

    pub fn branch_misses(&self) -> u64 {
        self.branches() * u64::from(self.branch) / 200
    }

    pub fn cache_misses(&self) -> u64 {
        self.instructions() * u64::from(self.cache) / 2000
    }

    /// The cycles an average instruction takes: computing, waiting after
    /// mispredicted branches, waiting for cache misses.
    pub fn parts(&self) -> [f64; 3] {
        let n = self.instructions() as f64;
        [
            4.0 / f64::from(self.base),
            (self.branch_misses() * BRANCH_PENALTY) as f64 / n,
            (self.cache_misses() * MISS_PENALTY) as f64 / n,
        ]
    }

    pub fn cycles(&self) -> f64 {
        self.instructions() as f64 * 4.0 / f64::from(self.base)
            + (self.branch_misses() * BRANCH_PENALTY + self.cache_misses() * MISS_PENALTY) as f64
    }

    pub fn seconds(&self) -> f64 {
        self.cycles() / (GHZ * 1e9)
    }

    pub fn ipc(&self) -> f64 {
        self.instructions() as f64 / self.cycles()
    }
}

/// The report `perf stat` prints for a [`Run`], and where its cycles go.
#[derive(Clone, Debug)]
pub struct Stat {
    run: Run,
    /// The run it started as.
    first: Run,
}

impl Stat {
    /// `instr` in billions, `base` the instructions per cycle without
    /// misses, `branch` the percentage of branches mispredicted and
    /// `cache` the misses per thousand instructions.
    pub fn new(spec: &FigureSpec) -> Self {
        let run = Run {
            instr: whole(spec, "instr", 9, (1, 20)),
            base: stop(spec.number("base", 2.0) * 4.0, 2, 16),
            branch: stop(spec.number("branch", 5.0) * 2.0, 0, 20),
            cache: stop(spec.number("cache", 4.5) * 2.0, 0, 20),
        };
        Self { run, first: run }
    }

    /// How many of the four sliders are not where they started.
    fn moved(&self) -> usize {
        [
            self.run.instr != self.first.instr,
            self.run.base != self.first.base,
            self.run.branch != self.first.branch,
            self.run.cache != self.first.cache,
        ]
        .into_iter()
        .filter(|moved| *moved)
        .count()
    }

    /// What the instructions per cycle say.
    fn verdict(&self) -> &'static str {
        let ipc = self.run.ipc();
        let [computing, branches, cache] = self.run.parts();
        if ipc >= 2.0 {
            "the core is computing"
        } else if ipc >= 1.0 {
            "stalled part of the time"
        } else if cache >= (computing + branches) {
            "mostly waiting for memory"
        } else if computing >= (branches + cache) {
            "its own instructions are slow"
        } else {
            "held up by a mix of causes"
        }
    }
}

impl Figure for Stat {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        let run = &self.run;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-mono lf-small",
            " Performance counter stats for './etl':",
        );
        let hundredths = (run.seconds() * 100_000.0).round() as u64;
        let rows = [
            (
                format!("{}.{:02}", commas(hundredths / 100), hundredths % 100),
                "msec",
                "task-clock",
                "# 1.000 CPUs utilized".to_owned(),
            ),
            (
                commas(run.cycles().round() as u64),
                "",
                "cycles",
                format!("# {GHZ:.3} GHz"),
            ),
            (
                commas(run.instructions()),
                "",
                "instructions",
                format!("# {:.2} insn per cycle", run.ipc()),
            ),
            (commas(run.branches()), "", "branches", String::new()),
            (
                commas(run.branch_misses()),
                "",
                "branch-misses",
                format!(
                    "# {:.2}% of all branches",
                    percent(run.branch_misses() as f64, run.branches() as f64)
                ),
            ),
            (
                commas(run.cache_misses()),
                "",
                "cache-misses",
                String::new(),
            ),
        ];
        for (i, (count, unit, event, note)) in rows.into_iter().enumerate() {
            let y = 34.0 + 16.0 * i as f64;
            svg.text((104.0, y), "lf-end lf-mono lf-small", &count);
            if !unit.is_empty() {
                svg.text((110.0, y), "lf-mono lf-small", unit);
            }
            svg.text((143.0, y), "lf-mono lf-small", event);
            if !note.is_empty() {
                svg.text((236.0, y), "lf-mono lf-small lf-muted", &note);
            }
        }
        svg.text(
            (104.0, 134.0),
            "lf-end lf-mono lf-small",
            &format!("{:.9}", run.seconds()),
        );
        svg.text((110.0, 134.0), "lf-mono lf-small", "seconds time elapsed");

        let parts = run.parts();
        let cpi: f64 = parts.iter().sum();
        svg.text(
            (8.0, 158.0),
            "lf-small lf-bold",
            "Where the cycles of an average instruction go",
        );
        let named = [
            ("computing", "lf-c1"),
            ("branches", "lf-c5"),
            ("memory", "lf-fill-warn"),
        ];
        let mut x = 8.0;
        for ((name, class), cycles) in named.into_iter().zip(parts) {
            let width = 384.0 * cycles / cpi;
            if width > 0.0 {
                svg.rect((x, 166.0, width, 20.0), 2.0, class);
            }
            if width >= name.len() as f64 * 6.0 + 6.0 {
                svg.text((x + width / 2.0, 180.0), "lf-mid lf-small", name);
            }
            x += width;
        }
        svg.text(
            (200.0, 202.0),
            "lf-mid lf-small",
            &format!(
                "computing {} + branches {} + memory {} = {} cycles",
                tidy(parts[0], 2),
                tidy(parts[1], 2),
                tidy(parts[2], 2),
                tidy(cpi, 2)
            ),
        );
        let ipc = run.ipc();
        svg.text(
            (200.0, 230.0),
            if ipc >= 2.0 {
                "lf-mid lf-big lf-good"
            } else if ipc >= 1.0 {
                "lf-mid lf-big"
            } else {
                "lf-mid lf-big lf-warn"
            },
            &format!("IPC {ipc:.2}: {}", self.verdict()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let run = &self.run;
        vec![
            slider(
                "instr",
                "Instructions",
                (1.0, 20.0, 1.0),
                f64::from(run.instr),
                format!("{} billion", run.instr),
            ),
            slider(
                "base",
                "IPC with no misses",
                (0.5, 4.0, 0.25),
                f64::from(run.base) / 4.0,
                tidy(f64::from(run.base) / 4.0, 2),
            ),
            slider(
                "branch",
                "Branches mispredicted",
                (0.0, 10.0, 0.5),
                f64::from(run.branch) / 2.0,
                format!("{}%", tidy(f64::from(run.branch) / 2.0, 1)),
            ),
            slider(
                "cache",
                "Cache misses per 1 000 instructions",
                (0.0, 10.0, 0.5),
                f64::from(run.cache) / 2.0,
                tidy(f64::from(run.cache) / 2.0, 1),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("instr") {
            self.run.instr = stop(value, 1, 20);
        }
        if let Some(value) = action.set("base") {
            self.run.base = stop(value * 4.0, 2, 16);
        }
        if let Some(value) = action.set("branch") {
            self.run.branch = stop(value * 2.0, 0, 20);
        }
        if let Some(value) = action.set("cache") {
            self.run.cache = stop(value * 2.0, 0, 20);
        }
    }

    fn readout(&self) -> String {
        let run = &self.run;
        let [computing, branches, cache] = run.parts();
        format!(
            "{} billion instructions take {} billion cycles, which is {} s at {GHZ} GHz and an IPC of {:.2} ({}): of the {} cycles an average instruction costs, {} are computing, {} mispredicted branches and {} cache misses.",
            run.instr,
            tidy(run.cycles() / 1e9, 2),
            tidy(run.seconds(), 2),
            run.ipc(),
            self.verdict(),
            tidy(computing + branches + cache, 2),
            tidy(computing, 2),
            tidy(branches, 2),
            tidy(cache, 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let number = |want: &str| want.parse::<f64>().ok();
        all_wanted(goal, |key, want| match key {
            "ipc_min" => number(want).is_some_and(|w| self.run.ipc() >= w),
            "time_under" => number(want).is_some_and(|w| self.run.seconds() < w),
            "moved" => want.parse() == Ok(self.moved()),
            "instr" => want.parse() == Ok(self.run.instr),
            _ => false,
        })
    }
}

// A step on and off the CPU.

/// The steps a run of the loader's worker makes.
const STEPS: u32 = 100;

/// One step of a data loader's worker: a wait for storage, then two
/// stretches of computing, all in milliseconds.
#[derive(Clone, Debug)]
pub struct OffCpu {
    wait: u32,
    decode: u32,
    collate: u32,
}

impl OffCpu {
    /// `wait`, `decode` and `collate` are the milliseconds of each part.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            wait: whole(spec, "wait", 10, (0, 90)) / 5 * 5,
            decode: whole(spec, "decode", 30, (1, 40)),
            collate: whole(spec, "collate", 10, (1, 40)),
        }
    }

    /// The milliseconds of a step on a CPU, and in all.
    fn on_cpu(&self) -> u32 {
        self.decode + self.collate
    }

    fn wall(&self) -> u32 {
        self.wait + self.on_cpu()
    }

    /// CPU time over elapsed time, as `perf stat` prints it.
    fn utilised(&self) -> f64 {
        f64::from(self.on_cpu()) / f64::from(self.wall())
    }

    /// The samples a 99 Hz profiler takes over the whole run.
    fn sampled(&self) -> u32 {
        (99.0 * f64::from(self.on_cpu() * STEPS) / 1000.0).round() as u32
    }
}

impl Figure for OffCpu {
    fn size(&self) -> (u32, u32) {
        (400, 268)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let wall = f64::from(self.wall());
        let cpu = f64::from(self.on_cpu());
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!("One step: {} ms by the wall clock", self.wall()),
        );
        let parts = [
            ("fetch", self.wait, "lf-box"),
            ("decode", self.decode, "lf-c1"),
            ("collate", self.collate, "lf-c2"),
        ];
        let mut x = 8.0;
        for (name, ms, class) in parts {
            let width = 384.0 * f64::from(ms) / wall;
            if width > 0.0 {
                svg.rect((x, 22.0, width, 22.0), 2.0, class);
            }
            let words = if name == "fetch" {
                format!("fetch: waiting {ms} ms")
            } else {
                format!("{name} {ms} ms")
            };
            if let Some(text) = [words, name.to_owned()]
                .into_iter()
                .find(|text| width >= text.len() as f64 * 5.6 + 6.0)
            {
                svg.text((x + width / 2.0, 37.0), "lf-mid lf-small", &text);
            }
            x += width;
        }
        let split = 8.0 + 384.0 * f64::from(self.wait) / wall;
        if self.wait > 0 {
            svg.text((8.0, 58.0), "lf-tiny lf-muted", "off the CPU: no samples");
        }
        svg.text(
            (392.0, 58.0),
            "lf-end lf-tiny lf-accent",
            &format!("on a CPU: {} ms", self.on_cpu()),
        );
        svg.line((split, 46.0), (392.0, 46.0), "lf-accent-line");

        // The two pictures of the same step.
        let rows = |svg: &mut Svg, top: f64, title: &str, shares: [(&str, Option<f64>, u32); 3]| {
            svg.text((8.0, top), "lf-small lf-bold", title);
            for (i, (name, share, ms)) in shares.into_iter().enumerate() {
                let y = top + 8.0 + 17.0 * i as f64;
                svg.text((8.0, y + 10.0), "lf-small", name);
                match share {
                    Some(share) => {
                        let class = match name {
                            "fetch" => "lf-box",
                            "decode" => "lf-c1",
                            _ => "lf-c2",
                        };
                        if share > 0.0 {
                            svg.rect((60.0, y, 2.2 * share, 11.0), 1.0, class);
                        }
                        svg.text(
                            (288.0, y + 10.0),
                            "lf-small",
                            &format!("{}% ({ms} ms)", tidy(share, 1)),
                        );
                    }
                    None => {
                        svg.text(
                            (60.0, y + 10.0),
                            "lf-small lf-bad",
                            &format!("not in the profile ({ms} ms of waiting)"),
                        );
                    }
                }
            }
        };
        rows(
            &mut svg,
            80.0,
            "Where the wall clock went",
            [
                (
                    "fetch",
                    Some(percent(f64::from(self.wait), wall)),
                    self.wait,
                ),
                (
                    "decode",
                    Some(percent(f64::from(self.decode), wall)),
                    self.decode,
                ),
                (
                    "collate",
                    Some(percent(f64::from(self.collate), wall)),
                    self.collate,
                ),
            ],
        );
        rows(
            &mut svg,
            152.0,
            &format!(
                "What a CPU profile reports ({} samples at 99 Hz)",
                grouped(u128::from(self.sampled()))
            ),
            [
                ("fetch", (self.wait == 0).then_some(0.0), self.wait),
                (
                    "decode",
                    Some(percent(f64::from(self.decode), cpu)),
                    self.decode,
                ),
                (
                    "collate",
                    Some(percent(f64::from(self.collate), cpu)),
                    self.collate,
                ),
            ],
        );
        svg.line((8.0, 222.0), (392.0, 222.0), "lf-rule");
        svg.text(
            (8.0, 238.0),
            "lf-mono lf-small",
            &format!(
                "{:>9}.00 msec task-clock  # {:.3} CPUs utilized",
                commas(u64::from(self.on_cpu() * STEPS)),
                self.utilised()
            ),
        );
        svg.text(
            (8.0, 256.0),
            "lf-mono lf-small",
            &format!(
                "{:>12.9} seconds time elapsed ({STEPS} steps)",
                f64::from(self.wall() * STEPS) / 1000.0
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "wait",
                "fetch: waiting for storage",
                (0.0, 90.0, 5.0),
                f64::from(self.wait),
                format!("{} ms", self.wait),
            ),
            slider(
                "decode",
                "decode: computing",
                (1.0, 40.0, 1.0),
                f64::from(self.decode),
                format!("{} ms", self.decode),
            ),
            slider(
                "collate",
                "collate: computing",
                (1.0, 40.0, 1.0),
                f64::from(self.collate),
                format!("{} ms", self.collate),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("wait") {
            self.wait = stop(value / 5.0, 0, 18) * 5;
        }
        if let Some(value) = action.set("decode") {
            self.decode = stop(value, 1, 40);
        }
        if let Some(value) = action.set("collate") {
            self.collate = stop(value, 1, 40);
        }
    }

    fn readout(&self) -> String {
        let wall = f64::from(self.wall());
        let cpu = f64::from(self.on_cpu());
        format!(
            "A step takes {} ms by the wall clock, of which {} ms are on a CPU ({:.3} CPUs utilized): the CPU profile reports decode at {}% and collate at {}%, while by the wall clock decode is {}%, collate {}% and the wait in fetch, which the profile does not show, {}%.",
            self.wall(),
            self.on_cpu(),
            self.utilised(),
            tidy(percent(f64::from(self.decode), cpu), 1),
            tidy(percent(f64::from(self.collate), cpu), 1),
            tidy(percent(f64::from(self.decode), wall), 1),
            tidy(percent(f64::from(self.collate), wall), 1),
            tidy(percent(f64::from(self.wait), wall), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "wall" => want.parse() == Ok(self.wall()),
            "utilised_max" => want
                .parse::<f64>()
                .is_ok_and(|most| self.utilised() <= most + 1e-9),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.profiling.{key}");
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

    /// Every text step of the lesson, joined.
    fn prose(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Text { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The index of a rate on the slider.
    fn rate(hertz: u32) -> f64 {
        RATES.iter().position(|r| *r == hertz).expect("a rate") as f64
    }

    /// How many times faster the whole gets when a share `p` of its time
    /// is made `k` times faster (Amdahl's law).
    fn speed_up(p: f64, k: f64) -> f64 {
        1.0 / ((1.0 - p) + p / k)
    }

    fn sampler(program: &str, hertz: u32) -> Sampler {
        Sampler::new(
            &fig("perf-sample")
                .set("program", program)
                .set("rate", hertz),
        )
    }

    #[test]
    fn a_sample_lands_in_what_runs_at_that_instant() {
        // The loop: 100 turns of 5 + 3 + 2 ms in a second.
        let turns = timeline(Program::Loop, MICROS);
        assert_eq!(turns.len(), 300);
        assert_eq!(
            turns[..4],
            [(0, 5_000), (1, 8_000), (2, 10_000), (0, 15_000)]
        );
        assert_eq!(turns.last(), Some(&(2, MICROS)));
        // 99 Hz walks once through the turn in 99 samples.
        let taken = samples(&turns, 99, 0, MICROS);
        assert_eq!(taken.len(), 99);
        assert_eq!(taken[1], (MICROS, 0), "10.101 ms in, in units of 1/99 µs");
        let at_99 = sampler("loop", 99).record();
        assert_eq!(at_99.counts(), [50, 30, 19]);
        assert_eq!(at_99.truth(), [50.0, 30.0, 20.0]);
        assert!(at_99.worst() < 1.0 && at_99.gone().is_empty());
        // 100 Hz sees one instant of every turn.
        let mut locked = sampler("loop", 100);
        assert_eq!(locked.record().counts(), [100, 0, 0]);
        assert_eq!(locked.record().gone(), [1, 2]);
        assert_eq!(locked.record().worst(), 50.0);
        locked.act(&set("phase", 5.0));
        assert_eq!(locked.record().counts(), [0, 100, 0]);
        locked.act(&set("phase", 8.0));
        assert_eq!(locked.record().counts(), [0, 0, 100]);
        locked.act(&set("phase", 7.5));
        assert_eq!(locked.record().counts(), [0, 100, 0]);
        // 200 Hz sees two instants, 5 ms apart: one is always in parse.
        for phase in 0..20 {
            let mut twice = sampler("loop", 200);
            twice.act(&set("phase", f64::from(phase) / 2.0));
            let counts = twice.record().counts();
            assert!(counts[0] >= 99, "{phase}: {counts:?}");
            assert!(counts.iter().sum::<usize>() >= 199);
        }
        assert_eq!(sampler("loop", 101).record().counts(), [51, 30, 20]);
        assert_eq!(sampler("loop", 49).record().counts(), [25, 15, 9]);
        // Every rate whose interval is a whole number of turns locks.
        for hertz in RATES {
            let whole_turns = (MICROS * 1000 / u64::from(hertz)).is_multiple_of(PERIOD * 1000);
            let lost = !sampler("loop", hertz).record().gone().is_empty();
            assert_eq!(lost, whole_turns || hertz == 200, "{hertz}");
        }
        // The intervals the text names.
        assert_eq!(tidy(1000.0 / 99.0, 3), "10.101");
        assert_eq!(tidy(1000.0 / 99.0 - 10.0, 3), "0.101");
        assert_eq!([1000 / 50 / 10, 1000 / 20 / 10, 1000 / 10 / 10], [2, 5, 10]);
    }

    #[test]
    fn uneven_turns_fill_the_window_and_stay_the_same() {
        for secs in 1..=10_u64 {
            let window = secs * MICROS;
            let turns = timeline(Program::Uneven, window);
            assert_eq!(turns.last().map(|t| t.1), Some(window));
            assert!(turns.windows(2).all(|pair| pair[0].1 < pair[1].1));
            assert!(turns.iter().enumerate().all(|(i, t)| t.0 == i % 3));
            assert_eq!(turns, timeline(Program::Uneven, window), "it is fixed");
            let recording = Recording {
                samples: samples(&turns, 99, 0, window),
                stretches: turns,
                window,
            };
            let truth = recording.truth();
            assert!((truth.iter().sum::<f64>() - 100.0).abs() < 1e-9);
            // Close to the loop's shares.
            for (share, about) in truth.into_iter().zip([50.0, 30.0, 20.0]) {
                assert!((share - about).abs() < 2.0, "{share}");
            }
            assert_eq!(recording.samples.len() as u64, 99 * secs);
        }
        // A stretch is between a fifth and nine fifths of the loop's.
        let mut from = 0;
        for (which, until) in timeline(Program::Uneven, 10 * MICROS) {
            if until < 10 * MICROS {
                let length = until - from;
                assert!((TURN[which] / 5..=TURN[which] * 9 / 5).contains(&length));
            }
            from = until;
        }
    }

    #[test]
    fn more_samples_bring_the_profile_to_the_truth() {
        let lesson = profiling();
        let (mut enough, want) = goal(&lesson, "enough");
        assert!(!enough.reached(&want));
        assert!(
            enough.readout().contains("took 20 samples"),
            "{}",
            enough.readout()
        );
        enough.act(&set("rate", rate(200)));
        enough.act(&set("secs", 10.0));
        assert!(enough.reached(&want), "{}", enough.readout());
        assert!(enough.readout().contains("took 2000 samples"));
        // The loop at 99 Hz is within 2 points, but is not that goal.
        enough.act(&choose("program", 0));
        enough.act(&set("rate", rate(99)));
        assert!(enough.reached("within=2") && !enough.reached(&want));

        // What the explanation says of every setting of the figure.
        let start = sampler("uneven", 20).record();
        assert!(start.worst() > 5.0, "{}", start.worst());
        let (mut near_hundred, mut missed) = (0, 0);
        for hertz in RATES {
            for secs in 1..=10 {
                for phase in 0..20 {
                    let mut s = sampler("uneven", hertz);
                    s.act(&set("secs", f64::from(secs)));
                    s.act(&set("phase", f64::from(phase) / 2.0));
                    let recording = s.record();
                    let n = recording.samples.len();
                    if n >= 1200 {
                        assert!(recording.worst() <= 2.0, "{}", s.readout());
                    }
                    if (90..=110).contains(&n) {
                        near_hundred += 1;
                        missed += usize::from(recording.worst() > 2.0);
                    }
                }
            }
        }
        assert!(missed * 2 > near_hundred, "{missed} of {near_hundred}");
        // And with about a thousand it goes either way.
        let about_thousand = |hertz: u32| {
            let mut s = sampler("uneven", hertz);
            s.act(&set("secs", 10.0));
            (s.record().samples.len(), s.record().worst())
        };
        let (n, worst) = about_thousand(99);
        assert!(n == 990 && worst <= 2.0, "{worst}");
        let (n, worst) = about_thousand(101);
        assert!(n == 1010 && worst > 2.0, "{worst}");
        // Twenty samples move a share in steps of 5 points.
        assert_eq!(100 / 20, 5);
    }

    #[test]
    fn lock_step_hides_a_function() {
        let lesson = profiling();
        let (mut vanish, want) = goal(&lesson, "vanish");
        assert!(!vanish.reached(&want));
        // A locked rate alone is not enough: the first sample is in parse.
        vanish.act(&set("rate", rate(100)));
        assert!(!vanish.reached(&want) && vanish.reached("gone=compute"));
        assert!(vanish.readout().contains("compute and flush are missing"));
        vanish.act(&set("phase", 5.0));
        assert!(vanish.reached(&want), "{}", vanish.readout());
        assert!(vanish.readout().contains("parse and flush are missing"));
        // The other rates the explanation names.
        for hertz in [50, 20, 10] {
            vanish.act(&set("rate", rate(hertz)));
            assert!(vanish.reached(&want), "{hertz}");
        }
        for hertz in [200, 99, 101, 49, 499, 999] {
            vanish.act(&set("rate", rate(hertz)));
            assert!(!vanish.reached(&want), "{hertz}");
        }
        // At 99 and at 101 Hz the samples drift through the turn.
        for hertz in [99, 101] {
            for phase in 0..20 {
                let mut drifting = sampler("loop", hertz);
                drifting.act(&set("phase", f64::from(phase) / 2.0));
                assert!(drifting.record().worst() <= 1.0, "{hertz} {phase}");
            }
        }
        // Recording for longer does not help.
        vanish.act(&set("rate", rate(100)));
        vanish.act(&set("secs", 10.0));
        assert!(vanish.reached(&want) && vanish.reached("rate=100"));
        assert!(vanish.readout().contains("took 1000 samples"));
        // Only a function that exists can be gone.
        assert!(!vanish.reached("gone=main") && !vanish.reached("other=1"));
    }

    #[test]
    fn the_sampler_draws_what_it_counts() {
        let steady = sampler("loop", 99);
        assert_eq!(steady.size(), (400, 304));
        let drawn = steady.draw();
        for part in [
            "The first 100 ms of the run",
            "a sample every 10.101 ms",
            "parse 5 ms",
            "compute 3 ms",
            "flush 2 ms",
            "the samples fell in 99 different places",
            "true share 50%",
            "sampled 50.5%: 50 of 99",
            "sampled 19.2%: 19 of 99",
            "Largest error: 0.8 points",
            "lf-good",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // Ten samples in the first 100 ms, each a line with a dot.
        assert_eq!(drawn.matches("<circle").count(), 10);
        let locked = sampler("loop", 100).draw();
        for part in [
            "a sample every 10 ms",
            "100 samples here",
            "sampled 100%: 100 of 100",
            "sampled 0%: never seen",
            "Largest error: 50 points",
            // The formula knows nothing of lock-step.
            "The formula's standard error for parse: 5 points",
            "lf-bad",
        ] {
            assert!(locked.contains(part), "{part} is missing from {locked}");
        }
        let uneven = sampler("uneven", 20);
        let drawn = uneven.draw();
        for part in [
            "The measured share of parse, sample by sample",
            "within 2 points of it",
            "sample 20",
            "<path d=\"M",
            "of 20",
            "The formula's standard error for parse: 11.2 points",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(!drawn.contains("One 10 ms turn"));
        // Thousands are set apart where they are read.
        let mut long = sampler("uneven", 999);
        long.act(&set("secs", 10.0));
        assert!(long.draw().contains("of 9\u{202f}990"));
        assert!(long.draw().contains("sample 9\u{202f}990"));
        // The parameters of a spec.
        let odd = Sampler::new(
            &fig("perf-sample")
                .set("rate", 98)
                .set("phase", 2.5)
                .set("secs", 3),
        );
        assert_eq!((odd.hertz(), odd.phase, odd.secs), (99, 2_500, 3));
        assert_eq!(odd.program, Program::Loop);
    }

    #[test]
    fn a_flame_graph_adds_up() {
        assert_eq!(all_samples(), 500);
        let names = [
            "deflate",
            "encode",
            "group",
            "hash",
            "inflate",
            "load",
            "main",
            "memcpy",
            "parse_csv",
            "to_f64",
            "write",
        ];
        // Every sample has exactly one top frame.
        assert_eq!(names.iter().map(|n| self_samples(n)).sum::<u32>(), 500);
        assert_eq!(total_samples("main"), 500);
        assert_eq!((self_samples("main"), self_samples("load")), (5, 0));
        assert_eq!((total_samples("load"), total_samples("write")), (230, 140));
        assert_eq!((total_samples("group"), self_samples("group")), (125, 20));
        assert_eq!(
            (total_samples("parse_csv"), self_samples("parse_csv")),
            (140, 30)
        );
        assert_eq!(
            (total_samples("memcpy"), self_samples("memcpy")),
            (150, 150)
        );
        assert_eq!(
            (total_samples("inflate"), self_samples("inflate")),
            (90, 90)
        );
        assert_eq!(hottest(), "memcpy");
        assert!(known("memcpy").is_some() && known("malloc").is_none());

        // The graph as drawn: main, its three callees in the order of
        // their names, and so on up.
        let normal = boxes(false);
        assert_eq!(normal.len(), 13);
        let row = |boxes: &[Placed], row: usize| -> Vec<(&'static str, u32, u32)> {
            boxes
                .iter()
                .filter(|b| b.row == row)
                .map(|b| (b.name, b.from, b.samples))
                .collect()
        };
        assert_eq!(row(&normal, 0), [("main", 0, 500)]);
        assert_eq!(
            row(&normal, 1),
            [("group", 0, 125), ("load", 125, 230), ("write", 355, 140)]
        );
        assert_eq!(
            row(&normal, 3),
            [
                ("memcpy", 215, 50),
                ("to_f64", 265, 60),
                ("memcpy", 415, 50)
            ]
        );
        assert_eq!(normal.iter().map(|b| b.flat).sum::<u32>(), 500);
        // The flat tops of a function's boxes are its self time.
        for name in names {
            let flat: u32 = normal
                .iter()
                .filter(|b| b.name == name)
                .map(|b| b.flat)
                .sum();
            assert_eq!(flat, self_samples(name), "{name}");
        }
        // The widest box, and the widest flat top, are not the hottest.
        let widest = normal.iter().max_by_key(|b| b.samples).map(|b| b.name);
        let flattest = normal.iter().max_by_key(|b| b.flat).map(|b| b.name);
        assert_eq!((widest, flattest), (Some("main"), Some("inflate")));
        assert_eq!(normal.iter().filter(|b| b.name == "memcpy").count(), 3);
        assert!(
            normal
                .iter()
                .filter(|b| b.name == "memcpy")
                .all(|b| b.flat == 50)
        );

        // Reversed, the bottom row is self time by function.
        let reversed = boxes(true);
        let bottom = row(&reversed, 0);
        assert_eq!(bottom.len(), 9);
        assert!(bottom.windows(2).all(|pair| pair[0].0 < pair[1].0));
        for (name, _, samples) in &bottom {
            assert_eq!(*samples, self_samples(name), "{name}");
        }
        assert_eq!(bottom.iter().map(|b| b.2).max(), Some(150));
        let on_memcpy: Vec<_> = reversed
            .iter()
            .filter(|b| b.row == 1 && b.below == Some("memcpy"))
            .map(|b| (b.name, b.samples))
            .collect();
        assert_eq!(
            on_memcpy,
            [("encode", 50), ("group", 50), ("parse_csv", 50)]
        );
        assert_eq!(reversed.iter().map(|b| b.flat).sum::<u32>(), 500);

        assert_eq!(fitted("memcpy", 38.4).as_deref(), Some("memcpy"));
        assert_eq!(fitted("parse_csv", 38.4).as_deref(), Some("pars.."));
        assert_eq!(fitted("encode", 23.0), None);
    }

    #[test]
    fn the_flame_figure_selects_a_function() {
        let lesson = profiling();
        let (mut flame, want) = goal(&lesson, "selftime");
        assert_eq!(want, "top_self=1");
        assert!(!flame.reached(&want));
        assert!(flame.readout().ends_with("no function is selected."));
        let drawn = flame.draw();
        for part in [
            "etl: 500 samples as a flame graph",
            "data-hit=\"frame:main\"",
            "aria-label=\"main, the bottom of every stack: 500 samples\"",
            "aria-label=\"memcpy, called from parse_csv: 50 samples\"",
            ">parse_csv<",
            ">to_f64<",
            "sorted by name, not by time",
            "Press a box to select its function.",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert_eq!(drawn.matches("data-hit=").count(), 13);
        assert_eq!(drawn.matches(">memcpy<").count(), 3);
        // The widest box and the widest flat top are not it.
        flame.act(&hit("frame:main"));
        assert!(!flame.reached(&want) && flame.reached("selected=main"));
        assert!(flame.readout().contains("in 5 samples (1% self)"));
        assert!(
            flame
                .readout()
                .contains("in 500 (100% total), drawn as 1 box.")
        );
        flame.act(&hit("frame:inflate"));
        assert!(!flame.reached(&want));
        flame.act(&hit("frame:memcpy"));
        assert!(flame.reached(&want), "{}", flame.readout());
        assert!(flame.readout().contains("in 150 samples (30% self)"));
        assert!(flame.readout().contains("drawn as 3 boxes."));
        let drawn = flame.draw();
        assert_eq!(drawn.matches("lf-chosen").count(), 3);
        for part in [
            "memcpy: 3 boxes in this graph",
            "150 samples, 30%",
            "perf report:   30.00%   30.00%  [.] memcpy",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // Reversed, the same function is one box on the bottom row.
        flame.act(&press("reversed"));
        assert!(flame.reached(&want) && flame.reached("reversed=1"));
        assert!(flame.readout().starts_with("The reversed flame graph"));
        assert!(flame.readout().contains("drawn as 1 box."));
        let drawn = flame.draw();
        assert_eq!(drawn.matches("lf-chosen").count(), 1);
        assert!(drawn.contains("aria-label=\"memcpy on top of the stack: 150 samples\""));
        assert!(drawn.contains("aria-label=\"parse_csv, a caller of memcpy: 50 samples\""));
        assert!(drawn.contains("merged from the top frame"));
        // Pressing it again lets go; an unknown name selects nothing.
        flame.act(&hit("frame:memcpy"));
        assert!(!flame.reached(&want) && !flame.reached("selected=memcpy"));
        flame.act(&hit("frame:malloc"));
        assert!(flame.readout().ends_with("no function is selected."));
        // The question on Amdahl starts with it selected.
        let spec = question(&lesson, "amdahl")
            .figure
            .clone()
            .expect("a figure");
        assert!(
            figure(&spec)
                .expect("the figure")
                .reached("selected=memcpy&reversed=0")
        );
    }

    #[test]
    fn the_counters_follow_the_cost_model() {
        let start = Stat::new(&fig("perf-stat")).run;
        assert_eq!(start.instructions(), 9_000_000_000);
        assert_eq!(start.branches(), 1_800_000_000);
        assert_eq!(start.branch_misses(), 90_000_000);
        assert_eq!(start.cache_misses(), 40_500_000);
        assert_eq!(start.cycles(), 18e9);
        assert_eq!(start.seconds(), 6.0);
        assert_eq!(start.ipc(), 0.5);
        let parts = start.parts();
        for (part, want) in parts.into_iter().zip([0.5, 0.15, 1.35]) {
            assert!((part - want).abs() < 1e-12, "{part}");
        }
        // The penalties, as the lesson derives them.
        assert!((100e-9 * GHZ * 1e9 - MISS_PENALTY as f64).abs() < 1e-9);
        assert!((0.2 * 0.05 * BRANCH_PENALTY as f64 - parts[1]).abs() < 1e-12);
        assert!((4.5 / 1000.0 * MISS_PENALTY as f64 - parts[2]).abs() < 1e-12);
        assert!((1.0 / 1000.0 * MISS_PENALTY as f64 - 0.3).abs() < 1e-12);
        // The three fixes of the explanation.
        let seconds = |run: Run| (run.seconds() * 1000.0).round() / 1000.0;
        assert_eq!(seconds(Run { base: 16, ..start }), 5.25);
        assert_eq!(seconds(Run { branch: 0, ..start }), 5.55);
        assert_eq!(seconds(Run { cache: 2, ..start }), 2.85);
        assert_eq!(seconds(Run { cache: 0, ..start }), 1.95);
        assert_eq!(1.0 - 5.25 / 6.0, 0.125, "an eighth of the time");
        assert!((parts[2] / 2.0 - 2.0 / 3.0).abs() < 0.01, "two thirds");
        // No misses at all: the core's own rate.
        let clean = Run {
            branch: 0,
            cache: 0,
            base: 16,
            ..start
        };
        assert_eq!((clean.ipc(), clean.seconds()), (4.0, 0.75));
    }

    #[test]
    fn the_stat_figure_prints_perfs_report() {
        let lesson = profiling();
        let (mut stat, want) = goal(&lesson, "onefix");
        assert!(!stat.reached(&want));
        assert_eq!(stat.size(), (400, 244));
        let drawn = stat.draw();
        for part in [
            "Performance counter stats for './etl':",
            ">6,000.00<",
            ">msec<",
            ">task-clock<",
            ">18,000,000,000<",
            "# 3.000 GHz",
            ">9,000,000,000<",
            "# 0.50 insn per cycle",
            ">1,800,000,000<",
            ">90,000,000<",
            "# 5.00% of all branches",
            ">40,500,000<",
            ">cache-misses<",
            ">6.000000000<",
            "seconds time elapsed",
            "computing 0.5 + branches 0.15 + memory 1.35 = 2 cycles",
            "IPC 0.50: mostly waiting for memory",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(
            stat.readout()
                .contains("take 18 billion cycles, which is 6 s at 3 GHz")
        );
        // One slider each: only the cache misses bring it under 3 s.
        stat.act(&set("base", 4.0));
        assert!(stat.reached("moved=1&instr=9") && !stat.reached(&want));
        assert!(stat.readout().contains("5.25 s"));
        stat.act(&set("base", 2.0));
        stat.act(&set("branch", 0.0));
        assert!(stat.reached("moved=1") && !stat.reached(&want));
        stat.act(&set("branch", 5.0));
        assert!(stat.reached("moved=0"));
        stat.act(&set("cache", 1.5));
        assert!(!stat.reached(&want), "3.3 s is not under 3");
        stat.act(&set("cache", 1.0));
        assert!(stat.reached(&want), "{}", stat.readout());
        assert!(stat.readout().contains("2.85 s") && stat.readout().contains("IPC of 1.05"));
        // Two sliders, or less work, is not the goal.
        stat.act(&set("branch", 0.0));
        assert!(stat.reached("time_under=3&moved=2") && !stat.reached(&want));
        stat.act(&set("branch", 5.0));
        stat.act(&set("cache", 4.5));
        stat.act(&set("instr", 4.0));
        assert!(stat.reached("time_under=3&moved=1") && !stat.reached(&want));
        // An IPC of 2 and more is a core that computes.
        stat.act(&set("instr", 9.0));
        assert!(!stat.reached("ipc_min=2"));
        stat.act(&set("base", 4.0));
        stat.act(&set("cache", 0.5));
        stat.act(&set("branch", 1.0));
        assert!(stat.reached("ipc_min=2"), "{}", stat.readout());
        assert!(stat.draw().contains("the core is computing"));
        // The other verdicts.
        let said = |base: f64, branch: f64, cache: f64| {
            let spec = fig("perf-stat")
                .set("base", base)
                .set("branch", branch)
                .set("cache", cache);
            Stat::new(&spec).verdict()
        };
        assert_eq!(said(2.0, 2.0, 1.0), "stalled part of the time");
        assert_eq!(said(2.0, 10.0, 1.5), "held up by a mix of causes");
        assert_eq!(said(0.5, 0.0, 0.0), "its own instructions are slow");
        assert_eq!(commas(1_234), "1,234");
        assert_eq!(commas(999), "999");
    }

    #[test]
    fn waiting_is_not_in_a_cpu_profile() {
        let lesson = profiling();
        let spec = question(&lesson, "offcpu")
            .figure
            .clone()
            .expect("a figure");
        let mut step = OffCpu::new(&spec);
        assert_eq!((step.wall(), step.on_cpu()), (100, 10));
        assert_eq!(step.utilised(), 0.1);
        assert_eq!(step.sampled(), 99);
        let said = step.readout();
        for part in [
            "A step takes 100 ms by the wall clock, of which 10 ms are on a CPU (0.100 CPUs utilized)",
            "reports decode at 80% and collate at 20%",
            "decode is 8%, collate 2% and the wait in fetch, which the profile does not show, 90%.",
        ] {
            assert!(said.contains(part), "{part} is missing from {said}");
        }
        let drawn = step.draw();
        for part in [
            "One step: 100 ms by the wall clock",
            "fetch: waiting 90 ms",
            "off the CPU: no samples",
            "on a CPU: 10 ms",
            "Where the wall clock went",
            "90% (90 ms)",
            "8% (8 ms)",
            "What a CPU profile reports (99 samples at 99 Hz)",
            "not in the profile (90 ms of waiting)",
            "80% (8 ms)",
            "1,000.00 msec task-clock  # 0.100 CPUs utilized",
            "10.000000000 seconds time elapsed (100 steps)",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(step.reached("wall=100&utilised_max=0.1") && !step.reached("utilised_max=0.05"));
        // Twice as fast a decode saves 4 ms of 100.
        step.act(&set("decode", 4.0));
        assert_eq!(step.wall(), 96);
        assert!((speed_up(0.08, 2.0) - 100.0 / 96.0).abs() < 1e-12);
        assert_eq!(tidy(speed_up(0.08, 2.0), 2), "1.04");
        // With no wait the two pictures agree.
        let mut busy = OffCpu::new(&fig("perf-offcpu"));
        assert_eq!((busy.wall(), busy.on_cpu()), (50, 40));
        busy.act(&set("wait", 0.0));
        assert_eq!(busy.utilised(), 1.0);
        let drawn = busy.draw();
        assert!(!drawn.contains("not in the profile") && !drawn.contains("off the CPU"));
        assert!(drawn.contains("# 1.000 CPUs utilized"));
        busy.act(&set("wait", 47.0));
        assert_eq!(busy.wait, 45, "the wait moves in steps of 5 ms");
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = profiling();
        assert_eq!(lesson.id, "performance.profiling");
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
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lesson.steps.last(), Some(Step::Text { .. })));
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
        let mut figures = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            let (spec, texts): (Option<&FigureSpec>, Vec<&str>) = match step {
                Step::Text { body } | Step::Do { body } => (None, vec![body]),
                Step::Figure { figure, caption } => (Some(figure), vec![caption]),
                Step::Question(q) => (q.figure.as_ref(), vec![&q.prompt, &q.explain, &q.hint]),
            };
            let mut read = texts.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("perf-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                assert!(drawn.readout().ends_with('.'), "{}", spec.id);
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                read.push(drawn.draw());
                read.push(drawn.readout());
                figures.insert(spec.id.clone());
            }
            for text in read {
                assert!(!text.contains('—'), "an em dash in: {text}");
                assert!(
                    !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                    "a combining mark in: {text}"
                );
                assert!(!text.contains("NaN") && !text.contains("inf<"), "{text}");
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("perf-nothing")).is_none());
        let Some(Step::Text { body: last }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(last.starts_with("**What you can do now**"));
        assert!(last.contains("Next: cache-friendly data"));

        // The numbers asked for, worked out here.
        let points = |p: f64, n: f64| 100.0 * standard_error(p, n);
        assert!((asked(&lesson, "stderr") - points(0.2, 1000.0)).abs() < 0.005);
        assert_eq!(asked(&lesson, "samples"), 99.0 * 4.0 * 10.0);
        assert_eq!(asked(&lesson, "ipc"), 8e9 / 10e9);
        assert_eq!(asked(&lesson, "mpki"), 16e6 / 8e9 * 1000.0);
        let memcpy = f64::from(self_samples("memcpy")) / f64::from(all_samples());
        assert_eq!(memcpy, 0.3);
        assert!((asked(&lesson, "amdahl") - speed_up(memcpy, 2.0)).abs() < 0.0005);
        for (key, figures) in [
            ("stderr", "1 000 samples"),
            ("samples", "4 threads busy on 4 cores for 10 s"),
            ("ipc", "10 000 000 000 cycles, 8 000 000 000 instructions"),
            (
                "mpki",
                "16 000 000 cache-misses in 8 000 000 000 instructions",
            ),
            ("amdahl", "30% of the samples"),
        ] {
            assert!(question(&lesson, key).prompt.contains(figures), "{key}");
        }
        // What their explanations go on to say.
        assert_eq!(tidy(points(0.2, 3960.0), 2), "0.64");
        assert_eq!(3960 / 2, 1980);
        assert_eq!(tidy(points(0.2, 1000.0), 2), "1.26");
        assert_eq!(20.0 - 2.0 * 1.25, 17.5);
        assert_eq!(10e9 / 2.5e9, 4.0);
        let cpi: f64 = 1.0 / asked(&lesson, "ipc");
        assert_eq!(cpi, 1.25);
        let waiting = asked(&lesson, "mpki") * MISS_PENALTY as f64 / 1000.0;
        assert!((waiting - 0.6).abs() < 1e-12 && (waiting / cpi - 0.48).abs() < 1e-12);
        assert_eq!(tidy(speed_up(0.3, f64::INFINITY), 2), "1.43");
        assert_eq!(tidy(18.0 / 0.85, 0), "21");
        // The choice: 80% of a tenth of the step.
        let Answer::Choice { options, correct } = &question(&lesson, "offcpu").answer else {
            panic!("offcpu is a choice");
        };
        assert!(options[*correct].contains("about 4%"));
        assert!((0.8_f64 * 0.1 * 100.0 - 8.0).abs() < 1e-12);

        // And the ones the text states.
        let text = prose(&lesson);
        assert_eq!(tidy(standard_error(0.5, 20.0), 2), "0.11");
        assert!(text.contains("√(0.25 ÷ 20) = 0.11"));
        assert_eq!(99 * 10, 990);
        assert_eq!(tidy(speed_up(0.2, 2.0), 2), "1.11");
        assert_eq!(speed_up(0.2, f64::INFINITY), 1.25);
        assert!(text.contains("1 ÷ (0.8 + 0.1) = 1.11") && text.contains("1 ÷ 0.8 = 1.25"));
        // The lines of perf report are the figure's samples.
        let all = f64::from(all_samples());
        for name in [
            "main",
            "load",
            "memcpy",
            "parse_csv",
            "write",
            "group",
            "inflate",
        ] {
            let line = format!(
                "{:>9.2}%{:>9.2}%  [.] {name}",
                percent(f64::from(total_samples(name)), all),
                percent(f64::from(self_samples(name)), all)
            );
            assert!(text.contains(&line), "{line}");
        }
        assert!(text.contains("`main;load;parse_csv;to_f64 60`"));
        assert!(STACKS.contains(&(&["main", "load", "parse_csv", "to_f64"], 60)));
        // The report of perf stat is the stat figure's first run, with a
        // little time off the CPU.
        let line = |name: &str| -> Vec<f64> {
            let found = text
                .lines()
                .find(|l| l.contains(name) && l.starts_with("  "))
                .unwrap_or_else(|| panic!("no line {name}"));
            found
                .split_whitespace()
                .filter_map(|word| {
                    word.trim_end_matches('%')
                        .replace(',', "")
                        .parse::<f64>()
                        .ok()
                })
                .collect()
        };
        let run = Stat::new(&fig("perf-stat")).run;
        let clock = line("task-clock");
        assert_eq!(clock[0], run.seconds() * 1000.0);
        let elapsed = line("seconds time elapsed")[0];
        assert_eq!(format!("{:.3}", clock[0] / 1000.0 / elapsed), "0.996");
        assert_eq!(clock[1], 0.996);
        let (user, sys) = (line("seconds user")[0], line("seconds sys")[0]);
        assert!((user + sys - clock[0] / 1000.0).abs() < 1e-9);
        let per_second = |count: f64| count / (clock[0] / 1000.0);
        let switches = line("context-switches");
        assert_eq!(format!("{:.3}", per_second(switches[0])), "6.833");
        assert_eq!(switches[1], 6.833);
        let faults = line("page-faults");
        assert_eq!(format!("{:.3}", per_second(faults[0])), "358.833");
        assert_eq!(faults[1], 358.833);
        let cycles = line(" cycles ");
        assert_eq!(cycles[0], run.cycles());
        assert_eq!(cycles[1], per_second(cycles[0]) / 1e9);
        let instructions = line(" instructions ");
        assert_eq!(instructions[0], run.instructions() as f64);
        assert_eq!(instructions[1], run.ipc());
        let branches = line(" branches ");
        assert_eq!(branches[0], run.branches() as f64);
        assert_eq!(branches[1], per_second(branches[0]) / 1e6);
        let misses = line("branch-misses");
        assert_eq!(misses[0], run.branch_misses() as f64);
        assert_eq!(misses[1], percent(misses[0], branches[0]));
    }
}
