//! Lesson 8: a processor as a loop: fetch, decode, execute.
//!
//! The figures share one small model of RV32I: [`Instr`] with [`encode`]
//! and [`decode`], and a [`Machine`] that runs encoded words out of its
//! own memory, as the lesson says a processor does.

use learn_types::{FigureSpec, Lesson, fig};

use super::register::minus;
use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![processor()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cpu-machine" => Box::new(Processor::new(spec)),
        "cpu-encode" => Box::new(Encoder::new(spec)),
        "cpu-time" => Box::new(RunTime::new(spec)),
        _ => return None,
    })
}

fn processor() -> Lesson {
    Lesson::new("bits", "cpu", "A processor is a loop", 15)
        .summary("Trace a RISC-V program instruction by instruction, encode and decode its instructions by hand, and estimate what a loop costs to run.")
        .text(
            "The ALU can add, subtract and compare. Registers and RAM can hold numbers. What is missing is something to say *which* operation comes next, and on which numbers. That something is also a number.

An **instruction** is a 32-bit word that names one small operation: add these two registers, load that word from memory. A **program** is a row of instructions in memory, the same memory that holds the data. This is the **stored program**, and it is why a compiler's output is a file of bytes like any other.

One extra register, the **program counter** (PC), holds the address of the next instruction. A processor is a loop around it:

1. **Fetch** the 32-bit word at the address in PC.
2. **Decode** it: cut the word into fields that say what to do.
3. **Execute**: the ALU computes, or memory is read or written.
4. **Write back** the result to a register.
5. **Advance** PC by 4, to the next word, unless the instruction itself changed PC.

Then again, billions of times a second.",
        )
        .text(
            "The instructions here are real ones: **RISC-V**, an open instruction set, in its 32-bit base form **RV32I**. Every instruction is 32 bits, which is why PC moves by 4 bytes, and there are only about forty of them.

They work on 32 **registers**, `x0` to `x31`, each 32 bits wide. `x0` is special: it always reads 0, and a write to it is thrown away.

Instructions are written as **assembly**, one per line, with the destination first:

```
addi x1, x0, 5     # x1 ← x0 + 5, so x1 = 5
add  x3, x1, x2    # x3 ← x1 + x2
sub  x3, x1, x2    # x3 ← x1 − x2
```

`addi` adds a constant that is written inside the instruction, an **immediate**. There is no separate instruction to load a small constant or to copy a register, because `x0` makes them unnecessary: `addi x1, x0, 5` sets, and `add x3, x4, x0` copies.",
        )
        .choice(
            "x0",
            "A program runs `addi x0, x0, 7` and then `add x1, x0, x0`. What does x1 hold afterwards?",
            &["14", "7", "0", "Nothing: the processor stops with an error"],
            2,
            "x0 always reads 0, and a write to it is dropped without complaint. So the first instruction changes nothing and the second computes 0 + 0. Writing to x0 is in fact how RISC-V spells \"do nothing\": its standard no-op is `addi x0, x0, 0`. In an emulator this is one line: never store to register 0.",
        )
        .figure(
            fig("cpu-machine"),
            "A program that adds 5 + 4 + 3 + 2 + 1, shown as the words in memory and as assembly. Press Step a few times. Before each press, say which register will change and to what.",
        )
        .goal(
            "falls",
            "The line at 0x10 is `bne x1, x0, -8`: if x1 and x0 are not equal, go back 8 bytes. Step until the machine is about to run the `bne` that will not go back.",
            fig("cpu-machine"),
            "pc=0x10&x1=0",
            "`bne` goes back while x1 differs from x0, which is 0. x1 counts 5, 4, 3, 2, 1, 0, so on the fifth arrival at 0x10 it holds 0: x1 − x0 is zero, and the machine falls through to 0x14. By then x2 = 5 + 4 + 3 + 2 + 1 = 15. Nothing else in this program decides how long it runs: one register and one comparison.",
        )
        .hint("x1 goes down by one on each pass, and the machine goes back only while x1 is not 0. If you step too far, press Reset.")
        .text(
            "What makes this a computer and not a calculator is that an instruction can change PC. A **branch** compares two registers and, when the comparison holds, adds an offset to PC in place of the usual 4:

```
beq x1, x2, 8      # if x1 == x2: PC ← PC + 8
bne x1, x0, -8     # if x1 != x0: PC ← PC − 8
blt x1, x2, 12     # if x1 <  x2, as signed numbers: PC ← PC + 12
```

The comparison is the ALU's subtraction and a look at its flags: `beq` branches when x1 − x2 is zero, `bne` when it is not, `blt` when it is negative once overflow is allowed for. So a branch is a subtraction whose result is thrown away, and a change to PC.

A negative offset goes **backwards**, and that is a loop. Here is the program you just stepped (`ebreak` hands over to a debugger; here it stops the machine):

```
0x00  addi x1, x0, 5     # n = 5
0x04  addi x2, x0, 0     # sum = 0
0x08  add  x2, x2, x1    # sum += n            ← the loop
0x0C  addi x1, x1, -1    # n −= 1
0x10  bne  x1, x0, -8    # if n != 0, back to 0x08
0x14  ebreak             # stop
```

> Real assembly names the target with a label and the assembler works out the offset. It is written out here because the offset is what the instruction holds.",
        )
        .number(
            "count100",
            "Change the first instruction to `addi x1, x0, 100`. How many instructions does the processor execute before it reaches `ebreak`?",
            302.0,
            "instructions",
            "The two instructions that set up run once. The loop is three instructions (add, addi, bne) and runs 100 times: 2 + 3 × 100 = 302. With 5 it was 2 + 3 × 5 = 17, the count the figure shows at the end. The program is six lines long either way: what a program costs is the instructions it executes, not the ones it contains.",
        )
        .hint("Count what runs once, and what runs on every pass.")
        .text(
            "Registers are few, so data lives in memory and is brought into a register to be worked on. Two instructions move a 32-bit word:

```
lw x5, 8(x2)       # load word:  x5 ← the word at address x2 + 8
sw x5, 8(x2)       # store word: the word at address x2 + 8 ← x5
```

The address is always a register plus a constant. Point x1 at an array of 32-bit numbers and `0(x1)`, `4(x1)`, `8(x1)` are its first three elements: this is what `a[i]` becomes.

The last of our nine instructions is the jump: `jal x1, 40` puts the address of the instruction after it (PC + 4) in x1 and adds 40 to PC. The saved address is how a function finds its way back. With `x0` as the destination nothing is saved, and it is a plain jump.

```
0x00  addi x1, x0, 64    # x1 = 0x40, where the array starts
0x04  addi x2, x0, 4     # x2 = elements left
0x08  lw   x3, 0(x1)     # x3 = largest so far: the first
0x0C  lw   x4, 0(x1)     # x4 = this element          ← the loop
0x10  blt  x4, x3, 8     # smaller? skip the next line
0x14  add  x3, x4, x0    # largest = this element
0x18  addi x1, x1, 4     # point at the next element
0x1C  addi x2, x2, -1    # one fewer left
0x20  bne  x2, x0, -20   # any left? back to 0x0C
0x24  sw   x3, 0(x1)     # store the largest after the array
0x28  ebreak
```",
        )
        .figure(
            fig("cpu-machine").set("program", "max"),
            "The array 3, 9, 4, 7 is in memory at 0x40. Step through one pass of the loop and watch blt decide, then press Run. The other programs use sub and jal.",
        )
        .number(
            "target",
            "The machine is at PC = 0x20 and runs `bne x2, x0, -20` with x2 = 3. What is PC afterwards? Give the address in decimal or as 0x…",
            12.0,
            "",
            "x2 is 3 and x0 is 0. They differ, so the branch is taken, and the offset is added to the address of the branch itself: 0x20 is 32, and 32 − 20 = 12 = 0x0C, the `lw` at the top of the loop. 0x24 would be right had x2 been 0. Adding the offset to PC + 4 gives 0x10, which is how x86 counts and a classic bug in a first RISC-V emulator.",
        )
        .hint("0x20 is 32 in decimal. Is the branch taken?")
        .with(fig("cpu-machine").set("program", "max"))
        .text(
            "Now the other direction: how an instruction is a number. Its 32 bits are cut into **fields**. For an instruction that works on registers only, an **R-type**, they are:

- `funct7`, bits 31–25: which operation, with funct3
- `rs2`, bits 24–20: the second source register
- `rs1`, bits 19–15: the first source register
- `funct3`, bits 14–12: which operation
- `rd`, bits 11–7: the destination register
- `opcode`, bits 6–0: the kind of instruction

A register field is 5 bits because 2⁵ = 32 registers. `add` and `sub` share the opcode `0110011` and funct3 `000`. Only funct7 tells them apart: `0000000` for add, `0100000` for sub.",
        )
        .figure(
            fig("cpu-encode")
                .set("op", "add")
                .set("rd", 1)
                .set("rs1", 2)
                .set("rs2", 3),
            "add x1, x2, x3 as 32 bits. Press rd, rs1 or rs2 to step its register number (x0 to x7 here) and watch which bits, and which hex digits, follow.",
        )
        .goal(
            "encadd",
            "Encode `add x3, x1, x2`.",
            fig("cpu-encode").set("op", "add"),
            "hex=0x002081B3",
            "rd is 3 (00011), rs1 is 1 (00001), rs2 is 2 (00010). Assembly writes the destination first; the word keeps it last of the three. Together: 0000000 00010 00001 000 00011 0110011, which is 0x002081B3. Fields of 5 bits do not line up with hex digits of 4, so to read an instruction you write the hex out in binary first.",
        )
        .hint("Assembly order is rd, rs1, rs2. Each press adds one to that field's register number.")
        .word(
            "subhex",
            "`add x3, x1, x2` is 0x002081B3. What is `sub x3, x1, x2`, in hex?",
            &["0x402081B3", "402081B3"],
            "Only funct7 changes, from 0000000 to 0100000: that turns on bit 30, which is worth 4 in the top hex digit. So 0x002081B3 becomes 0x402081B3. One bit apart, because the ALU subtracts with its adder and one control line (flip b, carry in 1). In a simple processor that bit, with the opcode, drives the line.",
        )
        .hint("funct7 is bits 31–25. The value 0100000 puts a single 1 in bit 30.")
        .text(
            "Why do the fields sit in fixed places? Because then **decoding is wiring**. rs1 is always bits 19–15, so those five wires run straight to the register file, and the processor starts reading the register before it knows what the instruction is. Nothing has to be searched for.

An instruction with a constant needs room for it. **I-type** (`addi`, `lw`) gives up rs2 and funct7 and keeps a 12-bit **immediate** in bits 31–20. It is in two's complement, and sign-extended to 32 bits before use: −2048 to 2047. So `addi x1, x0, 5` is 0x00500093 and `lw x5, 8(x2)` is 0x00812283.

`sw` and the branches read two registers and write none. Rather than move rs1 and rs2, **S-type** and **B-type** cut the immediate in two: its high bits go in 31–25 and its low bits where rd would be, in 11–7. `sw x5, 8(x2)` is 0x00512423 and `beq x1, x2, 8` is 0x00208463. The immediate's sign is bit 31 in every format, so sign extension never waits for decoding either. All this is awkward for a person and free for hardware, where putting bits back in order costs only wires.",
        )
        .goal(
            "declw",
            "Your emulator fetches the word 0x00812283. Set the figure to the instruction it is.",
            fig("cpu-encode").set("op", "addi").set("rd", 1).set("imm", 5),
            "hex=0x00812283",
            "In binary it is 0000 0000 1000 0001 0010 0010 1000 0011. Cut at the field edges: immediate 000000001000 is 8, rs1 00010 is x2, funct3 010 means a 32-bit word, rd 00101 is x5, and the opcode 0000011 is a load. So `lw x5, 8(x2)`. This cutting is your emulator's decode: `(word >> 7) & 0x1F` is rd, `(word >> 15) & 0x1F` is rs1, and `(word as i32) >> 20` is the immediate, sign-extended by the shift.",
        )
        .hint("Write the last two hex digits, 83, in binary: 1000 0011. The low seven bits are the opcode, 0000011, which is a load.")
        .multi(
            "fixed",
            "Which of these fields are in the same bits in all four formats (R, I, S and B)?",
            &["opcode", "rd", "funct3", "rs1", "the immediate"],
            &[0, 2, 3],
            "opcode (6–0), funct3 (14–12) and rs1 (19–15) never move. rd is missing from S- and B-type, where its bits carry part of the immediate, and rs2 is missing from I-type. The immediate is the one field that gets cut up and moved, exactly so that the others can stay where they are. When rd or rs2 is present at all, it too is always in its own place.",
        )
        .text(
            "You can now count what a program costs. Its run time is three numbers multiplied:

**time = instructions × cycles per instruction × seconds per cycle**

- **Instructions**: how many the processor executes. The sum loop executes 2 + 3n.
- **Cycles per instruction** (CPI): how many ticks of the clock one instruction takes, on average. A simple processor takes one or a few. The next lessons show how a modern one gets below one, and what pushes it back up.
- **Seconds per cycle**: the clock period, one over the clock rate. At 2 GHz it is 0.5 ns.

For n = 1 000 000 at 2 GHz and one cycle each: about 3 000 000 × 1 × 0.5 ns = 1.5 ms.",
        )
        .figure(
            fig("cpu-time"),
            "The run time of a loop. Move each slider, and see which term you as the programmer have the most say over.",
        )
        .about(
            "looptime",
            "The sum loop runs with n = 1 000 000 000, three instructions per iteration, on a 4 GHz processor at one cycle per instruction. How many seconds does it take?",
            0.75,
            0.01,
            "s",
            "3 × 10⁹ instructions × 1 cycle each = 3 × 10⁹ cycles. At 4 GHz a cycle is 0.25 ns, so the run takes 3 × 10⁹ × 0.25 ns = 0.75 s. The two instructions of set-up vanish in a total like this, which is why you count the loop body and multiply.",
        )
        .hint("At 4 GHz there are 4 × 10⁹ cycles in a second.")
        .text(
            "This is where it meets your work. In compiled code, `total += x` over an array is a few instructions per element, as in the loop above.

In CPython the same line is several bytecode instructions, and the interpreter is itself a fetch, decode, execute loop written in C. For each one it fetches the bytecode, jumps to the code that handles it, checks the types of the operands, finds the right addition, usually makes a new integer object, and updates reference counts. That is typically a hundred or more machine instructions per iteration, for the same sum.

NumPy does not make the processor faster. `a.sum()` moves the loop out of the interpreter and into compiled code, and the instructions per element fall from a hundred or more to a handful. The same holds for a pandas `apply` against a whole-column operation, and for a Python loop over a tensor's elements against one PyTorch call.",
        )
        .goal(
            "compiled",
            "A Python loop of 100 million iterations, at about 150 instructions each, takes 5 s here. Leave the iterations, the CPI and the clock alone, and bring the run under a quarter of a second.",
            fig("cpu-time")
                .set("n", 100_000_000)
                .set("per", 150)
                .set("cpi", 1)
                .set("ghz", 3),
            "n=100000000&cpi=1&ghz=3&below=0.25",
            "Only the instructions per iteration were left, and they had to fall to 7 or fewer: 10⁸ × 7 instructions at 3 × 10⁹ a second is about 0.23 s. That is all vectorising is. The clock rate is fixed when you buy the machine. CPI you can move a little, as the next lessons show. The instruction count is the term that is most yours.",
        )
        .hint("Three of the four sliders are ruled out. Slide the one that is left a long way down.")
        .text(
            "**What you can do now**

- Trace a RISC-V program by hand: PC, registers and memory after each instruction.
- Read and write a loop as a branch backwards, and say what the branch compares.
- Encode and decode R- and I-type instructions field by field, and say why the fields stay put.
- Estimate a run time from instructions × CPI × the clock period.

This is what the course's build asks of you: an emulator is this loop in Rust, with shifts and masks for decode and a `match` for execute.

Next: why a real processor starts the next instruction before it has finished this one, and what a wrong guess at a branch costs.",
        )
}

