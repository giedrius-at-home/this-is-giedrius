//! Lesson 6: adding with gates, and the arithmetic logic unit.
//!
//! The figures share one model: a ripple-carry adder simulated gate by
//! gate ([`Adder`]), each gate answering one delay after its inputs. The
//! full adder, the chain with its moving carry and the ALU's sums and
//! flags are all read off those wires.

use learn_types::{FigureSpec, Lesson, fig};

use super::register::minus;
use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![adder()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "adder-full" => Box::new(FullAdder::new(spec)),
        "adder-ripple" => Box::new(Ripple::new(spec)),
        "adder-alu" => Box::new(Alu::new(spec)),
        _ => return None,
    })
}

fn adder() -> Lesson {
    Lesson::new("bits", "adder", "Adding with gates", 15)
        .summary("Add and subtract with gates, estimate how long a carry takes to cross a number, and read the four flags that every comparison and branch depend on.")
        .text(
            "Every `+` in your code ends up in one small circuit. A loop that sums a billion integers runs that circuit a billion times. This lesson builds it from the gates of the last one.

Add in binary the way you add on paper: column by column from the right, carrying when a column is too big for one digit. A column of two bits has four cases:

```
0 + 0 = 00
0 + 1 = 01
1 + 0 = 01
1 + 1 = 10
```

Read each answer as two bits: a **carry** that goes to the next column, and a **sum** bit that stays. The sum bit is 1 when exactly one input is 1: that is XOR. The carry is 1 when both are: that is AND. An XOR and an AND fed by the same two bits are a **half adder**.",
        )
        .text(
            "A half adder is enough for the rightmost column only. Every other column has a third bit to add: the carry arriving from its right. A **full adder** adds three bits, a, b and the **carry in**, and gives a sum bit and a **carry out**.

It is two half adders and an OR:

- the first adds a and b;
- the second adds that result and the carry in, which gives the sum bit: a XOR b XOR carry in;
- either half adder may make a carry (never both at once), and the OR joins them: carry out = (a AND b) OR ((a XOR b) AND carry in).",
        )
        .figure(
            fig("adder-full"),
            "Press a, b and carry in, and follow the wires: one carrying 1 is drawn bright. Read carry out and sum together as a two-bit number.",
        )
        .multi(
            "majority",
            "Which of these inputs give a carry out of 1? Choose every one.",
            &[
                "a = 1, b = 1, carry in = 0",
                "a = 1, b = 0, carry in = 1",
                "a = 0, b = 0, carry in = 1",
                "a = 1, b = 1, carry in = 1",
            ],
            &[0, 1, 3],
            "The two outputs together are the count of inputs that are 1, as a two-bit number. Carry out is its high bit, so it is 1 whenever at least two of the three inputs are 1. A single 1, wherever it sits, makes a total of 1: sum 1, carry 0. Look at the second case on the figure: a AND b is 0 there, and it is the second half adder, (a XOR b) AND carry in, that makes the carry.",
        )
        .with(fig("adder-full"))
        .text(
            "To add two n-bit numbers, put n full adders in a row, one for each column, and wire each carry out to the carry in of the column on its left. The lowest column's carry in is 0. This is a **ripple-carry adder**: the by-hand method, in gates.

The carry out of the top column has no column to go to. It is the ninth bit of an eight-bit sum, and it is kept to one side as a single bit. You will need it later in this lesson.

Work one by hand first.",
        )
        .word(
            "byhand",
            "Add 0101 + 0111 in four bits, column by column from the right. Write the four sum bits.",
            &["1100", "0b1100"],
            "Bit 0: 1 + 1 = 10, so sum 0 and carry 1. Bit 1: 0 + 1 + 1 = 10, sum 0, carry 1. Bit 2: 1 + 1 + 1 = 11, sum 1, carry 1. Bit 3: 0 + 0 + 1 = 01, sum 1, no carry out. The result is 1100: 5 + 7 = 12. Notice that no column could be finished before the carry from the column on its right was known.",
        )
        .hint("Start at the right: 1 + 1 is 10, so write 0 and carry 1 into the next column.")
        .figure(
            fig("adder-ripple").set("bits", 4).set("a", 5).set("b", 7),
            "The same sum on four full adders. Press Play: time is counted in gate delays from the moment the inputs arrive. Under each column is what it does with a carry: make one, pass one on, or stop it. Watch sum bits be wrong first and come right when the carry reaches them.",
        )
        .goal(
            "ripple",
            "Eight bits now. Set a and b so that a carry made at bit 0 travels through every other column and out of the top.",
            fig("adder-ripple").set("bits", 8).set("a", 1).set("b", 1),
            "chain=8",
            "For example 1111 1111 + 0000 0001. Bit 0 holds two 1s and makes a carry. Every other column holds exactly one 1, which by itself makes no carry but passes on one that arrives: 1 + 0 + 1 = 10. So the carry runs the whole length. The top sum bit comes right only 15 gate delays after the inputs, and the carry out after 16. Any operands will do where bit 0 is 1 + 1 and every higher column is 1 + 0 or 0 + 1.",
        )
        .hint("Bit 0 must make a carry: 1 + 1. Every other column must pass it on, which takes exactly one 1 in the column.")
        .text(
            "How long does an adder take? A gate does not answer at once: its output settles a short time after its inputs, one **gate delay**, and delays add along a path. Inside a full adder a carry coming in passes two gates on its way out, the AND and then the OR. So each column adds 2 gate delays to a carry's journey.

All the input bits arrive together, but column 5 cannot be right until column 4's carry is, and that waits for column 3's. In the worst case a carry crosses the whole number: about 2n gate delays for n bits. The eight-bit sum you just made took 16.

A circuit must be given time for its worst case, because the clock ticks at a fixed rate and whatever is on the outputs at the tick is what gets stored. So the slowest path through the logic sets how fast the clock may run.",
        )
        .about(
            "delay64",
            "A 64-bit ripple-carry adder, at 2 gate delays for each column: about how many gate delays does its worst case take?",
            128.0,
            2.0,
            "gate delays",
            "64 columns × 2 gate delays = 128. The exact count depends on where the carry starts: 128 when it is made at bit 0, and 129 when it arrives as the carry in, because the first XOR has to settle before a carry in can be passed on.",
        )
        .about(
            "clock",
            "Say one gate delay is 10 picoseconds, which is about right for a modern chip. The worst case then takes 128 × 10 ps = 1.28 ns. If an add must finish within one clock cycle, what is the fastest clock this adder allows, in MHz?",
            781.25,
            10.0,
            "MHz",
            "The clock period can be no shorter than 1.28 ns, and frequency is 1 ÷ period: 1 ÷ 1.28 ns ≈ 0.78 GHz, or 781 MHz. Your laptop's processor runs at 3 to 5 GHz, a period of 0.2 to 0.33 ns, and it still adds two 64-bit numbers within one cycle. So it cannot be waiting for a carry to ripple.",
        )
        .hint("Frequency is 1 ÷ period. A period of 1 ns is 1 GHz, which is 1 000 MHz.")
        .text(
            "Real processors use a **carry-lookahead** adder. The idea: what a column does with a carry is known from a and b alone, before any carry arrives. Two 1s *make* a carry whatever comes in. Exactly one 1 *passes on* whatever comes in. Two 0s *stop* it. Every column works this out at the same moment, in one gate delay.

Two neighbouring columns can then be merged into one block with the same three answers: the block makes a carry if its left column does, or if its right column does and the left one passes it on. Merge the blocks in pairs, then pairs of pairs, and after about log₂ n rounds every carry is known. For 64 bits that is 6 rounds of merging in place of a chain 64 columns long: roughly 15 gate delays against 128. The price is many more gates and wires, which is the usual trade in hardware: area for time.",
        )
        .choice(
            "wider",
            "An adder is widened from 32 to 64 bits. What happens to its worst-case delay?",
            &[
                "Ripple-carry: it doubles. Lookahead: one more round of merging",
                "Both double, because there are twice as many columns",
                "Ripple-carry: it doubles. Lookahead: no change, since every carry is worked out at once",
                "Neither changes: all the columns work at the same time",
            ],
            0,
            "A rippling carry may have to cross twice as many columns: about 64 gate delays become about 128. The lookahead tree needs log₂ 64 = 6 rounds where 32 bits needed 5, so one more. \"No change\" is tempting because the columns do all start together, but a carry still depends on every column below it, and merging 64 columns in pairs takes six rounds. Linear against logarithmic growth is the same contrast as scanning a list against searching a sorted index.",
        )
        .text(
            "Subtraction needs no circuit of its own. From the lesson on negative numbers, −b is flip(b) + 1, so

a − b = a + flip(b) + 1

The adder can supply both parts. An XOR gate is an inverter with a switch: x XOR 0 is x, and x XOR 1 is NOT x. Put one XOR on each bit of b, all driven by one wire named *subtract*. And the + 1? The lowest column's carry in has been 0 until now. Connect it to the same wire.

With subtract at 0 the adder is given b and a carry in of 0, and adds. With subtract at 1 it is given flip(b) and a carry in of 1, and subtracts.",
        )
        .figure(
            fig("adder-ripple").set("sub", 1).set("a", 9).set("b", 6),
            "Turn on Subtract and look at what the adder is given in place of b, and at its carry in. Then make a and b equal, press Play, and watch where the carry in goes.",
        )
        .number(
            "flip6",
            "The adder works out 9 − 6 in eight bits as 9 + flip(6) + 1. What is flip(6), read as an unsigned number?",
            249.0,
            "",
            "6 is 0000 0110, so flip(6) is 1111 1001 = 249. (In eight bits flip(b) is always 255 − b.) Then 9 + 249 + 1 = 259 = 256 + 3. The 256 is the carry out of the top column and falls away, leaving 3. A carry out of 1 is the normal case in a subtraction: it says a was at least b. When a is smaller, as in 6 − 9, the total is 6 + 246 + 1 = 253, which stays under 256: carry out 0, and the bits of 253 are −3 in two's complement.",
        )
        .with(fig("adder-ripple").set("subtract", 1).set("a", 9).set("b", 6))
        .hint("Write 6 in eight bits and flip every one. Or use the fact that a number plus its flip is all ones, 255.")
        .text(
            "A processor does more with two numbers than add them. The **arithmetic logic unit** (ALU) is one block that takes two operands and offers several operations on them. A small one has five:

- add and subtract, which share the adder as you just saw;
- AND, OR and XOR, bit by bit: eight gates each, and no carry between columns, so they are fast.

All of them work out their answer all the time: a gate cannot be told not to run. A **multiplexer** (mux) then lets one answer through, chosen by a few control wires, the **operation code**. Part of what an instruction such as `add` or `xor` does is set those wires.",
        )
        .text(
            "Besides the result, the ALU gives four one-bit facts about it, the **flags**:

- **Zero** (Z): every bit of the result is 0.
- **Negative** (N): the top bit of the result is 1.
- **Carry** (C): the carry out of the adder's top column.
- **Overflow** (V): the result is wrong as a *signed* number.

The adder does not know whether its inputs are signed or unsigned, and the bits it makes are the same either way. Each reading goes wrong in its own way, and has its own flag.

Unsigned, eight bits hold 0 to 255. 200 + 100 = 300 does not fit: the result is 300 − 256 = 44, with C = 1. **For an addition, the carry is unsigned overflow.**

Signed, they hold −128 to 127. 100 + 100 = 200 does not fit: the bits are 1100 1000, which read −56. Nothing carried out, so C = 0, but V = 1. **Signed overflow is two operands of the same sign giving a result of the other sign.** Operands of opposite signs can never overflow: their sum lies between them.",
        )
        .figure(
            fig("adder-alu").set("a", 200).set("b", 100),
            "Two operands, five operations, one result and its four flags. This is 200 + 100. Then make 100 + 100, and read both columns of numbers on the right.",
        )
        .goal(
            "vnoc",
            "Using add, set the overflow flag without the carry flag.",
            fig("adder-alu").set("a", 100).set("b", 27),
            "op=add&v=1&c=0",
            "Add two positive numbers whose sum passes 127, for example 100 + 28 = 128: the bits 1000 0000 read −128, so V = 1. Both operands have a 0 as their top bit, so nothing can carry out of the top column, and C = 0: as an unsigned number 128 is a perfectly good answer. The opposite exists too: 255 + 1 gives 0 with C = 1 and V = 0, because as signed numbers it is −1 + 1 = 0, which is right.",
        )
        .hint("Two positive numbers, with a sum above 127.")
        .goal(
            "zcv",
            "Now one addition that sets zero, carry and overflow all at once. Only one pair of operands does it.",
            fig("adder-alu").set("a", 64).set("b", 64),
            "op=add&z=1&c=1&v=1",
            "1000 0000 + 1000 0000. Unsigned it is 128 + 128 = 256, one more than fits: C = 1, and the eight bits left are all 0, so Z = 1. Signed it is −128 + −128 = −256: two negative operands gave a result that is not negative, so V = 1. Why only this pair: Z with a carry means the true sum is exactly 256. V means both top bits are equal, and two positive numbers reach 254 at most. So both are 128 or more, and the only such pair that sums to 256 is 128 + 128.",
        )
        .hint("Zero together with a carry means the true sum is exactly 256. Overflow means both operands have the same top bit.")
        .text(
            "This is how `if a < b` runs. A processor has no separate circuit for comparing. It **subtracts**, a − b, throws the result away and keeps the flags. On x86 that instruction is `cmp`, and the conditional jump that follows looks only at the flags:

- a = b when Z = 1;
- unsigned a < b when the adder's carry out is 0, as you saw with 6 − 9;
- signed a < b when N ≠ V. Without overflow a negative result means a < b. With overflow (a − b does not fit as a signed number) the sign of the result is the wrong way round, so the test is too.

> x86 stores the carry flag upside down after a subtraction (1 means a borrow, a < b). ARM stores the adder's carry out as it is. RISC-V keeps no flags at all: its branch instructions compare two registers and jump in one step.

The flags are also how overflow is caught. A debug build of Rust checks a flag after each add, overflow for a signed type and carry for an unsigned one: that is the panic from the lesson on negative numbers. NumPy's array loops never check, which is why an `int8` array wraps in silence.",
        )
        .choice(
            "cmp",
            "An eight-bit processor compares a = −100 with b = 100 by working out a − b. The result bits are 0011 1000, which is +56, so N = 0. How does a signed \"jump if less\" still come out right?",
            &[
                "V = 1, and the test is N ≠ V",
                "It does not: in eight bits this comparison gives the wrong answer",
                "The carry out is 0, which means a < b",
                "Z = 0 says the numbers differ, and then the sign of the result decides",
            ],
            0,
            "−100 − 100 = −200 is out of range, so V = 1 and the sign of the result is the wrong way round. N ≠ V corrects for exactly that: N = 0 and V = 1 differ, so a < b. The carry is the *unsigned* test, and here it says the opposite: the adder's carry out is 1, because as unsigned numbers a is 156, and 156 ≥ 100. Same bits, one subtraction, two readings, each with its own flag.",
        )
        .with(fig("adder-alu").set("a", -100).set("b", 100).set("op", "sub"))
        .hint("−100 − 100 does not fit in eight bits. Which flag says so?")
        .text(
            "**What you can do now**

- Build a half adder and a full adder from XOR, AND and OR, and say what each wire carries.
- Chain full adders, and estimate a ripple-carry adder's worst case: about 2n gate delays.
- Say why real adders look ahead, and what that costs.
- Subtract on an adder: a + flip(b) + 1.
- Read Z, N, C and V off an eight-bit sum, and say which of them a comparison uses.

Next: circuits that remember. Everything so far forgets its answer the moment its inputs change.",
        )
}

