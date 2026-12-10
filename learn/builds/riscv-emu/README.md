# riscv-emu

The build of the course *How bits move*: an emulator for RV32I, the 32-bit
base instruction set of RISC-V, written in Rust, and then a cache simulator
fed by the memory accesses of the programs the emulator runs.

When it is finished you will have written a processor in software: the
decoder, the ALU, the registers, memory, the fetch-decode-execute loop, a
loader for real executables, and a model of the cache in front of memory.
Every lesson of the course is one part of it.

This folder is the starter. `src/lib.rs` holds the whole public interface
with its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies and no toolchain to
install beyond Rust itself.

## Start

1. Copy this folder into a new repository of your own. The finished build
   is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/riscv-emu ~/code/riscv-emu
   cd ~/code/riscv-emu
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!` of
   a function you have yet to write.

   ```bash
   cargo test --test m1_decode
   ```

3. Open `src/lib.rs` and `tests/m1_decode.rs` side by side, and make the
   tests pass one at a time.

## The rules

- **Write it yourself.** No copying from another emulator, and no asking
  an assistant to write the code. Ask it to explain an error message or a
  piece of Rust, the way you would ask a colleague. The point is what you
  can do afterwards, and a build you did not write is worth nothing in a
  portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the manual disagree, read the manual again, then
  the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Measure, and write the numbers down** in the app as you go, not only
  at the end.

## The specification

*The RISC-V Instruction Set Manual, Volume I: Unprivileged ISA*, chapter
"RV32I Base Integer Instruction Set". It is published by RISC-V
International and is free. The chapter is short. You need its instruction
formats, its immediate encodings, and the tables of opcodes in the
chapter of instruction set listings near the end of the volume. Keep it
open while you work: looking things up in it is part of the build.

The interface you are filling in is documented in `src/lib.rs`. To read
it as pages:

```bash
cargo doc --open
```

## The milestones

Each has one test file. A milestone is done when its command passes, and
all the earlier ones still do.

**1. Decode.** `cargo test --test m1_decode`

Build the field extractors, the five immediates, and `decode`: a 32-bit
word becomes an `Instr`, or is refused. Afterwards you know why the
formats are laid out as they are, how sign extension works, and why the B
and J immediates are scrambled. In Rust: enums that carry data, `match`,
`Option`, and casts between `u32` and `i32`.

**2. Arithmetic.** `cargo test --test m2_arithmetic`

Build `alu`, the `Cpu` with its registers, and `execute` for the
register-register and register-immediate operations. Afterwards you know
that one adder serves signed and unsigned numbers alike, what wrap-around
is, and why x0 is hard-wired to zero. In Rust: structs, `&mut self`,
wrapping arithmetic.

**3. Memory.** `cargo test --test m3_memory`

Build `Memory`, and the loads and stores: `lb`, `lbu`, `lh`, `lhu`, `lw`,
`sb`, `sh`, `sw`. Afterwards you know little-endian layout byte by byte,
sign extension on a load, and what makes an address bad. In Rust:
`Result`, the `?` operator, slices and their bounds.

**4. Control.** `cargo test --test m4_control`

Build `load_program` and `step`: fetch, decode, execute. Then the
branches, `jal`, `jalr`, `lui` and `auipc`. Afterwards you know the loop a
processor runs, that a branch is a change of the PC and nothing more, how
a call and a return work, and how `lui` and `addi` build any constant.

**5. Programs.** `cargo test --test m5_programs`

Build `run`, the `ecall` convention and the output buffer. Whole programs
now run to their end: a sum, Fibonacci, the maximum of an array, a bubble
sort in memory, text output, recursion on a stack. Afterwards you know how
a program asks its environment for a service, and what a stack frame is.

**6. ELF.** `cargo test --test m6_elf`

Build `parse_elf` and `load_elf`. Afterwards you know what an executable
file is: a header, segments, an entry point, and why zeroed data takes no
room in the file. From here on your emulator runs programs a compiler
made.

**7. The cache.** `cargo test --test m7_cache`

Build the trace of memory accesses, and `Cache`: size, line size,
associativity, least-recently-used replacement. Afterwards you know why
the order of a loop decides its speed: lines, sets and tags, and the two
reasons for a miss, too little room and too many lines wanting the same
set.

Run everything at any time with `cargo test`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

Near the top of `src/lib.rs`, `#![allow(unused_variables)]` is there
because the parameters of a `todo!()` body are unused. Delete it when the
last `todo!` is gone.

