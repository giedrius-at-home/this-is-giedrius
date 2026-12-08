//! The cache-friendly data lesson: how the layout of data decides what a
//! loop costs.
//!
//! Its figures: a struct's bytes in cache lines against a field's own
//! array, a Python list against a NumPy array, an array and a linked list
//! walked through a small cache with a prefetcher, and the staircase of
//! time per random access against the size of the working set.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![layout()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "data-aos" => Box::new(Fields::new(spec)),
        "data-pylist" => Box::new(PyList::new(spec)),
        "data-chase" => Box::new(Chase::new(spec)),
        "data-stairs" => Box::new(Stairs::new(spec)),
        _ => return None,
    })
}

fn layout() -> Lesson {
    Lesson::new("performance", "layout", "Cache-friendly data", 20)
        .summary("Count the bytes a loop pulls through the cache for each byte it uses, and choose the layout, the types and the order of accesses that close the gap.")
        .text(
            "The caches lesson of the first course gave you a cost model: memory moves in lines of 64 bytes, a line that is in no cache costs about 100 ns, and a loop that walks memory in order has its lines fetched ahead of it. This lesson turns that model into design. One question decides most of it:

> Of the bytes this loop pulls through the cache, how many does it use?

Take a service that logs events, each a 64-byte record:

```rust
struct Event {
    user: u64,
    time: u64,
    amount: f32,
    kind: u32,
    payload: [u8; 40],
}

fn total(events: &[Event]) -> f32 {
    events.iter().map(|e| e.amount).sum()
}
```

`size_of::<Event>()` is 64, so a `Vec<Event>` puts one event in each cache line: an **array of structs**. `total` reads 4 bytes of every event and the other 60 ride along. It uses 1/16 of what it loads.

The other way keeps each field in an array of its own, a **struct of arrays**:

```rust
struct Events {
    user: Vec<u64>,
    time: Vec<u64>,
    amount: Vec<f32>,
    kind: Vec<u32>,
    payload: Vec<[u8; 40]>,
}

fn total(events: &Events) -> f32 {
    events.amount.iter().sum()
}
```

Now the amounts sit side by side, 64 ÷ 4 = 16 to a line, and the loop uses every byte it loads.",
        )
        .figure(
            fig("data-aos"),
            "The first four cache lines of the array, and what a scan of one field does with them. Change the size of the struct and of the field, then give the field an array of its own. Make the struct larger than a line and see which lines are never loaded.",
        )
        .number(
            "lines24",
            "A weather pipeline keeps 1 000 000 readings in a `Vec<Reading>` that starts on a line boundary:

```rust
struct Reading {
    time: u64,
    station: u32,
    kind: u32,
    value: f32,
    flags: u32,
}
```

`size_of::<Reading>()` is 24. A loop reads `value` of every reading, in order, with nothing in the cache. How many cache lines does it load?",
            375_000.0,
            "lines",
            "The values are 24 bytes apart, less than a line, so the loop skips no line of the array: it loads all 24 000 000 bytes, 24 000 000 ÷ 64 = 375 000 lines, to use 4 000 000 of them. That is 2.67 readings to a line and 1/6 of the loaded bytes used.

A million would be right for records of 64 bytes or more, where each `value` is in a line of its own. And 62 500 is what the values need as a `Vec<f32>`: six times fewer lines than here. Set the figure to 24 bytes and compare the two layouts.",
        )
        .hint("The values are 24 bytes apart and a line is 64 bytes. Is any line of the array left untouched?")
        .text(
            "Three more moves follow from the same count.

**Split hot from cold.** You rarely need every field in its own array. Keep together what the hot loop reads together, and move the rest out, at the same index:

```rust
struct Hot {
    amount: f32,
    kind: u32,
}

struct Cold {
    user: u64,
    time: u64,
    payload: [u8; 40],
}

struct Events {
    hot: Vec<Hot>,
    cold: Vec<Cold>,
}
```

A loop that filters on `kind` and sums `amount` now reads 8-byte records, 8 to a line, and uses all of each. Fields that are always read together belong in one struct. A scan would not notice, but a lookup of one element at a random index costs one miss this way, and one miss for each field when every field has its own array.

**Use the narrowest type that holds the value.** An `f32` in place of an `f64` doubles what a line holds, from 8 values to 16. Weights quantised to 8 bits fit 64 to a line, four times as many as `f32`, which is part of why a quantised model runs faster and not only loads faster. A `u32` index is half the size of a pointer and still names 4 billion things.

**Mind the struct's size.** Padding is loaded like any other byte. The Rust course's lesson on what a value looks like in bytes showed how the order of the fields and `#[repr(C)]` decide a struct's size. Here is why it matters: a record that grows from 16 bytes to 24 puts 2.67 in a line where 4 were.",
        )
        .goal(
            "sixteen",
            "This loop reads one `f64` field of a 64-byte struct: one useful value in every line it loads. Change what you must so that every line it loads holds sixteen useful values.",
            fig("data-aos").set("struct", 64).set("field", 8),
            "per_line=16",
            "Two changes. In an array of its own the field is all the loop loads: 64 ÷ 8 = 8 values to a line. Stored in 4 bytes, as an `f32`, it is 16 to a line, and the scan loads 62.5 lines for every thousand elements where it loaded 1 000: sixteen times fewer.

Shrinking the struct cannot get there. Even at 16 bytes an array of structs holds 4 elements to a line. This pair of moves is what you make when a feature lives in a `float32` NumPy array of its own and not as one field of a record.",
        )
        .hint("A line is 64 bytes. How many bytes may each value take, and what may sit between two values?")
        .text(
            r"
A **columnar** format is the struct of arrays written down as a standard. **Arrow** keeps each column of a table as one contiguous buffer in memory. **Parquet** stores each column's values together on disk, so a query over 3 columns of 50 reads the bytes of 3. A **NumPy** array is one such buffer with a shape. A scan of a column loads that column only, in order.

The opposite is a Python `list`. It is an array of 8-byte pointers, and each points to an object somewhere on the heap. For an `int` whose absolute value is below 2³⁰ that object is 28 bytes: 8 of reference count, 8 pointing to its type, 8 for the sign and the number of digits, and 4 of digits.

```python
import sys
from collections import Counter

xs = list(range(1000, 2000))
print(sys.getsizeof(1000), sys.getsizeof(xs))
print(Counter(id(b) - id(a) for a, b in zip(xs, xs[1:])).most_common(1))
```

On the server, with Python 3.14, this prints:

```
28 8056
[(32, 995)]
```

The list is a 56-byte header and 1 000 pointers. In CPython `id` is an object's address, so the second line says where the objects are: 995 of the 999 neighbours in the list are exactly 32 bytes apart in memory. The allocator hands out small blocks in steps of 16 bytes, so a 28-byte `int` takes 32, and objects made one after another mostly sit side by side.

That order does not last. In a program that has run for a while, a new object goes wherever a block is free.

> CPython keeps one shared object for each integer from −5 to 256. A list of such numbers holds many pointers to the same few objects.
",
        )
        .figure(
            fig("data-pylist").set("n", 6),
            "Eight numbers as a list and as an array, drawn in cache lines, with the bill for the n you choose below. Change the dtype. Then shuffle the list and follow the arrows.",
        )
        .about(
            "listmem",
            "A list holds 1 000 000 different integers, each a 28-byte object in a 32-byte block. Counting the list's 8-byte pointers and the blocks, how many megabytes is that? (1 MB = 10⁶ bytes. Leave out the list's 56-byte header.)",
            40.0,
            0.1,
            "MB",
            "Each number costs 8 + 32 = 40 bytes: 40 MB. As an `int64` array it is 8 MB, a fifth, and as `int16`, if the values fit, 2 MB.

A sum pays the same ratio in cache lines: 125 000 lines of pointers and 500 000 lines of objects, against 125 000 lines for the `int64` array. Of each object's 32 bytes it wants the 4 that hold the digits.",
        )
        .hint("One pointer and one block for each number.")
        .text(
            r#"
And that was the good case, with the objects still in the order they were made. Shuffle the list and it adds the same numbers more slowly:

```python
import random
import time

xs = list(range(1000, 2_001_000))


def timed(xs):
    start = time.perf_counter()
    total = sum(xs)
    return total, (time.perf_counter() - start) * 1000


print("in order: %d in %.0f ms" % timed(xs))
random.shuffle(xs)
print("shuffled: %d in %.0f ms" % timed(xs))
```

One run on the server printed:

```
in order: 2001999000000 in 12 ms
shuffled: 2001999000000 in 94 ms
```

Your times will differ, and so will two runs on a shared machine. The gap stays. Its cause is who can know the next address.

In an array, element i + 1 is a fixed distance after element i. The hardware **prefetcher** watches the addresses a loop asks for, recognises a run of neighbouring lines or a constant stride, and fetches ahead, so that the line is there when the loop arrives. The core helps as well: it can work out the coming addresses without waiting for the data, and keeps ten or more misses in flight at once.

A **linked list** allows neither. The address of the next node is stored in the current one:

```rust
struct Node {
    value: u64,
    next: Option<Box<Node>>,
}
```

Until the load of a node has returned, nothing in the machine knows where the next node is. Every hop waits for the hop before, and if the nodes are scattered, every hop is a miss paid in full. This is **pointer chasing**. A tree walked from its root does it, and so does a hash table that hangs a list on each bucket.

Anything that stores a pointer per element is a milder case: a `Vec<Box<T>>`, a `Vec<String>`, the Python list above. The pointers sit in an array, so the core can fetch several objects at once, but their addresses follow no stride that a prefetcher can extend. (Some recent cores, Apple's among them, can prefetch through an array of pointers; do not count on it.)
"#,
        )
        .figure(
            fig("data-chase"),
            "The same 64 values twice: in an array, and in a linked list whose nodes were allocated in a shuffled order. Each walk has a cache of 4 lines to itself, and a prefetcher that fetches the next line whenever a line is read. Press Play and watch where each hop lands.",
        )
        .goal(
            "inorder",
            "Make the walk of the list miss exactly as often as the walk of the array, and play it to the end.",
            fig("data-chase"),
            "done=1&same=1",
            "Allocate the nodes in order. Then node i + 1 lies right after node i, the list is an ordered walk through its 16 lines, and the prefetcher stays one line ahead of it: 1 miss, the very first read, the same as the array. Shuffled, the same hops through the same cache took 48 misses.

Now switch the prefetcher off: the ordered list takes 16 misses against the array's 8. Each takes one miss per line, and a 16-byte node puts 4 values in a line where the array puts 8. That factor of two is what a pointer per value costs when everything else is perfect.

So a list built in one go, or from an arena, is bearable. It decays with use: after enough insertions and removals, the order of the nodes in memory has little to do with their order in the list.",
        )
        .hint("Only one control changes where the nodes are.")
        .goal(
            "fits",
            "The nodes are shuffled again, and they stay shuffled. Change something else so that the whole walk of the list ends with at most 16 misses.",
            fig("data-chase"),
            "done=1&order=shuffled&list_max=16",
            "Give the cache room for the whole list: 16 lines. Nothing is evicted any more, so each line is missed at most once, whatever the order of the hops: 16 misses without the prefetcher, and 10 with it, because some lines happen to be fetched as the neighbour of an earlier one. With 8 lines the same walk took 36.

Scattered data is slow only while it does not fit. Once the whole working set is in the cache, the order of the accesses stops mattering. The rest of this lesson is about that boundary.",
        )
        .hint("Neither the order nor the prefetcher: what else is there?")
        .about(
            "walk",
            "A linked list has 1 000 000 nodes scattered over a heap far larger than the caches. Every hop is a miss of about 100 ns, and each must finish before the next can start. About how many milliseconds does one walk of the list take?",
            100.0,
            1.0,
            "ms",
            "1 000 000 × 100 ns = 100 000 000 ns = 100 ms: a tenth of a second for a million additions. At 3 GHz that is 300 cycles of waiting for each cycle or two of work.

The same values in a `Vec<u64>` are 8 MB in 125 000 lines. Even if every line were a full miss, one after the other, that would be 12.5 ms. It takes far less, because the lines are fetched ahead and several at a time.",
        )
        .hint("A million hops of 100 ns each. A millisecond is a million nanoseconds.")
        .text(
            "Four repairs, the cheapest first.

**Flatten.** One `Vec<f32>` with a computed index, not a `Vec<Vec<f32>>`: the Rust course's lesson on what a value looks like in bytes worked that one through. A `Vec<String>` of short strings has the same cure: one buffer with the bytes of all the strings end to end, and an array of offsets into it. That is how Arrow stores a column of strings.

**Store values, not boxes.** `Vec<T>` and not `Vec<Box<T>>`, unless `T` must be a trait object.

**Indices in place of pointers.** Keep all the nodes of a tree or a graph in one `Vec`, an **arena**, and let them name each other by position:

```rust
struct Node {
    key: f64,
    left: u32,
    right: u32,
}

const NONE: u32 = u32::MAX;

struct Tree {
    nodes: Vec<Node>,
    root: u32,
}

impl Tree {
    fn contains(&self, key: f64) -> bool {
        let mut at = self.root;
        while at != NONE {
            let node = &self.nodes[at as usize];
            if key == node.key {
                return true;
            }
            at = if key < node.key { node.left } else { node.right };
        }
        false
    }
}
```

The nodes are neighbours in one allocation, the whole tree is freed in one call, and the borrow checker has no web of owners to object to. A search is still a chain of loads that depend on each other. What changed is how many nodes share a line and a page.

**A hash table that probes its own array.** A table built by **chaining** hangs a linked list on each bucket, so a lookup hops from the bucket to a node and on to the next. **Open addressing** keeps the entries in the table's own array, and on a collision tries other slots of the same array. Rust's `HashMap` is of the second kind, a port of Google's SwissTable: beside the slots it keeps one byte for each, with 7 bits of the hash, and a lookup compares a whole group of those bytes, 8 or 16 neighbours, in one SIMD operation before it touches a slot, and only then moves to another group.",
        )
        .number(
            "indices",
            "A binary tree has 100 million nodes. With `left` and `right` as `Option<Box<Node>>` a node is 24 bytes: 8 for the key and 8 for each child. With `u32` indices, as above, it is 16. How many megabytes smaller are the nodes with indices? (1 MB = 10⁶ bytes.)",
            800.0,
            "MB",
            "8 bytes × 100 000 000 = 800 MB: 2.4 GB becomes 1.6 GB, and a cache line holds 4 nodes where it held 2.67. `Option<Box<Node>>` is 8 bytes thanks to the niche you met in the Rust course: the null pointer means `None`. The index plays the same trick by hand, with `u32::MAX` as its `None`.

The prices: at most about 4.29 billion nodes, and a bounds check on every step. The boxed tree pays one that `size_of` does not show: each of its 100 million nodes is an allocation of its own, with the allocator's bookkeeping around it, placed wherever there was room.",
        )
        .hint("The difference for one node, times the number of nodes.")
        .text(
            "Some accesses cannot be put in order. A hash table is probed at random by design, and so is an embedding table indexed by token id. Then one number decides the cost: the **working set**, the bytes a loop keeps coming back to.

Probe a table of W bytes at random. Once W is larger than L1, a probe finds its line in L1 with a probability of about (size of L1) ÷ W. The same holds for each level in turn. Plot the time of an access against W and you get a **staircase**: flat at about 1 ns while everything fits in L1, a step up to L2's time, a step to L3's, and a last one to main memory.

Address translation adds a step of its own. The Linux course's lesson on virtual memory gave the TLB's **reach**: entries × page size, 1 536 × 4 KiB = 6 MiB for a typical second-level TLB. Past the reach an access also pays for a walk of the page table: up to four reads, cheap while the tables fit in a cache, and as dear as a miss of their own when they do not.

The next figure is this model with typical numbers: an L1 of 32 KiB at 1 ns, an L2 of 1 MiB at 4 ns, an L3 of 32 MiB at 20 ns, and main memory at 100 ns. The steps of your own machines are elsewhere. The task after it measures them.",
        )
        .figure(
            fig("data-stairs").set("count", 20).set("entry", 8),
            "Time per random access against the size of the table, both on log scales. Grow the table and watch which level answers. Then make the entries smaller, and change the page size.",
        )
        .goal(
            "l2",
            "Find the largest table that still fits entirely in this model's L2.",
            fig("data-stairs").set("count", 20).set("entry", 8),
            "bytes=1048576",
            "L2 holds 1 MiB = 1 048 576 bytes: 131 072 entries of 8 bytes, which is 2¹⁷. There a random access takes about 3.9 ns: 1/32 of the probes still land in L1 and the rest in L2. One doubling more and half the probes fall through to L3: about 12 ns, three times the time for twice the data.

This is the arithmetic for sizing a hash table, a Bloom filter or the block of a blocked algorithm: choose the level it must fit in, and count.",
        )
        .hint("L2 is 1 MiB in this model. How many entries of 8 bytes is that?")
        .goal(
            "both",
            "A graph keeps 4 194 304 edges (2²²) as 16-byte records: 64 MiB, probed at random at about 74 ns a probe. Keep the number of entries, and bring a random access under 20 ns.",
            fig("data-stairs").set("count", 22).set("entry", 16),
            "count=22&ns_max=20",
            "Two steps to climb down. Entries of 8 bytes, two `u32` node indices in place of two pointers, halve the table to 32 MiB, which fits in L3: about 32.5 ns. What is left above L3's 20 ns is translation. 32 MiB is far past the TLB's reach of 6 MiB, so four probes in five also walk the page table. With 2 MiB pages the reach is 1 536 × 2 MiB = 3 GiB and that step is gone: about 19.5 ns.

Neither change is enough alone: 16-byte entries on 2 MiB pages still take about 60 ns. This is the usual shape of the work. Find which step you are standing on, then remove it.",
        )
        .hint("First make the table fit in L3. Then look at what the readout says about the TLB.")
        .task(
            r#"
**Measure your own staircase.** Save this as `stairs.rs`. It builds a table whose entries form one cycle in a random order, and follows it. Each hop's address comes out of the hop before, so no two misses overlap and the time per hop is the latency of one access.

```rust
use std::hint::black_box;
use std::time::Instant;

/// A small fixed generator (xorshift): no crate needed.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

fn main() {
    let mut state = 0x9E37_79B9_7F4A_7C15;
    // Tables of 2^10 to 2^25 entries of 4 bytes: 4 KiB to 128 MiB.
    for bits in 10..=25 {
        let n = 1usize << bits;
        // One cycle through every entry, in a random order (Sattolo).
        let mut table: Vec<u32> = (0..n as u32).collect();
        for i in (1..n).rev() {
            let j = (next(&mut state) % i as u64) as usize;
            table.swap(i, j);
        }
        let hops = 4_000_000;
        let mut at = 0u32;
        let start = Instant::now();
        for _ in 0..hops {
            at = table[at as usize];
        }
        let ns = start.elapsed().as_nanos() as f64 / hops as f64;
        black_box(at);
        println!("{:>8} KiB  {ns:6.1} ns per hop", n * 4 / 1024);
    }
}
```

```bash
rustc -O stairs.rs && ./stairs
```

It needs 128 MiB for its largest table and a few seconds. One run on the server printed:

```
       4 KiB     1.4 ns per hop
       8 KiB     1.3 ns per hop
      16 KiB     1.3 ns per hop
      32 KiB     1.4 ns per hop
      64 KiB     1.3 ns per hop
     128 KiB     3.0 ns per hop
     256 KiB     4.2 ns per hop
     512 KiB     5.3 ns per hop
    1024 KiB    10.5 ns per hop
    2048 KiB    21.2 ns per hop
    4096 KiB    29.7 ns per hop
    8192 KiB    34.7 ns per hop
   16384 KiB    78.1 ns per hop
   32768 KiB    89.1 ns per hop
   65536 KiB    91.2 ns per hop
  131072 KiB    93.1 ns per hop
```

Read it against the model. Flat at about 1.3 ns up to 64 KiB: an L1 of 64 KiB, where the model has 32. A second level of 3 to 5 ns that ends near 1 MiB, a third of 20 to 35 ns up to about 8 MiB, and about 90 ns after that: main memory. The third level is a cache shared with the chip's other cores, and the reach of this core's TLB (about 5 MiB with 4 KiB pages) falls in the same range, so the edge near 8 MiB is not the size of any one cache. Other programs share the server's two cores, and another run gave times up to twice as long with the edges in the same places. On your laptop both the heights and the edges will be different.

Measuring is sometimes the only way to know. On the server, a virtual machine, `lscpu --caches` lists L1d, L1i and L2 with the sizes left empty: a hypervisor does not always pass them on. On a Mac, `sysctl hw.cachelinesize hw.perflevel0.l1dcachesize hw.perflevel0.l2cachesize` prints the line and the sizes for the performance cores (`perflevel1` for the efficiency cores). Apple silicon reports a line of 128 bytes, not 64: every count of values to a line doubles there, and none of the ratios in this lesson change.
"#,
        )
        .text(
            "When the working set cannot shrink, change the order of the accesses. **Sort or batch by key.** 64 million lookups into a table of 256 MiB, taken as they arrive, are 64 million random probes. Sorted by key first, they sweep the table once from front to back: neighbouring lookups share lines and pages, and the sweep is a stream that the prefetcher follows. The sort has a cost, but it works on a compact array of keys.

A sort-merge join is this idea, and so is a database that sorts row ids before it fetches the rows. A partitioned hash join is the other half of it: split both inputs by a few bits of the hash until each part's table fits in the cache, then join part by part. Its best-known form, the radix join, which partitions in several passes so that each pass also stays within the TLB's reach, comes from the people who built MonetDB, the column store from CWI in Amsterdam.

The same count explains things you have met in PyTorch and pandas:

- A `DataLoader` **collates** a batch: the default collate function stacks the samples into one contiguous tensor, so a batch of 64 is one block and not 64 separate allocations.
- After `permute` or `transpose`, a tensor is a view of the same buffer with other strides, and walking it in its new order jumps through memory. `.contiguous()` copies it into that order once.
- `x.to(memory_format=torch.channels_last)` lays an image batch out with the channels of each pixel side by side, the order in which many convolution kernels read it.
- A pandas column of dtype `object` that holds strings is a Python list under another name: pointers to `str` objects. The same column as `string[pyarrow]` is the Arrow layout: all the bytes end to end, and their offsets.",
        )
        .multi(
            "foresee",
            "Each of these loops runs over data far larger than the caches. Which of them pay a possible cache miss per element, at an address that a stride prefetcher cannot foresee? Tick every one.",
            &[
                "Summing a `Vec<f64>` from first to last.",
                "Summing every third element of a NumPy `float64` array: `a[::3].sum()`.",
                "Summing a `Vec<Box<f64>>` whose boxes were allocated at different times.",
                "Walking a `LinkedList<u64>` that has seen many insertions and removals.",
                "Adding up the lengths of the strings in a pandas `object` column.",
                "Adding up the lengths of the strings in an Arrow string column.",
                "A gather, `out[i] = table[idx[i]]`, with `idx` in random order.",
            ],
            &[2, 3, 4, 6],
            "The boxes, the list, the `object` column and the gather each reach every element through an address that is data: a pointer or an index. No stride connects one to the next.

Every third element is a constant stride of 24 bytes, less than a line: the loop still walks the lines in order and the prefetcher follows. An Arrow string column gives the lengths in bytes without touching a string, as the differences of neighbouring offsets, which are one contiguous array.

Among the four there is one more difference. In the gather, the boxes and the `object` column, the addresses are all sitting in an array, so the core overlaps several misses. In the linked list each address is hidden inside the node before, and the misses come strictly one at a time.",
        )
        .hint("For each loop, ask where the address of the next element comes from: from arithmetic, or from data?")
        .text(
            "**What you can do now**

- Count, for a loop and a layout, the cache lines it loads and the share of the loaded bytes it uses.
- Choose between an array of structs, a hot and cold split and separate arrays, and say what a narrower type buys.
- Say what a Python list costs for each number, and why Arrow, Parquet and NumPy are scanned faster.
- Tell which walks a prefetcher can follow and which pay for every hop, and replace pointers by indices into one allocation.
- Place a working set on the staircase: which cache level holds it, and whether the TLB reaches it.
- Restore locality by sorting or batching the accesses.

Next: loop order, blocking and tiling, the same counting applied to matrices.",
        )
}

/// A cache line, in bytes.
const LINE: u64 = 64;
const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(f64::from(min), f64::from(max))) as u32
}

