//! Lesson 10: the memory hierarchy, caches and locality.
//!
//! Its figures: the ladder of latencies, an address cut into tag, index
//! and offset, a small cache to walk a matrix through, and the average
//! access time.

use learn_types::{FigureSpec, Lesson, fig};

use super::register::superscript;
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![cache()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cache-ladder" => Box::new(Ladder::new(spec)),
        "cache-address" => Box::new(AddressSplit::new(spec)),
        "cache-sim" => Box::new(CacheSim::new(spec)),
        "cache-amat" => Box::new(Amat::new(spec)),
        _ => return None,
    })
}

fn cache() -> Lesson {
    Lesson::new("bits", "cache", "The memory mountain", 15)
        .summary("Predict how many cache misses a loop takes from its order and its data's layout, and turn a miss rate into time.")
        .text(
            "A core at 4 GHz runs four clock cycles every nanosecond, and can finish several instructions in each. Main memory takes about **100 ns** to answer one read. If every load went to memory, the processor would spend nearly all its time waiting: one read costs as much as hundreds of instructions.

The memory lesson showed why better chips alone cannot fix this: SRAM is fast but costly, DRAM is dense but slow. So a processor uses both. Small, fast **caches** made of SRAM sit between the core and main memory, each level bigger and slower than the one before: **L1**, **L2**, **L3**, then DRAM, then storage.

How well your code uses these levels often matters more than how many instructions it runs.",
        )
        .figure(
            fig("cache-ladder"),
            "Typical times, on a scale where each mark is ten times the one before. Stretch time so that an L1 hit takes one second, then press a row to compare it with L1.",
        )
        .order(
            "ladder",
            "Put these in order, from the fastest to the slowest.",
            &[
                "Reading a value that is in the L1 cache",
                "Reading a value that is in the L3 cache",
                "Reading a value from main memory",
                "Reading a block from an NVMe SSD",
                "A seek on a spinning disk",
            ],
            "About 1 ns, 20 ns, 100 ns, 100 µs and 10 ms. The largest single jump is from main memory to the SSD: a factor of 1 000, which is why a database keeps its hot pages in memory. With L1 stretched to a second, main memory takes 1 min 40 s, the SSD more than a day and the disk seek almost four months. The exact times differ by machine; the ratios are what to remember.",
        )
        .text(
            "A small cache in front of a big memory only helps if most reads find their data in the cache. They do, because programs are predictable in two ways:

- **Temporal locality**: what was used a moment ago is likely to be used again soon. A loop counter, the top of the stack, the instructions of the loop itself.
- **Spatial locality**: what sits next to something just used is likely to be used next. The following element of an array, the following instruction.

A read that finds its data in a cache is a **hit**. One that does not is a **miss**: the data is fetched from the next level down and kept for next time, and something older is thrown out to make room.

Typical sizes today: L1 holds 32 to 48 KiB of data per core (with a second L1 of about that size for instructions), L2 holds 1 to 2 MiB per core, and L3 holds tens of MiB shared by all the cores of a chip.",
        )
        .multi(
            "locality",
            "A function sums an array of 8-byte numbers from first to last. The running total and the index are local variables. Tick every statement that is true.",
            &[
                "The array reads have spatial locality: each one is next to the one before.",
                "The array reads have temporal locality: the same elements are read again and again.",
                "The total and the index have temporal locality: they are used on every pass.",
                "The loop's instructions have temporal locality: the same few run on every pass.",
                "Locality belongs to the cache: a bigger cache gives the loop more of it.",
            ],
            &[0, 2, 3],
            "Each element is read exactly once, so the array has no temporal locality, only spatial: the next read is always the neighbour. The total, the index and the loop's instructions are touched on every pass, which is temporal locality. Locality is a property of the program's pattern of accesses, not of the hardware. A cache can only profit from the locality the program has, and that is the part you control.",
        )
        .text(
            "Caches do not move single bytes. Memory is cut into blocks of 64 bytes called **cache lines**, and a line moves between levels whole. Touch one byte and its 63 neighbours come with it. (64 bytes is the size on x86 and most ARM processors; Apple's M-series chips use 128.)

This is how the hardware turns spatial locality into speed, and it lets you count misses. Take an array of 8-byte numbers (`float64`), walked in order, with none of it in the cache:

- a line holds 64 ÷ 8 = 8 numbers;
- the first read of a line misses and brings in all 8;
- the next 7 reads hit.

One miss in every 8 reads: a **miss rate** of 1/8, or 12.5%, however long the array is.",
        )
        .number(
            "perline",
            "A NumPy array holds 1 000 000 `float32` values (4 bytes each) and starts at the beginning of a cache line. You read it once from start to end, and none of it is in the cache. How many cache misses, with 64-byte lines?",
            62_500.0,
            "misses",
            "A line holds 64 ÷ 4 = 16 values, so there is one miss per 16 reads: 1 000 000 ÷ 16 = 62 500 misses, a miss rate of 1/16. Halving the width of the numbers halves the misses, which is one more reason to store data in the narrowest type that holds it.",
        )
        .hint("How many 4-byte values fit in one 64-byte line?")
        .text(
            "When the core asks for an address, the cache must find out, in about a nanosecond, whether it holds that line. It cannot search everywhere, so it cuts the address into three fields:

- the **offset**: the low bits, which say which byte within the line. A 64-byte line needs 6 bits, because 2⁶ = 64;
- the **set index**: the next bits, which say which **set** of the cache to look in;
- the **tag**: all the remaining high bits. It is stored beside the line and compared, to check that the line found in the set is the one wanted.

A set holds a fixed number of lines, its **ways**. With one way the cache is **direct-mapped**: each line has exactly one place it can be. With n ways it is **n-way set-associative**: the line may be in any of the n places of its set, and all n tags are compared at once.

A real L1: 32 KiB, 8 ways, 64-byte lines. It holds 32 768 ÷ 64 = 512 lines, in 512 ÷ 8 = 64 sets. So 6 offset bits, 6 index bits (2⁶ = 64), and the tag is the rest: 36 bits of a 48-bit address.",
        )
        .figure(
            fig("cache-address"),
            "The same sums, live. Change the size, the line and the ways, and watch which field of the address grows.",
        )
        .goal(
            "l1",
            "Set up the L1 from the text: 32 KiB, 8 ways, 64-byte lines.",
            fig("cache-address"),
            "size=32&line=64&ways=8",
            "512 lines in sets of 8 make 64 sets, so the address splits into 36 + 6 + 6 bits. Notice what the ways did: each doubling halves the number of sets and moves one bit from the index to the tag. The cache did not grow; a line just has more places it may go. Intel's newer cores have an L1 of 48 KiB with 12 ways, which is again 64 sets.",
        )
        .hint("Sets = cache size ÷ (line size × ways). Only the size and the ways need to move.")
        .text(
            "Because a line can live only in its own set, lines compete. When a set is full and a new line arrives, one must go: this is **eviction**. The usual choice is the **least recently used** (LRU) line of the set, or a cheap approximation of it, on the bet that temporal locality holds.

A miss caused by this competition, while the cache as a whole still has room, is a **conflict miss**. A direct-mapped cache is the extreme case: two lines with the same index throw each other out every time, even if the rest of the cache is empty.

The next figure is a small working cache, so that you can count. The data is an 8 × 8 matrix of 8-byte words stored **row by row**: words 0 to 7 are row 0, words 8 to 15 are row 1, and so on. A line holds 4 words, so each row is two lines and the matrix is lines 0 to 15. The cache holds 8 lines, half the matrix. Direct-mapped, line n goes to set n mod 8 (in Python, `n % 8`).",
        )
        .figure(
            fig("cache-sim"),
            "Step through row 0 and watch one miss bring in four words. Then play to the end and read the miss rate. Picking a walk or a cache starts again.",
        )
        .number(
            "colmiss",
            "Now walk the same matrix **column by column**: row 0 of column 0, row 1 of column 0, down to row 7, then the next column. The cache is the same, direct-mapped with 8 lines. How many of the 64 accesses miss?",
            64.0,
            "misses",
            "All 64. Going down column 0 touches lines 0, 2, 4, up to 14: a new line on every access, so 8 misses. Worse, line 8 has the same index as line 0, so when the walk comes back to row 0 for column 1, line 0 has already been evicted, and the same is true of every other line. No access ever finds a neighbour that an earlier one brought in. The row walk used each line four times in a row; this walk uses each line once and loses it.",
        )
        .hint("Going down a column, each access is 8 words after the last: a new line every time. Lines 0 and 8 share a set. Which of them is in the cache when the walk starts column 1?")
        .goal(
            "quarter",
            "Here is the column walk. Play it and check your count. Then change what you must so that a full walk of the matrix ends with a miss rate of 25% or less.",
            fig("cache-sim").set("order", "col"),
            "done=1&rate_max=25",
            "Only the order of the walk helps. By row, each line is missed once and then hit three times: 16 misses in 64, a rate of 1/4. Two ways do not rescue the column walk, because four lines of each column still compete for the two places of a set. The data and the cache are the same in both runs; the loop order alone changed the misses fourfold.

The same happens to a large NumPy array, which is stored row by row unless you ask otherwise. Going down a column of a 10 000 × 10 000 `float64` array, each read is 80 000 bytes after the last, always a new line, and one column touches 10 000 lines while L1 holds about 512. Nearly every read misses L1, against one in 8 along a row.",
        )
        .hint("Try each control. Which one changes the count?")
        .goal(
            "thrash",
            "This walk reads two arrays in step, as a loop over `a[i] * b[i]` does: `a` is the top half of the matrix and `b` the bottom half. In the direct-mapped cache it misses every time. Leave the walk alone and change the cache so that it finishes with 16 misses.",
            fig("cache-sim").set("order", "pair"),
            "done=1&order=pair&misses=16",
            "Both arrays are read in order, so the locality is perfect, and yet direct-mapped every access misses: `a[i]` and `b[i]` are exactly 8 lines apart, share a set, and evict each other in turn. These are conflict misses. With two ways the pair sits side by side in one set and the count falls from 64 to 16, the same as one ordered walk.

This is why real caches have 8 or more ways. It still bites when more streams than ways collide: going down a column of a matrix whose rows are 4 096 bytes long puts every element in the same set of that L1, and only 8 of them fit.",
        )
        .hint("The cache control has two settings. Play the walk in each.")
        .text(
            "Misses become time through one formula, the **average memory access time**:

```
average time = hit time + miss rate × miss penalty
```

The **miss penalty** is the extra time a miss costs. Take an L1 hit of 1 ns and a penalty of 100 ns, as if every miss went all the way to main memory:

- a miss rate of 3%: 1 + 0.03 × 100 = 4 ns. Three misses in a hundred make memory four times slower;
- the ordered walk, 1/8: 1 + 0.125 × 100 = 13.5 ns;
- the column walk, nearly 1: about 101 ns.

Because the penalty is so large, the miss rate decides almost everything. With several levels the formula nests: the penalty of an L1 miss is the average access time of L2, and so on down.",
        )
        .figure(
            fig("cache-amat"),
            "Move the miss rate and watch how little of the average is hit time. Try 12.5%, the ordered walk, and then 100%.",
        )
        .about(
            "twice",
            "A hit takes 1 ns and a miss costs 100 ns more. What miss rate, in percent, makes the average access take twice as long as a pure hit?",
            1.0,
            0.001,
            "%",
            "The misses must add 1 ns on average: miss rate × 100 ns = 1 ns, so the rate is 1/100, one percent. A cache that hits 99 times in 100 still doubles the cost of memory. This is why hit rates are quoted as 97% or 99.5%, and why the last percent is worth fighting for.",
        )
        .hint("Twice a 1 ns hit is 2 ns, so the misses may add exactly 1 ns on average.")
        .text(
            "The processor has one more trick. A **prefetcher** watches the addresses a program asks for. When it sees a steady stride, the next line each time, or every third line, it fetches ahead, so the line is already in the cache, or on its way, when the loop gets there. An ordered walk through a big array therefore runs far better than the 13.5 ns above: most of the waiting is hidden.

The prefetcher needs a pattern it can extend. **Pointer chasing** gives it none: in a linked list the address of the next node is stored inside the current node, so it is not known until the current load has finished. Linked lists, trees, hash maps that chain their buckets, and Python objects reached through references all behave this way.",
        )
        .choice(
            "chase",
            "Two loops each visit 10 million 8-byte values, far more than the caches hold. Loop A walks an array in order. Loop B follows a linked list whose nodes are scattered over the heap. B is tens of times slower. What is the main reason?",
            &[
                "B runs many more instructions for each value.",
                "Each node's address is known only when the load before it returns, so nothing can be fetched ahead and every miss is paid in full.",
                "A list node is bigger than 8 bytes, so fewer values fit in a cache line.",
                "The branch that ends B's loop is mispredicted more often.",
            ],
            1,
            "Following a pointer is one load per value, about as many instructions as indexing an array, and both loops end in a branch that goes the same way every time but the last, which the predictor gets right. Bigger nodes do cost something: with a value and a pointer in each node, half as many values fit in a line. That explains a factor of two, not tens.

The real cost is dependence. In the array the prefetcher runs ahead and several misses are in flight at once. In the list each miss must finish before the next can even start, so the loop runs at about one full memory latency, 100 ns, per value.",
        )
        .text(
            "All of this meets in how you lay data out. Say each record has 8 fields of 8 bytes, 64 bytes in all, and you want the sum of one field over a million records.

- An **array of structs** keeps each record's fields together: record 0, then record 1, and so on. Reading one field of each record pulls the whole record through the cache for 8 useful bytes.
- A **struct of arrays** keeps each field together: all the prices, then all the quantities. Reading one field is an ordered walk over 8-byte numbers, and every byte brought in is wanted.

This is exactly why analytics formats are **columnar**. Parquet on disk and Arrow in memory store each column's values side by side, so a query over 3 columns of 50 never touches the other 47. It is also part of why a NumPy array beats a list of Python objects: the array is the numbers themselves in a row, while the list is a row of pointers to float objects of 24 bytes each, wherever the allocator put them. (The other part is that NumPy's loop is compiled.)

> Addresses need a cache of their own. A program's addresses are virtual: the processor translates each one to a physical address, a page (usually 4 KiB) at a time, and the **TLB** remembers recent translations. Data spread over many pages misses there too, one more cost of a scattered layout.",
        )
        .number(
            "soa",
            "The records above: 64 bytes each, 8 fields of 8 bytes, one million of them, each starting on a line boundary. To sum one field, how many times fewer cache lines does the struct of arrays touch than the array of structs?",
            8.0,
            "times",
            "As an array of structs each record fills one line, so the sum touches 1 000 000 lines, 64 MB, to use 8 MB of it. As a struct of arrays the field is 8 000 000 bytes side by side: 8 000 000 ÷ 64 = 125 000 lines. That is 8 times fewer, and what misses remain come in a steady stride that the prefetcher hides. The same ratio holds for the bytes read from disk when the file is columnar.",
        )
        .hint("Count the lines each layout touches: one per record, against one per 8 values.")
        .text(
            "**What you can do now**

- Place an access on the ladder: about 1 ns in L1, 100 ns in main memory, 100 µs on an SSD.
- Split an address into tag, set index and offset for a cache of a given size, line and ways.
- Predict a loop's misses from its order and its data's layout: one per line when it walks in order, nearly one per access when it jumps.
- Turn a miss rate into time: hit time + miss rate × miss penalty.
- Say why arrays and columnar layouts are fast, and why chasing pointers is slow.

Next: doing more than one thing at a time, with SIMD, many cores and NUMA.",
        )
}

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(f64::from(min), f64::from(max))) as u32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A count of whole things, grouped in thousands.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn count(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

// The ladder of latencies.

/// One rung of the ladder: a place data can be, and about how long one
/// access to it takes.
#[derive(Clone, Copy, Debug)]
struct Rung {
    key: &'static str,
    name: &'static str,
    ns: f64,
    class: &'static str,
}

/// Typical times. Each differs by machine; the ratios are the lesson.
const RUNGS: [Rung; 7] = [
    Rung {
        key: "l1",
        name: "L1 cache",
        ns: 1.0,
        class: "lf-c1",
    },
    Rung {
        key: "l2",
        name: "L2 cache",
        ns: 4.0,
        class: "lf-c1",
    },
    Rung {
        key: "l3",
        name: "L3 cache",
        ns: 20.0,
        class: "lf-c1",
    },
    Rung {
        key: "dram",
        name: "Main memory (DRAM)",
        ns: 100.0,
        class: "lf-c2",
    },
    Rung {
        key: "ssd",
        name: "NVMe SSD read",
        ns: 100_000.0,
        class: "lf-c4",
    },
    Rung {
        key: "net",
        name: "Round trip inside a datacentre",
        ns: 500_000.0,
        class: "lf-c5",
    },
    Rung {
        key: "disk",
        name: "Spinning disk seek",
        ns: 10_000_000.0,
        class: "lf-c4",
    },
];

/// A time in nanoseconds in the unit people say it in ("100 µs").
pub fn time(ns: f64) -> String {
    const UNITS: [&str; 4] = ["ns", "µs", "ms", "s"];
    let mut value = ns;
    let mut unit = 0;
    while value >= 500.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{} {}", tidy(value, 1), UNITS[unit])
}

/// How many seconds `ns` becomes when time is stretched so that an L1 hit
/// takes one second.
pub fn stretched(ns: f64) -> f64 {
    ns / RUNGS[0].ns
}

/// A stretch of seconds as people say it: "1 min 40 s", "28 hours".
pub fn span(seconds: f64) -> String {
    const HOUR: f64 = 3600.0;
    const DAY: f64 = 86_400.0;
    if seconds < 60.0 {
        format!("{} s", tidy(seconds, 1))
    } else if seconds < HOUR {
        let whole = seconds.round();
        let (minutes, rest) = ((whole / 60.0).floor(), whole % 60.0);
        if rest == 0.0 {
            format!("{minutes:.0} min")
        } else {
            format!("{minutes:.0} min {rest:.0} s")
        }
    } else if seconds < 48.0 * HOUR {
        format!("{:.0} hours", seconds / HOUR)
    } else if seconds < 60.0 * DAY {
        format!("{} days", tidy(seconds / DAY, 1))
    } else {
        format!("{:.0} days", seconds / DAY)
    }
}

/// How long each level of the hierarchy takes, on a scale of tens.
#[derive(Clone, Debug)]
pub struct Ladder {
    /// Time is stretched so that an L1 hit takes a second.
    scaled: bool,
    /// The rung compared with L1.
    chosen: usize,
}

impl Ladder {
    /// `scaled` starts it stretched; `row` is the rung compared with L1
    /// (`l1`, `l2`, `l3`, `dram`, `ssd`, `net` or `disk`).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            scaled: spec.flag("scaled"),
            chosen: RUNGS
                .iter()
                .position(|r| r.key == spec.text("row", "dram"))
                .unwrap_or(3),
        }
    }

    fn shown(&self, rung: &Rung) -> String {
        if self.scaled {
            span(stretched(rung.ns))
        } else {
            time(rung.ns)
        }
    }

    /// How many L1 hits fit in one access to `rung`.
    fn ratio(rung: &Rung) -> String {
        count(rung.ns / RUNGS[0].ns)
    }
}

