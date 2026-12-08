//! Lesson 11: SIMD, many cores, memory bandwidth and NUMA.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![parallel()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "par-simd" => Box::new(Simd::new(spec)),
        "par-amdahl" => Box::new(Amdahl::new(spec)),
        "par-bandwidth" => Box::new(Bandwidth::new(spec)),
        "par-numa" => Box::new(Numa::new(spec)),
        _ => return None,
    })
}

fn parallel() -> Lesson {
    Lesson::new("bits", "parallel", "Many at once", 15)
        .summary("Predict what SIMD, more cores and a second socket give a loop, and name what holds it back: its serial part, memory bandwidth, false sharing or NUMA.")
        .text(
            "Until about 2005 a program got faster by waiting. Each new processor ran its clock faster than the last, and by then the clock had reached 3 to 4 GHz. It has risen little since. A faster clock burns more power, the power turns into heat, and a chip the size of a fingernail was already giving off about 100 W: as much as could be carried away.

Transistors kept shrinking all the same, so every chip has more of them. Since they cannot be used to go faster, they are used to do **many things at once**, at three levels:

- within one instruction: one instruction works on several numbers;
- across **cores**: several processors on one chip;
- across **sockets**: several chips in one server.

This lesson is the hardware picture of all three, and of what holds each one back.",
        )
        .text(
            "Start inside one instruction. An ordinary add takes one pair of numbers. A **SIMD** instruction (single instruction, multiple data) adds several pairs at once. It works on a **wide register** cut into equal **lanes**, one number per lane, and the arithmetic circuit is built once per lane, side by side.

The register widths you will meet:

- **128 bits**: SSE on x86, NEON on ARM;
- **256 bits**: AVX and AVX2;
- **512 bits**: AVX-512.

The number of lanes is the register's bits ÷ the element's bits. A 256-bit register holds 256 ÷ 32 = 8 values of `f32`, or 256 ÷ 64 = 4 of `f64`. A 512-bit register holds 16 values of `f32`.",
        )
        .figure(
            fig("par-simd"),
            "Two arrays of 32 `f32` values are added. Step through a few elements with 1 lane, then pick 8 lanes and step again. Watch the count of add instructions.",
        )
        .goal(
            "simd4",
            "Add all 32 elements with exactly 4 add instructions.",
            fig("par-simd"),
            "done=1&instructions=4",
            "32 ÷ 8 = 4, so it takes eight lanes: for `f32`, a 256-bit register. One lane needs 32 instructions and sixteen lanes need 2. The work per element is the same each time; one instruction simply carries more of it. The lane count is the most SIMD can give: 8 lanes, at best 8 times faster.",
        )
        .hint("Instructions = elements ÷ lanes. Pick the lanes first: picking starts the run again.")
        .number(
            "adds",
            "A loop adds two arrays of 1 024 `f32` values. Vectorised for AVX-512, how many add instructions does it run?",
            64.0,
            "instructions",
            "512 ÷ 32 = 16 lanes, and 1 024 ÷ 16 = 64. With AVX2 it would be 128, and one element at a time 1 024. Had the arrays been `f64`, a 512-bit register would hold only 8, so 128 instructions: halving the element's width doubles what one instruction does. That is one more reason `float32` is the usual type in machine learning.",
        )
        .hint("First the lanes: register bits ÷ element bits.")
        .text(
            "You rarely write SIMD instructions yourself. Given a simple loop, the compiler **vectorises** it: it rewrites the loop to take 8 or 16 elements per step. Three things usually stop it:

- a **dependence between iterations**. If step i needs the result of step i − 1, as in a running total `a[i] = a[i-1] + b[i]`, the lanes cannot be computed side by side.
- possible **aliasing**. If two pointers might lead into the same memory, a write through one could change what the other reads, so the compiler must keep the original order unless it can prove they are apart. Rust's `&mut` is that proof; in C you promise it with `restrict`.
- a **branch or a call** in the body. An early `break` that depends on the data, or a call to a function the compiler cannot see into, has no lane-by-lane form.

This is what NumPy gives you. `a + b` on two arrays is one call into a compiled loop that uses SIMD, and `a @ b` calls a **BLAS** library whose inner loops are written for the widest register the machine has. A Python `for` loop over the same elements gets none of it: every element goes through the interpreter.",
        )
        .multi(
            "stops",
            "`a`, `b` and `c` are separate arrays of `f32`. Which of these loop bodies will the compiler usually fail to vectorise?",
            &[
                "c[i] = a[i] + b[i]",
                "a[i] = a[i-1] * b[i]",
                "c[i] = a[i] * 2.0 + 1.0",
                "c[i] = lookup(a[i]), where lookup lives in another library",
            ],
            &[1, 3],
            "In the second, every element needs the one written just before it: a dependence between iterations, so the lanes cannot be filled side by side. In the fourth, the call hides the work, and the compiler has no lane-by-lane version of a function it cannot see into. The first and the third treat each element alone, with plain arithmetic. That is the shape that vectorises, and the shape to aim for in a hot loop.",
        )
        .text(
            "The second level is **cores**. A core is a whole processor: its own pipeline, its own registers, and its own L1 and L2 caches. A laptop chip typically has 4 to 16 of them, a server chip from 16 to over a hundred. The operating system runs one thread on each, so 8 cores do 8 things truly at the same time.

What the cores of one chip **share** is the L3 cache and the **memory channels**, the wires to the RAM. Keep that in mind: it returns twice below.

Many chips also show each core to the operating system as two **hardware threads** (Intel's name is Hyper-Threading). The two share one core's execution resources: while one waits for memory, the other uses the arithmetic units. They are not two cores. A second thread on the same core typically adds a modest gain, and for some loops none, so count cores when you estimate. `lscpu` prints both numbers.",
        )
        .text(
            "How much faster do n cores make a program? Not n times, unless every part of it can be shared out. Say a fraction **p** of the run time is work that can be split between cores. The rest, 1 − p, is **serial**: reading the input, a lock, a final merge.

On n cores the parallel part takes p ÷ n of the old time and the serial part still takes 1 − p. So

```
speed-up = 1 / ((1 − p) + p / n)
```

This is **Amdahl's law**. With p = 0.95 on 8 cores: 1 / (0.05 + 0.95 / 8) = 1 / 0.16875 = 5.93, not 8.

Now let n grow without end. p / n shrinks to nothing and the speed-up approaches **1 / (1 − p)**. At 95% parallel that is 1 / 0.05 = 20. No number of cores makes this program more than 20 times faster.",
        )
        .figure(
            fig("par-amdahl").set("p", 95).set("cores", 8),
            "The upper bar is the run on one core, the lower one the run on n cores. Slide the cores up and watch which part stops shrinking. Then change the parallel part.",
        )
        .about(
            "amdahl16",
            "A job is 90% parallel. What is its speed-up on 16 cores?",
            6.4,
            0.05,
            "×",
            "1 / (0.1 + 0.9 / 16) = 1 / (0.1 + 0.05625) = 1 / 0.15625 = 6.4. Sixteen cores, and the job is 6.4 times faster: the serial tenth is now almost two thirds of what is left (0.1 of 0.156). The tempting answer, 0.9 × 16 = 14.4, forgets that the serial part does not shrink at all.",
        )
        .hint("The serial part stays 0.1 of the time. The parallel part becomes 0.9 ÷ 16.")
        .goal(
            "ten",
            "This job is 95% parallel. Find the fewest cores that make it 10 times faster.",
            fig("par-amdahl").set("p", 95).set("cores", 1),
            "p=95&least=10",
            "19 cores. Solve 1 / (0.05 + 0.95 / n) = 10: the bracket must be 0.1, so 0.95 / n = 0.05 and n = 19. Half of the limit of 20 costs 19 cores, and the other half cannot be had at any price. So the first thing to do with a slow parallel job is to find its serial part and shrink it, not to rent a larger machine.",
        )
        .hint("Ten times faster means 0.1 of the time. The serial part already takes 0.05 of it.")
        .choice(
            "stream",
            "A loop sums an array of 8 GB. Nothing in it is serial: any core can add any part. One core alone pulls 10 GB/s from memory, so it takes 0.8 s. The machine has 8 cores and its memory delivers at most 20 GB/s in all. How long does the sum take on all 8 cores?",
            &["0.1 s", "0.4 s", "0.8 s"],
            1,
            "Two cores already ask for 2 × 10 = 20 GB/s, which is all the memory can deliver. From there on the time is 8 GB ÷ 20 GB/s = 0.4 s, and cores three to eight only wait for bytes. 0.1 s is what Amdahl's law gives when nothing is serial, and it would be right if the cores were the limit. Here the limit is the memory, and they share it.",
        )
        .hint("How many bytes per second do 8 cores ask for, and how many can they get?")
        .text(
            "That limit is the **memory bandwidth**: the bytes per second that memory can deliver. The cores of a chip share its memory channels, so they share the bandwidth.

A loop that does little arithmetic per byte, such as a sum, a scan of a column or a copy, is **memory-bound**. Its time is bytes ÷ bandwidth, and it stops speeding up once the channels are full. A loop that does a lot of work on data already in cache is **compute-bound**, and gains from every core.

Typical numbers: one core can pull about 10 to 20 GB/s, and all the channels of one server socket together deliver about 100 to 200 GB/s. So a memory-bound loop stops speeding up after a few cores. Summing 8 GB at 20 GB/s takes 0.4 s, however many cores wait for it.",
        )
        .figure(
            fig("par-bandwidth").set("cores", 4),
            "One socket with 32 cores. Slide the cores up for the compute-bound loop, then switch to the memory-bound loop and slide again. The dashed line is the ideal: n cores, n times faster.",
        )
        .goal(
            "knee",
            "Switch to the memory-bound loop, and set the fewest cores that already give it its full speed.",
            fig("par-bandwidth").set("cores", 16),
            "kind=memory&knee=1",
            "6 cores. In this model one core pulls 20 GB/s for this loop and the socket delivers 120 GB/s, and 120 ÷ 20 = 6. Six cores fill the channels, and the other 26 add nothing. The compute-bound loop asks for only 2 GB/s per core, so even 32 cores need 64 GB/s and it stays on the ideal line.",
        )
        .hint("Divide what the socket delivers by what one core pulls. Both numbers are under the figure.")
        .about(
            "scan",
            "A 36 GB column is scanned once by a memory-bound loop. The server's memory delivers 120 GB/s and it has 64 cores. What is the least time the scan can take?",
            0.3,
            0.01,
            "s",
            "36 ÷ 120 = 0.3 s. The 64 cores do not enter the sum: bytes cannot arrive faster than the channels carry them. To go faster you must move fewer bytes, with a narrower type, or do more work on each pass while the data is in cache. This is why `float32` and compact column formats matter for speed and not only for size.",
        )
        .hint("Time = bytes ÷ bytes per second. One number in the question is not needed.")
        .text(
            "The cache holds a second surprise. Caches keep memory in **lines of 64 bytes**, and a core that wants to **write** must own the whole line: every other core's copy of it is thrown out first.

Now let two threads write two *different* variables that happen to lie in the same line, such as two 8-byte counters next to each other. The program shares nothing. The hardware shares the line. Each write on one core takes the line from the other, so the line bounces between the two, and each bounce costs about as much as a cache miss. This is **false sharing**, and it can make two threads slower than one.

The fix is to **space the variables a line apart**: pad each one to 64 bytes, or count in a local variable and write the shared place once at the end.",
        )
        .choice(
            "bounce",
            "Four threads each count events into their own slot of `counts: [u64; 4]`. No slot is used by two threads, and the totals come out right. Yet four threads are slower than one. What is the most likely cause?",
            &[
                "A data race: the threads overwrite each other's counts",
                "The four slots share a 64-byte cache line, which bounces between the cores",
                "The loop is memory-bound and the memory channels are full",
                "The threads share the L3 cache and push out each other's data",
            ],
            1,
            "Four `u64` take 32 bytes, so they lie together in one 64-byte line (at worst across two). Every increment needs the line for writing, which takes it from the other cores. It is not a data race: no slot is touched by two threads, and the totals are right, only slow. It is not bandwidth: 32 bytes are not a stream. And sharing L3 does no harm when the data is this small. Padding each counter to 64 bytes, or counting locally and storing once, removes it.",
        )
        .text(
            "The third level is **sockets**. A large server often has two processor chips, each with its own memory plugged in beside it. A socket with its memory is a **node**, and the arrangement is called **NUMA**, non-uniform memory access: a core reaches its own node's memory directly, and the other node's only through a link between the sockets. Remote memory is typically 1.3 to 2 times slower than local.

So it matters *where* your data lies. Linux decides it page by page (a page is usually 4 KiB) by a rule called **first touch**: a page is placed on the node of the thread that first **writes** it. Allocating does not count, since `malloc` only reserves addresses.

The trap: one thread allocates and zeroes a large array, then threads on both sockets work on it. Every page lies on the first thread's node, and half the threads reach all their data through the link. The cure is to **initialise data with the threads that will use it**.

`numactl --cpunodebind=0 --membind=0 ./prog` keeps a program's threads and memory on node 0, and **pinning** a thread to a core stops the scheduler from moving it away from its data.",
        )
        .figure(
            fig("par-numa"),
            "Two sockets, each with four cores and its own memory. Move the threads to socket 1 while the data stays on node 0, and read the time. Then run threads on both.",
        )
        .goal(
            "bothlocal",
            "Threads run on both sockets, and the data was first written by one thread on socket 0. Keep threads on both sockets and make every access local.",
            fig("par-numa").set("run", "both"),
            "run=both&remote=0",
            "Only the initialisation can do it. Writing the data first on socket 1 merely swaps which half of the threads is remote. With threads on both sockets the data must be on both nodes, each part beside the threads that use it, and letting every thread write its own part first gives exactly that, by first touch. In the model the average access falls from 1.25 times the local time (half the threads at 1.5) to 1.",
        )
        .hint("Try the data on socket 1 and see what changes. Then look at the switch.")
        .text(
            "A **GPU** is the same idea taken much further. In place of some tens of elaborate cores with 8 or 16 lanes each, it has thousands of simple lanes that all run one small program on different data, and memory of its own with very high bandwidth to feed them. Training a neural network is the work this suits: the same arithmetic on billions of numbers, with almost no branches. That is why training runs there, and the GPU course returns to it.",
        )
        .text(
            "**What you can do now**

- Work out the lanes of a SIMD register (register bits ÷ element bits) and say what stops a loop from vectorising.
- Apply Amdahl's law: the speed-up on n cores, and the limit 1 / (1 − p).
- Recognise a memory-bound loop and bound its time by bytes ÷ bandwidth.
- Spot false sharing, and fix it by spacing variables a cache line apart.
- Explain first touch on a two-socket server, and initialise data with the threads that use it.

Next: the lab, where you measure what this course has described on your own machine.",
        )
}

/// A figure with at most two decimals and no needless zeros: "5.93",
/// "6.4", "20".
fn short(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// "1 core", "8 cores".
fn count(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// How many elements of `element_bits` one register of `register_bits`
/// holds side by side.
pub fn lanes(register_bits: u32, element_bits: u32) -> u32 {
    register_bits / element_bits
}

/// The instructions it takes to cover `elements`, `lanes` at a time.
pub fn instructions(elements: u32, lanes: u32) -> u32 {
    elements.div_ceil(lanes)
}

/// What the SIMD figure adds with: a register's bits, and what it is.
const SIMD_REGISTERS: [(u32, &str); 4] = [
    (32, "one f32 at a time, no SIMD"),
    (128, "a 128-bit register (SSE, NEON)"),
    (256, "a 256-bit register (AVX2)"),
    (512, "a 512-bit register (AVX-512)"),
];
/// The length of its arrays: every lane count divides it.
const SIMD_ELEMENTS: u32 = 32;
/// Its elements are `f32`.
const SIMD_ELEMENT_BITS: u32 = 32;
/// Cells in one drawn row of an array.
const SIMD_ROW: u32 = 16;

/// Two arrays added element by element, one instruction's worth of lanes
/// at a time.
#[derive(Clone, Debug)]
pub struct Simd {
    /// Which of [`SIMD_REGISTERS`].
    choice: usize,
    /// Elements added so far.
    done: u32,
    /// Add instructions used so far.
    used: u32,
    playing: bool,
}

impl Simd {
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted = spec.whole("lanes", 1);
        Self {
            choice: SIMD_REGISTERS
                .iter()
                .position(|(bits, _)| i64::from(lanes(*bits, SIMD_ELEMENT_BITS)) == wanted)
                .unwrap_or(0),
            done: 0,
            used: 0,
            playing: false,
        }
    }

    fn lanes(&self) -> u32 {
        lanes(SIMD_REGISTERS[self.choice].0, SIMD_ELEMENT_BITS)
    }

    fn finished(&self) -> bool {
        self.done >= SIMD_ELEMENTS
    }

    /// The register this many lanes of `f32` fill.
    fn register(&self) -> &'static str {
        SIMD_REGISTERS[self.choice].1
    }

    fn a(i: u32) -> u32 {
        i + 1
    }

    fn b(i: u32) -> u32 {
        (i * 7 + 3) % 10
    }

    /// One add instruction: the next `lanes` elements.
    fn step(&mut self) {
        if self.finished() {
            self.playing = false;
            return;
        }
        self.done = (self.done + self.lanes()).min(SIMD_ELEMENTS);
        self.used += 1;
        if self.finished() {
            self.playing = false;
        }
    }

    fn restart(&mut self) {
        self.done = 0;
        self.used = 0;
        self.playing = false;
    }
}

impl Figure for Simd {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lanes = self.lanes();
        let (cell, left) = (23.0, 16.0);
        let spot = |i: u32, top: f64| {
            (
                left + f64::from(i % SIMD_ROW) * cell,
                top + 16.0 + f64::from(i / SIMD_ROW) * 22.0,
            )
        };
        // The elements the last instruction added.
        let just = self.done.saturating_sub(lanes)..self.done;
        svg.text(
            (384.0, 18.0),
            "lf-end lf-small lf-muted",
            &if lanes == 1 {
                "1 lane: one f32 per instruction".to_owned()
            } else {
                format!("{lanes} lanes of f32 = {} bits", lanes * SIMD_ELEMENT_BITS)
            },
        );
        for (block, (name, top)) in [("a", 8.0), ("b", 82.0), ("a + b", 156.0)]
            .into_iter()
            .enumerate()
        {
            svg.text((left, top + 10.0), "lf-small lf-muted", name);
            for i in 0..SIMD_ELEMENTS {
                let (x, y) = spot(i, top);
                let (class, value) = match block {
                    0 => ("lf-box", Some(Self::a(i))),
                    1 => ("lf-box", Some(Self::b(i))),
                    _ if i < self.done => (
                        if just.contains(&i) {
                            "lf-fill-good lf-flash"
                        } else {
                            "lf-fill-good"
                        },
                        Some(Self::a(i) + Self::b(i)),
                    ),
                    _ => ("lf-box", None),
                };
                svg.rect((x + 1.0, y, cell - 2.0, 20.0), 3.0, class);
                if let Some(value) = value {
                    svg.text(
                        (x + cell / 2.0, y + 14.0),
                        "lf-mid lf-small lf-mono",
                        &value.to_string(),
                    );
                }
            }
            if block < 2 && !self.finished() {
                // What the next instruction loads into its register.
                let (x, y) = spot(self.done, top);
                svg.rect(
                    (x - 0.5, y - 2.0, cell * f64::from(lanes) + 1.0, 24.0),
                    4.0,
                    "lf-clear lf-chosen",
                );
            }
        }
        svg.text(
            (200.0, 244.0),
            "lf-mid lf-big",
            &format!(
                "{} · {} of {SIMD_ELEMENTS} added",
                count(self.used, "add instruction", "add instructions"),
                self.done
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("lanes", "Lanes", &["1", "4", "8", "16"], self.choice),
            button("step", "Step", !self.finished()),
            button(
                "play",
                if self.playing { "Pause" } else { "Play" },
                !self.finished(),
            ),
            button("reset", "Start again", self.used > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(choice) = action.picked("lanes") {
            self.choice = choice.min(SIMD_REGISTERS.len() - 1);
            self.restart();
        }
        match action.pressed() {
            Some("step") => self.step(),
            Some("play") => self.playing = !self.playing && !self.finished(),
            Some("reset") => self.restart(),
            _ => {}
        }
        if *action == Action::Tick && self.playing {
            self.step();
        }
    }

    fn readout(&self) -> String {
        let lanes = self.lanes();
        let whole = instructions(SIMD_ELEMENTS, lanes);
        let so_far = format!(
            "{} {} added {} of {SIMD_ELEMENTS} elements",
            count(self.used, "add instruction", "add instructions"),
            if self.used == 1 { "has" } else { "have" },
            self.done
        );
        format!(
            "{}, {}: {so_far}{}",
            count(lanes, "lane", "lanes"),
            self.register(),
            if self.finished() {
                ", and the sum is finished.".to_owned()
            } else {
                format!("; the whole sum takes {whole}.")
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "lanes" => want.parse() == Ok(self.lanes()),
            "instructions" => want.parse() == Ok(self.used),
            "elements" => want.parse() == Ok(self.done),
            "done" => (want == "1") == self.finished(),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.finished()).then_some(700)
    }
}

/// Amdahl's law: the speed-up when a fraction `p` of the work is shared
/// between `n` cores and the rest stays serial.
pub fn amdahl(p: f64, n: f64) -> f64 {
    1.0 / ((1.0 - p) + p / n)
}

/// What [`amdahl`] approaches as the cores grow without end.
pub fn amdahl_limit(p: f64) -> f64 {
    1.0 / (1.0 - p)
}

/// A run split into its serial and its parallel part, on one core and on
/// many.
#[derive(Clone, Debug)]
pub struct Amdahl {
    /// The parallel part, in percent (0 to 99).
    percent: u32,
    cores: u32,
}

impl Amdahl {
    const MAX_PERCENT: u32 = 99;
    const MAX_CORES: u32 = 64;

    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            percent: u32::try_from(spec.whole("p", 90).clamp(0, i64::from(Self::MAX_PERCENT)))
                .unwrap_or(90),
            cores: u32::try_from(spec.whole("cores", 1).clamp(1, i64::from(Self::MAX_CORES)))
                .unwrap_or(1),
        }
    }

    fn p(&self) -> f64 {
        f64::from(self.percent) / 100.0
    }

    fn speedup(&self) -> f64 {
        amdahl(self.p(), f64::from(self.cores))
    }

    fn limit(&self) -> f64 {
        amdahl_limit(self.p())
    }

    /// The run time on these cores, in percent of the one-core time.
    fn time(&self) -> f64 {
        f64::from(100 - self.percent) + f64::from(self.percent) / f64::from(self.cores)
    }

    /// Whether `cores` give a speed-up of at least `target`, in whole
    /// numbers so that a speed-up of exactly 10 counts:
    /// 100 n / ((100 − p) n + p) ≥ target.
    fn reaches(&self, target: u64, cores: u32) -> bool {
        let (p, n) = (u64::from(self.percent), u64::from(cores));
        100 * n >= target * ((100 - p) * n + p)
    }

    /// Whether these are the fewest cores that reach `target`.
    fn least(&self, target: u64) -> bool {
        self.reaches(target, self.cores)
            && (self.cores == 1 || !self.reaches(target, self.cores - 1))
    }
}

impl Figure for Amdahl {
    fn size(&self) -> (u32, u32) {
        (400, 222)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (left, width) = (20.0, 360.0);
        let serial = width * (1.0 - self.p());
        let parallel = width * self.p();
        let shared = parallel / f64::from(self.cores);
        let bar = |svg: &mut Svg, y: f64, parallel: f64| {
            if serial > 0.0 {
                svg.rect((left, y, serial, 26.0), 3.0, "lf-c1");
            }
            if parallel > 0.0 {
                svg.rect((left + serial, y, parallel, 26.0), 3.0, "lf-c2");
            }
        };
        svg.text((left, 16.0), "lf-small lf-muted", "run time on 1 core");
        bar(&mut svg, 22.0, parallel);
        svg.text(
            (left, 62.0),
            "lf-small",
            &format!("serial {}%", 100 - self.percent),
        );
        svg.text(
            (left + width, 62.0),
            "lf-end lf-small",
            &format!("parallel {}%", self.percent),
        );
        svg.text(
            (left, 88.0),
            "lf-small lf-muted",
            &format!("run time on {}", count(self.cores, "core", "cores")),
        );
        svg.rect((left, 94.0, width, 26.0), 3.0, "lf-soft");
        bar(&mut svg, 94.0, shared);
        svg.text(
            (left, 134.0),
            "lf-small",
            &format!(
                "{}% + {}% ÷ {} = {}% of the one-core time",
                100 - self.percent,
                self.percent,
                self.cores,
                short(self.time())
            ),
        );
        svg.text(
            (200.0, 166.0),
            "lf-mid lf-big",
            &format!("speed-up {}×", short(self.speedup())),
        );
        // How far along the way to the limit.
        svg.rect((left, 178.0, width, 10.0), 3.0, "lf-soft");
        svg.rect(
            (left, 178.0, width * self.speedup() / self.limit(), 10.0),
            3.0,
            "lf-fill-accent",
        );
        svg.text(
            (200.0, 208.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "limit with any number of cores: 1 ÷ {} = {}×",
                short(1.0 - self.p()),
                short(self.limit())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p",
                "Parallel part",
                (0.0, f64::from(Self::MAX_PERCENT), 1.0),
                f64::from(self.percent),
                format!("{}%", self.percent),
            ),
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(Self::MAX_CORES), 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.set("p") {
            self.percent = whole(p, 0, Self::MAX_PERCENT);
        }
        if let Some(cores) = action.set("cores") {
            self.cores = whole(cores, 1, Self::MAX_CORES);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{}% of the work is parallel. On {} the run takes {}% of its one-core time: a speed-up of {}×. The limit with any number of cores is {}×.",
            self.percent,
            count(self.cores, "core", "cores"),
            short(self.time()),
            short(self.speedup()),
            short(self.limit())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p" => want.parse() == Ok(self.percent),
            "cores" => want.parse() == Ok(self.cores),
            "least" => want.parse().is_ok_and(|target| self.least(target)),
            _ => false,
        })
    }
}

/// A slider's value as a whole number between `min` and `max`.
fn whole(value: f64, min: u32, max: u32) -> u32 {
    let value = value.round().clamp(f64::from(min), f64::from(max));
    (min..=max).find(|n| f64::from(*n) >= value).unwrap_or(max)
}

/// The bandwidth figure's socket: its cores, and what its memory channels
/// deliver together, in GB/s.
const SOCKET_CORES: u32 = 32;
const SOCKET_GBS: u32 = 120;
/// The two loops: a name, and the GB/s one core pulls when nothing holds
/// it back.
const LOOPS: [(&str, u32); 2] = [("compute-bound", 2), ("memory-bound", 20)];

/// The speed-up over one core of a loop on `cores` cores, when each asks
/// for `demand` GB/s and the socket delivers `supply` GB/s in all: the
/// loop runs as fast as its bytes arrive.
pub fn bandwidth_speedup(cores: u32, demand: u32, supply: u32) -> f64 {
    f64::from((cores * demand).min(supply)) / f64::from(demand.min(supply))
}

/// The fewest cores that fill the channels.
pub fn bandwidth_knee(demand: u32, supply: u32) -> u32 {
    supply.div_ceil(demand)
}

/// A loop's speed-up against the cores given to it, with the socket's
/// memory bandwidth as a ceiling.
#[derive(Clone, Debug)]
pub struct Bandwidth {
    /// Which of [`LOOPS`].
    kind: usize,
    cores: u32,
}

impl Bandwidth {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            kind: usize::from(spec.text("kind", "compute") == "memory"),
            cores: u32::try_from(spec.whole("cores", 1).clamp(1, i64::from(SOCKET_CORES)))
                .unwrap_or(1),
        }
    }

    fn demand(&self) -> u32 {
        LOOPS[self.kind].1
    }

    fn speedup(&self) -> f64 {
        bandwidth_speedup(self.cores, self.demand(), SOCKET_GBS)
    }

    fn knee(&self) -> u32 {
        bandwidth_knee(self.demand(), SOCKET_GBS)
    }

    /// One more core would add nothing: the channels are full.
    fn flat(&self) -> bool {
        self.cores >= self.knee()
    }
}

