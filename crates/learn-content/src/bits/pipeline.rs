//! Lesson 9: pipelines, hazards and branch prediction.
//!
//! Four figures: the classic pipeline grid, run from a small model of a
//! five-stage processor ([`Diagram`]); logic cut into stages with a
//! register between them ([`Clock`]); the 2-bit counter beside a 1-bit
//! predictor ([`Predictor`]); and what mispredictions cost ([`Cost`]).

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig, plain};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![pipeline()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "pipe-diagram" => Box::new(Diagram::new(spec)),
        "pipe-clock" => Box::new(Clock::new(spec)),
        "pipe-predictor" => Box::new(Predictor::new(spec)),
        "pipe-cpi" => Box::new(Cost::new(spec)),
        _ => return None,
    })
}

fn pipeline() -> Lesson {
    Lesson::new("bits", "pipeline", "Pipelines and prediction", 15)
        .summary("Trace instructions through a five-stage pipeline, count what stalls and wrong branch guesses cost, and predict when a branch will be slow.")
        .text(
            "The processor of the last lesson finishes one instruction before it starts the next. While the ALU works, the memory that fetched the instruction sits idle; while the result is written back, the ALU idles. Most of the hardware waits most of the time.

A **pipeline** fixes that the way an assembly line does. Cut the work into stages, put a register between one stage and the next, and start a new instruction as soon as the one before has moved on. The classic pipeline has five stages:

1. **Fetch** (IF): read the instruction the program counter points at.
2. **Decode** (ID): work out what it is and read its registers.
3. **Execute** (EX): the ALU computes a result, an address or a comparison.
4. **Memory** (MEM): `lw` reads data memory and `sw` writes it; the others pass through.
5. **Write back** (WB): the result goes into its register.

On every clock cycle each instruction moves one stage on, and a new one enters.",
        )
        .goal(
            "fill",
            "Four instructions that do not depend on each other. Step the clock until the last one has written back, and count the cycles.",
            fig("pipe-diagram"),
            "program=0&done=1",
            "Eight cycles. The first instruction needs five to pass the five stages, and after it one more finishes on every cycle, so n instructions take n + 4 cycles. A million would take 1 000 004: one cycle per instruction, although each still spends five cycles inside. Look at cycle 4: four instructions are in four different stages at once. That overlap is the whole gain.",
        )
        .hint("Press Step one cycle until every row has reached WB.")
        .text(
            "Two numbers describe a pipeline. **Latency** is how long one instruction takes from fetch to write back. **Throughput** is how many instructions finish per second. A pipeline does nothing for latency. It raises throughput, because an instruction finishes on every cycle and the cycle is now short.

How short? A stage must finish inside one cycle, and so must the register that holds its result for the next stage:

```
clock period = slowest stage + register delay
```

If the stages were equally long and registers cost nothing, cutting the logic into n stages would make the clock n times as fast: the **ideal speed-up is the number of stages**. Three things keep a real pipeline below it: unequal stages, the registers' own delay, and cycles lost when instructions get in each other's way. The first two you can calculate now. The third is the rest of this lesson.",
        )
        .number(
            "period",
            "The five stages need 200, 100, 200, 200 and 100 ps. Each pipeline register adds 20 ps. What is the shortest clock period that works?",
            220.0,
            "ps",
            "The slowest stage sets the pace for all: 200 + 20 = 220 ps. The 100 ps stages sit idle for half of every cycle. Without a pipeline an instruction needs all 800 ps of logic and one register, 820 ps, so the speed-up is 820 ÷ 220 ≈ 3.7, not 5. And latency got worse: one instruction now takes 5 × 220 = 1 100 ps to come out.",
        )
        .hint("Every stage gets the same cycle, so the cycle must fit the slowest stage and its register.")
        .goal(
            "deeper",
            "Here the same 800 ps of logic can be cut between any two of its sixteen 50 ps blocks. Keep the registers at 20 ps, and find the smallest number of stages that makes the clock more than five times as fast as one stage.",
            fig("pipe-clock"),
            "stages=8&register=20",
            "Eight stages: 100 ps of logic + 20 ps = 120 ps, and 820 ÷ 120 ≈ 6.8. Six and seven stages reach only 4.8, because sixteen blocks do not divide evenly and the slowest stage still holds three of them: an uneven cut buys nothing. Sixteen stages give 11.7, not 16, since every 50 ps stage drags a 20 ps register along. And the latency at eight stages is 8 × 120 = 960 ps, longer than the 820 ps you started from.",
        )
        .hint("Watch the last row as you move the Stages slider. Five stages give 3.73.")
        .multi(
            "never",
            "A five-stage pipeline never runs a program five times as fast as the same processor without one. Which of these are reasons?",
            &[
                "The stages are not equally long, and the slowest sets the clock",
                "Every stage adds the delay of its register",
                "Each instruction now needs five cycles where it needed one",
                "Some cycles are lost to waiting and to work that is thrown away",
            ],
            &[0, 1, 3],
            "The first two stretch the clock period beyond a fifth of the original. The last adds cycles, and the rest of the lesson counts them. The third is true but costs nothing: an instruction does spend five cycles inside, yet one finishes on every cycle, and for a long program only that rate matters.",
        )
        .text(
            "Overlapping works as long as instructions do not depend on each other. But a program is a chain of dependencies:

```
addi x1, x0, 5
add  x2, x1, x1
```

The `add` reads x1 in its decode stage, in cycle 3. The `addi` is only computing the 5 in that cycle, and does not write it into x1 until its write-back stage in cycle 5. Left alone, the `add` would read a stale x1. This is a **data hazard**: an instruction needs a result that is not written back yet.

The simple cure is to wait. The pipeline holds the `add` in decode, holds the instructions behind it, and sends a do-nothing **bubble** down the stages in its place. Each cycle spent this way is a **stall**.

> A register is written in the first half of a cycle and read in the second, so the `add` can read x1 in the same cycle the `addi` writes it.",
        )
        .figure(
            fig("pipe-diagram").set("program", 1),
            "Step through with forwarding off. Count the cycles the add spends waiting for x1, and the cycles the whole program takes.",
        )
        .text(
            "Two lost cycles for every dependent pair would ruin the pipeline, because most instructions use a result made just before them. But look at when the 5 actually *exists*: at the end of the `addi`'s execute stage, in cycle 3. It just has not reached its register yet.

**Forwarding** adds wires from the pipeline registers after execute and memory straight back to the ALU's inputs, and a comparison that notices when the register an instruction reads is the one an instruction ahead is about to write. The `add` then takes the 5 off the wire in cycle 4, on time. Turn forwarding on in the figure above: the arrow is the forwarded value, and the wait is gone.

One case remains. A `lw` has its value only at the end of its *memory* stage, a cycle later than an ALU result. An instruction right behind it would need that value at the start of the same cycle, and no wire runs backwards in time. So a load followed at once by its use costs one bubble even with forwarding: the **load-use hazard**.",
        )
        .goal(
            "forward",
            "This program loads x1 and uses it in the very next instruction. As it stands it takes 9 cycles. Make it finish in 8.",
            fig("pipe-diagram").set("program", 2),
            "program=2&cycles=8&done=1",
            "With forwarding on, the loaded value goes from the end of the lw's memory stage straight into the add's execute stage, and one bubble is left where there were two. Eight is the best this order of instructions allows: 3 instructions + 4 cycles to fill the pipeline + 1 bubble. A compiler that knows this moves an unrelated instruction between a load and its use when it can, so the slot does useful work.",
        )
        .hint("Turn forwarding on, then run to the end.")
        .text(
            "A branch poses a different problem. `beq x5, x0, L` compares its registers in the execute stage. Until then the processor does not know which instruction comes next, yet the fetch stage has to fetch *something* on every cycle. This is a **control hazard**.

Waiting for every branch to be decided would cost cycles on each one, and roughly one instruction in five or six is a branch. So the processor **guesses**, and goes on fetching along the guessed path. If the guess was right, nothing is lost. If it was wrong, the instructions fetched behind the branch are **flushed**: thrown away before they change any register or memory, and fetching starts again at the right place.

The pipeline in the figure makes the simplest guess there is: not taken, carry on with the next instruction in line.",
        )
        .figure(
            fig("pipe-diagram").set("program", 3),
            "x5 holds 0, so this branch is taken. Step through and watch what happens to the two instructions fetched behind it.",
        )
        .number(
            "later",
            "Here the branch is decided in execute, the third stage, and a wrong guess flushes two instructions. If it were decided one stage later, in memory, how many instructions would a wrong guess flush?",
            3.0,
            "instructions",
            "One wrong instruction enters on every cycle between fetching the branch and deciding it. Decided in stage 3, two have come in behind it; in stage 4, three. This is the price of a deep pipeline. A modern processor has many more stages and decides a branch far down the line, so a wrong guess costs it about 15 to 20 cycles.",
        )
        .hint("Count the instructions that enter the pipeline after the branch and before it is decided.")
        .text(
            "Everything now hangs on guessing well: **branch prediction**. A predictor answers, for each branch as it is fetched, taken or not taken.

- A **static** predictor always gives the same answer. *Always taken* suits the branch at the bottom of a loop, which jumps back on every iteration but the last.
- A **1-bit predictor** remembers, for each branch, which way it went last time, and predicts the same again.
- A **2-bit saturating counter** keeps a number from 0 to 3 for each branch. Taken adds one, not taken takes one away, and at 0 and at 3 it stays put: it *saturates*. At 2 or 3 it predicts taken, at 0 or 1 not taken.

The four states have names: strongly not taken (00), weakly not taken (01), weakly taken (10) and strongly taken (11).",
        )
        .goal(
            "flip",
            "This branch has been taken many times, and its counter sits at strongly taken. Feed it outcomes until it predicts not taken.",
            fig("pipe-predictor").set("start", 3),
            "predicts=not",
            "It takes two not-taken outcomes in a row. The first only weakens the counter to weakly taken, which still predicts taken. One surprise does not change a 2-bit counter's mind, and that stubbornness is exactly what a loop needs.",
        )
        .hint("One press of Not taken moves the counter one state to the left.")
        .figure(
            fig("pipe-predictor").set("compare", 1),
            "Play the loop of 5: its closing branch is taken four times and then not taken at the exit, three times over. Find where each predictor is wrong. Then play the alternating pattern.",
        )
        .choice(
            "loop",
            "A loop of 10 iterations runs again and again. Its closing branch is taken nine times, then not taken. Once warmed up, how often is each predictor right?",
            &[
                "1-bit 90%, 2-bit 90%",
                "1-bit 80%, 2-bit 90%",
                "1-bit 90%, 2-bit 95%",
                "1-bit 80%, 2-bit 80%",
            ],
            1,
            "Both miss the exit: nothing they remember says this iteration is the last. The 1-bit predictor now remembers \"not taken\" and misses again on the first iteration of the next run: 2 wrong in 10, so 80%. The 2-bit counter only slips from strongly to weakly taken at the exit, still predicts taken when the loop starts again, and climbs back: 1 wrong in 10, so 90%. On the alternating pattern both do badly, although the pattern could hardly be simpler: neither looks further than which way this one branch has been leaning.",
        )
        .hint("Count the wrong guesses in one run of the loop, including the first iteration after an exit.")
        .text(
            "Real predictors look further. They keep the outcomes of the last many branches as a **history** and learn which histories end in taken, so an alternating branch or the exit of a short loop becomes predictable. On typical code they are right more than 95% of the time.

What do the remaining misses cost? Say every instruction takes one cycle, except that a mispredicted branch adds the penalty:

```
CPI = 1 + branch fraction × misprediction rate × penalty
```

With 20% of instructions branches, 5% of those mispredicted and a penalty of 15 cycles, CPI = 1 + 0.20 × 0.05 × 15 = 1.15. One wrong guess in a hundred instructions makes the whole program 15% slower.",
        )
        .figure(
            fig("pipe-cpi"),
            "The three factors multiply. Set the misprediction rate to 50%, a coin toss, and see what a long penalty makes of it.",
        )
        .about(
            "cpi",
            "A quarter of a program's instructions are branches. The predictor is right on 96% of them, and a wrong guess costs 20 cycles. What is the CPI?",
            1.2,
            0.005,
            "cycles per instruction",
            "The formula wants the rate of wrong guesses: 100% − 96% = 4%. CPI = 1 + 0.25 × 0.04 × 20 = 1.2. A predictor that is right 96 times in 100 still adds 20% to the running time, because each miss is so dear. At 99% the CPI would be 1.05.",
        )
        .hint("Right on 96% means wrong on 4%.")
        .text(
            "This has a famous consequence. Take a loop that adds up the elements above a threshold:

```
total = 0
for x in data:
    if x > t:
        total += x
```

Compiled, as it would be in C or Rust, the `if` becomes a branch that depends on the data. On **shuffled** data it goes either way at random, and no predictor beats a coin toss. On **sorted** data it goes one way for the whole first part and the other way for the whole rest: a wrong guess or two at the crossover in place of one for every two elements. Same instructions, same numbers, same total, and the sorted run can be several times faster.

The other cure is to have no branch. **Branchless** code does the work for both outcomes and selects: with a *conditional move* instruction, or with arithmetic on the comparison itself, as in `total += x * (x > t)`. It does a little more on every element and never mispredicts. Compilers often make this swap for you, and then the order of the data stops mattering.

In NumPy you rarely write the branch at all. `a > t` is one compiled loop that writes a 0 or a 1 for every element whatever the data, and `(a * (a > t)).sum()` is plain arithmetic on that mask. `a[a > t].sum()` starts from the same mask.",
        )
        .about(
            "shuffled",
            "The compiled loop runs 5 instructions per element, and one of them is the `if` branch. On shuffled data that branch is mispredicted half the time, at 16 cycles each. Count every other instruction as one cycle. What is the CPI?",
            2.6,
            0.005,
            "cycles per instruction",
            "One instruction in five is the branch, so CPI = 1 + 0.20 × 0.50 × 16 = 2.6. On sorted data the same branch is almost never mispredicted and the CPI is close to 1: the shuffled run takes about 2.6 times as long for the very same instructions. A branchless version might run 6 instructions per element in place of 5, at a CPI near 1 on any data: 20% more work to be rid of a 160% penalty.",
        )
        .hint("The branch fraction is 1 in 5, and a coin toss is wrong half the time.")
        .text(
            "The five-stage pipeline is the idea. A modern core stretches it three ways.

**Superscalar**: it fetches, decodes and executes several instructions per cycle, about four to eight, so its CPI can fall below 1.

**Out-of-order execution**: it does not queue behind a stalled instruction. It keeps hundreds of instructions in flight, runs each as soon as its inputs are ready, and then *commits* the results strictly in program order, so the outcome is the same as running them one by one.

**Speculation**: everything fetched behind a predicted branch runs on the assumption that the guess was right, and is committed only once the branch is confirmed. A wrong guess throws all of it away, which is why a misprediction costs so much more than the two cycles of the five-stage pipeline.",
        )
        .text(
            "**What you can do now**

- Lay instructions out on the five stages and count the cycles: n + 4, plus one for each stall and each flushed instruction.
- Find a clock period from stage and register delays, and say why the speed-up stays below the number of stages.
- Spot a data hazard, say what forwarding removes, and where a load still costs a bubble.
- Trace a 2-bit counter through a pattern of outcomes and compare it with a 1-bit predictor.
- Work out CPI from the branch fraction, the misprediction rate and the penalty, and say why sorted data and branchless code run faster.

Next: caches, and why the memory stage is rarely as quick as this lesson pretended.",
        )
}

