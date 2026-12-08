//! Lesson 5: logic gates, from a transistor to any truth table.
//!
//! Its figures: switches and a lamp (and the two transistors of an
//! inverter), one gate with its truth table, the common gates built from
//! NANDs alone, and a multiplexer.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![gates()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "gate-switches" => Box::new(Switches::new(spec)),
        "gate-table" => Box::new(GateTable::new(spec)),
        "gate-nand" => Box::new(NandBuild::new(spec)),
        "gate-mux" => Box::new(Mux::new(spec)),
        _ => return None,
    })
}

fn gates() -> Lesson {
    Lesson::new("bits", "gates", "Logic from switches", 14)
        .summary("Work out what a small circuit of gates computes, build the common gates from NANDs alone, and turn a count of gates into a clock speed.")
        .text(
            "The first lesson said a computer is built from switches. So far the switches only *held* numbers. This lesson shows how switches **compute**: how a few of them, wired together, decide one bit from other bits.

A **transistor** is a switch with no lever. It has three terminals, and the voltage on one of them, the **gate**, decides whether current can pass between the other two. Call a high voltage `1` (about 1 volt in a current chip) and zero volts `0`, and a transistor is a switch that is pressed by a bit.

Start with switches you press yourself.",
        )
        .figure(
            fig("gate-switches"),
            "Two switches and a lamp. Close them in series, then change the wiring to parallel. Find when the lamp lights in each.",
        )
        .goal(
            "onelamp",
            "Light the lamp with exactly one switch closed.",
            fig("gate-switches"),
            "lamp=1&closed=1",
            "In series the current must pass through both switches, so one closed switch is never enough: the lamp is on only when A and B are closed. In parallel there are two ways round and either will do: the lamp is on when A or B is closed. Nothing but the wiring changed, and the wiring is the logic.",
        )
        .hint("In series, how many switches must be closed for the current to get round? Try the other wiring.")
        .text(
            "Wired in **series**, the switches compute **AND**: current passes only if A *and* B are closed. Wired in **parallel**, they compute **OR**: it passes if A *or* B is closed, or both.

Write closed as 1 and open as 0, and each circuit has a **truth table**: one row for every combination of inputs, with the output beside it.

```
A B | AND  OR
0 0 |  0   0
0 1 |  0   1
1 0 |  0   1
1 1 |  1   1
```

Each input doubles the number of rows, just as each bit doubled the number of patterns: *n* inputs make 2ⁿ rows.",
        )
        .number(
            "lut",
            "An FPGA is a chip whose logic can be rewired. It builds its logic from small lookup tables, each storing one output bit for every row of a truth table. How many bits does a table with 6 inputs store?",
            64.0,
            "bits",
            "Six inputs make 2⁶ = 64 rows, and each row stores one output bit. Fill those 64 bits differently and you get any function of six inputs at all. That is why a truth table is a complete description of a piece of logic: two circuits with the same table are the same function, whatever is inside them.",
        )
        .hint("One bit per row, and n inputs make 2ⁿ rows.")
        .text(
            "Now take the fingers away. Chips use two kinds of transistor. An **n-type** closes when its gate is at 1. A **p-type** is its mirror: it closes when its gate is at 0.

A **CMOS inverter** is one of each, with both gates joined to the same input. When the input is 0 the p-type closes and connects the output to the supply (it *pulls up* to 1); when the input is 1 the n-type closes and connects the output to ground (it *pulls down* to 0).

So the output is always the opposite of the input. And it is a real voltage, able to press the next transistors: the output of one switch works other switches. That is the whole trick.",
        )
        .figure(
            fig("gate-switches").set("layout", "inverter"),
            "Press the input. Exactly one transistor is closed at a time: see what the output is connected to.",
        )
        .choice(
            "pulldown",
            "Every CMOS gate is built like the inverter: n-types that can pull the output down, p-types that can pull it up. A NAND gate's output must be 0 only when A and B are both 1. It has two n-types between the output and ground, one worked by A and one by B. How must they be wired?",
            &[
                "In series",
                "In parallel",
                "Either way: the p-types decide the output",
            ],
            0,
            "In series the path to ground exists only when both are closed, which is when A = 1 and B = 1: exactly the one row where NAND gives 0. The two p-types that pull up are wired the other way, in parallel, so either input at 0 connects the output to the supply. With the n-types in parallel the output would be pulled down when either input is 1, which is NOR. A NAND costs four transistors. An AND is a NAND followed by an inverter, six: in CMOS the inverting gates are the cheap ones.",
        )
        .hint("A series path conducts only when every switch in it is closed, and an n-type closes when its input is 1.")
        .text(
            "A **logic gate** is a small circuit like these, treated as one part: bits in, one bit out, and the transistors inside forgotten. (A transistor's control terminal is also called its gate. From here on the word means the logic kind.)

Six gates cover nearly everything:

- **NOT** turns its one input over.
- **AND** gives 1 only when both inputs are 1.
- **OR** gives 1 when at least one input is 1.
- **NAND** and **NOR** are AND and OR with the output turned over.
- **XOR**, exclusive or, gives 1 only when the inputs differ.

In a drawing, a small circle on a gate's output means *inverted*: a NAND is an AND with that circle on its output.",
        )
        .figure(
            fig("gate-table"),
            "Pick a gate and press its inputs, or a row of its table. The row the inputs are on is marked.",
        )
        .multi(
            "bothone",
            "Both inputs are 1. Which of these gates give 0?",
            &["AND", "OR", "NAND", "NOR", "XOR"],
            &[2, 3, 4],
            "AND and OR both give 1 here. NAND and NOR are their opposites, so both give 0. XOR gives 1 only when the inputs differ, and here they are the same, so it gives 0 as well. This is the one row where OR and XOR disagree. In English \"or\" can mean either; a gate has to be one of them.",
        )
        .with(fig("gate-table").set("a", 1).set("b", 1))
        .text(
            "A gate with two inputs has four rows, and each row's output is 0 or 1. So there are 2⁴ = **16 different functions** of two inputs, and no more. AND, OR, NAND, NOR and XOR are five of them; the others include the opposite of XOR, \"always 0\" and \"just A\". Read an output column as four bits and each of the 16 is simply a 4-bit number.

You already use these gates. Python's `&`, `|`, `^` and `~` are AND, OR, XOR and NOT applied to every bit position at once:

```python
0b1100 & 0b1010   # 0b1000
0b1100 | 0b1010   # 0b1110
0b1100 ^ 0b1010   # 0b0110
```

For the processor, the AND of two 64-bit integers is one instruction, carried out by 64 AND gates side by side. A NumPy or pandas mask such as `(x > 0) & (y < 5)` is the same AND, once per element.

> The brackets matter: `&` binds tighter than `>`. And Python's `and` and `or` are no substitute: they ask for one truth value for the whole array, and NumPy refuses to give one.",
        )
        .word(
            "mask",
            "A byte holds `0xB6`. What is `0xB6 & 0x0F`, in hex?",
            &["0x06", "06", "0x6", "6"],
            "0xB6 is 1011 0110 and 0x0F is 0000 1111. AND with 0 gives 0 and AND with 1 keeps the bit, so the low four bits survive and the rest are cleared: 0000 0110, which is 0x06. That is why the second number is called a mask. With the same mask, | would set those four bits (0xBF) and ^ would flip them (0xB9): AND keeps, OR sets, XOR flips.",
        )
        .hint("Write both in binary, four bits per hex digit, and AND each column.")
        .text(
            "A fact that shapes how chips are made: **NAND alone is enough**. Every other gate, and so every circuit, can be built from NANDs and nothing else. NAND is called **universal**.

- NOT: give both inputs the same signal. NAND(A, A) is NOT A.
- AND: a NAND, then a NOT made from a NAND.
- OR needs **De Morgan's laws**:

```
NOT (A AND B) = (NOT A) OR  (NOT B)
NOT (A OR  B) = (NOT A) AND (NOT B)
```

Turning a whole expression over swaps AND with OR and turns each input over. Read the first law from right to left: a NAND gives the OR of its inputs turned over. So turn the inputs over first, and A OR B = NAND(NOT A, NOT B). Three NANDs.",
        )
        .figure(
            fig("gate-nand"),
            "Every gate here is a NAND. Pick what to build, press the inputs and read the value on every wire. The strip underneath is the circuit's whole truth table.",
        )
        .goal(
            "xorn2",
            "Pick XOR. Set the inputs so that the gate marked N2 outputs 0.",
            fig("gate-nand"),
            "circuit=xor&n2=0",
            "A NAND gives 0 only when both its inputs are 1. N2 reads A and N1, so A must be 1 and N1 must be 1; with A at 1, N1 = NAND(A, B) is 1 only if B is 0. So N2 gives 0 exactly when A is 1 and B is not, and N3 is its mirror for B. The last NAND gives 1 when either of them is 0, and that is XOR, from four NANDs. NOR is universal in the same way.",
        )
        .hint("A NAND outputs 0 only when both its inputs are 1. Work backwards from N2.")
        .choice(
            "demorgan",
            "A pandas filter reads `~((x > 0) | (y > 0))`. Which mask selects the same rows?",
            &[
                "~(x > 0) | ~(y > 0)",
                "~(x > 0) & ~(y > 0)",
                "(x > 0) & (y > 0)",
                "~(x > 0) ^ ~(y > 0)",
            ],
            1,
            "De Morgan: turning an OR over gives the AND of its two sides turned over. The filter keeps a row only when neither comparison holds, and ~(x > 0) & ~(y > 0) says exactly that. The first option turns the sides over but forgets to swap the operator, so it also keeps rows where just one comparison fails. Check any rewrite the way you would check a gate: on all four rows of its truth table.",
        )
        .hint("Try a row where x > 0 holds and y > 0 does not. What does each mask give?")
        .text(
            "Gates can also **choose**. A **multiplexer**, or mux, has data inputs, a **select** input and one output: the select says which data input is copied to the output. It is `d1 if s else d0`, built from gates:

```
Y = (D0 AND NOT S) OR (D1 AND S)
```

An AND with one input held at 1 passes its other input through; held at 0, it blocks it. The select opens one AND and shuts the other, and the OR collects whichever got through. `np.where(s, d1, d0)` is this circuit, once per element.

With *n* select bits a mux chooses among 2ⁿ inputs. This is how a processor picks one of its registers, how its arithmetic unit picks a result (it computes several and selects one), and how memory finds the cell an address names.",
        )
        .figure(
            fig("gate-mux"),
            "Press S and the data inputs. See which AND is open, and that the other data input stops mattering.",
        )
        .goal(
            "muxzero",
            "Four data inputs now, and two select bits. Leave the data as it is and make Y = 0 using only the select inputs.",
            fig("gate-mux").set("inputs", 4).set("data", 11),
            "data=11&out=0",
            "Only D2 is 0, so the select must say 2, which is 10 in binary: S1 = 1 and S0 = 0. The select inputs are a binary number, and the mux passes the data input with that number. Two select bits choose among 2² = 4 inputs; a processor choosing one of 32 registers needs five.",
        )
        .hint("Which data input is 0? Write its number in binary on S1 S0.")
        .text(
            "One thing is missing from a truth table: **time**. A gate's output is a wire that must be charged or drained through transistors, and that takes a moment: about 10 picoseconds for one gate in a current chip. (A picosecond is 10⁻¹² s. Light travels 3 mm in ten of them.) This is the gate's **propagation delay**.

Delays add along a path. An output is right only once the *slowest* route from any input has settled, and that route is the circuit's **critical path**. A clock must tick no faster than the critical path allows, or it captures answers that are still changing.

A worked number: if the longest path through a circuit is 20 gates of 10 ps each, a signal needs 200 ps to cross it. One tick every 200 ps is 1 / (200 × 10⁻¹² s) = 5 × 10⁹ ticks a second: 5 GHz.",
        )
        .number(
            "xordelay",
            "In this XOR, suppose each NAND takes 15 ps. Both inputs change at the same instant. After how many picoseconds is the output certain to be right?",
            45.0,
            "ps",
            "The longest route runs through three gates: N1, then N2 or N3, then N4. 3 × 15 ps = 45 ps. There is a shorter route, from A straight into N2, but N2 also waits for N1, and an output is safe only once its slowest input has arrived. The figure counts the same three steps at 10 ps each.",
        )
        .with(fig("gate-nand").set("circuit", "xor").set("times", 1).set("fixed", 1))
        .hint("Count the gates on the longest route from an input to Y.")
        .about(
            "clock",
            "A circuit's critical path runs through 25 gates of 10 ps each. What is the fastest clock it can keep up with, in GHz?",
            4.0,
            0.05,
            "GHz",
            "25 × 10 ps = 250 ps for a signal to cross. 1 / 250 ps = 4 × 10⁹ a second, so 4 GHz. One gate alone could switch 100 billion times a second, but the clock has to wait for the slowest path, not for one gate. A processor's speed is set by its longest chain of logic, which is why the next lesson cares how far a carry has to travel.",
        )
        .hint("The period is 25 × 10 ps. A period of 1 000 ps is 1 GHz.")
        .text(
            "**What you can do now**

- Read switches in series and in parallel as AND and OR, and say what the two transistors of an inverter do.
- Write the truth table of NOT, AND, OR, NAND, NOR and XOR, and count rows (2ⁿ) and functions.
- Build NOT, AND, OR and XOR from NANDs, and rewrite a condition with De Morgan's laws.
- Follow a multiplexer from its select inputs to its output.
- Add gate delays along the longest path and turn the sum into a clock speed.

Next: an adder made of these gates, and why its carry sets the pace.",
        )
}