fn bit(word: u64, i: u32) -> bool {
    word >> i & 1 == 1
}

fn digit(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

/// `value` as `bits` binary digits, in groups of four ("0010 1100").
fn binary(value: u64, bits: u32) -> String {
    let mut out = String::new();
    for i in (0..bits).rev() {
        out.push_str(digit(bit(value, i)));
        if i > 0 && i.is_multiple_of(4) {
            out.push(' ');
        }
    }
    out
}

/// How a wire is drawn: bright when it carries 1.
fn wire(on: bool) -> &'static str {
    if on {
        "lf-none lf-live"
    } else {
        "lf-none lf-wire"
    }
}

/// A box holding one bit, as wide and high as asked. `base` is `lf-bit`
/// for one that takes a press and `lf-box` for one that only shows.
fn bit_box(svg: &mut Svg, (x, y, w, h): (f64, f64, f64, f64), on: bool, base: &str) {
    let class = if on {
        format!("{base} lf-on")
    } else {
        base.to_owned()
    };
    svg.rect((x, y, w, h), 6.0, &class);
    svg.text(
        (x + w / 2.0, y + h / 2.0 + 7.0),
        if on {
            "lf-mid lf-digit lf-on-ink"
        } else {
            "lf-mid lf-digit"
        },
        digit(on),
    );
}

/// A small box holding one bit that only shows: a carry, or a flipped bit.
fn small_bit(svg: &mut Svg, (cx, y): (f64, f64), on: bool, flash: bool) {
    let mut class = String::from(if on { "lf-box lf-on" } else { "lf-box" });
    if flash {
        class.push_str(" lf-flash");
    }
    svg.rect((cx - 12.0, y, 24.0, 22.0), 5.0, &class);
    svg.text(
        (cx, y + 15.5),
        if on {
            "lf-mid lf-mono lf-bold lf-on-ink"
        } else {
            "lf-mid lf-mono lf-bold"
        },
        digit(on),
    );
}