### How the tests are written

Every program in the tests is a list of instruction words with the
assembly beside each:

```rust
0x00500093, // addi x1, x0, 5
0x002081b3, // add x3, x1, x2
0xfe209ee3, // bne x1, x2, -4         # to 8
```

A branch or jump target is written as its offset from the instruction, in
bytes. Text after `#` is a remark. From milestone 5 on the registers go by
their usual names:

| Name | Register | Used for |
|---|---|---|
| `zero` | x0 | Always 0 |
| `ra` | x1 | The return address |
| `sp` | x2 | The stack pointer |
| `gp`, `tp` | x3, x4 | Pointers the tests do not use |
| `t0` to `t2` | x5 to x7 | Scratch |
| `s0`, `s1` | x8, x9 | Kept across calls |
| `a0` to `a7` | x10 to x17 | Arguments and results |
| `s2` to `s11` | x18 to x27 | Kept across calls |
| `t3` to `t6` | x28 to x31 | Scratch |

The names are a convention between programs. The processor does not know
them: to your emulator they are x0 to x31, and only x0 is special.

## The `ecall` convention

A program asks the emulator for a service by putting a number in `a7`
(x17) and executing `ecall`. The numbers are the ones Linux uses on
RISC-V.

| `a7` | Service | Arguments | Answer |
|---|---|---|---|
| 93 | exit | `a0`: the exit code | Does not return. `step` answers `Status::Exited(code)` and `run` answers the code. |
| 64 | write | `a0`: a file descriptor, ignored. `a1`: the address of the bytes. `a2`: how many. | The bytes are appended to the output buffer (`Cpu::output`). `a0` becomes the number written. |

Any other number is `Error::UnknownEcall`. `ebreak` is
`Error::Breakpoint`.

## Running your own programs

After milestone 6 the emulator loads real executables. Two more steps make
it a tool.

**A command.** Add `src/main.rs` that takes the path of an ELF file, loads
it into a `Cpu` with 1 MiB of memory, runs it, prints its output and exits
with its exit code. It is about twenty lines, and it is the thing you will
show people.

**A program.** Rust can compile for RV32I with no operating system
underneath. Install the target once:

```bash
rustup target add riscv32i-unknown-none-elf
```

Make a second crate inside your repository, in `programs/hello`, with
these four files. It is a crate by itself (the empty `[workspace]` says
so), because it is compiled for another machine than the emulator is.

`programs/hello/Cargo.toml`:

```toml
[package]
name = "hello"
version = "0.1.0"
edition = "2024"

[workspace]
```

`programs/hello/.cargo/config.toml`:

```toml
[build]
target = "riscv32i-unknown-none-elf"

[target.riscv32i-unknown-none-elf]
rustflags = ["-C", "link-arg=-Tlink.x"]
```

`programs/hello/link.x`, the linker script. It says where the program's
pieces go in memory: everything in one block of RAM that starts at
`0x1000` and ends at 1 MiB, with the stack growing down from the top.

```text
ENTRY(_start)

MEMORY
{
  RAM (rwx) : ORIGIN = 0x00001000, LENGTH = 1020K
}

SECTIONS
{
  .text : { *(.text._start) *(.text .text.*) } > RAM
  .rodata : { *(.rodata .rodata.*) *(.srodata .srodata.*) } > RAM
  .data : { *(.data .data.*) *(.sdata .sdata.*) } > RAM
  .bss : { *(.bss .bss.*) *(.sbss .sbss.*) *(COMMON) } > RAM
  _stack_top = ORIGIN(RAM) + LENGTH(RAM);
  /DISCARD/ : { *(.eh_frame) *(.eh_frame_hdr) }
}
```

`programs/hello/src/main.rs`:

