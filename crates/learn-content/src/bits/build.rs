//! The course's build: a RISC-V emulator, then a cache simulator.
//!
//! The starter crate and its tests are in `learn/builds/riscv-emu`, and a
//! reference solution that proves the tests can pass is in
//! `learn/builds/.reference/riscv-emu`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "riscv".to_owned(),
        title: "A RISC-V emulator and its cache".to_owned(),
        about: "Write a processor in software: an emulator for the RV32I instruction set in Rust that runs real compiled programs, then a cache simulator fed by every memory access they make.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/riscv-emu".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "mips",
                "Emulation speed",
                "million instructions a second",
                false,
            ),
            measure("miss_rows", "Cache misses, matrix by rows", "%", true),
            measure("miss_columns", "Cache misses, matrix by columns", "%", true),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write a processor in software.

First an **emulator** for RV32I, the 32-bit base instruction set of RISC-V. It takes a program as the bytes a compiler produced and does with them what a chip would: fetch an instruction, decode it, execute it, and again. Then a **cache simulator** that is fed every memory access the emulated program makes, and counts the hits and misses a cache of a given shape would have had.

All of it is Rust with no dependencies, and it comes to well under a thousand lines.

**Why it is worth building**

Every lesson of this course is one part of it: the bit fields in the decoder, two's complement in the immediates, the ALU, the registers and memory, the fetch-decode-execute loop, the cache. Reading about a processor leaves you able to recognise one. Writing one leaves you able to predict what your own code costs, which is what this course is for.

It is also a real piece of systems work to show: a binary format parsed by hand, a specification followed to the letter, tests, measurements and a write-up. RISC-V is an open instruction set that real chips implement, so nothing here is a toy version of something else.

**How to start**

The starter is in this repository, in `learn/builds/riscv-emu`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/riscv-emu ~/code/riscv-emu
```

```bash
cd ~/code/riscv-emu && git init && cargo test --test m1_decode
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/lib.rs` holds the whole interface with its documentation; open it beside `tests/m1_decode.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: the conventions the test programs follow, how to compile your own Rust programs for the emulator, and how to take the measurements.

Keep the specification open while you work: *The RISC-V Instruction Set Manual, Volume I: Unprivileged ISA*, the chapter on RV32I. It is in this course's reading.

**The rules**

1. **Write it yourself.** Do not copy from another emulator and do not have an assistant write the code. Ask for an explanation of an error message or of a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Record your measurements here.** The speed when milestone 5 first passes and after every change you make for speed, with a note saying what changed. The two miss rates after milestone 7, beside what you predicted on paper.
4. **Publish it with a write-up.** Push the repository when all seven pass, write its README for a stranger (what it is, what it does and does not implement, one decision you would defend, your numbers and the machine they are from), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**What to measure**

The speed, with the bench that comes with the starter. It prints millions of emulated instructions a second:

```bash
cargo run --release --example bench
```

The cache's miss rate, for one experiment: a matrix of 256 × 256 four-byte words, summed once row by row and once column by column, through a cache of 32 KiB with 64-byte lines and 8 ways. Work out both rates on paper first, then run the two walks from `tests/m7_cache.rs` on your emulator and feed their traces to your cache.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_decode",
            "Decode an instruction",
            "Write the functions that cut a 32-bit word into its fields (`opcode`, `rd`, `funct3`, `rs1`, `rs2`, `funct7`), the five immediates (`imm_i`, `imm_s`, `imm_b`, `imm_u`, `imm_j`), and `decode`, which turns a word into an `Instr` or refuses it.

All six formats are here: R, I, S, B, U and J. The tests give negative immediates, the scrambled offsets of branches and jumps, and words that look almost legal and are not.