// The pipeline grid.

/// The five stages: the short name drawn in a cell, and the name in words.
const STAGES: [(&str, &str); 5] = [
    ("IF", "fetch"),
    ("ID", "decode"),
    ("EX", "execute"),
    ("MEM", "memory"),
    ("WB", "write back"),
];

const STAGE_CLASS: [&str; 5] = ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5"];

/// The stage a branch is decided in (execute).
const DECIDE: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Addi,
    Add,
    Lw,
    Beq,
}

/// One instruction of the little RISC-V subset the grid runs.
#[derive(Clone, Copy, Debug)]
struct Ins {
    op: Op,
    rd: usize,
    rs1: usize,
    rs2: usize,
    /// An immediate, a load's offset, or the index of a branch's target.
    imm: i64,
}

impl Ins {
    const fn addi(rd: usize, rs1: usize, imm: i64) -> Self {
        Self {
            op: Op::Addi,
            rd,
            rs1,
            rs2: 0,
            imm,
        }
    }

    const fn add(rd: usize, rs1: usize, rs2: usize) -> Self {
        Self {
            op: Op::Add,
            rd,
            rs1,
            rs2,
            imm: 0,
        }
    }

    const fn lw(rd: usize, offset: i64, rs1: usize) -> Self {
        Self {
            op: Op::Lw,
            rd,
            rs1,
            rs2: 0,
            imm: offset,
        }
    }

    /// Branch to the instruction at index `target` when the two are equal.
    const fn beq(rs1: usize, rs2: usize, target: i64) -> Self {
        Self {
            op: Op::Beq,
            rd: 0,
            rs1,
            rs2,
            imm: target,
        }
    }

    /// The register it writes (x0 is never written).
    fn dest(&self) -> Option<usize> {
        (self.op != Op::Beq && self.rd != 0).then_some(self.rd)
    }

    /// The registers it reads (x0 is always 0, so never waited for).
    fn sources(&self) -> [Option<usize>; 2] {
        let read = match self.op {
            Op::Addi | Op::Lw => [self.rs1, 0],
            Op::Add | Op::Beq => [self.rs1, self.rs2],
        };
        read.map(|r| (r != 0).then_some(r))
    }