impl Figure for Ladder {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            if self.scaled {
                "the same times, with an L1 hit stretched to 1 second"
            } else {
                "about how long one access takes · each mark is × 10"
            },
        );
        // One mark for each power of ten, from 1 ns to 10 ms.
        for decade in 0..=7 {
            let x = 34.0 + 50.0 * f64::from(decade);
            svg.line((x, 22.0), (x, 262.0), "lf-rule");
        }
        for (i, rung) in RUNGS.iter().enumerate() {
            let top = 24.0 + 34.0 * i as f64;
            let here = i == self.chosen;
            let value = self.shown(rung);
            let label = format!("{}, about {value}: compare with L1", rung.name);
            svg.hit(&format!("row:{i}"), &label, |s| {
                s.rect(
                    (2.0, top, 396.0, 32.0),
                    4.0,
                    if here {
                        "lf-clear lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                s.text(
                    (10.0, top + 13.0),
                    if here { "lf-bold" } else { "" },
                    rung.name,
                );
                s.text((390.0, top + 13.0), "lf-end lf-bold", &value);
                let width = 24.0 + 50.0 * rung.ns.log10();
                s.rect((10.0, top + 19.0, width, 8.0), 3.0, rung.class);
            });
        }
        let rung = &RUNGS[self.chosen];
        let line = if self.chosen == 0 {
            format!("{}: the yardstick, about {}", rung.name, self.shown(rung))
        } else {
            format!("{}: {} times an L1 hit", rung.name, Self::ratio(rung))
        };
        svg.text((200.0, 281.0), "lf-mid", &line);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![toggle(
            "scale",
            "Stretch time so an L1 hit takes 1 second",
            self.scaled,
        )]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("scale") {
            self.scaled = !self.scaled;
        }
        if let Some(row) = action.hit("row:").and_then(|r| r.parse::<usize>().ok())
            && row < RUNGS.len()
        {
            self.chosen = row;
        }
    }

    fn readout(&self) -> String {
        let rung = &RUNGS[self.chosen];
        let times = if self.chosen == 0 {
            "which is the yardstick for the rest".to_owned()
        } else {
            format!("{} times as long as an L1 cache hit", Self::ratio(rung))
        };
        if self.scaled {
            format!(
                "With an L1 hit stretched to 1 second, {} takes {}, {times}.",
                rung.name,
                span(stretched(rung.ns))
            )
        } else {
            format!("{} takes about {}, {times}.", rung.name, time(rung.ns))
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "scaled" => (want == "1") == self.scaled,
            "row" => want == RUNGS[self.chosen].key,
            _ => false,
        })
    }
}