Afterwards you can read a RISC-V instruction straight from its hex, and you know why the formats keep the register fields in the same place and why the sign of an immediate is always bit 31. In Rust you will have used enums that carry data, `match`, `Option`, and casts between `u32` and `i32`.",
        ),
        milestone(
            "m2_arithmetic",
            "Registers and the ALU",
            "Write `alu`, the function that is the arithmetic and logic unit, and the `Cpu`: 32 registers with x0 hard-wired to zero, and a program counter. Then `execute` for the integer operations: `add`, `sub`, `and`, `or`, `xor`, `sll`, `srl`, `sra`, `slt`, `sltu` and their immediate forms.

The programs are straight lines: each word is decoded and executed, and nothing is fetched yet.

Afterwards you know that one adder serves signed and unsigned numbers alike, that of these operations only the comparisons and the right shift need to be told which of the two a number is, and what wrapping around at 2³² means in practice. In Rust: structs, `&mut self`, and arithmetic that wraps on purpose.",
        ),
        milestone(
            "m3_memory",
            "Memory, loads and stores",
            "Write `Memory`, a row of bytes addressed from 0, with reads and writes of 1, 2 and 4 bytes in little-endian order. Then the instructions that use it: `lb`, `lbu`, `lh`, `lhu`, `lw`, `sb`, `sh`, `sw`.

An access that does not lie wholly inside memory is an error, not a panic, and it changes nothing. That includes an address so high that adding the length passes 2³².

Afterwards you can say which byte of a word sits at which address, what sign extension does to a loaded byte, and why a bad pointer is caught where it is used. In Rust: `Result`, the `?` operator, and slices.",
        ),
        milestone(
            "m4_control",
            "The loop, branches and jumps",
            "Write `load_program` and `step`: fetch the word at the PC, decode it, execute it. Then everything that moves the PC or uses it: `beq`, `bne`, `blt`, `bge`, `bltu`, `bgeu`, `jal`, `jalr`, `lui` and `auipc`.

The tests run loops: a sum, a count of one bits, a multiplication by shifting and adding.

Afterwards you know the loop that every processor runs, that a branch is a change of the PC and nothing more, how a call leaves a return address and a return uses it, and how `lui` with `addi` builds any 32-bit constant.",
        ),
        milestone(
            "m5_programs",
            "Whole programs",
            "Write `run`, which steps until the program exits, and the `ecall` convention: `a7` = 93 exits with the code in `a0`, and `a7` = 64 writes bytes from memory to an output buffer.

Whole programs now run to their end: the sum 1 to n, Fibonacci, the maximum of an array, a bubble sort in memory, a program that writes text, and a recursive function that keeps its state on a stack.

Afterwards you know how a program asks its environment for a service, what a stack frame holds, and what the registers' names (`a0`, `sp`, `ra`) are a convention for. This is also the first point where the speed is worth measuring.",
        ),
        milestone(
            "m6_elf",
            "Load an ELF executable",
            "Write `parse_elf` and `load_elf`: read the header of an ELF32 file, check that it is a little-endian RISC-V executable, copy each loadable segment to its address, zero what the segment has in memory beyond its bytes in the file, and set the PC to the entry point.

The tests build small valid files in memory, so no toolchain is needed. A file that is cut short or made for another machine is refused with the reason.

Afterwards you know what an executable file is, and your emulator runs programs that a compiler made. The starter's README shows how to compile a Rust program for it.",
        ),
        milestone(
            "m7_cache",
            "The cache simulator",
            "Make the processor record every load and store it executes, and write `Cache`: a model with a size, a line size and an associativity, which replaces the least recently used line of a set.

The tests check exact hit and miss counts for traces short enough to follow by hand, then run a program that sums a matrix by rows and another that sums it by columns, and count the misses of each in caches of several shapes.

Afterwards you can predict the miss rate of a loop from the shape of the cache and the order of the accesses, and you know the two reasons for a miss: too little room, and too many lines wanting the same set.",
        ),
    ]
}

fn milestone(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

fn measure(id: &str, label: &str, unit: &str, lower_is_better: bool) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "riscv");
        assert!(!build.title.is_empty() && !build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches('.').count() == 1 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        // What the owner does is the app's to fill in.
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in ["Cargo.toml", "README.md", "src/lib.rs"] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }

        assert_eq!(build.milestones.len(), 7);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
        }

        // And no test file is left without a milestone.
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, build.milestones.len());
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        assert!(!build.measures.is_empty());
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
        }
        // The speed is the one where more is better.
        let faster: Vec<_> = build
            .measures
            .iter()
            .filter(|m| !m.lower_is_better)
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(faster, ["mips"]);
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        // The brief names what it must: the starter, the first command,
        // the bench, the specification and the reference to leave alone.
        for needed in [
            "learn/builds/riscv-emu",
            "cargo test --test m1_decode",
            "cargo run --release --example bench",
            "Unprivileged ISA",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("riscv").expect("the build is ready");
        assert_eq!(build.course, "bits");
        assert_eq!(build.course_title, "How bits move");
        assert_eq!(build.path, "learn/builds/riscv-emu");
        assert!(starter(&build).join("examples/bench.rs").is_file());
    }
}