// The instructions.

const OP: u32 = 0b011_0011;
const OP_IMM: u32 = 0b001_0011;
const LOAD: u32 = 0b000_0011;
const STORE: u32 = 0b010_0011;
const BRANCH: u32 = 0b110_0011;
const JAL: u32 = 0b110_1111;
const EBREAK: u32 = 0x0010_0073;

/// One instruction of the lesson's part of RV32I. Registers are numbers
/// 0 to 31; an immediate is the value the instruction means (a branch's
/// is its offset in bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instr {
    Addi {
        rd: u32,
        rs1: u32,
        imm: i32,
    },
    Add {
        rd: u32,
        rs1: u32,
        rs2: u32,
    },
    Sub {
        rd: u32,
        rs1: u32,
        rs2: u32,
    },
    Lw {
        rd: u32,
        rs1: u32,
        imm: i32,
    },
    Sw {
        rs2: u32,
        rs1: u32,
        imm: i32,
    },
    Beq {
        rs1: u32,
        rs2: u32,
        imm: i32,
    },
    Bne {
        rs1: u32,
        rs2: u32,
        imm: i32,
    },
    Blt {
        rs1: u32,
        rs2: u32,
        imm: i32,
    },
    Jal {
        rd: u32,
        imm: i32,
    },
    /// Hand over to a debugger: here, stop.
    Ebreak,
}

fn r_type(funct7: u32, rs2: u32, rs1: u32, funct3: u32, rd: u32) -> u32 {
    (funct7 << 25)
        | ((rs2 & 31) << 20)
        | ((rs1 & 31) << 15)
        | (funct3 << 12)
        | ((rd & 31) << 7)
        | OP
}

fn i_type(imm: i32, rs1: u32, funct3: u32, rd: u32, opcode: u32) -> u32 {
    ((imm.cast_unsigned() & 0xFFF) << 20)
        | ((rs1 & 31) << 15)
        | (funct3 << 12)
        | ((rd & 31) << 7)
        | opcode
}

fn s_type(imm: i32, rs2: u32, rs1: u32, funct3: u32) -> u32 {
    let imm = imm.cast_unsigned();
    (((imm >> 5) & 0x7F) << 25)
        | ((rs2 & 31) << 20)
        | ((rs1 & 31) << 15)
        | (funct3 << 12)
        | ((imm & 0x1F) << 7)
        | STORE
}

fn b_type(imm: i32, rs2: u32, rs1: u32, funct3: u32) -> u32 {
    let imm = imm.cast_unsigned();
    (((imm >> 12) & 1) << 31)
        | (((imm >> 5) & 0x3F) << 25)
        | ((rs2 & 31) << 20)
        | ((rs1 & 31) << 15)
        | (funct3 << 12)
        | (((imm >> 1) & 0xF) << 8)
        | (((imm >> 11) & 1) << 7)
        | BRANCH
}

fn j_type(imm: i32, rd: u32) -> u32 {
    let imm = imm.cast_unsigned();
    (((imm >> 20) & 1) << 31)
        | (((imm >> 1) & 0x3FF) << 21)
        | (((imm >> 11) & 1) << 20)
        | (((imm >> 12) & 0xFF) << 12)
        | ((rd & 31) << 7)
        | JAL
}

/// The 32-bit word that is `instr`.
pub fn encode(instr: Instr) -> u32 {
    match instr {
        Instr::Addi { rd, rs1, imm } => i_type(imm, rs1, 0b000, rd, OP_IMM),
        Instr::Add { rd, rs1, rs2 } => r_type(0b000_0000, rs2, rs1, 0b000, rd),
        Instr::Sub { rd, rs1, rs2 } => r_type(0b010_0000, rs2, rs1, 0b000, rd),
        Instr::Lw { rd, rs1, imm } => i_type(imm, rs1, 0b010, rd, LOAD),
        Instr::Sw { rs2, rs1, imm } => s_type(imm, rs2, rs1, 0b010),
        Instr::Beq { rs1, rs2, imm } => b_type(imm, rs2, rs1, 0b000),
        Instr::Bne { rs1, rs2, imm } => b_type(imm, rs2, rs1, 0b001),
        Instr::Blt { rs1, rs2, imm } => b_type(imm, rs2, rs1, 0b100),
        Instr::Jal { rd, imm } => j_type(imm, rd),
        Instr::Ebreak => EBREAK,
    }
}