// What the figures share.

/// A gate's box: how wide and how high.
const GATE_W: f64 = 46.0;
const GATE_H: f64 = 40.0;
/// The radius of the circle that means "inverted".
const BUBBLE: f64 = 4.0;
/// How long one gate takes in the figures, in picoseconds.
const GATE_PS: u32 = 10;

fn bit(on: bool) -> &'static str {
    if on { "1" } else { "0" }
}

/// The class of a wire carrying `on`.
fn wire(on: bool) -> &'static str {
    if on { "lf-live" } else { "lf-wire" }
}

fn bool_of(want: &str) -> Option<bool> {
    match want {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// An input to press: a cell holding 0 or 1, centred on a point, with its
/// name `label_dy` under the centre (negative: above it).
fn input(svg: &mut Svg, id: &str, name: &str, (cx, cy): (f64, f64), label_dy: f64, on: bool) {
    svg.text((cx, cy + label_dy), "lf-mid lf-small lf-muted", name);
    let label = format!("Input {name}, now {}: press to change it", bit(on));
    svg.hit(id, &label, |s| {
        s.rect(
            (cx - 16.0, cy - 15.0, 32.0, 30.0),
            6.0,
            if on { "lf-bit lf-on" } else { "lf-bit" },
        );
        s.text(
            (cx, cy + 7.0),
            if on {
                "lf-mid lf-digit lf-on-ink"
            } else {
                "lf-mid lf-digit"
            },
            bit(on),
        );
    });
}

/// An output: a box holding 0 or 1, with its name above.
fn output(svg: &mut Svg, name: &str, (cx, cy): (f64, f64), on: bool) {
    svg.text((cx, cy - 20.0), "lf-mid lf-small lf-muted", name);
    svg.rect(
        (cx - 16.0, cy - 15.0, 32.0, 30.0),
        6.0,
        if on { "lf-on" } else { "lf-box" },
    );
    svg.text(
        (cx, cy + 7.0),
        if on {
            "lf-mid lf-digit lf-on-ink"
        } else {
            "lf-mid lf-digit"
        },
        bit(on),
    );
}

/// A wire from `from` across to `turn`, up or down, and across to `to`.
fn route(svg: &mut Svg, from: (f64, f64), turn: f64, to: (f64, f64), on: bool) {
    svg.path(
        &format!("M{} {} H{turn} V{} H{}", from.0, from.1, to.1, to.0),
        &format!("lf-none {}", wire(on)),
    );
}

/// The value a gate puts out, written beside its output.
fn value_at(svg: &mut Svg, (x, y): (f64, f64), on: bool) {
    svg.text((x + 4.0, y - 6.0), "lf-small lf-bold", bit(on));
}

/// One of the six gates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    Not,
    And,
    Or,
    Nand,
    Nor,
    Xor,
}

const GATES: [Gate; 6] = [
    Gate::Not,
    Gate::And,
    Gate::Or,
    Gate::Nand,
    Gate::Nor,
    Gate::Xor,
];

impl Gate {
    fn name(self) -> &'static str {
        match self {
            Self::Not => "NOT",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Nand => "NAND",
            Self::Nor => "NOR",
            Self::Xor => "XOR",
        }
    }

    /// Its output column, read as four bits: bit `2a + b` is what it gives
    /// for the inputs `a` and `b`. (NOT reads only `a`.) Every function of
    /// two inputs is one such number, which is why there are sixteen.
    fn table(self) -> u8 {
        match self {
            Self::Not => 0b0011,
            Self::And => 0b1000,
            Self::Or => 0b1110,
            Self::Nand => 0b0111,
            Self::Nor => 0b0001,
            Self::Xor => 0b0110,
        }
    }

    fn out(self, a: bool, b: bool) -> bool {
        self.table() >> (u8::from(a) << 1 | u8::from(b)) & 1 == 1
    }

    fn inputs(self) -> usize {
        if self == Self::Not { 1 } else { 2 }
    }

    /// Whether it is drawn with a circle on its output.
    fn inverts(self) -> bool {
        matches!(self, Self::Not | Self::Nand | Self::Nor)
    }

    /// What is written in its box.
    fn label(self) -> &'static str {
        match self {
            Self::Not => "",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Nand => "NAND",
            Self::Nor => "NOR",
            Self::Xor => "XOR",
        }
    }

    /// When it gives what, in words.
    fn rule(self) -> &'static str {
        match self {
            Self::Not => "the opposite of its input",
            Self::And => "1 only when both inputs are 1",
            Self::Or => "1 when at least one input is 1",
            Self::Nand => "0 only when both inputs are 1",
            Self::Nor => "1 only when both inputs are 0",
            Self::Xor => "1 only when the inputs differ",
        }
    }

    /// Where its inputs arrive, for a gate centred at `cx`.
    fn in_x(cx: f64) -> f64 {
        cx - GATE_W / 2.0
    }

    /// Where its output leaves (past the circle, when it has one).
    fn out_x(self, cx: f64) -> f64 {
        cx + GATE_W / 2.0 + if self.inverts() { 2.0 * BUBBLE } else { 0.0 }
    }

    /// The gate's symbol: a labelled box (a triangle for NOT), with a
    /// circle on the output when it inverts.
    fn draw(self, svg: &mut Svg, (cx, cy): (f64, f64)) {
        let (left, right) = (cx - GATE_W / 2.0, cx + GATE_W / 2.0);
        if self == Self::Not {
            svg.path(
                &format!(
                    "M{left} {} L{right} {cy} L{left} {} Z",
                    cy - GATE_H / 2.0,
                    cy + GATE_H / 2.0
                ),
                "lf-box",
            );
        } else {
            svg.rect((left, cy - GATE_H / 2.0, GATE_W, GATE_H), 8.0, "lf-box");
            svg.text((cx, cy + 4.0), "lf-mid lf-small lf-bold", self.label());
        }
        if self.inverts() {
            svg.circle((right + BUBBLE, cy), BUBBLE, "lf-box");
        }
    }
}

