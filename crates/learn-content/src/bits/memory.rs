//! Lesson 7: circuits that remember, from a latch to RAM.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, grouped, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![memory()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "mem-latch" => Box::new(SrLatch::new(spec)),
        "mem-flipflop" => Box::new(FlipFlop::new(spec)),
        "mem-ram" => Box::new(Ram::new(spec)),
        "mem-cost" => Box::new(Cost::new(spec)),
        _ => return None,
    })
}

fn memory() -> Lesson {
    Lesson::new("bits", "memory", "Circuits that remember", 14)
        .summary("Build one bit of memory from two gates, say when a clocked circuit changes and how fast its clock can run, and size a memory in address bits and transistors.")
        .text(
            "Every circuit so far only **computes**: its outputs depend on its inputs right now. Change an input and, a few gate delays later, the output follows. Take the input away and the answer is gone. An adder cannot tell you what it added a moment ago.

A processor has to **remember**: the result of the last instruction, the value of a variable, where it is in the program. That takes no new part. You feed a gate's output back into an input, so that what the circuit did before becomes part of what it sees now.

The smallest circuit of this kind is the **SR latch**: two NOR gates, each taking the other's output as one of its inputs. Recall that NOR gives 1 only when both its inputs are 0.",
        )
        .figure(
            fig("mem-latch"),
            "Press S (set), then press it again to release it. Do the same with R (reset). Watch what Q does after you let go.",
        )
        .goal(
            "set",
            "Make the latch hold Q = 1 with both S and R back at 0.",
            fig("mem-latch"),
            "q=1&s=0&r=0",
            "Pressing S puts a 1 on the lower gate, so its output Q′ drops to 0. The upper gate now sees R = 0 and Q′ = 0, so Q rises to 1. That 1 runs back into the lower gate and keeps Q′ at 0 by itself. When you release S, nothing changes: the loop holds the bit.",
        )
        .hint("Press S, then press S again to release it.")
        .text(
            "The latch has four cases:

```
S R   Q
0 0   stays as it was   (hold)
1 0   1                 (set)
0 1   0                 (reset)
1 1   forbidden
```

With S and R both 0, each gate simply inverts the other's output. Two inverters in a ring are stable in **two** ways: Q = 1 with Q′ = 0, or Q = 0 with Q′ = 1. Which one you find depends on what happened last. That is one bit of memory.

The second output, Q′ (\"Q prime\"; datasheets also draw it as Q with a bar on top), is meant to be the opposite of Q.",
        )
        .choice(
            "forbidden",
            "You hold S and R at 1 together. What do the two outputs show?",
            &[
                "Q = 1 and Q′ = 0",
                "Q = 0 and Q′ = 1",
                "Both are 0",
                "Both are 1",
            ],
            2,
            "A NOR gate with any input at 1 gives 0, so both gates give 0, and Q′ is no longer the opposite of Q. Worse comes when you let go. Release S first and the latch ends reset; release R first and it ends set. Release both in the same instant and the two gates race: the winner depends on tiny differences between them, and no design can count on it. So a circuit must never set and reset a latch at once. Try *Release both at once* on the figure.",
        )
        .with(fig("mem-latch").set("q", 1))
        .text(
            "A latch reacts the moment an input moves. In a large circuit that is a problem: signals arrive at different times, and a latch would catch whatever passes, including values that are only half computed.

So a processor has a **clock**: one wire that switches between 0 and 1 at a steady rate, like a metronome. The moment it goes from 0 to 1 is a **rising edge**, and the time from one rising edge to the next is the **clock period**. A 4 GHz clock has a period of 0.25 ns.

A **D flip-flop** is the memory cell made to follow it. It has a data input D, a clock input and an output Q, and one rule: *at each rising edge, Q takes the value D has at that moment; at all other times Q does not change.* Inside are two latches in a row. The first follows D while the clock is low. The second passes the first one's value on while the clock is high. There is never an open path from D to Q, only a hand-over at the edge.",
        )
        .choice(
            "edge",
            "The clock is high and Q is 0. While the clock stays high, D changes from 0 to 1. What does Q do?",
            &[
                "It becomes 1 at once",
                "It becomes 1 when the clock falls",
                "It stays 0 until the next rising edge",
                "It stays 0 from now on",
            ],
            2,
            "The rising edge has already passed, and Q changes on a rising edge only. The new D has to wait: the clock must fall and rise again before Q becomes 1. A bare latch would have let the change straight through. A flip-flop gives every signal exactly one moment in each period at which it counts. Check it on the next figure.",
        )
        .figure(
            fig("mem-flipflop"),
            "Change D and move the clock up and down. The trace grows by one column for each move, and a dashed line marks each rising edge. Find a change of D that Q never sees.",
        )
        .goal(
            "keep",
            "Make Q hold 1 while D is back at 0.",
            fig("mem-flipflop"),
            "q=1&d=0",
            "Set D to 1 and raise the clock: Q copies the 1 at the rising edge. Now D can go back to 0, and the clock can fall, without Q moving. Q is a record of what D was at the last rising edge, and it keeps that record until the next one.",
        )
        .hint("Q takes D only on a rising edge. Get the 1 in first, then change D.")
        .text(
            "The clock is what makes a circuit of billions of gates predictable. Picture two sets of flip-flops with an adder between them. Just after a rising edge the first set shows new values and the adder's outputs start to move: carries ripple, and for a while the sum on the wires is wrong. Nothing is looking. The second set looks only at the next rising edge.

So one rule is enough: **the clock period must be at least as long as the slowest path** from one flip-flop to the next, counted in gate delays, plus the short time the flip-flops themselves need. Then every value has settled before it is captured, and you can reason about the whole machine one tick at a time, as if gates took no time at all.

That slowest path is the **critical path**. It sets the clock speed of the whole chip.",
        )
        .about(
            "period",
            "The slowest path between two sets of flip-flops runs through 24 gates of 10 ps each, and the flip-flops need another 10 ps. What is the fastest clock this circuit can run at, in GHz?",
            4.0,
            0.05,
            "GHz",
            "The path takes 24 × 10 + 10 = 250 ps, so the period can be no shorter than 250 ps = 0.25 ns. Frequency is one over the period: 1 / 0.25 ns = 4 GHz. A faster clock would capture sums whose carries were still on their way. This is why one slow circuit slows everything down: the clock waits for the worst case of the slowest path.",
        )
        .hint("Add the delays to get the shortest period, then take 1 / period. A period of 1 ns is 1 GHz.")
        .text(
            "A **register** is n flip-flops side by side sharing one clock: a 64-bit register is 64 of them, and at a rising edge it takes a whole 64-bit value at once. It usually has a **write enable** too: a multiplexer in front of each flip-flop chooses between the new bit and the flip-flop's own output, so with the enable off the register reloads what it already holds.

**RAM** (random-access memory) is many such words, with a way to pick one:

- An **address decoder** turns an n-bit address into 2ⁿ select lines, exactly one of which is 1.
- On a write, only the selected word has its write enable on, so only that word stores the data input at the clock edge.
- On a read, a **multiplexer** steered by the same address passes the selected word to the output.

The row of bytes from the second lesson is this circuit. An address is the number you put on the decoder.",
        )
        .figure(
            fig("mem-ram").set("fill", 1),
            "Eight words of four bits, already holding something. Press the address bits and watch the decoder's lit line and the data out. Then turn write enable on and give it a clock edge.",
        )
        .goal(
            "store",
            "Store 1001 at address 5 (binary 101).",
            fig("mem-ram").set("fill", 1),
            "m5=9",
            "Address 101 makes the decoder raise line 5 and no other. With write enable on, the clock edge counts only for that word's flip-flops, which take the data input 1001. The other seven words see the same data and the same clock, but their enables are off and they keep what they hold. With write enable off, the edge changes nothing anywhere: the memory is only being read.",
        )
        .hint("Set the address bits to 101 and the data in to 1001, turn write enable on, then press the clock edge.")
        .number(
            "addrbits",
            "A server has 64 GiB of memory, addressed byte by byte. How many address bits does it take to select one byte?",
            36.0,
            "bits",
            "64 is 2⁶ and a GiB is 2³⁰ bytes, so there are 2³⁶ bytes and the address has 36 bits. It is the rule of the figure, where 3 bits select among 8 words: n bits select among 2ⁿ. A 32 KiB memory needs 15 bits (2⁵ × 2¹⁰). A GPU with 24 GiB needs 35, because 34 bits reach only 16 GiB.",
        )
        .hint("Write the size as a power of two: 64 = 2⁶, and 1 GiB = 2³⁰ bytes.")
        .text(
            "A flip-flop takes twenty or so transistors, too many to spend on every bit of a large memory. Real memories use two leaner cells.

**SRAM** (static RAM) keeps the latch idea: two inverters in a ring hold the bit, and two more transistors connect the cell to the data lines when its word is selected. That is **six transistors a bit**. It is fast, about a nanosecond for a small array, and it holds its bit for as long as it has power. Caches are built this way, and in practice so is the block of registers inside a processor.

**DRAM** (dynamic RAM) stores a bit as charge on a tiny **capacitor**, with **one transistor** as the door to it: charged is 1, empty is 0. It is much denser and cheaper. But the charge leaks, so every cell is read and written back, **refreshed**, every few tens of milliseconds (64 ms is the usual figure). Reading drains the capacitor too, so each read ends with a write-back. That makes DRAM slower: reaching main memory costs a processor on the order of 100 ns.",
        )
        .figure(
            fig("mem-cost").set("log2", 10),
            "Slide the size. For each one the figure works out the bits, the address width, and the transistors it would take as SRAM and as DRAM. The scale is logarithmic: each mark is a thousand times the one before.",
        )
        .about(
            "l1",
            "A processor's first-level cache holds 32 KiB of data in SRAM, at six transistors a bit. How many transistors is that?",
            1_572_864.0,
            30_000.0,
            "transistors",
            "32 KiB = 32 × 1 024 = 32 768 bytes = 262 144 bits. Six transistors each: 1 572 864, about 1.6 million. As DRAM the same bits would take 262 144 transistors and as many capacitors, a sixth of the transistors. (A real cache also stores a few bits beside each block of data to say which addresses it holds. The caches lesson comes back to them.)",
        )
        .hint("Bytes to bits first: 32 × 1 024 × 8. Then six transistors for each bit.")
        .with(fig("mem-cost").set("log2", 10))
        .goal(
            "budget",
            "A laptop processor has about 16 billion transistors in all. Find the largest memory that this whole budget could build as SRAM.",
            fig("mem-cost").set("log2", 20),
            "log2=28",
            "256 MiB takes 2²⁸ × 8 × 6 ≈ 12.9 billion transistors, and 512 MiB would take 25.8 billion. So every transistor of the processor, spent on nothing else, buys a sixty-fourth of the 16 GiB such a laptop has. As DRAM, those 16 GiB cost one transistor and one capacitor a bit, on separate chips made for exactly that. This is the trade every machine makes: **a little fast memory close to the processor, and a lot of slow memory further away**. The caches lesson is about making the two feel like one.",
        )
        .hint("Slide until the SRAM count is as close to 16 billion as it gets without passing it.")
        .text(
            "SRAM and DRAM are both **volatile**: cut the power and the bits are gone. **Non-volatile** storage, such as the flash in an SSD, traps charge on a gate wrapped in insulator, where it stays for years without power, at the price of much slower writes.

This is the hardware under your daily work. Host RAM and GPU memory are both DRAM. A model's weights live in a file on non-volatile storage, and before the first forward pass every byte has to be copied into DRAM, and then usually once more into the GPU's own DRAM. Much of the wait when a model loads is that copy.

With billions of leaky capacitors, now and then one flips, hit by a stray particle or by electrical noise. Servers use **ECC memory**: it stores extra check bits beside the data, typically 8 for every 64, enough to correct any single flipped bit and to detect two. Data-centre GPUs have it as well. Most laptops and consumer GPUs do not.",
        )
        .multi(
            "dram",
            "Which of these are true of DRAM, compared with SRAM?",
            &[
                "It needs fewer transistors for each bit",
                "It must be refreshed, even when nothing reads it",
                "It is faster to read",
                "It keeps its contents when the power is cut",
                "It is what main memory and GPU memory are made of",
            ],
            &[0, 1, 4],
            "One transistor and a capacitor against six transistors makes DRAM dense and cheap, which is why the gigabytes of a machine, and of a GPU, are DRAM. The price is the leaking capacitor: refresh, a write-back after each read, and slower access. Neither kind survives a power cut. \"Static\" means only that SRAM holds its bits without refresh *while it has power*.",
        )
        .text(
            "**What you can do now**

- Explain how two cross-coupled NOR gates hold a bit, and why setting and resetting at once is forbidden.
- Say when a D flip-flop changes, and find the fastest clock a path of gates allows.
- Follow a write and a read through a RAM's decoder, write enable and multiplexer, and give the address width for any size.
- Count the transistors of a memory as SRAM and as DRAM, and say why a machine has a little of the first and a lot of the second.

Next: registers, an ALU and a memory, wired together under one clock, make a processor.",
        )
}

fn digit(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

/// The class of a wire carrying `on`.
fn level(on: bool) -> &'static str {
    if on {
        "lf-none lf-live"
    } else {
        "lf-none lf-wire"
    }
}

/// "1 rising edge", "2 rising edges".
fn counted(count: u32, thing: &str) -> String {
    if count == 1 {
        format!("1 {thing}")
    } else {
        format!("{count} {thing}s")
    }
}

/// A bit the owner sets by pressing it.
fn pad(svg: &mut Svg, id: &str, label: &str, (x, y, w, h): (f64, f64, f64, f64), on: bool) {
    svg.hit(id, label, |s| {
        s.rect(
            (x, y, w, h),
            6.0,
            if on { "lf-bit lf-on" } else { "lf-bit" },
        );
        s.text(
            (x + w / 2.0, y + h / 2.0 + 7.0),
            if on {
                "lf-mid lf-digit lf-on-ink"
            } else {
                "lf-mid lf-digit"
            },
            digit(on),
        );
    });
}

/// A bit the circuit drives: `None` when it cannot be known.
fn lamp(svg: &mut Svg, (x, y, w, h): (f64, f64, f64, f64), on: Option<bool>) {
    let lit = on == Some(true);
    svg.rect(
        (x, y, w, h),
        6.0,
        if lit { "lf-box lf-on" } else { "lf-box" },
    );
    svg.text(
        (x + w / 2.0, y + h / 2.0 + 7.0),
        if lit {
            "lf-mid lf-digit lf-on-ink"
        } else {
            "lf-mid lf-digit"
        },
        on.map_or("?", digit),
    );
}

fn nor(a: bool, b: bool) -> bool {
    !(a || b)
}

/// Q with a bar over it: the latch's second output.
const Q_BAR: &str = "Q′";

/// Two NOR gates, each fed the other's output: one bit that stays.
#[derive(Clone, Debug)]
pub struct SrLatch {
    s: bool,
    r: bool,
    /// The upper gate's output.
    q: bool,
    /// The lower gate's output.
    q_bar: bool,
    /// Both inputs were let go in the same instant from the forbidden
    /// state: the gates race, and nothing here can say which one wins.
    unknown: bool,
}

impl SrLatch {
    pub fn new(spec: &FigureSpec) -> Self {
        let q = spec.flag("q");
        let mut me = Self {
            s: spec.flag("s"),
            r: spec.flag("r"),
            q,
            q_bar: !q,
            unknown: false,
        };
        me.settle();
        me
    }

    /// Let the two gates work until their outputs stop changing.
    fn settle(&mut self) {
        for _ in 0..4 {
            let q = nor(self.r, self.q_bar);
            let q_bar = nor(self.s, q);
            if (q, q_bar) == (self.q, self.q_bar) {
                break;
            }
            (self.q, self.q_bar) = (q, q_bar);
        }
    }

    fn state(&self) -> &'static str {
        match (self.unknown, self.s, self.r) {
            (true, ..) => "unknown",
            (false, true, true) => "forbidden",
            (false, true, false) => "set",
            (false, false, true) => "reset",
            (false, false, false) => "hold",
        }
    }

    /// An output as it can be read: nothing while the gates race.
    fn shown(&self, output: bool) -> Option<bool> {
        (!self.unknown).then_some(output)
    }
}