/// The stop of `stops` nearest to `want`.
fn nearest(stops: &[u64], want: i64) -> usize {
    let want = u64::try_from(want).unwrap_or(0);
    (0..stops.len())
        .min_by_key(|i| stops[*i].abs_diff(want))
        .unwrap_or(0)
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

/// A number that may have a fraction, with its thousands apart when it is
/// whole: "1 000", "62.5".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn amount(value: f64) -> String {
    if value.fract() == 0.0 && value >= 0.0 {
        grouped(value as u128)
    } else {
        tidy(value, 3)
    }
}

// A struct's bytes in cache lines, against a field's own array.

/// The sizes of the struct the slider stops at, in bytes.
const STRUCTS: [u64; 7] = [16, 24, 32, 48, 64, 96, 128];
/// The sizes of the field the loop reads.
const FIELDS: [u64; 4] = [1, 2, 4, 8];

/// How many cache lines a loop loads when it reads the first `field`
/// bytes of each of `n` elements that lie `stride` bytes apart, in order,
/// in an array that starts on a line boundary.
pub fn lines_loaded(n: u64, stride: u64, field: u64) -> u64 {
    let mut lines = 0;
    // The first line not loaded yet.
    let mut fresh = 0;
    for k in 0..n {
        let first = (k * stride / LINE).max(fresh);
        let end = (k * stride + field - 1) / LINE + 1;
        if end > first {
            lines += end - first;
            fresh = end;
        }
    }
    lines
}