/// The instruction `word` is, when it is one of the lesson's.
pub fn decode(word: u32) -> Option<Instr> {
    let opcode = word & 0x7F;
    let rd = (word >> 7) & 0x1F;
    let funct3 = (word >> 12) & 0x7;
    let rs1 = (word >> 15) & 0x1F;
    let rs2 = (word >> 20) & 0x1F;
    let funct7 = word >> 25;
    // Each immediate is put back together from where its format keeps it;
    // the top bit of the word is always its sign.
    let signed = word.cast_signed();
    let i_imm = signed >> 20;
    let s_imm = ((signed >> 25) << 5) | rd.cast_signed();
    let b_imm = ((signed >> 31) << 12)
        | (((word >> 7) & 1) << 11).cast_signed()
        | (((word >> 25) & 0x3F) << 5).cast_signed()
        | (((word >> 8) & 0xF) << 1).cast_signed();
    let j_imm = ((signed >> 31) << 20)
        | (((word >> 12) & 0xFF) << 12).cast_signed()
        | (((word >> 20) & 1) << 11).cast_signed()
        | (((word >> 21) & 0x3FF) << 1).cast_signed();
    Some(match (opcode, funct3, funct7) {
        (OP_IMM, 0b000, _) => Instr::Addi {
            rd,
            rs1,
            imm: i_imm,
        },
        (OP, 0b000, 0b000_0000) => Instr::Add { rd, rs1, rs2 },
        (OP, 0b000, 0b010_0000) => Instr::Sub { rd, rs1, rs2 },
        (LOAD, 0b010, _) => Instr::Lw {
            rd,
            rs1,
            imm: i_imm,
        },
        (STORE, 0b010, _) => Instr::Sw {
            rs2,
            rs1,
            imm: s_imm,
        },
        (BRANCH, 0b000, _) => Instr::Beq {
            rs1,
            rs2,
            imm: b_imm,
        },
        (BRANCH, 0b001, _) => Instr::Bne {
            rs1,
            rs2,
            imm: b_imm,
        },
        (BRANCH, 0b100, _) => Instr::Blt {
            rs1,
            rs2,
            imm: b_imm,
        },
        (JAL, _, _) => Instr::Jal { rd, imm: j_imm },
        _ if word == EBREAK => Instr::Ebreak,
        _ => return None,
    })
}

impl Instr {
    // Each is written as its assembly reads: `Instr::lw(5, 8, 2)` is
    // `lw x5, 8(x2)`.

    pub const fn addi(rd: u32, rs1: u32, imm: i32) -> Self {
        Self::Addi { rd, rs1, imm }
    }

    pub const fn add(rd: u32, rs1: u32, rs2: u32) -> Self {
        Self::Add { rd, rs1, rs2 }
    }

    pub const fn sub(rd: u32, rs1: u32, rs2: u32) -> Self {
        Self::Sub { rd, rs1, rs2 }
    }

    pub const fn lw(rd: u32, imm: i32, rs1: u32) -> Self {
        Self::Lw { rd, rs1, imm }
    }

    pub const fn sw(rs2: u32, imm: i32, rs1: u32) -> Self {
        Self::Sw { rs2, rs1, imm }
    }

    pub const fn beq(rs1: u32, rs2: u32, imm: i32) -> Self {
        Self::Beq { rs1, rs2, imm }
    }

    pub const fn bne(rs1: u32, rs2: u32, imm: i32) -> Self {
        Self::Bne { rs1, rs2, imm }
    }

    pub const fn blt(rs1: u32, rs2: u32, imm: i32) -> Self {
        Self::Blt { rs1, rs2, imm }
    }

    pub const fn jal(rd: u32, imm: i32) -> Self {
        Self::Jal { rd, imm }
    }

    pub fn mnemonic(self) -> &'static str {
        match self {
            Self::Addi { .. } => "addi",
            Self::Add { .. } => "add",
            Self::Sub { .. } => "sub",
            Self::Lw { .. } => "lw",
            Self::Sw { .. } => "sw",
            Self::Beq { .. } => "beq",
            Self::Bne { .. } => "bne",
            Self::Blt { .. } => "blt",
            Self::Jal { .. } => "jal",
            Self::Ebreak => "ebreak",
        }
    }

    /// What follows the mnemonic in assembly.
    pub fn operands(self) -> String {
        match self {
            Self::Addi { rd, rs1, imm } => format!("x{rd}, x{rs1}, {imm}"),
            Self::Add { rd, rs1, rs2 } | Self::Sub { rd, rs1, rs2 } => {
                format!("x{rd}, x{rs1}, x{rs2}")
            }
            Self::Lw { rd, rs1, imm } => format!("x{rd}, {imm}(x{rs1})"),
            Self::Sw { rs2, rs1, imm } => format!("x{rs2}, {imm}(x{rs1})"),
            Self::Beq { rs1, rs2, imm }
            | Self::Bne { rs1, rs2, imm }
            | Self::Blt { rs1, rs2, imm } => format!("x{rs1}, x{rs2}, {imm}"),
            Self::Jal { rd, imm } => format!("x{rd}, {imm}"),
            Self::Ebreak => String::new(),
        }
    }

    /// The instruction as assembly: "add x3, x1, x2".
    pub fn asm(self) -> String {
        let operands = self.operands();
        if operands.is_empty() {
            self.mnemonic().to_owned()
        } else {
            format!("{} {operands}", self.mnemonic())
        }
    }
}

/// An address as the lesson writes one: "0x0C".
fn addr(address: u32) -> String {
    format!("0x{address:02X}")
}

/// A register's bits as a signed number, with a real minus sign.
fn signed(value: u32) -> String {
    minus(i64::from(value.cast_signed()))
}

/// An immediate as what it does to a sum: "+ 5", "− 8".
fn plus(imm: i32) -> String {
    if imm < 0 {
        format!("− {}", imm.unsigned_abs())
    } else {
        format!("+ {imm}")
    }
}

// The machine.

/// Bytes of memory: the program from 0, the data from [`DATA`].
const MEMORY: usize = 128;
/// Where a program's data starts.
const DATA: u32 = 0x40;

/// What one step did, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effect {
    /// Where the instruction was.
    at: u32,
    asm: String,
    /// A few words for the drawing.
    short: String,
    /// The whole of it, for the readout.
    full: String,
    /// The register written.
    wrote: Option<u32>,
    /// The address of the word stored.
    stored: Option<u32>,
}

/// A processor for the lesson's instructions: 32 registers, a program
/// counter, and one small memory that holds program and data alike.
#[derive(Clone, Debug)]
pub struct Machine {
    pc: u32,
    x: [u32; 32],
    memory: [u8; MEMORY],
    halted: bool,
    /// Instructions executed (the `ebreak` that stops it is not one).
    steps: u32,
}

impl Machine {
    /// A machine with `code` in memory from address 0 and `data` as
    /// words from [`DATA`], about to run the first instruction.
    pub fn load(code: &[Instr], data: &[i32]) -> Self {
        let mut me = Self {
            pc: 0,
            x: [0; 32],
            memory: [0; MEMORY],
            halted: false,
            steps: 0,
        };
        let words = code.iter().map(|i| encode(*i));
        for (address, word) in (0..).step_by(4).zip(words) {
            me.store(address, word);
        }
        let words = data.iter().map(|d| d.cast_unsigned());
        for (address, word) in (DATA..).step_by(4).zip(words) {
            me.store(address, word);
        }
        me
    }

    /// The 32-bit word at `address` (little-endian), when it is in memory.
    pub fn word(&self, address: u32) -> Option<u32> {
        let at = usize::try_from(address).ok()?;
        let bytes = self.memory.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    }

    fn store(&mut self, address: u32, word: u32) -> bool {
        let Some(bytes) = usize::try_from(address)
            .ok()
            .and_then(|at| self.memory.get_mut(at..at.checked_add(4)?))
        else {
            return false;
        };
        bytes.copy_from_slice(&word.to_le_bytes());
        true
    }

    pub fn reg(&self, r: u32) -> u32 {
        self.x[(r & 31) as usize]
    }

    /// Write a register. x0 is wired to zero: a write to it is dropped.
    fn set(&mut self, r: u32, value: u32) {
        if r & 31 != 0 {
            self.x[(r & 31) as usize] = value;
        }
    }

    fn stop(&mut self, at: u32, asm: String, why: String) -> Effect {
        self.halted = true;
        Effect {
            at,
            asm,
            short: "stopped".to_owned(),
            full: why,
            wrote: None,
            stored: None,
        }
    }

    /// One turn of the loop: fetch the word at PC, decode it, execute it,
    /// write back, and move PC. `None` once the machine has stopped.
    pub fn step(&mut self) -> Option<Effect> {
        if self.halted {
            return None;
        }
        let at = self.pc;
        let Some(word) = self.word(at) else {
            let why = format!(
                "PC = {} is outside the machine's {MEMORY} bytes of memory, so it stops",
                addr(at)
            );
            return Some(self.stop(at, "nothing".to_owned(), why));
        };
        let Some(instr) = decode(word) else {
            let why = "it is not one of this machine's instructions, so it stops".to_owned();
            return Some(self.stop(at, format!("the word 0x{word:08X}"), why));
        };
        let mut next = at.wrapping_add(4);
        let (mut wrote, mut stored) = (None, None);
        let (short, full) = match instr {
            Instr::Addi { rd, rs1, imm } => {
                let a = self.reg(rs1);
                let value = a.wrapping_add(imm.cast_unsigned());
                self.set(rd, value);
                wrote = Some(rd);
                let (by, a, value) = (plus(imm), signed(a), signed(value));
                (
                    format!("x{rd} ← x{rs1} {by} = {value}"),
                    format!("x{rd} ← x{rs1} {by} = {a} {by} = {value}"),
                )
            }
            Instr::Add { rd, rs1, rs2 } | Instr::Sub { rd, rs1, rs2 } => {
                let (a, b) = (self.reg(rs1), self.reg(rs2));
                let (sign, value) = if matches!(instr, Instr::Add { .. }) {
                    ("+", a.wrapping_add(b))
                } else {
                    ("−", a.wrapping_sub(b))
                };
                self.set(rd, value);
                wrote = Some(rd);
                let (a, b, value) = (signed(a), signed(b), signed(value));
                (
                    format!("x{rd} ← x{rs1} {sign} x{rs2} = {value}"),
                    format!("x{rd} ← x{rs1} {sign} x{rs2} = {a} {sign} {b} = {value}"),
                )
            }
            Instr::Lw { rd, rs1, imm } => {
                let address = self.reg(rs1).wrapping_add(imm.cast_unsigned());
                let Some(value) = self.word(address) else {
                    let why = format!(
                        "the address x{rs1} {} = 0x{address:02X} is outside memory, so the machine stops",
                        plus(imm)
                    );
                    return Some(self.stop(at, instr.asm(), why));
                };
                self.set(rd, value);
                wrote = Some(rd);
                (
                    format!("x{rd} ← word at {} = {}", addr(address), signed(value)),
                    format!(
                        "x{rd} ← the word at address x{rs1} {} = {}, which is {}",
                        plus(imm),
                        addr(address),
                        signed(value)
                    ),
                )
            }
            Instr::Sw { rs2, rs1, imm } => {
                let address = self.reg(rs1).wrapping_add(imm.cast_unsigned());
                let value = self.reg(rs2);
                if !self.store(address, value) {
                    let why = format!(
                        "the address x{rs1} {} = 0x{address:02X} is outside memory, so the machine stops",
                        plus(imm)
                    );
                    return Some(self.stop(at, instr.asm(), why));
                }
                stored = Some(address);
                (
                    format!("word at {} ← x{rs2} = {}", addr(address), signed(value)),
                    format!(
                        "the word at address x{rs1} {} = {} ← x{rs2} = {}",
                        plus(imm),
                        addr(address),
                        signed(value)
                    ),
                )
            }
            Instr::Beq { rs1, rs2, imm }
            | Instr::Bne { rs1, rs2, imm }
            | Instr::Blt { rs1, rs2, imm } => {
                // The comparison is a subtraction and a look at the result.
                let a = i64::from(self.reg(rs1).cast_signed());
                let b = i64::from(self.reg(rs2).cast_signed());
                let difference = a - b;
                let (taken, result) = match instr {
                    Instr::Beq { .. } => (difference == 0, zero_or_not(difference)),
                    Instr::Bne { .. } => (difference != 0, zero_or_not(difference)),
                    _ => (
                        difference < 0,
                        if difference < 0 {
                            "negative"
                        } else {
                            "not negative"
                        },
                    ),
                };
                let name = instr.mnemonic();
                let compared = format!(
                    "x{rs1} − x{rs2} = {} − {} = {}, {result}",
                    minus(a),
                    minus(b),
                    minus(difference)
                );
                if taken {
                    next = at.wrapping_add(imm.cast_unsigned());
                    (
                        format!("{name} branches: PC ← {}", addr(next)),
                        format!(
                            "{compared}, so {name} branches: PC ← {} {} = {}",
                            addr(at),
                            plus(imm),
                            addr(next)
                        ),
                    )
                } else {
                    (
                        format!("{name} does not branch: PC ← {}", addr(next)),
                        format!(
                            "{compared}, so {name} does not branch: PC ← {} + 4 = {}",
                            addr(at),
                            addr(next)
                        ),
                    )
                }
            }
            Instr::Jal { rd, imm } => {
                let back = at.wrapping_add(4);
                next = at.wrapping_add(imm.cast_unsigned());
                self.set(rd, back);
                wrote = Some(rd);
                let kept = if rd & 31 == 0 {
                    "is dropped, because x0 stays 0".to_owned()
                } else {
                    format!("goes to x{rd}")
                };
                (
                    format!("jump: PC ← {}", addr(next)),
                    format!(
                        "PC ← {} {} = {}, and the return address {} {kept}",
                        addr(at),
                        plus(imm),
                        addr(next),
                        addr(back)
                    ),
                )
            }
            Instr::Ebreak => {
                let why = "it stops the machine".to_owned();
                return Some(self.stop(at, instr.asm(), why));
            }
        };
        self.pc = next;
        self.steps += 1;
        Some(Effect {
            at,
            asm: instr.asm(),
            short,
            full,
            wrote: wrote.filter(|r| r & 31 != 0),
            stored,
        })
    }
}