/// A NOR gate 56 wide and high, its output bubble ending at `x + 64`.
fn nor_gate(svg: &mut Svg, (x, y): (f64, f64)) {
    svg.path(
        &format!(
            "M{x} {y} Q{} {y} {} {} Q{} {} {x} {} Q{} {} {x} {y} Z",
            x + 34.0,
            x + 56.0,
            y + 28.0,
            x + 34.0,
            y + 56.0,
            y + 56.0,
            x + 14.0,
            y + 28.0
        ),
        "lf-box",
    );
    svg.circle((x + 60.0, y + 28.0), 4.0, "lf-box");
    svg.text((x + 26.0, y + 31.5), "lf-mid lf-tiny lf-muted", "NOR");
}

impl Figure for SrLatch {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let out = |on: bool| {
            if self.unknown {
                "lf-none lf-wire lf-dash"
            } else {
                level(on)
            }
        };
        // The inputs, and their wires into the outer leg of each gate.
        svg.text((44.0, 26.0), "lf-mid lf-small lf-muted", "R (reset)");
        svg.line((64.0, 52.0), (176.0, 52.0), level(self.r));
        pad(
            &mut svg,
            "in:r",
            &format!("R, reset: {}", digit(self.r)),
            (24.0, 34.0, 40.0, 36.0),
            self.r,
        );
        svg.text((44.0, 224.0), "lf-mid lf-small lf-muted", "S (set)");
        svg.line((64.0, 188.0), (176.0, 188.0), level(self.s));
        pad(
            &mut svg,
            "in:s",
            &format!("S, set: {}", digit(self.s)),
            (24.0, 170.0, 40.0, 36.0),
            self.s,
        );
        // Each output, and its way back into the other gate.
        svg.line((234.0, 64.0), (318.0, 64.0), out(self.q));
        svg.path("M270 64 V100 L150 140 V164 H176", out(self.q));
        svg.line((234.0, 176.0), (318.0, 176.0), out(self.q_bar));
        svg.path("M270 176 V140 L150 100 V76 H176", out(self.q_bar));
        svg.circle((270.0, 64.0), 3.0, "lf-dot");
        svg.circle((270.0, 176.0), 3.0, "lf-dot");
        nor_gate(&mut svg, (170.0, 36.0));
        nor_gate(&mut svg, (170.0, 148.0));
        lamp(&mut svg, (318.0, 46.0, 40.0, 36.0), self.shown(self.q));
        svg.text((374.0, 70.0), "lf-mid lf-big", "Q");
        lamp(&mut svg, (318.0, 158.0, 40.0, 36.0), self.shown(self.q_bar));
        svg.text((374.0, 182.0), "lf-mid lf-big", Q_BAR);
        let (class, text) = match self.state() {
            "unknown" => (
                "lf-mid lf-big lf-warn",
                "unknown: the two gates race".to_owned(),
            ),
            "forbidden" => (
                "lf-mid lf-big lf-bad",
                "forbidden: both outputs are 0".to_owned(),
            ),
            "set" => ("lf-mid lf-big", "set: Q is forced to 1".to_owned()),
            "reset" => ("lf-mid lf-big", "reset: Q is forced to 0".to_owned()),
            _ => ("lf-mid lf-big", format!("hold: Q stays {}", digit(self.q))),
        };
        svg.text((200.0, 246.0), class, &text);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("s", "S (set)", self.s),
            toggle("r", "R (reset)", self.r),
            button("release", "Release both at once", self.s || self.r),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed().or_else(|| action.hit("in:")) {
            Some("s") => self.s = !self.s,
            Some("r") => self.r = !self.r,
            Some("release") => {
                // From the forbidden state both gates start to rise
                // together, and which one gets there first is not ours
                // to say.
                self.unknown |= self.s && self.r;
                self.s = false;
                self.r = false;
            }
            _ => return,
        }
        if self.s || self.r {
            self.unknown = false;
        }
        if !self.unknown {
            self.settle();
        }
    }

    fn readout(&self) -> String {
        let (q, q_bar) = (digit(self.q), digit(self.q_bar));
        match self.state() {
            "unknown" => "S and R were released in the same instant from the forbidden state: the two gates race, and Q may end as 0 or as 1. Press S or R to decide it.".to_owned(),
            "forbidden" => format!(
                "S = 1 and R = 1: forbidden. Both gates give 0, so {Q_BAR} is not the opposite of Q."
            ),
            "set" => format!("S = 1 and R = 0: set, so Q = {q} and {Q_BAR} = {q_bar}."),
            "reset" => format!("S = 0 and R = 1: reset, so Q = {q} and {Q_BAR} = {q_bar}."),
            _ => format!("S = 0 and R = 0: the latch holds Q = {q} ({Q_BAR} = {q_bar})."),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let is = |want: &str, bit: bool| want == digit(bit);
        all_wanted(goal, |key, want| match key {
            "q" => !self.unknown && is(want, self.q),
            "qbar" => !self.unknown && is(want, self.q_bar),
            "s" => is(want, self.s),
            "r" => is(want, self.r),
            "state" => want == self.state(),
            _ => false,
        })
    }
}