impl Figure for Bandwidth {
    fn size(&self) -> (u32, u32) {
        (400, 288)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let most = f64::from(SOCKET_CORES);
        let x = |cores: f64| 44.0 + 336.0 * cores / most;
        let y = |speedup: f64| 226.0 - 204.0 * speedup / most;
        for tick in [8, 16, 24, 32] {
            let at = f64::from(tick);
            svg.line((44.0, y(at)), (380.0, y(at)), "lf-rule");
            svg.text(
                (38.0, y(at) + 3.5),
                "lf-end lf-tiny lf-muted",
                &format!("{tick}×"),
            );
            svg.line((x(at), 226.0), (x(at), 230.0), "lf-line lf-thin");
            svg.text((x(at), 242.0), "lf-mid lf-tiny lf-muted", &tick.to_string());
        }
        svg.line((44.0, 226.0), (380.0, 226.0), "lf-line");
        svg.line((44.0, 22.0), (44.0, 226.0), "lf-line");
        svg.text((212.0, 258.0), "lf-mid lf-small lf-muted", "cores in use");
        // The ideal: n cores, n times faster.
        svg.line(
            (x(0.0), y(0.0)),
            (x(most), y(most)),
            "lf-line lf-dash lf-thin",
        );
        // Above the plot, where the marker never comes.
        svg.text((340.0, 16.0), "lf-end lf-small lf-muted", "ideal");
        let demand = self.demand();
        let knee = self.knee();
        if knee <= SOCKET_CORES {
            let top = bandwidth_speedup(knee, demand, SOCKET_GBS);
            svg.line(
                (x(f64::from(knee)), y(top)),
                (x(f64::from(knee)), 226.0),
                "lf-bad-line lf-dash lf-thin",
            );
            svg.text(
                (x(19.0), y(top) + 17.0),
                "lf-mid lf-small lf-bad",
                &format!("channels full: {SOCKET_GBS} ÷ {demand} = {}×", short(top)),
            );
        }
        let curve: Vec<String> = (1..=SOCKET_CORES)
            .map(|n| {
                format!(
                    "{}{} {}",
                    if n == 1 { "M" } else { "L" },
                    x(f64::from(n)),
                    y(bandwidth_speedup(n, demand, SOCKET_GBS))
                )
            })
            .collect();
        svg.path(&curve.join(" "), "lf-none lf-accent-line");
        let (cx, cy) = (x(f64::from(self.cores)), y(self.speedup()));
        svg.line((cx, 226.0), (cx, 233.0), "lf-accent-line");
        svg.circle((cx, cy), 5.0, "lf-dot lf-on");
        // The corner above the ideal line is always empty.
        svg.text(
            (56.0, 44.0),
            "lf-big",
            &format!("speed-up {}×", short(self.speedup())),
        );
        svg.text(
            (56.0, 62.0),
            "lf-small lf-muted",
            &format!("{} loop, ideal {}×", LOOPS[self.kind].0, self.cores),
        );
        svg.text(
            (200.0, 280.0),
            "lf-mid lf-small",
            &format!(
                "{} × {demand} GB/s = {} GB/s asked · {SOCKET_GBS} GB/s to give",
                count(self.cores, "core", "cores"),
                self.cores * demand
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(SOCKET_CORES), 1.0),
                f64::from(self.cores),
                self.cores.to_string(),
            ),
            pick(
                "kind",
                "Loop",
                &["Compute-bound", "Memory-bound"],
                self.kind,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(cores) = action.set("cores") {
            self.cores = whole(cores, 1, SOCKET_CORES);
        }
        if let Some(kind) = action.picked("kind") {
            self.kind = kind.min(LOOPS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let demand = self.demand();
        let asked = self.cores * demand;
        let model = format!(
            "In this model the socket's memory delivers {SOCKET_GBS} GB/s and one core pulls {demand} GB/s for this loop."
        );
        let cores = count(self.cores, "core", "cores");
        let name = LOOPS[self.kind].0;
        if asked > SOCKET_GBS {
            format!(
                "The {name} loop on {cores}: they ask for {} × {demand} = {asked} GB/s and get {SOCKET_GBS} GB/s, so the speed-up is {}× where the ideal is {}×. {model}",
                self.cores,
                short(self.speedup()),
                self.cores
            )
        } else {
            format!(
                "The {name} loop on {cores}: they ask for {} × {demand} = {asked} GB/s of the socket's {SOCKET_GBS} GB/s, so the speed-up is the ideal {}×. {model}",
                self.cores,
                short(self.speedup())
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kind" => (want == "memory") == (self.kind == 1),
            "cores" => want.parse() == Ok(self.cores),
            "knee" => (want == "1") == (self.cores == self.knee()),
            "flat" => (want == "1") == self.flat(),
            _ => false,
        })
    }
}

/// How much longer a remote access takes than a local one, in the NUMA
/// figure's model (typically 1.3 to 2).
const NUMA_REMOTE: f64 = 1.5;
/// Cores drawn in each socket: a thread runs on each core of a socket in
/// use.
const NUMA_CORES: u32 = 4;
/// The option of the "run" pick that means both sockets.
const NUMA_BOTH: usize = 2;

/// Two sockets, each with its own memory: where the threads run, and on
/// which node first touch put their data.
#[derive(Clone, Debug)]
pub struct Numa {
    /// 0 or 1 for one socket, [`NUMA_BOTH`] for both.
    run: usize,
    /// The socket of the one thread that first wrote the data.
    touched: usize,
    /// Each thread first wrote its own part: the data lies where they run.
    own: bool,
}

impl Numa {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            run: match spec.text("run", "0") {
                "both" => NUMA_BOTH,
                "1" => 1,
                _ => 0,
            },
            touched: usize::from(spec.text("data", "0") == "1"),
            own: spec.flag("own"),
        }
    }

    fn runs_on(&self, node: usize) -> bool {
        self.run == NUMA_BOTH || self.run == node
    }

    /// The node whose memory the threads of `node` read.
    fn data_of(&self, node: usize) -> usize {
        if self.own { node } else { self.touched }
    }

    /// The share of the data in `node`'s memory, in percent.
    fn held(&self, node: usize) -> u32 {
        match (self.own, self.run == NUMA_BOTH) {
            (true, true) => 50,
            (true, false) => 100 * u32::from(self.run == node),
            (false, _) => 100 * u32::from(self.touched == node),
        }
    }

    /// The share of the threads whose data is on the other node, in
    /// percent.
    fn remote(&self) -> u32 {
        let (mut threads, mut far) = (0, 0);
        for node in 0..2 {
            if self.runs_on(node) {
                threads += NUMA_CORES;
                if self.data_of(node) != node {
                    far += NUMA_CORES;
                }
            }
        }
        100 * far / threads
    }

    /// The average memory access time, in local access times.
    fn time(&self) -> f64 {
        let far = f64::from(self.remote()) / 100.0;
        (1.0 - far) + far * NUMA_REMOTE
    }

    fn where_run(&self) -> &'static str {
        match self.run {
            0 => "socket 0",
            1 => "socket 1",
            _ => "both sockets",
        }
    }
}