// An address cut into tag, set index and offset.

/// The address the split is tried on, when the spec names none.
const EXAMPLE_ADDRESS: u64 = 0x7FFD_42A6_B3D8;
/// The width of an address, as most x86-64 systems use it.
const ADDRESS_BITS: u32 = 48;

/// How a cache cuts an address: how many sets it has, and the bits of
/// each field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    pub sets: u64,
    pub offset: u32,
    pub index: u32,
    pub tag: u32,
}

/// The split of a `bits`-bit address by a cache of `size` bytes, in lines
/// of `line` bytes, `ways` to a set. `None` when the three do not make a
/// whole power of two of sets, or leave no room in the address.
pub fn split(size: u64, line: u64, ways: u64, bits: u32) -> Option<Split> {
    if size == 0 || ways == 0 || !line.is_power_of_two() {
        return None;
    }
    let set_bytes = line.checked_mul(ways)?;
    if !size.is_multiple_of(set_bytes) {
        return None;
    }
    let sets = size / set_bytes;
    if !sets.is_power_of_two() {
        return None;
    }
    let offset = line.trailing_zeros();
    let index = sets.trailing_zeros();
    let tag = bits.checked_sub(offset + index)?;
    Some(Split {
        sets,
        offset,
        index,
        tag,
    })
}

impl Split {
    /// The tag, the set and the byte within the line of `address`.
    pub fn fields(&self, address: u64) -> (u64, u64, u64) {
        let offset = address & ((1 << self.offset) - 1);
        let set = (address >> self.offset) & (self.sets - 1);
        let tag = address >> (self.offset + self.index);
        (tag, set, offset)
    }
}

/// A cache's size, line and ways, and what they do to an address.
#[derive(Clone, Debug)]
pub struct AddressSplit {
    /// Each as a power of two: the cache holds 2^size bytes in lines of
    /// 2^line bytes, 2^ways to a set.
    size: u32,
    line: u32,
    ways: u32,
    address: u64,
}

impl AddressSplit {
    const SIZE: (u32, u32) = (12, 26);
    const LINE: (u32, u32) = (4, 7);
    const WAYS: (u32, u32) = (0, 4);

    /// `size` in KiB, `line` in bytes and `ways`, each a power of two;
    /// `addr` is the address the split is tried on.
    pub fn new(spec: &FigureSpec) -> Self {
        let power = |name: &str, default: u32, (min, max): (u32, u32)| {
            whole(spec, name, default, (1, u32::MAX))
                .ilog2()
                .clamp(min, max)
        };
        let kib = whole(spec, "size", 16, (4, 1 << 16));
        Self {
            size: (kib.ilog2() + 10).clamp(Self::SIZE.0, Self::SIZE.1),
            line: power("line", 64, Self::LINE),
            ways: power("ways", 1, Self::WAYS),
            address: u64::try_from(spec.whole("addr", 0))
                .ok()
                .filter(|a| *a > 0)
                .map_or(EXAMPLE_ADDRESS, |a| a & ((1 << ADDRESS_BITS) - 1)),
        }
    }

    fn split(&self) -> Split {
        // The sliders' ranges keep at least two sets, so this never fails.
        split(1 << self.size, 1 << self.line, 1 << self.ways, ADDRESS_BITS).unwrap_or(Split {
            sets: 1,
            offset: self.line,
            index: 0,
            tag: ADDRESS_BITS - self.line,
        })
    }

    fn ways_text(&self) -> String {
        match 1_u32 << self.ways {
            1 => "1 way".to_owned(),
            n => format!("{n} ways"),
        }
    }

    fn tag_text(&self) -> String {
        let s = self.split();
        let digits = s.tag.div_ceil(4) as usize;
        format!("0x{:0digits$X}", s.fields(self.address).0)
    }
}