/// The figure scans this many elements: enough to end on a line boundary
/// for every size it offers.
const SCAN: u64 = 64_000;

/// What a scan of [`SCAN`] elements loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    lines: u64,
    field: u64,
}

impl Scan {
    /// A scan that reads `field` bytes of each element, `stride` apart.
    pub fn of(stride: u64, field: u64) -> Self {
        Self {
            lines: lines_loaded(SCAN, stride, field),
            field,
        }
    }

    /// The lines loaded for every thousand elements.
    pub fn per_thousand(self) -> f64 {
        1000.0 * self.lines as f64 / SCAN as f64
    }

    /// How many of the values the loop wants lie in each line it loads.
    pub fn per_line(self) -> f64 {
        SCAN as f64 / self.lines as f64
    }

    /// The share of the loaded bytes that the loop reads.
    pub fn used(self) -> f64 {
        (SCAN * self.field) as f64 / (self.lines * LINE) as f64
    }
}

/// A loop that reads one field of every element, drawn on the cache lines
/// of the array.
#[derive(Clone, Debug)]
pub struct Fields {
    /// Which of [`STRUCTS`].
    size: usize,
    /// Which of [`FIELDS`].
    field: usize,
    /// The field has an array of its own.
    split: bool,
}

impl Fields {
    /// `struct` and `field` in bytes (the nearest stop), and `soa` to
    /// start with the field in its own array.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            size: nearest(&STRUCTS, spec.whole("struct", 64)),
            field: nearest(&FIELDS, spec.whole("field", 4)),
            split: spec.flag("soa"),
        }
    }

    fn bytes(&self) -> u64 {
        STRUCTS[self.size]
    }

    fn field(&self) -> u64 {
        FIELDS[self.field]
    }

    /// The distance from one value the loop reads to the next.
    fn stride(&self) -> u64 {
        if self.split {
            self.field()
        } else {
            self.bytes()
        }
    }

    fn scan(&self) -> Scan {
        Scan::of(self.stride(), self.field())
    }

    fn values(&self) -> String {
        let per_line = self.scan().per_line();
        format!(
            "{} useful {}",
            tidy(per_line, 2),
            if per_line == 1.0 { "value" } else { "values" }
        )
    }

    fn percent(&self) -> String {
        tidy(100.0 * self.scan().used(), 2)
    }
}

impl Figure for Fields {
    fn size(&self) -> (u32, u32) {
        (400, 238)
    }

    fn draw(&self) -> String {
        const LEFT: f64 = 46.0;
        const BYTE: f64 = 5.5;
        const ROWS: u64 = 4;
        let mut svg = Svg::new();
        let (stride, field) = (self.stride(), self.field());
        let wide = BYTE * field as f64;
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            if self.split {
                "the field's own array: its first four cache lines"
            } else {
                "the array of structs: its first four cache lines"
            },
        );
        for line in 0..ROWS {
            let top = 22.0 + 38.0 * line as f64;
            let (from, to) = (line * LINE, (line + 1) * LINE);
            let x = |byte: u64| LEFT + BYTE * (byte - from) as f64;
            let elements = from / stride..=(to - 1) / stride;
            // A value starts in this line, so the loop loads it.
            let read = elements.clone().any(|k| k * stride >= from);
            svg.text((4.0, top + 18.0), "lf-small", &format!("line {line}"));
            if !read {
                svg.rect((LEFT, top, BYTE * 64.0, 28.0), 3.0, "lf-soft");
                svg.text(
                    (LEFT + BYTE * 32.0, top + 18.0),
                    "lf-mid lf-small lf-muted",
                    "never loaded: the loop reads nothing here",
                );
                continue;
            }
            svg.rect((LEFT, top, BYTE * 64.0, 28.0), 3.0, "lf-box");
            for k in elements {
                let (start, end) = ((k * stride).max(from), ((k + 1) * stride).min(to));
                let begins = k * stride >= from;
                // Where the bytes the loop does not read begin.
                let rest = if begins { start + field } else { start };
                if !self.split {
                    svg.rect(
                        (x(start), top, BYTE * (end - start) as f64, 28.0),
                        3.0,
                        "lf-box",
                    );
                }
                if begins {
                    svg.rect(
                        (x(start) + 1.0, top + 1.0, wide - 2.0, 26.0),
                        2.0,
                        "lf-fill-good",
                    );
                }
                let room = BYTE * (end - rest) as f64;
                if self.split {
                    if wide >= 20.0 {
                        svg.text(
                            (x(start) + wide / 2.0, top + 18.0),
                            "lf-mid lf-tiny",
                            &k.to_string(),
                        );
                    }
                } else if room >= 62.0 {
                    let name = if begins {
                        format!("element {k}")
                    } else {
                        format!("… element {k}")
                    };
                    svg.text((x(rest) + 5.0, top + 18.0), "lf-small lf-muted", &name);
                } else if room >= 16.0 {
                    svg.text(
                        (x(rest) + room / 2.0, top + 18.0),
                        "lf-mid lf-tiny lf-muted",
                        &k.to_string(),
                    );
                }
            }
        }
        svg.rect((LEFT, 176.0, 10.0, 10.0), 2.0, "lf-fill-good");
        svg.text((LEFT + 15.0, 185.0), "lf-small", "read by the loop");
        svg.rect((LEFT + 130.0, 176.0, 10.0, 10.0), 2.0, "lf-box");
        svg.text(
            (LEFT + 145.0, 185.0),
            "lf-small",
            "loaded with it, not used",
        );
        svg.text(
            (200.0, 210.0),
            "lf-mid lf-big",
            &format!("{} in every line loaded", self.values()),
        );
        svg.text(
            (200.0, 230.0),
            "lf-mid lf-small",
            &format!(
                "{}% of loaded bytes used · {} lines per {} elements",
                self.percent(),
                amount(self.scan().per_thousand()),
                grouped(1000)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "struct",
                "Struct size",
                (0.0, (STRUCTS.len() - 1) as f64, 1.0),
                self.size as f64,
                format!("{} bytes", self.bytes()),
            ),
            pick(
                "field",
                "Field the loop reads",
                &["1 byte", "2 bytes", "4 bytes", "8 bytes"],
                self.field,
            ),
            toggle("soa", "Keep the field in an array of its own", self.split),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("struct") {
            self.size = stop(value, 0, STRUCTS.len() as u32 - 1) as usize;
        }
        if let Some(field) = action.picked("field") {
            self.field = field.min(FIELDS.len() - 1);
        }
        if action.pressed() == Some("soa") {
            self.split = !self.split;
        }
    }