impl Figure for Numa {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let left = |node: usize| if node == 0 { 14.0 } else { 214.0 };
        let middle = |node: usize| left(node) + 86.0;
        for node in 0..2 {
            let x = left(node);
            let busy = self.runs_on(node);
            svg.rect((x, 8.0, 172.0, 176.0), 8.0, "lf-box");
            svg.text(
                (middle(node), 26.0),
                "lf-mid lf-small lf-bold",
                &format!("Socket {node}"),
            );
            for core in 0..NUMA_CORES {
                let cx = x + 10.0 + 39.0 * f64::from(core);
                svg.rect(
                    (cx, 34.0, 35.0, 28.0),
                    4.0,
                    if busy { "lf-on" } else { "lf-soft" },
                );
                if busy {
                    svg.text((cx + 17.5, 53.0), "lf-mid lf-small lf-on-ink", "T");
                }
            }
            svg.text(
                (middle(node), 76.0),
                "lf-mid lf-tiny lf-muted",
                if busy {
                    "4 cores, a thread on each"
                } else {
                    "4 cores, idle"
                },
            );
            let held = self.held(node);
            svg.rect(
                (x + 10.0, 134.0, 152.0, 42.0),
                5.0,
                if held > 0 { "lf-c2" } else { "lf-soft" },
            );
            svg.text(
                (middle(node), 151.0),
                "lf-mid lf-small",
                &format!("memory of node {node}"),
            );
            svg.text(
                (middle(node), 167.0),
                "lf-mid lf-small lf-bold",
                &match held {
                    0 => "none of the data".to_owned(),
                    100 => "all of the data".to_owned(),
                    share => format!("{share}% of the data"),
                },
            );
        }
        // Each socket's threads, to the memory that holds their data.
        for node in 0..2 {
            if !self.runs_on(node) {
                continue;
            }
            let to = self.data_of(node);
            // The outer side of the socket, clear of a path that crosses.
            let (label, sits) = if node == 0 {
                (middle(node) - 8.0, "lf-end")
            } else {
                (middle(node) + 8.0, "")
            };
            if to == node {
                svg.arrow((middle(node), 82.0), (middle(node), 132.0), "lf-good-line");
                svg.text(
                    (label, 111.0),
                    &format!("{sits} lf-small lf-good"),
                    "local, 1×",
                );
            } else {
                let lands = if to == 0 {
                    middle(to) + 34.0
                } else {
                    middle(to) - 34.0
                };
                svg.arrow((middle(node), 82.0), (lands, 132.0), "lf-bad-line");
                svg.text(
                    (label, 111.0),
                    &format!("{sits} lf-small lf-bad"),
                    &format!("remote, {}×", short(NUMA_REMOTE)),
                );
            }
        }
        svg.text(
            (200.0, 210.0),
            "lf-mid lf-big",
            &format!("memory access: {}× the local time", short(self.time())),
        );
        let far = f64::from(self.remote()) / 100.0;
        svg.text(
            (200.0, 230.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{}% of the threads are remote: {} × 1 + {} × {} = {}",
                self.remote(),
                short(1.0 - far),
                short(far),
                short(NUMA_REMOTE),
                short(self.time())
            ),
        );
        svg.text(
            (200.0, 248.0),
            "lf-mid lf-small lf-muted",
            &if self.own {
                "first touch: each thread wrote its own part".to_owned()
            } else {
                format!(
                    "first touch: one thread on socket {} wrote it all",
                    self.touched
                )
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "run",
                "Threads run on",
                &["Socket 0", "Socket 1", "Both"],
                self.run,
            ),
            pick(
                "data",
                "Data first written on",
                &["Socket 0", "Socket 1"],
                if self.own { usize::MAX } else { self.touched },
            ),
            toggle("own", "Each thread writes its own part first", self.own),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(run) = action.picked("run") {
            self.run = run.min(NUMA_BOTH);
        }
        if let Some(node) = action.picked("data") {
            // One thread there wrote it all, so not each its own part.
            self.touched = node.min(1);
            self.own = false;
        }
        if action.pressed() == Some("own") {
            self.own = !self.own;
        }
    }

