//! The lab: the course on the owner's own machine.
//!
//! Its programs are the crate under `learn/labs/bits`. Every result a
//! question asks for was read off a run of those programs; none depends on
//! the machine they ran on.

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
    Lesson::new("bits", "lab", "See it on your own machine", 75)
        .lab()
        .summary("Measure on your own hardware what the lessons predicted: byte order, overflow, float rounding, cache misses, branch mispredictions and false sharing.")
        .text(
            "The lessons so far explained what a number is and how a processor moves it. This lab is the same ground on real hardware: yours. You run six small programs, and each time you **predict first**, then run, then explain what you see.

You need a terminal and Rust. The programs are in this repository under `learn/labs/bits`: one short file each, with no dependencies. Read each one before you run it.

Do the whole lab on one machine, then again on the other. The numbers will differ between your Mac and your ARM server. The reasons will not, and the questions here ask only for the reasons.",
        )
        .task(
            "**Get the lab.** From the root of the repository, copy it out, so that what you change is yours:

```bash
cp -r learn/labs/bits ~/bits-lab
```

```bash
cd ~/bits-lab
```

```bash
cargo build --release
```

The build takes a few seconds and ends with a line starting `Finished`. It needs Rust 1.85 or newer (`cargo --version` tells you). If `cargo` is missing, install Rust with `rustup` first. If `cargo` answers that it could not choose a version, the machine has a toolchain for this repository only and no default one: `rustup default stable` sets one.

`--release` matters. Without it Cargo makes a **debug build**: not optimised, several times slower, and no guide to what the hardware can do. Every timing in this lab comes from a release build.

Then look into `src/bin/`: each experiment is one file there.",
        )
        .task(
            r#"**Ask the machine what it is.** On Linux:

```bash
lscpu
```

```bash
getconf -a | grep -i CACHE
```

```bash
cat /sys/devices/system/cpu/cpu0/cache/index*/size
```

```bash
numactl --hardware
```

On macOS:

```bash
sysctl -a | grep -E "hw.(ncpu|cachelinesize|l1dcachesize|l2cachesize|memsize)"
```

Write down for each machine: the number of cores, the cache line size, the size of the L1 data cache and of L2 (and of L3 if there is one), and the number of NUMA nodes. You will explain the timings with these.

- `lscpu` also prints the byte order and a `NUMA node(s)` line. `numactl` gives more detail and may need installing (`sudo apt install numactl`). macOS has no `numactl`: a laptop is one node.
- On a virtual machine in a cloud the cache sizes are often hidden: the `size` files do not exist and `getconf` prints 0 for the sizes, though it still gives the line size. The `Model name` from `lscpu` names the core, and its data sheet has the sizes. A Neoverse-N1 core, for one, has 64 KiB of L1 data cache and up to 1 MiB of L2.
- `sysctl` gives sizes in bytes. An Apple-silicon Mac has two kinds of core with different caches, and `sysctl -a | grep perflevel` lists each kind. It also reports a cache line of 128 bytes, where your ARM server reports 64."#,
        )
        .number(
            "lines",
            "A machine reports an L1 data cache of 65 536 bytes and a line size of 64 bytes. How many lines does that cache hold?",
            1024.0,
            "lines",
            "65 536 / 64 = 2¹⁶ / 2⁶ = 2¹⁰ = 1 024. A cache holds whole lines, not loose bytes, so this is its real capacity: 1 024 different places in memory at once, however little of each line you use. Keep the number. One of the experiments below touches 4 000 lines in a row and comes back for more.",
        )
        .task(
            "**Sizes and bytes.** Read `src/bin/sizes.rs`. Before you run it, write down what you expect for:

- the four bytes of `1u32` and of `0x0A0B0C0Du32`, lowest address first;
- the bytes of `-1i32`;
- the bytes of `-3i8`, and of the same number widened to an `i16`.

```bash
cargo run --release --bin sizes
```

Look for three things. A `usize` and a reference are 8 bytes: an address on a 64-bit machine. The least significant byte comes first: both your machines are little-endian, so this output is the same on both, byte for byte. And the last block reads the same four bytes as a `u32`, an `i32` and an `f32`, and gets three different numbers.",
        )
        .word(
            "endian",
            "`sizes` prints the bytes of `1.0f32` as `00 00 80 3f`, lowest address first. Read as one `u32`, what is that value in hex?",
            &["0x3F800000", "3F800000"],
            "The machine is little-endian, so the last byte printed is the most significant: 3F, 80, 00, 00, which is 0x3F800000. That is the float 1.0: sign 0, exponent field 0111 1111 (127, meaning 2⁰), fraction 0. Reading the bytes in the order they are printed gives 0x0000803F, which is how a big-endian machine would take them: 32 831 as an integer, and nowhere near 1.0 as a float. A file of floats written on one kind of machine and read on the other goes wrong in exactly this way.",
        )
        .hint("Little-endian: the byte at the lowest address is the least significant one.")
        .task(
            "**Overflow.** Read `src/bin/overflow.rs`. Predict every line for `127i8 + 1` and for `200u8 + 100`: what does `wrapping_add` give, what `checked_add`, what `saturating_add`? Then run it twice, as a debug build and as a release build:

```bash
cargo run --bin overflow
```

```bash
cargo run --release --bin overflow
```

The two outputs agree until the last part, the plain `+`. Look at what each build does there, and at the message the debug build prints.",
        )
        .choice(
            "debug",
            "In a **debug** build, what does a plain `a + b` do when `a` is `127i8` and `b` is `1i8`?",
            &[
                "It gives −128",
                "It panics: attempt to add with overflow",
                "It gives 127",
                "It does not compile",
            ],
            1,
            "A debug build checks every integer operation and panics when the result does not fit: you saw the message, with the file and line. A release build leaves the checks out for speed, and the same sum wraps to −128 without a word. So a plain `+` that can overflow is a bug either way: it stops the program in testing, or it corrupts a number in production.

Say what you mean in its place. `wrapping_add` always wraps: −128 here, and 200 + 100 in a `u8` is 300 − 256 = 44. `checked_add` returns `None`, so the caller has to deal with it. `saturating_add` stops at the end of the range: 127, or 255 for the `u8`.

It does compile. The compiler refuses an overflow only when it can see both numbers, and the program hides them with `black_box`, as real input is hidden.",
        )
        .task(
            "**Floats.** Read `src/bin/floats.rs`. Predict:

- is `0.1 + 0.2 == 0.3`?
- what is `16777216.0f32 + 1.0`? And `+ 2.0`?
- a list holds 100 000 000 and then a thousand 1s, all `f32`. What is its sum added front to back? And back to front?
- is a NaN equal to itself?

```bash
cargo run --release --bin floats
```

Look at the bits of `0.1 + 0.2` and of `0.3`: they differ by one in the last place. Look at what a thousand additions of 1.0 do to 16 777 216. These results come from the IEEE 754 rules and not from the machine, so both of yours print the same.",
        )
        .number(
            "f32limit",
            "What does `floats` print for `16777216.0f32 + 1.0`?",
            16_777_216.0,
            "",
            "16 777 216 is 2²⁴. An `f32` has 24 bits for its digits, so up to 2²⁴ every whole number has a pattern of its own. Above it the floats are 2 apart, and 16 777 217 does not exist. The true sum lies exactly halfway between 16 777 216 and 16 777 218, and a tie goes to the one whose last bit is 0, which is 16 777 216.

The program shows what follows: add 1.0 a thousand times and the value never moves. A `float32` counter, or a running total kept in a `float32` tensor, stops counting here with no error. An `f64` has 53 bits and lasts until 2⁵³, about 9 × 10¹⁵.",
        )
        .hint("16 777 216 is 2²⁴, and an f32 has 24 bits for its digits. How far apart are the floats just above it?")
        .number(
            "order",
            "The list is 100 000 000 followed by a thousand 1s, all `f32`. Added front to back the program prints 100 000 000. What does it print added back to front?",
            100_001_000.0,
            "",
            "Near 100 000 000 an `f32` can hold only multiples of 8: the value lies between 2²⁶ and 2²⁷, so the last of its 24 bits is worth 2³. Front to back, each `+ 1.0` lands less than half a step above 100 000 000 and is rounded straight back: a thousand additions, nothing gained. Back to front, the ones meet each other first and add exactly to 1 000. Then 1 000 + 100 000 000 = 100 001 000, a multiple of 8, which is stored exactly.

Same numbers, another order, another answer: float addition is not associative. That is why a sum computed in parallel, on a GPU or with SIMD, can differ in its last digits from the same sum in a plain loop. It is also why NumPy's `sum` adds in pairs and not left to right: small with small first loses least.",
        )
        .hint("How far apart are f32 values near 100 000 000? Compare that with 1, and then with 1 000.")
        .multi(
            "nan",
            "`x` is a NaN. Which of these are true?",
            &["x == x", "x != x", "x < 1.0", "!(x >= 1.0)"],
            &[1, 3],
            "Every comparison with a NaN is false, except `!=`, which is true. So `x == x` is false and `x != x` is true: that is the oldest test for a NaN. `x < 1.0` is false, and so is `x >= 1.0`, which makes `!(x >= 1.0)` true. With ordinary numbers \"below 1\" and \"not at least 1\" are the same thing. With a NaN they are not, and a rewrite of one into the other changes what a program does.

You meet it in data work all the time: a filter such as `df[df.x < t]` drops the NaN rows, and so does the opposite filter `df[df.x >= t]`. The two halves no longer add up to the whole.",
        )
        .task(
            "**Rows against columns.** Read `src/bin/traverse.rs`. It keeps an N × N matrix of `u64` in one `Vec`, row after row, and adds it up twice: walking along the rows, and walking down the columns. The same numbers, the same additions.

Predict for N = 60, then for N = 4000: which walk is faster, and by about how much?

```bash
cargo run --release --bin traverse
```

Then find where the columns start to lose:

```bash
cargo run --release --bin traverse -- 60 250 500 1000 2000 4000
```

For each N work out the size of the matrix (8 × N × N bytes) and set it beside the cache sizes you wrote down. While the whole matrix fits in a cache the order hardly matters. The gap opens as the matrix outgrows them, by degrees and not at one sharp N. On a Neoverse-N1 server the columns took about 5 times as long at N = 4000; your figure will be your machine's own.

Time on a quiet machine, and run it twice: if two runs disagree, something else was using the processor.

Optional, on Linux: let the processor count its own cache misses.

```bash
perf stat -e cache-misses,branch-misses ./target/release/traverse 4000 rows
```

```bash
perf stat -e cache-misses,branch-misses ./target/release/traverse 4000 columns
```

`perf` may need installing (`sudo apt install linux-perf` on a recent Ubuntu or Debian). If it answers that access is limited, run it with `sudo`. A virtual machine may not offer the counters at all. Which cache the `cache-misses` event counts depends on the processor, so compare the two runs with each other and do not lean on the number itself.",
        )
        .choice(
            "rows",
            "For the 4 000 × 4 000 matrix, which walk is faster, and why?",
            &[
                "By rows: neighbours in a row share a cache line, and the walk is one the prefetcher can follow",
                "By rows: it executes fewer instructions",
                "By columns: each step skips a whole row, so less memory is touched",
                "Neither: both read the same 16 million numbers and do the same additions",
            ],
            0,
            "By rows each read is 8 bytes after the one before, so eight reads in a row fall in one 64-byte line. The first may miss; the other seven cannot. And the walk is so regular that the prefetcher has the next lines ready before they are asked for.

By columns each read is a whole row, 32 000 bytes, after the one before: a different line every time. The walk returns to a line only after touching 3 999 others, more than a first-level cache holds, so by then the line has been pushed out and nearly every read is served from further away.

Both walks run the same additions, the same number of times, which is why counting instructions predicts nothing here. And for N = 60 the matrix is 28 800 bytes: it sits in L1 whichever way you walk, and the two times are close.

NumPy lays an array out by rows unless told otherwise, so a loop over the columns of a large array makes the slow walk. A column store such as Parquet keeps each column together for the same reason: a scan of one column then walks neighbours.",
        )
        .about(
            "missrate",
            "The matrix is 4 000 × 4 000 `u64` and a cache line is 64 bytes. Walking by rows from an empty cache, with no prefetching, what percentage of the reads miss?",
            12.5,
            0.1,
            "%",
            "A line holds 64 / 8 = 8 numbers. The first read of each line misses and brings the whole line in; the next seven hit. One in eight is 12.5%. By columns, with a matrix this size, close to every read misses the first-level cache: the same additions, eight times the misses, before the prefetcher widens the gap further.

With lines of 128 bytes sixteen numbers would share a line, and the answer would be 6.25%.",
        )
        .hint("How many u64 fit in one line? Only the first read of a line can miss.")
        .task(
            "**A branch you can and cannot guess.** Read `src/bin/branches.rs`. It adds up the bytes that are at least 128, in 262 144 random bytes and then in the same bytes sorted, with three loops:

- `branchy` keeps a real `if`. Compilers are good at removing this one, so a `black_box` inside it holds the branch in place;
- `plain_if` is the same loop as you would write it, left to the compiler;
- `branchless` has no `if` at all.

Predict for each loop: is shuffled or sorted data faster, or are they equal?

```bash
cargo run --release --bin branches
```

Read the `branchy` line first, then the other two. On a Neoverse-N1 server the shuffled data took about 4 times as long in `branchy`, and the same time as sorted in the other two. If your `branchy` times are equal as well, the program says what that means.

Optional, on Linux, with the same caveats for `perf` as before:

```bash
perf stat -e branch-misses ./target/release/branches shuffled
```

```bash
perf stat -e branch-misses ./target/release/branches sorted
```

Each of these runs only the `branchy` loop, on one order of the data.",
        )
        .choice(
            "sorted",
            "Why is the `branchy` loop faster on the sorted bytes?",
            &[
                "Sorted bytes are found in the cache more often",
                "The branch predictor is right almost every time",
                "Fewer bytes pass the test once the data is sorted",
                "The compiler can tell that the data is sorted",
            ],
            1,
            "The loop asks one question of every byte: is it at least 128? In sorted data the answer is no for the first half and yes for the rest. A predictor that says \"the same as last time\" is wrong a couple of times in a whole pass. In shuffled data the answer is a coin toss. No predictor beats one in two, and every wrong guess throws away the instructions already in the pipeline, some ten to twenty cycles of work.

It is not the cache: both runs read the same 262 144 bytes from front to back. It is not the amount of work: the same bytes pass the test, and the sums are equal. And the compiler never sees the data; it built one loop for both.

The other two loops show the cure. With no branch (a conditional select, or SIMD instructions) there is nothing to guess, and the order stops mattering. Compilers make that change by themselves when they can, which is why this effect is easy to read about and hard to catch.",
        )
        .task(
            "**Two counters, two threads.** Read `src/bin/false_sharing.rs`. Two threads each add 1 to a counter of their own, 20 million times. Neither thread ever touches the other's counter. The program does it twice: with the counters next to each other, 8 bytes apart, and with 128 bytes between them (`#[repr(align(128))]`).

Predict: is one of the two faster? The threads share no data in either.

```bash
cargo run --release --bin false_sharing
```

Run it twice, on a quiet machine. It needs two free cores: when the two threads have to take turns on one core, the effect disappears. On a quiet two-core Neoverse-N1 server the adjacent counters took about 3 times as long.",
        )
        .choice(
            "padded",
            "Why are the padded counters faster?",
            &[
                "Each counter is in a cache line of its own, so neither core takes the line the other is writing",
                "The adjacent counters are protected by a lock, and the padded ones are not",
                "The alignment lets each add be done in one instruction",
                "The padded counters are kept in registers and not in memory",
            ],
            0,
            "A core may write to a cache line only while it holds that line for itself. With both counters in one line, an add by one core takes the line from the other, whose next add has to fetch it back. The line travels between the two cores for the whole run, although no byte of data is shared. That is **false sharing**.

With 128 bytes between them the counters lie in different lines. Each core keeps its own line in its own L1, and an add costs what it would with the other thread absent.

Neither version has a lock, and both run the same instructions on counters in memory: only the addresses differ. Real code cures it with the same padding. A counter for each thread, the head and the tail of a queue, the statistics of each worker: each gets a line to itself. The padding is 128 bytes and not 64 because some machines, an Apple-silicon Mac among them, report lines of 128.",
        )
        .text(
            "**What you can do now**

- Ask a machine for its cores, its cache sizes and its line size.
- Read a value's bytes out of memory, and say what a debug and a release build each do on overflow.
- Say where an `f32` stops being exact, and order a float sum so that the small terms survive.
- Time a loop two ways and explain the gap: cache lines, the branch predictor, or a line shared between cores.

Keep the folder. Change a constant, a type or a loop, and predict again before you run it.

Next: the course's build, where you write the machine yourself.",
        )
}