    fn readout(&self) -> String {
        let field = self.field();
        let lines = amount(self.scan().per_thousand());
        let thousand = grouped(1000);
        let field_bytes = counted(field as usize, "byte", "bytes");
        if self.split {
            format!(
                "With the {field}-byte field in an array of its own, the loop loads {lines} lines for every {thousand} elements and reads every byte of them: {} in every line. The other {} of each element stay out of the cache.",
                self.values(),
                counted((self.bytes() - field) as usize, "byte", "bytes"),
            )
        } else {
            format!(
                "In an array of {}-byte structs, a loop that reads {field_bytes} of each loads {lines} lines for every {thousand} elements and reads {}% of the bytes in them: {} in every line it loads.",
                self.bytes(),
                self.percent(),
                self.values(),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let scan = self.scan();
        let is = |want: &str, have: f64| want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9);
        all_wanted(goal, |key, want| match key {
            "soa" => (want == "1") == self.split,
            "struct" => want.parse() == Ok(self.bytes()),
            "field" => want.parse() == Ok(self.field()),
            "per_line" => is(want, scan.per_line()),
            "lines" => is(want, scan.per_thousand()),
            "used" => is(want, 100.0 * scan.used()),
            _ => false,
        })
    }
}

// A Python list against a NumPy array.

/// A pointer, and so one slot of a Python list.
const POINTER: u64 = 8;
/// What `sys.getsizeof([])` returns: the list without its slots.
const LIST_HEADER: u64 = 56;
/// What `sys.getsizeof` returns for an `int` below 2³⁰.
const INT_OBJECT: u64 = 28;
/// The block the allocator hands out for it: the next multiple of 16.
const INT_BLOCK: u64 = INT_OBJECT.div_ceil(16) * 16;
/// The array's element types, with their sizes.
const DTYPES: [(&str, u64); 3] = [("int64", 8), ("int32", 4), ("int16", 2)];
/// Where each of the eight drawn slots points once the list is shuffled.
const SHUFFLED: [usize; 8] = [3, 6, 0, 5, 1, 7, 2, 4];
/// The slider goes from ten numbers to 10 to this power.
const MOST: u32 = 8;

/// The bytes of a list of `n` numbers: its header and slots, and the
/// blocks of its `int` objects.
pub fn list_bytes(n: u64) -> (u64, u64) {
    (LIST_HEADER + POINTER * n, INT_BLOCK * n)
}

/// The cache lines that `count` bytes side by side take.
pub fn lines_of(count: u64) -> u64 {
    count.div_ceil(LINE)
}

/// A count of bytes in decimal units: "456 B", "40 MB".
fn decimal(count: u64) -> String {
    const UNITS: [&str; 4] = ["B", "kB", "MB", "GB"];
    let mut value = count as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    format!("{} {}", tidy(value, 1), UNITS[unit])
}

/// The same numbers as a Python list and as a NumPy array.
#[derive(Clone, Debug)]
pub struct PyList {
    /// There are 10 to this power numbers.
    power: u32,
    /// Which of [`DTYPES`].
    dtype: usize,
    shuffled: bool,
}

impl PyList {
    /// `n` is the power of ten of the count (6 for a million), `dtype`
    /// one of `int64`, `int32` and `int16`, and `shuffled` starts with
    /// the list shuffled.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            power: u32::try_from(spec.whole("n", 6).clamp(1, i64::from(MOST))).unwrap_or(6),
            dtype: DTYPES
                .iter()
                .position(|(name, _)| *name == spec.text("dtype", "int64"))
                .unwrap_or(0),
            shuffled: spec.flag("shuffled"),
        }
    }

    fn n(&self) -> u64 {
        10u64.pow(self.power)
    }

    fn item(&self) -> u64 {
        DTYPES[self.dtype].1
    }

    fn list_total(&self) -> u64 {
        let (slots, objects) = list_bytes(self.n());
        slots + objects
    }

    fn array_total(&self) -> u64 {
        self.n() * self.item()
    }

    /// The lines a sum of the list loads: its slots, and its objects.
    fn list_lines(&self) -> u64 {
        lines_of(POINTER * self.n()) + lines_of(INT_BLOCK * self.n())
    }

    fn array_lines(&self) -> u64 {
        lines_of(self.array_total())
    }

    /// How many times the list's bytes the array's are.
    fn ratio(&self) -> f64 {
        self.list_total() as f64 / self.array_total() as f64
    }

    /// The object that slot `i` of the list points to.
    fn target(&self, i: usize) -> usize {
        if self.shuffled { SHUFFLED[i] } else { i }
    }
}

impl Figure for PyList {
    fn size(&self) -> (u32, u32) {
        (400, 288)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = grouped(u128::from(self.n()));
        let (name, item) = DTYPES[self.dtype];
        svg.text(
            (200.0, 12.0),
            "lf-mid lf-small lf-muted",
            "the list: 8 pointers fill one cache line",
        );
        svg.rect((8.0, 18.0, 384.0, 24.0), 4.0, "lf-box");
        for i in 0..8 {
            let x = 8.0 + 48.0 * i as f64;
            svg.rect((x + 1.0, 20.0, 46.0, 20.0), 3.0, "lf-c1");
            svg.text(
                (x + 24.0, 34.0),
                "lf-mid lf-small lf-mono",
                &format!("xs[{i}]"),
            );
        }
        // The objects, two 32-byte blocks to a line.
        let object_x = |j: usize| 10.0 + 96.0 * (j / 2) as f64 + 46.0 * (j % 2) as f64;
        for j in 0..8 {
            if j % 2 == 0 {
                svg.rect((object_x(j) - 2.0, 66.0, 94.0, 40.0), 4.0, "lf-box");
            }
            svg.rect((object_x(j), 68.0, 44.0, 36.0), 3.0, "lf-c2");
            svg.text((object_x(j) + 22.0, 81.0), "lf-mid lf-tiny lf-muted", "int");
            svg.text(
                (object_x(j) + 22.0, 97.0),
                "lf-mid lf-small lf-bold",
                &(1000 + j).to_string(),
            );
        }
        for i in 0..8 {
            svg.arrow(
                (32.0 + 48.0 * i as f64, 42.0),
                (object_x(self.target(i)) + 22.0, 67.0),
                "lf-line lf-thin",
            );
        }
        svg.text(
            (200.0, 120.0),
            "lf-mid lf-small lf-muted",
            &if self.shuffled {
                "shuffled: the order of the list is not the order in memory".to_owned()
            } else {
                format!(
                    "int objects: {INT_OBJECT} bytes in a {INT_BLOCK}-byte block, {} to a cache line",
                    LINE / INT_BLOCK
                )
            },
        );
        let per_line = (LINE / item) as usize;
        svg.text(
            (200.0, 138.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "the array ({name}): 8 values take {} cache line",
                match per_line {
                    8 => "one whole",
                    16 => "half a",
                    _ => "a quarter of a",
                }
            ),
        );
        svg.rect((8.0, 144.0, 384.0, 24.0), 4.0, "lf-box");
        let pitch = 384.0 / per_line as f64;
        for cell in 0..per_line {
            let x = 8.0 + pitch * cell as f64;
            let ours = cell < 8;
            svg.rect(
                (x + 1.0, 146.0, pitch - 2.0, 20.0),
                3.0,
                if ours { "lf-fill-good" } else { "lf-box" },
            );
            if ours && pitch >= 40.0 {
                svg.text(
                    (x + pitch / 2.0, 160.0),
                    "lf-mid lf-small",
                    &(1000 + cell).to_string(),
                );
            }
        }
        let (slots, objects) = list_bytes(self.n());
        svg.text(
            (8.0, 187.0),
            "lf-small",
            &format!(
                "list of {n}: {} = {} of pointers + {} of objects",
                decimal(slots + objects),
                decimal(slots),
                decimal(objects)
            ),
        );
        let split = 384.0 * slots as f64 / (slots + objects) as f64;
        svg.rect((8.0, 192.0, split, 14.0), 3.0, "lf-c1");
        svg.rect((8.0 + split, 192.0, 384.0 - split, 14.0), 3.0, "lf-c2");
        svg.text(
            (8.0, 223.0),
            "lf-small",
            &format!("array of {n} {name}: {}", decimal(self.array_total())),
        );
        svg.rect(
            (8.0, 228.0, (384.0 / self.ratio()).max(2.0), 14.0),
            3.0,
            "lf-fill-good",
        );
        svg.text(
            (200.0, 263.0),
            "lf-mid lf-bold",
            &format!(
                "{} cache lines to sum, against {}",
                grouped(u128::from(self.list_lines())),
                grouped(u128::from(self.array_lines()))
            ),
        );
        svg.text(
            (200.0, 280.0),
            "lf-mid lf-small",
            &format!("the list takes {} times the memory", tidy(self.ratio(), 1)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Numbers",
                (1.0, f64::from(MOST), 1.0),
                f64::from(self.power),
                grouped(u128::from(self.n())),
            ),
            pick(
                "dtype",
                "Array dtype",
                &DTYPES.map(|(name, _)| name),
                self.dtype,
            ),
            toggle("shuffled", "Shuffle the list", self.shuffled),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("n") {
            self.power = stop(value, 1, MOST);
        }
        if let Some(dtype) = action.picked("dtype") {
            self.dtype = dtype.min(DTYPES.len() - 1);
        }
        if action.pressed() == Some("shuffled") {
            self.shuffled = !self.shuffled;
        }
    }

    fn readout(&self) -> String {
        let (slots, objects) = list_bytes(self.n());
        let order = if self.shuffled {
            " Shuffled, the pointers lead to the objects in no order, so nothing can fetch them ahead of the sum."
        } else {
            ""
        };
        format!(
            "A Python list of {} integers takes {}: {} of pointers and {} of int objects, in {} cache lines. As a NumPy {} array they take {} in {} {}: the list is {} times the size.{order}",
            grouped(u128::from(self.n())),
            decimal(slots + objects),
            decimal(slots),
            decimal(objects),
            grouped(u128::from(self.list_lines())),
            DTYPES[self.dtype].0,
            decimal(self.array_total()),
            grouped(u128::from(self.array_lines())),
            if self.array_lines() == 1 {
                "line"
            } else {
                "lines"
            },
            tidy(self.ratio(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => want.parse() == Ok(self.power),
            "dtype" => want == DTYPES[self.dtype].0,
            "shuffled" => (want == "1") == self.shuffled,
            "ratio_min" => want.parse::<f64>().is_ok_and(|w| self.ratio() >= w),
            _ => false,
        })
    }
}

// An array and a linked list, walked through a small cache.

/// Both walks read this many values.
const VALUES: usize = 64;
/// An 8-byte value: 8 to a line.
const ARRAY_LINE: usize = 8;
/// A 16-byte node (the value and the pointer to the next): 4 to a line.
const LIST_LINE: usize = 4;
/// The sizes of the cache the slider stops at, in lines.
const ROOMS: [u64; 4] = [2, 4, 8, 16];
/// About what a hit and a miss cost, in nanoseconds.
const HIT_NS: usize = 1;
const MISS_NS: usize = 100;

/// A small cache of whole lines that throws out the least recently used.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Recent {
    room: usize,
    /// The lines held, the most recently used last.
    lines: Vec<usize>,
}

impl Recent {
    fn new(room: usize) -> Self {
        Self {
            room: room.max(1),
            lines: Vec::new(),
        }
    }

    fn holds(&self, line: usize) -> bool {
        self.lines.contains(&line)
    }

    fn push(&mut self, line: usize) {
        if self.lines.len() == self.room {
            self.lines.remove(0);
        }
        self.lines.push(line);
    }

    /// A read of `line`: whether it was there. Now it is, as the most
    /// recently used.
    fn read(&mut self, line: usize) -> bool {
        let found = self.lines.iter().position(|held| *held == line);
        if let Some(at) = found {
            self.lines.remove(at);
            self.lines.push(line);
        } else {
            self.push(line);
        }
        found.is_some()
    }

    /// The prefetcher brings `line` in, unless it is there already.
    fn fetch(&mut self, line: usize) {
        if !self.holds(line) {
            self.push(line);
        }
    }
}

/// One walk's cache, and what each read of it gave.
#[derive(Clone, Debug)]
struct Walked {
    cache: Recent,
    /// How many values a line holds, and how many lines there are.
    per_line: usize,
    lines: usize,
    /// A hit or a miss, for each place in memory that has been read.
    marks: Vec<Option<bool>>,
    misses: usize,
}

impl Walked {
    fn new(room: usize, per_line: usize) -> Self {
        Self {
            cache: Recent::new(room),
            per_line,
            lines: VALUES / per_line,
            marks: vec![None; VALUES],
            misses: 0,
        }
    }