impl Figure for AddressSplit {
    fn size(&self) -> (u32, u32) {
        (400, 272)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = self.split();
        let (left, unit) = (8.0, 8.0);
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-small lf-muted",
            "a 48-bit address, highest bit on the left",
        );
        // One cell for each bit, tinted by the field it belongs to.
        for at in 0..ADDRESS_BITS {
            let bit = ADDRESS_BITS - 1 - at;
            let class = if bit < s.offset {
                "lf-c4"
            } else if bit < s.offset + s.index {
                "lf-c2"
            } else {
                "lf-c1"
            };
            svg.rect(
                (left + unit * f64::from(at), 24.0, unit - 1.0, 28.0),
                1.5,
                class,
            );
        }
        // A bracket under each field, and what it is.
        let tag_end = left + unit * f64::from(s.tag);
        let index_end = tag_end + unit * f64::from(s.index);
        let right = left + unit * f64::from(ADDRESS_BITS);
        for (from, to) in [(left, tag_end), (tag_end, index_end), (index_end, right)] {
            svg.path(
                &format!("M{} 55 v5 H{} v-5", from + 1.0, to - 2.0),
                "lf-none lf-line",
            );
        }
        svg.text(
            (left, 76.0),
            "lf-small lf-bold",
            &format!("tag: {} bits", s.tag),
        );
        svg.text(
            (right - 1.0, 76.0),
            "lf-end lf-small lf-bold",
            &format!("offset: {} bits", s.offset),
        );
        svg.text(
            (index_end - 1.0, 92.0),
            "lf-end lf-small lf-bold",
            &format!("set index: {} bits", s.index),
        );
        svg.text(
            (200.0, 118.0),
            "lf-mid",
            &format!(
                "sets = {} ÷ ({} × {}) = {}",
                bytes(f64::from(1_u32 << self.size)),
                bytes(f64::from(1_u32 << self.line)),
                self.ways_text(),
                grouped(u128::from(s.sets))
            ),
        );
        svg.text(
            (200.0, 136.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "2{} = {} sets → {} index bits",
                superscript(s.index),
                grouped(u128::from(s.sets)),
                s.index
            ),
        );
        svg.text(
            (200.0, 151.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "2{} = {} bytes in a line → {} offset bits",
                superscript(s.offset),
                1_u32 << self.line,
                s.offset
            ),
        );
        let (_, set, offset) = s.fields(self.address);
        let rows = [
            ("an address", format!("0x{:012X}", self.address)),
            ("its tag", self.tag_text()),
            (
                "its set",
                format!(
                    "{} of {}",
                    grouped(u128::from(set)),
                    grouped(u128::from(s.sets))
                ),
            ),
            (
                "its byte within the line",
                format!("{offset} of {}", 1_u32 << self.line),
            ),
        ];
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 184.0 + 26.0 * i as f64;
            svg.line((40.0, y - 18.0), (360.0, y - 18.0), "lf-rule");
            svg.text((48.0, y), "lf-muted", label);
            svg.text((352.0, y), "lf-end lf-bold lf-mono", value);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let range = |(min, max): (u32, u32)| (f64::from(min), f64::from(max), 1.0);
        vec![
            slider(
                "size",
                "Cache size",
                range(Self::SIZE),
                f64::from(self.size),
                bytes(f64::from(1_u32 << self.size)),
            ),
            slider(
                "line",
                "Line size",
                range(Self::LINE),
                f64::from(self.line),
                format!("{} bytes", 1_u32 << self.line),
            ),
            slider(
                "ways",
                "Ways",
                range(Self::WAYS),
                f64::from(self.ways),
                if self.ways == 0 {
                    "1 way (direct-mapped)".to_owned()
                } else {
                    self.ways_text()
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("size") {
            self.size = stop(value, Self::SIZE.0, Self::SIZE.1);
        }
        if let Some(value) = action.set("line") {
            self.line = stop(value, Self::LINE.0, Self::LINE.1);
        }
        if let Some(value) = action.set("ways") {
            self.ways = stop(value, Self::WAYS.0, Self::WAYS.1);
        }
    }

    fn readout(&self) -> String {
        let s = self.split();
        let (_, set, offset) = s.fields(self.address);
        format!(
            "A {} cache with {}-byte lines and {} has {} sets: a 48-bit address splits into a {}-bit tag, {} index bits and {} offset bits. The address 0x{:012X} has tag {}, goes to set {set} and is byte {offset} of its line.",
            bytes(f64::from(1_u32 << self.size)),
            1_u32 << self.line,
            self.ways_text(),
            grouped(u128::from(s.sets)),
            s.tag,
            s.index,
            s.offset,
            self.address,
            self.tag_text()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let s = self.split();
        all_wanted(goal, |key, want| match key {
            "size" => want.parse() == Ok(1_u64 << (self.size - 10)),
            "line" => want.parse() == Ok(1_u64 << self.line),
            "ways" => want.parse() == Ok(1_u64 << self.ways),
            "sets" => want.parse() == Ok(s.sets),
            "index" => want.parse() == Ok(s.index),
            "offset" => want.parse() == Ok(s.offset),
            "tag" => want.parse() == Ok(s.tag),
            _ => false,
        })
    }
}

// The simulator: a matrix walked through a small cache.

/// The matrix is `SIDE` × `SIDE` words, stored row by row from word 0.
const SIDE: usize = 8;
const WORDS: usize = SIDE * SIDE;
/// A cache line holds this many words.
const LINE_WORDS: usize = 4;

/// The order the words are read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Walk {
    /// Along each row: the order the words are stored in.
    Row,
    /// Down each column.
    Column,
    /// Two arrays in step: the top half is `a`, the bottom half `b`, and
    /// the walk reads `a[0]`, `b[0]`, `a[1]`, `b[1]`, …
    Pair,
}

impl Walk {
    const ALL: [Self; 3] = [Self::Row, Self::Column, Self::Pair];

    fn key(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Column => "col",
            Self::Pair => "pair",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Row => "by row",
            Self::Column => "by column",
            Self::Pair => "through a and b in step",
        }
    }

    /// The words read, in order. Every word is read exactly once.
    pub fn words(self) -> Vec<usize> {
        match self {
            Self::Row => (0..WORDS).collect(),
            Self::Column => (0..SIDE)
                .flat_map(|col| (0..SIDE).map(move |row| row * SIDE + col))
                .collect(),
            Self::Pair => (0..WORDS / 2).flat_map(|i| [i, i + WORDS / 2]).collect(),
        }
    }
}

/// A line a cache holds: its tag, and when it was last used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    tag: usize,
    used: u64,
}

/// What one access did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub word: usize,
    /// The memory line the word is in (`word / words per line`).
    pub line: usize,
    pub set: usize,
    pub tag: usize,
    /// The place in the set the line is in now.
    pub way: usize,
    pub hit: bool,
    /// The memory line thrown out to make room, on a miss in a full set.
    pub evicted: Option<usize>,
}

/// A set-associative cache of words: `sets` sets of `ways` lines, each
/// line `line_words` words, evicting the least recently used line of a
/// full set. One way makes it direct-mapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cache {
    sets: usize,
    ways: usize,
    line_words: usize,
    /// `sets` × `ways` places, set by set.
    places: Vec<Option<Held>>,
    /// Counts accesses, to know which line was used longest ago.
    clock: u64,
}

impl Cache {
    /// A cache of `lines` lines in sets of `ways`, empty.
    pub fn new(lines: usize, ways: usize, line_words: usize) -> Self {
        let ways = ways.max(1);
        let sets = (lines / ways).max(1);
        Self {
            sets,
            ways,
            line_words: line_words.max(1),
            places: vec![None; sets * ways],
            clock: 0,
        }
    }

    /// The tag, the set and the offset within the line of `word`.
    pub fn place(&self, word: usize) -> (usize, usize, usize) {
        let line = word / self.line_words;
        (line / self.sets, line % self.sets, word % self.line_words)
    }

    /// The memory line held in `way` of `set`.
    pub fn held(&self, set: usize, way: usize) -> Option<usize> {
        self.places
            .get(set * self.ways + way)
            .copied()
            .flatten()
            .map(|held| held.tag * self.sets + set)
    }

    /// The way of `set` that goes next: the least recently used, once
    /// the set is full.
    pub fn oldest(&self, set: usize) -> Option<usize> {
        let places = &self.places[set * self.ways..(set + 1) * self.ways];
        if places.iter().any(Option::is_none) {
            return None;
        }
        (0..self.ways).min_by_key(|way| places[*way].map(|held| held.used))
    }

    /// Reads `word`: a hit if its line is in its set, or else a miss that
    /// loads the line into an empty way or over the least recently used.
    pub fn access(&mut self, word: usize) -> Access {
        self.clock += 1;
        let (tag, set, _) = self.place(word);
        let first = set * self.ways;
        let found =
            (0..self.ways).find(|way| self.places[first + way].is_some_and(|h| h.tag == tag));
        let way = found
            .or_else(|| (0..self.ways).find(|way| self.places[first + way].is_none()))
            .or_else(|| self.oldest(set))
            .unwrap_or(0);
        let evicted = if found.is_some() {
            None
        } else {
            self.held(set, way)
        };
        self.places[first + way] = Some(Held {
            tag,
            used: self.clock,
        });
        Access {
            word,
            line: word / self.line_words,
            set,
            tag,
            way,
            hit: found.is_some(),
            evicted,
        }
    }
}

/// The cells of the matrix a memory line holds: "row 1, cols 4–7".
fn cells(line: usize, short: bool) -> String {
    let first = line * LINE_WORDS;
    let (row, col) = (first / SIDE, first % SIDE);
    let last = col + LINE_WORDS - 1;
    if short {
        format!("r{row} c{col}–{last}")
    } else {
        format!("row {row}, cols {col}–{last}")
    }
}