/// The clock, D and Q after one move.
type Sample = (bool, bool, bool);

/// How many moves the trace draws.
const TRACE_SHOWN: usize = 15;
/// How many it keeps.
const TRACE_KEPT: usize = 64;

/// A D flip-flop, as two latches in a row, with a trace of what it did.
#[derive(Clone, Debug)]
pub struct FlipFlop {
    d: bool,
    clk: bool,
    /// The first latch: follows D while the clock is low.
    first: bool,
    /// The second latch, which is the output: takes the first one's value
    /// while the clock is high.
    q: bool,
    /// What happened at each move, oldest first.
    trace: Vec<Sample>,
    /// Rising edges in the trace.
    edges: u32,
    /// Times Q changed on a rising edge, and at any other time.
    on_edge: u32,
    off_edge: u32,
    /// The last move was a rising edge.
    rose: bool,
}

impl FlipFlop {
    pub fn new(spec: &FigureSpec) -> Self {
        let (d, clk, q) = (spec.flag("d"), spec.flag("clk"), spec.flag("q"));
        Self {
            d,
            clk,
            first: if clk { q } else { d },
            q,
            trace: vec![(clk, d, q)],
            edges: 0,
            on_edge: 0,
            off_edge: 0,
            rose: false,
        }
    }

    /// One move: D or the clock has just changed, and the two latches
    /// follow. Only one of them is open at a time.
    fn moved(&mut self, rose: bool) {
        let before = self.q;
        if self.clk {
            self.q = self.first;
        } else {
            self.first = self.d;
        }
        self.rose = rose;
        if rose {
            self.edges += 1;
        }
        if self.q != before {
            if rose {
                self.on_edge += 1;
            } else {
                self.off_edge += 1;
            }
        }
        self.trace.push((self.clk, self.d, self.q));
        if self.trace.len() > TRACE_KEPT {
            self.trace.remove(0);
        }
    }