    /// Reads the value at `place`. With `prefetch`, the line after the
    /// one read is fetched too, and is there in time.
    fn read(&mut self, place: usize, prefetch: bool) -> bool {
        let line = place / self.per_line;
        let hit = self.cache.read(line);
        if prefetch && line + 1 < self.lines {
            self.cache.fetch(line + 1);
        }
        self.marks[place] = Some(hit);
        if !hit {
            self.misses += 1;
        }
        hit
    }

    /// About how long `reads` reads took.
    fn ns(&self, reads: usize) -> usize {
        self.misses * MISS_NS + (reads - self.misses) * HIT_NS
    }
}

/// Where in memory each node of the list is, in the list's order, when
/// the nodes were allocated in a shuffled order: a fixed shuffle.
pub fn shuffled_places() -> Vec<usize> {
    let mut places: Vec<usize> = (0..VALUES).collect();
    let mut state: u32 = 2024;
    for i in (1..VALUES).rev() {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        let j = (state >> 16) as usize % (i + 1);
        places.swap(i, j);
    }
    places
}

/// The same values as an array and as a linked list, each walked through
/// a small cache of its own.
#[derive(Clone, Debug)]
pub struct Chase {
    shuffled: bool,
    prefetch: bool,
    /// Which of [`ROOMS`].
    room: usize,
    /// Where each node is, in the list's order.
    places: Vec<usize>,
    /// How many values each walk has read.
    at: usize,
    array: Walked,
    list: Walked,
    playing: bool,
}

impl Chase {
    /// `order` is `shuffled` or `sorted`, `prefetch` 0 switches the
    /// prefetcher off, and `cache` is the cache's size in lines (the
    /// nearest of 2, 4, 8 and 16).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            shuffled: spec.text("order", "shuffled") != "sorted",
            prefetch: spec.text("prefetch", "1") != "0",
            room: nearest(&ROOMS, spec.whole("cache", 4)),
            places: Vec::new(),
            at: 0,
            array: Walked::new(1, ARRAY_LINE),
            list: Walked::new(1, LIST_LINE),
            playing: false,
        };
        me.reset();
        me
    }

    fn lines(&self) -> usize {
        ROOMS[self.room] as usize
    }

    fn reset(&mut self) {
        self.places = if self.shuffled {
            shuffled_places()
        } else {
            (0..VALUES).collect()
        };
        self.at = 0;
        self.array = Walked::new(self.lines(), ARRAY_LINE);
        self.list = Walked::new(self.lines(), LIST_LINE);
        self.playing = false;
    }

    fn done(&self) -> bool {
        self.at >= VALUES
    }

    fn step(&mut self) {
        if self.done() {
            return;
        }
        self.array.read(self.at, self.prefetch);
        self.list.read(self.places[self.at], self.prefetch);
        self.at += 1;
        if self.done() {
            self.playing = false;
        }
    }

    /// The middle of the cell of the list's memory at `place`.
    fn cell(place: usize) -> (f64, f64) {
        let (line, cell) = (place / LIST_LINE, place % LIST_LINE);
        (
            4.0 + 98.0 * (line % 4) as f64 + 2.0 + 23.0 * cell as f64 + 11.5,
            66.0 + 34.0 * (line / 4) as f64 + 14.0,
        )
    }

    fn setting(&self) -> String {
        format!(
            "a cache of {} lines, the prefetcher {} and the list's nodes allocated {}",
            self.lines(),
            if self.prefetch { "on" } else { "off" },
            if self.shuffled {
                "in a shuffled order"
            } else {
                "in order"
            }
        )
    }
}

/// How a place that has been read is drawn.
fn mark_class(mark: Option<bool>, last: bool) -> Option<&'static str> {
    Some(match (mark?, last) {
        (true, true) => "lf-fill-good lf-flash",
        (true, false) => "lf-fill-good",
        (false, true) => "lf-fill-bad lf-flash",
        (false, false) => "lf-fill-bad",
    })
}

impl Figure for Chase {
    fn size(&self) -> (u32, u32) {
        (400, 264)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let last = self.at.checked_sub(1);
        svg.text(
            (200.0, 12.0),
            "lf-mid lf-small lf-muted",
            "the array: 64 values of 8 bytes, 8 to a cache line",
        );
        for line in 0..VALUES / ARRAY_LINE {
            let x = 4.0 + 49.0 * line as f64;
            let held = self.array.cache.holds(line);
            svg.rect(
                (x, 18.0, 47.0, 22.0),
                3.0,
                if held { "lf-c2" } else { "lf-box" },
            );
            for cell in 0..ARRAY_LINE {
                let value = line * ARRAY_LINE + cell;
                if let Some(class) = mark_class(self.array.marks[value], last == Some(value)) {
                    svg.rect((x + 2.2 + 5.4 * cell as f64, 21.0, 4.6, 16.0), 1.0, class);
                }
            }
        }
        svg.text(
            (200.0, 58.0),
            "lf-mid lf-small lf-muted",
            "the list's nodes, 4 to a cache line, numbered in the list's order",
        );
        let mut node_at = vec![0; VALUES];
        for (node, place) in self.places.iter().enumerate() {
            node_at[*place] = node;
        }
        for line in 0..VALUES / LIST_LINE {
            let (x, y) = (
                4.0 + 98.0 * (line % 4) as f64,
                66.0 + 34.0 * (line / 4) as f64,
            );
            let held = self.list.cache.holds(line);
            svg.rect(
                (x, y, 96.0, 28.0),
                3.0,
                if held { "lf-c2" } else { "lf-box" },
            );
            for cell in 0..LIST_LINE {
                let place = line * LIST_LINE + cell;
                let node = node_at[place];
                let (cx, cy) = Self::cell(place);
                if let Some(class) = mark_class(self.list.marks[place], last == Some(node)) {
                    svg.rect((cx - 11.0, cy - 11.0, 22.0, 22.0), 3.0, class);
                }
                svg.text((cx, cy + 4.0), "lf-mid lf-small", &node.to_string());
            }
        }
        // The hop just made.
        if let Some(node) = last.filter(|node| *node > 0) {
            svg.arrow(
                Self::cell(self.places[node - 1]),
                Self::cell(self.places[node]),
                "lf-accent-line lf-thin",
            );
        }
        if self.at == 0 {
            svg.text(
                (200.0, 216.0),
                "lf-mid",
                &format!("each walk has a cache of {} lines to itself", self.lines()),
            );
            svg.text(
                (200.0, 236.0),
                "lf-mid",
                if self.prefetch {
                    "a read of a line also fetches the line after it"
                } else {
                    "the prefetcher is off: a line comes in only when read"
                },
            );
        } else {
            let class = if self.done() {
                "lf-mid lf-bold"
            } else {
                "lf-mid"
            };
            svg.text(
                (200.0, 216.0),
                class,
                &format!(
                    "array: {} in {} ≈ {} ns",
                    counted(self.array.misses, "miss", "misses"),
                    counted(self.at, "read", "reads"),
                    grouped(self.array.ns(self.at) as u128)
                ),
            );
            svg.text(
                (200.0, 236.0),
                class,
                &format!(
                    "list: {} in {} ≈ {} ns",
                    counted(self.list.misses, "miss", "misses"),
                    counted(self.at, "hop", "hops"),
                    grouped(self.list.ns(self.at) as u128)
                ),
            );
        }
        svg.text(
            (200.0, 256.0),
            "lf-mid lf-small lf-muted",
            "a tinted line is in the cache · a hit ≈ 1 ns, a miss ≈ 100 ns",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "The list's nodes were allocated",
                &["In order", "Shuffled"],
                usize::from(self.shuffled),
            ),
            toggle("prefetch", "Next-line prefetcher", self.prefetch),
            slider(
                "cache",
                "Cache",
                (0.0, (ROOMS.len() - 1) as f64, 1.0),
                self.room as f64,
                format!("{} lines", self.lines()),
            ),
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
        if let Some(order) = action.picked("order") {
            self.shuffled = order >= 1;
            self.reset();
        }
        if let Some(value) = action.set("cache") {
            self.room = stop(value, 0, ROOMS.len() as u32 - 1) as usize;
            self.reset();
        }
        match action {
            Action::Press(id) if id == "prefetch" => {
                self.prefetch = !self.prefetch;
                self.reset();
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
        if self.at == 0 {
            return format!(
                "With {}, neither walk has started: {VALUES} values each.",
                self.setting()
            );
        }
        let compare = if !self.done() {
            String::new()
        } else if self.list.misses == self.array.misses {
            " The two walks take the same time.".to_owned()
        } else {
            format!(
                " The list takes about {} times as long.",
                tidy(
                    self.list.ns(self.at) as f64 / self.array.ns(self.at) as f64,
                    1
                )
            )
        };
        format!(
            "With {}, after {} of {VALUES} values the array has {} (about {} ns) and the list {} (about {} ns).{compare}",
            self.setting(),
            self.at,
            counted(self.array.misses, "miss", "misses"),
            grouped(self.array.ns(self.at) as u128),
            counted(self.list.misses, "miss", "misses"),
            grouped(self.list.ns(self.at) as u128),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let list = self.list.misses;
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "order" => want == if self.shuffled { "shuffled" } else { "sorted" },
            "prefetch" => (want == "1") == self.prefetch,
            "cache" => want.parse() == Ok(self.lines()),
            "array_misses" => want.parse() == Ok(self.array.misses),
            "list_misses" => want.parse() == Ok(list),
            "list_max" => want.parse::<usize>().is_ok_and(|w| list <= w),
            "list_min" => want.parse::<usize>().is_ok_and(|w| list >= w),
            "same" => (want == "1") == (list == self.array.misses),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.done()).then_some(110)
    }
}

// The staircase: time per random access against the working set.

/// A level of cache in the model: its size, and about how long a read
/// that it answers takes.
#[derive(Clone, Copy, Debug)]
struct Level {
    key: &'static str,
    name: &'static str,
    bytes: u64,
    ns: f64,
    class: &'static str,
}

/// Typical sizes and times, as on the ladder of the caches lesson.
const LEVELS: [Level; 3] = [
    Level {
        key: "l1",
        name: "L1",
        bytes: 32 * KIB,
        ns: 1.0,
        class: "lf-c1",
    },
    Level {
        key: "l2",
        name: "L2",
        bytes: MIB,
        ns: 4.0,
        class: "lf-c2",
    },
    Level {
        key: "l3",
        name: "L3",
        bytes: 32 * MIB,
        ns: 20.0,
        class: "lf-c3",
    },
];
const MEMORY_NS: f64 = 100.0;
/// A typical second-level TLB, as in the virtual memory lesson.
const TLB_ENTRIES: u64 = 1536;
const PAGE: u64 = 4 * KIB;
const HUGE_PAGE: u64 = 2 * MIB;
/// What one entry covers at each level of the page table, from the last.
const COVERS: [u64; 4] = [4 * KIB, 2 * MIB, GIB, 512 * GIB];
/// A level's entries that fit in this much are read from a cache.
const TABLES_CACHED: u64 = MIB;
const TABLE_READ_NS: f64 = 4.0;

/// The shares of random accesses over `data` bytes that L1, L2, L3 and
/// main memory answer: a level holds its size's worth of the data.
pub fn shares(data: f64) -> [f64; 4] {
    let mut out = [0.0; 4];
    let mut closer = 0.0;
    for (share, level) in out.iter_mut().zip(LEVELS) {
        let within = (level.bytes as f64 / data).min(1.0);
        *share = within - closer;
        closer = within;
    }
    out[3] = 1.0 - closer;
    out
}

/// The model's time for the data itself, without translation.
pub fn data_ns(data: f64) -> f64 {
    let shares = shares(data);
    LEVELS
        .iter()
        .zip(shares)
        .map(|(level, share)| level.ns * share)
        .sum::<f64>()
        + MEMORY_NS * shares[3]
}

/// How much memory the TLB covers.
pub fn reach(huge: bool) -> u64 {
    TLB_ENTRIES * if huge { HUGE_PAGE } else { PAGE }
}

/// The share of random accesses over `data` bytes that miss the TLB.
pub fn tlb_misses(data: f64, huge: bool) -> f64 {
    (1.0 - reach(huge) as f64 / data).max(0.0)
}

/// The model's time for one walk of the page table that maps `data`
/// bytes: a read at each level, from a cache while that level's entries
/// fit in one, and from main memory when they do not.
pub fn walk_ns(data: f64, huge: bool) -> f64 {
    COVERS
        .iter()
        .skip(usize::from(huge))
        .map(|covers| {
            let entries = (data / *covers as f64).ceil() * 8.0;
            if entries <= TABLES_CACHED as f64 {
                TABLE_READ_NS
            } else {
                MEMORY_NS
            }
        })
        .sum()
}

/// What translation adds to the average access.
pub fn translation_ns(data: f64, huge: bool) -> f64 {
    tlb_misses(data, huge) * walk_ns(data, huge)
}

/// The model's time for a random access into `data` bytes.
pub fn access_ns(data: f64, huge: bool) -> f64 {
    data_ns(data) + translation_ns(data, huge)
}

/// The table has 2 to these powers of entries.
const COUNTS: (u32, u32) = (10, 28);
/// The sizes of an entry, in bytes.
const ENTRIES: [u64; 4] = [4, 8, 16, 64];
/// The plot runs from 2 to this power of bytes, to this one.
const SPAN: (f64, f64) = (12.0, 34.0);

/// The time of a random access against the size of the table it lands in.
#[derive(Clone, Debug)]
pub struct Stairs {
    /// The table has 2 to this power of entries.
    count: u32,
    /// Which of [`ENTRIES`].
    entry: usize,
    huge: bool,
}

impl Stairs {
    /// `count` is the power of two of the number of entries, `entry` an
    /// entry's bytes (the nearest of 4, 8, 16 and 64), and `huge` starts
    /// with 2 MiB pages.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            count: u32::try_from(
                spec.whole("count", 20)
                    .clamp(i64::from(COUNTS.0), i64::from(COUNTS.1)),
            )
            .unwrap_or(20),
            entry: nearest(&ENTRIES, spec.whole("entry", 8)),
            huge: spec.flag("huge"),
        }
    }

    fn entries(&self) -> u64 {
        1 << self.count
    }

    fn entry(&self) -> u64 {
        ENTRIES[self.entry]
    }

    fn data(&self) -> u64 {
        self.entry() << self.count
    }

    fn ns(&self) -> f64 {
        access_ns(self.data() as f64, self.huge)
    }

    /// The closest level that holds the whole table.
    fn within(&self) -> Option<&'static Level> {
        LEVELS.iter().find(|level| self.data() <= level.bytes)
    }

    /// Where a size of 2 to the power `exp` is, across the plot.
    fn px(exp: f64) -> f64 {
        40.0 + 16.0 * (exp - SPAN.0)
    }

    /// Where a time is, down the plot: 56 units for each factor of ten.
    fn py(ns: f64) -> f64 {
        170.0 - 56.0 * ns.max(1.0).log10()
    }

    fn percents(&self) -> String {
        let shares = shares(self.data() as f64);
        format!(
            "L1 {}% · L2 {}% · L3 {}% · main memory {}%",
            tidy(100.0 * shares[0], 1),
            tidy(100.0 * shares[1], 1),
            tidy(100.0 * shares[2], 1),
            tidy(100.0 * shares[3], 1),
        )
    }
}