/// The wires of one full adder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gates {
    /// a XOR b: the first half adder's sum.
    half: bool,
    /// a AND b: the first half adder's carry.
    both: bool,
    /// (a XOR b) AND carry in: the second half adder's carry.
    passed: bool,
    sum: bool,
    carry: bool,
}

fn full_adder(a: bool, b: bool, carry_in: bool) -> Gates {
    let half = a ^ b;
    let both = a & b;
    let passed = half & carry_in;
    Gates {
        half,
        both,
        passed,
        sum: half ^ carry_in,
        carry: both | passed,
    }
}

/// Every wire of a ripple-carry adder at one moment. Bit i of each word is
/// the wire of that name in column i's full adder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Wires {
    half: u64,
    both: u64,
    passed: u64,
    /// The carry out of each column.
    carry: u64,
    sum: u64,
}

/// A ripple-carry adder with its inputs applied: `bits` full adders, each
/// carry out wired to the next column's carry in.
#[derive(Clone, Copy, Debug)]
struct Adder {
    bits: u32,
    a: u64,
    b: u64,
    carry_in: bool,
}

impl Adder {
    fn mask(&self) -> u64 {
        if self.bits >= 64 {
            u64::MAX
        } else {
            (1_u64 << self.bits) - 1
        }
    }

    /// The carry arriving at each column: the carry out of the column on
    /// its right, and the adder's carry in at column 0.
    fn carries_in(&self, wires: &Wires) -> u64 {
        (wires.carry << 1 | u64::from(self.carry_in)) & self.mask()
    }

    fn carry_out(&self, wires: &Wires) -> bool {
        bit(wires.carry, self.bits - 1)
    }

    /// The wires one gate delay later: every gate answers from what its
    /// inputs were a moment ago.
    fn after(&self, wires: &Wires) -> Wires {
        let arriving = self.carries_in(wires);
        Wires {
            half: (self.a ^ self.b) & self.mask(),
            both: self.a & self.b & self.mask(),
            passed: wires.half & arriving,
            carry: wires.both | wires.passed,
            sum: wires.half ^ arriving,
        }
    }

    /// The wires `time` gate delays after these inputs arrive at an adder
    /// that was at rest, every wire 0.
    fn at(&self, time: u32) -> Wires {
        (0..time).fold(Wires::default(), |wires, _| self.after(&wires))
    }

    /// The gate delays until no wire changes any more, and the wires then.
    fn settled(&self) -> (u32, Wires) {
        let mut wires = Wires::default();
        let mut time = 0;
        // No path is longer than two gates for each column and two more.
        while time < 2 * self.bits + 2 {
            let next = self.after(&wires);
            if next == wires {
                break;
            }
            wires = next;
            time += 1;
        }
        (time, wires)
    }

    /// The most columns one carry crosses: the column that makes it (two
    /// 1s) and every column after it that passes it on (one 1). A carry in
    /// counts the columns it is passed through.
    fn chain(&self) -> u32 {
        let (mut carried, mut run, mut longest) = (self.carry_in, 0, 0);
        for i in 0..self.bits {
            let (a, b) = (bit(self.a, i), bit(self.b, i));
            if a && b {
                carried = true;
                run = 1;
            } else if (a ^ b) && carried {
                run += 1;
            } else {
                carried = false;
                run = 0;
            }
            longest = longest.max(run);
        }
        longest
    }
}

/// One full adder, gate by gate: three bits in, their count out.
#[derive(Clone, Debug)]
pub struct FullAdder {
    a: bool,
    b: bool,
    carry_in: bool,
}

impl FullAdder {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            a: spec.flag("a"),
            b: spec.flag("b"),
            carry_in: spec.flag("cin"),
        }
    }

    fn gates(&self) -> Gates {
        full_adder(self.a, self.b, self.carry_in)
    }

    fn total(&self) -> u8 {
        u8::from(self.a) + u8::from(self.b) + u8::from(self.carry_in)
    }
}

/// A gate as a box with its name and what it puts out.
fn gate(svg: &mut Svg, (x, y, w): (f64, f64, f64), name: &str, out: bool) {
    svg.rect((x, y, w, 44.0), 8.0, "lf-box");
    svg.text((x + w / 2.0, y + 18.0), "lf-mid lf-small lf-bold", name);
    svg.text(
        (x + w / 2.0, y + 36.0),
        "lf-mid lf-mono",
        &format!("→ {}", digit(out)),
    );
}

impl Figure for FullAdder {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let g = self.gates();
        let (a, b, c) = (self.a, self.b, self.carry_in);
        let mut svg = Svg::new();
        // The two half adders, as faint ground behind their gates.
        svg.rect((98.0, 34.0, 68.0, 216.0), 8.0, "lf-soft");
        svg.text((132.0, 262.0), "lf-mid lf-tiny lf-muted", "half adder");
        svg.rect((210.0, 44.0, 68.0, 134.0), 8.0, "lf-soft");
        svg.text((244.0, 190.0), "lf-mid lf-tiny lf-muted", "half adder");
        // Wires: a and b to the first XOR and AND, their XOR and the carry
        // in to the second pair, both ANDs to the OR.
        svg.path("M48 40 H88 V52 H104", wire(a));
        svg.path("M64 40 V232 H104", wire(a));
        svg.path("M48 96 H88 V72 H104", wire(b));
        svg.path("M76 96 V212 H104", wire(b));
        svg.path("M48 160 H216", wire(c));
        svg.path("M198 160 V82 H216", wire(c));
        svg.path("M160 62 H216", wire(g.half));
        svg.path("M180 62 V140 H216", wire(g.half));
        svg.path("M160 222 H286 V208 H300", wire(g.both));
        svg.path("M272 150 H286 V188 H300", wire(g.passed));
        svg.path("M272 72 H356", wire(g.sum));
        svg.path("M350 198 H356", wire(g.carry));
        // A dot where a wire branches; wires that only cross have none.
        for (x, y) in [(64.0, 40.0), (76.0, 96.0), (198.0, 160.0), (180.0, 62.0)] {
            svg.circle((x, y), 3.0, "lf-dot");
        }
        gate(&mut svg, (104.0, 40.0, 56.0), "XOR", g.half);
        gate(&mut svg, (104.0, 200.0, 56.0), "AND", g.both);
        gate(&mut svg, (216.0, 50.0, 56.0), "XOR", g.sum);
        gate(&mut svg, (216.0, 128.0, 56.0), "AND", g.passed);
        gate(&mut svg, (300.0, 176.0, 50.0), "OR", g.carry);
        for (id, name, y, on) in [
            ("in:a", "a", 24.0, a),
            ("in:b", "b", 80.0, b),
            ("in:cin", "carry in", 144.0, c),
        ] {
            svg.text((28.0, y - 6.0), "lf-mid lf-small lf-muted", name);
            let label = format!("{name}: {}. Press to change it", digit(on));
            svg.hit(id, &label, |s| {
                bit_box(s, (8.0, y, 40.0, 32.0), on, "lf-bit");
            });
        }
        svg.text((376.0, 50.0), "lf-mid lf-small lf-muted", "sum");
        bit_box(&mut svg, (356.0, 56.0, 40.0, 32.0), g.sum, "lf-box");
        bit_box(&mut svg, (356.0, 182.0, 40.0, 32.0), g.carry, "lf-box");
        svg.text((398.0, 229.0), "lf-end lf-small lf-muted", "carry out");
        svg.text(
            (200.0, 281.0),
            "lf-mid",
            &format!(
                "{} + {} + {} = {}: carry out {}, sum {}",
                digit(a),
                digit(b),
                digit(c),
                self.total(),
                digit(g.carry),
                digit(g.sum)
            ),
        );
        svg.done()
    }

    fn act(&mut self, action: &Action) {
        match action.hit("in:") {
            Some("a") => self.a = !self.a,
            Some("b") => self.b = !self.b,
            Some("cin") => self.carry_in = !self.carry_in,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let g = self.gates();
        format!(
            "a = {}, b = {}, carry in = {}. a XOR b is {}, so the sum bit is {} XOR {} = {}. Carry out is (a AND b) OR ((a XOR b) AND carry in) = {} OR {} = {}. Carry out and sum together read {}{}, which is {}.",
            digit(self.a),
            digit(self.b),
            digit(self.carry_in),
            digit(g.half),
            digit(g.half),
            digit(self.carry_in),
            digit(g.sum),
            digit(g.both),
            digit(g.passed),
            digit(g.carry),
            digit(g.carry),
            digit(g.sum),
            self.total()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let g = self.gates();
        all_wanted(goal, |key, want| match key {
            "a" => want == digit(self.a),
            "b" => want == digit(self.b),
            "cin" => want == digit(self.carry_in),
            "sum" => want == digit(g.sum),
            "carry" => want == digit(g.carry),
            "total" => want.parse() == Ok(self.total()),
            _ => false,
        })
    }
}

/// A row of full adders with a carry that can be followed, one gate delay
/// at a time, from the moment the inputs arrive.
#[derive(Clone, Debug)]
pub struct Ripple {
    bits: u32,
    a: u64,
    b: u64,
    /// The subtract switch is offered.
    switch: bool,
    subtract: bool,
    /// Gate delays since the inputs arrived, while the carry is being
    /// followed. `None` shows the settled sum.
    time: Option<u32>,
    playing: bool,
}

impl Ripple {
    pub fn new(spec: &FigureSpec) -> Self {
        let bits = u32::try_from(spec.whole("bits", 8).clamp(2, 8)).unwrap_or(8);
        let mask = (1_i64 << bits) - 1;
        let held = |name| u64::try_from(spec.whole(name, 0) & mask).unwrap_or(0);
        Self {
            bits,
            a: held("a"),
            b: held("b"),
            switch: spec.flag("sub") || spec.flag("subtract"),
            subtract: spec.flag("subtract"),
            time: None,
            playing: false,
        }
    }

    fn mask(&self) -> u64 {
        (1_u64 << self.bits) - 1
    }

    /// The adder as it is fed: b goes through the XORs, and the subtract
    /// wire is also the carry in.
    fn adder(&self) -> Adder {
        Adder {
            bits: self.bits,
            a: self.a,
            b: if self.subtract {
                !self.b & self.mask()
            } else {
                self.b
            },
            carry_in: self.subtract,
        }
    }

    /// The carry above each column: bit i arrives at column i, and bit
    /// `bits` is the carry out.
    fn carries(adder: &Adder, wires: &Wires) -> u64 {
        adder.carries_in(wires) | u64::from(adder.carry_out(wires)) << adder.bits
    }

    fn cell(&self) -> f64 {
        (315.0 / f64::from(self.bits + 1)).min(44.0)
    }

    /// The left edge of column i; column `bits` is the carry out's.
    fn column(&self, i: u32) -> f64 {
        let cell = self.cell();
        let left = 42.0 + (315.0 - cell * f64::from(self.bits + 1)) / 2.0;
        left + f64::from(self.bits - i) * cell
    }

    fn sign(&self) -> &'static str {
        if self.subtract { "−" } else { "+" }
    }

    /// Back to showing the settled sum (the inputs changed).
    fn rest(&mut self) {
        self.time = None;
        self.playing = false;
    }

    /// One more gate delay; the following ends when nothing moves any more.
    fn advance(&mut self) {
        let (total, _) = self.adder().settled();
        let next = self.time.map_or(1, |t| t + 1);
        if next >= total {
            self.rest();
        } else {
            self.time = Some(next);
        }
    }
}