    fn text(&self) -> String {
        match self.op {
            Op::Addi => format!("addi x{}, x{}, {}", self.rd, self.rs1, self.imm),
            Op::Add => format!("add x{}, x{}, x{}", self.rd, self.rs1, self.rs2),
            Op::Lw => format!("lw x{}, {}(x{})", self.rd, self.imm, self.rs1),
            Op::Beq => format!("beq x{}, x{}, L", self.rs1, self.rs2),
        }
    }
}

/// The programs to pick from. Registers start at 0.
const PROGRAMS: [&[Ins]; 4] = [
    &[
        Ins::addi(1, 0, 1),
        Ins::addi(2, 0, 2),
        Ins::addi(3, 0, 3),
        Ins::addi(4, 0, 4),
    ],
    &[Ins::addi(1, 0, 5), Ins::add(2, 1, 1), Ins::addi(3, 0, 3)],
    &[Ins::lw(1, 0, 10), Ins::add(2, 1, 1), Ins::addi(3, 0, 3)],
    &[
        Ins::addi(1, 0, 1),
        Ins::beq(5, 0, 4),
        Ins::addi(2, 0, 2),
        Ins::addi(3, 0, 3),
        Ins::addi(4, 0, 4),
    ],
];

const PROGRAM_NAMES: [&str; 4] = [
    "No hazards",
    "Add then use",
    "Load then use",
    "Taken branch",
];

const PROGRAM_NOTES: [&str; 4] = [
    "four instructions that do not depend on each other",
    "the add needs the x1 that the addi before it computes",
    "the add needs the x1 that the lw before it loads",
    "x5 is 0, so the beq jumps to L",
];

/// The data memory a `lw` reads: four words, addressed by byte.
const DATA: [i64; 4] = [7, 11, 13, 17];

fn word(address: i64) -> i64 {
    let at = usize::try_from((address / 4).rem_euclid(4)).unwrap_or(0);
    DATA[at]
}

/// What an instruction is doing in one cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    /// Its first cycle in this stage.
    Stage(usize),
    /// Held in this stage for another cycle.
    Wait(usize),
    /// Thrown away.
    Flush,
}

/// One fetched instruction and what it did, cycle by cycle.
#[derive(Clone, Debug)]
struct Row {
    /// Its index in the program.
    ins: usize,
    /// The cycle it was fetched in (the first is 1).
    first: usize,
    cells: Vec<Cell>,
    flushed: bool,
    /// The cycle it wrote back in.
    done: Option<usize>,
    /// Where it goes, once it is a branch found to be taken.
    taken: Option<usize>,
}

impl Row {
    fn enter(&mut self, stage: usize) {
        let held = matches!(
            self.cells.last(),
            Some(Cell::Stage(s) | Cell::Wait(s)) if *s == stage
        );
        self.cells.push(if held {
            Cell::Wait(stage)
        } else {
            Cell::Stage(stage)
        });
    }

    /// Its cells with the cycle each is in.
    fn timed(&self) -> impl Iterator<Item = (usize, Cell)> + '_ {
        self.cells
            .iter()
            .enumerate()
            .map(|(k, cell)| (self.first + k, *cell))
    }
}

/// A value taken off the wire: it leaves row `from` at the end of `cycle`
/// and is used by row `to` in execute in the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Forward {
    from: usize,
    to: usize,
    cycle: usize,
}

/// A program run through the pipeline.
#[derive(Clone, Debug)]
struct Schedule {
    /// Every instruction fetched, in the order fetched.
    rows: Vec<Row>,
    cycles: usize,
    /// Cycles in which decode was held and a bubble sent on.
    stalls: usize,
    forwards: Vec<Forward>,
    /// The registers at the end.
    regs: [i64; 32],
}

/// Runs `program` through five stages, cycle by cycle.
///
/// Decode holds an instruction whose source is still on its way: without
/// forwarding, while the instruction that writes it is in execute or
/// memory; with forwarding, only while a load that writes it is in
/// execute. A branch is guessed not taken and decided in stage `decide`
/// (2 is execute, 3 memory); when taken, everything behind it is flushed.
fn schedule(program: &[Ins], forwarding: bool, decide: usize) -> Schedule {
    let decide = decide.clamp(2, 3);
    let mut rows: Vec<Row> = Vec::new();
    // The row in each stage during this cycle.
    let mut slots: [Option<usize>; 5] = [None; 5];
    let mut regs = [0_i64; 32];
    let (mut pc, mut cycle, mut stalls) = (0, 0, 0);
    let mut forwards: Vec<Forward> = Vec::new();
    // A cap, should a program ever loop.
    while cycle < 64 {
        if slots[0].is_none() && pc < program.len() {
            rows.push(Row {
                ins: pc,
                first: cycle + 1,
                cells: Vec::new(),
                flushed: false,
                done: None,
                taken: None,
            });
            slots[0] = Some(rows.len() - 1);
            pc += 1;
        }
        if slots.iter().all(Option::is_none) {
            break;
        }
        cycle += 1;
        for (stage, slot) in slots.iter().enumerate() {
            if let Some(r) = slot {
                rows[*r].enter(stage);
            }
        }
        if let Some(r) = slots[4] {
            rows[r].done = Some(cycle);
        }
        // A branch in execute compares its registers.
        if let Some(r) = slots[2] {
            let ins = program[rows[r].ins];
            if ins.op == Op::Beq && regs[ins.rs1] == regs[ins.rs2] {
                rows[r].taken = usize::try_from(ins.imm).ok();
            }
        }
        // A taken branch reaching the deciding stage flushes what is behind.
        let mut now = slots;
        if let Some(target) = slots[decide].and_then(|r| rows[r].taken) {
            for slot in &mut now[..decide] {
                if let Some(r) = slot.take() {
                    rows[r].flushed = true;
                    rows[r].cells.push(Cell::Flush);
                }
            }
            pc = target;
        }
        // Execute: instructions pass here in program order, and a flushed
        // one never does, so this is the program's true effect.
        if let Some(r) = now[2] {
            let ins = program[rows[r].ins];
            let (a, b) = (regs[ins.rs1], regs[ins.rs2]);
            let result = match ins.op {
                Op::Addi => a + ins.imm,
                Op::Add => a + b,
                Op::Lw => word(a + ins.imm),
                Op::Beq => 0,
            };
            if let Some(rd) = ins.dest() {
                regs[rd] = result;
            }
        }
        // Decode: is every source there, or on a wire?
        let mut hold = false;
        let mut wires: Vec<Forward> = Vec::new();
        if let Some(r) = now[1] {
            for source in program[rows[r].ins].sources().into_iter().flatten() {
                // The youngest instruction ahead that writes it.
                let writer = [now[2], now[3]]
                    .into_iter()
                    .flatten()
                    .find(|w| program[rows[*w].ins].dest() == Some(source));
                let Some(w) = writer else { continue };
                let loading = now[2] == Some(w) && program[rows[w].ins].op == Op::Lw;
                if !forwarding || loading {
                    hold = true;
                } else {
                    let wire = Forward {
                        from: w,
                        to: r,
                        cycle,
                    };
                    if !wires.contains(&wire) {
                        wires.push(wire);
                    }
                }
            }
        }
        let mut next = [None, None, None, now[2], now[3]];
        if hold {
            stalls += 1;
            next[0] = now[0];
            next[1] = now[1];
        } else {
            forwards.extend(wires);
            next[1] = now[0];
            next[2] = now[1];
        }
        slots = next;
    }
    Schedule {
        rows,
        cycles: cycle,
        stalls,
        forwards,
        regs,
    }
}

/// `n` of something, in words: "1 cycle", "2 cycles".
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The pipeline grid: instructions down, clock cycles across, each cell
/// the stage that instruction is in.
#[derive(Clone, Debug)]
pub struct Diagram {
    program: usize,
    forwarding: bool,
    /// Cycles shown so far.
    cycle: usize,
    plan: Schedule,
}

const GRID_LEFT: f64 = 118.0;
const GRID_TOP: f64 = 22.0;
const GRID_CELL: f64 = 31.0;
const GRID_ROW: f64 = 32.0;
const GRID_COLUMNS: usize = 9;
const GRID_ROWS: usize = 5;

impl Diagram {
    pub fn new(spec: &FigureSpec) -> Self {
        let program = usize::try_from(spec.whole("program", 0).clamp(0, 3)).unwrap_or(0);
        let forwarding = spec.flag("forward");
        let plan = schedule(PROGRAMS[program], forwarding, DECIDE);
        let cycle = if spec.flag("run") {
            plan.cycles
        } else {
            usize::try_from(spec.whole("cycle", 0))
                .unwrap_or(0)
                .min(plan.cycles)
        };
        Self {
            program,
            forwarding,
            cycle,
            plan,
        }
    }

    fn done(&self) -> bool {
        self.cycle == self.plan.cycles
    }

    /// Runs the program again as it is now set. A finished run stays
    /// finished; one under way keeps its cycle.
    fn replan(&mut self) {
        let done = self.done();
        self.plan = schedule(PROGRAMS[self.program], self.forwarding, DECIDE);
        self.cycle = if done {
            self.plan.cycles
        } else {
            self.cycle.min(self.plan.cycles)
        };
    }