/// A matrix walked through a small cache, one access at a time.
#[derive(Clone, Debug)]
pub struct CacheSim {
    walk: Walk,
    /// How many lines the cache holds, and how many to a set.
    lines: usize,
    ways: usize,
    cache: Cache,
    /// The words of the walk, in order, and how many have been read.
    order: Vec<usize>,
    at: usize,
    /// What reading each word gave: a hit or a miss.
    marks: Vec<Option<bool>>,
    misses: usize,
    last: Option<Access>,
    playing: bool,
}

impl CacheSim {
    /// `order` is the walk (`row`, `col` or `pair`), `ways` 1 or 2, and
    /// `lines` how many lines the cache holds (4, 8 or 16).
    pub fn new(spec: &FigureSpec) -> Self {
        let walk = Walk::ALL
            .into_iter()
            .find(|w| w.key() == spec.text("order", "row"))
            .unwrap_or(Walk::Row);
        let lines = match spec.whole("lines", 8) {
            ..=4 => 4,
            5..=8 => 8,
            _ => 16,
        };
        let ways = if spec.whole("ways", 1) >= 2 { 2 } else { 1 };
        let mut me = Self {
            walk,
            lines,
            ways,
            cache: Cache::new(lines, ways, LINE_WORDS),
            order: Vec::new(),
            at: 0,
            marks: Vec::new(),
            misses: 0,
            last: None,
            playing: false,
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        self.cache = Cache::new(self.lines, self.ways, LINE_WORDS);
        self.order = self.walk.words();
        self.at = 0;
        self.marks = vec![None; WORDS];
        self.misses = 0;
        self.last = None;
        self.playing = false;
    }

    fn done(&self) -> bool {
        self.at >= self.order.len()
    }

    fn hits(&self) -> usize {
        self.at - self.misses
    }

    /// The miss rate so far, in percent.
    fn rate(&self) -> f64 {
        if self.at == 0 {
            0.0
        } else {
            100.0 * self.misses as f64 / self.at as f64
        }
    }

    fn step(&mut self) {
        let Some(word) = self.order.get(self.at).copied() else {
            return;
        };
        let access = self.cache.access(word);
        self.marks[word] = Some(access.hit);
        if !access.hit {
            self.misses += 1;
        }
        self.at += 1;
        self.last = Some(access);
        if self.done() {
            self.playing = false;
        }
    }

    fn kind(&self) -> &'static str {
        if self.ways == 1 {
            "direct-mapped"
        } else {
            "2-way"
        }
    }

    /// What the last access did, in words.
    fn told(&self, access: &Access, short: bool) -> String {
        let (row, col) = (access.word / SIDE, access.word % SIDE);
        let whence = format!(
            "row {row}, col {col} → line {} → set {}",
            access.line, access.set
        );
        match (access.hit, access.evicted) {
            (true, _) => format!("{whence}: hit"),
            (false, None) => format!("{whence}: miss, the line is loaded"),
            (false, Some(out)) => {
                format!("{whence}: miss, evicts line {out} ({})", cells(out, short))
            }
        }
    }

    fn draw_matrix(&self, svg: &mut Svg) {
        let (left, top, cell) = (18.0, 24.0, 21.0);
        svg.text(
            (left + 86.0, 14.0),
            "lf-mid lf-small lf-muted",
            "8 × 8 words, stored row by row",
        );
        if self.walk == Walk::Pair {
            for (name, first) in [("a", 0.0), ("b", 4.0)] {
                let y = top + first * cell;
                svg.line((12.0, y + 2.0), (12.0, y + 4.0 * cell - 3.0), "lf-line");
                svg.text((5.0, y + 2.0 * cell + 4.0), "lf-mid lf-small lf-bold", name);
            }
        }
        let last = self.last.map(|a| a.word);
        for word in 0..WORDS {
            let (row, col) = (word / SIDE, word % SIDE);
            // A gap between the two lines of a row.
            let gap = if col >= LINE_WORDS { 4.0 } else { 0.0 };
            let (x, y) = (left + col as f64 * cell + gap, top + row as f64 * cell);
            let class = match (self.marks[word], last == Some(word)) {
                (Some(true), true) => "lf-fill-good lf-flash",
                (Some(true), false) => "lf-fill-good",
                (Some(false), true) => "lf-fill-bad lf-flash",
                (Some(false), false) => "lf-fill-bad",
                (None, _) => "lf-box",
            };
            svg.rect((x + 1.0, y + 1.0, cell - 2.0, cell - 2.0), 3.0, class);
            if let Some(hit) = self.marks[word] {
                svg.text(
                    (x + cell / 2.0, y + cell / 2.0 + 4.0),
                    "lf-mid lf-small",
                    if hit { "h" } else { "m" },
                );
            }
        }
        svg.text(
            (left + 86.0, 208.0),
            "lf-mid lf-small lf-muted",
            "m = miss, h = hit",
        );
    }