impl Figure for Ripple {
    fn size(&self) -> (u32, u32) {
        (400, if self.switch { 264 } else { 236 })
    }

    fn draw(&self) -> String {
        let adder = self.adder();
        let (total, end) = adder.settled();
        let now = self.time.map_or(end, |t| adder.at(t));
        let before = self
            .time
            .and_then(|t| t.checked_sub(1))
            .map(|t| adder.at(t));
        let carries = Self::carries(&adder, &now);
        let (moved_carries, moved_sum) = before.map_or((0, 0), |was| {
            (carries ^ Self::carries(&adder, &was), now.sum ^ was.sum)
        });
        let cell = self.cell();
        let mid = |i: u32| self.column(i) + cell / 2.0;
        // Where the rows' names end: just left of the top column.
        let names = self.column(self.bits - 1) - 4.0;
        let mut svg = Svg::new();

        // The carries, written above the columns as in a sum on paper.
        svg.text((mid(self.bits), 12.0), "lf-mid lf-tiny lf-muted", "out");
        svg.text((mid(0), 12.0), "lf-mid lf-tiny lf-muted", "in");
        svg.text(
            (mid(self.bits) - 18.0, 33.0),
            "lf-end lf-small lf-muted",
            "carry",
        );
        for i in 0..self.bits {
            let class = if bit(carries, i + 1) {
                "lf-live"
            } else {
                "lf-wire lf-thin"
            };
            svg.arrow((mid(i) - 13.0, 29.0), (mid(i + 1) + 13.0, 29.0), class);
        }
        for i in 0..=self.bits {
            small_bit(
                &mut svg,
                (mid(i), 18.0),
                bit(carries, i),
                bit(moved_carries, i),
            );
        }

        // The operands, to press.
        for (row, word, y) in [("a", self.a, 48.0), ("b", self.b, 86.0)] {
            svg.text((names, y + 21.0), "lf-end", row);
            for i in 0..self.bits {
                let on = bit(word, i);
                let label = format!("Bit {i} of {row}: {}. Press to change it", digit(on));
                svg.hit(&format!("{row}:{i}"), &label, |s| {
                    bit_box(s, (self.column(i) + 2.0, y, cell - 4.0, 32.0), on, "lf-bit");
                });
            }
            svg.text(
                (396.0, y + 21.0),
                "lf-end lf-small lf-muted",
                &word.to_string(),
            );
        }

        let mut y = 124.0;
        if self.switch {
            // What the XORs hand the adder in place of b.
            svg.text(
                (names, y + 15.0),
                "lf-end lf-small lf-muted",
                if self.subtract { "flip b" } else { "b" },
            );
            for i in 0..self.bits {
                small_bit(&mut svg, (mid(i), y), bit(adder.b, i), false);
            }
            svg.text(
                (396.0, y + 15.0),
                "lf-end lf-small lf-muted",
                &adder.b.to_string(),
            );
            y += 28.0;
        }

        // What each column does with a carry, known one gate delay in.
        if self.time.is_none_or(|t| t >= 1) {
            for i in 0..self.bits {
                let (kind, class) = match (bit(adder.a, i), bit(adder.b, i)) {
                    (true, true) => ("make", "lf-mid lf-small lf-accent lf-bold"),
                    (false, false) => ("stop", "lf-mid lf-small lf-muted"),
                    _ => ("pass", "lf-mid lf-small"),
                };
                svg.text((mid(i), y + 10.0), class, kind);
            }
        }
        svg.line((42.0, y + 18.0), (357.0, y + 18.0), "lf-rule");

        svg.text((names, y + 45.0), "lf-end", "sum");
        for i in 0..self.bits {
            let base = if bit(moved_sum, i) {
                "lf-box lf-flash"
            } else {
                "lf-box"
            };
            bit_box(
                &mut svg,
                (self.column(i) + 2.0, y + 24.0, cell - 4.0, 32.0),
                bit(now.sum, i),
                base,
            );
        }
        svg.text(
            (396.0, y + 45.0),
            "lf-end lf-small lf-muted",
            &now.sum.to_string(),
        );

        let (headline, detail) = match self.time {
            None => (
                format!(
                    "{} {} {} gives {}, carry out {}",
                    self.a,
                    self.sign(),
                    self.b,
                    end.sum,
                    digit(adder.carry_out(&end))
                ),
                format!(
                    "longest carry: {}  ·  settled after {total} gate delays",
                    columns(adder.chain())
                ),
            ),
            Some(t) => (
                format!("after {t} of {total} gate delays"),
                if t == 0 {
                    "the inputs have just arrived: every wire is still at rest".to_owned()
                } else if now.sum == end.sum {
                    "the sum is right already, but a carry is still moving".to_owned()
                } else {
                    "the sum is not right yet".to_owned()
                },
            ),
        };
        svg.text((200.0, y + 82.0), "lf-mid lf-big", &headline);
        svg.text((200.0, y + 102.0), "lf-mid lf-small lf-muted", &detail);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls = vec![
            button("step", "Step one gate delay", true),
            button("play", if self.playing { "Pause" } else { "Play" }, true),
        ];
        if self.switch {
            controls.push(toggle("sub", "Subtract", self.subtract));
        }
        controls
    }

    fn act(&mut self, action: &Action) {
        for (prefix, is_a) in [("a:", true), ("b:", false)] {
            if let Some(i) = action.hit(prefix).and_then(|i| i.parse::<u32>().ok())
                && i < self.bits
            {
                if is_a {
                    self.a ^= 1 << i;
                } else {
                    self.b ^= 1 << i;
                }
                self.rest();
            }
        }
        match action.pressed() {
            Some("step") => {
                self.playing = false;
                self.advance();
            }
            Some("play") => {
                self.playing = !self.playing;
                if self.playing && self.time.is_none() {
                    self.time = Some(0);
                }
            }
            Some("sub") if self.switch => {
                self.subtract = !self.subtract;
                self.rest();
            }
            _ => {}
        }
        if *action == Action::Tick && self.playing {
            self.advance();
        }
    }