    /// Instructions that have written back by `cycle`.
    fn finished_by(&self, cycle: usize) -> usize {
        let rows = self.plan.rows.iter();
        rows.filter(|r| r.done.is_some_and(|d| d <= cycle)).count()
    }

    /// Instructions that will finish.
    fn kept(&self) -> usize {
        self.plan.rows.iter().filter(|r| !r.flushed).count()
    }

    /// Cycles decode has been held by `cycle`.
    fn stalled_by(&self, cycle: usize) -> usize {
        let cells = self.plan.rows.iter().flat_map(Row::timed);
        cells
            .filter(|(at, cell)| *at <= cycle && *cell == Cell::Wait(1))
            .count()
    }

    /// Instructions thrown away by `cycle`.
    fn flushed_by(&self, cycle: usize) -> usize {
        let cells = self.plan.rows.iter().flat_map(Row::timed);
        cells
            .filter(|(at, cell)| *at <= cycle && *cell == Cell::Flush)
            .count()
    }

    /// A row's instruction as written, with `L:` on a branch's target.
    fn label(&self, row: &Row) -> String {
        let program = PROGRAMS[self.program];
        let target = program
            .iter()
            .any(|i| i.op == Op::Beq && usize::try_from(i.imm) == Ok(row.ins));
        let text = program[row.ins].text();
        if target { format!("L: {text}") } else { text }
    }
}

impl Figure for Diagram {
    fn size(&self) -> (u32, u32) {
        (400, 224)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let column = |cycle: usize| GRID_LEFT + (cycle as f64 - 1.0) * GRID_CELL;
        let bottom = GRID_TOP + GRID_ROWS as f64 * GRID_ROW;
        svg.text((4.0, 14.0), "lf-small lf-muted", "clock cycle");
        if self.cycle > 0 {
            svg.rect((column(self.cycle), 2.0, GRID_CELL, bottom), 4.0, "lf-soft");
        }
        for cycle in 1..=GRID_COLUMNS {
            svg.text(
                (column(cycle) + GRID_CELL / 2.0, 14.0),
                if cycle == self.cycle {
                    "lf-mid lf-small lf-bold"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &cycle.to_string(),
            );
        }
        for (r, row) in self.plan.rows.iter().enumerate().take(GRID_ROWS) {
            let y = GRID_TOP + r as f64 * GRID_ROW;
            svg.line((4.0, y), (398.0, y), "lf-rule");
            let gone = row
                .timed()
                .any(|(at, cell)| at <= self.cycle && cell == Cell::Flush);
            svg.text(
                (4.0, y + 20.0),
                if row.first > self.cycle || gone {
                    "lf-mono lf-small lf-muted"
                } else {
                    "lf-mono lf-small"
                },
                &self.label(row),
            );
            for (at, cell) in row.timed() {
                if at > self.cycle || at > GRID_COLUMNS {
                    break;
                }
                let (class, text) = match cell {
                    Cell::Stage(s) => (STAGE_CLASS[s], STAGES[s].0),
                    Cell::Wait(_) => ("lf-fill-warn", "wait"),
                    Cell::Flush => ("lf-fill-bad", "flush"),
                };
                let x = column(at);
                svg.rect((x + 1.0, y + 5.0, GRID_CELL - 2.0, 22.0), 4.0, class);
                svg.text((x + GRID_CELL / 2.0, y + 20.0), "lf-mid lf-small", text);
            }
        }
        // A forwarded value: from the cell that made it to the execute
        // stage that uses it, one cycle on.
        for wire in &self.plan.forwards {
            if wire.cycle < self.cycle {
                let x = column(wire.cycle) + GRID_CELL / 2.0;
                svg.arrow(
                    (x, GRID_TOP + wire.from as f64 * GRID_ROW + 27.0),
                    (x + GRID_CELL, GRID_TOP + wire.to as f64 * GRID_ROW + 5.0),
                    "lf-accent-line",
                );
            }
        }
        let legend: Vec<String> = STAGES.iter().map(|(s, n)| format!("{s} {n}")).collect();
        svg.text(
            (200.0, bottom + 16.0),
            "lf-mid lf-small lf-muted",
            &legend.join(" · "),
        );
        svg.text(
            (200.0, bottom + 36.0),
            "lf-mid",
            &format!(
                "cycle {} of {} · finished {} of {} · stalled {} · flushed {}",
                self.cycle,
                self.plan.cycles,
                self.finished_by(self.cycle),
                self.kept(),
                self.stalled_by(self.cycle),
                self.flushed_by(self.cycle)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("program", "Program", &PROGRAM_NAMES, self.program),
            toggle("forward", "Forwarding", self.forwarding),
            button(
                "step",
                if self.done() {
                    "Start again"
                } else {
                    "Step one cycle"
                },
                true,
            ),
            button("run", "Run to the end", !self.done()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(program) = action.picked("program") {
            self.program = program.min(PROGRAMS.len() - 1);
            self.cycle = 0;
            self.replan();
        }
        match action.pressed() {
            Some("forward") => {
                self.forwarding = !self.forwarding;
                self.replan();
            }
            Some("step") => self.cycle = if self.done() { 0 } else { self.cycle + 1 },
            Some("run") => self.cycle = self.plan.cycles,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let finished = self.finished_by(self.cycle);
        let mut out = format!(
            "{}: {}. Forwarding is {}. Cycle {} of {}: {} of {} instructions finished, {} stalled, {} flushed.",
            PROGRAM_NAMES[self.program],
            PROGRAM_NOTES[self.program],
            if self.forwarding { "on" } else { "off" },
            self.cycle,
            self.plan.cycles,
            finished,
            self.kept(),
            count(self.stalled_by(self.cycle), "cycle", "cycles"),
            count(self.flushed_by(self.cycle), "instruction", "instructions"),
        );
        if self.plan.forwards.iter().any(|w| w.cycle < self.cycle) {
            out.push_str(" The arrow is a forwarded value.");
        }
        if self.done() && finished > 0 {
            out.push_str(&format!(
                " {} cycles ÷ {} instructions = CPI {}, and 4 of those cycles only fill the pipeline.",
                self.plan.cycles,
                finished,
                plain(self.plan.cycles as f64 / finished as f64)
            ));
            // What the program did: a flushed instruction leaves no trace.
            let left: Vec<String> = (1..=4)
                .map(|r| format!("x{r} = {}", self.plan.regs[r]))
                .collect();
            out.push_str(&format!(" It leaves {}.", left.join(", ")));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "program" => want.parse() == Ok(self.program),
            "forward" => (want == "1") == self.forwarding,
            "cycle" => want.parse() == Ok(self.cycle),
            "cycles" => want.parse() == Ok(self.plan.cycles),
            "done" => (want == "1") == self.done(),
            "stalls" => want.parse() == Ok(self.plan.stalls),
            "flushed" => want.parse() == Ok(self.flushed_by(self.plan.cycles)),
            "finished" => want.parse() == Ok(self.finished_by(self.cycle)),
            _ => false,
        })
    }
}

// Logic cut into stages.

/// The logic to cut: sixteen blocks of 50 ps.
const BLOCKS: u32 = 16;
const BLOCK_PS: u32 = 50;

/// A fixed length of logic cut into stages, with a register after each:
/// the slowest stage and the register set the clock.
#[derive(Clone, Debug)]
pub struct Clock {
    stages: u32,
    /// A register's delay, in ps.
    register: u32,
}

impl Clock {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            stages: u32::try_from(spec.whole("stages", 5).clamp(1, i64::from(BLOCKS))).unwrap_or(5),
            register: u32::try_from(spec.whole("register", 20).clamp(0, 50)).unwrap_or(20),
        }
    }

    /// Blocks in each stage: as even as whole blocks allow, the longer
    /// stages first.
    fn sizes(&self) -> Vec<u32> {
        let (each, over) = (BLOCKS / self.stages, BLOCKS % self.stages);
        (0..self.stages)
            .map(|stage| each + u32::from(stage < over))
            .collect()
    }

    /// The slowest stage's logic, in ps.
    fn slowest(&self) -> u32 {
        BLOCKS.div_ceil(self.stages) * BLOCK_PS
    }

    /// The clock period, in ps.
    pub fn period(&self) -> u32 {
        self.slowest() + self.register
    }

    /// One instruction from start to end, in ps.
    pub fn latency(&self) -> u32 {
        self.stages * self.period()
    }

    /// The period with all the logic in one stage, in ps.
    fn whole(&self) -> u32 {
        BLOCKS * BLOCK_PS + self.register
    }

    /// How many times as fast the clock is as with one stage.
    pub fn speed_up(&self) -> f64 {
        f64::from(self.whole()) / f64::from(self.period())
    }
}

impl Figure for Clock {
    fn size(&self) -> (u32, u32) {
        (400, 208)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} ps of logic cut into {}; each dark bar is a register",
                BLOCKS * BLOCK_PS,
                count(self.stages as usize, "stage", "stages")
            ),
        );
        let (block, bar) = (21.0, 3.0);
        let width = f64::from(BLOCKS) * block + f64::from(self.stages) * bar;
        let mut x = (400.0 - width) / 2.0;
        let slowest = self.slowest();
        let even = BLOCKS.is_multiple_of(self.stages);
        for (stage, size) in self.sizes().into_iter().enumerate() {
            let start = x;
            for _ in 0..size {
                svg.rect(
                    (x, 26.0, block, 36.0),
                    2.0,
                    if stage % 2 == 0 { "lf-c1" } else { "lf-c2" },
                );
                x += block;
            }
            svg.rect((x, 22.0, bar, 44.0), 1.0, "lf-on");
            if self.stages <= 8 {
                let ps = size * BLOCK_PS;
                svg.text(
                    ((start + x) / 2.0, 82.0),
                    if ps == slowest && !even {
                        "lf-mid lf-small lf-bold"
                    } else {
                        "lf-mid lf-small lf-muted"
                    },
                    &ps.to_string(),
                );
            }
            x += bar;
        }
        let period = self.period();
        let rows = [
            (
                "clock period: slowest + register",
                format!("{slowest} + {} = {period} ps", self.register),
            ),
            (
                "latency of one instruction",
                format!(
                    "{} × {period} = {} ps",
                    self.stages,
                    grouped(u128::from(self.latency()))
                ),
            ),
            (
                "throughput, one per cycle",
                format!("{:.2} billion/s", 1000.0 / f64::from(period)),
            ),
            (
                "speed-up over one stage",
                format!("{} ÷ {period} = {:.2}", self.whole(), self.speed_up()),
            ),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 114.0 + 28.0 * i as f64;
            svg.line((8.0, y - 19.0), (392.0, y - 19.0), "lf-rule");
            svg.text((8.0, y), "lf-small lf-muted", label);
            svg.text((392.0, y), "lf-end lf-small lf-bold lf-mono", value);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "stages",
                "Stages",
                (1.0, f64::from(BLOCKS), 1.0),
                f64::from(self.stages),
                self.stages.to_string(),
            ),
            slider(
                "register",
                "Register delay",
                (0.0, 50.0, 5.0),
                f64::from(self.register),
                format!("{} ps", self.register),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(stages) = action.set("stages") {
            self.stages = whole(stages, 1, BLOCKS);
        }
        if let Some(register) = action.set("register") {
            self.register = whole(register, 0, 50);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} ps of logic in {} with {} ps registers: the slowest stage takes {} ps, so the clock period is {} ps. One instruction takes {} ps from start to end, and one finishes every {} ps: {:.2} times as fast as with one stage.",
            BLOCKS * BLOCK_PS,
            count(self.stages as usize, "stage", "stages"),
            self.register,
            self.slowest(),
            self.period(),
            grouped(u128::from(self.latency())),
            self.period(),
            self.speed_up()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "stages" => want.parse() == Ok(self.stages),
            "register" => want.parse() == Ok(self.register),
            "period" => want.parse() == Ok(self.period()),
            _ => false,
        })
    }
}