    fn readout(&self) -> String {
        let placed = if self.own {
            "each thread first wrote its own part of the data, so every part lies in its own node's memory".to_owned()
        } else {
            format!(
                "one thread on socket {0} first wrote the data, so all of it lies in node {0}'s memory",
                self.touched
            )
        };
        let reach = match self.remote() {
            0 => {
                "No thread is remote, and the average access takes the local time (1×).".to_owned()
            }
            share => format!(
                "{share}% of the threads reach it through the link between the sockets, at {}× the local time in this model, so the average access takes {}× the local time.",
                short(NUMA_REMOTE),
                short(self.time())
            ),
        };
        format!("Threads run on {}; {placed}. {reach}", self.where_run())
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "run" => match want {
                "both" => self.run == NUMA_BOTH,
                node => node.parse() == Ok(self.run) && self.run != NUMA_BOTH,
            },
            "data" => match want {
                "own" => self.own,
                node => !self.own && node.parse() == Ok(self.touched),
            },
            "own" => (want == "1") == self.own,
            "remote" => want.parse() == Ok(self.remote()),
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

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn slide(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn lanes_are_register_bits_over_element_bits() {
        assert_eq!(lanes(128, 32), 4);
        assert_eq!(lanes(256, 32), 8);
        assert_eq!(lanes(512, 32), 16);
        assert_eq!(lanes(256, 64), 4);
        assert_eq!(lanes(512, 64), 8);
        assert_eq!(instructions(32, 1), 32);
        assert_eq!(instructions(32, 4), 8);
        assert_eq!(instructions(32, 8), 4);
        assert_eq!(instructions(32, 16), 2);
        assert_eq!(instructions(1024, lanes(512, 32)), 64);
        assert_eq!(instructions(1024, lanes(256, 32)), 128);
        assert_eq!(instructions(1024, lanes(512, 64)), 128);
        // The figure's lanes are those of its three registers, and each
        // divides its arrays.
        for (bits, wanted) in [(32, 1), (128, 4), (256, 8), (512, 16)] {
            assert_eq!(lanes(bits, SIMD_ELEMENT_BITS), wanted);
            assert!(SIMD_REGISTERS.iter().any(|(b, _)| *b == bits));
            assert_eq!(SIMD_ELEMENTS % wanted, 0);
            assert_eq!(SIMD_ROW % wanted, 0);
        }
    }

    #[test]
    fn an_instruction_adds_one_register_of_elements() {
        for (choice, lanes) in [1, 4, 8, 16].into_iter().enumerate() {
            let mut s = Simd::new(&fig("par-simd"));
            s.act(&choose("lanes", choice));
            assert!(s.reached(&format!("lanes={lanes}&elements=0&done=0")));
            let mut steps = 0;
            while !s.finished() {
                s.act(&press("step"));
                steps += 1;
                assert!(s.reached(&format!("elements={}", steps * lanes)));
            }
            assert_eq!(steps, instructions(SIMD_ELEMENTS, lanes));
            assert!(s.reached(&format!("done=1&instructions={steps}")));
            // A press after the end changes nothing.
            s.act(&press("step"));
            assert!(s.reached(&format!("instructions={steps}")));
        }
        let wide = Simd::new(&fig("par-simd").set("lanes", 16));
        assert!(wide.reached("lanes=16"));
        assert!(wide.readout().contains("512-bit register (AVX-512)"));
        assert!(wide.readout().contains("the whole sum takes 2."));
    }

    #[test]
    fn the_sum_plays_and_stops_by_itself() {
        let mut s = Simd::new(&fig("par-simd").set("lanes", 8));
        assert_eq!(s.ticking(), None);
        s.act(&Action::Tick);
        assert!(s.reached("elements=0"), "a tick while paused does nothing");
        s.act(&press("play"));
        assert!(s.ticking().is_some());
        for _ in 0..3 {
            s.act(&Action::Tick);
        }
        assert!(s.reached("elements=24&instructions=3"));
        assert!(s.ticking().is_some());
        let drawn = s.draw();
        assert!(drawn.contains("3 add instructions · 24 of 32 added"));
        assert!(drawn.contains("lf-fill-good lf-flash"));
        assert!(drawn.contains("8 lanes of f32 = 256 bits"));
        s.act(&Action::Tick);
        assert!(s.reached("done=1&instructions=4"));
        assert_eq!(s.ticking(), None, "it stops at the end");
        assert!(
            s.readout()
                .contains("4 add instructions have added 32 of 32")
        );
        s.act(&press("reset"));
        assert!(s.reached("elements=0&instructions=0&done=0"));
        // The sums drawn are the sums of what is drawn above them.
        assert_eq!((Simd::a(31), Simd::b(31)), (32, 0));
        assert!((0..SIMD_ELEMENTS).all(|i| Simd::a(i) + Simd::b(i) < 100));
    }

    #[test]
    fn amdahl_is_capped_by_the_serial_part() {
        assert!((amdahl(0.95, 8.0) - 5.93).abs() < 0.005);
        assert!(close(amdahl_limit(0.95), 20.0));
        assert!(close(amdahl(0.9, 16.0), 6.4));
        assert!(close(amdahl_limit(0.9), 10.0));
        assert!(close(amdahl(0.95, 19.0), 10.0));
        assert!(close(amdahl(0.5, 1.0), 1.0));
        assert!(amdahl(0.95, 1e12) < 20.0);
        let a = Amdahl::new(&fig("par-amdahl").set("p", 95).set("cores", 8));
        assert!(a.reached("p=95&cores=8"));
        let said = a.readout();
        assert!(said.contains("16.88%") && said.contains("5.93×"), "{said}");
        assert!(said.contains("limit with any number of cores is 20×"));
        let drawn = a.draw();
        assert!(drawn.contains("speed-up 5.93×"));
        assert!(drawn.contains("5% + 95% ÷ 8 = 16.88% of the one-core time"));
        assert!(drawn.contains("1 ÷ 0.05 = 20×"));
        // Nothing parallel: no speed-up, and nothing drawn with no width.
        let mut none = Amdahl::new(&fig("par-amdahl").set("p", 0).set("cores", 64));
        assert!(none.readout().contains("speed-up of 1×"));
        assert!(!none.draw().contains("lf-c2"));
        none.act(&slide("p", 250.0));
        none.act(&slide("cores", 0.0));
        assert!(none.reached("p=99&cores=1"));
    }

    #[test]
    fn nineteen_cores_are_the_fewest_for_ten_times() {
        let mut a = Amdahl::new(&fig("par-amdahl").set("p", 95).set("cores", 1));
        assert!(!a.reached("p=95&least=10"));
        for cores in 1..=Amdahl::MAX_CORES {
            a.act(&slide("cores", f64::from(cores)));
            assert_eq!(a.reached("p=95&least=10"), cores == 19, "{cores}");
            // The whole-number test agrees with the formula.
            assert_eq!(a.reaches(10, cores), a.speedup() >= 10.0 - 1e-9, "{cores}");
        }
        a.act(&slide("cores", 19.0));
        a.act(&slide("p", 94.0));
        assert!(!a.reached("least=10"));
    }

    #[test]
    fn the_memory_bound_loop_flattens_at_the_socket() {
        let (compute, memory) = (LOOPS[0].1, LOOPS[1].1);
        assert_eq!(bandwidth_knee(memory, SOCKET_GBS), 6);
        for cores in 1..=SOCKET_CORES {
            let s = bandwidth_speedup(cores, memory, SOCKET_GBS);
            assert!(close(s, f64::from(cores.min(6))), "{cores}");
            // The compute-bound loop never meets the ceiling here.
            assert!(close(
                bandwidth_speedup(cores, compute, SOCKET_GBS),
                f64::from(cores)
            ));
        }
        assert!(bandwidth_knee(compute, SOCKET_GBS) > SOCKET_CORES);
        // A loop that one core cannot feed gains nothing from a second.
        assert!(close(bandwidth_speedup(4, 200, 120), 1.0));
        // The lesson's sum: 8 GB, one core at 10 GB/s, 20 GB/s in all.
        assert!(close(8.0 / 10.0 / bandwidth_speedup(8, 10, 20), 0.4));

        let mut b = Bandwidth::new(&fig("par-bandwidth").set("cores", 16));
        assert!(b.reached("kind=compute&cores=16&flat=0&knee=0"));
        assert!(b.readout().contains("16 × 2 = 32 GB/s"));
        assert!(b.readout().contains("the ideal 16×"));
        assert!(!b.draw().contains("channels full"));
        b.act(&choose("kind", 1));
        assert!(b.reached("kind=memory&flat=1&knee=0"));
        let said = b.readout();
        assert!(
            said.contains("16 × 20 = 320 GB/s and get 120 GB/s"),
            "{said}"
        );
        assert!(said.contains("speed-up is 6× where the ideal is 16×"));
        assert!(said.contains("delivers 120 GB/s and one core pulls 20 GB/s"));
        let drawn = b.draw();
        assert!(drawn.contains("channels full: 120 ÷ 20 = 6×"));
        assert!(drawn.contains("speed-up 6×"));
        for cores in 1..=SOCKET_CORES {
            b.act(&slide("cores", f64::from(cores)));
            assert_eq!(b.reached("kind=memory&knee=1"), cores == 6, "{cores}");
            assert_eq!(b.reached("flat=1"), cores >= 6, "{cores}");
        }
    }

    #[test]
    fn first_touch_decides_who_is_remote() {
        let mut n = Numa::new(&fig("par-numa"));
        assert!(n.reached("run=0&data=0&own=0&remote=0"));
        assert!(close(n.time(), 1.0));
        assert!(n.draw().contains("local, 1×"));
        n.act(&choose("run", 1));
        assert!(n.reached("run=1&remote=100"));
        assert!(close(n.time(), NUMA_REMOTE));
        assert!(n.draw().contains("remote, 1.5×"));
        assert!(n.readout().contains("100% of the threads"));
        n.act(&choose("run", 2));
        assert!(n.reached("run=both&remote=50"));
        assert!(close(n.time(), 1.25));
        assert!(n.draw().contains("0.5 × 1 + 0.5 × 1.5 = 1.25"));
        // The other node only swaps which half is remote.
        n.act(&choose("data", 1));
        assert!(n.reached("run=both&data=1&remote=50"));
        n.act(&press("own"));
        assert!(n.reached("run=both&data=own&own=1&remote=0"));
        assert_eq!((n.held(0), n.held(1)), (50, 50));
        assert!(n.draw().contains("50% of the data"));
        assert!(n.readout().contains("No thread is remote"));
        // Saying where one thread wrote it takes the switch off again.
        n.act(&choose("data", 0));
        assert!(n.reached("own=0&data=0&remote=50"));
        // Pinning: the threads go to the data.
        n.act(&choose("run", 0));
        assert!(n.reached("remote=0&data=0"));
        assert_eq!((n.held(0), n.held(1)), (100, 0));
        let own = Numa::new(&fig("par-numa").set("run", 1).set("own", 1));
        assert_eq!((own.held(0), own.held(1), own.remote()), (0, 100, 0));
    }

    /// The actions that answer each goal question.
    fn answer(key: &str) -> Vec<Action> {
        match key {
            "simd4" => {
                let mut moves = vec![choose("lanes", 2)];
                moves.extend((0..4).map(|_| press("step")));
                moves
            }
            "ten" => vec![slide("cores", 19.0)],
            "knee" => vec![choose("kind", 1), slide("cores", 6.0)],
            "bothlocal" => vec![press("own")],
            other => panic!("no answer written for the goal {other}"),
        }
    }

    #[test]
    fn every_goal_is_reached_by_its_actions() {
        let lesson = parallel();
        let mut goals = 0;
        for q in lesson.questions() {
            let Answer::Goal { goal } = &q.answer else {
                continue;
            };
            goals += 1;
            let spec = q.figure.as_ref().expect("a goal has a figure");
            let mut f = figure(spec).expect("the goal's figure is one of this file's");
            assert!(!f.reached(goal), "{}: reached before a move", q.id);
            let key = q.id.rsplit('.').next().unwrap_or_default();
            for action in answer(key) {
                f.act(&action);
            }
            assert!(f.reached(goal), "{}: {}", q.id, f.readout());
        }
        assert_eq!(goals, 4);
        // The same end by Play: the figure runs itself to the goal.
        let mut s = Simd::new(&fig("par-simd"));
        s.act(&choose("lanes", 2));
        s.act(&press("play"));
        while s.ticking().is_some() {
            s.act(&Action::Tick);
        }
        assert!(s.reached("done=1&instructions=4"));
    }

    #[test]
    fn the_lesson_follows_the_rules() {
        let lesson = parallel();
        assert_eq!(lesson.id, "bits.parallel");
        assert!(
            (16..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((7..=10).contains(&questions.len()), "{}", questions.len());
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let mut figures = std::collections::BTreeSet::new();
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three text steps in a row at {at}");
                    assert!(!body.contains('—'), "an em dash at {at}");
                }
                Step::Figure { figure, .. } => {
                    texts = 0;
                    assert!(figure.id.starts_with("par-"));
                    figures.insert(figure.id.clone());
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "the figure at {at} is not followed by a question"
                    );
                }
                _ => texts = 0,
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(
            lesson.steps.last(),
            Some(Step::Text { body }) if body.starts_with("**What you can do now**")
        ));
        for spec in [
            fig("par-simd"),
            fig("par-amdahl"),
            fig("par-bandwidth"),
            fig("par-numa"),
        ] {
            let f = figure(&spec).expect("a figure of this file");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{}", spec.id);
            assert!(f.controls().len() <= 4, "{}", spec.id);
            assert!(f.readout().ends_with('.'), "{}", spec.id);
        }
        assert!(figure(&fig("cache-sim")).is_none());
    }

    #[test]
    fn the_answers_are_the_models_numbers() {
        let lesson = parallel();
        let value = |key: &str| {
            lesson
                .questions()
                .find(|q| q.id == format!("bits.parallel.{key}"))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no number question {key}"))
        };
        assert!(close(
            value("adds"),
            f64::from(instructions(1024, lanes(512, 32)))
        ));
        assert!(close(value("amdahl16"), amdahl(0.9, 16.0)));
        assert!(close(value("scan"), 36.0 / 120.0));
        // Figures quoted in the explanations.
        assert!(close(0.1 + 0.9 / 16.0, 0.15625));
        assert!(close(0.05 + 0.95 / 8.0, 0.16875));
        assert!((0.1_f64 / 0.15625 - 0.64).abs() < 1e-9);
        assert_eq!(LOOPS[0].1 * SOCKET_CORES, 64);
        assert_eq!(SOCKET_CORES - bandwidth_knee(LOOPS[1].1, SOCKET_GBS), 26);
        assert_eq!(4 * 8, 32, "four u64 counters in bytes");
    }
}