    fn draw_cache(&self, svg: &mut Svg) {
        let (left, top, width) = (206.0, 24.0, 186.0);
        let sets = self.cache.sets;
        svg.text(
            (left + width / 2.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!("{} lines of 4 words, {}", self.lines, self.kind()),
        );
        // More than eight sets go in two columns.
        let columns = if sets > 8 { 2 } else { 1 };
        let rows = sets / columns;
        let height = (168.0 / rows as f64).min(42.0);
        let column_width = (width - 6.0 * (columns as f64 - 1.0)) / columns as f64;
        let label = 30.0;
        let box_width = (column_width - label - 4.0 * (self.ways as f64 - 1.0)) / self.ways as f64;
        let short = box_width < 120.0;
        for set in 0..sets {
            let x = left + (set / rows) as f64 * (column_width + 6.0);
            let y = top + (set % rows) as f64 * height;
            let base = y + height / 2.0 + 4.0;
            svg.text((x, base), "lf-tiny lf-muted", &format!("set {set}"));
            let oldest = self.cache.oldest(set).filter(|_| self.ways > 1);
            for way in 0..self.ways {
                let bx = x + label + way as f64 * (box_width + 4.0);
                let touched = self.last.is_some_and(|a| a.set == set && a.way == way);
                let held = self.cache.held(set, way);
                let class = match (held.is_some(), touched) {
                    (true, true) => "lf-c2 lf-flash",
                    (true, false) => "lf-c2",
                    (false, _) => "lf-box",
                };
                svg.rect((bx, y + 2.0, box_width, height - 4.0), 4.0, class);
                match held {
                    Some(line) => {
                        svg.text((bx + 6.0, base), "lf-small", &cells(line, short));
                    }
                    None => {
                        svg.text((bx + 6.0, base), "lf-small lf-muted", "empty");
                    }
                }
                if oldest == Some(way) {
                    svg.text(
                        (bx + box_width - 5.0, base),
                        "lf-end lf-tiny lf-muted",
                        "LRU",
                    );
                }
            }
        }
        svg.text(
            (left + width / 2.0, 208.0),
            "lf-mid lf-small lf-muted",
            &if self.ways == 1 {
                format!("set = line mod {sets}")
            } else {
                format!("set = line mod {sets} · LRU goes next")
            },
        );
    }
}

impl Figure for CacheSim {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_matrix(&mut svg);
        self.draw_cache(&mut svg);
        let counts = if self.at == 0 {
            format!("0 of {} accesses done", self.order.len())
        } else {
            format!(
                "{} in {} · miss rate {}%",
                counted(self.misses, "miss", "misses"),
                counted(self.at, "access", "accesses"),
                tidy(self.rate(), 1)
            )
        };
        svg.text((200.0, 236.0), "lf-mid lf-big", &counts);
        let told = self.last.map_or_else(
            || format!("the walk goes {}", self.walk.name()),
            |access| self.told(&access, true),
        );
        svg.text((200.0, 258.0), "lf-mid lf-small", &told);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let walk = Walk::ALL.iter().position(|w| *w == self.walk).unwrap_or(0);
        vec![
            pick(
                "order",
                "Walk",
                &["By row", "By column", "a[i], b[i]"],
                walk,
            ),
            pick("ways", "Cache", &["Direct-mapped", "2-way"], self.ways - 1),
            button("step", "Step", !self.done()),
            button(
                "play",
                if self.done() {
                    "Start again"
                } else if self.playing {
                    "Pause"
                } else {
                    "Play"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(walk) = action.picked("order") {
            self.walk = Walk::ALL[walk.min(Walk::ALL.len() - 1)];
            self.reset();
        }
        if let Some(ways) = action.picked("ways") {
            self.ways = ways.min(1) + 1;
            self.reset();
        }
        match action {
            Action::Press(id) if id == "step" => {
                self.playing = false;
                self.step();
            }
            Action::Press(id) if id == "play" => {
                if self.done() {
                    self.reset();
                } else {
                    self.playing = !self.playing;
                }
            }
            Action::Tick if self.playing => self.step(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let setting = format!(
            "Walking {} through a {} cache of {} lines",
            self.walk.name(),
            self.kind(),
            self.lines
        );
        let Some(access) = self.last else {
            return format!(
                "{setting}: none of the {} accesses done yet.",
                self.order.len()
            );
        };
        format!(
            "{setting}: {} of {} accesses done, {} and {}, a miss rate of {}%. Last, {}.",
            self.at,
            self.order.len(),
            counted(self.misses, "miss", "misses"),
            counted(self.hits(), "hit", "hits"),
            tidy(self.rate(), 1),
            self.told(&access, false)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        // The rate against a bound in percent, in whole numbers.
        let rate_is = |want: &str, holds: fn(usize, usize) -> bool| {
            self.at > 0
                && want
                    .parse::<usize>()
                    .is_ok_and(|bound| holds(self.misses * 100, bound * self.at))
        };
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "order" => want == self.walk.key(),
            "ways" => want.parse() == Ok(self.ways),
            "lines" => want.parse() == Ok(self.lines),
            "at" => want.parse() == Ok(self.at),
            "misses" => want.parse() == Ok(self.misses),
            "hits" => want.parse() == Ok(self.hits()),
            "rate_max" => rate_is(want, |rate, bound| rate <= bound),
            "rate_min" => rate_is(want, |rate, bound| rate >= bound),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.done()).then_some(220)
    }
}

// The average memory access time.

/// The average time of a memory access: every access pays the hit time,
/// and the share `miss_rate` (0 to 1) pays the penalty as well.
pub fn amat(hit_time: f64, miss_rate: f64, miss_penalty: f64) -> f64 {
    hit_time + miss_rate * miss_penalty
}

/// The miss rates the slider stops at, in misses per thousand accesses:
/// close together where a small change matters most.
const RATES: [u32; 18] = [
    0, 1, 2, 5, 10, 20, 30, 40, 50, 80, 100, 125, 150, 200, 250, 500, 750, 1000,
];

/// Hit time, miss rate and miss penalty, and the average they give.
#[derive(Clone, Debug)]
pub struct Amat {
    /// The hit time, in half nanoseconds.
    hit: u32,
    /// Which of [`RATES`].
    rate: usize,
    /// The miss penalty, in nanoseconds.
    penalty: u32,
}

impl Amat {
    const HIT: (u32, u32) = (1, 10);
    const PENALTY: (u32, u32) = (10, 200);

    /// `hit` and `penalty` in nanoseconds, `rate` in percent (the nearest
    /// stop of the slider is taken).
    pub fn new(spec: &FigureSpec) -> Self {
        let per_mille = spec.number("rate", 5.0) * 10.0;
        let rate = (0..RATES.len())
            .min_by(|a, b| {
                let off = |i: &usize| (f64::from(RATES[*i]) - per_mille).abs();
                off(a).total_cmp(&off(b))
            })
            .unwrap_or(0);
        Self {
            hit: stop(spec.number("hit", 1.0) * 2.0, Self::HIT.0, Self::HIT.1),
            rate,
            penalty: stop(
                spec.number("penalty", 100.0) / 10.0,
                Self::PENALTY.0 / 10,
                Self::PENALTY.1 / 10,
            ) * 10,
        }
    }

    fn hit_ns(&self) -> f64 {
        f64::from(self.hit) / 2.0
    }

    /// The miss rate, from 0 to 1.
    fn miss_rate(&self) -> f64 {
        f64::from(RATES[self.rate]) / 1000.0
    }

    fn percent(&self) -> String {
        format!("{}%", tidy(f64::from(RATES[self.rate]) / 10.0, 1))
    }

    fn average(&self) -> f64 {
        amat(self.hit_ns(), self.miss_rate(), f64::from(self.penalty))
    }

    /// How many times a pure hit the average access takes.
    fn slowdown(&self) -> f64 {
        self.average() / self.hit_ns()
    }

    fn slowdown_text(&self) -> String {
        let times = self.slowdown();
        tidy(times, if times < 10.0 { 2 } else { 1 })
    }
}

impl Figure for Amat {
    fn size(&self) -> (u32, u32) {
        (400, 204)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (hit, average) = (self.hit_ns(), self.average());
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-small lf-muted",
            "average time = hit time + miss rate × miss penalty",
        );
        svg.text(
            (200.0, 44.0),
            "lf-mid lf-big",
            &format!(
                "{} ns + {} × {} ns = {} ns",
                tidy(hit, 1),
                self.percent(),
                self.penalty,
                tidy(average, 2)
            ),
        );
        // Both bars on one scale: the average fills the width.
        let (left, full) = (110.0, 282.0);
        let hit_width = (full * hit / average).max(2.0);
        svg.text(
            (8.0, 75.0),
            "lf-small",
            &format!("a hit: {} ns", tidy(hit, 1)),
        );
        svg.rect((left, 62.0, hit_width, 18.0), 3.0, "lf-fill-good");
        svg.text(
            (8.0, 105.0),
            "lf-small",
            &format!("average: {} ns", tidy(average, 2)),
        );
        svg.rect((left, 92.0, hit_width, 18.0), 3.0, "lf-fill-good");
        if full - hit_width > 0.5 {
            svg.rect(
                (left + hit_width, 92.0, full - hit_width, 18.0),
                3.0,
                "lf-fill-bad",
            );
        }
        let share = 100.0 * hit / average;
        svg.text(
            (200.0, 132.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "of the average, {}% is hit time and {}% is waiting on misses",
                tidy(share, 0),
                tidy(100.0 - share.round(), 0)
            ),
        );
        let times = if RATES[self.rate] == 0 {
            "every access is a hit".to_owned()
        } else {
            format!("{} times as long as a pure hit", self.slowdown_text())
        };
        svg.text((200.0, 164.0), "lf-mid lf-big", &times);
        let misses = RATES[self.rate];
        svg.text(
            (200.0, 190.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} accesses: {} ns of hits + {} misses × {} ns = {} ns",
                grouped(1000),
                count(1000.0 * hit),
                grouped(u128::from(misses)),
                self.penalty,
                count(1000.0 * average)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "hit",
                "Hit time",
                (
                    f64::from(Self::HIT.0) / 2.0,
                    f64::from(Self::HIT.1) / 2.0,
                    0.5,
                ),
                self.hit_ns(),
                format!("{} ns", tidy(self.hit_ns(), 1)),
            ),
            slider(
                "rate",
                "Miss rate",
                (0.0, (RATES.len() - 1) as f64, 1.0),
                self.rate as f64,
                self.percent(),
            ),
            slider(
                "penalty",
                "Miss penalty",
                (f64::from(Self::PENALTY.0), f64::from(Self::PENALTY.1), 10.0),
                f64::from(self.penalty),
                format!("{} ns", self.penalty),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("hit") {
            self.hit = stop(value * 2.0, Self::HIT.0, Self::HIT.1);
        }
        if let Some(value) = action.set("rate") {
            self.rate = stop(value, 0, 17) as usize;
        }
        if let Some(value) = action.set("penalty") {
            self.penalty = stop(value / 10.0, Self::PENALTY.0 / 10, Self::PENALTY.1 / 10) * 10;
        }
    }

    fn readout(&self) -> String {
        format!(
            "A hit takes {} ns, {} of accesses miss, and a miss costs {} ns more: the average access takes {} ns, {} times a pure hit.",
            tidy(self.hit_ns(), 1),
            self.percent(),
            self.penalty,
            tidy(self.average(), 2),
            self.slowdown_text()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let near =
            |want: &str, value: f64| want.parse::<f64>().is_ok_and(|w| (w - value).abs() < 0.005);
        all_wanted(goal, |key, want| match key {
            "hit" => near(want, self.hit_ns()),
            "rate" => near(want, self.miss_rate() * 100.0),
            "penalty" => near(want, f64::from(self.penalty)),
            "amat" => near(want, self.average()),
            "slowdown" => near(want, self.slowdown()),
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

    /// The misses of a whole walk, on the cache model alone.
    fn misses(walk: Walk, lines: usize, ways: usize) -> usize {
        let mut cache = Cache::new(lines, ways, LINE_WORDS);
        walk.words()
            .into_iter()
            .filter(|word| !cache.access(*word).hit)
            .count()
    }

    /// Plays a figure until it stops by itself.
    fn play(figure: &mut dyn Figure) {
        figure.act(&press("play"));
        let mut ticks = 0;
        while figure.ticking().is_some() {
            figure.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 1000, "it never stops");
        }
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("bits.cache.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("bits.cache.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    #[test]
    fn every_walk_reads_each_word_once() {
        for walk in Walk::ALL {
            let mut words = walk.words();
            assert_eq!(words.len(), WORDS);
            words.sort_unstable();
            assert_eq!(words, (0..WORDS).collect::<Vec<_>>(), "{walk:?}");
        }
        assert_eq!(Walk::Column.words()[..3], [0, 8, 16]);
        assert_eq!(Walk::Pair.words()[..4], [0, 32, 1, 33]);
    }

    /// By hand, for the lesson's cache of 8 lines of 4 words.
    ///
    /// By row: each of the 16 lines is read four times running, so it
    /// misses once: 16, whatever the ways.
    ///
    /// By column: a column touches lines 0, 2, … 14 (or 1, 3, … 15).
    /// Direct-mapped (8 sets) lines 0 and 8 share set 0, and so on, so
    /// each line is gone when its next column comes: 64. Two ways
    /// (4 sets): lines 0, 4, 8, 12 share set 0 and come round in turn
    /// through two places, so again none survives: 64.
    ///
    /// The pair: `a[i]` is in line i/4 and `b[i]` in line 8 + i/4.
    /// Direct-mapped they share a set and evict each other on every
    /// access: 64. Two ways hold both: each of 16 lines misses once.
    #[test]
    fn the_simulator_counts_what_a_hand_does() {
        assert_eq!(misses(Walk::Row, 8, 1), 16);
        assert_eq!(misses(Walk::Row, 8, 2), 16);
        assert_eq!(misses(Walk::Column, 8, 1), 64);
        assert_eq!(misses(Walk::Column, 8, 2), 64);
        assert_eq!(misses(Walk::Pair, 8, 1), 64);
        assert_eq!(misses(Walk::Pair, 8, 2), 16);
        // A cache that holds the whole matrix misses each line once, in
        // any order.
        for walk in Walk::ALL {
            for ways in [1, 2] {
                assert_eq!(misses(walk, 16, ways), 16, "{walk:?} {ways}");
            }
        }
        // Four lines: one set of two ways cannot hold a column's eight
        // lines, and still holds the pair.
        assert_eq!(misses(Walk::Row, 4, 1), 16);
        assert_eq!(misses(Walk::Column, 4, 1), 64);
        assert_eq!(misses(Walk::Column, 4, 2), 64);
        assert_eq!(misses(Walk::Pair, 4, 1), 64);
        assert_eq!(misses(Walk::Pair, 4, 2), 16);
    }

    #[test]
    fn the_least_recently_used_line_goes() {
        // One set of two ways, lines of one word: the word is the tag.
        let mut cache = Cache::new(2, 2, 1);
        assert!(!cache.access(10).hit);
        assert_eq!(cache.oldest(0), None, "a set with room evicts nothing");
        assert!(!cache.access(20).hit);
        assert_eq!(cache.oldest(0), Some(0));
        // Using 10 again makes 20 the older.
        assert!(cache.access(10).hit);
        assert_eq!(cache.oldest(0), Some(1));
        let third = cache.access(30);
        assert!(!third.hit);
        assert_eq!(third.evicted, Some(20));
        assert!(cache.access(10).hit);
        let back = cache.access(20);
        assert_eq!((back.hit, back.evicted), (false, Some(30)));
        // Direct-mapped: the one place is always the one that goes.
        let mut direct = Cache::new(4, 1, 4);
        assert_eq!(direct.place(13), (0, 3, 1));
        assert_eq!(direct.place(35), (2, 0, 3));
        assert!(!direct.access(0).hit);
        assert!(direct.access(3).hit, "the same line");
        let far = direct.access(16);
        assert_eq!((far.hit, far.set, far.evicted), (false, 0, Some(0)));
        assert_eq!(direct.held(0, 0), Some(4));
        assert!(!direct.access(1).hit, "a conflict miss");
    }

    #[test]
    fn the_figure_runs_the_same_cache() {
        for (walk, option) in [(Walk::Row, 0), (Walk::Column, 1), (Walk::Pair, 2)] {
            for ways in [1, 2] {
                let mut sim = CacheSim::new(&fig("cache-sim"));
                sim.act(&choose("order", option));
                sim.act(&choose("ways", ways - 1));
                assert!(sim.reached("at=0&done=0"));
                play(&mut sim);
                let want = misses(walk, 8, ways);
                assert!(
                    sim.reached(&format!(
                        "done=1&order={}&ways={ways}&misses={want}&hits={}",
                        walk.key(),
                        64 - want
                    )),
                    "{}",
                    sim.readout()
                );
                assert_eq!(sim.ticking(), None);
            }
        }
    }

    #[test]
    fn the_simulator_steps_pauses_and_starts_again() {
        let mut sim = CacheSim::new(&fig("cache-sim"));
        assert!(sim.readout().contains("none of the 64 accesses"));
        for _ in 0..5 {
            sim.act(&press("step"));
        }
        // Row 0: words 0 to 3 are one line, word 4 opens the next.
        assert!(sim.reached("at=5&misses=2&hits=3&rate_max=40&rate_min=40"));
        assert!(!sim.reached("rate_max=39") && !sim.reached("rate_min=41"));
        assert!(
            sim.readout()
                .contains("row 0, col 4 → line 1 → set 1: miss")
        );
        let drawn = sim.draw();
        assert!(drawn.contains("2 misses in 5 accesses · miss rate 40%"));
        assert!(drawn.contains("row 0, cols 4–7") && drawn.contains("lf-fill-bad lf-flash"));
        sim.act(&press("play"));
        assert_eq!(sim.ticking(), Some(220));
        sim.act(&Action::Tick);
        sim.act(&press("play"));
        assert_eq!(sim.ticking(), None, "paused");
        sim.act(&Action::Tick);
        assert!(sim.reached("at=6"));
        play(&mut sim);
        assert!(sim.reached("done=1&misses=16&rate_max=25&rate_min=25"));
        sim.act(&Action::Tick);
        sim.act(&press("step"));
        assert!(sim.reached("at=64"), "nothing past the end");
        // At the end the play button starts again.
        sim.act(&press("play"));
        assert!(sim.reached("at=0&done=0&order=row"));
        assert_eq!(sim.ticking(), None);
        // An eviction is told, and the LRU way marked.
        let mut pair = CacheSim::new(&fig("cache-sim").set("order", "pair"));
        pair.act(&press("step"));
        pair.act(&press("step"));
        assert!(
            pair.readout()
                .contains("row 4, col 0 → line 8 → set 0: miss, evicts line 0 (row 0, cols 0–3)"),
            "{}",
            pair.readout()
        );
        let two = CacheSim::new(&fig("cache-sim").set("ways", 2).set("lines", 16));
        assert!(two.reached("ways=2&lines=16") && two.draw().contains("set 7"));
        let mut two = CacheSim::new(&fig("cache-sim").set("ways", 2).set("order", "pair"));
        two.act(&press("step"));
        two.act(&press("step"));
        assert!(two.draw().contains("LRU") && two.draw().contains("r4 c0–3"));
    }

    #[test]
    fn an_address_splits_by_the_cache() {
        // The L1 of the lesson: 32 KiB, 8 ways, 64-byte lines.
        let l1 = split(32 * 1024, 64, 8, 48).expect("a whole cache");
        assert_eq!(
            l1,
            Split {
                sets: 64,
                offset: 6,
                index: 6,
                tag: 36
            }
        );
        assert_eq!(l1.fields(EXAMPLE_ADDRESS), (0x7_FFD4_2A6B, 15, 24));
        // An L2: 1 MiB, 16 ways.
        let l2 = split(1 << 20, 64, 16, 48).expect("a whole cache");
        assert_eq!((l2.sets, l2.offset, l2.index, l2.tag), (1024, 6, 10, 32));
        // The newer L1 of 48 KiB and 12 ways has 64 sets too.
        assert_eq!(split(48 * 1024, 64, 12, 48), Some(l1));
        // Direct-mapped, every line is a set.
        assert_eq!(split(32 * 1024, 64, 1, 48).map(|s| s.index), Some(9));
        assert_eq!(split(32 * 1024, 64, 3, 48), None);
        assert_eq!(split(32 * 1024, 48, 8, 48), None);
        assert_eq!(split(0, 64, 8, 48), None);
        // The fields put back together are the address.
        let (tag, set, offset) = l2.fields(EXAMPLE_ADDRESS);
        assert_eq!((tag << 16) | (set << 6) | offset, EXAMPLE_ADDRESS);
    }

    #[test]
    fn the_address_figure_follows_its_sliders() {
        let mut a = AddressSplit::new(&fig("cache-address"));
        assert!(a.reached("size=16&line=64&ways=1&sets=256&index=8&offset=6&tag=34"));
        a.act(&set("size", 15.0));
        a.act(&set("ways", 3.0));
        assert!(a.reached("size=32&line=64&ways=8&sets=64&index=6&offset=6&tag=36"));
        let drawn = a.draw();
        assert!(
            drawn.contains("sets = 32 KiB ÷ (64 B × 8 ways) = 64"),
            "{drawn}"
        );
        assert!(drawn.contains("tag: 36 bits") && drawn.contains("0x7FFD42A6B"));
        assert!(drawn.contains("15 of 64") && drawn.contains("24 of 64"));
        assert!(
            a.readout()
                .contains("36-bit tag, 6 index bits and 6 offset bits")
        );
        // Twice the ways, half the sets: one bit moves to the tag.
        a.act(&set("ways", 4.0));
        assert!(a.reached("sets=32&index=5&tag=37"));
        // The ends of every slider still leave a cache.
        for (size, line, ways) in [(12.0, 7.0, 4.0), (26.0, 4.0, 0.0), (99.0, -3.0, f64::NAN)] {
            a.act(&set("size", size));
            a.act(&set("line", line));
            a.act(&set("ways", ways));
            let s = a.split();
            assert!(s.sets >= 2 && s.tag + s.index + s.offset == 48, "{s:?}");
            assert!(!a.draw().is_empty());
        }
        let l2 = AddressSplit::new(
            &fig("cache-address")
                .set("size", 1024)
                .set("ways", 16)
                .set("addr", 0x1234),
        );
        assert!(l2.reached("size=1024&ways=16&sets=1024&index=10&tag=32"));
        assert!(l2.readout().contains("0x000000001234"));
    }

    #[test]
    fn the_average_is_hits_plus_the_share_of_misses() {
        assert!((amat(1.0, 0.03, 100.0) - 4.0).abs() < 1e-12);
        assert!((amat(1.0, 0.125, 100.0) - 13.5).abs() < 1e-12);
        assert!((amat(1.0, 1.0, 100.0) - 101.0).abs() < 1e-12);
        assert!((amat(4.0, 0.0, 100.0) - 4.0).abs() < 1e-12);
        // Nested: an L1 miss costs the average access time of L2.
        let l2 = amat(4.0, 0.2, 100.0);
        assert!((amat(1.0, 0.05, l2) - 2.2).abs() < 1e-12);

        let mut a = Amat::new(&fig("cache-amat"));
        assert!(a.reached("hit=1&rate=5&penalty=100&amat=6&slowdown=6"));
        assert!(a.draw().contains("1 ns + 5% × 100 ns = 6 ns"));
        assert!(a.draw().contains(
            "1\u{202f}000 accesses: 1\u{202f}000 ns of hits + 50 misses × 100 ns = 6\u{202f}000 ns"
        ));
        // One percent doubles the cost of a hit.
        a.act(&set("rate", 4.0));
        assert!(a.reached("rate=1&amat=2&slowdown=2"), "{}", a.readout());
        // The ordered walk, one miss in eight.
        a.act(&set("rate", 11.0));
        assert!(a.reached("rate=12.5&amat=13.5"), "{}", a.readout());
        assert!(a.readout().contains("12.5% of accesses miss"));
        a.act(&set("rate", 0.0));
        assert!(a.reached("amat=1&slowdown=1") && a.draw().contains("every access is a hit"));
        a.act(&set("hit", 0.5));
        a.act(&set("rate", 17.0));
        a.act(&set("penalty", 200.0));
        assert!(a.reached("hit=0.5&rate=100&penalty=200&amat=200.5&slowdown=401"));
        let l2 = Amat::new(
            &fig("cache-amat")
                .set("hit", 4)
                .set("rate", 12.5)
                .set("penalty", 60),
        );
        assert!(l2.reached("hit=4&rate=12.5&penalty=60&amat=11.5"));
    }

    #[test]
    fn the_ladder_stretches_to_human_time() {
        let scaled: Vec<String> = RUNGS.iter().map(|r| span(stretched(r.ns))).collect();
        assert_eq!(
            scaled,
            [
                "1 s",
                "4 s",
                "20 s",
                "1 min 40 s",
                "28 hours",
                "5.8 days",
                "116 days"
            ]
        );
        // The same, by the arithmetic: 100 ns is 100 s; 100 µs is 100 000 s,
        // a little over a day; 10 ms is ten million seconds.
        assert!((stretched(100.0) - 100.0).abs() < 1e-9);
        assert!((stretched(100_000.0) / 3600.0 - 27.78).abs() < 0.01);
        assert!((stretched(10_000_000.0) / 86_400.0 - 115.74).abs() < 0.01);
        let plain: Vec<String> = RUNGS.iter().map(|r| time(r.ns)).collect();
        assert_eq!(
            plain,
            [
                "1 ns", "4 ns", "20 ns", "100 ns", "100 µs", "0.5 ms", "10 ms"
            ]
        );
        assert_eq!(span(59.0), "59 s");
        assert_eq!(span(120.0), "2 min");
        // Each rung is slower than the one before.
        assert!(RUNGS.windows(2).all(|pair| pair[0].ns < pair[1].ns));

        let mut ladder = Ladder::new(&fig("cache-ladder"));
        assert!(ladder.reached("scaled=0&row=dram"));
        assert!(ladder.readout().contains("about 100 ns, 100 times"));
        ladder.act(&press("scale"));
        ladder.act(&Action::Hit("row:6".to_owned()));
        assert!(ladder.reached("scaled=1&row=disk"), "{}", ladder.readout());
        assert!(ladder.readout().contains("116 days"));
        let drawn = ladder.draw();
        assert!(drawn.contains("1 min 40 s") && drawn.contains("28 hours"));
        assert!(drawn.contains("10\u{202f}000\u{202f}000 times an L1 hit"));
        assert!(drawn.contains(r#"data-hit="row:0""#));
        ladder.act(&Action::Hit("row:9".to_owned()));
        ladder.act(&Action::Hit("row:0".to_owned()));
        assert!(ladder.reached("row=l1") && ladder.draw().contains("the yardstick"));
        assert!(
            Ladder::new(&fig("cache-ladder").set("scaled", 1).set("row", "ssd"))
                .reached("scaled=1&row=ssd")
        );
    }

    #[test]
    fn every_goal_of_the_lesson_can_be_reached() {
        let lesson = cache();
        let goals: Vec<&str> = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .filter_map(|q| q.id.rsplit('.').next())
            .collect();
        assert_eq!(goals, ["l1", "quarter", "thrash"]);

        let (mut l1, want) = goal(&lesson, "l1");
        assert!(!l1.reached(&want));
        l1.act(&set("size", 15.0));
        assert!(!l1.reached(&want));
        l1.act(&set("ways", 3.0));
        assert!(l1.reached(&want), "{}", l1.readout());

        // The column walk does not get there, with one way or two.
        let (mut quarter, want) = goal(&lesson, "quarter");
        play(quarter.as_mut());
        assert!(!quarter.reached(&want), "{}", quarter.readout());
        quarter.act(&choose("ways", 1));
        play(quarter.as_mut());
        assert!(!quarter.reached(&want), "{}", quarter.readout());
        quarter.act(&choose("order", 0));
        assert!(!quarter.reached(&want), "not before the walk is done");
        play(quarter.as_mut());
        assert!(quarter.reached(&want), "{}", quarter.readout());

        // The pair thrashes direct-mapped, and fits in two ways.
        let (mut thrash, want) = goal(&lesson, "thrash");
        play(thrash.as_mut());
        assert!(thrash.reached("done=1&misses=64") && !thrash.reached(&want));
        thrash.act(&choose("ways", 1));
        play(thrash.as_mut());
        assert!(thrash.reached(&want), "{}", thrash.readout());
        // Another walk with 16 misses is not this goal.
        thrash.act(&choose("order", 0));
        play(thrash.as_mut());
        assert!(thrash.reached("done=1&misses=16") && !thrash.reached(&want));
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = cache();
        assert_eq!(lesson.id, "bits.cache");
        assert!(
            (16..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((7..=10).contains(&questions), "{questions}");
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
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
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("cache-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                assert!(drawn.readout().ends_with('.'), "{}", spec.id);
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                figures.insert(spec.id.clone());
            }
            for text in texts {
                assert!(!text.contains('—'), "an em dash in: {text}");
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("cache-nothing")).is_none());

        // The numbers asked for, worked out here.
        let line = 64.0;
        assert_eq!(asked(&lesson, "perline"), 1_000_000.0 / (line / 4.0));
        assert_eq!(asked(&lesson, "colmiss"), misses(Walk::Column, 8, 1) as f64);
        let twice = asked(&lesson, "twice") / 100.0;
        assert!((amat(1.0, twice, 100.0) - 2.0).abs() < 1e-12);
        let (records, record, field) = (1_000_000.0, 64.0, 8.0);
        let structs = records * record / line;
        let arrays = records * field / line;
        assert_eq!((structs, arrays), (1_000_000.0, 125_000.0));
        assert_eq!(asked(&lesson, "soa"), structs / arrays);
        // And the ones the text states: the miss rates of the two walks,
        // the L1's lines and sets, the big array's stride.
        assert_eq!(misses(Walk::Row, 8, 1) * 4, WORDS);
        assert_eq!((32 * 1024 / 64, 32 * 1024 / 64 / 8), (512, 64));
        assert_eq!(10_000 * 8, 80_000);
        // Rows of 4 096 bytes: every element of a column has the same
        // index in the L1, whose sets repeat every 64 × 64 bytes.
        let l1 = split(32 * 1024, 64, 8, 48).expect("a whole cache");
        assert!((0..100_u64).all(|row| l1.fields(row * 4096).1 == 0));
    }
}