#[cfg(test)]
mod tests {
    use std::hint::black_box;

    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("bits.lab.{key}");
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

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "bits.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((7..=10).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut tasks = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    tasks += 1;
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        // Getting the lab, asking the machine, and the six experiments.
        assert_eq!(tasks, 8);
        for bin in [
            "sizes",
            "overflow",
            "floats",
            "traverse",
            "branches",
            "false_sharing",
        ] {
            let run = format!("cargo run --release --bin {bin}");
            assert!(
                lab.steps
                    .iter()
                    .any(|s| matches!(s, Step::Do { body } if body.contains(&run))),
                "{bin} is never run"
            );
        }
    }

    /// The answers are computed here as the lab's programs compute them.
    #[test]
    fn the_answers_are_what_a_machine_gives() {
        assert!(right("lines", &(65_536 / 64).to_string()));

        // 1.0f32 lies in memory as 00 00 80 3f on a little-endian machine.
        assert_eq!(1.0f32.to_le_bytes(), [0x00, 0x00, 0x80, 0x3f]);
        let read = u32::from_le_bytes([0x00, 0x00, 0x80, 0x3f]);
        assert!(right("endian", &format!("{read:#010X}")));
        assert!(right("endian", &format!("{read:X}")));
        assert_eq!(u32::from_be_bytes([0x00, 0x00, 0x80, 0x3f]), 32_831);

        // What the "debug" explanation says of the other additions.
        assert_eq!(black_box(127i8).wrapping_add(1), -128);
        assert_eq!(black_box(200u8).wrapping_add(100), 44);
        assert_eq!(black_box(200u8).checked_add(100), None);
        assert_eq!(black_box(200u8).saturating_add(100), 255);
        assert_eq!(black_box(127i8).saturating_add(1), 127);

        let big = black_box(16_777_216.0f32);
        assert!(right("f32limit", &format!("{}", big + 1.0)));
        assert!(!right("f32limit", "16777217"));
        assert_eq!(f64::from(big + 2.0), 16_777_218.0);

        let mut list = vec![1.0f32; 1001];
        list[0] = 100_000_000.0;
        let list = black_box(list);
        let forwards: f32 = list.iter().sum();
        let backwards: f32 = list.iter().rev().sum();
        assert_eq!(f64::from(forwards), 100_000_000.0);
        assert!(right("order", &format!("{backwards}")));
        assert!(right("order", "100 001 000"));
        // Floats near 100 000 000 are 8 apart.
        let next = f32::from_bits(100_000_000.0f32.to_bits() + 1);
        assert_eq!(f64::from(next), 100_000_008.0);

        let x = black_box(f64::NAN);
        let same = black_box(x);
        let at_least_one = x >= 1.0;
        let truths = [x == same, x != same, x < 1.0, !at_least_one];
        let holding: Vec<usize> = (0..truths.len()).filter(|i| truths[*i]).collect();
        assert_eq!(answer("nan").check(&Given::Multi(holding)), Ok(true));

        // Eight u64 to a 64-byte line: one read in eight misses.
        let miss = 100.0 / (64.0 / 8.0);
        assert!(right("missrate", &miss.to_string()));
        assert!(right("missrate", "12,5"));
        // The sizes the tasks and explanations quote.
        assert_eq!(60 * 60 * 8, 28_800);
        assert_eq!(4_000 * 8, 32_000);
        assert_eq!(1 << 18, 262_144);
    }
}