    /// The trace's last columns, with the sample before the first of them.
    fn shown(&self) -> (Option<Sample>, &[Sample]) {
        let from = self.trace.len().saturating_sub(TRACE_SHOWN);
        let before = from.checked_sub(1).map(|i| self.trace[i]);
        (before, &self.trace[from..])
    }

    fn note(&self) -> String {
        if self.edges == 0 {
            return "no rising edge yet: Q has not looked at D".to_owned();
        }
        let changes = self.on_edge + self.off_edge;
        let when = match (changes, self.off_edge) {
            (0, _) => "",
            (_, 0) => ", never between edges",
            _ => ", some between edges",
        };
        format!(
            "{}; Q changed {}{when}",
            counted(self.edges, "rising edge"),
            counted(changes, "time")
        )
    }
}

impl Figure for FlipFlop {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 56.0;
        const STEP: f64 = 22.0;
        let mut svg = Svg::new();
        // The flip-flop, with its pins.
        svg.text((40.0, 36.0), "lf-end lf-bold", "D");
        svg.line((86.0, 30.0), (160.0, 30.0), level(self.d));
        pad(
            &mut svg,
            "pin:d",
            &format!("D, the data input: {}", digit(self.d)),
            (46.0, 14.0, 40.0, 32.0),
            self.d,
        );
        svg.text((40.0, 77.0), "lf-end lf-small lf-bold", "CLK");
        svg.line((86.0, 72.0), (160.0, 72.0), level(self.clk));
        pad(
            &mut svg,
            "pin:clk",
            &format!("The clock: {}", if self.clk { "high" } else { "low" }),
            (46.0, 56.0, 40.0, 32.0),
            self.clk,
        );
        svg.rect((160.0, 10.0, 96.0, 82.0), 6.0, "lf-box");
        svg.path("M160 64 L172 72 L160 80", "lf-none lf-line");
        svg.text((170.0, 35.0), "lf-bold", "D");
        svg.text((246.0, 35.0), "lf-end lf-bold", "Q");
        svg.text(
            (208.0, 60.0),
            "lf-mid lf-tiny lf-muted",
            &format!("first latch: {}", digit(self.first)),
        );
        svg.text(
            (212.0, 80.0),
            "lf-mid lf-tiny lf-muted",
            if self.clk {
                "closed to D"
            } else {
                "following D"
            },
        );
        svg.line((256.0, 30.0), (314.0, 30.0), level(self.q));
        lamp(&mut svg, (314.0, 14.0, 40.0, 32.0), Some(self.q));
        svg.text((370.0, 36.0), "lf-mid lf-bold", "Q");
        // The trace: one column for each move, the newest on the right.
        let (before, shown) = self.shown();
        let row = |pick: fn(&Sample) -> bool| shown.iter().map(pick).collect::<Vec<bool>>();
        let rows = [
            ("CLK", row(|s| s.0), 148.0, "lf-none lf-line"),
            ("D", row(|s| s.1), 198.0, "lf-none lf-line"),
            ("Q", row(|s| s.2), 248.0, "lf-none lf-accent-line"),
        ];
        let mut last = before;
        for (i, sample) in shown.iter().enumerate() {
            let x = LEFT + STEP * i as f64;
            if sample.0 && last.is_some_and(|l| !l.0) {
                svg.line((x, 118.0), (x, 254.0), "lf-line lf-thin lf-dash");
                svg.text((x, 114.0), "lf-mid lf-tiny lf-muted", "↑");
            }
            last = Some(*sample);
        }
        for (name, levels, low, class) in rows {
            let y = |on: bool| if on { low - 24.0 } else { low };
            svg.text((40.0, low - 6.0), "lf-end lf-small lf-muted", name);
            svg.line(
                (LEFT, low + 4.0),
                (LEFT + STEP * TRACE_SHOWN as f64, low + 4.0),
                "lf-rule",
            );
            let mut path = String::new();
            for (i, on) in levels.iter().enumerate() {
                let x = LEFT + STEP * i as f64;
                let at = y(*on);
                if i == 0 {
                    path.push_str(&format!("M{x} {at}"));
                } else {
                    path.push_str(&format!(" V{at}"));
                }
                path.push_str(&format!(" H{}", x + STEP));
            }
            svg.path(&path, class);
            if let Some(now) = levels.last() {
                let x = LEFT + STEP * levels.len() as f64 + 4.0;
                svg.text((x, y(*now) + 4.0), "lf-small lf-mono", digit(*now));
            }
        }
        svg.text((200.0, 280.0), "lf-mid lf-small", &self.note());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("d", "D", self.d),
            button(
                "clk",
                if self.clk {
                    "Lower the clock"
                } else {
                    "Raise the clock"
                },
                true,
            ),
            button("clear", "Clear the trace", self.trace.len() > 1),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed().or_else(|| action.hit("pin:")) {
            Some("d") => {
                self.d = !self.d;
                self.moved(false);
            }
            Some("clk") => {
                self.clk = !self.clk;
                self.moved(self.clk);
            }
            Some("clear") => {
                self.trace = vec![(self.clk, self.d, self.q)];
                self.edges = 0;
                self.on_edge = 0;
                self.off_edge = 0;
                self.rose = false;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let what = if self.rose {
            format!("That was a rising edge, so Q copied D = {}.", digit(self.q))
        } else if self.edges == 0 {
            "No rising edge yet, so Q has not looked at D.".to_owned()
        } else {
            "No rising edge on that move, so Q stays as it was.".to_owned()
        };
        format!(
            "D = {}, the clock is {} and Q = {}. {what} Rising edges so far: {}.",
            digit(self.d),
            if self.clk { "high" } else { "low" },
            digit(self.q),
            self.edges
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let is = |want: &str, bit: bool| want == digit(bit);
        all_wanted(goal, |key, want| match key {
            "q" => is(want, self.q),
            "d" => is(want, self.d),
            "clk" => is(want, self.clk),
            "edges" => want.parse() == Ok(self.edges),
            _ => false,
        })
    }
}

/// Words in the small RAM, and the bits of its address and of a word.
const WORDS: usize = 8;
const ADDRESS_BITS: u8 = 3;
const WORD_BITS: u8 = 4;

/// What the RAM holds when a lesson asks for it not to start empty.
const FILLED: [u8; WORDS] = [0x6, 0xB, 0xD, 0x1, 0xE, 0x2, 0x7, 0xC];

/// What the last clock edge did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    None,
    Wrote(usize),
    Ignored,
}

/// Eight words of four bits: a decoder picks one by its address, a clock
/// edge with write enable on stores into it, and a multiplexer reads it.
#[derive(Clone, Debug)]
pub struct Ram {
    cells: [u8; WORDS],
    addr: u8,
    data: u8,
    we: bool,
    last: Edge,
    writes: u32,
}

impl Ram {
    pub fn new(spec: &FigureSpec) -> Self {
        let small = |name: &str, bits: u8| {
            u8::try_from(spec.whole(name, 0).rem_euclid(1 << bits)).unwrap_or(0)
        };
        Self {
            cells: if spec.flag("fill") {
                FILLED
            } else {
                [0; WORDS]
            },
            addr: small("addr", ADDRESS_BITS),
            data: small("data", WORD_BITS),
            we: spec.flag("we"),
            last: Edge::None,
            writes: 0,
        }
    }