fn zero_or_not(difference: i64) -> &'static str {
    if difference == 0 { "zero" } else { "not zero" }
}

// The programs.

/// The array the maximum is taken of.
const ARRAY: [i32; 4] = [3, 9, 4, 7];
/// What the divide program divides by.
const DIVISOR: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Program {
    /// n + (n − 1) + … + 1, with a branch backwards.
    Sum,
    /// The largest word of an array in memory.
    Max,
    /// The nth Fibonacci number.
    Fib,
    /// A quotient and remainder by repeated subtraction.
    Div,
}

impl Program {
    const ALL: [Self; 4] = [Self::Sum, Self::Max, Self::Fib, Self::Div];

    fn key(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Max => "max",
            Self::Fib => "fib",
            Self::Div => "div",
        }
    }

    /// The number the program starts from, when the spec gives none.
    fn usual(self) -> i32 {
        match self {
            Self::Sum => 5,
            Self::Max => 0,
            Self::Fib => 8,
            Self::Div => 17,
        }
    }

    /// `n` kept to what the figure can show in a reasonable run.
    fn bounded(self, n: i32) -> i32 {
        match self {
            Self::Sum | Self::Fib => n.clamp(1, 20),
            Self::Max => 0,
            Self::Div => n.clamp(0, 99),
        }
    }

    fn code(self, n: i32) -> Vec<Instr> {
        use Instr as I;
        match self {
            Self::Sum => vec![
                I::addi(1, 0, n),
                I::addi(2, 0, 0),
                I::add(2, 2, 1),
                I::addi(1, 1, -1),
                I::bne(1, 0, -8),
                I::Ebreak,
            ],
            Self::Max => vec![
                I::addi(1, 0, DATA.cast_signed()),
                I::addi(2, 0, 4),
                I::lw(3, 0, 1),
                I::lw(4, 0, 1),
                I::blt(4, 3, 8),
                I::add(3, 4, 0),
                I::addi(1, 1, 4),
                I::addi(2, 2, -1),
                I::bne(2, 0, -20),
                I::sw(3, 0, 1),
                I::Ebreak,
            ],
            Self::Fib => vec![
                I::addi(1, 0, 0),
                I::addi(2, 0, 1),
                I::addi(3, 0, n),
                I::add(4, 1, 2),
                I::add(1, 2, 0),
                I::add(2, 4, 0),
                I::addi(3, 3, -1),
                I::bne(3, 0, -16),
                I::Ebreak,
            ],
            Self::Div => vec![
                I::addi(1, 0, n),
                I::addi(2, 0, DIVISOR),
                I::addi(3, 0, 0),
                I::blt(1, 2, 16),
                I::sub(1, 1, 2),
                I::addi(3, 3, 1),
                I::jal(0, -12),
                I::Ebreak,
            ],
        }
    }

    fn data(self) -> &'static [i32] {
        match self {
            Self::Max => &ARRAY,
            _ => &[],
        }
    }

    /// What the program works out.
    fn says(self, n: i32) -> String {
        match self {
            Self::Sum => format!("The sum of 1 to {n}, kept in x2"),
            Self::Max => "The largest of the array 3, 9, 4, 7 at 0x40, kept in x3".to_owned(),
            Self::Fib => format!("Fibonacci number {n}, which ends in x1"),
            Self::Div => {
                format!("{n} divided by {DIVISOR}: the quotient in x3, the remainder in x1")
            }
        }
    }
}

/// A whole number in a goal: decimal, or hex after `0x`.
fn whole_number(text: &str) -> Option<i64> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let value = match digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => digits.parse().ok()?,
    };
    Some(if negative { -value } else { value })
}

/// Whether `bits` is the number `want` names, read signed or unsigned.
fn holds(bits: u32, want: &str) -> bool {
    whole_number(want).is_some_and(|w| w == i64::from(bits) || w == i64::from(bits.cast_signed()))
}

/// The machine with a program in it, stepped by hand or left to run.
#[derive(Clone, Debug)]
pub struct Processor {
    program: Program,
    n: i32,
    /// How many instructions the program is.
    length: u32,
    machine: Machine,
    last: Option<Effect>,
    running: bool,
}

/// Registers shown: x0 to x4.
const SHOWN_REGISTERS: u32 = 5;
/// Words of data shown, from [`DATA`].
const SHOWN_WORDS: u32 = 5;
/// Instructions after which a run gives up (no program here comes near).
const RUNAWAY: u32 = 2000;