    fn readout(&self) -> String {
        let adder = self.adder();
        let (total, end) = adder.settled();
        let sum = format!(
            "{} {} {}",
            binary(self.a, self.bits),
            self.sign(),
            binary(self.b, self.bits)
        );
        match self.time {
            None => {
                let given = if self.subtract {
                    format!(
                        " The adder is given flip(b) = {} ({}) and a carry in of 1.",
                        binary(adder.b, self.bits),
                        adder.b
                    )
                } else {
                    String::new()
                };
                format!(
                    "{sum} gives {} with carry out {}: {} {} {} is {} in {} bits.{given} The longest carry crosses {}, and the outputs settle {total} gate delays after the inputs arrive.",
                    binary(end.sum, self.bits),
                    digit(adder.carry_out(&end)),
                    self.a,
                    self.sign(),
                    self.b,
                    end.sum,
                    self.bits,
                    columns(adder.chain())
                )
            }
            Some(t) => {
                let now = adder.at(t);
                format!(
                    "{sum}, {t} of {total} gate delays after the inputs arrived: the carries are {} and the sum bits {}. The settled sum will be {}.",
                    binary(Self::carries(&adder, &now), self.bits + 1),
                    binary(now.sum, self.bits),
                    binary(end.sum, self.bits)
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let adder = self.adder();
        let (total, end) = adder.settled();
        all_wanted(goal, |key, want| match key {
            "a" => want.parse() == Ok(self.a),
            "b" => want.parse() == Ok(self.b),
            "sum" => want.parse() == Ok(end.sum),
            "carry" => want == digit(adder.carry_out(&end)),
            "chain" => want.parse() == Ok(adder.chain()),
            "delays" => want.parse() == Ok(total),
            "sub" => want == digit(self.subtract),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        self.playing.then_some(450)
    }
}

/// A count of columns in words ("1 column", "8 columns").
fn columns(count: u32) -> String {
    if count == 1 {
        "1 column".to_owned()
    } else {
        format!("{count} columns")
    }
}

/// What an ALU can be asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    And,
    Or,
    Xor,
}

const OPS: [Op; 5] = [Op::Add, Op::Sub, Op::And, Op::Or, Op::Xor];

impl Op {
    /// Its name in a figure's parameters and in a goal.
    fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::And => "and",
            Self::Or => "or",
            Self::Xor => "xor",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Add => "Add",
            Self::Sub => "Subtract",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Xor => "XOR",
        }
    }

    /// As it is written between its operands.
    fn sign(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "−",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Xor => "XOR",
        }
    }

    /// Its place in [`OPS`], which is also this ALU's operation code.
    fn code(self) -> usize {
        OPS.iter().position(|op| *op == self).unwrap_or(0)
    }
}

/// An eight-bit ALU's result and flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Out {
    result: u8,
    zero: bool,
    negative: bool,
    /// The carry out of the adder's top column (0 for a logic operation).
    carry: bool,
    /// The carry into the top column differs from the carry out of it.
    overflow: bool,
}

/// What an eight-bit ALU makes of `a` and `b`. Add and subtract go through
/// the ripple-carry adder, gate by gate; subtract feeds it flip(b) and a
/// carry in of 1.
fn alu(a: u8, b: u8, op: Op) -> Out {
    let (result, carry, overflow) = match op {
        Op::Add | Op::Sub => {
            let subtract = op == Op::Sub;
            let adder = Adder {
                bits: 8,
                a: u64::from(a),
                b: u64::from(if subtract { !b } else { b }),
                carry_in: subtract,
            };
            let (_, wires) = adder.settled();
            let out = adder.carry_out(&wires);
            let into_top = bit(adder.carries_in(&wires), 7);
            (
                u8::try_from(wires.sum & 0xFF).unwrap_or(0),
                out,
                out != into_top,
            )
        }
        Op::And => (a & b, false, false),
        Op::Or => (a | b, false, false),
        Op::Xor => (a ^ b, false, false),
    };
    Out {
        result,
        zero: result == 0,
        negative: result & 0x80 != 0,
        carry,
        overflow,
    }
}

/// A byte read as two's complement.
fn signed(byte: u8) -> i64 {
    i64::from(i8::from_ne_bytes([byte]))
}

/// Two operands, five operations, one result picked by a multiplexer, and
/// the four flags.
#[derive(Clone, Debug)]
pub struct Alu {
    a: u8,
    b: u8,
    op: Op,
}

impl Alu {
    pub fn new(spec: &FigureSpec) -> Self {
        let held = |name| u8::try_from(spec.whole(name, 0).rem_euclid(256)).unwrap_or(0);
        let wanted = spec.text("op", "add");
        Self {
            a: held("a"),
            b: held("b"),
            op: OPS
                .into_iter()
                .find(|op| op.name() == wanted)
                .unwrap_or(Op::Add),
        }
    }

    fn out(&self) -> Out {
        alu(self.a, self.b, self.op)
    }

    /// What the flags say about this result, in a line.
    fn note(&self) -> String {
        let out = self.out();
        let (a, b) = (i64::from(self.a), i64::from(self.b));
        let (sa, sb) = (signed(self.a), signed(self.b));
        match self.op {
            Op::Add => match (out.carry, out.overflow) {
                (false, false) => "right both as unsigned and as signed".to_owned(),
                (true, false) => {
                    format!("unsigned: {} does not fit in 0…255. Signed: right.", a + b)
                }
                (false, true) => format!(
                    "signed: {} does not fit in −128…127. Unsigned: right.",
                    minus(sa + sb)
                ),
                (true, true) => format!(
                    "unsigned: {} does not fit. Signed: {} does not fit.",
                    a + b,
                    minus(sa + sb)
                ),
            },
            Op::Sub => {
                let less = out.negative != out.overflow;
                format!(
                    "unsigned {a} {} {b} (C = {})  ·  signed {} {} {} (N {} V)",
                    if out.carry { "≥" } else { "<" },
                    digit(out.carry),
                    minus(sa),
                    if less { "<" } else { "≥" },
                    minus(sb),
                    if less { "≠" } else { "=" }
                )
            }
            Op::And | Op::Or | Op::Xor => "bit by bit, with no carries: C and V are 0".to_owned(),
        }
    }
}

impl Figure for Alu {
    fn size(&self) -> (u32, u32) {
        (400, 314)
    }