// Switches and a lamp.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Series,
    Parallel,
    /// A p-type and an n-type transistor, worked by one input.
    Inverter,
}

/// Two switches and a lamp, wired in series or in parallel; or the two
/// transistors of a CMOS inverter, which are switches worked by a bit.
#[derive(Clone, Debug)]
pub struct Switches {
    layout: Layout,
    /// Switch A is closed; for the inverter, the input is 1.
    a: bool,
    b: bool,
    /// The owner may change the wiring.
    choose: bool,
}

impl Switches {
    pub fn new(spec: &FigureSpec) -> Self {
        let layout = match spec.text("layout", "series") {
            "parallel" => Layout::Parallel,
            "inverter" => Layout::Inverter,
            _ => Layout::Series,
        };
        let lamp = layout != Layout::Inverter;
        Self {
            layout,
            a: spec.flag("a"),
            b: lamp && spec.flag("b"),
            choose: lamp && !spec.flag("fixed"),
        }
    }

    /// For the inverter: whether the p-type and the n-type are closed.
    fn transistors(&self) -> (bool, bool) {
        (!self.a, self.a)
    }

    /// Whether current reaches the lamp; for the inverter, whether the
    /// output is connected to the supply.
    fn out(&self) -> bool {
        match self.layout {
            Layout::Series => self.a && self.b,
            Layout::Parallel => self.a || self.b,
            Layout::Inverter => self.transistors().0,
        }
    }

    /// How many switches are closed.
    fn closed(&self) -> u32 {
        match self.layout {
            Layout::Inverter => 1,
            _ => u32::from(self.a) + u32::from(self.b),
        }
    }

    fn draw_lamp(&self, svg: &mut Svg) {
        let lit = self.out();
        let class = format!("lf-none {}", wire(lit));
        // The battery, and the way back to it from the lamp.
        svg.path("M350 138 V170 H36 V142", &class);
        svg.rect((22.0, 102.0, 28.0, 40.0), 4.0, "lf-box");
        svg.text((36.0, 118.0), "lf-mid lf-small", "+");
        svg.text((36.0, 136.0), "lf-mid lf-small", "−");
        if self.layout == Layout::Series {
            svg.path("M36 102 V70 H92", &class);
            svg.path("M168 70 H212", &class);
            svg.path("M288 70 H350 V102", &class);
            switch(svg, ("switch:a", "A"), (100.0, 70.0), self.a, lit);
            switch(svg, ("switch:b", "B"), (220.0, 70.0), self.b, lit);
        } else {
            let (via_a, via_b) = (
                format!("lf-none {}", wire(self.a)),
                format!("lf-none {}", wire(self.b)),
            );
            svg.path("M36 102 V70 H90", &class);
            svg.path("M90 70 V42 H142", &via_a);
            svg.path("M218 42 H270 V70", &via_a);
            svg.path("M90 70 V98 H142", &via_b);
            svg.path("M218 98 H270 V70", &via_b);
            svg.path("M270 70 H350 V102", &class);
            svg.circle((90.0, 70.0), 3.0, "lf-dot");
            svg.circle((270.0, 70.0), 3.0, "lf-dot");
            switch(svg, ("switch:a", "A"), (150.0, 42.0), self.a, self.a);
            switch(svg, ("switch:b", "B"), (150.0, 98.0), self.b, self.b);
        }
        svg.circle(
            (350.0, 120.0),
            18.0,
            if lit { "lf-fill-warn" } else { "lf-box" },
        );
        svg.text(
            (350.0, 124.0),
            "lf-mid lf-small lf-bold",
            if lit { "on" } else { "off" },
        );
        svg.text((372.0, 123.0), "lf-tiny lf-muted", "lamp");
        let op = if self.layout == Layout::Series {
            "AND"
        } else {
            "OR"
        };
        svg.text(
            (200.0, 192.0),
            "lf-mid",
            &format!(
                "A {op} B = {} {op} {} = {}",
                bit(self.a),
                bit(self.b),
                bit(lit)
            ),
        );
    }

    fn draw_inverter(&self, svg: &mut Svg) {
        let (up, down) = self.transistors();
        let y = self.out();
        // The two rails.
        svg.line((150.0, 24.0), (290.0, 24.0), "lf-live");
        svg.text((144.0, 28.0), "lf-end lf-small", "supply: 1");
        svg.line((150.0, 206.0), (290.0, 206.0), "lf-wire");
        svg.text((144.0, 210.0), "lf-end lf-small", "ground: 0");
        // The input, to the gate of each transistor.
        let control = format!("lf-none {}", wire(self.a));
        svg.path("M62 115 H120 V75 H196", &control);
        svg.path("M62 115 H120 V155 H206", &control);
        svg.circle((120.0, 115.0), 3.0, "lf-dot");
        svg.circle((200.0, 75.0), BUBBLE, "lf-box");
        svg.line((206.0, 61.0), (206.0, 89.0), "lf-line");
        svg.line((206.0, 141.0), (206.0, 169.0), "lf-line");
        // Supply, the p-type, the output, the n-type, ground.
        svg.line((220.0, 24.0), (220.0, 50.0), "lf-live");
        if up {
            svg.line((220.0, 50.0), (220.0, 100.0), "lf-live");
        } else {
            svg.line((220.0, 50.0), (238.0, 94.0), "lf-wire");
        }
        svg.line((220.0, 100.0), (220.0, 130.0), wire(y));
        if down {
            svg.line((220.0, 130.0), (220.0, 180.0), "lf-wire");
        } else {
            svg.line((220.0, 180.0), (238.0, 136.0), "lf-wire");
        }
        svg.line((220.0, 180.0), (220.0, 206.0), "lf-wire");
        svg.line((220.0, 115.0), (330.0, 115.0), wire(y));
        for at in [50.0, 100.0, 115.0, 130.0, 180.0] {
            svg.circle((220.0, at), 3.0, "lf-dot");
        }
        let state = |closed: bool| if closed { "closed" } else { "open" };
        svg.text(
            (250.0, 64.0),
            "lf-small lf-bold",
            &format!("p-type: {}", state(up)),
        );
        svg.text((250.0, 78.0), "lf-tiny lf-muted", "closes when A = 0");
        svg.text(
            (250.0, 158.0),
            "lf-small lf-bold",
            &format!("n-type: {}", state(down)),
        );
        svg.text((250.0, 172.0), "lf-tiny lf-muted", "closes when A = 1");
        input(svg, "in:a", "A", (46.0, 115.0), -20.0, self.a);
        output(svg, "Y", (346.0, 115.0), y);
    }
}

/// A switch between (`x`, `y`) and 60 units to its right, to press.
/// `live`: current is passing through it.
fn switch(svg: &mut Svg, (id, name): (&str, &str), (x, y): (f64, f64), closed: bool, live: bool) {
    let state = if closed { "closed" } else { "open" };
    let label = format!("Switch {name}, now {state}: press to change it");
    svg.hit(id, &label, |s| {
        s.rect((x - 8.0, y - 26.0, 76.0, 46.0), 6.0, "lf-bit");
        s.line((x - 8.0, y), (x, y), wire(live));
        s.line((x + 60.0, y), (x + 68.0, y), wire(live));
        if closed {
            s.line((x, y), (x + 60.0, y), wire(live));
        } else {
            s.line((x, y), (x + 54.0, y - 18.0), "lf-wire");
        }
        s.circle((x, y), 3.0, "lf-dot");
        s.circle((x + 60.0, y), 3.0, "lf-dot");
        s.text(
            (x + 30.0, y + 15.0),
            "lf-mid lf-small",
            &format!("{name} {state}"),
        );
    });
}