impl Figure for Stairs {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let data = self.data() as f64;
        // Times, a line for each factor of ten.
        for (ns, name) in [(1.0, "1 ns"), (10.0, "10 ns"), (100.0, "100 ns")] {
            svg.line((40.0, Self::py(ns)), (392.0, Self::py(ns)), "lf-rule");
            svg.text((36.0, Self::py(ns) + 3.0), "lf-end lf-tiny lf-muted", name);
        }
        // Sizes along the bottom.
        for (exp, name) in [
            (12.0, "4 KiB"),
            (16.0, "64 KiB"),
            (20.0, "1 MiB"),
            (24.0, "16 MiB"),
            (28.0, "256 MiB"),
            (32.0, "4 GiB"),
        ] {
            svg.line((Self::px(exp), 170.0), (Self::px(exp), 174.0), "lf-rule");
            svg.text((Self::px(exp), 184.0), "lf-mid lf-tiny lf-muted", name);
        }
        svg.text(
            (392.0, 196.0),
            "lf-end lf-tiny lf-muted",
            "size of the table: each mark is 16 times the one before",
        );
        // Where each level ends.
        for level in LEVELS {
            let x = Self::px((level.bytes as f64).log2());
            svg.line((x, 30.0), (x, 170.0), "lf-rule lf-dash");
            svg.text(
                (x, 26.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{} {}", level.name, bytes(level.bytes as f64)),
            );
        }
        let reach = reach(self.huge) as f64;
        let x = Self::px(reach.log2());
        svg.line((x, 17.0), (x, 170.0), "lf-accent-line lf-thin lf-dash");
        svg.text(
            (x, 13.0),
            "lf-mid lf-tiny lf-accent",
            &format!("TLB reach {}", bytes(reach)),
        );
        // The staircase itself, a point for each quarter of a doubling.
        let mut path = String::new();
        let mut exp = SPAN.0;
        while exp <= SPAN.1 {
            let ns = access_ns(exp.exp2(), self.huge);
            path.push_str(&format!(
                "{}{:.1} {:.1}",
                if path.is_empty() { "M" } else { " L" },
                Self::px(exp),
                Self::py(ns)
            ));
            exp += 0.25;
        }
        svg.path(&path, "lf-none lf-line");
        // The table as it is now.
        let (x, y) = (Self::px(data.log2()), Self::py(self.ns()));
        svg.line((x, y), (x, 170.0), "lf-accent-line lf-thin");
        svg.circle((x, y), 4.5, "lf-fill-accent");
        // Above and to the left of a curve that only rises is free.
        let label = format!("{} ns", tidy(self.ns(), 1));
        if x < 90.0 {
            svg.text((x, y - 9.0), "lf-mid lf-small lf-bold", &label);
        } else {
            svg.text((x - 7.0, y - 7.0), "lf-end lf-small lf-bold", &label);
        }
        // Who answers.
        let mut left = 8.0;
        for (i, share) in shares(data).into_iter().enumerate() {
            let width = 384.0 * share;
            let (name, class) = LEVELS
                .get(i)
                .map_or(("main memory", "lf-c4"), |level| (level.name, level.class));
            if width >= 0.5 {
                svg.rect((left, 204.0, width, 16.0), 3.0, class);
            }
            if width >= 70.0 {
                svg.text((left + width / 2.0, 216.0), "lf-mid lf-small", name);
            }
            left += width;
        }
        svg.text(
            (200.0, 234.0),
            "lf-mid lf-small",
            &format!("answered by: {}", self.percents()),
        );
        svg.text(
            (200.0, 254.0),
            "lf-mid",
            &format!(
                "{} entries × {} B = {}",
                grouped(u128::from(self.entries())),
                self.entry(),
                bytes(data)
            ),
        );
        svg.text(
            (200.0, 274.0),
            "lf-mid lf-big",
            &format!("≈ {} ns for a random access", tidy(self.ns(), 1)),
        );
        svg.text(
            (200.0, 290.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "caches and memory {} ns + translation {} ns",
                tidy(data_ns(data), 1),
                tidy(translation_ns(data, self.huge), 1)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "count",
                "Entries",
                (f64::from(COUNTS.0), f64::from(COUNTS.1), 1.0),
                f64::from(self.count),
                grouped(u128::from(self.entries())),
            ),
            pick(
                "entry",
                "Bytes in an entry",
                &["4", "8", "16", "64"],
                self.entry,
            ),
            toggle("huge", "Pages of 2 MiB, not 4 KiB", self.huge),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("count") {
            self.count = stop(value, COUNTS.0, COUNTS.1);
        }
        if let Some(entry) = action.picked("entry") {
            self.entry = entry.min(ENTRIES.len() - 1);
        }
        if action.pressed() == Some("huge") {
            self.huge = !self.huge;
        }
    }

    fn readout(&self) -> String {
        let data = self.data() as f64;
        let fits = self.within().map_or_else(
            || "larger than every cache".to_owned(),
            |level| format!("small enough to fit in {}", level.name),
        );
        let misses = tlb_misses(data, self.huge);
        let translation = if misses == 0.0 {
            format!(
                "The TLB's reach of {} covers it all, so translation adds nothing.",
                bytes(reach(self.huge) as f64)
            )
        } else {
            format!(
                "{}% of accesses miss the TLB's reach of {} and walk the page table, about {} ns a walk, which adds {} ns.",
                tidy(100.0 * misses, 1),
                bytes(reach(self.huge) as f64),
                tidy(walk_ns(data, self.huge), 0),
                tidy(translation_ns(data, self.huge), 1)
            )
        };
        format!(
            "A table of {} entries of {} is {}, {fits}. In this model a random access takes about {} ns. The data costs {} ns, answered by {}. {translation}",
            grouped(u128::from(self.entries())),
            counted(self.entry() as usize, "byte", "bytes"),
            bytes(data),
            tidy(self.ns(), 1),
            tidy(data_ns(data), 1),
            self.percents(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let ns = self.ns();
        all_wanted(goal, |key, want| match key {
            "bytes" => want.parse() == Ok(self.data()),
            "count" => want.parse() == Ok(self.count),
            "entry" => want.parse() == Ok(self.entry()),
            "huge" => (want == "1") == self.huge,
            "within" => want == self.within().map_or("memory", |level| level.key),
            "ns_max" => want.parse::<f64>().is_ok_and(|w| ns <= w),
            "ns_min" => want.parse::<f64>().is_ok_and(|w| ns >= w),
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

    /// What a figure says, with plain spaces in its numbers.
    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    /// What a figure draws, with plain spaces in its numbers.
    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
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

    /// The misses of a whole walk that reads `places` in turn, `per_line`
    /// to a line, through a cache of `room` lines.
    fn walk_misses(places: &[usize], per_line: usize, room: usize, prefetch: bool) -> usize {
        let mut walk = Walked::new(room, per_line);
        for place in places {
            walk.read(*place, prefetch);
        }
        walk.misses
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.layout.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    #[test]
    fn a_scan_loads_the_lines_the_formula_says() {
        // By hand: values 64 bytes apart are one to a line; 16 bytes
        // apart, four to a line; 128 apart, every other line is skipped.
        assert_eq!(lines_loaded(1000, 64, 4), 1000);
        assert_eq!(lines_loaded(1000, 16, 4), 250);
        assert_eq!(lines_loaded(1000, 128, 8), 1000);
        assert_eq!(lines_loaded(16, 4, 4), 1);
        assert_eq!(lines_loaded(17, 4, 4), 2);
        // 24 bytes apart: elements 0, 1 and 2 start in line 0 (at 0, 24
        // and 48), and 3 elements take 72 bytes, so 8 elements fill 3
        // lines exactly.
        assert_eq!(lines_loaded(3, 24, 4), 1);
        assert_eq!(lines_loaded(8, 24, 4), 3);
        // What the figure shows is the scan; by hand it is every line of
        // the array while the values are closer than a line, and one line
        // for each value when they are not.
        for stride in STRUCTS.into_iter().chain(FIELDS) {
            for field in FIELDS.into_iter().filter(|f| *f <= stride) {
                let scan = Scan::of(stride, field);
                let apart = stride.min(LINE) as f64;
                assert_eq!(scan.per_thousand(), 1000.0 * apart / 64.0, "{stride}");
                assert_eq!(scan.per_line(), 64.0 / apart, "{stride}");
                assert_eq!(scan.used(), field as f64 / apart, "{stride} {field}");
            }
        }
        assert_eq!(Scan::of(24, 4).per_thousand(), 375.0);
        assert_eq!(tidy(Scan::of(24, 4).per_line(), 2), "2.67");
        assert_eq!(Scan::of(4, 4).per_thousand(), 62.5);
        assert_eq!(INT_BLOCK, 32);
    }

    #[test]
    fn the_layout_figure_counts_and_draws() {
        let mut f = Fields::new(&fig("data-aos"));
        assert!(f.reached("struct=64&field=4&soa=0&per_line=1&lines=1000&used=6.25"));
        assert!(told(&f).contains("1 000 lines for every 1 000 elements"));
        assert!(told(&f).contains("6.25%"));
        assert!(told(&f).contains("1 useful value in every line"));
        let drawn = picture(&f);
        for line in 0..4 {
            assert!(drawn.contains(&format!("line {line}")));
        }
        assert!(drawn.contains("element 3") && !drawn.contains("never loaded"));
        // A struct of two lines: every other line is skipped.
        f.act(&set("struct", 6.0));
        assert!(f.reached("struct=128&per_line=1&lines=1000"));
        assert_eq!(picture(&f).matches("never loaded").count(), 2);
        assert!(picture(&f).contains("element 1"));
        // 24 bytes: 2.67 to a line.
        f.act(&set("struct", 1.0));
        assert!(f.reached("struct=24&lines=375"));
        assert!(picture(&f).contains("2.67 useful values"));
        // The field alone.
        f.act(&press("soa"));
        assert!(f.reached("soa=1&per_line=16&lines=62.5&used=100"));
        assert!(told(&f).contains("62.5 lines") && told(&f).contains("other 20 bytes"));
        assert!(picture(&f).contains("the field's own array"));
        f.act(&choose("field", 0));
        assert!(f.reached("field=1&per_line=64&lines=15.625"));
        assert_eq!(picture(&f).matches("lf-fill-good").count(), 4 * 64 + 1);
        // Parameters are taken to the nearest stop.
        let f = Fields::new(
            &fig("data-aos")
                .set("struct", 50)
                .set("field", 3)
                .set("soa", 1),
        );
        assert!(f.reached("struct=48&field=4&soa=1") || f.reached("struct=48&field=2&soa=1"));
    }

    #[test]
    fn the_goal_of_sixteen_values_is_reached_by_two_moves() {
        let lesson = layout();
        let (mut f, goal) = goal(&lesson, "sixteen");
        assert!(!f.reached(&goal));
        // No size of struct gets there.
        for size in 0..STRUCTS.len() {
            f.act(&set("struct", size as f64));
            assert!(!f.reached(&goal), "{size}");
        }
        f.act(&press("soa"));
        assert!(!f.reached(&goal), "8 bytes apart is 8 to a line");
        f.act(&choose("field", 2));
        assert!(f.reached(&goal));
    }

    #[test]
    fn a_list_costs_what_the_text_says() {
        let million = 1_000_000;
        let (slots, objects) = list_bytes(million);
        assert_eq!((slots, objects), (8_000_056, 32_000_000));
        // What `sys.getsizeof(list(range(1000, 2000)))` printed.
        assert_eq!(list_bytes(1000).0, 8056);
        assert_eq!(lines_of(POINTER * million), 125_000);
        assert_eq!(lines_of(INT_BLOCK * million), 500_000);
        assert_eq!(lines_of(1), 1);
        assert_eq!(lines_of(65), 2);
        assert_eq!(decimal(456), "456 B");
        assert_eq!(decimal(40_000_056), "40 MB");
        assert_eq!(decimal(3_200_000_000), "3.2 GB");

        let mut f = PyList::new(&fig("data-pylist").set("n", 6));
        assert!(f.reached("n=6&dtype=int64&shuffled=0&ratio_min=5"));
        assert!(!f.reached("ratio_min=5.1"));
        let said = told(&f);
        assert!(said.contains("1 000 000 integers takes 40 MB"), "{said}");
        assert!(said.contains("8 MB of pointers and 32 MB of int objects"));
        assert!(said.contains("625 000 cache lines") && said.contains("125 000 lines"));
        let drawn = picture(&f);
        assert!(drawn.contains("xs[7]") && drawn.contains("1007"));
        assert!(drawn.contains("625 000 cache lines to sum, against 125 000"));
        f.act(&choose("dtype", 2));
        assert!(f.reached("dtype=int16&ratio_min=20"));
        assert!(picture(&f).contains("a quarter of a cache line"));
        assert!(told(&f).contains("2 MB in 31 250 lines"));
        // Shuffling moves the arrows and nothing else.
        let before = told(&f);
        f.act(&press("shuffled"));
        assert!(f.reached("shuffled=1"));
        assert!(told(&f).starts_with(&before) && told(&f).contains("in no order"));
        let mut targets: Vec<usize> = (0..8).map(|i| f.target(i)).collect();
        assert!(targets.iter().enumerate().all(|(i, t)| i != *t));
        targets.sort_unstable();
        assert_eq!(targets, (0..8).collect::<Vec<_>>());
        f.act(&set("n", 1.0));
        assert!(told(&f).contains("10 integers takes 456 B"));
        f.act(&set("n", 99.0));
        assert!(f.reached("n=8"));
    }

    #[test]
    fn the_small_cache_keeps_the_most_recent_lines() {
        let mut cache = Recent::new(2);
        assert!(!cache.read(5));
        assert!(!cache.read(6));
        assert!(cache.read(5), "still there");
        assert!(!cache.read(7), "a third line");
        assert!(!cache.holds(6), "the least recently used went");
        assert!(cache.holds(5) && cache.holds(7));
        // A prefetched line takes a place, and is not counted as a read.
        cache.fetch(8);
        assert!(cache.holds(8) && !cache.holds(5));
        cache.fetch(8);
        assert_eq!(cache.lines, [7, 8]);
        assert!(cache.read(8));
    }

    #[test]
    fn the_shuffle_is_a_fixed_scatter() {
        let places = shuffled_places();
        assert_eq!(places, shuffled_places());
        let mut sorted = places.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..VALUES).collect::<Vec<_>>());
        // Few hops stay in the line they were in.
        let same_line = places
            .windows(2)
            .filter(|pair| pair[0] / LIST_LINE == pair[1] / LIST_LINE)
            .count();
        assert!(same_line <= 8, "{same_line}");
    }

    /// By hand. In order, with no prefetcher, each line misses once:
    /// 8 for the array and 16 for the list, whatever the cache. With the
    /// prefetcher only the first read misses, because every line after
    /// it was fetched when the line before was read.
    #[test]
    fn an_ordered_walk_misses_once_a_line_or_once_in_all() {
        let order: Vec<usize> = (0..VALUES).collect();
        for room in ROOMS.map(|room| room as usize) {
            assert_eq!(walk_misses(&order, ARRAY_LINE, room, false), 8);
            assert_eq!(walk_misses(&order, LIST_LINE, room, false), 16);
            assert_eq!(walk_misses(&order, ARRAY_LINE, room, true), 1);
            assert_eq!(walk_misses(&order, LIST_LINE, room, true), 1);
        }
    }

    #[test]
    fn a_shuffled_walk_misses_until_the_list_fits() {
        let places = shuffled_places();
        let misses = |room, prefetch| walk_misses(&places, LIST_LINE, room, prefetch);
        // The numbers the lesson quotes.
        assert_eq!(misses(4, true), 48);
        assert_eq!(misses(8, true), 36);
        assert_eq!(misses(16, true), 10);
        assert_eq!(misses(16, false), 16, "each line once");
        for prefetch in [false, true] {
            // A bigger cache never hurts here, and less than the whole
            // list is never enough for 16.
            assert!(misses(2, prefetch) >= misses(4, prefetch));
            assert!(misses(4, prefetch) >= misses(8, prefetch));
            assert!(misses(8, prefetch) > 16);
            assert!(misses(16, prefetch) <= 16);
        }
    }

    #[test]
    fn the_chase_figure_runs_both_walks() {
        let mut f = Chase::new(&fig("data-chase"));
        assert!(f.reached("done=0&order=shuffled&prefetch=1&cache=4"));
        assert!(told(&f).contains("neither walk has started"));
        assert!(f.ticking().is_none());
        f.act(&press("play"));
        assert_eq!(f.ticking(), Some(110));
        f.act(&Action::Tick);
        f.act(&Action::Tick);
        assert!(told(&f).contains("after 2 of 64 values"));
        assert!(picture(&f).contains("lf-accent-line"), "the hop is drawn");
        f.act(&press("play"));
        assert!(f.ticking().is_none(), "paused");
        play(&mut f);
        assert!(f.reached("done=1&array_misses=1&list_misses=48&same=0"));
        // 1 miss and 63 hits; 48 misses and 16 hits.
        let said = told(&f);
        assert!(said.contains("1 miss (about 163 ns)"), "{said}");
        assert!(said.contains("48 misses (about 4 816 ns)"), "{said}");
        assert!(said.contains("about 29.5 times as long"), "{said}");
        let drawn = picture(&f);
        assert!(drawn.contains("array: 1 miss in 64 reads ≈ 163 ns"));
        assert!(drawn.contains("list: 48 misses in 64 hops ≈ 4 816 ns"));
        // Every node is numbered, and every one was read.
        assert_eq!(drawn.matches("lf-fill-bad").count(), 1 + 48);
        // Start again.
        f.act(&press("play"));
        assert!(f.reached("done=0") && f.ticking().is_none());
        // A change of setting starts again too.
        play(&mut f);
        f.act(&press("prefetch"));
        assert!(f.reached("done=0&prefetch=0"));
        play(&mut f);
        assert!(f.reached("done=1&array_misses=8"));
        // The figure and the model agree in every setting.
        for shuffled in [false, true] {
            for prefetch in [false, true] {
                for (stop, room) in ROOMS.into_iter().enumerate() {
                    let mut f = Chase::new(
                        &fig("data-chase")
                            .set("order", if shuffled { "shuffled" } else { "sorted" })
                            .set("prefetch", u8::from(prefetch))
                            .set("cache", room),
                    );
                    assert!(f.reached(&format!("cache={room}")));
                    assert_eq!(f.room, stop);
                    play(&mut f);
                    let order: Vec<usize> = (0..VALUES).collect();
                    let places = if shuffled {
                        shuffled_places()
                    } else {
                        order.clone()
                    };
                    let room = room as usize;
                    assert_eq!(
                        f.array.misses,
                        walk_misses(&order, ARRAY_LINE, room, prefetch)
                    );
                    assert_eq!(
                        f.list.misses,
                        walk_misses(&places, LIST_LINE, room, prefetch)
                    );
                    // The walks tie only when the list is in order and
                    // the prefetcher hides its extra lines.
                    assert_eq!(f.reached("same=1"), !shuffled && prefetch);
                }
            }
        }
    }

    #[test]
    fn the_goals_of_the_chase_are_reached() {
        let lesson = layout();
        let (mut f, wanted) = goal(&lesson, "inorder");
        play(f.as_mut());
        assert!(!f.reached(&wanted), "shuffled, the list is far behind");
        f.act(&choose("order", 0));
        assert!(!f.reached(&wanted), "not played yet");
        play(f.as_mut());
        assert!(f.reached(&wanted));
        assert!(f.reached("array_misses=1&list_misses=1"));
        // Without the prefetcher the list has twice the array's misses.
        f.act(&press("prefetch"));
        play(f.as_mut());
        assert!(f.reached("done=1&array_misses=8&list_misses=16"));
        assert!(!f.reached(&wanted));

        let (mut f, wanted) = goal(&lesson, "fits");
        play(f.as_mut());
        assert!(!f.reached(&wanted));
        // Switching the prefetcher off is not enough.
        f.act(&press("prefetch"));
        play(f.as_mut());
        assert!(!f.reached(&wanted));
        f.act(&press("prefetch"));
        f.act(&set("cache", 2.0));
        play(f.as_mut());
        assert!(f.reached("done=1&list_misses=36") && !f.reached(&wanted));
        f.act(&set("cache", 3.0));
        play(f.as_mut());
        assert!(f.reached(&wanted) && f.reached("list_misses=10"));
        // Allocating in order is not what was asked.
        f.act(&choose("order", 0));
        play(f.as_mut());
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn the_staircase_model_adds_up() {
        // Everything in L1 costs L1's time.
        assert_eq!(shares(4096.0), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(access_ns(4096.0, false), 1.0);
        assert_eq!(access_ns((32 * KIB) as f64, false), 1.0);
        // 1 MiB: 1/32 in L1, the rest in L2, and the TLB reaches it.
        let at_l2 = access_ns(MIB as f64, false);
        assert!((at_l2 - (1.0 / 32.0 + 4.0 * 31.0 / 32.0)).abs() < 1e-12);
        assert_eq!(tidy(at_l2, 1), "3.9");
        // 2 MiB: half the probes fall to L3.
        let past_l2 = access_ns(2.0 * MIB as f64, false);
        assert!((past_l2 - (1.0 / 64.0 + 4.0 * 31.0 / 64.0 + 10.0)).abs() < 1e-12);
        assert_eq!(tidy(past_l2, 0), "12");
        // The reach, as in the virtual memory lesson.
        assert_eq!(reach(false), 6 * MIB);
        assert_eq!(reach(true), 3 * GIB);
        assert_eq!(tlb_misses((6 * MIB) as f64, false), 0.0);
        assert_eq!(tlb_misses((32 * MIB) as f64, false), 0.8125);
        // A walk reads four levels, or three with 2 MiB pages; the last
        // level's entries for 16 GiB of 4 KiB pages are 32 MiB.
        assert_eq!(walk_ns((32 * MIB) as f64, false), 16.0);
        assert_eq!(walk_ns((32 * MIB) as f64, true), 12.0);
        assert_eq!(walk_ns((512 * MIB) as f64, false), 16.0);
        assert_eq!(walk_ns((16 * GIB) as f64, false), 112.0);
        assert_eq!(walk_ns((16 * GIB) as f64, true), 12.0);
        // The shares are shares, the stairs only go up, and bigger pages
        // never cost time.
        let mut before = 0.0;
        let mut exp = SPAN.0;
        while exp <= SPAN.1 {
            let data = exp.exp2();
            let parts = shares(data);
            assert!((parts.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            assert!(parts.iter().all(|share| (0.0..=1.0).contains(share)));
            let ns = access_ns(data, false);
            assert!(ns >= before, "{exp}");
            assert!(access_ns(data, true) <= ns, "{exp}");
            assert!((40.0..=392.0).contains(&Stairs::px(exp)));
            assert!((30.0..=170.0).contains(&Stairs::py(ns)), "{exp} {ns}");
            before = ns;
            exp += 0.25;
        }
    }

    #[test]
    fn the_staircase_figure_reads_its_point() {
        let mut f = Stairs::new(&fig("data-stairs").set("count", 20).set("entry", 8));
        assert!(f.reached("bytes=8388608&count=20&entry=8&huge=0&within=l3"));
        let said = told(&f);
        assert!(
            said.contains("1 048 576 entries of 8 bytes is 8 MiB"),
            "{said}"
        );
        assert!(said.contains("small enough to fit in L3"), "{said}");
        assert!(said.contains("25% of accesses miss the TLB's reach of 6 MiB"));
        let drawn = picture(&f);
        for text in [
            "L1 32 KiB",
            "L2 1 MiB",
            "L3 32 MiB",
            "TLB reach 6 MiB",
            "1 048 576 entries × 8 B = 8 MiB",
            "100 ns",
            "4 GiB",
        ] {
            assert!(drawn.contains(text), "{text}");
        }
        assert!(drawn.contains("<path d=\"M40.0 170.0 L"));
        // The ends of the sliders.
        f.act(&set("count", 0.0));
        f.act(&choose("entry", 0));
        assert!(f.reached("bytes=4096&within=l1&ns_max=1"));
        assert!(told(&f).contains("translation adds nothing"));
        f.act(&set("count", 99.0));
        f.act(&choose("entry", 3));
        assert!(f.reached("bytes=17179869184&within=memory&ns_min=211&ns_max=212"));
        assert!(told(&f).contains("larger than every cache"));
        f.act(&press("huge"));
        assert!(f.reached("huge=1&ns_min=109&ns_max=110"));
        assert!(picture(&f).contains("TLB reach 3 GiB"));
    }

    #[test]
    fn the_goals_of_the_staircase_are_reached() {
        let lesson = layout();
        let (mut f, wanted) = goal(&lesson, "l2");
        assert!(!f.reached(&wanted));
        f.act(&set("count", 17.0));
        assert!(f.reached(&wanted) && f.reached("within=l2&entry=8"));
        assert!(told(f.as_ref()).contains("about 3.9 ns"));
        // One doubling more no longer fits.
        f.act(&set("count", 18.0));
        assert!(f.reached("within=l3") && !f.reached(&wanted));
        // Entries of 4 bytes get there with twice as many.
        f.act(&choose("entry", 0));
        assert!(f.reached(&wanted));

        let (mut f, wanted) = goal(&lesson, "both");
        assert!(f.reached("bytes=67108864&within=memory"));
        assert!(
            told(f.as_ref()).contains("about 74.2 ns"),
            "{}",
            told(f.as_ref())
        );
        // Bigger pages alone: about 60 ns.
        f.act(&press("huge"));
        assert!(f.reached("ns_min=59&ns_max=60") && !f.reached(&wanted));
        f.act(&press("huge"));
        // Smaller entries alone: about 32.5 ns, or 29 with 4 bytes.
        f.act(&choose("entry", 1));
        assert!(f.reached("within=l3&ns_min=32.4&ns_max=32.6") && !f.reached(&wanted));
        assert!(told(f.as_ref()).contains("81.2% of accesses miss the TLB"));
        f.act(&choose("entry", 0));
        assert!(f.reached("ns_min=28.9&ns_max=29.1") && !f.reached(&wanted));
        // Both.
        f.act(&choose("entry", 1));
        f.act(&press("huge"));
        assert!(f.reached(&wanted) && f.reached("ns_min=19.4&ns_max=19.5"));
        // Fewer entries is not what was asked.
        f.act(&press("huge"));
        f.act(&set("count", 10.0));
        assert!(!f.reached(&wanted));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = layout();
        assert_eq!(lesson.id, "performance.layout");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let mut figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        figures.dedup();
        assert_eq!(
            figures,
            ["data-aos", "data-pylist", "data-chase", "data-stairs"]
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (5, 4));
        // Never more than two text steps in a row, and it ends on text.
        let mut texts = 0;
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        // Every figure and every key carries the lesson's prefix or id.
        for q in lesson.questions() {
            assert!(q.id.starts_with("performance.layout."));
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("data-"));
            }
        }

        // 1 000 000 readings of 24 bytes, one f32 read of each.
        assert_eq!(
            asked(&lesson, "lines24"),
            lines_loaded(1_000_000, 24, 4) as f64
        );
        assert_eq!(lines_loaded(1_000_000, 4, 4), 62_500);
        assert_eq!(lines_loaded(1_000_000, 64, 4), 1_000_000);
        assert_eq!(375_000 / 62_500, 6);
        // A million pointers and a million 32-byte blocks, in MB.
        let (slots, objects) = list_bytes(1_000_000);
        assert_eq!(
            asked(&lesson, "listmem"),
            ((slots - LIST_HEADER + objects) / 1_000_000) as f64
        );
        // A million misses of 100 ns, in milliseconds; and the array's
        // 125 000 lines at the same price.
        let ns = 1_000_000 * MISS_NS;
        assert_eq!(asked(&lesson, "walk"), (ns / 1_000_000) as f64);
        assert_eq!(lines_of(8 * 1_000_000), 125_000);
        assert_eq!(125_000.0 * MISS_NS as f64 / 1e6, 12.5);
        // 100 million nodes, 24 bytes against 16, in MB.
        assert_eq!(
            asked(&lesson, "indices"),
            ((24 - 16) * 100_000_000 / 1_000_000) as f64
        );
        assert_eq!((24 * 100, 16 * 100), (2400, 1600));
        assert!(u64::from(u32::MAX) > 4_290_000_000);

        // The loops that reach each element through data.
        let Answer::Multi { options, correct } = &question(&lesson, "foresee").answer else {
            panic!("foresee is a multi");
        };
        let ticked: Vec<&str> = correct.iter().map(|i| options[*i].as_str()).collect();
        assert_eq!(ticked.len(), 4);
        for word in ["Box", "LinkedList", "object", "gather"] {
            assert!(ticked.iter().any(|option| option.contains(word)), "{word}");
        }
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = layout();
        let mut all = vec![lesson.summary.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Figure { caption, .. } => all.push(caption.clone()),
                Step::Question(q) => {
                    all.push(q.prompt.clone());
                    all.push(q.explain.clone());
                    all.push(q.hint.clone());
                }
            }
        }
        for text in &all {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining mark in: {text}"
            );
            // A code fence that is opened is closed.
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
        }
        // The figures' own words follow them too.
        for spec in [
            fig("data-aos"),
            fig("data-pylist"),
            fig("data-chase"),
            fig("data-stairs"),
        ] {
            let f = figure(&spec).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{}", spec.id);
            assert!(f.controls().len() <= 4, "{}", spec.id);
            let said = told(f.as_ref());
            assert!(said.ends_with('.') && !said.contains('—'), "{said}");
        }
        assert!(figure(&fig("data-nothing")).is_none());
    }
}