/// A slider's value as a whole number from `min` to `max`.
fn whole(value: f64, min: u32, max: u32) -> u32 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rounded = value.round().clamp(f64::from(min), f64::from(max)) as u32;
    rounded
}

// The predictors.

/// The 2-bit counter's states: bits, strength, and which way it leans.
const COUNTER: [(&str, &str, &str); 4] = [
    ("00", "strongly", "not taken"),
    ("01", "weakly", "not taken"),
    ("10", "weakly", "taken"),
    ("11", "strongly", "taken"),
];

/// A 2-bit counter after one more outcome: up when taken, down when not,
/// staying at the ends.
fn counted(state: u8, taken: bool) -> u8 {
    if taken {
        (state + 1).min(3)
    } else {
        state.saturating_sub(1)
    }
}

/// Whether a 2-bit counter in `state` predicts taken.
fn leans_taken(state: u8) -> bool {
    state >= 2
}

const PATTERN_NAMES: [&str; 4] = ["Your own", "Loop of 5", "Alternating", "Always taken"];

/// The outcomes a pattern plays.
fn pattern(which: usize) -> Vec<bool> {
    match which {
        // Taken four times and not taken at the exit, three times over.
        1 => (0..15).map(|i| i % 5 != 4).collect(),
        2 => (0..12).map(|i| i % 2 == 0).collect(),
        3 => vec![true; 12],
        _ => Vec::new(),
    }
}

/// `right` out of `seen`, as a whole percentage.
fn percent(right: usize, seen: usize) -> usize {
    (right * 100 + seen / 2).checked_div(seen).unwrap_or(0)
}

/// One branch gone by: what it did, and what each predictor had said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seen {
    taken: bool,
    two: bool,
    one: bool,
}

/// One branch's 2-bit saturating counter, fed outcomes one at a time, with
/// a 1-bit predictor seeing the same branch.
#[derive(Clone, Debug)]
pub struct Predictor {
    /// The counter's state before any outcome.
    start: u8,
    state: u8,
    /// The 1-bit predictor: which way the branch last went.
    last: bool,
    history: Vec<Seen>,
    /// The pattern picked (0 is the owner's own outcomes).
    pattern: usize,
    /// Outcomes of the pattern still to play.
    queue: VecDeque<bool>,
    compare: bool,
}

/// Branches drawn: the latest of the history.
const SHOWN: usize = 15;

impl Predictor {
    pub fn new(spec: &FigureSpec) -> Self {
        let start = u8::try_from(spec.whole("start", 2).clamp(0, 3)).unwrap_or(2);
        Self {
            start,
            state: start,
            last: leans_taken(start),
            history: Vec::new(),
            pattern: 0,
            queue: VecDeque::new(),
            compare: spec.flag("compare"),
        }
    }

    fn reset(&mut self) {
        self.state = self.start;
        self.last = leans_taken(self.start);
        self.history.clear();
        self.queue.clear();
    }

    fn feed(&mut self, taken: bool) {
        self.history.push(Seen {
            taken,
            two: leans_taken(self.state),
            one: self.last,
        });
        self.state = counted(self.state, taken);
        self.last = taken;
    }

    fn right_two(&self) -> usize {
        self.history.iter().filter(|s| s.two == s.taken).count()
    }

    fn right_one(&self) -> usize {
        self.history.iter().filter(|s| s.one == s.taken).count()
    }
}

/// "taken" or "not taken".
fn way(taken: bool) -> &'static str {
    if taken { "taken" } else { "not taken" }
}