impl Figure for Switches {
    fn size(&self) -> (u32, u32) {
        if self.layout == Layout::Inverter {
            (400, 230)
        } else {
            (400, 200)
        }
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        if self.layout == Layout::Inverter {
            self.draw_inverter(&mut svg);
        } else {
            self.draw_lamp(&mut svg);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        if !self.choose {
            return Vec::new();
        }
        vec![pick(
            "layout",
            "Wiring",
            &["Series", "Parallel"],
            usize::from(self.layout == Layout::Parallel),
        )]
    }

    fn act(&mut self, action: &Action) {
        let lamp = self.layout != Layout::Inverter;
        match (action.hit("switch:"), action.hit("in:")) {
            (Some("a"), _) if lamp => self.a = !self.a,
            (Some("b"), _) if lamp => self.b = !self.b,
            (_, Some("a")) if !lamp => self.a = !self.a,
            _ => {}
        }
        if let Some(layout) = action.picked("layout")
            && self.choose
        {
            self.layout = if layout == 1 {
                Layout::Parallel
            } else {
                Layout::Series
            };
        }
    }

    fn readout(&self) -> String {
        let lit = self.out();
        let state = |closed: bool| if closed { "closed" } else { "open" };
        match self.layout {
            Layout::Series => format!(
                "Switches in series: A is {}, B is {}. {} (A AND B = {}).",
                state(self.a),
                state(self.b),
                if lit {
                    "Current passes through both, so the lamp is on"
                } else {
                    "The one path is broken, so the lamp is off"
                },
                bit(lit)
            ),
            Layout::Parallel => format!(
                "Switches in parallel: A is {}, B is {}. {} (A OR B = {}).",
                state(self.a),
                state(self.b),
                if lit {
                    "Current has a way through, so the lamp is on"
                } else {
                    "Both paths are broken, so the lamp is off"
                },
                bit(lit)
            ),
            Layout::Inverter => {
                let (up, down) = self.transistors();
                format!(
                    "Inverter: the input A is {}, so the p-type transistor is {} and the n-type is {}. The output is connected to {}: Y = {}.",
                    bit(self.a),
                    state(up),
                    state(down),
                    if lit { "the supply" } else { "ground" },
                    bit(lit)
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "lamp" | "out" => bool_of(want) == Some(self.out()),
            "a" => bool_of(want) == Some(self.a),
            "b" => bool_of(want) == Some(self.b),
            "closed" => want.parse() == Ok(self.closed()),
            "layout" => {
                want == match self.layout {
                    Layout::Series => "series",
                    Layout::Parallel => "parallel",
                    Layout::Inverter => "inverter",
                }
            }
            _ => false,
        })
    }
}

// One gate and its truth table.

/// A gate with its inputs to press, and its truth table with the row the
/// inputs are on marked.
#[derive(Clone, Debug)]
pub struct GateTable {
    gate: Gate,
    a: bool,
    b: bool,
    /// The owner may pick another gate.
    choose: bool,
}

impl GateTable {
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("gate", "and");
        Self {
            gate: GATES
                .into_iter()
                .find(|g| g.name().eq_ignore_ascii_case(name))
                .unwrap_or(Gate::And),
            a: spec.flag("a"),
            b: spec.flag("b"),
            choose: !spec.flag("fixed"),
        }
    }

    fn out(&self) -> bool {
        self.gate.out(self.a, self.b)
    }

    /// The row of the table the inputs are on.
    fn row(&self) -> usize {
        if self.gate.inputs() == 1 {
            usize::from(self.a)
        } else {
            usize::from(self.a) << 1 | usize::from(self.b)
        }
    }
}

impl Figure for GateTable {
    fn size(&self) -> (u32, u32) {
        (400, 196)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let gate = self.gate;
        let two = gate.inputs() == 2;
        let y = self.out();
        let (cx, cy) = (140.0, 96.0);
        // The symbol, with its wires.
        if two {
            route(
                &mut svg,
                (46.0, 66.0),
                80.0,
                (Gate::in_x(cx), cy - 10.0),
                self.a,
            );
            route(
                &mut svg,
                (46.0, 126.0),
                80.0,
                (Gate::in_x(cx), cy + 10.0),
                self.b,
            );
        } else {
            svg.line((46.0, cy), (Gate::in_x(cx), cy), wire(self.a));
        }
        svg.line((gate.out_x(cx), cy), (220.0, cy), wire(y));
        gate.draw(&mut svg, (cx, cy));
        if two {
            input(&mut svg, "in:a", "A", (30.0, 66.0), -20.0, self.a);
            input(&mut svg, "in:b", "B", (30.0, 126.0), -20.0, self.b);
        } else {
            input(&mut svg, "in:a", "A", (30.0, cy), -20.0, self.a);
        }
        output(&mut svg, "Y", (236.0, cy), y);
        svg.text(
            (130.0, 180.0),
            "lf-mid lf-small",
            &format!("{}: {}", gate.name(), gate.rule()),
        );
        // The truth table: every row, the current one marked.
        let columns: &[(&str, f64)] = if two {
            &[("A", 296.0), ("B", 326.0), ("Y", 370.0)]
        } else {
            &[("A", 311.0), ("Y", 370.0)]
        };
        for (name, x) in columns {
            svg.text((*x, 30.0), "lf-mid lf-small lf-muted", name);
        }
        svg.line((266.0, 38.0), (392.0, 38.0), "lf-rule");
        let rows = 1_usize << gate.inputs();
        for row in 0..rows {
            let (a, b) = if two {
                (row >> 1 & 1 == 1, row & 1 == 1)
            } else {
                (row == 1, false)
            };
            let here = row == self.row();
            let at = 58.0 + 32.0 * row as f64;
            let mut cells = vec![bit(a)];
            if two {
                cells.push(bit(b));
            }
            cells.push(bit(gate.out(a, b)));
            let label = format!(
                "Row {}: go to these inputs{}",
                cells[..cells.len() - 1].join(" "),
                if here {
                    " (the inputs are here now)"
                } else {
                    ""
                }
            );
            svg.hit(&format!("row:{row}"), &label, |s| {
                s.rect(
                    (266.0, at - 14.0, 126.0, 28.0),
                    6.0,
                    if here {
                        "lf-clear lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                if here {
                    s.text((270.0, at + 4.0), "lf-small lf-accent", "→");
                }
                for (cell, (_, x)) in cells.iter().zip(columns) {
                    s.text(
                        (*x, at + 5.0),
                        if here {
                            "lf-mid lf-mono lf-bold"
                        } else {
                            "lf-mid lf-mono"
                        },
                        cell,
                    );
                }
            });
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        if !self.choose {
            return Vec::new();
        }
        let names = GATES.map(Gate::name);
        let chosen = GATES.iter().position(|g| *g == self.gate).unwrap_or(0);
        vec![pick("gate", "Gate", &names, chosen)]
    }

    fn act(&mut self, action: &Action) {
        match action.hit("in:") {
            Some("a") => self.a = !self.a,
            Some("b") if self.gate.inputs() == 2 => self.b = !self.b,
            _ => {}
        }
        if let Some(row) = action.hit("row:").and_then(|r| r.parse::<usize>().ok())
            && row < 1 << self.gate.inputs()
        {
            if self.gate.inputs() == 2 {
                self.a = row >> 1 & 1 == 1;
                self.b = row & 1 == 1;
            } else {
                self.a = row == 1;
            }
        }
        if let Some(gate) = action.picked("gate")
            && self.choose
        {
            self.gate = GATES[gate.min(GATES.len() - 1)];
        }
    }

    fn readout(&self) -> String {
        let gate = self.gate;
        let inputs = if gate.inputs() == 2 {
            format!("A = {} and B = {} give", bit(self.a), bit(self.b))
        } else {
            format!("A = {} gives", bit(self.a))
        };
        format!(
            "{} gate: {inputs} Y = {}. {} gives {}.",
            gate.name(),
            bit(self.out()),
            gate.name(),
            gate.rule()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gate" => want.eq_ignore_ascii_case(self.gate.name()),
            "a" => bool_of(want) == Some(self.a),
            "b" => bool_of(want) == Some(self.b),
            "out" => bool_of(want) == Some(self.out()),
            _ => false,
        })
    }
}

// The common gates, from NANDs alone.

/// Where a NAND's input comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Src {
    A,
    B,
    /// The output of an earlier NAND of the same circuit.
    N(usize),
}

/// One NAND of a circuit: where its upper and lower inputs come from, and
/// where its centre is drawn.
#[derive(Clone, Copy, Debug)]
struct Nand {
    from: (Src, Src),
    at: (f64, f64),
}

const fn nand(upper: Src, lower: Src, at: (f64, f64)) -> Nand {
    Nand {
        from: (upper, lower),
        at,
    }
}

const NOT_NANDS: [Nand; 1] = [nand(Src::A, Src::A, (200.0, 110.0))];
const AND_NANDS: [Nand; 2] = [
    nand(Src::A, Src::B, (140.0, 110.0)),
    nand(Src::N(0), Src::N(0), (270.0, 110.0)),
];
const OR_NANDS: [Nand; 3] = [
    nand(Src::A, Src::A, (150.0, 50.0)),
    nand(Src::B, Src::B, (150.0, 170.0)),
    nand(Src::N(0), Src::N(1), (280.0, 110.0)),
];
const XOR_NANDS: [Nand; 4] = [
    nand(Src::A, Src::B, (123.0, 110.0)),
    nand(Src::A, Src::N(0), (223.0, 60.0)),
    nand(Src::N(0), Src::B, (223.0, 160.0)),
    nand(Src::N(1), Src::N(2), (319.0, 110.0)),
];

/// A gate that can be built from NANDs here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Built {
    Not,
    And,
    Or,
    Xor,
}

const BUILT: [Built; 4] = [Built::Not, Built::And, Built::Or, Built::Xor];

impl Built {
    /// The gate it stands in for.
    fn gate(self) -> Gate {
        match self {
            Self::Not => Gate::Not,
            Self::And => Gate::And,
            Self::Or => Gate::Or,
            Self::Xor => Gate::Xor,
        }
    }

    /// Its NANDs, each reading only the inputs and the NANDs before it.
    fn nands(self) -> &'static [Nand] {
        match self {
            Self::Not => &NOT_NANDS,
            Self::And => &AND_NANDS,
            Self::Or => &OR_NANDS,
            Self::Xor => &XOR_NANDS,
        }
    }

    fn inputs(self) -> usize {
        self.gate().inputs()
    }

    /// The height at which A and B are drawn.
    fn input_ys(self) -> (f64, f64) {
        if self == Self::Not {
            (110.0, 110.0)
        } else {
            (50.0, 170.0)
        }
    }

    /// What every NAND puts out, in order, for the inputs `a` and `b`.
    fn run(self, a: bool, b: bool) -> Vec<bool> {
        let mut out: Vec<bool> = Vec::new();
        for nand in self.nands() {
            let read = |src: Src| match src {
                Src::A => a,
                Src::B => b,
                Src::N(i) => out[i],
            };
            let value = !(read(nand.from.0) && read(nand.from.1));
            out.push(value);
        }
        out
    }

    /// How many gate delays after the inputs each NAND's output settles:
    /// one more than the later of its two inputs.
    fn depths(self) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        for nand in self.nands() {
            let read = |src: Src| match src {
                Src::A | Src::B => 0,
                Src::N(i) => out[i],
            };
            let depth = 1 + read(nand.from.0).max(read(nand.from.1));
            out.push(depth);
        }
        out
    }
}