```rust
#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::panic::PanicInfo;

// The first instructions to run: set the stack pointer, call `main`, and
// exit with what it returned.
global_asm!(
    ".section .text._start",
    ".global _start",
    "_start:",
    "    la sp, _stack_top",
    "    call main",
    "    li a7, 93",
    "    ecall",
);

/// Write `text` to the emulator's output.
fn write(text: &[u8]) {
    // SAFETY: the emulator's write call reads the bytes and changes only a0.
    unsafe {
        asm!(
            "ecall",
            inlateout("a0") 1usize => _,
            in("a1") text.as_ptr(),
            in("a2") text.len(),
            in("a7") 64usize,
        );
    }
}

#[unsafe(no_mangle)]
extern "C" fn main() -> u32 {
    write(b"Hello from Rust on RV32I\n");
    0
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    // SAFETY: the emulator's exit call does not return.
    unsafe { asm!("ecall", in("a0") 101usize, in("a7") 93usize, options(noreturn)) }
}
```

Build it, look at what the linker made, and run it:

```bash
cd programs/hello
cargo build --release
readelf -l target/riscv32i-unknown-none-elf/release/hello
cd ../..
cargo run --release -- programs/hello/target/riscv32i-unknown-none-elf/release/hello
```

`readelf -l` lists the program headers your loader reads: the `LOAD`
segments, and a few of other types that it must skip.

RV32I has no multiply or divide instruction. The compiler knows, and calls
small routines of its own instead, so `a * b` in your Rust program still
works; it is only slow.

## What to measure

Record these in the app, on the build's page. A number that is written
down with its date is worth more than a faster one you only remember.

**Speed, in millions of emulated instructions a second.** A bench is
included:

```bash
cargo run --release --example bench
```

It runs a loop of three instructions thirty million times, five times
over, and prints the best. Without `--release` the figure means nothing.
Record it when milestone 5 first passes, and again after each change you
make for speed, with a note saying what the change was. A plain
implementation, which decodes every instruction each time it meets it,
manages roughly a hundred million a second on one core of a server; yours
will differ with your machine.

**The cache's miss rate, against what you predict.** After milestone 7,
take the two matrix walks from `tests/m7_cache.rs` (they take the
matrix's address, rows and columns in `a0`, `a1` and `a2`) and run this
experiment:

- a matrix of 256 × 256 words of 4 bytes, 256 KiB in all;
- a cache of 32 KiB with lines of 64 bytes and 8 ways, a common shape
  for a first-level data cache.

Put the matrix at address `0x1000`, as the tests do, and give the
processor 1 MiB of memory.

Before you run it, work out the miss rate of each walk on paper, as a
percentage. Then measure, and record both.

- By rows, sixteen words share a line, so one access in sixteen misses.
- By columns, each step lands a whole row further on. Work out how many
  lines a column touches, which sets they fall into, and how many places
  those sets have.

Then make the matrix 250 columns wide instead of 256 and measure by
columns again. The miss rate changes by more than a factor of ten.
Explain why before you move on: it is the reason sizes that are powers of
two are sometimes the slow ones.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **Decode once.** Keep the decoded form of each instruction and reuse it
  the next time the PC comes by. Measure before and after.
- **An instruction cache.** Record fetches as well, and model a second
  cache for them, as a real processor has.
- **Two levels.** A small fast cache in front of a large slow one, with
  the misses of the first feeding the second.
- **The M extension.** `mul`, `div` and `rem`, from the manual's chapter
  on the M extension. Compile for `riscv32im-unknown-none-elf` then, and
  programs stop calling routines for them.
- **A trace of instructions.** Print each instruction as it executes, in
  assembly. The decoder has done the hard part already.
- **Errors that read well.** Implement `Display` and `std::error::Error`
  for `Error`.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to run a program on it;
- what is implemented and what is not (RV32I, the two `ecall` services,
  the cache model and its limits);
- one design decision you would defend and one you would change;
- your measurements, with the machine they were taken on: the speed, and
  the miss rates beside your predictions;
- the matrix experiment, with the explanation in your own words;
- what you would do next.

Then enter the repository's address on the build's page in the app.