impl Figure for Predictor {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "taken moves it right, not taken left; it stops at the ends",
        );
        for (i, (bits, strength, leaning)) in COUNTER.iter().enumerate() {
            let x = 4.0 + 104.0 * i as f64;
            let here = usize::from(self.state) == i;
            let ink = if here { " lf-on-ink" } else { "" };
            svg.rect(
                (x, 22.0, 80.0, 60.0),
                8.0,
                if here { "lf-box lf-on" } else { "lf-box" },
            );
            svg.text((x + 40.0, 45.0), &format!("lf-mid lf-digit{ink}"), bits);
            svg.text((x + 40.0, 61.0), &format!("lf-mid lf-small{ink}"), strength);
            svg.text((x + 40.0, 74.0), &format!("lf-mid lf-small{ink}"), leaning);
            if i < 3 {
                svg.arrow((x + 82.0, 42.0), (x + 102.0, 42.0), "lf-line");
                svg.arrow((x + 102.0, 62.0), (x + 82.0, 62.0), "lf-line");
            }
        }
        let predicts = leans_taken(self.state);
        for (x1, x2, taken) in [(4.0, 188.0, false), (212.0, 396.0, true)] {
            svg.path(&format!("M{x1} 87 v6 H{x2} v-6"), "lf-none lf-line");
            svg.text(
                ((x1 + x2) / 2.0, 108.0),
                if taken == predicts {
                    "lf-mid lf-small lf-bold"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                &format!("predicts {}", way(taken)),
            );
            if self.compare {
                let here = taken == self.last;
                svg.rect(
                    (x1, 118.0, x2 - x1, 26.0),
                    6.0,
                    if here { "lf-box lf-on" } else { "lf-box" },
                );
                svg.text(
                    ((x1 + x2) / 2.0, 135.0),
                    if here {
                        "lf-mid lf-small lf-on-ink"
                    } else {
                        "lf-mid lf-small"
                    },
                    &format!("1-bit: last was {}", way(taken)),
                );
            }
        }
        // The latest branches: what each did, and who had it right.
        let from = self.history.len().saturating_sub(SHOWN);
        let shown = &self.history[from..];
        let mut rows = vec![("branch", 158.0), ("2-bit", 184.0)];
        if self.compare {
            rows.push(("1-bit", 210.0));
        }
        for (label, y) in &rows {
            svg.text((4.0, y + 15.0), "lf-small lf-muted", label);
        }
        if shown.is_empty() {
            svg.text(
                (222.0, 199.0),
                "lf-mid lf-small lf-muted",
                "no branches yet",
            );
        }
        for (k, seen) in shown.iter().enumerate() {
            let x = 50.0 + 23.0 * k as f64;
            svg.rect(
                (x + 1.0, 158.0, 21.0, 22.0),
                4.0,
                if seen.taken { "lf-on" } else { "lf-box" },
            );
            svg.text(
                (x + 11.5, 173.0),
                if seen.taken {
                    "lf-mid lf-small lf-on-ink"
                } else {
                    "lf-mid lf-small"
                },
                if seen.taken { "T" } else { "N" },
            );
            let mut marks = vec![(seen.two, 184.0)];
            if self.compare {
                marks.push((seen.one, 210.0));
            }
            for (said, y) in marks {
                let right = said == seen.taken;
                svg.rect(
                    (x + 1.0, y, 21.0, 22.0),
                    4.0,
                    if right { "lf-fill-good" } else { "lf-fill-bad" },
                );
                svg.text(
                    (x + 11.5, y + 15.0),
                    "lf-mid lf-small",
                    if right { "✓" } else { "✗" },
                );
            }
        }
        svg.text(
            (200.0, 250.0),
            "lf-mid lf-small lf-muted",
            "T taken · N not taken · ✓ predicted right · ✗ predicted wrong",
        );
        let seen = self.history.len();
        let mut score = format!(
            "2-bit right on {} of {seen} ({}%)",
            self.right_two(),
            percent(self.right_two(), seen)
        );
        if self.compare {
            score.push_str(&format!(
                " · 1-bit on {} of {seen} ({}%)",
                self.right_one(),
                percent(self.right_one(), seen)
            ));
        }
        svg.text((200.0, 269.0), "lf-mid", &score);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("taken", "Taken", true),
            button("not", "Not taken", true),
            pick("pattern", "Play", &PATTERN_NAMES, self.pattern),
            toggle("compare", "Compare a 1-bit predictor", self.compare),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action {
            Action::Press(id) if id == "taken" || id == "not" => {
                // His own outcome: whatever was playing stops here.
                self.queue.clear();
                self.pattern = 0;
                self.feed(id == "taken");
            }
            Action::Press(id) if id == "compare" => self.compare = !self.compare,
            Action::Pick(id, which) if id == "pattern" => {
                self.reset();
                self.pattern = (*which).min(PATTERN_NAMES.len() - 1);
                self.queue = pattern(self.pattern).into();
            }
            Action::Tick => {
                if let Some(taken) = self.queue.pop_front() {
                    self.feed(taken);
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (bits, strength, leaning) = COUNTER[usize::from(self.state)];
        let mut out = format!(
            "The 2-bit counter is at {bits}, {strength} {leaning}, and predicts {}.",
            way(leans_taken(self.state))
        );
        let seen = self.history.len();
        if let Some(latest) = self.history.last() {
            out.push_str(&format!(
                " The last branch was {}; it had predicted {}. It has been right on {} of {seen} ({}%)",
                way(latest.taken),
                way(latest.two),
                self.right_two(),
                percent(self.right_two(), seen)
            ));
            if self.compare {
                out.push_str(&format!(
                    ", and the 1-bit predictor on {} of {seen} ({}%)",
                    self.right_one(),
                    percent(self.right_one(), seen)
                ));
            }
            out.push('.');
        } else if self.compare {
            out.push_str(&format!(
                " The 1-bit predictor predicts {}.",
                way(self.last)
            ));
        }
        if !self.queue.is_empty() {
            out.push_str(&format!(
                " Playing: {} to come.",
                count(self.queue.len(), "branch", "branches")
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" => want.parse() == Ok(self.state),
            "predicts" => (want == "taken") == leans_taken(self.state),
            "seen" => want.parse() == Ok(self.history.len()),
            "right" => want.parse() == Ok(self.right_two()),
            "right1" => want.parse() == Ok(self.right_one()),
            "pattern" => want.parse() == Ok(self.pattern),
            "compare" => (want == "1") == self.compare,
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (!self.queue.is_empty()).then_some(450)
    }
}

// What mispredictions cost.

/// Cycles per instruction when every instruction takes one cycle and a
/// mispredicted branch adds `penalty`: `branches` is the fraction of
/// instructions that are branches, `missed` the fraction of those guessed
/// wrong.
pub fn cpi(branches: f64, missed: f64, penalty: f64) -> f64 {
    1.0 + branches * missed * penalty
}

/// The cost of mispredicted branches: three factors multiplied.
#[derive(Clone, Debug)]
pub struct Cost {
    /// Branches, as a percentage of instructions.
    branches: u32,
    /// Mispredictions, as a percentage of branches.
    missed: u32,
    /// Cycles lost to each.
    penalty: u32,
}

impl Cost {
    pub fn new(spec: &FigureSpec) -> Self {
        let start = |name: &str, default: i64, max: i64| {
            u32::try_from(spec.whole(name, default).clamp(0, max)).unwrap_or(0)
        };
        Self {
            branches: start("branches", 20, 30),
            missed: start("miss", 5, 50),
            penalty: start("penalty", 15, 25),
        }
    }

    /// Cycles lost in every 10 000 instructions: a whole number, so the
    /// counts drawn carry no float noise.
    fn lost(&self) -> u32 {
        self.branches * self.missed * self.penalty
    }

    pub fn cpi(&self) -> f64 {
        cpi(
            f64::from(self.branches) / 100.0,
            f64::from(self.missed) / 100.0,
            f64::from(self.penalty),
        )
    }

    /// The sum as written out.
    fn sum(&self) -> String {
        format!(
            "CPI = 1 + {:.2} × {:.2} × {} = {}",
            f64::from(self.branches) / 100.0,
            f64::from(self.missed) / 100.0,
            self.penalty,
            plain(self.cpi())
        )
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 212)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!("of every {} instructions", grouped(1000)),
        );
        let wrong = f64::from(self.branches * self.missed) / 10.0;
        let boxes = [
            (
                grouped(u128::from(self.branches * 10)),
                "are branches",
                "lf-c1",
            ),
            (plain(wrong), "are mispredicted", "lf-c2"),
            (
                plain(f64::from(self.lost()) / 10.0),
                "cycles are lost",
                "lf-fill-bad",
            ),
        ];
        for (i, (figure, label, class)) in boxes.iter().enumerate() {
            let x = 4.0 + 140.0 * i as f64;
            svg.rect((x, 22.0, 112.0, 48.0), 8.0, class);
            svg.text((x + 56.0, 44.0), "lf-mid lf-big", figure);
            svg.text((x + 56.0, 62.0), "lf-mid lf-small", label);
            if i < 2 {
                svg.arrow((x + 118.0, 46.0), (x + 138.0, 46.0), "lf-line");
            }
        }
        // The bar: one cycle each, and what the wrong guesses add.
        let (left, unit) = (20.0, 72.0);
        let extra = (self.cpi() - 1.0) * unit;
        svg.rect((left, 88.0, unit, 26.0), 3.0, "lf-c1");
        svg.text((left + unit / 2.0, 105.0), "lf-mid lf-small", "1 cycle");
        if extra > 0.0 {
            svg.rect((left + unit, 88.0, extra, 26.0), 3.0, "lf-fill-bad");
            let added = format!("+ {}", plain(self.cpi() - 1.0));
            if extra >= 52.0 {
                svg.text(
                    (left + unit + extra / 2.0, 105.0),
                    "lf-mid lf-small",
                    &added,
                );
            } else {
                svg.text((left + unit + extra + 5.0, 105.0), "lf-small", &added);
            }
        }
        svg.line((left, 118.0), (left + 5.0 * unit, 118.0), "lf-line lf-thin");
        for tick in 0..=5 {
            let x = left + f64::from(tick) * unit;
            svg.line((x, 118.0), (x, 123.0), "lf-line lf-thin");
            svg.text((x, 135.0), "lf-mid lf-small lf-muted", &tick.to_string());
        }
        svg.text(
            (200.0, 152.0),
            "lf-mid lf-small lf-muted",
            "cycles per instruction",
        );
        svg.text((200.0, 180.0), "lf-mid lf-big", &self.sum());
        svg.text(
            (200.0, 202.0),
            "lf-mid lf-muted",
            &format!(
                "{} times as long as with every guess right",
                plain(self.cpi())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "branches",
                "Branches",
                (0.0, 30.0, 1.0),
                f64::from(self.branches),
                format!("{}% of instructions", self.branches),
            ),
            slider(
                "miss",
                "Mispredicted",
                (0.0, 50.0, 1.0),
                f64::from(self.missed),
                format!("{}% of branches", self.missed),
            ),
            slider(
                "penalty",
                "Penalty",
                (0.0, 25.0, 1.0),
                f64::from(self.penalty),
                count(self.penalty as usize, "cycle", "cycles"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(branches) = action.set("branches") {
            self.branches = whole(branches, 0, 30);
        }
        if let Some(missed) = action.set("miss") {
            self.missed = whole(missed, 0, 50);
        }
        if let Some(penalty) = action.set("penalty") {
            self.penalty = whole(penalty, 0, 25);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {}% of instructions branches, {}% of those mispredicted and {} lost each time, {}: the program takes {}% longer than with every guess right.",
            self.branches,
            self.missed,
            count(self.penalty as usize, "cycle", "cycles"),
            self.sum(),
            plain(f64::from(self.lost()) / 100.0)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "branches" => want.parse() == Ok(self.branches),
            "miss" => want.parse() == Ok(self.missed),
            "penalty" => want.parse() == Ok(self.penalty),
            "cpi" => want
                .parse::<f64>()
                .is_ok_and(|cpi| (cpi - self.cpi()).abs() < 0.000_05),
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

    /// How many of `outcomes` a 2-bit counter starting in `state` gets
    /// right.
    fn right_two_bit(mut state: u8, outcomes: &[bool]) -> usize {
        let mut right = 0;
        for taken in outcomes {
            right += usize::from(leans_taken(state) == *taken);
            state = counted(state, *taken);
        }
        right
    }

    /// How many of `outcomes` a 1-bit predictor gets right, when the
    /// branch last went `last`.
    fn right_one_bit(mut last: bool, outcomes: &[bool]) -> usize {
        let mut right = 0;
        for taken in outcomes {
            right += usize::from(last == *taken);
            last = *taken;
        }
        right
    }

    /// What a run came to: cycles, stalls, instructions flushed, finished.
    fn totals(program: &[Ins], forwarding: bool, decide: usize) -> (usize, usize, usize, usize) {
        let plan = schedule(program, forwarding, decide);
        let flushed = plan.rows.iter().filter(|r| r.flushed).count();
        let finished = plan.rows.iter().filter(|r| r.done.is_some()).count();
        assert_eq!(
            plan.cycles,
            finished + 4 + plan.stalls + flushed,
            "every cycle is an instruction, the fill, a stall or a flush"
        );
        (plan.cycles, plan.stalls, flushed, finished)
    }

    #[test]
    fn n_instructions_without_hazards_take_n_plus_four_cycles() {
        for n in 1..=12 {
            let program: Vec<Ins> = (1..=n).map(|r| Ins::addi(r, 0, 1)).collect();
            for forwarding in [false, true] {
                assert_eq!(totals(&program, forwarding, DECIDE), (n + 4, 0, 0, n));
            }
        }
        assert_eq!(totals(PROGRAMS[0], false, DECIDE), (8, 0, 0, 4));
        assert_eq!(totals(PROGRAMS[0], true, DECIDE), (8, 0, 0, 4));
    }

    #[test]
    fn forwarding_removes_all_but_the_load_use_stall() {
        // Add then use: two bubbles without forwarding, none with.
        assert_eq!(totals(PROGRAMS[1], false, DECIDE), (9, 2, 0, 3));
        assert_eq!(totals(PROGRAMS[1], true, DECIDE), (7, 0, 0, 3));
        // Load then use: two without, and one that forwarding cannot remove.
        assert_eq!(totals(PROGRAMS[2], false, DECIDE), (9, 2, 0, 3));
        assert_eq!(totals(PROGRAMS[2], true, DECIDE), (8, 1, 0, 3));
        // A result two instructions back costs one bubble without
        // forwarding, and one three back costs none.
        let two_back = [Ins::addi(1, 0, 5), Ins::addi(9, 0, 0), Ins::add(2, 1, 1)];
        assert_eq!(totals(&two_back, false, DECIDE), (8, 1, 0, 3));
        assert_eq!(totals(&two_back, true, DECIDE), (7, 0, 0, 3));
        let three_back = [
            Ins::addi(1, 0, 5),
            Ins::addi(8, 0, 0),
            Ins::addi(9, 0, 0),
            Ins::add(2, 1, 1),
        ];
        assert_eq!(totals(&three_back, false, DECIDE), (8, 0, 0, 4));
        // A load's value two back is forwarded without a bubble.
        let load_two_back = [Ins::lw(1, 0, 10), Ins::addi(9, 0, 0), Ins::add(2, 1, 1)];
        assert_eq!(totals(&load_two_back, true, DECIDE), (7, 0, 0, 3));
    }

    #[test]
    fn a_taken_branch_flushes_what_was_fetched_behind_it() {
        for forwarding in [false, true] {
            assert_eq!(totals(PROGRAMS[3], forwarding, DECIDE), (9, 0, 2, 3));
        }
        // Decided a stage later, one more instruction has come in.
        assert_eq!(totals(PROGRAMS[3], true, 3), (10, 0, 3, 3));
        // A branch that is not taken costs nothing.
        let falls_through = [Ins::addi(1, 0, 1), Ins::beq(1, 0, 3), Ins::addi(2, 0, 2)];
        assert_eq!(totals(&falls_through, true, DECIDE), (7, 0, 0, 3));
    }

    #[test]
    fn the_model_runs_the_program() {
        let add = schedule(PROGRAMS[1], false, DECIDE);
        assert_eq!(add.regs[1..=4], [5, 10, 3, 0]);
        for forwarding in [false, true] {
            let load = schedule(PROGRAMS[2], forwarding, DECIDE);
            assert_eq!(load.regs[1..=4], [7, 14, 3, 0]);
        }
        // The flushed instructions left no trace, wherever it is decided.
        for decide in [2, 3] {
            let branch = schedule(PROGRAMS[3], true, decide);
            assert_eq!(branch.regs[1..=4], [1, 0, 0, 4], "decided in {decide}");
        }
        // With forwarding the value travels by wire: from the addi's
        // execute, and from the lw's memory stage.
        let add = schedule(PROGRAMS[1], true, DECIDE);
        assert_eq!(
            add.forwards,
            [Forward {
                from: 0,
                to: 1,
                cycle: 3
            }]
        );
        let load = schedule(PROGRAMS[2], true, DECIDE);
        assert_eq!(
            load.forwards,
            [Forward {
                from: 0,
                to: 1,
                cycle: 4
            }]
        );
        assert_eq!(load.rows[0].cells[3], Cell::Stage(3));
        assert_eq!(
            load.rows[1].cells,
            [
                Cell::Stage(0),
                Cell::Stage(1),
                Cell::Wait(1),
                Cell::Stage(2),
                Cell::Stage(3),
                Cell::Stage(4)
            ]
        );
    }

    #[test]
    fn the_grid_steps_and_counts() {
        let mut d = Diagram::new(&fig("pipe-diagram").set("program", 2));
        assert!(d.reached("program=2&forward=0&cycle=0&cycles=9&stalls=2"));
        assert!(!d.draw().contains(">IF<"));
        for _ in 0..5 {
            d.act(&press("step"));
        }
        assert!(d.reached("cycle=5&finished=1&done=0"), "{}", d.readout());
        assert_eq!(d.stalled_by(5), 2);
        let drawn = d.draw();
        assert!(drawn.contains(">wait<") && drawn.contains(">WB<"));
        assert!(drawn.contains("lw x1, 0(x10)"));
        d.act(&press("run"));
        assert!(d.reached("done=1&finished=3"));
        assert!(d.readout().contains("9 cycles ÷ 3 instructions = CPI 3"));
        // Forwarding on a finished run shows the new run, finished.
        d.act(&press("forward"));
        assert!(d.reached("cycles=8&done=1&stalls=1&forward=1"));
        assert!(d.draw().contains("lf-accent-line"));
        assert!(d.readout().contains("forwarded"));
        // At the end the step button starts again.
        d.act(&press("step"));
        assert!(d.reached("cycle=0"));
        d.act(&choose("program", 3));
        d.act(&press("run"));
        assert!(d.reached("program=3&cycles=9&flushed=2&finished=3"));
        let drawn = d.draw();
        assert!(drawn.contains(">flush<") && drawn.contains("L: addi x4, x0, 4"));
        assert!(drawn.contains("beq x5, x0, L"));
        assert!(d.readout().contains("2 instructions flushed"));
        let started = Diagram::new(&fig("pipe-diagram").set("run", 1));
        assert!(started.reached("done=1&cycles=8"));
    }

    #[test]
    fn every_program_fits_the_grid() {
        for program in PROGRAMS {
            for forwarding in [false, true] {
                let plan = schedule(program, forwarding, DECIDE);
                assert!(plan.cycles <= GRID_COLUMNS && plan.rows.len() <= GRID_ROWS);
                for row in &plan.rows {
                    assert!(program[row.ins].text().len() <= 14);
                }
            }
        }
    }

    #[test]
    fn the_clock_follows_the_slowest_stage() {
        let clock = |stages: i64, register: i64| {
            Clock::new(
                &fig("pipe-clock")
                    .set("stages", stages)
                    .set("register", register),
            )
        };
        // Five stages: one of 200 ps and four of 150 ps.
        let five = clock(5, 20);
        assert_eq!(five.sizes(), [4, 3, 3, 3, 3]);
        assert_eq!((five.period(), five.latency()), (220, 1100));
        assert!((five.speed_up() - 820.0 / 220.0).abs() < 1e-12);
        assert!(five.reached("stages=5&register=20&period=220"));
        // The lesson's own five stages come to the same period.
        let stages = [200, 100, 200, 200, 100];
        let slowest = stages.iter().copied().max().unwrap_or(0);
        assert_eq!(slowest + 20, 220);
        assert_eq!(stages.iter().sum::<u32>(), 800);
        assert_eq!(format!("{:.1}", 820.0 / 220.0), "3.7");
        // One stage is the unpipelined processor.
        assert_eq!(clock(1, 20).period(), 820);
        assert!((clock(1, 20).speed_up() - 1.0).abs() < 1e-12);
        // Eight is the first cut more than five times as fast.
        let first = (1..=16).find(|n| clock(*n, 20).speed_up() > 5.0);
        assert_eq!(first, Some(8));
        assert_eq!(format!("{:.1}", clock(6, 20).speed_up()), "4.8");
        assert_eq!(format!("{:.1}", clock(7, 20).speed_up()), "4.8");
        assert_eq!(format!("{:.1}", clock(8, 20).speed_up()), "6.8");
        assert_eq!(format!("{:.1}", clock(16, 20).speed_up()), "11.7");
        assert_eq!((clock(8, 20).period(), clock(8, 20).latency()), (120, 960));
        // With free registers and an even cut the speed-up is ideal.
        assert!((clock(16, 0).speed_up() - 16.0).abs() < 1e-12);
        let mut c = clock(5, 20);
        c.act(&set("stages", 8.0));
        assert!(c.reached("stages=8&register=20&period=120"));
        assert!(c.draw().contains("820 ÷ 120 = 6.83"));
        assert!(c.readout().contains("960 ps"));
        c.act(&set("register", 50.0));
        assert!(c.reached("period=150"));
    }

    #[test]
    fn a_two_bit_counter_misses_a_loop_once_and_one_bit_twice() {
        // The figure's own loop: five iterations, three times.
        let outcomes = pattern(1);
        assert_eq!(outcomes.len(), 15);
        assert_eq!(right_two_bit(2, &outcomes), 12);
        assert_eq!(right_one_bit(true, &outcomes), 10);
        assert_eq!(right_two_bit(1, &outcomes), 11);
        assert_eq!(right_one_bit(false, &outcomes), 9);
        // Warmed up, per run of a loop of n: one miss, and two.
        for n in [5_usize, 10] {
            let runs = 50;
            let many: Vec<bool> = (0..n * (runs + 1)).map(|i| i % n != n - 1).collect();
            let (warm, rest) = many.split_at(n);
            let state = warm.iter().fold(0, |s, taken| counted(s, *taken));
            assert_eq!(right_two_bit(state, rest), (n - 1) * runs);
            assert_eq!(right_one_bit(false, rest), (n - 2) * runs);
        }
        assert_eq!((percent(9, 10), percent(8, 10)), (90, 80));
        // Alternating defeats both; always taken suits both.
        let alternating = pattern(2);
        assert_eq!(right_two_bit(2, &alternating), 6);
        assert_eq!(right_one_bit(true, &alternating), 1);
        assert_eq!(right_two_bit(2, &pattern(3)), 12);
        assert_eq!(right_one_bit(true, &pattern(3)), 12);
    }

    #[test]
    fn the_counter_saturates_and_needs_two_surprises() {
        assert_eq!(counted(3, true), 3);
        assert_eq!(counted(0, false), 0);
        assert_eq!(counted(3, false), 2);
        assert!(leans_taken(2) && !leans_taken(1));
        let mut p = Predictor::new(&fig("pipe-predictor").set("start", 3));
        assert!(p.reached("state=3&predicts=taken&seen=0"));
        p.act(&press("not"));
        assert!(p.reached("state=2&predicts=taken"));
        p.act(&press("not"));
        assert!(p.reached("state=1&predicts=not&seen=2&right=0"));
        assert!(p.readout().contains("weakly not taken"));
        let mut up = Predictor::new(&fig("pipe-predictor").set("start", 1));
        up.act(&press("taken"));
        up.act(&press("taken"));
        up.act(&press("taken"));
        assert!(up.reached("state=3&right=2"));
    }

    #[test]
    fn a_pattern_plays_by_itself_and_stops() {
        let mut p = Predictor::new(&fig("pipe-predictor").set("compare", 1));
        assert!(p.ticking().is_none());
        assert!(p.draw().contains("no branches yet"));
        p.act(&Action::Tick);
        assert!(p.reached("seen=0"));
        p.act(&choose("pattern", 1));
        assert!(p.ticking().is_some());
        let mut ticks = 0;
        while p.ticking().is_some() {
            p.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 15);
        }
        assert!(p.reached("pattern=1&seen=15&right=12&right1=10&compare=1"));
        let drawn = p.draw();
        assert!(drawn.contains("2-bit right on 12 of 15 (80%)"));
        assert!(drawn.contains("1-bit on 10 of 15 (67%)"));
        assert!(drawn.contains("✗") && drawn.contains("1-bit: last was not taken"));
        // His own outcome takes over from a pattern.
        p.act(&choose("pattern", 2));
        p.act(&Action::Tick);
        p.act(&press("taken"));
        assert!(p.ticking().is_none());
        assert!(p.reached("pattern=0&seen=2"));
        // Picking a pattern starts from the beginning.
        p.act(&choose("pattern", 3));
        assert!(p.reached("seen=0&state=2"));
        p.act(&press("compare"));
        assert!(!p.draw().contains("1-bit"));
    }

    #[test]
    fn the_cost_is_the_three_factors_multiplied() {
        assert!((cpi(0.20, 0.05, 15.0) - 1.15).abs() < 1e-12);
        assert!((cpi(0.25, 0.04, 20.0) - 1.2).abs() < 1e-12);
        assert!((cpi(0.25, 0.01, 20.0) - 1.05).abs() < 1e-12);
        assert!((cpi(0.20, 0.50, 16.0) - 2.6).abs() < 1e-12);
        assert!((cpi(0.20, 0.0, 16.0) - 1.0).abs() < 1e-12);
        let mut c = Cost::new(&fig("pipe-cpi"));
        assert!(c.reached("branches=20&miss=5&penalty=15&cpi=1.15"));
        assert!((c.cpi() - cpi(0.20, 0.05, 15.0)).abs() < 1e-12);
        assert!(c.readout().contains("CPI = 1 + 0.20 × 0.05 × 15 = 1.15"));
        assert!(c.readout().contains("15% longer"));
        let drawn = c.draw();
        assert!(drawn.contains(">200<") && drawn.contains(">10<") && drawn.contains(">150<"));
        for (id, value) in [("branches", 25.0), ("miss", 4.0), ("penalty", 20.0)] {
            c.act(&set(id, value));
        }
        assert!(c.reached("cpi=1.2"), "{}", c.readout());
        for (id, value) in [("branches", 20.0), ("miss", 50.0), ("penalty", 16.0)] {
            c.act(&set(id, value));
        }
        assert!(c.reached("cpi=2.6"), "{}", c.readout());
        c.act(&set("miss", 0.0));
        assert!(c.reached("cpi=1") && !c.draw().is_empty());
    }

    /// The moves that answer each goal of the lesson.
    fn moves(key: &str) -> Vec<Action> {
        match key {
            "fill" => vec![press("step"); 8],
            "deeper" => vec![set("stages", 8.0)],
            "forward" => vec![press("forward"), press("run")],
            "flip" => vec![press("not"), press("not")],
            other => panic!("no moves for the goal {other}"),
        }
    }

    #[test]
    fn every_goal_is_reached_by_its_moves() {
        let lesson = pipeline();
        let mut goals = 0;
        for q in lesson.questions() {
            let Answer::Goal { goal } = &q.answer else {
                continue;
            };
            goals += 1;
            let key = q.id.rsplit('.').next().unwrap_or_default();
            let spec = q.figure.as_ref().expect("a goal has a figure");
            let mut f = figure(spec).expect("the figure is one of this file's");
            assert!(!f.reached(goal), "{key} holds before a move");
            let moves = moves(key);
            for (at, action) in moves.iter().enumerate() {
                assert!(!f.reached(goal), "{key} holds after {at} moves");
                f.act(action);
            }
            assert!(f.reached(goal), "{key}: {}", f.readout());
        }
        assert_eq!(goals, 4);
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = pipeline();
        assert_eq!(lesson.id, "bits.pipeline");
        assert!((16..=24).contains(&lesson.steps.len()));
        assert!((7..=10).contains(&lesson.questions().count()));
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let mut texts = 0;
        let mut ids = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three text steps in a row");
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("pipe-"));
                ids.insert(spec.id.clone());
                let f = figure(spec).expect("a figure of this file");
                let (w, h) = f.size();
                assert!(w <= 400 && h <= 340);
                assert!(f.controls().len() <= 4);
                assert!(f.readout().ends_with('.'));
            }
        }
        assert_eq!(ids.len(), 4);
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
        assert!(figure(&fig("float-bits")).is_none());
    }
}