/// NOT, AND, OR or XOR built only from NANDs, with the value on every
/// wire, and when each wire settles.
#[derive(Clone, Debug)]
pub struct NandBuild {
    built: Built,
    a: bool,
    b: bool,
    /// Show when each NAND's output settles.
    times: bool,
    /// The owner may pick what is built.
    choose: bool,
}

impl NandBuild {
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("circuit", "not");
        Self {
            built: BUILT
                .into_iter()
                .find(|b| b.gate().name().eq_ignore_ascii_case(name))
                .unwrap_or(Built::Not),
            a: spec.flag("a"),
            b: spec.flag("b"),
            times: spec.flag("times"),
            choose: !spec.flag("fixed"),
        }
    }

    fn values(&self) -> Vec<bool> {
        self.built.run(self.a, self.b)
    }

    fn out(&self) -> bool {
        self.values().last().copied().unwrap_or(false)
    }

    /// The gates on the longest path from an input to the output.
    fn longest(&self) -> u32 {
        self.built.depths().last().copied().unwrap_or(0)
    }

    fn row(&self) -> usize {
        if self.built.inputs() == 1 {
            usize::from(self.a)
        } else {
            usize::from(self.a) << 1 | usize::from(self.b)
        }
    }

    fn plural(count: usize) -> &'static str {
        if count == 1 { "NAND" } else { "NANDs" }
    }
}