impl Processor {
    pub fn new(spec: &FigureSpec) -> Self {
        let program = Program::ALL
            .into_iter()
            .find(|p| p.key() == spec.text("program", "sum"))
            .unwrap_or(Program::Sum);
        let given = i32::try_from(spec.whole("n", 0)).unwrap_or(0);
        let n = program.bounded(if given > 0 { given } else { program.usual() });
        let mut me = Self {
            program,
            n,
            length: 0,
            machine: Machine::load(&[], &[]),
            last: None,
            running: false,
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        let code = self.program.code(self.n);
        self.length = u32::try_from(code.len()).unwrap_or(0);
        self.machine = Machine::load(&code, self.program.data());
        self.last = None;
        self.running = false;
    }

    fn step(&mut self) {
        if let Some(effect) = self.machine.step() {
            self.last = Some(effect);
        }
        if self.machine.halted || self.machine.steps >= RUNAWAY {
            self.running = false;
        }
    }

    /// The instruction PC points at, as assembly.
    fn next(&self) -> Option<Instr> {
        self.machine.word(self.machine.pc).and_then(decode)
    }
}

impl Figure for Processor {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = &self.machine;
        // Left: the program, read back out of memory word by word.
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "memory from 0x00: the program",
        );
        for i in 0..self.length {
            let address = i * 4;
            let y = 34.0 + 18.0 * f64::from(i);
            let here = address == m.pc;
            if here {
                svg.rect((2.0, y - 13.0, 234.0, 18.0), 4.0, "lf-soft lf-chosen");
                svg.text((5.0, y), "lf-small lf-accent", "▸");
            }
            let word = m.word(address).unwrap_or(0);
            svg.text((16.0, y), "lf-mono lf-tiny lf-muted", &addr(address));
            svg.text(
                (44.0, y),
                "lf-mono lf-tiny lf-muted",
                &format!("{word:08X}"),
            );
            let weight = if here {
                "lf-mono lf-small lf-bold"
            } else {
                "lf-mono lf-small"
            };
            match decode(word) {
                Some(instr) => {
                    svg.text((98.0, y), weight, instr.mnemonic());
                    let operands = instr.operands();
                    if !operands.is_empty() {
                        svg.text((130.0, y), weight, &operands);
                    }
                }
                None => {
                    svg.text((98.0, y), weight, "(not an instruction)");
                }
            }
        }
        let count = match m.steps {
            1 => "after 1 instruction".to_owned(),
            n => format!("after {n} instructions"),
        };
        svg.text((8.0, 252.0), "lf-small lf-muted", &count);
        let did = match &self.last {
            Some(effect) => effect.short.as_str(),
            None => "nothing has run yet",
        };
        svg.text(
            (8.0, 272.0),
            if m.halted {
                "lf-bold lf-warn"
            } else {
                "lf-bold"
            },
            did,
        );
        // Right: PC, the registers, and the data.
        let jumped = self
            .last
            .as_ref()
            .is_some_and(|e| !m.halted && m.pc != e.at.wrapping_add(4));
        svg.rect(
            (246.0, 4.0, 150.0, 30.0),
            6.0,
            if jumped { "lf-box lf-flash" } else { "lf-box" },
        );
        svg.text((256.0, 24.0), "lf-bold", "PC");
        svg.text((388.0, 25.0), "lf-end lf-mono lf-big", &addr(m.pc));
        svg.text((246.0, 52.0), "lf-small lf-muted", "registers");
        let wrote = self.last.as_ref().and_then(|e| e.wrote);
        for r in 0..SHOWN_REGISTERS {
            let y = 58.0 + 20.0 * f64::from(r);
            svg.rect(
                (246.0, y, 150.0, 18.0),
                4.0,
                if wrote == Some(r) {
                    "lf-box lf-flash"
                } else {
                    "lf-box"
                },
            );
            svg.text((256.0, y + 13.0), "lf-mono lf-small", &format!("x{r}"));
            svg.text((388.0, y + 13.5), "lf-end lf-mono", &signed(m.reg(r)));
        }
        svg.text(
            (246.0, 176.0),
            "lf-small lf-muted",
            "memory from 0x40: data",
        );
        let stored = self.last.as_ref().and_then(|e| e.stored);
        for i in 0..SHOWN_WORDS {
            let address = DATA + 4 * i;
            let y = 182.0 + 20.0 * f64::from(i);
            svg.rect(
                (246.0, y, 150.0, 18.0),
                4.0,
                if stored == Some(address) {
                    "lf-box lf-flash"
                } else {
                    "lf-box"
                },
            );
            svg.text(
                (256.0, y + 13.0),
                "lf-mono lf-small lf-muted",
                &addr(address),
            );
            svg.text(
                (388.0, y + 13.5),
                "lf-end lf-mono",
                &signed(m.word(address).unwrap_or(0)),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = Program::ALL
            .iter()
            .position(|p| *p == self.program)
            .unwrap_or(0);
        let can = !self.machine.halted;
        vec![
            pick(
                "program",
                "Program",
                &["Sum", "Maximum", "Fibonacci", "Divide"],
                chosen,
            ),
            button("step", "Step", can),
            button("run", if self.running { "Pause" } else { "Run" }, can),
            button("reset", "Reset", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("program") {
            self.program = Program::ALL[option.min(Program::ALL.len() - 1)];
            self.n = self.program.usual();
            self.reset();
        }
        match action.pressed() {
            Some("step") => {
                self.running = false;
                self.step();
            }
            Some("run") => self.running = !self.running && !self.machine.halted,
            Some("reset") => self.reset(),
            _ => {}
        }
        if *action == Action::Tick && self.running {
            self.step();
        }
    }

    fn readout(&self) -> String {
        let m = &self.machine;
        match &self.last {
            None => format!(
                "{}. PC = {} and nothing has run yet: the next instruction is {}.",
                self.program.says(self.n),
                addr(m.pc),
                self.next().map_or("missing".to_owned(), Instr::asm)
            ),
            Some(effect) if m.halted => {
                let registers: Vec<String> = (1..SHOWN_REGISTERS)
                    .map(|r| format!("x{r} = {}", signed(m.reg(r))))
                    .collect();
                let after = match m.steps {
                    1 => "1 instruction".to_owned(),
                    n => format!("{n} instructions"),
                };
                let mut out = format!(
                    "At {}, {}: {}, after {after}, with {}",
                    addr(effect.at),
                    effect.asm,
                    effect.full,
                    registers.join(", ")
                );
                let end = DATA + 4 * 4;
                if let Some(word) = m.word(end).filter(|w| *w != 0) {
                    out.push_str(&format!(
                        " and {} in the word at {}",
                        signed(word),
                        addr(end)
                    ));
                }
                out.push('.');
                out
            }
            Some(effect) => format!(
                "Instruction {} was {} at {}: {}. PC is now {}.",
                m.steps,
                effect.asm,
                addr(effect.at),
                effect.full,
                addr(m.pc)
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let m = &self.machine;
        all_wanted(goal, |key, want| match key {
            "pc" => holds(m.pc, want),
            "steps" => holds(m.steps, want),
            "halted" => (want == "1") == m.halted,
            "program" => want == self.program.key(),
            "next" => self.next().is_some_and(|i| i.mnemonic() == want),
            _ => {
                if let Some(r) = key.strip_prefix('x').and_then(|r| r.parse::<u32>().ok()) {
                    r < 32 && holds(m.reg(r), want)
                } else if let Some(address) = key
                    .strip_prefix('m')
                    .and_then(whole_number)
                    .and_then(|a| u32::try_from(a).ok())
                {
                    m.word(address).is_some_and(|word| holds(word, want))
                } else {
                    false
                }
            }
        })
    }

    fn ticking(&self) -> Option<u32> {
        self.running.then_some(250)
    }
}

// The encoder.

/// The instructions the encoder can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Addi,
    Lw,
    Sw,
    Beq,
}

impl Op {
    const ALL: [Self; 6] = [
        Self::Add,
        Self::Sub,
        Self::Addi,
        Self::Lw,
        Self::Sw,
        Self::Beq,
    ];
    const NAMES: [&'static str; 6] = ["add", "sub", "addi", "lw", "sw", "beq"];

    fn name(self) -> &'static str {
        Self::NAMES[Self::ALL.iter().position(|o| *o == self).unwrap_or(0)]
    }

    fn has_rd(self) -> bool {
        !matches!(self, Self::Sw | Self::Beq)
    }

    fn has_rs2(self) -> bool {
        !matches!(self, Self::Addi | Self::Lw)
    }

    fn has_imm(self) -> bool {
        !matches!(self, Self::Add | Self::Sub)
    }

    /// The format, and what it is for.
    fn format(self) -> &'static str {
        match self {
            Self::Add | Self::Sub => "R-type: two registers in, one out",
            Self::Addi => "I-type: a register and a 12-bit constant in, a register out",
            Self::Lw => "I-type: the address is rs1 plus a 12-bit offset",
            Self::Sw => "S-type: two registers in, none out, and a split offset",
            Self::Beq => "B-type: two registers compared, and a split offset to PC",
        }
    }
}

/// One field of an instruction word, as the encoder draws it.
#[derive(Clone, Debug)]
struct Field {
    name: &'static str,
    high: u32,
    low: u32,
    class: &'static str,
    /// What its bits mean here.
    says: String,
    /// The register field a press steps.
    press: Option<&'static str>,
}

/// The 32 bits of one instruction, field by field.
#[derive(Clone, Debug)]
pub struct Encoder {
    op: Op,
    rd: u32,
    rs1: u32,
    rs2: u32,
    imm: i32,
}

/// The registers a press steps through: x0 to x7.
const PRESSED_REGISTERS: u32 = 8;
/// The largest immediate the slider gives, either way.
const IMM_REACH: i32 = 16;

impl Encoder {
    pub fn new(spec: &FigureSpec) -> Self {
        let register = |name| u32::try_from(spec.whole(name, 0).clamp(0, 31)).unwrap_or(0);
        let op = Op::ALL
            .into_iter()
            .find(|o| o.name() == spec.text("op", "addi"))
            .unwrap_or(Op::Addi);
        let imm = spec
            .whole("imm", 0)
            .clamp(i64::from(-IMM_REACH), i64::from(IMM_REACH));
        let mut me = Self {
            op,
            rd: register("rd"),
            rs1: register("rs1"),
            rs2: register("rs2"),
            imm: i32::try_from(imm).unwrap_or(0),
        };
        me.settle();
        me
    }

    /// A branch goes to an instruction, and those are 4 bytes apart.
    fn settle(&mut self) {
        if self.op == Op::Beq {
            self.imm -= self.imm % 4;
        }
    }

    fn instr(&self) -> Instr {
        let (rd, rs1, rs2, imm) = (self.rd, self.rs1, self.rs2, self.imm);
        match self.op {
            Op::Add => Instr::add(rd, rs1, rs2),
            Op::Sub => Instr::sub(rd, rs1, rs2),
            Op::Addi => Instr::addi(rd, rs1, imm),
            Op::Lw => Instr::lw(rd, imm, rs1),
            Op::Sw => Instr::sw(rs2, imm, rs1),
            Op::Beq => Instr::beq(rs1, rs2, imm),
        }
    }

    fn word(&self) -> u32 {
        encode(self.instr())
    }

    fn fields(&self) -> Vec<Field> {
        let field = |name, high, low, class, says: &str, press| Field {
            name,
            high,
            low,
            class,
            says: says.to_owned(),
            press,
        };
        let rs2 = field(
            "rs2",
            24,
            20,
            "lf-c5",
            &format!("x{}", self.rs2),
            Some("rs2"),
        );
        let rs1 = field(
            "rs1",
            19,
            15,
            "lf-c4",
            &format!("x{}", self.rs1),
            Some("rs1"),
        );
        let rd = field("rd", 11, 7, "lf-c2", &format!("x{}", self.rd), Some("rd"));
        let funct3 = |says| field("funct3", 14, 12, "lf-c3", says, None);
        let opcode = |says| field("opcode", 6, 0, "lf-c1", says, None);
        let imm = minus(i64::from(self.imm));
        match self.op {
            Op::Add | Op::Sub => vec![
                field(
                    "funct7",
                    31,
                    25,
                    "lf-c3",
                    if self.op == Op::Add {
                        "add"
                    } else {
                        "subtract"
                    },
                    None,
                ),
                rs2,
                rs1,
                funct3("add"),
                rd,
                opcode("registers"),
            ],
            Op::Addi => vec![
                field("imm[11:0]", 31, 20, "lf-c6", &imm, None),
                rs1,
                funct3("add"),
                rd,
                opcode("constant"),
            ],
            Op::Lw => vec![
                field("imm[11:0]", 31, 20, "lf-c6", &imm, None),
                rs1,
                funct3("word"),
                rd,
                opcode("load"),
            ],
            Op::Sw => vec![
                field("imm[11:5]", 31, 25, "lf-c6", "high part", None),
                rs2,
                rs1,
                funct3("word"),
                field("imm[4:0]", 11, 7, "lf-c6", "low part", None),
                opcode("store"),
            ],
            Op::Beq => vec![
                field("imm[12|10:5]", 31, 25, "lf-c6", "high part", None),
                rs2,
                rs1,
                funct3("equal"),
                field("imm[4:1|11]", 11, 7, "lf-c6", "low part", None),
                opcode("branch"),
            ],
        }
    }

    /// What the constant is and where it went.
    fn note(&self) -> String {
        let imm = minus(i64::from(self.imm));
        match self.op {
            Op::Add | Op::Sub => "no constant: funct7 and funct3 choose the operation".to_owned(),
            Op::Addi => format!("the constant {imm}, in 12 bits of two's complement"),
            Op::Lw => format!("the offset {imm}, in 12 bits of two's complement"),
            Op::Sw => format!("offset {imm}: high 7 bits on the left, low 5 where rd would be"),
            Op::Beq => format!("offset {imm}: split in two; its bit 0, always 0, is not stored"),
        }
    }

    fn bits(&self, high: u32, low: u32) -> String {
        let width = (high - low + 1) as usize;
        let value = (self.word() >> low) & ((1_u32 << (high - low + 1)) - 1);
        format!("{value:0width$b}")
    }
}

impl Figure for Encoder {
    fn size(&self) -> (u32, u32) {
        (400, 182)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let word = self.word();
        svg.text((8.0, 20.0), "lf-big lf-mono", &self.instr().asm());
        svg.text(
            (392.0, 20.0),
            "lf-end lf-big lf-mono",
            &format!("0x{word:08X}"),
        );
        svg.text((8.0, 38.0), "lf-small lf-muted", self.op.format());
        // Bit 31 on the left, 12 units a bit.
        let left = |bit: u32| 8.0 + 12.0 * f64::from(31 - bit);
        for field in self.fields() {
            let x = left(field.high);
            let w = 12.0 * f64::from(field.high - field.low + 1);
            let body = |s: &mut Svg| {
                s.rect((x + 1.0, 64.0, w - 2.0, 30.0), 4.0, field.class);
                for bit in (field.low..=field.high).rev() {
                    s.text(
                        (left(bit) + 6.0, 83.0),
                        "lf-mid lf-mono lf-small",
                        if (word >> bit) & 1 == 1 { "1" } else { "0" },
                    );
                }
            };
            match field.press {
                Some(id) => {
                    let label = format!(
                        "{} is {}: press for the next register",
                        field.name, field.says
                    );
                    svg.hit(&format!("field:{id}"), &label, body);
                }
                None => body(&mut svg),
            }
            let middle = x + w / 2.0;
            svg.text((middle, 58.0), "lf-mid lf-tiny lf-muted", field.name);
            svg.text(
                (middle, 106.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}–{}", field.high, field.low),
            );
            svg.text(
                (middle, 119.0),
                if field.press.is_some() {
                    "lf-mid lf-tiny lf-bold lf-accent"
                } else {
                    "lf-mid lf-tiny lf-bold"
                },
                &field.says,
            );
        }
        // The same bits four at a time: the hex digits.
        for digit in 0..8_u32 {
            let high = 31 - 4 * digit;
            let (x1, x2) = (left(high) + 3.0, left(high) + 45.0);
            svg.path(&format!("M{x1} 126 v5 H{x2} v-5"), "lf-none lf-line");
            svg.text(
                ((x1 + x2) / 2.0, 151.0),
                "lf-mid lf-digit",
                &format!("{:X}", (word >> (high - 3)) & 0xF),
            );
        }
        svg.text((200.0, 174.0), "lf-mid lf-small lf-muted", &self.note());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = Op::ALL.iter().position(|o| *o == self.op).unwrap_or(0);
        let (label, shown) = match self.op {
            Op::Add | Op::Sub => (
                format!("Constant ({} has none)", self.op.name()),
                "none".to_owned(),
            ),
            Op::Addi => ("Constant".to_owned(), minus(i64::from(self.imm))),
            Op::Lw | Op::Sw => ("Offset from rs1".to_owned(), minus(i64::from(self.imm))),
            Op::Beq => (
                "Offset from PC".to_owned(),
                format!("{} bytes", minus(i64::from(self.imm))),
            ),
        };
        let step = if self.op == Op::Beq { 4.0 } else { 1.0 };
        vec![
            pick("op", "Instruction", &Op::NAMES, chosen),
            slider(
                "imm",
                &label,
                (-f64::from(IMM_REACH), f64::from(IMM_REACH), step),
                f64::from(self.imm),
                shown,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("op") {
            self.op = Op::ALL[option.min(Op::ALL.len() - 1)];
        }
        if let Some(value) = action.set("imm")
            && self.op.has_imm()
        {
            let reach = f64::from(IMM_REACH);
            #[allow(clippy::cast_possible_truncation)]
            {
                self.imm = value.round().clamp(-reach, reach) as i32;
            }
        }
        let next = |r: u32| (r + 1) % PRESSED_REGISTERS;
        match action.hit("field:") {
            Some("rd") if self.op.has_rd() => self.rd = next(self.rd),
            Some("rs1") => self.rs1 = next(self.rs1),
            Some("rs2") if self.op.has_rs2() => self.rs2 = next(self.rs2),
            _ => {}
        }
        self.settle();
    }

    fn readout(&self) -> String {
        let fields: Vec<String> = self
            .fields()
            .iter()
            .map(|f| {
                let bits = self.bits(f.high, f.low);
                if f.press.is_some() {
                    format!("{} {bits} ({})", f.name, f.says)
                } else {
                    format!("{} {bits}", f.name)
                }
            })
            .collect();
        let value = minus(i64::from(self.imm));
        let constant = match self.op {
            Op::Add | Op::Sub => String::new(),
            Op::Addi => format!(", with the constant {value}"),
            Op::Lw | Op::Sw | Op::Beq => format!(", with the offset {value}"),
        };
        format!(
            "{} is 0x{:08X}: {}{constant}.",
            self.instr().asm(),
            self.word(),
            fields.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "hex" => holds(self.word(), &format!("0x{}", want.trim_start_matches("0x"))),
            "op" => want == self.op.name(),
            "rd" => self.op.has_rd() && want.parse() == Ok(self.rd),
            "rs1" => want.parse() == Ok(self.rs1),
            "rs2" => self.op.has_rs2() && want.parse() == Ok(self.rs2),
            "imm" => self.op.has_imm() && want.parse() == Ok(self.imm),
            _ => false,
        })
    }
}

// The run time.

/// The loop counts the slider steps through: 1, 2, 5 times a power of
/// ten, from a thousand to a billion.
const COUNTS: u32 = 19;

fn count_at(index: u32) -> u64 {
    [1, 2, 5][(index % 3) as usize] * 10_u64.pow(3 + index / 3)
}

/// A number to three figures, without a needless ".0".
fn three_figures(value: f64) -> String {
    let text = if value >= 100.0 {
        format!("{value:.0}")
    } else if value >= 10.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    };
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A count as people say it: "800 000", "3 million", "1.5 billion".
fn count_text(count: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let value = count as f64;
    if count < 1_000_000 {
        grouped(u128::from(count))
    } else if count < 1_000_000_000 {
        format!("{} million", three_figures(value / 1e6))
    } else {
        format!("{} billion", three_figures(value / 1e9))
    }
}

/// A time in the unit that suits it: "0.33 ns", "1.5 ms", "12.5 min".
fn duration(seconds: f64) -> String {
    let (value, unit) = if seconds < 1e-6 {
        (seconds * 1e9, "ns")
    } else if seconds < 1e-3 {
        (seconds * 1e6, "µs")
    } else if seconds < 1.0 {
        (seconds * 1e3, "ms")
    } else if seconds < 120.0 {
        (seconds, "s")
    } else if seconds < 7200.0 {
        (seconds / 60.0, "min")
    } else {
        (seconds / 3600.0, "h")
    };
    format!("{} {unit}", three_figures(value))
}

/// A slider's value as a whole number from `low` to `high`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stepped(value: f64, low: u32, high: u32) -> u32 {
    let bounded = value.round().clamp(f64::from(low), f64::from(high));
    (bounded as u32).clamp(low, high)
}

/// What a loop costs: instructions × cycles each × seconds a cycle.
#[derive(Clone, Debug)]
pub struct RunTime {
    /// Which of the [`COUNTS`] loop counts.
    count: u32,
    /// Instructions per iteration.
    per: u32,
    /// Cycles per instruction, in quarters.
    quarters: u32,
    /// The clock rate, in tenths of a gigahertz.
    tenths: u32,
}

impl RunTime {
    pub fn new(spec: &FigureSpec) -> Self {
        // The loop count nearest to the one asked for, as a ratio.
        let asked = spec.number("n", 1e6).max(1.0).log10();
        #[allow(clippy::cast_precision_loss)]
        let off = |index: u32| ((count_at(index) as f64).log10() - asked).abs();
        let count = (0..COUNTS)
            .min_by(|a, b| off(*a).total_cmp(&off(*b)))
            .unwrap_or(9);
        Self {
            count,
            per: stepped(spec.number("per", 3.0), 1, 400),
            quarters: stepped(spec.number("cpi", 1.0) * 4.0, 1, 16),
            tenths: stepped(spec.number("ghz", 3.0) * 10.0, 5, 50),
        }
    }

    fn iterations(&self) -> u64 {
        count_at(self.count)
    }

    fn instructions(&self) -> u64 {
        self.iterations() * u64::from(self.per)
    }

    fn cpi(&self) -> f64 {
        f64::from(self.quarters) / 4.0
    }

    fn ghz(&self) -> f64 {
        f64::from(self.tenths) / 10.0
    }

    /// The clock period.
    fn period(&self) -> f64 {
        1.0 / (self.ghz() * 1e9)
    }

    fn seconds(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let instructions = self.instructions() as f64;
        instructions * self.cpi() / (self.ghz() * 1e9)
    }
}

impl Figure for RunTime {
    fn size(&self) -> (u32, u32) {
        (400, 166)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let terms = [
            (
                2.0,
                98.0,
                "lf-c1",
                "instructions",
                count_text(self.instructions()),
                format!("{} × {}", count_text(self.iterations()), self.per),
            ),
            (
                114.0,
                84.0,
                "lf-c2",
                "cycles for each",
                three_figures(self.cpi()),
                "CPI".to_owned(),
            ),
            (
                212.0,
                84.0,
                "lf-c4",
                "time per cycle",
                duration(self.period()),
                format!("{} GHz", three_figures(self.ghz())),
            ),
            (
                310.0,
                88.0,
                "lf-box",
                "run time",
                duration(self.seconds()),
                String::new(),
            ),
        ];
        for (x, w, class, label, value, under) in &terms {
            svg.rect((*x, 6.0, *w, 62.0), 6.0, class);
            svg.text((x + w / 2.0, 22.0), "lf-mid lf-tiny lf-muted", label);
            svg.text((x + w / 2.0, 43.0), "lf-mid lf-bold", value);
            svg.text((x + w / 2.0, 59.0), "lf-mid lf-tiny lf-muted", under);
        }
        for (x, sign) in [(107.0, "×"), (205.0, "×"), (303.0, "=")] {
            svg.text((x, 42.0), "lf-mid lf-bold", sign);
        }
        // A scale of twelve powers of ten, from 10 ns to 10 000 s.
        let place = |seconds: f64| 20.0 + 30.0 * (seconds.log10() + 8.0).clamp(0.0, 12.0);
        let at = place(self.seconds());
        svg.line((20.0, 124.0), (380.0, 124.0), "lf-line");
        svg.rect((20.0, 120.0, at - 20.0, 8.0), 2.0, "lf-fill-accent");
        for (seconds, label) in [
            (1e-6, "1 µs"),
            (1e-3, "1 ms"),
            (1.0, "1 s"),
            (60.0, "1 min"),
            (3600.0, "1 h"),
        ] {
            let x = place(seconds);
            svg.line((x, 118.0), (x, 132.0), "lf-line lf-thin");
            svg.text((x, 146.0), "lf-mid lf-tiny lf-muted", label);
        }
        svg.line((at, 108.0), (at, 134.0), "lf-accent-line");
        svg.text(
            (at.clamp(40.0, 360.0), 100.0),
            "lf-mid lf-small lf-bold",
            &duration(self.seconds()),
        );
        svg.text(
            (200.0, 162.0),
            "lf-mid lf-tiny lf-muted",
            "each mark on the scale is a thousand or sixty times the one before",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Iterations of the loop",
                (0.0, f64::from(COUNTS - 1), 1.0),
                f64::from(self.count),
                count_text(self.iterations()),
            ),
            slider(
                "per",
                "Instructions per iteration",
                (1.0, 400.0, 1.0),
                f64::from(self.per),
                self.per.to_string(),
            ),
            slider(
                "cpi",
                "Cycles per instruction",
                (0.25, 4.0, 0.25),
                self.cpi(),
                three_figures(self.cpi()),
            ),
            slider(
                "ghz",
                "Clock rate",
                (0.5, 5.0, 0.1),
                self.ghz(),
                format!("{} GHz", three_figures(self.ghz())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("n") {
            self.count = stepped(value, 0, COUNTS - 1);
        }
        if let Some(value) = action.set("per") {
            self.per = stepped(value, 1, 400);
        }
        if let Some(value) = action.set("cpi") {
            self.quarters = stepped(value * 4.0, 1, 16);
        }
        if let Some(value) = action.set("ghz") {
            self.tenths = stepped(value * 10.0, 5, 50);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} iterations × {} = {} instructions; with a CPI of {} at {} GHz ({} per cycle) the run takes {}.",
            count_text(self.iterations()),
            match self.per {
                1 => "1 instruction each".to_owned(),
                per => format!("{per} instructions each"),
            },
            count_text(self.instructions()),
            three_figures(self.cpi()),
            three_figures(self.ghz()),
            duration(self.period()),
            duration(self.seconds())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let near =
            |want: &str, value: f64| want.parse::<f64>().is_ok_and(|w| (w - value).abs() < 1e-9);
        all_wanted(goal, |key, want| match key {
            "n" => want.parse() == Ok(self.iterations()),
            "per" => want.parse() == Ok(self.per),
            "cpi" => near(want, self.cpi()),
            "ghz" => near(want, self.ghz()),
            "below" => want.parse::<f64>().is_ok_and(|w| self.seconds() < w),
            "above" => want.parse::<f64>().is_ok_and(|w| self.seconds() > w),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn slide(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    /// `program` run to its `ebreak`, with x0 checked after every step.
    fn ran(program: Program, n: i32) -> Machine {
        let mut machine = Machine::load(&program.code(n), program.data());
        for _ in 0..10_000 {
            if machine.step().is_none() {
                break;
            }
            assert_eq!(machine.reg(0), 0, "x0 changed");
        }
        assert!(machine.halted, "{program:?} did not stop");
        machine
    }

    #[test]
    fn the_six_known_words() {
        let known = [
            (Instr::addi(1, 0, 5), 0x0050_0093, "addi x1, x0, 5"),
            (Instr::add(3, 1, 2), 0x0020_81B3, "add x3, x1, x2"),
            (Instr::sub(3, 1, 2), 0x4020_81B3, "sub x3, x1, x2"),
            (Instr::beq(1, 2, 8), 0x0020_8463, "beq x1, x2, 8"),
            (Instr::lw(5, 8, 2), 0x0081_2283, "lw x5, 8(x2)"),
            (Instr::sw(5, 8, 2), 0x0051_2423, "sw x5, 8(x2)"),
        ];
        for (instr, word, asm) in known {
            assert_eq!(encode(instr), word, "{asm}");
            assert_eq!(decode(word), Some(instr), "{asm}");
            assert_eq!(instr.asm(), asm);
        }
        // The no-op the lesson names, and the stop.
        assert_eq!(encode(Instr::addi(0, 0, 0)), 0x0000_0013);
        assert_eq!(decode(0x0010_0073), Some(Instr::Ebreak));
        assert_eq!(decode(0), None);
        // The lesson's way to cut a word up.
        let word: u32 = 0x0081_2283;
        assert_eq!(((word >> 7) & 0x1F, (word >> 15) & 0x1F), (5, 2));
        assert_eq!((word.cast_signed()) >> 20, 8);
        assert_eq!(0xFFF0_8093_u32.cast_signed() >> 20, -1);
        assert_eq!(decode(0xFFF0_8093), Some(Instr::addi(1, 1, -1)));
    }

    #[test]
    fn every_instruction_comes_back_from_its_word() {
        let mut all = vec![Instr::add(31, 30, 29), Instr::sub(4, 8, 16), Instr::Ebreak];
        for imm in [-2048, -20, -1, 0, 1, 5, 64, 2047] {
            all.push(Instr::addi(31, 17, imm));
            all.push(Instr::lw(9, imm, 30));
            all.push(Instr::sw(21, imm, 10));
        }
        for imm in [-4096, -20, -8, -4, 0, 4, 8, 2048, 4092] {
            all.push(Instr::beq(1, 31, imm));
            all.push(Instr::bne(16, 15, imm));
            all.push(Instr::blt(7, 8, imm));
        }
        for imm in [-1_048_576, -12, 0, 4, 40, 2048, 1_048_572] {
            all.push(Instr::jal(1, imm));
        }
        for instr in all {
            assert_eq!(decode(encode(instr)), Some(instr), "{}", instr.asm());
        }
        // Words for the instructions the six do not cover, worked out by
        // hand from the RV32I layout.
        assert_eq!(encode(Instr::bne(1, 0, -8)), 0xFE00_9CE3);
        assert_eq!(encode(Instr::blt(4, 3, 8)), 0x0032_4463);
        assert_eq!(encode(Instr::jal(0, -12)), 0xFF5F_F06F);
    }

    #[test]
    fn each_program_ends_with_its_answer() {
        let sum = ran(Program::Sum, 5);
        assert_eq!((sum.reg(2), sum.reg(1), sum.steps), (15, 0, 17));
        assert_eq!(sum.pc, 0x14, "PC stays on the ebreak");
        for n in 1..=20 {
            let sum = ran(Program::Sum, n);
            assert_eq!(sum.reg(2).cast_signed(), n * (n + 1) / 2);
            assert_eq!(sum.steps.cast_signed(), 2 + 3 * n);
        }
        // The lesson's question: 100 in place of 5.
        assert_eq!(ran(Program::Sum, 100).steps, 302);

        let max = ran(Program::Max, 0);
        assert_eq!((max.reg(3), max.reg(1), max.steps), (9, 0x50, 26));
        assert_eq!(max.word(0x50), Some(9), "the largest is stored");
        assert_eq!(max.word(0x44), Some(9), "the array is as it was");
        assert_eq!(Program::Max.code(0).len(), 11);

        let fib = ran(Program::Fib, 8);
        assert_eq!((fib.reg(1), fib.reg(2)), (21, 34));
        assert_eq!(ran(Program::Fib, 20).reg(1), 6765);

        let div = ran(Program::Div, 17);
        assert_eq!((div.reg(3), div.reg(1)), (3, 2));
        let div = ran(Program::Div, 4);
        assert_eq!((div.reg(3), div.reg(1)), (0, 4));
        let div = ran(Program::Div, 99);
        assert_eq!((div.reg(3), div.reg(1)), (19, 4));
    }

    #[test]
    fn x0_stays_zero() {
        let code = [
            Instr::addi(0, 0, 7),
            Instr::add(1, 0, 0),
            Instr::jal(0, 4),
            Instr::lw(0, 64, 0),
            Instr::Ebreak,
        ];
        let mut machine = Machine::load(&code, &[-1]);
        let first = machine.step().expect("it runs");
        assert_eq!(first.wrote, None, "nothing was written");
        while machine.step().is_some() {
            assert_eq!(machine.reg(0), 0);
        }
        assert!(machine.halted);
        assert_eq!((machine.reg(0), machine.reg(1), machine.steps), (0, 0, 4));
    }

    #[test]
    fn the_machine_says_what_it_did() {
        let mut machine = Machine::load(&Program::Sum.code(5), &[]);
        let said: Vec<String> = (0..5)
            .filter_map(|_| machine.step())
            .map(|e| e.full)
            .collect();
        assert_eq!(said[0], "x1 ← x0 + 5 = 0 + 5 = 5");
        assert_eq!(said[2], "x2 ← x2 + x1 = 0 + 5 = 5");
        assert_eq!(said[3], "x1 ← x1 − 1 = 5 − 1 = 4");
        assert_eq!(
            said[4],
            "x1 − x0 = 4 − 0 = 4, not zero, so bne branches: PC ← 0x10 − 8 = 0x08"
        );
        assert_eq!(machine.pc, 0x08);

        // A branch takes its offset from its own address: the lesson's
        // question about bne at 0x20 with x2 = 3.
        let mut max = Machine::load(&Program::Max.code(0), Program::Max.data());
        while !(max.pc == 0x20 && max.reg(2) == 3) {
            max.step().expect("it gets there");
        }
        max.step();
        assert_eq!(max.pc, 12);

        // blt compares as signed numbers: −1 is less than 1.
        let code = [
            Instr::addi(1, 0, -1),
            Instr::addi(2, 0, 1),
            Instr::blt(1, 2, 8),
            Instr::addi(3, 0, 1),
            Instr::Ebreak,
        ];
        let mut machine = Machine::load(&code, &[]);
        while machine.step().is_some() {}
        assert_eq!((machine.reg(3), machine.steps), (0, 3));

        // Memory is one: the program can be read as data, a word that is
        // no instruction stops the machine, and so does a wild address.
        let code = [
            Instr::lw(1, 0, 0),
            Instr::sw(1, 0x44, 0),
            Instr::jal(2, 0x38),
        ];
        let mut machine = Machine::load(&code, &[0]);
        while machine.step().is_some() {}
        assert_eq!(machine.reg(1), encode(code[0]));
        assert_eq!(machine.word(0x44), Some(encode(code[0])));
        assert_eq!((machine.reg(2), machine.pc), (12, 0x40));
        assert!(machine.halted);
        let mut wild = Machine::load(&[Instr::lw(1, 126, 0)], &[]);
        let effect = wild.step().expect("it runs");
        assert!(effect.full.contains("outside memory"), "{}", effect.full);
        assert!(wild.halted);
    }

    #[test]
    fn the_processor_steps_runs_and_stops() {
        let mut p = Processor::new(&fig("cpu-machine"));
        assert!(p.reached("pc=0&program=sum&next=addi&halted=0"));
        assert!(p.readout().contains("addi x1, x0, 5"), "{}", p.readout());
        let drawn = p.draw();
        for part in ["00500093", "bne", "ebreak", "0x14", "x4", "0x50"] {
            assert!(drawn.contains(part), "the drawing lacks {part}");
        }
        for _ in 0..3 {
            p.act(&press("step"));
        }
        assert!(p.reached("x2=5&pc=0x0C&steps=3"), "{}", p.readout());
        assert!(p.readout().contains("x2 ← x2 + x1 = 0 + 5 = 5"));
        assert!(p.draw().contains("lf-flash"));
        // A tick does nothing until Run is pressed.
        p.act(&Action::Tick);
        assert!(p.reached("steps=3") && p.ticking().is_none());
        p.act(&press("run"));
        let mut ticks = 0;
        while p.ticking().is_some() {
            p.act(&Action::Tick);
            ticks += 1;
            assert!(ticks < 100, "it never stops");
        }
        assert!(p.reached("halted=1&x2=15&x1=0&steps=17&next=ebreak"));
        let said = p.readout();
        assert!(said.contains("after 17 instructions"), "{said}");
        // Stopped: Step and Run do nothing more.
        p.act(&press("step"));
        p.act(&press("run"));
        assert!(p.reached("steps=17") && p.ticking().is_none());
        p.act(&press("reset"));
        assert!(p.reached("pc=0&x2=0&steps=0&halted=0"));

        for (option, goal) in [
            (1, "halted=1&x3=9&m0x50=9&m80=9&program=max"),
            (2, "halted=1&x1=21&x2=34&program=fib"),
            (3, "halted=1&x3=3&x1=2&program=div"),
        ] {
            p.act(&choose("program", option));
            assert!(p.reached("steps=0&halted=0"));
            assert!(!p.reached(goal));
            p.act(&press("run"));
            for _ in 0..200 {
                p.act(&Action::Tick);
            }
            assert!(p.reached(goal), "{goal}: {}", p.readout());
            assert!(p.ticking().is_none());
        }
        let max = Processor::new(&fig("cpu-machine").set("program", "max"));
        assert!(max.draw().contains("lw") && max.reached("m0x44=9&m0x50=0"));
        let ten = Processor::new(&fig("cpu-machine").set("n", 10));
        assert!(ten.readout().contains("1 to 10"));
    }

    #[test]
    fn the_encoder_makes_the_known_words() {
        let presses = |e: &mut Encoder, fields: &[&str]| {
            for field in fields {
                e.act(&hit(&format!("field:{field}")));
            }
        };
        let mut e = Encoder::new(&fig("cpu-encode").set("op", "add"));
        assert!(e.reached("hex=0x00000033&op=add"));
        presses(&mut e, &["rd", "rd", "rd", "rs1", "rs2", "rs2"]);
        assert!(e.reached("hex=0x002081B3&rd=3&rs1=1&rs2=2"));
        assert!(e.reached("hex=002081b3"));
        let drawn = e.draw();
        for part in [
            "add x3, x1, x2",
            "0x002081B3",
            "data-hit=\"field:rd\"",
            "funct7",
            "31–25",
        ] {
            assert!(drawn.contains(part), "the drawing lacks {part}");
        }
        assert!(e.readout().contains("rs2 00010 (x2)"), "{}", e.readout());
        e.act(&choose("op", 1));
        assert!(e.reached("hex=0x402081B3&op=sub"));
        // The slider does nothing to an instruction with no constant.
        e.act(&slide("imm", 8.0));
        assert!(e.reached("hex=0x402081B3"));

        let spec = fig("cpu-encode").set("op", "addi").set("rd", 1);
        let mut e = Encoder::new(&spec.set("imm", 5));
        assert!(e.reached("hex=0x00500093&imm=5"));
        e.act(&choose("op", 3));
        presses(&mut e, &["rd", "rd", "rd", "rd", "rs1", "rs1"]);
        e.act(&slide("imm", 8.0));
        assert!(e.reached("hex=0x00812283&op=lw"), "{}", e.readout());
        // sw x5, 8(x2): rs2 takes the 5, and rd is not there to press.
        e.act(&choose("op", 4));
        presses(&mut e, &["rs2", "rs2", "rs2", "rs2", "rs2", "rd"]);
        assert!(e.reached("hex=0x00512423&op=sw"), "{}", e.readout());
        assert!(!e.draw().contains("field:rd") && !e.reached("rd=5"));
        // beq x1, x2, 8: the offset moves four bytes at a time.
        e.act(&choose("op", 5));
        e.act(&slide("imm", 10.0));
        assert!(e.reached("imm=8"));
        presses(&mut e, &["rs1"; 7]);
        presses(&mut e, &["rs2"; 5]);
        assert!(e.reached("hex=0x00208463&rs1=1&rs2=2"), "{}", e.readout());
        e.act(&slide("imm", -16.0));
        assert_eq!(decode(e.word()), Some(Instr::beq(1, 2, -16)));
        assert!(e.draw().contains("imm[12|10:5]"));
        // With nothing set it is the no-op.
        assert!(Encoder::new(&fig("cpu-encode")).reached("hex=0x13"));
    }

    #[test]
    fn the_run_time_is_the_three_terms_multiplied() {
        let mut t = RunTime::new(&fig("cpu-time"));
        assert_eq!((t.iterations(), t.per), (1_000_000, 3));
        assert!((t.seconds() - 1e-3).abs() < 1e-12);
        assert!(
            t.readout().contains("the run takes 1 ms"),
            "{}",
            t.readout()
        );
        // The lesson's worked number: n = 10⁶ at 2 GHz, 1.5 ms.
        t.act(&slide("ghz", 2.0));
        assert!((t.seconds() - 1.5e-3).abs() < 1e-12);
        assert!(t.draw().contains("1.5 ms") && t.draw().contains("0.5 ns"));
        // And its question: 10⁹ iterations of 3 at 4 GHz, 0.75 s.
        t.act(&slide("n", 18.0));
        t.act(&slide("ghz", 4.0));
        assert_eq!(t.instructions(), 3_000_000_000);
        assert!((t.seconds() - 0.75).abs() < 1e-12);
        assert!(t.reached("n=1000000000&per=3&cpi=1&ghz=4&below=0.8&above=0.7"));
        t.act(&slide("cpi", 0.25));
        t.act(&slide("per", 400.0));
        assert!((t.seconds() - 25.0).abs() < 1e-9);
        let counts: Vec<u64> = (0..7).map(count_at).collect();
        assert_eq!(counts, [1000, 2000, 5000, 10_000, 20_000, 50_000, 100_000]);
        assert_eq!(count_at(COUNTS - 1), 1_000_000_000);
        assert_eq!(duration(0.25e-9), "0.25 ns");
        assert_eq!(duration(3200.0), "53.3 min");
        assert_eq!(count_text(800_000), "800\u{202f}000");
        assert_eq!(count_text(1_500_000_000), "1.5 billion");
    }

    /// The actions that answer a goal question, by its key.
    fn answer(key: &str) -> Vec<Action> {
        let fields = |fields: &[&str]| -> Vec<Action> {
            fields.iter().map(|f| hit(&format!("field:{f}"))).collect()
        };
        match key {
            "falls" => (0..16).map(|_| press("step")).collect(),
            "encadd" => fields(&["rd", "rd", "rd", "rs1", "rs2", "rs2"]),
            "declw" => {
                let mut actions = vec![choose("op", 3)];
                actions.extend(fields(&["rd", "rd", "rd", "rd", "rs1", "rs1"]));
                actions.push(slide("imm", 8.0));
                actions
            }
            "compiled" => vec![slide("per", 7.0)],
            _ => panic!("no answer written for the goal {key}"),
        }
    }

    #[test]
    fn every_goal_can_be_reached() {
        let lesson = processor();
        let mut goals = 0;
        for q in lesson.questions() {
            let Answer::Goal { goal } = &q.answer else {
                continue;
            };
            goals += 1;
            let spec = q.figure.as_ref().expect("a goal has a figure");
            let mut f = figure(spec).expect("the figure is one of these");
            assert!(!f.reached(goal), "{}: reached before a move", q.id);
            let key = q.id.rsplit('.').next().unwrap_or_default();
            for action in answer(key) {
                f.act(&action);
            }
            assert!(f.reached(goal), "{}: {}", q.id, f.readout());
        }
        assert_eq!(goals, 4);
        // The falls goal is the fifth arrival at the bne, not the first,
        // and one instruction more is one too many.
        let mut p = Processor::new(&fig("cpu-machine"));
        for _ in 0..4 {
            p.act(&press("step"));
        }
        assert!(p.reached("pc=0x10") && !p.reached("pc=0x10&x1=0"));
        for _ in 0..12 {
            p.act(&press("step"));
        }
        assert!(p.reached("pc=0x10&x1=0&x2=15"));
        p.act(&press("step"));
        assert!(!p.reached("pc=0x10&x1=0") && p.reached("pc=0x14"));
        // The compiled goal starts at 5 s and needs 7 or fewer.
        let spec = fig("cpu-time").set("n", 100_000_000).set("per", 150);
        let mut t = RunTime::new(&spec.set("cpi", 1).set("ghz", 3));
        assert!((t.seconds() - 5.0).abs() < 1e-9, "{}", t.readout());
        t.act(&slide("per", 8.0));
        assert!(!t.reached("below=0.25"));
        t.act(&slide("per", 7.0));
        assert!(t.reached("below=0.25"));
    }

    #[test]
    fn the_lesson_is_the_shape_the_rules_ask() {
        let lesson = processor();
        assert_eq!(lesson.id, "bits.cpu");
        let steps = lesson.steps.len();
        assert!((16..=24).contains(&steps), "{steps} steps");
        let questions = lesson.questions().count();
        assert!((7..=10).contains(&questions), "{questions} questions");
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        assert!(matches!(lesson.steps.last(), Some(Step::Text { .. })));
        let mut texts = 0;
        let mut after_figure = false;
        let mut ids = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            let text = matches!(step, Step::Text { .. });
            texts = if text { texts + 1 } else { 0 };
            assert!(texts <= 2, "three text steps in a row");
            assert!(!(after_figure && text), "a figure with nothing to do");
            after_figure = matches!(step, Step::Figure { .. });
            let spec = match step {
                Step::Figure { figure, .. } => Some(figure),
                Step::Question(q) => q.figure.as_ref(),
                _ => None,
            };
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("cpu-"));
                let f = figure(spec).expect("the figure is one of these");
                let (w, h) = f.size();
                assert!(w <= 400 && h <= 340);
                assert!(f.controls().len() <= 4);
                assert!(f.readout().ends_with('.'));
                ids.insert(spec.id.clone());
            }
        }
        assert_eq!(ids.len(), 3);
        assert!(figure(&fig("cache-sim")).is_none());
    }
}