    fn draw(&self) -> String {
        let out = self.out();
        let column = |i: u32| 30.0 + f64::from(7 - i) * 30.0;
        let both = |byte: u8| format!("{byte}  ·  {}", minus(signed(byte)));
        let mut svg = Svg::new();
        svg.text(
            (396.0, 10.0),
            "lf-end lf-tiny lf-muted",
            "unsigned · signed",
        );

        for (row, word, y) in [("a", self.a, 16.0), ("b", self.b, 52.0)] {
            svg.text((16.0, y + 21.0), "lf-mid", row);
            for i in 0..8 {
                let on = bit(u64::from(word), i);
                let label = format!("Bit {i} of {row}: {}. Press to change it", digit(on));
                svg.hit(&format!("{row}:{i}"), &label, |s| {
                    bit_box(s, (column(i) + 2.0, y, 26.0, 30.0), on, "lf-bit");
                });
            }
            svg.text((396.0, y + 20.0), "lf-end lf-small", &both(word));
        }

        // Every unit works out its answer; the multiplexer lets one through.
        svg.rect((292.0, 92.0, 44.0, 98.0), 8.0, "lf-box");
        svg.text((314.0, 145.0), "lf-mid lf-small lf-bold", "mux");
        for (k, op) in OPS.into_iter().enumerate() {
            let y = 92.0 + 20.0 * k as f64;
            let chosen = op == self.op;
            let answer = binary(u64::from(alu(self.a, self.b, op).result), 8);
            svg.line(
                (270.0, y + 9.0),
                (292.0, y + 9.0),
                if chosen {
                    "lf-accent-line"
                } else {
                    "lf-line lf-thin"
                },
            );
            let label = format!(
                "{}: a {} b is {answer}{}",
                op.label(),
                op.sign(),
                if chosen { ", chosen" } else { ". Choose it" }
            );
            svg.hit(&format!("op:{k}"), &label, |s| {
                s.rect(
                    (30.0, y, 240.0, 18.0),
                    4.0,
                    if chosen {
                        "lf-soft lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                s.text(
                    (38.0, y + 13.0),
                    if chosen {
                        "lf-small lf-bold"
                    } else {
                        "lf-small lf-muted"
                    },
                    &format!("a {} b", op.sign()),
                );
                s.text(
                    (262.0, y + 13.0),
                    if chosen {
                        "lf-end lf-mono lf-small lf-bold"
                    } else {
                        "lf-end lf-mono lf-small lf-muted"
                    },
                    &answer,
                );
            });
        }
        svg.text((370.0, 132.0), "lf-mid lf-tiny lf-muted", "code");
        svg.text(
            (370.0, 149.0),
            "lf-mid lf-mono lf-bold",
            &format!("{:03b}", self.op.code()),
        );
        svg.arrow((354.0, 144.0), (337.0, 144.0), "lf-line lf-thin");
        svg.line((314.0, 190.0), (314.0, 219.0), "lf-accent-line");
        svg.arrow((314.0, 219.0), (274.0, 219.0), "lf-accent-line");

        svg.text((16.0, 225.0), "lf-mid", "=");
        for i in 0..8 {
            bit_box(
                &mut svg,
                (column(i) + 2.0, 204.0, 26.0, 30.0),
                bit(u64::from(out.result), i),
                "lf-box",
            );
        }
        svg.text((396.0, 224.0), "lf-end lf-small", &both(out.result));

        for (i, (letter, name, on)) in [
            ("Z", "zero", out.zero),
            ("N", "negative", out.negative),
            ("C", "carry", out.carry),
            ("V", "overflow", out.overflow),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 16.0 + 94.0 * i as f64;
            svg.rect(
                (x, 246.0, 86.0, 40.0),
                8.0,
                if on { "lf-box lf-on" } else { "lf-box" },
            );
            svg.text(
                (x + 43.0, 262.0),
                if on {
                    "lf-mid lf-small lf-on-ink"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                name,
            );
            svg.text(
                (x + 43.0, 279.0),
                if on {
                    "lf-mid lf-mono lf-bold lf-on-ink"
                } else {
                    "lf-mid lf-mono lf-bold"
                },
                &format!("{letter} = {}", digit(on)),
            );
        }
        svg.text((200.0, 305.0), "lf-mid lf-small lf-muted", &self.note());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let labels = OPS.map(Op::label);
        vec![pick("op", "Operation", &labels, self.op.code())]
    }

    fn act(&mut self, action: &Action) {
        for (prefix, is_a) in [("a:", true), ("b:", false)] {
            if let Some(i) = action.hit(prefix).and_then(|i| i.parse::<u32>().ok())
                && i < 8
            {
                if is_a {
                    self.a ^= 1 << i;
                } else {
                    self.b ^= 1 << i;
                }
            }
        }
        let picked = action
            .picked("op")
            .or_else(|| action.hit("op:").and_then(|k| k.parse().ok()));
        if let Some(op) = picked.and_then(|k| OPS.get(k)) {
            self.op = *op;
        }
    }

    fn readout(&self) -> String {
        let out = self.out();
        format!(
            "{} {} {} in 8 bits: the result is {}, which is {} unsigned and {} signed. Flags: zero {}, negative {}, carry {}, overflow {}. {}.",
            binary(u64::from(self.a), 8),
            self.op.sign(),
            binary(u64::from(self.b), 8),
            binary(u64::from(out.result), 8),
            out.result,
            minus(signed(out.result)),
            digit(out.zero),
            digit(out.negative),
            digit(out.carry),
            digit(out.overflow),
            self.note().trim_end_matches('.')
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let out = self.out();
        all_wanted(goal, |key, want| match key {
            "op" => want == self.op.name(),
            "a" => want.parse() == Ok(self.a),
            "b" => want.parse() == Ok(self.b),
            "result" => want.parse() == Ok(out.result),
            "signed" => want.parse() == Ok(signed(out.result)),
            "z" => want == digit(out.zero),
            "n" => want == digit(out.negative),
            "c" => want == digit(out.carry),
            "v" => want == digit(out.overflow),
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

    /// Every `attr="…"` number in a drawing.
    fn numbers(drawing: &str, attr: &str) -> Vec<f64> {
        drawing
            .split(&format!(" {attr}=\""))
            .skip(1)
            .filter_map(|rest| rest.split('"').next()?.parse().ok())
            .collect()
    }

    /// Nothing is placed outside the drawing's own size.
    fn fits(figure: &dyn Figure) {
        let drawing = figure.draw();
        let (w, h) = figure.size();
        for (attrs, limit) in [(["x", "x1", "x2", "cx"], w), (["y", "y1", "y2", "cy"], h)] {
            for attr in attrs {
                for value in numbers(&drawing, attr) {
                    assert!(
                        (0.0..=f64::from(limit)).contains(&value),
                        "{attr}={value} is outside {w}×{h}"
                    );
                }
            }
        }
        for rect in drawing.split("<rect ").skip(1) {
            let rect = format!(" {}", rect.split("/>").next().unwrap_or_default());
            let one = |attr| numbers(&rect, attr)[0];
            assert!(one("x") + one("width") <= f64::from(w), "{rect}");
            assert!(one("y") + one("height") <= f64::from(h), "{rect}");
        }
        assert!(w <= 400 && h <= 340);
        let texts = texts(&drawing);
        for (at, ((left, top, right, bottom), said)) in texts.iter().enumerate() {
            assert!(
                *left >= 0.0 && *right <= f64::from(w),
                "\"{said}\" runs from {left} to {right}, outside {w}"
            );
            for ((l, t, r, b), other) in &texts[at + 1..] {
                assert!(
                    right <= l || r <= left || bottom <= t || b <= top,
                    "\"{said}\" is written over \"{other}\""
                );
            }
        }
    }

    /// Roughly where each piece of text sits (left, top, right, bottom),
    /// and what it says. A letter is taken as 0.6 of its size wide, which
    /// is exact for the monospace font and generous for the other.
    fn texts(drawing: &str) -> Vec<((f64, f64, f64, f64), String)> {
        drawing
            .split("<text ")
            .skip(1)
            .filter_map(|rest| {
                let (attrs, rest) = rest.split_once('>')?;
                let said = rest
                    .split("</text>")
                    .next()?
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&amp;", "&");
                let attrs = format!(" {attrs}");
                let (x, y) = (numbers(&attrs, "x")[0], numbers(&attrs, "y")[0]);
                let size = [
                    ("lf-tiny", 9.5),
                    ("lf-small", 11.0),
                    ("lf-big", 17.0),
                    ("lf-digit", 20.0),
                ]
                .into_iter()
                .find(|(class, _)| attrs.contains(class))
                .map_or(13.0, |(_, size)| size);
                let wide = said.chars().count() as f64 * size * 0.6;
                let left = if attrs.contains("lf-mid") {
                    x - wide / 2.0
                } else if attrs.contains("lf-end") {
                    x - wide
                } else {
                    x
                };
                Some(((left, y - size * 0.8, left + wide, y + size * 0.2), said))
            })
            .collect()
    }

    #[test]
    fn every_state_fits_its_drawing() {
        for n in 0..8 {
            let spec = fig("adder-full")
                .set("a", n & 1)
                .set("b", n >> 1 & 1)
                .set("cin", n >> 2);
            fits(&FullAdder::new(&spec));
        }
        for (a, b) in [
            (0, 0),
            (255, 255),
            (128, 128),
            (-128, 127),
            (200, 100),
            (1, 255),
        ] {
            for op in OPS {
                let spec = fig("adder-alu")
                    .set("a", a)
                    .set("b", b)
                    .set("op", op.name());
                let f = Alu::new(&spec);
                fits(&f);
                assert!(f.reached(&format!("op={}", op.name())));
                assert!(f.readout().ends_with('.') && !f.readout().contains(".."));
            }
            for bits in 2..=8 {
                let spec = fig("adder-ripple")
                    .set("bits", bits)
                    .set("a", a)
                    .set("b", b)
                    .set("subtract", 1);
                let mut r = Ripple::new(&spec);
                assert!(r.a < 1 << bits && r.b < 1 << bits);
                for _ in 0..20 {
                    fits(&r);
                    assert!(r.readout().ends_with('.'));
                    r.act(&press("step"));
                }
                r.act(&press("sub"));
                fits(&r);
                // Stepping from rest ends at rest, within the worst case.
                let mut steps = 1;
                r.act(&press("step"));
                while r.time.is_some() {
                    r.act(&press("step"));
                    steps += 1;
                }
                assert!(steps <= 2 * bits, "{steps} steps for {bits} bits");
            }
        }
    }

    #[test]
    fn a_full_adder_counts_its_inputs() {
        for n in 0..8_u8 {
            let (a, b, c) = (n & 1 == 1, n & 2 == 2, n & 4 == 4);
            let g = full_adder(a, b, c);
            let total = u8::from(a) + u8::from(b) + u8::from(c);
            assert_eq!(2 * u8::from(g.carry) + u8::from(g.sum), total);
            assert!(!(g.both && g.passed), "both half adders carried");
        }
        let mut f = FullAdder::new(&fig("adder-full"));
        assert!(!f.reached("sum=1&carry=1") && f.reached("total=0"));
        f.act(&hit("in:a"));
        assert!(f.reached("a=1&sum=1&carry=0"));
        f.act(&hit("in:cin"));
        assert!(f.reached("cin=1&b=0&sum=0&carry=1"), "{}", f.readout());
        f.act(&hit("in:b"));
        assert!(f.reached("sum=1&carry=1&total=3"));
        assert!(f.readout().contains("which is 3"));
        let drawing = f.draw();
        assert!(drawing.contains(r#"data-hit="in:cin""#) && drawing.contains("lf-live"));
        assert!(drawing.contains("1 + 1 + 1 = 3: carry out 1, sum 1"));
        assert!(FullAdder::new(&fig("adder-full").set("b", 1)).reached("total=1&b=1"));
        fits(&f);
    }

    #[test]
    fn the_ripple_adder_adds_and_subtracts_every_pair() {
        for a in 0..=255_u8 {
            for b in 0..=255_u8 {
                let add = Adder {
                    bits: 8,
                    a: a.into(),
                    b: b.into(),
                    carry_in: false,
                };
                let (time, wires) = add.settled();
                let (sum, carry) = a.overflowing_add(b);
                assert_eq!(wires.sum, u64::from(sum), "{a} + {b}");
                assert_eq!(add.carry_out(&wires), carry, "{a} + {b}");
                assert_eq!(add.at(time), wires);
                assert_eq!(add.at(time + 3), wires, "it stays settled");
                assert!(time <= 16);

                let sub = Adder {
                    bits: 8,
                    a: a.into(),
                    b: (!b).into(),
                    carry_in: true,
                };
                let (time, wires) = sub.settled();
                assert_eq!(wires.sum, u64::from(a.wrapping_sub(b)), "{a} − {b}");
                assert_eq!(sub.carry_out(&wires), a >= b, "{a} − {b}");
                assert!(time <= 17);
            }
        }
        for a in 0..16_u64 {
            for b in 0..16_u64 {
                let four = Adder {
                    bits: 4,
                    a,
                    b,
                    carry_in: false,
                };
                let (_, wires) = four.settled();
                assert_eq!(wires.sum, (a + b) % 16);
                assert_eq!(four.carry_out(&wires), a + b > 15);
            }
        }
    }

    #[test]
    fn a_carry_takes_two_gate_delays_a_column() {
        // The numbers the lesson gives for 64 bits.
        let made = Adder {
            bits: 64,
            a: u64::MAX,
            b: 1,
            carry_in: false,
        };
        let (time, wires) = made.settled();
        assert_eq!((time, wires.sum, made.carry_out(&wires)), (128, 0, true));
        assert_eq!(made.chain(), 64);
        let arrived = Adder {
            bits: 64,
            a: u64::MAX,
            b: 0,
            carry_in: true,
        };
        assert_eq!(arrived.settled().0, 129);
        // And 64-bit sums are right, on operands from a small generator.
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..500 {
            let (a, b) = (next(), next());
            let adder = Adder {
                bits: 64,
                a,
                b,
                carry_in: false,
            };
            let (time, wires) = adder.settled();
            let (sum, carry) = a.overflowing_add(b);
            assert_eq!((wires.sum, adder.carry_out(&wires)), (sum, carry));
            assert!(time <= 128);
        }
        // Eight bits: the top sum bit is right after 15, the carry out
        // after 16.
        let eight = Adder {
            bits: 8,
            a: 255,
            b: 1,
            carry_in: false,
        };
        assert_eq!(eight.settled().0, 16);
        assert!(bit(eight.at(14).sum, 7) && !bit(eight.at(15).sum, 7));
        assert!(!eight.carry_out(&eight.at(15)) && eight.carry_out(&eight.at(16)));
        // The sum worked by hand in the lesson.
        let hand = Adder {
            bits: 4,
            a: 0b0101,
            b: 0b0111,
            carry_in: false,
        };
        let (time, wires) = hand.settled();
        assert_eq!((time, wires.sum), (5, 0b1100));
    }

    #[test]
    fn the_carry_can_be_followed() {
        let mut r = Ripple::new(&fig("adder-ripple").set("bits", 8).set("a", 1).set("b", 1));
        assert!(r.reached("sum=2&carry=0&chain=1") && !r.reached("chain=8"));
        for i in 1..8 {
            r.act(&hit(&format!("a:{i}")));
        }
        assert!(
            r.reached("chain=8&a=255&b=1&sum=0&carry=1&delays=16"),
            "{}",
            r.readout()
        );
        // Any pair with 1 + 1 at bit 0 and one 1 in every other column.
        r.act(&hit("a:4"));
        r.act(&hit("b:4"));
        assert!(r.reached("chain=8&a=239&b=17&delays=16"));
        assert!(r.readout().contains("crosses 8 columns"));
        assert_eq!(r.ticking(), None);
        fits(&r);

        // Play runs from the inputs arriving to the settled sum, and stops.
        r.act(&press("play"));
        assert_eq!(r.time, Some(0));
        assert!(r.draw().contains("after 0 of 16 gate delays"));
        assert!(!r.draw().contains(">pass<"), "nothing is known at time 0");
        let mut ticks = 0;
        while r.ticking().is_some() {
            r.act(&Action::Tick);
            fits(&r);
            ticks += 1;
            assert!(ticks <= 16, "it never stops");
        }
        assert_eq!((ticks, r.time), (16, None));
        assert!(r.draw().contains("settled after 16 gate delays"));

        // Step shows the carry one column further every two gate delays.
        r.act(&press("step"));
        assert_eq!(r.time, Some(1));
        assert!(r.draw().contains(">make<") && r.draw().contains(">pass<"));
        r.act(&press("step"));
        let adder = r.adder();
        assert_eq!(Ripple::carries(&adder, &adder.at(2)), 0b10);
        assert_eq!(Ripple::carries(&adder, &adder.at(4)), 0b110);
        assert!(r.draw().contains("lf-flash") && r.readout().contains("2 of 16"));
        r.act(&press("play"));
        r.act(&press("play"));
        assert_eq!((r.time, r.ticking()), (Some(2), None));
        r.act(&Action::Tick);
        assert_eq!(r.time, Some(2), "a tick does nothing while paused");
        r.act(&hit("b:0"));
        assert_eq!(r.time, None);
        assert!(r.reached("b=16&chain=0"));
    }

    #[test]
    fn the_same_adder_subtracts() {
        let mut r = Ripple::new(&fig("adder-ripple").set("sub", 1).set("a", 9).set("b", 6));
        assert!(r.reached("sub=0&sum=15&carry=0"));
        assert_eq!(r.controls().len(), 3);
        assert_eq!(r.size(), (400, 264));
        r.act(&press("sub"));
        assert!(r.reached("sub=1&sum=3&carry=1"), "{}", r.readout());
        assert_eq!(r.adder().b, 249);
        assert!(r.readout().contains("flip(b) = 1111 1001 (249)"));
        assert!(r.draw().contains("flip b") && r.draw().contains("9 − 6 gives 3, carry out 1"));
        fits(&r);
        // a − a: every column passes the carry in along, the slowest case.
        for i in [0, 3] {
            r.act(&hit(&format!("a:{i}")));
        }
        assert!(r.reached("a=0&sum=250&carry=0"));
        for i in [1, 2] {
            r.act(&hit(&format!("a:{i}")));
        }
        assert!(r.reached("a=6&b=6&sum=0&carry=1&chain=8&delays=17"));
        // The numbers in the lesson's explanation.
        let started = Ripple::new(
            &fig("adder-ripple")
                .set("subtract", 1)
                .set("a", 6)
                .set("b", 9),
        );
        assert!(started.reached("sub=1&sum=253&carry=0"));
        assert_eq!(started.adder().b, 246);
        // Without the switch there is no such control, and a press of it
        // does nothing.
        let mut plain = Ripple::new(&fig("adder-ripple").set("bits", 4).set("a", 5).set("b", 7));
        assert_eq!(plain.controls().len(), 2);
        plain.act(&press("sub"));
        assert!(plain.reached("sub=0&sum=12&carry=0&delays=5"));
        assert!(plain.draw().contains("5 + 7 gives 12, carry out 0"));
        fits(&plain);
    }

    #[test]
    fn the_alu_agrees_with_rust_on_every_pair() {
        for a in 0..=255_u8 {
            for b in 0..=255_u8 {
                let (sa, sb) = (i8::from_ne_bytes([a]), i8::from_ne_bytes([b]));
                let top = |byte: u8| byte & 0x80 != 0;

                let add = alu(a, b, Op::Add);
                let (sum, carry) = a.overflowing_add(b);
                assert_eq!(add.result, a.wrapping_add(b));
                assert_eq!((add.result, add.carry), (sum, carry), "{a} + {b}");
                assert_eq!(add.overflow, sa.overflowing_add(sb).1, "{a} + {b}");
                assert_eq!(add.overflow, sa.checked_add(sb).is_none());
                // Two operands of one sign, a result of the other.
                assert_eq!(add.overflow, top(a) == top(b) && top(sum) != top(a));
                assert_eq!(add.zero, sum == 0);
                assert_eq!(add.negative, i8::from_ne_bytes([sum]) < 0);

                let sub = alu(a, b, Op::Sub);
                let (difference, borrow) = a.overflowing_sub(b);
                assert_eq!((sub.result, sub.carry), (difference, !borrow), "{a} − {b}");
                assert_eq!(sub.overflow, sa.overflowing_sub(sb).1, "{a} − {b}");
                // The same rule, on what the adder is given: a and flip(b).
                assert_eq!(sub.overflow, top(a) == top(!b) && top(difference) != top(a));
                // How a comparison reads the flags.
                assert_eq!(sub.zero, a == b);
                assert_eq!(!sub.carry, a < b);
                assert_eq!(sub.negative != sub.overflow, sa < sb);

                for (op, want) in [(Op::And, a & b), (Op::Or, a | b), (Op::Xor, a ^ b)] {
                    let out = alu(a, b, op);
                    assert_eq!((out.result, out.carry, out.overflow), (want, false, false));
                    assert_eq!((out.zero, out.negative), (want == 0, want >= 128));
                }
            }
        }
    }

    #[test]
    fn the_flags_can_be_set_by_hand() {
        // The lesson's worked examples.
        let shown = Alu::new(&fig("adder-alu").set("a", 200).set("b", 100));
        assert!(shown.reached("op=add&result=44&c=1&v=0&z=0&n=0"));
        assert!(shown.readout().contains("300 does not fit"));
        let twice = Alu::new(&fig("adder-alu").set("a", 100).set("b", 100));
        assert!(twice.reached("result=200&signed=-56&c=0&v=1&n=1"));
        assert!(twice.draw().contains("200  ·  −56"));
        let wrap = Alu::new(&fig("adder-alu").set("a", 255).set("b", 1));
        assert!(wrap.reached("result=0&z=1&c=1&v=0"));

        // Overflow without carry, from where the question starts.
        let mut alu_figure = Alu::new(&fig("adder-alu").set("a", 100).set("b", 27));
        assert!(alu_figure.reached("op=add&result=127&v=0&c=0"));
        assert!(!alu_figure.reached("op=add&v=1&c=0"));
        alu_figure.act(&hit("b:5"));
        assert!(alu_figure.reached("op=add&v=1&c=0&b=59"));
        for bit in ["b:5", "b:0", "b:1", "b:2"] {
            alu_figure.act(&hit(bit));
        }
        assert!(alu_figure.reached("op=add&v=1&c=0&b=28&result=128&signed=-128"));
        fits(&alu_figure);

        // Zero, carry and overflow at once: one pair only.
        let mut all = Alu::new(&fig("adder-alu").set("a", 64).set("b", 64));
        assert!(all.reached("v=1&c=0&z=0") && !all.reached("op=add&z=1&c=1&v=1"));
        for bit in ["a:6", "a:7", "b:6", "b:7"] {
            all.act(&hit(bit));
        }
        assert!(
            all.reached("op=add&z=1&c=1&v=1&a=128&b=128&n=0"),
            "{}",
            all.readout()
        );
        assert!(all.readout().contains("256 does not fit"));
        let pairs: Vec<(u8, u8)> = (0..=255_u8)
            .flat_map(|a| (0..=255_u8).map(move |b| (a, b)))
            .filter(|(a, b)| {
                let out = alu(*a, *b, Op::Add);
                out.zero && out.carry && out.overflow
            })
            .collect();
        assert_eq!(pairs, [(128, 128)]);
    }

    #[test]
    fn the_alu_picks_one_answer() {
        let mut f = Alu::new(
            &fig("adder-alu")
                .set("a", -100)
                .set("b", 100)
                .set("op", "sub"),
        );
        // The comparison in the lesson: −100 against 100.
        assert!(
            f.reached("op=sub&a=156&result=56&n=0&v=1&c=1&z=0"),
            "{}",
            f.readout()
        );
        assert!(
            f.draw()
                .contains("unsigned 156 ≥ 100 (C = 1)  ·  signed −100 &lt; 100 (N ≠ V)")
        );
        fits(&f);
        f.act(&Action::Pick("op".into(), 2));
        assert!(f.reached("op=and&result=4&c=0&v=0"));
        f.act(&hit("op:4"));
        assert!(f.reached("op=xor&result=248&n=1"));
        assert!(f.readout().contains("no carries"));
        f.act(&hit("op:3"));
        assert!(f.reached("op=or&result=252"));
        f.act(&hit("op:9"));
        f.act(&Action::Pick("op".into(), 9));
        assert!(f.reached("op=or"), "an unknown operation is ignored");
        f.act(&Action::Pick("op".into(), 1));
        f.act(&hit("b:2"));
        f.act(&hit("a:7"));
        // 28 − 96: a borrow, and a negative result that is right.
        assert!(f.reached("op=sub&a=28&b=96&signed=-68&c=0&v=0&n=1"));
        let drawing = f.draw();
        for part in ["a:7", "b:0", "op:0", "op:4"] {
            assert!(drawing.contains(&format!(r#"data-hit="{part}""#)), "{part}");
        }
        assert!(drawing.contains("Z = 0") && drawing.contains("N = 1"));
        let Control::Pick {
            options, chosen, ..
        } = &f.controls()[0]
        else {
            panic!("the ALU's control is a pick");
        };
        assert_eq!((options.len(), *chosen), (5, 1));
        // Equal operands: the zero flag, as a comparison reads it.
        let equal = Alu::new(&fig("adder-alu").set("a", 77).set("b", 77).set("op", "sub"));
        assert!(equal.reached("z=1&c=1&v=0&n=0"));
    }

    #[test]
    fn the_lesson_is_shaped_as_asked() {
        let lesson = adder();
        assert_eq!(lesson.id, "bits.adder");
        assert!((16..=24).contains(&lesson.steps.len()), "steps");
        let questions: Vec<_> = lesson.questions().collect();
        assert!((7..=10).contains(&questions.len()), "questions");
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let sums = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && sums >= 3);
        assert!(questions.iter().all(|q| !q.explain.is_empty()));

        let mut texts = 0;
        let mut ids = std::collections::BTreeSet::new();
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three text steps in a row at {at}");
            match step {
                Step::Figure { figure: spec, .. } => {
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "the figure at {at} has nothing to do after it"
                    );
                    ids.insert(spec.id.clone());
                }
                Step::Question(q) => ids.extend(q.figure.iter().map(|spec| spec.id.clone())),
                Step::Text { body } => assert!(!body.contains('—'), "an em dash at {at}"),
                Step::Do { .. } => {}
            }
        }
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**") && body.contains("Next:"));
        assert_eq!(
            ids.iter().map(String::as_str).collect::<Vec<_>>(),
            ["adder-alu", "adder-full", "adder-ripple"]
        );
        assert!(figure(&fig("adder-none")).is_none());
    }

    #[test]
    fn the_lesson_s_numbers_are_worked_out() {
        let lesson = adder();
        let value = |key: &str| {
            let id = format!("bits.adder.{key}");
            match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
                Some(Answer::Number {
                    value, tolerance, ..
                }) => (*value, *tolerance),
                other => panic!("{id} is not a number: {other:?}"),
            }
        };
        // 64 columns at two gate delays each; the exact worst cases are
        // within the tolerance.
        let (delays, slack) = value("delay64");
        assert!((delays - 2.0 * 64.0).abs() < f64::EPSILON);
        for exact in [128.0, 129.0] {
            assert!((delays - exact).abs() <= slack);
        }
        // 128 gate delays of 10 ps each, as a clock rate in MHz.
        let period = 128.0 * 10e-12;
        let (clock, _) = value("clock");
        assert!((clock - 1.0 / period / 1e6).abs() < 1e-6, "{clock}");
        // flip(6) in eight bits, and the sums of the explanation.
        let (flipped, _) = value("flip6");
        assert!((flipped - f64::from(!6_u8)).abs() < f64::EPSILON);
        assert_eq!(9 + u32::from(!6_u8) + 1, 256 + 3);
        assert_eq!(6 + u32::from(!9_u8) + 1, 253);
        assert_eq!(i8::from_ne_bytes([253]), -3);
        // Every goal starts unreached and names something a figure knows.
        for q in lesson.questions() {
            if let Answer::Goal { goal } = &q.answer {
                let spec = q.figure.as_ref().expect("a goal has a figure");
                let start = figure(spec).expect("the figure exists");
                assert!(!start.reached(goal), "{}", q.id);
            }
        }
        // The by-hand sum, and the examples in the flags text.
        assert_eq!(0b0101 + 0b0111, 0b1100);
        assert_eq!(200_u8.wrapping_add(100), 44);
        assert_eq!(100_i8.wrapping_add(100), -56);
        assert_eq!(binary(200, 8), "1100 1000");
        assert_eq!(
            binary(u64::from((-100_i8).to_ne_bytes()[0]), 8),
            "1001 1100"
        );
        assert_eq!(i8::from_ne_bytes([0b0011_1000]), 56);
        assert_eq!((-100_i8).wrapping_sub(100), 56);
        // Six rounds of pairing merge 64 columns; five merge 32.
        assert_eq!((64_u32.ilog2(), 32_u32.ilog2()), (6, 5));
    }
}