    /// The decoder: a select line for each word, on when every address
    /// bit matches that word's number.
    fn select(&self) -> [bool; WORDS] {
        std::array::from_fn(|word| {
            (0..ADDRESS_BITS).all(|bit| (self.addr >> bit & 1) == (word >> bit & 1) as u8)
        })
    }

    /// The word whose select line is on.
    fn selected(&self) -> usize {
        self.select().iter().position(|on| *on).unwrap_or(0)
    }

    /// The multiplexer: every word gated by its select line, ORed together.
    fn out(&self) -> u8 {
        self.select()
            .iter()
            .zip(self.cells)
            .fold(0, |out, (on, cell)| if *on { out | cell } else { out })
    }

    /// A rising clock edge: it reaches every word, and counts only where
    /// the select line and write enable are both on.
    fn clock(&mut self) {
        self.last = Edge::Ignored;
        for (word, on) in self.select().into_iter().enumerate() {
            if on && self.we {
                self.cells[word] = self.data;
                self.last = Edge::Wrote(word);
                self.writes += 1;
            }
        }
    }
}

fn nibble(value: u8) -> String {
    format!("{value:04b}")
}

impl Figure for Ram {
    fn size(&self) -> (u32, u32) {
        (400, 332)
    }

    fn draw(&self) -> String {
        const ROW: f64 = 26.0;
        const TOP: f64 = 52.0;
        const CELLS: f64 = 196.0;
        let mut svg = Svg::new();
        let column = |bit: u8| CELLS + ROW * f64::from(WORD_BITS - 1 - bit);
        let select = self.select();
        let chosen = self.selected();
        // The address, on the left.
        svg.text((59.0, 104.0), "lf-mid lf-small lf-muted", "address");
        for bit in (0..ADDRESS_BITS).rev() {
            let x = 20.0 + ROW * f64::from(ADDRESS_BITS - 1 - bit);
            let on = self.addr >> bit & 1 == 1;
            svg.text(
                (x + 13.0, 122.0),
                "lf-mid lf-tiny lf-muted",
                &format!("A{bit}"),
            );
            pad(
                &mut svg,
                &format!("a:{bit}"),
                &format!("Address bit {bit}: {}", digit(on)),
                (x + 1.0, 128.0, 24.0, 30.0),
                on,
            );
        }
        svg.text(
            (59.0, 178.0),
            "lf-mid lf-mono lf-small",
            &format!("= {}", self.addr),
        );
        svg.arrow((100.0, 143.0), (116.0, 143.0), "lf-line");
        svg.text((59.0, 226.0), "lf-mid lf-small lf-muted", "write enable");
        svg.text(
            (59.0, 244.0),
            if self.we {
                "lf-mid lf-bold lf-accent"
            } else {
                "lf-mid lf-bold"
            },
            if self.we { "on" } else { "off" },
        );
        // The decoder and its select lines.
        svg.text((141.0, 44.0), "lf-mid lf-tiny lf-muted", "decoder");
        svg.rect((118.0, TOP, 46.0, ROW * WORDS as f64), 6.0, "lf-box");
        // The data in, above the columns it runs down.
        svg.text((186.0, 31.0), "lf-end lf-small lf-muted", "data in");
        for bit in (0..WORD_BITS).rev() {
            let on = self.data >> bit & 1 == 1;
            svg.line(
                (column(bit) + 12.0, 40.0),
                (column(bit) + 12.0, TOP + 2.0),
                "lf-rule",
            );
            pad(
                &mut svg,
                &format!("d:{bit}"),
                &format!("Data in, bit {bit}: {}", digit(on)),
                (column(bit), 12.0, 24.0, 28.0),
                on,
            );
        }
        svg.text(
            (CELLS + ROW * 4.0 + 10.0, 31.0),
            "lf-mono lf-small",
            &format!("0x{:X}", self.data),
        );
        // The words.
        for (word, cell) in self.cells.iter().enumerate() {
            let y = TOP + ROW * word as f64;
            let here = select[word];
            svg.text(
                (141.0, y + 17.0),
                if here {
                    "lf-mid lf-mono lf-small lf-bold lf-accent"
                } else {
                    "lf-mid lf-mono lf-small lf-muted"
                },
                &format!("{word:03b}"),
            );
            svg.line(
                (164.0, y + 13.0),
                (CELLS, y + 13.0),
                if here { "lf-live" } else { "lf-wire lf-thin" },
            );
            for bit in (0..WORD_BITS).rev() {
                let on = cell >> bit & 1 == 1;
                let mut class = String::from(if on { "lf-box lf-on" } else { "lf-box" });
                if self.last == Edge::Wrote(word) {
                    class.push_str(" lf-flash");
                } else if here {
                    class.push_str(" lf-chosen");
                }
                svg.rect((column(bit), y + 2.0, 24.0, 22.0), 4.0, &class);
                svg.text(
                    (column(bit) + 12.0, y + 17.0),
                    if on {
                        "lf-mid lf-mono lf-small lf-on-ink"
                    } else {
                        "lf-mid lf-mono lf-small"
                    },
                    digit(on),
                );
            }
            svg.text(
                (CELLS + ROW * 4.0 + 10.0, y + 17.0),
                if here {
                    "lf-mono lf-small lf-bold"
                } else {
                    "lf-mono lf-small lf-muted"
                },
                &format!("0x{cell:X}"),
            );
        }
        // The read: the multiplexer passes the selected word down.
        let below = TOP + ROW * WORDS as f64;
        svg.rect(
            (CELLS - 14.0, below + 6.0, ROW * 4.0 + 26.0, 20.0),
            4.0,
            "lf-soft",
        );
        svg.text(
            (CELLS + ROW * 2.0 - 1.0, below + 19.5),
            "lf-mid lf-tiny",
            &format!("multiplexer: word {chosen}"),
        );
        svg.text(
            (186.0, below + 51.0),
            "lf-end lf-small lf-muted",
            "data out",
        );
        let out = self.out();
        for bit in (0..WORD_BITS).rev() {
            lamp(
                &mut svg,
                (column(bit), below + 32.0, 24.0, 28.0),
                Some(out >> bit & 1 == 1),
            );
        }
        svg.text(
            (CELLS + ROW * 4.0 + 10.0, below + 51.0),
            "lf-mono lf-small lf-bold",
            &format!("0x{out:X}"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("we", "Write enable", self.we),
            button("clk", "Clock edge", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bit) = action.hit("a:").and_then(|b| b.parse::<u8>().ok())
            && bit < ADDRESS_BITS
        {
            self.addr ^= 1 << bit;
            self.last = Edge::None;
        }
        if let Some(bit) = action.hit("d:").and_then(|b| b.parse::<u8>().ok())
            && bit < WORD_BITS
        {
            self.data ^= 1 << bit;
            self.last = Edge::None;
        }
        match action.pressed() {
            Some("we") => {
                self.we = !self.we;
                self.last = Edge::None;
            }
            Some("clk") => self.clock(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let out = self.out();
        let last = match self.last {
            Edge::None => String::new(),
            Edge::Wrote(word) => format!(
                " The clock edge wrote {} into word {word}.",
                nibble(self.cells[word])
            ),
            Edge::Ignored => {
                " The clock edge changed nothing, because write enable is off.".to_owned()
            }
        };
        format!(
            "Address {:03b} selects word {} of {WORDS}, which holds {} (0x{out:X}): that is the data out. Data in is {} and write enable is {}.{last}",
            self.addr,
            self.selected(),
            nibble(out),
            nibble(self.data),
            if self.we { "on" } else { "off" }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            let Ok(want) = want.parse::<u32>() else {
                return false;
            };
            match key {
                "addr" => want == u32::from(self.addr),
                "data" => want == u32::from(self.data),
                "out" => want == u32::from(self.out()),
                "we" => want == u32::from(self.we),
                "writes" => want == self.writes,
                _ => key
                    .strip_prefix('m')
                    .and_then(|word| word.parse::<usize>().ok())
                    .and_then(|word| self.cells.get(word))
                    .is_some_and(|cell| want == u32::from(*cell)),
            }
        })
    }
}

/// Transistors in the laptop processor the cost figure measures against.
const CHIP: u64 = 16_000_000_000;

/// A count as people say it: "1.6 million", "825 billion".
fn said(count: u64) -> String {
    let n = count as f64;
    for (size, name) in [(1e12, "trillion"), (1e9, "billion"), (1e6, "million")] {
        if n >= size {
            let of = n / size;
            return if of >= 100.0 {
                format!("{of:.0} {name}")
            } else {
                format!("{of:.1} {name}")
            };
        }
    }
    grouped(u128::from(count))
}

/// A count of transistors in full, and in words once it is past a million:
/// "1 572 864 transistors (1.6 million)".
fn transistors(count: u64) -> String {
    let exact = grouped(u128::from(count));
    if count < 1_000_000 {
        format!("{exact} transistors")
    } else {
        format!("{exact} transistors ({})", said(count))
    }
}

/// A memory of some size, and what it costs to build as SRAM and as DRAM.
#[derive(Clone, Debug)]
pub struct Cost {
    /// The size is 2 to this many bytes.
    log2: u32,
}

impl Cost {
    const SMALLEST: u32 = 10;
    const LARGEST: u32 = 40;

    pub fn new(spec: &FigureSpec) -> Self {
        let log2 = spec
            .whole("log2", 15)
            .clamp(i64::from(Self::SMALLEST), i64::from(Self::LARGEST));
        Self {
            log2: u32::try_from(log2).unwrap_or(15),
        }
    }

    fn bytes(&self) -> u64 {
        1 << self.log2
    }

    fn bits(&self) -> u64 {
        self.bytes() * 8
    }

    /// Bits in an address that selects one byte.
    fn address_bits(&self) -> u32 {
        self.bytes().trailing_zeros()
    }

    /// Transistors as SRAM: six a bit.
    fn sram(&self) -> u64 {
        self.bits() * 6
    }

    /// Transistors as DRAM: one a bit, and a capacitor beside each.
    fn dram(&self) -> u64 {
        self.bits()
    }

    /// The SRAM count beside the processor's: "80.5 % of", "1.6 times".
    fn against_chip(&self) -> String {
        let ratio = self.sram() as f64 / CHIP as f64;
        if ratio >= 10.0 {
            format!("{ratio:.0} times")
        } else if ratio >= 1.0 {
            format!("{ratio:.1} times")
        } else if ratio >= 0.001 {
            format!("{:.1} % of", ratio * 100.0)
        } else {
            "under 0.1 % of".to_owned()
        }
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 24.0;
        const RIGHT: f64 = 376.0;
        // Where a count sits on the scale: 32 units for each factor of ten,
        // starting at a thousand.
        let at = |count: f64| LEFT + (count.log10() - 3.0) * 32.0;
        let mut svg = Svg::new();
        svg.text(
            (200.0, 22.0),
            "lf-mid lf-big",
            &format!(
                "{} = {} bytes",
                bytes(self.bytes() as f64),
                grouped(u128::from(self.bytes()))
            ),
        );
        let rows = [
            ("bits (bytes × 8)", grouped(u128::from(self.bits()))),
            (
                "address bits, to select one byte",
                self.address_bits().to_string(),
            ),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 48.0 + 20.0 * i as f64;
            svg.text((LEFT, y), "lf-small lf-muted", label);
            svg.text((RIGHT, y), "lf-end lf-mono lf-small lf-bold", value);
        }
        svg.line((LEFT, 80.0), (RIGHT, 80.0), "lf-rule");
        let kinds = [
            ("SRAM: 6 transistors a bit", self.sram(), "lf-c1", 100.0),
            (
                "DRAM: 1 transistor + capacitor a bit",
                self.dram(),
                "lf-c2",
                142.0,
            ),
        ];
        for (label, count, class, y) in kinds {
            svg.text((LEFT, y), "lf-small", label);
            svg.text(
                (RIGHT, y),
                "lf-end lf-mono lf-small lf-bold",
                &grouped(u128::from(count)),
            );
            svg.rect((LEFT, y + 7.0, at(count as f64) - LEFT, 12.0), 3.0, class);
        }
        // The scale, and the whole of a laptop processor on it.
        svg.line((LEFT, 176.0), (RIGHT, 176.0), "lf-rule");
        for (power, name) in [
            (3, "thousand"),
            (6, "million"),
            (9, "billion"),
            (12, "trillion"),
        ] {
            let x = at(10_f64.powi(power));
            svg.line((x, 172.0), (x, 180.0), "lf-line lf-thin");
            svg.text(
                (x, 192.0),
                if power == 3 {
                    "lf-tiny lf-muted"
                } else {
                    "lf-mid lf-tiny lf-muted"
                },
                name,
            );
        }
        let chip = at(CHIP as f64);
        // (In two pieces, so that it does not run through the DRAM row's text.)
        svg.line((chip, 104.0), (chip, 124.0), "lf-bad-line lf-dash");
        svg.line((chip, 146.0), (chip, 176.0), "lf-bad-line lf-dash");
        svg.text(
            (chip, 208.0),
            "lf-mid lf-tiny lf-bad",
            "16 billion: a whole laptop processor",
        );
        svg.text(
            (200.0, 236.0),
            "lf-mid lf-small",
            &format!(
                "As SRAM: {} a laptop processor's transistors",
                self.against_chip()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![slider(
            "size",
            "Size",
            (f64::from(Self::SMALLEST), f64::from(Self::LARGEST), 1.0),
            f64::from(self.log2),
            bytes(self.bytes() as f64),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(size) = action.set("size") {
            self.log2 = (size.round() as u32).clamp(Self::SMALLEST, Self::LARGEST);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} is {} bits and takes {} address bits to select a byte. As SRAM it needs {}, which is {} the 16 billion of a laptop processor. As DRAM it needs {} and as many capacitors.",
            bytes(self.bytes() as f64),
            grouped(u128::from(self.bits())),
            self.address_bits(),
            transistors(self.sram()),
            self.against_chip(),
            transistors(self.dram())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "log2" => want.parse() == Ok(self.log2),
            "bytes" => want.parse() == Ok(self.bytes()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn slide(id: &str, to: f64) -> Action {
        Action::Set(id.to_owned(), to)
    }

    /// The number a question of the lesson asks for.
    fn asked(key: &str) -> f64 {
        let lesson = memory();
        let id = format!("bits.memory.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"));
        match question.answer {
            Answer::Number { value, .. } => value,
            _ => panic!("{id} is not a number"),
        }
    }

    #[test]
    fn the_latch_follows_its_truth_table() {
        for held in [false, true] {
            let start = fig("mem-latch").set("q", u8::from(held));
            let latch = SrLatch::new(&start);
            // Hold: nothing pressed, the bit stays.
            assert_eq!((latch.q, latch.q_bar), (held, !held));
            assert!(latch.reached("state=hold"));
            // Set, and it stays set when S is let go.
            let mut set = latch.clone();
            set.act(&press("s"));
            assert!(set.reached("state=set&q=1&qbar=0"), "{}", set.readout());
            set.act(&press("s"));
            assert!(set.reached("state=hold&q=1&qbar=0&s=0&r=0"));
            // Reset, and it stays reset when R is let go.
            let mut reset = latch.clone();
            reset.act(&hit("in:r"));
            assert!(reset.reached("state=reset&q=0&qbar=1"));
            reset.act(&hit("in:r"));
            assert!(reset.reached("state=hold&q=0&qbar=1"));
            // Both: each gate gives 0.
            let mut both = latch.clone();
            both.act(&press("s"));
            both.act(&press("r"));
            assert!(both.reached("state=forbidden&q=0&qbar=0"));
            assert!(both.draw().contains("forbidden"));
        }
    }

    #[test]
    fn the_latch_leaves_the_forbidden_state_by_the_input_held_longest() {
        let forbidden = SrLatch::new(&fig("mem-latch").set("s", 1).set("r", 1));
        assert!(forbidden.reached("state=forbidden"));
        let mut s_first = forbidden.clone();
        s_first.act(&press("s"));
        s_first.act(&press("r"));
        assert!(s_first.reached("state=hold&q=0&qbar=1"));
        let mut r_first = forbidden.clone();
        r_first.act(&press("r"));
        r_first.act(&press("s"));
        assert!(r_first.reached("state=hold&q=1&qbar=0"));
        // Let go of both at once and nothing can be said, until an input
        // decides it again.
        let mut raced = forbidden.clone();
        raced.act(&press("release"));
        assert!(raced.reached("state=unknown&s=0&r=0"));
        assert!(!raced.reached("q=0") && !raced.reached("q=1"));
        assert!(raced.draw().contains('?') && raced.readout().contains("race"));
        raced.act(&press("s"));
        assert!(raced.reached("state=set&q=1&qbar=0"));
        // Releasing one input alone is an ordinary release.
        raced.act(&press("release"));
        assert!(raced.reached("state=hold&q=1"));
    }

    #[test]
    fn the_latch_draws_its_parts() {
        let latch = SrLatch::new(&fig("mem-latch"));
        let drawing = latch.draw();
        for part in ["data-hit=\"in:s\"", "data-hit=\"in:r\"", "NOR", "hold"] {
            assert!(drawing.contains(part), "{part}");
        }
        assert!(latch.readout().contains("holds Q = 0"));
    }

    #[test]
    fn the_flip_flop_changes_only_on_a_rising_edge() {
        // Every sequence of ten moves, from every start.
        for start in 0..8_u32 {
            for moves in 0..1024_u32 {
                let mut ff = FlipFlop::new(
                    &fig("mem-flipflop")
                        .set("d", start & 1)
                        .set("clk", start >> 1 & 1)
                        .set("q", start >> 2 & 1),
                );
                for step in 0..10 {
                    let (d, clk, q) = (ff.d, ff.clk, ff.q);
                    let clock = moves >> step & 1 == 1;
                    ff.act(&press(if clock { "clk" } else { "d" }));
                    if clock && !clk {
                        assert_eq!(ff.q, d, "a rising edge copies D");
                    } else {
                        assert_eq!(ff.q, q, "nothing else moves Q");
                    }
                }
                assert_eq!(ff.off_edge, 0);
                assert_eq!(ff.trace.len(), 11);
            }
        }
    }

    #[test]
    fn the_flip_flop_keeps_a_trace() {
        let mut ff = FlipFlop::new(&fig("mem-flipflop"));
        assert!(ff.readout().contains("No rising edge yet"));
        ff.act(&hit("pin:d"));
        ff.act(&hit("pin:clk"));
        assert!(ff.reached("q=1&d=1&clk=1&edges=1"));
        assert!(ff.readout().contains("Q copied D = 1"));
        ff.act(&press("d"));
        assert!(ff.reached("q=1&d=0"), "{}", ff.readout());
        ff.act(&press("clk"));
        assert!(ff.reached("q=1&clk=0&edges=1"));
        assert_eq!(
            ff.trace,
            [
                (false, false, false),
                (false, true, false),
                (true, true, true),
                (true, false, true),
                (false, false, true),
            ]
        );
        let drawing = ff.draw();
        assert_eq!(drawing.matches('↑').count(), 1);
        assert!(drawing.contains("1 rising edge; Q changed 1 time, never between edges"));
        assert!(drawing.contains("data-hit=\"pin:d\"") && drawing.contains("data-hit=\"pin:clk\""));
        // A long run keeps drawing, and an edge at the left of the window
        // is still found from the move before it.
        for _ in 0..200 {
            ff.act(&press("clk"));
        }
        assert_eq!(ff.trace.len(), TRACE_KEPT);
        assert!(ff.draw().matches('↑').count() >= 7);
        ff.act(&press("clear"));
        assert!(ff.reached("edges=0") && ff.trace.len() == 1);
    }

    #[test]
    fn the_ram_writes_and_reads() {
        let mut ram = Ram::new(&fig("mem-ram"));
        assert_eq!(ram.cells, [0; WORDS]);
        // Address 5 = 101, data 1001.
        for part in ["a:2", "a:0", "d:3", "d:0"] {
            ram.act(&hit(part));
        }
        assert!(ram.reached("addr=5&data=9&out=0"));
        // Without write enable a clock edge stores nothing.
        ram.act(&press("clk"));
        assert_eq!(ram.cells, [0; WORDS]);
        assert!(ram.readout().contains("changed nothing"));
        ram.act(&press("we"));
        ram.act(&press("clk"));
        assert_eq!(ram.cells, [0, 0, 0, 0, 0, 9, 0, 0]);
        assert!(ram.reached("m5=9&out=9&writes=1&we=1"));
        assert!(ram.readout().contains("wrote 1001 into word 5"));
        // Another address reads another word; the first keeps its value.
        ram.act(&hit("a:0"));
        assert!(ram.reached("addr=4&out=0&m5=9"));
        ram.act(&hit("a:0"));
        assert!(ram.reached("out=9"));
    }

    #[test]
    fn the_decoder_selects_exactly_one_word() {
        for addr in 0..8_u8 {
            let ram = Ram::new(&fig("mem-ram").set("fill", 1).set("addr", addr));
            let lines = ram.select();
            assert_eq!(lines.iter().filter(|on| **on).count(), 1);
            assert!(lines[usize::from(addr)]);
            assert_eq!(ram.out(), FILLED[usize::from(addr)]);
            let drawing = ram.draw();
            assert_eq!(drawing.matches("class=\"lf-live\"").count(), 1);
            assert!(drawing.contains(&format!("multiplexer: word {addr}")));
            assert!(drawing.contains("data-hit=\"a:2\"") && drawing.contains("data-hit=\"d:3\""));
        }
    }

    #[test]
    fn the_cost_is_worked_out_from_the_size() {
        let mut cost = Cost::new(&fig("mem-cost"));
        assert_eq!(cost.bytes(), 32 * 1024);
        assert_eq!(cost.bits(), 262_144);
        assert_eq!(cost.address_bits(), 15);
        assert_eq!(cost.sram(), 1_572_864);
        assert_eq!(cost.dram(), 262_144);
        let readout = cost.readout();
        assert!(readout.starts_with("32 KiB is 262\u{202f}144 bits and takes 15 address bits"));
        assert!(readout.contains("1\u{202f}572\u{202f}864 transistors (1.6 million)"));
        assert!(cost.draw().contains("under 0.1 % of"));
        // 16 GiB: what a laptop has.
        cost.act(&slide("size", 34.0));
        assert_eq!(cost.sram(), 824_633_720_832);
        assert_eq!(said(cost.sram()), "825 billion");
        assert!(cost.draw().contains("52 times"));
        // The ends of the slider stay on the drawing.
        for (log2, shown) in [(0.0, "1 KiB"), (99.0, "1 TiB")] {
            cost.act(&slide("size", log2));
            assert!(cost.draw().contains(shown), "{}", cost.readout());
        }
        assert_eq!(said(999), "999");
        assert_eq!(said(12_884_901_888), "12.9 billion");
    }

    #[test]
    fn the_lesson_asks_what_the_figures_work_out() {
        // The cache of the `l1` question.
        let cache = Cost::new(&fig("mem-cost").set("log2", 15));
        assert_eq!(asked("l1"), cache.sram() as f64);
        assert_eq!(cache.sram() / cache.dram(), 6);
        // 64 GiB, byte by byte.
        let server = Cost::new(&fig("mem-cost").set("log2", 36));
        assert_eq!(server.bytes(), 64 << 30);
        assert_eq!(asked("addrbits"), f64::from(server.address_bits()));
        // 24 GiB does not fit in 34 address bits, and does in 35.
        let gpu = 24_u64 << 30;
        assert_eq!(gpu.next_power_of_two().trailing_zeros(), 35);
        assert_eq!(Cost { log2: 34 }.bytes(), 16 << 30);
        // 24 gates of 10 ps and 10 ps more: the period in ps, then GHz.
        let period_ps = 24.0 * 10.0 + 10.0;
        assert!((asked("period") - 1000.0 / period_ps).abs() < 1e-9);
        // The largest SRAM within a processor's transistors is 256 MiB,
        // a sixty-fourth of 16 GiB.
        let fits: Vec<u32> = (Cost::SMALLEST..=Cost::LARGEST)
            .filter(|log2| Cost { log2: *log2 }.sram() <= CHIP)
            .collect();
        assert_eq!(fits.last(), Some(&28));
        let largest = Cost { log2: 28 };
        assert_eq!(largest.bytes(), 256 << 20);
        assert_eq!(said(largest.sram()), "12.9 billion");
        assert_eq!(said(Cost { log2: 29 }.sram()), "25.8 billion");
        assert_eq!((16_u64 << 30) / largest.bytes(), 64);
    }

    /// The moves that answer each goal of the lesson.
    fn answer(key: &str) -> Vec<Action> {
        match key {
            "set" => vec![press("s"), press("s")],
            "keep" => vec![press("d"), press("clk"), press("d")],
            "store" => vec![
                hit("a:2"),
                hit("a:0"),
                hit("d:3"),
                hit("d:0"),
                press("we"),
                press("clk"),
            ],
            "budget" => vec![slide("size", 28.0)],
            _ => panic!("no answer written for the goal {key}"),
        }
    }

    #[test]
    fn every_goal_is_reached_by_its_moves() {
        let lesson = memory();
        let mut goals = 0;
        for question in lesson.questions() {
            let Answer::Goal { goal } = &question.answer else {
                continue;
            };
            goals += 1;
            let key = question.id.rsplit('.').next().unwrap_or_default();
            let spec = question.figure.as_ref().expect("a goal has a figure");
            let mut figure = figure(spec).expect("the goal's figure is one of ours");
            assert!(!figure.reached(goal), "{key} holds before a move");
            for action in answer(key) {
                figure.act(&action);
            }
            assert!(figure.reached(goal), "{key}: {}", figure.readout());
        }
        assert_eq!(goals, 4);
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = memory();
        assert_eq!(lesson.id, "bits.memory");
        assert!((16..=24).contains(&lesson.steps.len()));
        let questions: Vec<_> = lesson.questions().collect();
        assert!((7..=10).contains(&questions.len()));
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        // Never three texts in a row; a figure is followed by a question;
        // it opens and ends with text.
        let mut texts = 0;
        let mut ids = std::collections::BTreeSet::new();
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                    assert!(!body.contains('—'), "an em dash at step {at}");
                }
                Step::Figure { figure, .. } => {
                    texts = 0;
                    ids.insert(figure.id.clone());
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "{} is followed by nothing to do",
                        figure.id
                    );
                }
                _ => texts = 0,
            }
        }
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        assert!((3..=4).contains(&ids.len()));
        assert!(ids.iter().all(|id| id.starts_with("mem-")));
    }

    #[test]
    fn every_figure_fits_and_keeps_to_the_kit() {
        for spec in [
            fig("mem-latch"),
            fig("mem-latch").set("s", 1).set("r", 1),
            fig("mem-flipflop"),
            fig("mem-ram").set("fill", 1),
            fig("mem-cost").set("log2", 40),
        ] {
            let figure = figure(&spec).expect("one of ours");
            let (w, h) = figure.size();
            assert!(w <= 400 && h <= 340, "{}", spec.id);
            assert!(figure.controls().len() <= 4);
            assert!(figure.readout().ends_with('.'));
            let drawing = figure.draw();
            assert!(!drawing.contains("style=") && !drawing.contains("fill="));
            // Nothing is drawn outside the figure's width.
            for part in drawing.split(" x=\"").skip(1) {
                let x: f64 = part
                    .split('"')
                    .next()
                    .and_then(|x| x.parse().ok())
                    .expect("an x is a number");
                assert!((0.0..=400.0).contains(&x), "{}: x = {x}", spec.id);
            }
        }
        assert!(figure(&fig("mem-nothing")).is_none());
    }
}