impl Figure for NandBuild {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let nands = self.built.nands();
        let values = self.values();
        let depths = self.built.depths();
        let two = self.built.inputs() == 2;
        let (ya, yb) = self.built.input_ys();
        let start = |src: Src| match src {
            Src::A => (40.0, ya),
            Src::B => (40.0, yb),
            Src::N(i) => (Gate::Nand.out_x(nands[i].at.0), nands[i].at.1),
        };
        let value = |src: Src| match src {
            Src::A => self.a,
            Src::B => self.b,
            Src::N(i) => values[i],
        };
        let uses = |src: Src| {
            nands
                .iter()
                .flat_map(|n| [n.from.0, n.from.1])
                .filter(|s| *s == src)
                .count()
        };
        // The wires first, so the gates sit on top of their ends.
        let mut joints = Vec::new();
        for nand in nands {
            for (src, dy) in [(nand.from.0, -10.0), (nand.from.1, 10.0)] {
                let from = start(src);
                let to = (Gate::in_x(nand.at.0), nand.at.1 + dy);
                let turn = match src {
                    Src::N(_) => (from.0 + to.0) / 2.0,
                    _ => 70.0,
                };
                route(&mut svg, from, turn, to, value(src));
                if uses(src) > 1 {
                    joints.push((turn, from.1));
                }
            }
        }
        for joint in joints {
            svg.circle(joint, 3.0, "lf-dot");
        }
        let last = nands.len() - 1;
        let end = start(Src::N(last));
        let y = values[last];
        svg.line(end, (362.0, end.1), wire(y));
        for (i, nand) in nands.iter().enumerate() {
            let (cx, cy) = nand.at;
            Gate::Nand.draw(&mut svg, nand.at);
            svg.text(
                (cx, cy - GATE_H / 2.0 - 5.0),
                "lf-mid lf-small lf-muted",
                &format!("N{}", i + 1),
            );
            if i < last {
                value_at(&mut svg, start(Src::N(i)), values[i]);
            }
            if self.times {
                svg.text(
                    (cx, cy + GATE_H / 2.0 + 13.0),
                    "lf-mid lf-small",
                    &format!("{} ps", depths[i] * GATE_PS),
                );
            }
        }
        input(&mut svg, "in:a", "A", (24.0, ya), -20.0, self.a);
        if two {
            input(&mut svg, "in:b", "B", (24.0, yb), -20.0, self.b);
        }
        output(&mut svg, "Y", (378.0, end.1), y);
        let title = format!(
            "{} from {} {}",
            self.built.gate().name(),
            nands.len(),
            Self::plural(nands.len())
        );
        svg.text((8.0, 12.0), "lf-small lf-muted", &title);
        if self.times {
            svg.text(
                (392.0, 12.0),
                "lf-end lf-small lf-muted",
                &format!(
                    "longest path: {} × {GATE_PS} ps = {} ps",
                    self.longest(),
                    self.longest() * GATE_PS
                ),
            );
        }
        // The circuit's whole truth table, worked out through its NANDs.
        svg.text(
            (8.0, 237.0),
            "lf-small lf-muted",
            if two { "A B → Y" } else { "A → Y" },
        );
        for row in 0..1_usize << self.built.inputs() {
            let (a, b) = if two {
                (row >> 1 & 1 == 1, row & 1 == 1)
            } else {
                (row == 1, false)
            };
            let gives = self.built.run(a, b)[last];
            let cell = if two {
                format!("{} {} → {}", bit(a), bit(b), bit(gives))
            } else {
                format!("{} → {}", bit(a), bit(gives))
            };
            let here = row == self.row();
            let x = 76.0 + 80.0 * row as f64;
            let label = format!(
                "Row {cell}: go to these inputs{}",
                if here {
                    " (the inputs are here now)"
                } else {
                    ""
                }
            );
            svg.hit(&format!("row:{row}"), &label, |s| {
                s.rect(
                    (x, 220.0, 74.0, 26.0),
                    6.0,
                    if here { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text(
                    (x + 37.0, 237.0),
                    if here {
                        "lf-mid lf-mono lf-small lf-bold"
                    } else {
                        "lf-mid lf-mono lf-small lf-muted"
                    },
                    &cell,
                );
            });
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls = Vec::new();
        if self.choose {
            let names = BUILT.map(|b| b.gate().name());
            let chosen = BUILT.iter().position(|b| *b == self.built).unwrap_or(0);
            controls.push(pick("circuit", "Build", &names, chosen));
        }
        controls.push(toggle("times", "Show when each wire settles", self.times));
        controls
    }

    fn act(&mut self, action: &Action) {
        let two = self.built.inputs() == 2;
        match action.hit("in:") {
            Some("a") => self.a = !self.a,
            Some("b") if two => self.b = !self.b,
            _ => {}
        }
        if let Some(row) = action.hit("row:").and_then(|r| r.parse::<usize>().ok())
            && row < 1 << self.built.inputs()
        {
            if two {
                self.a = row >> 1 & 1 == 1;
                self.b = row & 1 == 1;
            } else {
                self.a = row == 1;
            }
        }
        if let Some(built) = action.picked("circuit")
            && self.choose
        {
            self.built = BUILT[built.min(BUILT.len() - 1)];
        }
        if action.pressed() == Some("times") {
            self.times = !self.times;
        }
    }

    fn readout(&self) -> String {
        let values = self.values();
        let count = values.len();
        let inputs = if self.built.inputs() == 2 {
            format!("A = {}, B = {}", bit(self.a), bit(self.b))
        } else {
            format!("A = {}", bit(self.a))
        };
        let wires: Vec<String> = values
            .iter()
            .enumerate()
            .map(|(i, v)| format!("N{} = {}", i + 1, bit(*v)))
            .collect();
        let mut out = format!(
            "{} from {count} {}: {inputs}. {}, so Y = {}.",
            self.built.gate().name(),
            Self::plural(count),
            wires.join(", "),
            bit(self.out())
        );
        if self.times {
            let longest = self.longest();
            out.push_str(&format!(
                " The longest path is {longest} {}: at {GATE_PS} ps each, Y settles after {} ps.",
                Self::plural(longest as usize),
                longest * GATE_PS
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let values = self.values();
        all_wanted(goal, |key, want| match key {
            "circuit" => want.eq_ignore_ascii_case(self.built.gate().name()),
            "a" => bool_of(want) == Some(self.a),
            "b" => bool_of(want) == Some(self.b),
            "out" => bool_of(want) == Some(self.out()),
            "times" => bool_of(want) == Some(self.times),
            "gates" => want.parse() == Ok(values.len()),
            _ => key
                .strip_prefix('n')
                .and_then(|n| n.parse::<usize>().ok())
                .and_then(|n| values.get(n.checked_sub(1)?))
                .is_some_and(|v| bool_of(want) == Some(*v)),
        })
    }
}

// A multiplexer.

/// The wires inside a 2-to-1 multiplexer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MuxWires {
    not_s: bool,
    and0: bool,
    and1: bool,
    y: bool,
}

/// A multiplexer: the select inputs choose which data input reaches the
/// output. With two inputs its gates are drawn; with four, the path.
#[derive(Clone, Debug)]
pub struct Mux {
    /// Four data inputs and two select bits, in place of two and one.
    four: bool,
    /// The data inputs: bit `i` is D`i`.
    data: u8,
    /// The select inputs, as the number they spell.
    sel: u8,
}

impl Mux {
    pub fn new(spec: &FigureSpec) -> Self {
        let four = spec.whole("inputs", 2) == 4;
        let count = if four { 4 } else { 2 };
        Self {
            four,
            data: u8::try_from(spec.whole("data", 0).rem_euclid(1 << count)).unwrap_or(0),
            sel: u8::try_from(spec.whole("sel", 0).rem_euclid(count)).unwrap_or(0),
        }
    }

    fn count(&self) -> u8 {
        if self.four { 4 } else { 2 }
    }

    fn d(&self, i: u8) -> bool {
        self.data >> i & 1 == 1
    }

    fn s(&self, i: u8) -> bool {
        self.sel >> i & 1 == 1
    }

    /// The 2-to-1 multiplexer, gate by gate.
    fn wires(&self) -> MuxWires {
        let s = self.s(0);
        let not_s = !s;
        let and0 = self.d(0) && not_s;
        let and1 = self.d(1) && s;
        MuxWires {
            not_s,
            and0,
            and1,
            y: and0 || and1,
        }
    }

    fn out(&self) -> bool {
        if self.four {
            self.d(self.sel)
        } else {
            self.wires().y
        }
    }

    fn draw_two(&self, svg: &mut Svg) {
        let w = self.wires();
        let s = self.s(0);
        let (not, and0, and1, or) = ((125.0, 95.0), (223.0, 60.0), (223.0, 180.0), (319.0, 120.0));
        // Wires: the data, the select and its opposite, then the two ANDs.
        route(
            svg,
            (40.0, 50.0),
            70.0,
            (Gate::in_x(and0.0), 50.0),
            self.d(0),
        );
        route(
            svg,
            (40.0, 190.0),
            70.0,
            (Gate::in_x(and1.0), 190.0),
            self.d(1),
        );
        route(svg, (40.0, 120.0), 70.0, (Gate::in_x(not.0), not.1), s);
        route(svg, (40.0, 120.0), 70.0, (Gate::in_x(and1.0), 170.0), s);
        svg.circle((70.0, 120.0), 3.0, "lf-dot");
        let from = (Gate::Not.out_x(not.0), not.1);
        route(svg, from, 178.0, (Gate::in_x(and0.0), 70.0), w.not_s);
        let from = (Gate::And.out_x(and0.0), and0.1);
        route(svg, from, 271.0, (Gate::in_x(or.0), or.1 - 10.0), w.and0);
        let from = (Gate::And.out_x(and1.0), and1.1);
        route(svg, from, 271.0, (Gate::in_x(or.0), or.1 + 10.0), w.and1);
        svg.line((Gate::Or.out_x(or.0), or.1), (362.0, or.1), wire(w.y));
        Gate::Not.draw(svg, not);
        Gate::And.draw(svg, and0);
        Gate::And.draw(svg, and1);
        Gate::Or.draw(svg, or);
        svg.text((not.0, not.1 + 33.0), "lf-mid lf-small lf-muted", "NOT");
        value_at(svg, (Gate::Not.out_x(not.0), not.1), w.not_s);
        value_at(svg, (Gate::And.out_x(and0.0), and0.1), w.and0);
        value_at(svg, (Gate::And.out_x(and1.0), and1.1), w.and1);
        // Which AND the select has opened.
        let passes = |open: bool, name: &str| {
            if open {
                format!("open: passes {name}")
            } else {
                "blocked: gives 0".to_owned()
            }
        };
        svg.text(
            (and0.0, and0.1 - 26.0),
            "lf-mid lf-small",
            &passes(w.not_s, "D0"),
        );
        svg.text((and1.0, and1.1 + 33.0), "lf-mid lf-small", &passes(s, "D1"));
        input(svg, "d:0", "D0", (24.0, 50.0), -20.0, self.d(0));
        input(svg, "s:0", "S", (24.0, 120.0), -20.0, s);
        input(svg, "d:1", "D1", (24.0, 190.0), -20.0, self.d(1));
        output(svg, "Y", (378.0, or.1), w.y);
    }

    fn draw_four(&self, svg: &mut Svg) {
        let y = self.out();
        let at = |i: u8| 40.0 + 48.0 * f64::from(i);
        svg.path("M180 16 L260 58 V166 L180 208 Z", "lf-box");
        for i in 0..4 {
            svg.line((40.0, at(i)), (180.0, at(i)), wire(self.d(i)));
            svg.text(
                (174.0, at(i) - 5.0),
                "lf-end lf-small lf-muted",
                &i.to_string(),
            );
            // Inside: only the chosen input is joined to the output.
            svg.line(
                (180.0, at(i)),
                (260.0, 112.0),
                if i == self.sel {
                    "lf-accent-line"
                } else {
                    "lf-rule lf-dash"
                },
            );
        }
        svg.line((260.0, 112.0), (346.0, 112.0), wire(y));
        svg.text(
            (303.0, 104.0),
            "lf-mid lf-small lf-bold",
            &format!("D{} passes", self.sel),
        );
        svg.line((200.0, 235.0), (200.0, 197.5), wire(self.s(1)));
        svg.line((240.0, 235.0), (240.0, 176.5), wire(self.s(0)));
        svg.text(
            (264.0, 255.0),
            "lf-small",
            &format!(
                "S1 S0 = {}{} → input {}",
                bit(self.s(1)),
                bit(self.s(0)),
                self.sel
            ),
        );
        for i in 0..4 {
            input(
                svg,
                &format!("d:{i}"),
                &format!("D{i}"),
                (24.0, at(i)),
                -20.0,
                self.d(i),
            );
        }
        input(svg, "s:1", "S1", (200.0, 250.0), 28.0, self.s(1));
        input(svg, "s:0", "S0", (240.0, 250.0), 28.0, self.s(0));
        output(svg, "Y", (362.0, 112.0), y);
    }
}

impl Figure for Mux {
    fn size(&self) -> (u32, u32) {
        if self.four { (400, 286) } else { (400, 226) }
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        if self.four {
            self.draw_four(&mut svg);
        } else {
            self.draw_two(&mut svg);
        }
        svg.done()
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("d:").and_then(|i| i.parse::<u8>().ok())
            && i < self.count()
        {
            self.data ^= 1 << i;
        }
        if let Some(i) = action.hit("s:").and_then(|i| i.parse::<u8>().ok())
            && 1 << i < self.count()
        {
            self.sel ^= 1 << i;
        }
    }

    fn readout(&self) -> String {
        let y = bit(self.out());
        let sel = self.sel;
        if self.four {
            format!(
                "S1 S0 = {}{}, which is {sel} in binary, so D{sel} passes: Y = D{sel} = {y}. The other three data inputs are ignored.",
                bit(self.s(1)),
                bit(self.s(0))
            )
        } else {
            let other = 1 - sel;
            format!(
                "S = {sel}: the AND for D{sel} is open and the AND for D{other} is blocked, so Y = D{sel} = {y}. D{other} = {} is ignored.",
                bit(self.d(other))
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sel" => want.parse() == Ok(self.sel),
            "out" => bool_of(want) == Some(self.out()),
            "data" => want.parse() == Ok(self.data),
            "ones" => want.parse() == Ok(self.data.count_ones()),
            _ => key
                .strip_prefix('d')
                .and_then(|i| i.parse::<u8>().ok())
                .filter(|i| *i < self.count())
                .is_some_and(|i| bool_of(want) == Some(self.d(i))),
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    const BOTH: [bool; 2] = [false, true];

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn pick_of(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// What Rust's own operators say a gate gives.
    fn rust_says(gate: Gate, a: bool, b: bool) -> bool {
        match gate {
            Gate::Not => !a,
            Gate::And => a & b,
            Gate::Or => a | b,
            Gate::Nand => !(a & b),
            Gate::Nor => !(a | b),
            Gate::Xor => a ^ b,
        }
    }

    fn lesson() -> Lesson {
        lessons().remove(0)
    }

    /// The question `key` of the lesson.
    fn question(key: &str) -> learn_types::Question {
        let id = format!("bits.gates.{key}");
        lesson()
            .questions()
            .find(|q| q.id == id)
            .cloned()
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The figure and the goal of the goal question `key`.
    fn goal(key: &str) -> (Box<dyn Figure>, String) {
        let q = question(key);
        let Answer::Goal { goal } = q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.expect("a goal has a figure");
        let figure = figure(&spec).expect("the goal's figure exists");
        assert!(!figure.reached(&goal), "{key} holds before a move");
        (figure, goal)
    }

    fn number(key: &str) -> f64 {
        match question(key).answer {
            Answer::Number { value, .. } => value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// A number written in an element of a drawing (0 when it is not).
    fn attr(element: &str, name: &str) -> f64 {
        element
            .split(&format!(" {name}=\""))
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .and_then(|value| value.parse().ok())
            .unwrap_or(0.0)
    }

    /// Checks that everything `spec` draws lies inside the figure's own
    /// size. A text's width is an estimate from its length and its class.
    fn assert_inside(spec: &FigureSpec) {
        let f = figure(spec).unwrap_or_else(|| panic!("no figure {}", spec.id));
        let (w, h) = f.size();
        let (w, h) = (f64::from(w), f64::from(h));
        assert!(w <= 400.0 && h <= 340.0, "{spec:?} is {w} × {h}");
        let drawn = f.draw();
        let check = |x: f64, y: f64, what: &str| {
            assert!(
                (0.0..=w).contains(&x) && (0.0..=h).contains(&y),
                "{spec:?}: ({x}, {y}) is outside {w} × {h} in <{what}"
            );
        };
        for element in drawn.split('<').filter(|e| !e.starts_with('/')) {
            let n = |name: &str| attr(element, name);
            if element.starts_with("rect") {
                check(n("x"), n("y"), element);
                check(n("x") + n("width"), n("y") + n("height"), element);
            } else if element.starts_with("circle") {
                check(n("cx") - n("r"), n("cy") - n("r"), element);
                check(n("cx") + n("r"), n("cy") + n("r"), element);
            } else if element.starts_with("line") {
                check(n("x1"), n("y1"), element);
                check(n("x2"), n("y2"), element);
            } else if element.starts_with("text") {
                let (tag, words) = element.split_once('>').unwrap_or((element, ""));
                let has = |class: &str| tag.contains(class);
                let size = match () {
                    () if has("lf-tiny") => 9.5,
                    () if has("lf-small") => 11.0,
                    () if has("lf-big") => 17.0,
                    () if has("lf-digit") => 20.0,
                    () => 13.0,
                };
                let wide = if has("lf-mono") || has("lf-digit") {
                    0.62
                } else {
                    0.56
                };
                let width = words.chars().count() as f64 * size * wide;
                let left = match () {
                    () if has("lf-mid") => n("x") - width / 2.0,
                    () if has("lf-end") => n("x") - width,
                    () => n("x"),
                };
                check(left, n("y") - size * 0.8, element);
                check(left + width, n("y") + size * 0.25, element);
            } else if element.starts_with("path") {
                let d = element.split(" d=\"").nth(1).unwrap_or("");
                let d = d.split('"').next().unwrap_or("");
                let mut rest = d;
                let mut at = (0.0, 0.0);
                while let Some(command) = rest.chars().next() {
                    let tail = &rest[command.len_utf8()..];
                    let end = tail
                        .find(|c: char| c.is_ascii_alphabetic())
                        .unwrap_or(tail.len());
                    let numbers: Vec<f64> = tail[..end]
                        .split_whitespace()
                        .filter_map(|n| n.parse().ok())
                        .collect();
                    match (command, numbers.as_slice()) {
                        ('M' | 'L', [x, y]) => at = (*x, *y),
                        ('H', [x]) => at.0 = *x,
                        ('V', [y]) => at.1 = *y,
                        ('Z', []) => {}
                        other => panic!("a path this test cannot read: {other:?} in {d}"),
                    }
                    check(at.0, at.1, element);
                    rest = &tail[end..];
                }
            }
        }
    }

    #[test]
    fn every_drawing_stays_in_its_frame() {
        let mut specs = Vec::new();
        for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            for layout in ["series", "parallel", "inverter"] {
                specs.push(
                    fig("gate-switches")
                        .set("layout", layout)
                        .set("a", a)
                        .set("b", b),
                );
            }
            for gate in GATES {
                specs.push(
                    fig("gate-table")
                        .set("gate", gate.name().to_lowercase())
                        .set("a", a)
                        .set("b", b),
                );
            }
            for built in BUILT {
                specs.push(
                    fig("gate-nand")
                        .set("circuit", built.gate().name().to_lowercase())
                        .set("times", 1)
                        .set("a", a)
                        .set("b", b),
                );
            }
        }
        for sel in 0..4 {
            specs.push(fig("gate-mux").set("data", 3 - sel).set("sel", sel % 2));
            specs.push(
                fig("gate-mux")
                    .set("inputs", 4)
                    .set("data", 15)
                    .set("sel", sel),
            );
        }
        for spec in &specs {
            assert_inside(spec);
        }
    }

    #[test]
    fn every_gate_agrees_with_rust() {
        for gate in GATES {
            for a in BOTH {
                for b in BOTH {
                    assert_eq!(gate.out(a, b), rust_says(gate, a, b), "{gate:?} {a} {b}");
                }
            }
        }
        // Six of the sixteen functions of two inputs, each its own.
        let mut tables: Vec<u8> = GATES.iter().map(|g| g.table()).collect();
        tables.sort_unstable();
        tables.dedup();
        assert_eq!(tables.len(), 6);
        assert!(tables.iter().all(|t| *t < 16));
        assert_eq!(2_u32.pow(2_u32.pow(2)), 16);
    }

    #[test]
    fn switches_in_series_are_and_and_in_parallel_or() {
        for a in BOTH {
            for b in BOTH {
                let spec = |layout: &str| {
                    fig("gate-switches")
                        .set("layout", layout)
                        .set("a", u8::from(a))
                        .set("b", u8::from(b))
                };
                let series = Switches::new(&spec("series"));
                assert_eq!(series.out(), a && b);
                assert!(series.reached(&format!("lamp={}", u8::from(a && b))));
                let parallel = Switches::new(&spec("parallel"));
                assert_eq!(parallel.out(), a || b);
                assert!(parallel.reached(&format!(
                    "layout=parallel&closed={}",
                    u8::from(a) + u8::from(b)
                )));
            }
        }
        let mut s = Switches::new(&fig("gate-switches"));
        assert!(s.readout().contains("the lamp is off"));
        s.act(&hit("switch:a"));
        s.act(&hit("switch:b"));
        assert!(s.reached("lamp=1&closed=2&layout=series"));
        assert!(s.readout().contains("the lamp is on"));
        let drawn = s.draw();
        assert!(
            drawn.contains(r#"data-hit="switch:a""#) && drawn.contains(r#"data-hit="switch:b""#)
        );
        assert!(drawn.contains("A AND B = 1 AND 1 = 1") && drawn.contains("A closed"));
        s.act(&pick_of("layout", 1));
        s.act(&hit("switch:a"));
        assert!(s.reached("lamp=1&closed=1"));
        assert!(s.draw().contains("A OR B = 0 OR 1 = 1"));
        // A fixed figure keeps its wiring and shows no control.
        let mut fixed = Switches::new(&fig("gate-switches").set("fixed", 1));
        assert!(fixed.controls().is_empty());
        fixed.act(&pick_of("layout", 1));
        assert!(fixed.reached("layout=series"));
    }

    #[test]
    fn an_inverter_closes_one_transistor_at_a_time() {
        let mut inv = Switches::new(&fig("gate-switches").set("layout", "inverter"));
        assert!(inv.controls().is_empty());
        for _ in 0..2 {
            let (up, down) = inv.transistors();
            assert!(up != down, "exactly one is closed");
            assert_eq!(inv.out(), !inv.a);
            assert!(inv.reached("closed=1&layout=inverter"));
            inv.act(&hit("in:a"));
        }
        assert!(inv.reached("a=0&out=1"));
        assert!(inv.readout().contains("connected to the supply: Y = 1"));
        inv.act(&hit("in:a"));
        assert!(inv.reached("a=1&out=0"));
        assert!(inv.readout().contains("connected to ground: Y = 0"));
        let drawn = inv.draw();
        assert!(drawn.contains("p-type: open") && drawn.contains("n-type: closed"));
        assert!(drawn.contains(r#"data-hit="in:a""#));
        // The lamp's switches are not there to press.
        inv.act(&hit("switch:a"));
        assert!(inv.reached("a=1"));
    }

    #[test]
    fn a_gate_table_marks_its_row() {
        for (at, gate) in GATES.into_iter().enumerate() {
            let mut t = GateTable::new(&fig("gate-table"));
            t.act(&pick_of("gate", at));
            assert!(t.reached(&format!("gate={}", gate.name().to_lowercase())));
            for row in 0..1_usize << gate.inputs() {
                t.act(&hit(&format!("row:{row}")));
                assert_eq!(t.row(), row);
                assert_eq!(t.out(), rust_says(gate, t.a, t.b), "{gate:?} row {row}");
                assert!(t.readout().contains(&format!("Y = {}", bit(t.out()))));
            }
            let drawn = t.draw();
            assert_eq!(drawn.matches("data-hit=\"row:").count(), 1 << gate.inputs());
            assert_eq!(drawn.matches("lf-chosen").count(), 1);
            assert_eq!(drawn.contains(r#"data-hit="in:b""#), gate.inputs() == 2);
            assert_eq!(drawn.contains("<circle"), gate.inverts());
        }
        // NAND gives 0 on one row only, and it can be reached by pressing.
        let mut t = GateTable::new(&fig("gate-table"));
        assert!(t.reached("gate=and&out=0") && !t.reached("gate=nand&out=0"));
        t.act(&pick_of("gate", 3));
        assert!(t.reached("gate=nand&out=1"));
        t.act(&hit("in:a"));
        t.act(&hit("in:b"));
        assert!(t.reached("gate=nand&out=0&a=1&b=1"), "{}", t.readout());
        let fixed = GateTable::new(&fig("gate-table").set("gate", "xor").set("fixed", 1));
        assert!(fixed.controls().is_empty() && fixed.reached("gate=xor"));
    }

    #[test]
    fn nands_build_every_gate() {
        let sizes = [
            (Built::Not, 1, 1),
            (Built::And, 2, 2),
            (Built::Or, 3, 2),
            (Built::Xor, 4, 3),
        ];
        for (built, count, longest) in sizes {
            assert_eq!(built.nands().len(), count, "{built:?}");
            assert_eq!(built.depths().last(), Some(&longest), "{built:?}");
            for a in BOTH {
                for b in BOTH {
                    let values = built.run(a, b);
                    assert_eq!(
                        values.last(),
                        Some(&rust_says(built.gate(), a, b)),
                        "{built:?} {a} {b}"
                    );
                    // Each NAND reads only what comes before it, and is a NAND.
                    for (i, nand) in built.nands().iter().enumerate() {
                        let read = |src: Src| match src {
                            Src::A => a,
                            Src::B => b,
                            Src::N(n) => {
                                assert!(n < i);
                                values[n]
                            }
                        };
                        assert_eq!(values[i], !(read(nand.from.0) & read(nand.from.1)));
                    }
                }
            }
        }
    }

    #[test]
    fn a_nand_circuit_shows_its_wires() {
        let mut n = NandBuild::new(&fig("gate-nand"));
        assert!(n.reached("circuit=not&out=1&n1=1&gates=1"));
        assert!(!n.reached("n2=1"), "NOT has one NAND");
        n.act(&hit("in:b"));
        assert!(n.reached("b=0"), "NOT has no B to press");
        n.act(&pick_of("circuit", 3));
        assert!(n.reached("circuit=xor&out=0&gates=4"));
        n.act(&hit("in:a"));
        assert!(
            n.reached("circuit=xor&n1=1&n2=0&n3=1&n4=1&out=1"),
            "{}",
            n.readout()
        );
        assert_eq!(
            n.readout(),
            "XOR from 4 NANDs: A = 1, B = 0. N1 = 1, N2 = 0, N3 = 1, N4 = 1, so Y = 1."
        );
        n.act(&hit("row:3"));
        assert!(n.reached("a=1&b=1&n1=0&out=0"));
        let drawn = n.draw();
        assert_eq!(drawn.matches("data-hit=\"row:").count(), 4);
        assert!(drawn.contains("XOR from 4 NANDs") && drawn.contains("1 1 → 0"));
        assert!(
            drawn.contains("0 1 → 1") && drawn.contains("1 0 → 1") && drawn.contains("0 0 → 0")
        );
        assert!(!drawn.contains(" ps"));
        n.act(&Action::Press("times".to_owned()));
        assert!(n.reached("times=1"));
        let drawn = n.draw();
        assert!(drawn.contains("10 ps") && drawn.contains("20 ps") && drawn.contains("30 ps"));
        assert!(drawn.contains("longest path: 3 × 10 ps = 30 ps"));
        assert!(
            n.readout()
                .ends_with("The longest path is 3 NANDs: at 10 ps each, Y settles after 30 ps.")
        );
        let fixed = NandBuild::new(&fig("gate-nand").set("circuit", "or").set("fixed", 1));
        assert_eq!(fixed.controls().len(), 1);
        assert!(fixed.readout().starts_with("OR from 3 NANDs"));
    }

    #[test]
    fn a_multiplexer_passes_the_chosen_input() {
        // Two inputs: the gates give what an `if` gives.
        for data in 0..4_u8 {
            for sel in 0..2_u8 {
                let m = Mux::new(&fig("gate-mux").set("data", data).set("sel", sel));
                let (d0, d1, s) = (data & 1 == 1, data & 2 == 2, sel == 1);
                assert_eq!(m.out(), if s { d1 } else { d0 });
                assert_eq!(m.out(), (d0 & !s) | (d1 & s));
                assert!(m.reached(&format!("sel={sel}&data={data}")));
            }
        }
        // Four inputs: the select is the number of the input that passes.
        for data in 0..16_u8 {
            for sel in 0..4_u8 {
                let m = Mux::new(
                    &fig("gate-mux")
                        .set("inputs", 4)
                        .set("data", data)
                        .set("sel", sel),
                );
                assert_eq!(m.out(), data >> sel & 1 == 1);
                assert!(m.readout().contains(&format!("D{sel} passes")));
            }
        }
        let mut m = Mux::new(&fig("gate-mux"));
        assert!(m.reached("out=0&sel=0&ones=0"));
        m.act(&hit("d:1"));
        assert!(m.reached("out=0&d1=1&d0=0"), "D1 is not chosen yet");
        m.act(&hit("s:0"));
        assert!(m.reached("out=1&sel=1"));
        assert!(m.readout().starts_with("S = 1: the AND for D1 is open"));
        let drawn = m.draw();
        assert!(drawn.contains("open: passes D1") && drawn.contains("blocked: gives 0"));
        for id in ["d:0", "d:1", "s:0"] {
            assert!(drawn.contains(&format!(r#"data-hit="{id}""#)), "{id}");
        }
        // A press on what is not there changes nothing.
        m.act(&hit("d:2"));
        m.act(&hit("s:1"));
        assert!(m.reached("data=2&sel=1"));
        let four = Mux::new(&fig("gate-mux").set("inputs", 4).set("sel", 2));
        let drawn = four.draw();
        assert!(drawn.contains("S1 S0 = 10 → input 2") && drawn.contains("D2 passes"));
        assert_eq!(drawn.matches("lf-accent-line").count(), 1);
        assert_eq!(drawn.matches("data-hit=").count(), 6);
    }

    #[test]
    fn every_goal_can_be_reached() {
        let (mut lamp, wanted) = goal("onelamp");
        lamp.act(&hit("switch:a"));
        assert!(!lamp.reached(&wanted), "one switch is not enough in series");
        lamp.act(&pick_of("layout", 1));
        assert!(lamp.reached(&wanted), "{}", lamp.readout());

        let (mut xor, wanted) = goal("xorn2");
        xor.act(&pick_of("circuit", 3));
        assert!(!xor.reached(&wanted));
        xor.act(&hit("in:a"));
        assert!(xor.reached(&wanted), "{}", xor.readout());
        xor.act(&hit("in:b"));
        assert!(!xor.reached(&wanted), "only A = 1, B = 0 gives N2 = 0");

        let (mut mux, wanted) = goal("muxzero");
        mux.act(&hit("s:1"));
        assert!(mux.reached(&wanted), "{}", mux.readout());
        mux.act(&hit("d:2"));
        assert!(!mux.reached(&wanted), "the data must stay as it was");
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = lesson();
        assert_eq!(lesson.id, "bits.gates");
        assert!(
            (16..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((7..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let sums = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && sums >= 3,
            "{goals} goals, {sums} calculations"
        );
        let mut texts = 0;
        let mut figures = std::collections::BTreeSet::new();
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three text steps in a row at {at}");
                }
                Step::Figure { figure, .. } => {
                    texts = 0;
                    assert!(figure.id.starts_with("gate-"));
                    figures.insert(figure.id.clone());
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "the figure at {at} is not followed by something to do"
                    );
                }
                _ => texts = 0,
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(matches!(
            lesson.steps.last(),
            Some(Step::Text { body }) if body.starts_with("**What you can do now**")
        ));
        for step in &lesson.steps {
            if let Step::Text { body } = step {
                assert!(!body.contains('—'), "an em dash");
            }
        }
    }

    #[test]
    fn the_numbers_in_the_text_are_right() {
        // A table of six inputs.
        assert_eq!(number("lut"), f64::from(2_u32.pow(6)));
        // The masks.
        assert_eq!(0b1100 & 0b1010, 0b1000);
        assert_eq!(0b1100 | 0b1010, 0b1110);
        assert_eq!(0b1100 ^ 0b1010, 0b0110);
        assert_eq!((0xB6_u8, 0x0F_u8), (0b1011_0110, 0b0000_1111));
        assert_eq!(0xB6 & 0x0F, 0x06);
        assert_eq!(0xB6 | 0x0F, 0xBF);
        assert_eq!(0xB6 ^ 0x0F, 0xB9);
        let Answer::Word { accepted } = question("mask").answer else {
            panic!("mask is a word");
        };
        assert_eq!(accepted[0], format!("0x{:02X}", 0xB6 & 0x0F));
        // Both inputs at 1: the gates that give 0.
        let Answer::Multi { options, correct } = question("bothone").answer else {
            panic!("bothone is a multi");
        };
        for (at, option) in options.iter().enumerate() {
            let gate = GATES
                .into_iter()
                .find(|g| g.name() == option)
                .expect("an option is a gate");
            assert_eq!(correct.contains(&at), !gate.out(true, true), "{option}");
        }
        // De Morgan, on all four rows: only the second option is the filter.
        let Answer::Choice { correct, .. } = question("demorgan").answer else {
            panic!("demorgan is a choice");
        };
        let masks: [fn(bool, bool) -> bool; 4] =
            [|x, y| !x | !y, |x, y| !x & !y, |x, y| x & y, |x, y| !x ^ !y];
        for (at, mask) in masks.iter().enumerate() {
            let same = BOTH
                .iter()
                .all(|x| BOTH.iter().all(|y| mask(*x, *y) == !(*x | *y)));
            assert_eq!(same, at == correct, "option {at}");
        }
        for a in BOTH {
            for b in BOTH {
                assert_eq!(!(a & b), !a | !b);
                assert_eq!(!(a | b), !a & !b);
                // OR from three NANDs, and a multiplexer as np.where.
                assert_eq!(a | b, !(!(a & a) & !(b & b)));
                for s in BOTH {
                    assert_eq!((a & !s) | (b & s), if s { b } else { a });
                }
            }
        }
        // The data of the multiplexer goal: only D2 is 0, and 2 is 10.
        assert_eq!(11_u8, 0b1011);
        assert_eq!(
            (0..4).filter(|i| 11_u8 >> i & 1 == 0).collect::<Vec<_>>(),
            [2]
        );
        assert_eq!(2_u32.pow(5), 32);
        // Delays: three NANDs deep, and periods turned into clock speeds.
        let deep = Built::Xor.depths().last().copied().unwrap_or(0);
        assert_eq!(number("xordelay"), f64::from(deep * 15));
        let ghz = |gates: f64, ps: f64| 1.0 / (gates * ps * 1e-12) / 1e9;
        assert!((ghz(20.0, 10.0) - 5.0).abs() < 1e-9);
        assert!((ghz(25.0, 10.0) - number("clock")).abs() < 1e-9);
        assert!((ghz(1.0, 10.0) - 100.0).abs() < 1e-9);
        // Light in ten picoseconds: 3 mm.
        let mm = 299_792_458.0 * 10e-12 * 1000.0;
        assert!((mm - 3.0_f64).abs() < 0.01);
    }
}
