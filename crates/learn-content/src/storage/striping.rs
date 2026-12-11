//! Lesson 5: striping and I/O patterns.
//!
//! Its figures: a file in stripes over objects, with a read window the
//! learner moves, and the objects and object offsets the window touches;
//! sixteen processes writing one shared file (in segments or strided) or a
//! file each, under Lustre's extent-lock rules, with the lock requests and
//! callbacks counted; and a file read by many clients over 32 OSTs, some of
//! them busy with other jobs.
//!
//! The stripe arithmetic is `lov_stripe_number` and `lov_stripe_offset` in
//! `lustre/lov/lov_offset.c` at tag 2.17.0 of `fs/lustre-release` (its
//! GitHub mirror), which take the absolute file offset modulo the stripe
//! width. The lock rules are from the same tag: `osc_index2policy` in
//! `lustre/osc/osc_page.c` (a client asks for whole pages) and
//! `ldlm_extent_policy` with its granted, waiting and fixup passes in
//! `lustre/ldlm/ldlm_extent.c` (how far the server grows a lock). The
//! manual is the Lustre Operations Manual (doc.lustre.org, read on 10
//! December 2026), LUMI's page is docs.lumi-supercomputer.eu, BeeGFS's the
//! 8.4 documentation and IOR's ior.readthedocs.io, all read on 10 December
//! 2026. No parallel filesystem exists on this server or on the learner's
//! laptops: nothing of Lustre was run. The `fio` and MPI-IO outputs were
//! run on `laptopthree` (Ubuntu 26.04.1, kernel 7.0.0-48, fio 3.41, Open
//! MPI 5.0.10) on its ext4 root on NVMe, on 10 December 2026; they show a
//! local filesystem and the MPI-IO API's behaviour, not a parallel
//! filesystem's performance. Every rate inside a figure is the model's
//! choice.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![striping()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "stripe-map" => Box::new(Map::new(spec)),
        "stripe-shared" => Box::new(Shared::new(spec)),
        "stripe-count" => Box::new(Count::new(spec)),
        _ => return None,
    })
}

const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;

// The numbers of the text and the questions.

/// Where byte `o` of a file in stripes of `s` bytes over `c` objects lies:
/// its stripe, its object (the index in the layout) and its offset in that
/// object. `lov_stripe_number` and `lov_stripe_offset` at 2.17.0.
fn place(o: u64, s: u64, c: u64) -> (u64, u64, u64) {
    let stripe = o / s;
    (stripe, stripe % c, (stripe / c) * s + o % s)
}

/// The fewest bytes a read needs to touch all `c` objects (c ≥ 2): it
/// starts on the last byte of one stripe and ends on the first of the
/// stripe `c − 1` further on.
fn fewest_for_all(s: u64, c: u64) -> u64 {
    (c - 2) * s + 2
}

/// OST objects of a file of `size` bytes under LUMI-P's default
/// progressive layout: 1 stripe to 256 MB, 4 to 16 GB, 8 beyond.
fn lumi_p_objects(size: u64) -> u64 {
    let mut n = 1;
    if size > 256 * MIB {
        n += 4;
    }
    if size > 16 * 1024 * MIB {
        n += 8;
    }
    n
}

/// Reads a second at `depth` in flight, each taking `latency_us`: Little's
/// law.
fn little(depth: f64, latency_us: f64) -> f64 {
    depth / (latency_us / 1e6)
}

#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn striping() -> Lesson {
    let (s1, o1, off1) = place(10 * MIB + 5, MIB, 4);
    let (s2, o2, off2) = place(100 * MIB + 7, 4 * MIB, 8);
    let all4 = fewest_for_all(MIB, 4);
    let pfl20 = lumi_p_objects(20_000_000_000);
    let qd32 = little(32.0, 97.56);
    let base = Shared::of(Pattern::Strided, 2, 1, false);
    let seg = Shared::of(Pattern::Segments, 2, 1, false);
    let seg1 = Shared::of(Pattern::Segments, 2, 1, true);
    let str1 = Shared::of(Pattern::Strided, 2, 1, true);
    Lesson::new("storage", "striping", "Striping and I/O patterns", 45)
        .summary("Compute which object and object offset a byte of a striped file lands on, choose a stripe count and size for a file and a job, predict the lock traffic of a shared file written in segments, strided or misaligned, say what collective MPI-IO does about it, and read fio's numbers for sequential, random, deep-queue, small, unaligned and shared writes on a real drive.")
        .text(&format!(
            r#"
Lesson 4 ended with a file's **layout**: a list of objects on OSTs, read from the MDT once. This lesson is what the client does with it, and what a program's way of reading and writing costs once the file is spread.

A plain Lustre layout is RAID 0 over objects, lesson 3's striping with no parity. With a **stripe size** S and a **stripe count** C, byte o of the file is in

- stripe o div S (div drops the remainder),
- object (o div S) mod C, the object's index in the layout,
- at offset ((o div S) div C) × S + o mod S inside that object.

The first C stripes go one to each object; then the next C, each landing right after the previous stripe of its object. So an object holds every C-th stripe of the file, packed end to end. This is what Lustre computes: `lov_stripe_number()` in `lustre/lov/lov_offset.c` (tag 2.17.0) takes the offset modulo the stripe width S × C and divides by S, and `lov_stripe_offset()` gives the object offset the same way. The offset is the file's **absolute** offset, also inside a composite layout: the component's start is not subtracted.

The object's index is not yet the OST's: `lfs getstripe` lists the objects in order with the OST (`obdidx`) of each, and the MDS picks the starting OST unless `lfs setstripe -i` names one. As a Python function, run on this server (Python 3.14.4):

```python
def place(o, S, C):
    stripe = o // S
    return stripe, stripe % C, (stripe // C) * S + o % S

MiB = 1 << 20
print(place(10 * MiB + 5, 1 * MiB, 4))
```

```
({s1}, {o1}, {off1})
```

Byte 10 MiB + 5, with 1 MiB stripes over 4 objects: stripe {s1}, object {o1}, object offset 2 MiB + 5 = {}. Stripes 2, 6 and 10 are object 2's first three.
"#,
            prose(off1)
        ))
        .number(
            "objoff",
            "A file has Lustre's built-in default stripe size of 4 MiB (the 2.17 source's, lesson 4) and stripe count 8. At which offset inside its object is byte 100 MiB + 7 of the file? Give it in bytes.",
            u64_f(off2),
            "bytes",
            &format!(
                "{}. 100 MiB + 7 is in stripe {s2} (100 / 4 = 25, the 7 bytes left over). Stripe 25 goes to object 25 mod 8 = {o2}, and it is that object's stripe 25 div 8 = 3 (stripes 1, 9, 17 came before it), so it starts at 3 × 4 MiB = 12 MiB in the object: 12 582 912 + 7.\n\nThe tempting 4 194 311 (4 MiB + 7) takes the stripe within the stripe width, 25 mod 8 = 1, as the object's stripe number: that is the object, not the place in it. And 100 MiB + 7 divided by 8 objects assumes bytes are dealt out one at a time; they go a stripe at a time.",
                prose(off2)
            ),
        )
        .with(fig("stripe-map").set("size", 3).set("count", 8))
        .hint("Stripe number first, then the object, then how many of that object's stripes come before it.")
        .text(
            r#"
**What a read touches.** A read of the bytes [a, b) touches every stripe from a div S to (b − 1) div S, and so every object those stripes map to, at most C of them. In each object its bytes are one contiguous range, because the stripes of one object follow each other in it: `lov_stripe_intersects()` in the same file computes that one range per object. The client sends each object's part to its own OST, all at once.

So a read's parallelism is the number of objects it touches. Stripe count 1, the default, puts a whole file on one OST: however many clients read it, one server and its disks serve every byte. A 4 MiB read on 1 MiB stripes over 4 objects is four requests to four servers; the same read on 4 MiB stripes, aligned, is one. Fewer servers per request is cheaper for small and random reads; more is faster for a big file read whole.
"#,
        )
        .figure(
            fig("stripe-map"),
            "A file in stripes, coloured and numbered by object. Set the stripe size and count, and move a read window by its offset and length, both in steps of 64 KiB (`lfs setstripe` takes stripe sizes in multiples of 64 KiB). The bar shows the stripes around the window; each row below gives the range of one object the read touches, in object offsets, from the rule above.",
        )
        .goal(
            "onetarget",
            "Keep 4 objects and make a 4 MiB read that touches only one of them.",
            fig("stripe-map"),
            "len=4194304&objects=1&count=4",
            "The stripe must hold the whole read: a stripe size of 4 MiB with the read starting on a stripe boundary (an offset that is a multiple of 4 MiB), or 16 MiB stripes with the read starting at most 12 MiB into a stripe. With 1 MiB stripes no offset works: 4 MiB spans at least 4 stripes, and 4 consecutive stripes are on 4 different objects.\n\nThis is the manual's advice (section 19.2.1): \"If the file is written in a consistent and aligned way, make the stripe size a multiple of the write() size.\" One request to one server instead of four, and, as the next figures show, one lock instead of four.",
        )
        .hint("Which stripe sizes can hold 4 MiB at all, and where must the read then start?")
        .number(
            "allfour",
            "Stripes of 1 MiB over 4 objects. What is the fewest bytes a read can be and still touch all 4 objects?",
            u64_f(all4),
            "bytes",
            &format!(
                "{}: 2 MiB + 2 bytes. Start on the last byte of a stripe (one object), take the next two stripes whole (two more objects), and end on the first byte of the stripe after them (the fourth): 1 + 2 × 1 048 576 + 1. In general (C − 2) × S + 2.\n\nThe tempting 4 MiB assumes the read starts on a stripe boundary; the tempting 3 MiB + 1 counts a full first stripe. A small misaligned read can touch more servers than a large aligned one, which is the theme of the rest of this lesson. On the figure's 64 KiB steps, the best you can do is 2 MiB + 128 KiB.",
                prose(all4)
            ),
        )
        .with(fig("stripe-map").set("off", 15).set("len", 34))
        .hint("Touch the first object with as little as one byte, and the last one too.")
        .text(&format!(
            r#"
**How many stripes, how big.** A file's bandwidth is at most the sum of the OSTs it is on. Lesson 4 made LUMI-P's average 7.5 GB/s an OST: a file with count 1 reads at 7.5 GB/s at best, shared with every other job on that OST. The manual (section 19.2) puts the other side: "A good rule of thumb is to stripe over as few objects as will meet those needs and no more", since every object is one more server to lock, glimpse and wait for. On size (section 19.2.1): "The smallest recommended stripe size is 512 KB", "A good stripe size for sequential I/O using high-speed networks is between 1 MB and 4 MB", "The maximum stripe size is 4 GB", and "Writes that cross an object boundary are slightly less efficient than writes that go entirely to one server."

The built-in default is one stripe of 4 MiB in the 2.17 source (lesson 4: the manual says 1 MB in two places and 4 MB in a third), but what counts is the default the site set on your directory: `lfs getstripe -d` on it shows that. You set a layout with `lfs setstripe -c count -S size`, on a directory (files created in it inherit it), or on a file name that does not exist yet, which `lfs setstripe` creates empty with that layout; an existing file, even an empty one, keeps its layout (only `lfs migrate` rewrites it).

A **progressive file layout** (PFL) gives one file several components by offset, each with its own count. The manual's example (section 19.5.1.1; not run, there is no Lustre here):

```
$ lfs setstripe -E 4M -c 1 -E 64M -c 4 -E -1 -c -1 -i 4 /mnt/testfs/create_comp
```

"The first component has 1 stripe and covers [0, 4M), the second component has 4 stripes and covers [4M, 64M), and the last component stripes start at OST4, cross over all available OSTs and covers [64M, EOF)." A small file stays on one OST; a big one spreads as it grows. LUMI does this for you, from its Lustre page (read on 10 December 2026): "For projects starting from May 2026 onwards, default striping layout uses a Progressive File Layout (PFL)": on LUMI-P "1 stripe up to 256 MB", "256M to 16G striped over 4 OSTs", "16G and larger striped over 8 OSTs" (LUMI-F: 1, 8 and 16); "Projects created before May 2026 have no default striping applied". Its advice: "when multiple processes access the same large file in parallel set a stripe count >1 and an integral factor of the number of processes", and "with a file-per-process I/O pattern, avoid striping (stripe count of 1) to limit OST contention."

The course's checkpoint written as one file per rank, 244 MB each, stays under 256 MB: {} a file, the right thing for 64 writers.
"#,
            counted(usize::try_from(lumi_p_objects(244_000_000)).unwrap_or(0), "object", "objects"),
        ))
        .number(
            "lumipfl",
            "In a LUMI-P project created after May 2026, with the default layout untouched, a job writes one 20 GB file. How many OST objects does the file have once written?",
            u64_f(pfl20),
            "objects",
            &format!(
                "{pfl20}: 1 for the first 256 MB, 4 for 256 MB to 16 GB, 8 from 16 GB on. A component's objects are made when a write first reaches it, and a 20 GB file reaches all three. So a `stat` of it glimpses {pfl20} objects (lesson 4), and a read of its first 256 MB can use one OST only.\n\nThe tempting 8 counts only the last component: each component keeps its own objects, and the first ones are not restriped when the file grows. 12 forgets the first component's single object."
            ),
        )
        .hint("Add up the stripe counts of every component the file reaches.")
        .text(
            r#"
**BeeGFS** calls a stripe a **chunk** and the count the **number of targets**; its 8.4 documentation sets them with `beegfs entry set --num-targets=… --chunk-size=…` (lesson 4) and shows them with `beegfs entry info`, whose example prints the root's pattern as `RAID0 (4x1M)`: 4 targets, 1 MiB chunks, the same arithmetic. That page states no defaults, so none are given here.

**Who writes where: the patterns.** A parallel job writes in one of three shapes.

- **N-to-N**, file per process: every rank its own file. No two writers share a byte, a lock or an object; the price is N creates at the MDS and N files to manage, lesson 4's small-files problem. Spark writing one part file per task, and DataLoader workers each reading their own shards, are N-to-N.
- **N-to-1**, one shared file. One create, one name; but now writers share objects, and how they divide the file matters. In **segments**, rank r writes one contiguous region, [r × size, (r + 1) × size). **Strided**, the ranks take turns: block j of rank r is at (j × N + r) × block, as a grid or a matrix split by rows often comes out.
- **N-to-M**: a few **aggregators** collect the data of many ranks and write it, each to its own region or file; collective MPI-IO does this below.
"#,
        )
        .text(
            r#"
**Locks on a shared file.** Lesson 4 showed that a Lustre client holds an extent lock on a range of an object before it caches or writes it, and that a conflicting request makes the server call the holder's lock back. Two rules of the 2.17 source decide how often that happens.

What a client asks for is whole pages: `osc_index2policy()` in `lustre/osc/osc_page.c` sets `l_extent.start = start << PAGE_SHIFT` and `l_extent.end = ((end + 1) << PAGE_SHIFT) - 1` from the first and last page index. So two writes that share a 4 KiB page conflict even if they share no byte.

What the server grants can be much more than asked. `ldlm_extent_policy()` in `lustre/ldlm/ldlm_extent.c` grows a granted extent; the doc comment of its granted pass, `ldlm_extent_internal_policy_granted()`, says it returns "the maximum extent that: contains the requested extent; does not overlap existing conflicting extents outside the requested one". In detail: with no other lock on the object, the first writer gets the whole object, 0 to end of file. With other granted locks, the new lock starts where it was asked and grows upwards to just before the next lock. Requests already waiting stop the growth at their edge, and with more than 4 of them waiting the lock does not grow downwards; with more than 32 conflicting locks a write lock grows at most 32 MiB beyond where it was asked. Growing saves requests for one writer going forward; it is why two writers in the same object, even far apart, take the object's lock from each other.

Left out: the fixup also trims a grown lock to the request's alignment (it changes no number here); group locks, which the members of a group never call back from each other ("Locks with the same group ID are compatible with each other", `lustre_dlm.h`); lockahead, where a library asks for exact locks in advance and the server does not grow them (`LDLM_FL_NO_EXPANSION`); and lockless I/O under contention, which 2.17 leaves switched off by default (`NS_DEFAULT_MAX_NOLOCK_BYTES 0`). MPI-IO libraries on Lustre systems can use the first two.
"#,
        )
        .figure(
            fig("stripe-shared"),
            "Sixteen processes write 16 blocks each, twice over (a checkpoint rewritten in place), into one file of stripe count 8, or a file each. Pick the pattern, the block size and the stripe size, and whether a 1-byte header comes before the data. The model applies the two rules above to every write: page-aligned requests, a lock kept until called back, and the server's growth rule with its granted, waiting and 32-lock passes (the alignment trim is left out). Its order is the model's choice: in each round the 16 writes arrive in rank order; a write that conflicts waits until the holders give their locks back at the end of the round, then the waiting ones are granted in order; a lock being called back cannot be used; and a writer's own overlapping lock is called back and counted like anyone else's. A file each has stripe count 1, LUMI's advice: one lock on the whole file per process, never called back. The rows are the locks held at the end, per object, labelled by rank (→ marks one to end of file); the bars, the callbacks in each of the 32 rounds.",
        )
        .goal(
            "lockfree",
            "Make the shared file's second pass run without a single lock callback, as a file each does.",
            fig("stripe-shared"),
            "shared=1&pass2=0",
            &format!(
                "Pick segments, aligned, with blocks of 1 MiB or 4 MiB at any stripe size here (or 256 KiB on 256 KiB or 1 MiB stripes, 64 KiB on 256 KiB). With 1 MiB blocks on 1 MiB stripes the first pass costs {} callbacks, one on each of the 8 objects: the first writer to reach an object is given all of it, and the next takes it back. After that the locks on each object lie side by side in rank order, each covering its rank's part of the object and the last running to end of file; rank 0, whose first lock was taken back, asks again for the range of its first block on each object in the second pass: the only {} new lock requests, and no callback follows.\n\nIt fails for segments no longer than a stripe (64 KiB blocks on 1 or 4 MiB stripes, 256 KiB on 4 MiB), where several ranks write close together in one object: a lock granted to one grows over bytes a neighbour wrote, and every pass takes them back. The model also lets some strided files settle, when a whole round of 16 blocks fits in one stripe or a block spans four or more stripes, but their first pass costs 16 to 128 callbacks. Strided 1 MiB blocks on 1 MiB stripes, where you started, cost {} in the first pass and {} in the second.",
                seg.pass(0),
                seg.pass_requests[1],
                base.pass(0),
                base.pass(1),
            ),
        )
        .hint("Which pattern gives each rank one region of its own, and how big must that region be against a stripe?")
        .number(
            "header",
            "In the figure, segments of 1 MiB blocks on 1 MiB stripes have a quiet second pass. Turn on the 1-byte header. How many callbacks does the second pass now cost?",
            f64::from(seg1.pass(1)),
            "callbacks",
            &format!(
                "{}: two at each of the 15 boundaries between neighbouring segments. Every block is now shifted by one byte, so rank r's last block ends one byte into the page where rank r + 1's first block starts. When r + 1 rewrites its first block in the second pass, that page is in r's lock, granted at the end of the first pass: one callback. When r writes its last block, the page has gone back to r + 1: another. Neither shares a byte with the other; they share a page, and a lock is a run of pages.\n\nEvery block also straddles two stripes, so two objects and two lock requests where there was one: {} requests in all instead of {}. Strided, the header turns {} callbacks in the second pass into {}. This is false sharing again (*Performance engineering*, \"False sharing and other parallel surprises\"): a 64-byte cache line there, a page and a lock extent here, and a network round trip with a flush instead of a cache miss.",
                seg1.pass(1),
                seg1.requests,
                seg.requests,
                base.pass(1),
                str1.pass(1),
            ),
        )
        .with(fig("stripe-shared").set("pattern", "segments"))
        .hint("Look at the boundary between two neighbouring segments: which page do both write?")
        .text(
            r#"
**Collective I/O.** MPI-IO lets every rank describe what it writes and then write it together. With `MPI_File_set_view` a rank sees the file through a type (here: 4 KiB, then skip the other ranks' blocks); `MPI_File_write` writes independently, `MPI_File_write_all` collectively, all ranks calling it. A collective call can do **two-phase I/O**: first the ranks exchange data so that a few aggregators each hold one contiguous region, then the aggregators write those regions in large requests. Open MPI 5.0.10 has two implementations, as `ompi_info` on `laptopthree` lists: `MCA io: ompio` and `MCA io: romio341`.

On `laptopthree`, 4 ranks, each writing 256 blocks of 4 KiB strided into a 4 MiB file, counting write and read system calls from `/proc/self/io` around the call (reading that file itself costs 8 read calls and about 404 bytes, measured with no write). With `mpirun -np 4 --mca btl self,sm --mca io romio341 ./coll indep`, then `coll`:

```
indep rank 0: 8 write calls, 4182016 bytes written, 16 read calls, 431 bytes read, 0.9 ms
indep rank 1: 8 write calls, 4182016 bytes written, 16 read calls, 4182432 bytes read, 3.1 ms
indep rank 2: 8 write calls, 4182016 bytes written, 17 read calls, 4174249 bytes read, 1.6 ms
indep rank 3: 8 write calls, 4182016 bytes written, 17 read calls, 4178345 bytes read, 2.3 ms
coll rank 0: 1 write calls, 4194304 bytes written, 8 read calls, 431 bytes read, 2.6 ms
coll rank 1: 0 write calls, 0 bytes written, 8 read calls, 404 bytes read, 2.6 ms
coll rank 2: 0 write calls, 0 bytes written, 8 read calls, 404 bytes read, 2.6 ms
coll rank 3: 0 write calls, 0 bytes written, 8 read calls, 404 bytes read, 2.6 ms
```

With OMPIO, independent: each rank `256 write calls, 1048576 bytes written`; collective, the same as ROMIO's: rank 0 one write of 4 194 304 bytes, the others none. ROMIO's independent write did something else: each rank read the whole span its blocks lie in (rank 0, first, found the file still empty) and wrote all 4 182 016 bytes of it back, other ranks' blocks included, in 8 writes of at most `ind_wr_buffer_size`, 524 288 bytes by default. That is a read-modify-write of the whole range to avoid 256 small writes (ROMIO calls it data sieving), and it is only safe if the range is locked while it happens: `ADIOI_GEN_WriteStrided` in ROMIO's `ad_write_str.c` (MPICH 3.4.1's copy, which I read, not Open MPI's own) takes `ADIOI_WRITE_LOCK` over each buffer's range around its read and write, or over the whole span at once when atomic mode is on. (Rank 0's 16 read calls with no data are my reading of "found the file empty": its reads came back with nothing.) This is a local ext4 on one laptop: it shows what the API does, not what a parallel filesystem would make of it.
"#,
        )
        .choice(
            "collective",
            "In the collective run only rank 0 wrote, once, 4 MiB. On a Lustre file striped over 4 OSTs with 1 MiB stripes, what would this do to the lock traffic, compared with each rank writing its own strided 4 KiB blocks?",
            &[
                "One writer per object range and large aligned writes: no two clients ask for locks on the same pages, so no callbacks between ranks",
                "None: Lustre locks are per file, so the same lock is taken whatever the pattern",
                "More: the aggregator must lock every other rank's blocks on their behalf, one lock each",
                "It removes the need for locks, since MPI-IO bypasses the filesystem's client",
            ],
            0,
            "Two-phase I/O turns the strided pattern into the segments of the last figure: an aggregator owns a contiguous region, writes it in large requests, and other clients never ask for its pages. Strided 4 KiB blocks from 4 clients put 4 writers in every 1 MiB stripe, which costs callbacks, as the figure showed for its first pass. ROMIO's Lustre driver (`ad_lustre`) goes further: in `ad_lustre_aggregate.c` (MPICH 3.4.1) the number of aggregators is a multiple or a divisor of the stripe count, and stripes go to aggregators round-robin, \"the stripe-contiguous pattern for Lustre\", so each aggregator writes whole stripes.\n\nLocks are per extent of an object, not per file (lesson 4: \"Each OST has its own LDLM for locks on file stripes\"). The aggregator locks its own region, not each block. And MPI-IO's POSIX path calls `pwrite` on the mounted filesystem like any program: the locks are still there.",
        )
        .text(
            r#"
**Libraries and your data.** HDF5 and NetCDF-4 write through MPI-IO when built for parallel use, and LUMI's own advice on many small files was "consider tools like HDF5 or SIONlib" (lesson 4): one shared file, written collectively. For your data, the same arithmetic applies: a Parquet row group of 128 MiB (parquet-java's default, *File formats*) on 4 MiB stripes spans 32 stripes, so a reader reading one group reads from every object of a file of up to 32 stripes; a row group smaller than a stripe is read from one OST. A PyTorch DataLoader with 8 workers on 64 ranks is 512 readers: if they read 512 shards with stripe count 1 (N-to-N), each shard is one OST; if they read one big file (N-to-1), the file's count limits them all. That is the next figure.
"#,
        )
        .figure(
            fig("stripe-count"),
            "A 64 GB file read whole by the clients you set, each reading an equal share, over the stripe count you set on 32 OSTs, its objects placed from OST 0. The model's choices: a free OST gives this job 7.5 GB/s (LUMI-P's average); a busy one gives it a quarter of that, 1.875 GB/s, the rest going to three other jobs; the busy ones are OST 7 (one busy) or 7, 15, 23 and 31 (four); a client reads at most 12.5 GB/s (100 Gb/s). Each object holds an equal share of the file, so the read ends when the slowest object or the clients' links are done.",
        )
        .goal(
            "slowed",
            "With 16 clients and one busy OST, find the stripe count where adding one more stripe makes the read slower.",
            fig("stripe-count"),
            "slowed=1&busy=1&clients=16",
            &format!(
                "Count 8. Up to 7 the read gets faster with every stripe, 7.5 GB/s each: {} GB/s at 7. The 8th object lands on the busy OST 7, which gives this job 1.875 GB/s, and every object holds an eighth of the file, so the read waits for that one: 8 × 1.875 = {} GB/s, under a third of what 7 stripes gave.\n\nFrom there every stripe is worth only the busy OST's rate: it takes {} stripes to beat 7 again. With one client the busy OST never shows: its link, 12.5 GB/s, limits from 2 stripes on. With four busy OSTs and all 32 stripes the file reads at {} GB/s, against 200 GB/s with none busy. This is one reason to stripe over as few OSTs as you need: a wide stripe is as slow as its slowest server. The manual's and LUMI's own reasons are overhead and contention: \"Increased overhead also results from server contention\" (manual, 19.2), and \"large stripe counts can cause overhead and impede the performance\" (LUMI).",
                tidy(Count::rate_of(7, 16, 1), 1),
                tidy(Count::rate_of(8, 16, 1), 1),
                Count::beats_seven(),
                tidy(Count::rate_of(32, 16, 4), 1),
            ),
        )
        .hint("Raise the count one at a time from 1 with 16 clients, and watch the rate.")
        .text(
            r#"
**I/O patterns on a real drive.** The same questions, how big, how many at once, aligned or not, shared or not, decide what a single disk does, and these can be measured. On `laptopthree` (Samsung NVMe, ext4 root, `max_sectors_kb` 128, scheduler `none`), with `fio` 3.41, Ubuntu 26.04's package, on a 1 GiB file in a folder of its own, each run 10 s, one at a time, load under 2, and no device errors in the kernel log. `--direct=1` opens the file with `O_DIRECT`, so the page cache is out of the way; `psync` is one `pread` at a time.

```
$ fio --name=r --filename=data --rw=read --bs=4k --direct=1 --ioengine=psync --iodepth=1 --runtime=10 --time_based
  read: IOPS=71.9k, BW=281MiB/s (294MB/s)(2808MiB/10001msec)
     lat (usec): min=10, max=6945, avg=13.48, stdev= 8.86
$ fio --name=r --filename=data --rw=randread --bs=4k --direct=1 --ioengine=psync --iodepth=1 --runtime=10 --time_based
  read: IOPS=20.2k, BW=78.8MiB/s (82.6MB/s)(788MiB/10001msec)
     lat (usec): min=45, max=7040, avg=49.06, stdev=16.86
$ fio --name=r --filename=data --rw=randread --bs=4k --direct=1 --ioengine=io_uring --iodepth=32 --runtime=10 --time_based
  read: IOPS=327k, BW=1276MiB/s (1338MB/s)(12.5GiB/10001msec)
     lat (usec): min=43, max=7061, avg=97.56, stdev=41.11
$ fio --name=r --filename=data --rw=read --bs=1m --direct=1 --ioengine=psync --iodepth=1 --runtime=10 --time_based
  read: IOPS=2749, BW=2750MiB/s (2883MB/s)(26.9GiB/10001msec)
     lat (usec): min=337, max=7727, avg=363.15, stdev=56.04
```

Sequential 4 KiB reads took 13 µs, random ones 49 µs: the drive serves the next block of a sequential stream sooner (my inference: it reads ahead inside; the run does not show why). One random read at a time gives 20 200 a second; 32 in flight gave 327 000, each waiting longer, 98 µs. And 1 MiB at a time gave 2 750 MiB/s from one thread, ten times the 4 KiB stream: fio's disk line shows `ios=217710` for about 27 500 reads, about 8 device commands each, since the block layer cut every 1 MiB into pieces of `max_sectors_kb`, 128 KiB.
"#,
        )
        .about(
            "little",
            "In the 32-deep random read run, fio reported an average latency of 97.56 µs. By Little's law (lesson 1), how many reads a second does that predict?",
            qd32,
            4000.0,
            "reads/s",
            &format!(
                "About {}: 32 in flight / 97.56 µs. fio reported `IOPS=327k`: the two agree within a fraction of a percent, as they must in a steady state, which is a check you can run on any benchmark's report.\n\nThe tempting 20 400 (1 / 49 µs) uses the depth-1 latency: with 32 in flight each read waits about twice as long, but 32 are being served at once. And 1 / 97.56 µs, about 10 250, forgets the depth altogether.",
                prose(qd32.round() as u64)
            ),
        )
        .hint("Throughput = requests in flight / time each takes.")
        .text(
            r#"
**Writes: small, unaligned, shared.** Direct writes, the same file, 10 s each: 4 KiB at a time `IOPS=65.3k, BW=255MiB/s`, 1 MiB at a time `IOPS=2624, BW=2625MiB/s`. Each request has a fixed cost; small ones pay it 256 times per MiB.

Then buffered random 4 KiB writes into the same file over 512 MiB (fio drops the file's cached pages before it starts), once on 4 KiB boundaries and once shifted by one byte with `--offset=1`:

```
$ fio --name=u --filename=data --rw=randwrite --bs=4k --offset=0 --size=512m --runtime=10 --time_based
  write: IOPS=257k, BW=1002MiB/s (1051MB/s)(9.78GiB/10000msec); 0 zone resets
  nvme0n1: ios=0/78904, sectors=0/19926232, merge=0/25, ticks=0/635675, in_queue=635679, util=28.54%
$ fio --name=u --filename=data --rw=randwrite --bs=4k --offset=1 --size=512m --runtime=10 --time_based
  write: IOPS=14.6k, BW=56.9MiB/s (59.7MB/s)(569MiB/10001msec); 0 zone resets
  nvme0n1: ios=156173/4458, sectors=1249384/1048736, merge=0/15, ticks=8675/1655, in_queue=10332, util=88.42%
```

A **write** job made the drive **read**: 156 173 reads of 8 sectors, 4 KiB each, in the misaligned run and none in the aligned one, and the writes ran nearly 18 times slower. A write that covers a whole page replaces it in the cache without looking at the old one; a write that covers part of a page needs the rest of that page first, so the kernel reads it from the drive, and waits. One byte of offset makes every 4 KiB write cover parts of two pages.

Last, one shared file against a file each, 4 jobs writing 4 KiB sequentially in regions of 256 MiB, 10 s: buffered, `BW=2477MiB/s` shared and `BW=2711MiB/s` a file each (one job alone `BW=1301MiB/s`); direct, `BW=851MiB/s` shared and `BW=829MiB/s` a file each. On one machine's ext4 a shared file costs little: there is one page cache and no lock to pass across a network. The 9% between the buffered runs is not explained by these runs. The costs of N-to-1 in the figures are a parallel filesystem's, and a local disk cannot show them.
"#,
        )
        .choice(
            "unaligned",
            "Why did shifting the random 4 KiB buffered writes by one byte make the drive do 156 173 reads during a write-only job?",
            &[
                "Each write now covered parts of two pages, which the kernel had to have in memory before changing part of either",
                "fio read back each write to check it, because `--offset` turns verification on",
                "O_DIRECT requires aligned writes, so the kernel fell back to reading the file",
                "The drive's 512-byte sectors forced a read before every write that was not a multiple of 512",
            ],
            0,
            "A page is the cache's unit. Writing a whole page replaces it; writing part of it needs the rest. Each 4 KiB write now covered parts of two pages, and a page not in the cache had to be read from the drive before the kernel could change part of it. Once read, a page stayed in the cache, so the drive read each of the region's 131 073 pages about once. fio then wrapped round after 131 072 writes and, being time-based, dropped the cache again (`loop_cache_invalidate` in fio 3.41's `io_u.c`), and the last 14 592 writes read about 26 000 pages back: about 157 000 expected, 156 173 measured. That the wrap explains the rest is my reading of the count and the source, not something the run proves. The aligned run read nothing.\n\nThese runs were buffered: no `--direct`, so no O_DIRECT rule was in play. fio verifies only when asked (`--verify`). And the drive was never asked to write part of a sector: the kernel writes back whole pages, so the cost was the read the page cache needed first, not the drive's sectors. Lustre's client has the same rule one level up: a lock is a run of whole pages.",
        )
        .text(
            r#"
**IOR and mdtest** are the standard benchmarks for these patterns on a parallel filesystem, and neither is installed on the laptops (`command -v ior` finds nothing), so this is from IOR's documentation (ior.readthedocs.io, read on 10 December 2026; the pinned release is 4.0.0), NOT RUN. Its flags: `-a` "API for I/O" (POSIX, MPIIO, ...), `-b` "contiguous bytes to write per task", `-t` "size of transfer in bytes", `-s` "number of segments", `-F` "file-per-process", `-c` "collective I/O", `-C` "changes task ordering to n+1 ordering for readback" (so no rank reads back what its own cache holds), `-e` "perform fsync upon POSIX write close", `-w` and `-r` write and read. So N-to-N against N-to-1 for 16 ranks, 256 MiB each in 1 MiB transfers, is

```
$ mpirun -np 16 ior -a POSIX -F -b 256m -t 1m -e -w -r -C
$ mpirun -np 16 ior -a POSIX -b 256m -t 1m -e -w -r -C
```

and `-a MPIIO -c` makes the second collective. A lab needs IOR and mdtest built against Open MPI, and a parallel filesystem on several machines (the course lab's BeeGFS on the three laptops) to give their numbers a meaning.

Not run in this lesson: any Lustre or BeeGFS command, IOR, mdtest, and any measurement of lock traffic; the lock figure applies the source's rules to a model's order of arrival.
"#,
        )
        .text(
            "**What you can do now**

- Compute the stripe, object and object offset of any byte from stripe size and count, and the objects a read touches.
- Choose a stripe count and size for a file and a job, read a progressive layout, and say what LUMI gives a new file.
- Predict the lock traffic of a shared file written in segments or strided, aligned or not, and why a byte of misalignment costs callbacks.
- Say what N-to-N, N-to-1 and N-to-M cost, and what collective MPI-IO does with a strided write.
- Read fio's numbers for sequential, random, deep-queue, small and unaligned I/O, and check them with Little's law.

Next: storage without files.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A whole number for prose, its thousands apart by a plain space.
fn prose(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// A whole number for a drawing or a readout.
fn shown(value: u64) -> String {
    grouped(u128::from(value))
}

#[allow(clippy::cast_precision_loss)]
fn u64_f(value: u64) -> f64 {
    value as f64
}

// A file in stripes and a read window: stripe-map.

const MAP_SIZES: [u64; 5] = [64 * KIB, 256 * KIB, MIB, 4 * MIB, 16 * MIB];
/// The window moves in steps of this.
const STEP: u64 = 64 * KIB;
/// The largest offset, in steps: 128 MiB.
const MAX_OFF: u32 = 2048;
/// The longest window, in steps: 16 MiB.
const MAX_LEN: u32 = 256;
const MAX_COUNT: u32 = 8;
/// Stripes drawn in the bar at most.
const BAR_STRIPES: u64 = 24;

/// A striped file and a read of it.
#[derive(Clone, Debug)]
pub struct Map {
    size: usize,
    count: u32,
    off: u32,
    len: u32,
}

impl Map {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            size: stop(spec.number("size", 2.0), 0, 4) as usize,
            count: stop(spec.number("count", 4.0), 1, MAX_COUNT),
            off: stop(spec.number("off", 0.0), 0, MAX_OFF),
            len: stop(spec.number("len", 64.0), 1, MAX_LEN),
        }
    }

    fn stripe(&self) -> u64 {
        MAP_SIZES[self.size.min(MAP_SIZES.len() - 1)]
    }

    fn start(&self) -> u64 {
        u64::from(self.off) * STEP
    }

    fn length(&self) -> u64 {
        u64::from(self.len) * STEP
    }

    /// Each object the read touches, with its range [lo, hi) in the object.
    fn touched(&self) -> BTreeMap<u64, (u64, u64)> {
        let (s, c) = (self.stripe(), u64::from(self.count));
        let (a, b) = (self.start(), self.start() + self.length());
        let mut out: BTreeMap<u64, (u64, u64)> = BTreeMap::new();
        let mut o = a;
        while o < b {
            let (stripe, obj, at) = place(o, s, c);
            let end = b.min((stripe + 1) * s);
            let span = (at, at + (end - o));
            out.entry(obj)
                .and_modify(|r| *r = (r.0.min(span.0), r.1.max(span.1)))
                .or_insert(span);
            o = end;
        }
        out
    }

    fn stripes(&self) -> (u64, u64) {
        let s = self.stripe();
        (self.start() / s, (self.start() + self.length() - 1) / s)
    }

    fn command(&self) -> String {
        format!(
            "lfs setstripe -c {} -S {}",
            self.count,
            short(self.stripe())
        )
    }
}

/// A size as `lfs` takes it: 64K, 1M.
fn short(size: u64) -> String {
    if size >= MIB {
        format!("{}M", size / MIB)
    } else {
        format!("{}K", size / KIB)
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Map {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (s, c) = (self.stripe(), u64::from(self.count));
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "{}: read {} at {}",
                self.command(),
                bytes(u64_f(self.length())),
                bytes(u64_f(self.start()))
            ),
        );
        let (first, last) = self.stripes();
        let from = first.saturating_sub(1);
        let to = (last + 1).min(from + BAR_STRIPES - 1);
        let n = to - from + 1;
        let w = 384.0 / n as f64;
        let x_of = |o: u64| 8.0 + (o as f64 - (from * s) as f64) / s as f64 * w;
        for k in from..=to {
            let x = 8.0 + (k - from) as f64 * w;
            let obj = k % c;
            let class = format!("lf-c{}", obj % 6 + 1);
            svg.rect((x + 0.5, 30.0, w - 1.0, 26.0), 2.0, &class);
            if w >= 13.0 {
                svg.text((x + w / 2.0, 47.0), "lf-mid lf-small", &obj.to_string());
            }
        }
        // The window, clipped to what is drawn.
        let wa = x_of(self.start()).max(8.0);
        let wb = x_of(self.start() + self.length()).min(392.0);
        svg.rect(
            (wa, 26.0, (wb - wa).max(1.5), 34.0),
            2.0,
            "lf-none lf-accent-line",
        );
        svg.text(
            (8.0, 72.0),
            "lf-tiny lf-muted",
            &format!("stripe {from} at {}", bytes(u64_f(from * s))),
        );
        let end_note = if last > to {
            format!("…the read runs on to stripe {last}")
        } else {
            format!("stripe {to}")
        };
        svg.text((392.0, 72.0), "lf-end lf-tiny lf-muted", &end_note);
        svg.text(
            (8.0, 92.0),
            "lf-small lf-muted",
            "Object: the range of it the read touches",
        );
        let touched = self.touched();
        for obj in 0..c {
            let y = 100.0 + obj as f64 * 19.0;
            let class = format!("lf-c{}", obj % 6 + 1);
            svg.rect((8.0, y, 22.0, 15.0), 2.0, &class);
            svg.text((19.0, y + 11.5), "lf-mid lf-small", &obj.to_string());
            let what = match touched.get(&obj) {
                Some(&(lo, hi)) => {
                    format!("{} to {} ({})", shown(lo), shown(hi), bytes(u64_f(hi - lo)))
                }
                None => "not touched".to_owned(),
            };
            svg.text(
                (38.0, y + 11.5),
                if touched.contains_key(&obj) {
                    "lf-small"
                } else {
                    "lf-small lf-muted"
                },
                &what,
            );
        }
        svg.text(
            (8.0, 292.0),
            "lf-small",
            &format!(
                "{} touched, {} of the file",
                counted(touched.len(), "object", "objects"),
                counted(
                    usize::try_from(last - first + 1).unwrap_or(0),
                    "stripe",
                    "stripes"
                )
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Stripe size",
                (0.0, (MAP_SIZES.len() - 1) as f64, 1.0),
                self.size as f64,
                bytes(u64_f(self.stripe())),
            ),
            slider(
                "count",
                "Stripe count",
                (1.0, f64::from(MAX_COUNT), 1.0),
                f64::from(self.count),
                self.count.to_string(),
            ),
            slider(
                "off",
                "Read offset",
                (0.0, f64::from(MAX_OFF), 1.0),
                f64::from(self.off),
                bytes(u64_f(self.start())),
            ),
            slider(
                "len",
                "Read length",
                (1.0, f64::from(MAX_LEN), 1.0),
                f64::from(self.len),
                bytes(u64_f(self.length())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, 4) as usize;
        }
        if let Some(v) = action.set("count") {
            self.count = stop(v, 1, MAX_COUNT);
        }
        if let Some(v) = action.set("off") {
            self.off = stop(v, 0, MAX_OFF);
        }
        if let Some(v) = action.set("len") {
            self.len = stop(v, 1, MAX_LEN);
        }
    }

    fn readout(&self) -> String {
        let (first, last) = self.stripes();
        let (_, obj, at) = place(self.start(), self.stripe(), u64::from(self.count));
        let touched = self.touched();
        let list: Vec<String> = touched.keys().map(ToString::to_string).collect();
        format!(
            "A read of {} at offset {} of a file in {} stripes over {} spans stripes {} to {} and touches {} ({}); its first byte is in object {} at object offset {}.",
            bytes(u64_f(self.length())),
            bytes(u64_f(self.start())),
            bytes(u64_f(self.stripe())),
            counted(self.count as usize, "object", "objects"),
            first,
            last,
            counted(touched.len(), "object", "objects"),
            list.join(", "),
            obj,
            shown(at),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "len" => is(want, u64_f(self.length())),
            "objects" => is(want, self.touched().len() as f64),
            "count" => is(want, f64::from(self.count)),
            "size" => is(want, u64_f(self.stripe())),
            _ => false,
        })
    }
}

// Sixteen writers and Lustre's extent locks: stripe-shared.

const RANKS: u32 = 16;
/// Blocks each rank writes in one pass.
const ROUNDS: u64 = 16;
/// Passes over the file: a checkpoint written, then rewritten in place.
const PASSES: u64 = 2;
/// The shared file's stripe count.
const OBJECTS: u64 = 8;
const PAGE: u64 = 4 * KIB;
/// End of file in a lock extent: `OBD_OBJECT_EOF`.
const EOF: u64 = u64::MAX;
/// `LDLM_MAX_GROWN_EXTENT`: 32 MiB less a byte.
const MAX_GROWN: u64 = 32 * MIB - 1;
const BLOCKS: [u64; 4] = [64 * KIB, 256 * KIB, MIB, 4 * MIB];
const STRIPES: [u64; 3] = [256 * KIB, MIB, 4 * MIB];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    Each,
    Segments,
    Strided,
}

impl Pattern {
    const ALL: [Self; 3] = [Self::Each, Self::Segments, Self::Strided];

    fn key(self) -> &'static str {
        match self {
            Self::Each => "each",
            Self::Segments => "segments",
            Self::Strided => "strided",
        }
    }
}

/// A granted lock: its owner (rank) and its extent, inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Lock {
    owner: u32,
    start: u64,
    end: u64,
}

type Ext = (u64, u64);

fn overlap(a: Ext, b: Ext) -> bool {
    a.0 <= b.1 && b.0 <= a.1
}

/// The extent the server grants for `req` (`ldlm_extent_policy` at 2.17.0):
/// the granted pass, the waiting pass, each followed by the fixup's 32-lock
/// cap. `waiting` are the other requests waiting on the object, in order.
fn grant(req: Ext, granted: &[Lock], waiting: &[(u32, Ext)]) -> Ext {
    let (s, e) = req;
    let (mut ns, mut ne) = (0, EOF);
    // Granted: any lock pins the start; the next lock above bounds the end.
    let conflicting = granted.len();
    if !granted.is_empty() {
        ns = s;
        if let Some(above) = granted
            .iter()
            .filter(|g| g.start > e)
            .map(|g| g.start)
            .min()
        {
            ne = ne.min(above - 1);
        }
    }
    if conflicting > 32 && e < s + MAX_GROWN {
        ne = ne.min(s + MAX_GROWN);
    }
    // Waiting.
    let mut conflicting = 0;
    for &(_, l) in waiting {
        if ns == s && ne == e {
            return (ns, ne);
        }
        conflicting += 1;
        if conflicting > 4 {
            ns = s;
        }
        if !overlap(l, (ns, ne)) || overlap(l, req) {
            continue;
        }
        if l.0 < s && ns != s {
            ns = if l.1 >= s { s } else { (l.1 + 1).min(s) };
        }
        if l.1 > e {
            ne = (l.0 - 1).max(e);
        }
    }
    if conflicting > 32 && e < s + MAX_GROWN {
        ne = ne.min(s + MAX_GROWN);
    }
    (ns, ne)
}

/// The page-aligned extent of bytes [a, b) on each object they touch.
fn extents(a: u64, b: u64, s: u64) -> BTreeMap<u64, Ext> {
    let mut out: BTreeMap<u64, Ext> = BTreeMap::new();
    let mut o = a;
    while o < b {
        let (stripe, obj, at) = place(o, s, OBJECTS);
        let end = b.min((stripe + 1) * s);
        let span = (at, at + (end - o) - 1);
        out.entry(obj)
            .and_modify(|r| *r = (r.0.min(span.0), r.1.max(span.1)))
            .or_insert(span);
        o = end;
    }
    out.into_iter()
        .map(|(k, (lo, hi))| (k, (lo / PAGE * PAGE, (hi / PAGE + 1) * PAGE - 1)))
        .collect()
}

/// What a run of the writers cost.
#[derive(Clone, Debug)]
struct Run {
    requests: u32,
    /// Lock requests in each pass.
    pass_requests: [u32; 2],
    callbacks: Vec<u32>,
    locks: Vec<Vec<Lock>>,
}

impl Run {
    /// Callbacks in pass `p` (0 or 1).
    #[allow(clippy::cast_possible_truncation)]
    fn pass(&self, p: u64) -> u32 {
        let r = ROUNDS as usize;
        self.callbacks[p as usize * r..(p as usize + 1) * r]
            .iter()
            .sum()
    }

    fn total(&self) -> u32 {
        self.callbacks.iter().sum()
    }
}

/// Sixteen ranks writing.
#[derive(Clone, Debug)]
pub struct Shared {
    pattern: Pattern,
    block: usize,
    stripe: usize,
    shift: bool,
    run: Run,
}

impl Shared {
    pub fn new(spec: &FigureSpec) -> Self {
        let pattern = Pattern::ALL
            .into_iter()
            .find(|p| p.key() == spec.text("pattern", "strided"))
            .unwrap_or(Pattern::Strided);
        let block = stop(spec.number("block", 2.0), 0, 3) as usize;
        let stripe = stop(spec.number("stripe", 1.0), 0, 2) as usize;
        let shift = spec.flag("shift");
        Self {
            pattern,
            block,
            stripe,
            shift,
            run: Self::of(pattern, block, stripe, shift),
        }
    }

    /// Bytes [a, b) of rank `p`'s block `j`.
    fn write(pattern: Pattern, b: u64, shift: bool, p: u32, j: u64) -> (u64, u64) {
        let p = u64::from(p);
        let start = match pattern {
            Pattern::Segments => (p * ROUNDS + j) * b,
            _ => (j * u64::from(RANKS) + p) * b,
        } + u64::from(shift);
        (start, start + b)
    }

    /// Runs the writers through both passes.
    #[allow(clippy::cast_possible_truncation)]
    fn of(pattern: Pattern, block: usize, stripe: usize, shift: bool) -> Run {
        let rounds = (ROUNDS * PASSES) as usize;
        if pattern == Pattern::Each {
            // A file each, stripe count 1: one lock on the whole file each.
            return Run {
                requests: RANKS,
                pass_requests: [RANKS, 0],
                callbacks: vec![0; rounds],
                locks: Vec::new(),
            };
        }
        let (b, s) = (BLOCKS[block], STRIPES[stripe]);
        let objs = OBJECTS as usize;
        let mut granted: Vec<Vec<Lock>> = vec![Vec::new(); objs];
        let mut requests = 0;
        let mut pass_requests = [0; 2];
        let mut callbacks = Vec::with_capacity(rounds);
        for round in 0..rounds {
            let j = round as u64 % ROUNDS;
            let mut cb = 0;
            let mut waiting: Vec<Vec<(u32, Ext)>> = vec![Vec::new(); objs];
            let mut called: Vec<Vec<bool>> = granted.iter().map(|g| vec![false; g.len()]).collect();
            for p in 0..RANKS {
                let (a, e) = Self::write(pattern, b, shift, p, j);
                for (obj, ext) in extents(a, e, s) {
                    let o = obj as usize;
                    let held = granted[o].iter().enumerate().any(|(i, g)| {
                        g.owner == p && g.start <= ext.0 && ext.1 <= g.end && !called[o][i]
                    });
                    if held {
                        continue;
                    }
                    requests += 1;
                    pass_requests[round / ROUNDS as usize] += 1;
                    let mut blocked = waiting[o].iter().any(|w| overlap(w.1, ext));
                    for i in 0..granted[o].len() {
                        let g = granted[o][i];
                        if overlap((g.start, g.end), ext) {
                            blocked = true;
                            if !called[o][i] {
                                called[o][i] = true;
                                cb += 1;
                            }
                        }
                    }
                    if blocked {
                        waiting[o].push((p, ext));
                    } else {
                        let (ns, ne) = grant(ext, &granted[o], &waiting[o]);
                        granted[o].push(Lock {
                            owner: p,
                            start: ns,
                            end: ne,
                        });
                        called[o].push(false);
                    }
                }
            }
            // The holders give back what was called; the waiting are granted.
            for o in 0..objs {
                let keep: Vec<Lock> = granted[o]
                    .iter()
                    .zip(&called[o])
                    .filter(|(_, c)| !**c)
                    .map(|(g, _)| *g)
                    .collect();
                granted[o] = keep;
                let mut queue = std::mem::take(&mut waiting[o]);
                while !queue.is_empty() {
                    let (p, ext) = queue.remove(0);
                    let before = granted[o].len();
                    granted[o].retain(|g| !overlap((g.start, g.end), ext));
                    cb += u32::try_from(before - granted[o].len()).unwrap_or(0);
                    let (ns, ne) = grant(ext, &granted[o], &queue);
                    granted[o].push(Lock {
                        owner: p,
                        start: ns,
                        end: ne,
                    });
                }
            }
            callbacks.push(cb);
        }
        for g in &mut granted {
            g.sort_by_key(|l| l.start);
        }
        Run {
            requests,
            pass_requests,
            callbacks,
            locks: granted,
        }
    }

    fn rerun(&mut self) {
        self.run = Self::of(self.pattern, self.block, self.stripe, self.shift);
    }

    fn what(&self) -> String {
        let how = match self.pattern {
            Pattern::Each => return "16 ranks writing a file each (stripe count 1)".to_owned(),
            Pattern::Segments => "in segments",
            Pattern::Strided => "strided",
        };
        format!(
            "16 ranks writing one file {how}, blocks of {} on {} stripes over 8 objects, {}",
            bytes(u64_f(BLOCKS[self.block])),
            bytes(u64_f(STRIPES[self.stripe])),
            if self.shift {
                "after a 1-byte header"
            } else {
                "aligned"
            }
        )
    }

    /// [`Self::what`] on two lines for the drawing, which is too narrow
    /// for it on one: the pattern, then the blocks and stripes.
    fn what_lines(&self) -> (String, Option<String>) {
        let how = match self.pattern {
            Pattern::Each => return (self.what(), None),
            Pattern::Segments => "in segments",
            Pattern::Strided => "strided",
        };
        (
            format!(
                "16 ranks writing one file {how}, {}",
                if self.shift {
                    "after a 1-byte header"
                } else {
                    "aligned"
                }
            ),
            Some(format!(
                "blocks of {} on {} stripes over 8 objects",
                bytes(u64_f(BLOCKS[self.block])),
                bytes(u64_f(STRIPES[self.stripe])),
            )),
        )
    }

    /// The object's size the drawing spans.
    fn object_span(&self) -> u64 {
        let total = ROUNDS * u64::from(RANKS) * BLOCKS[self.block] + u64::from(self.shift);
        let s = STRIPES[self.stripe];
        total.div_ceil(s * OBJECTS) * s
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Shared {
    fn size(&self) -> (u32, u32) {
        (400, 332)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (head, tail) = self.what_lines();
        svg.text((8.0, 15.0), "lf-small lf-bold", &head);
        if let Some(tail) = tail {
            svg.text((8.0, 30.0), "lf-small", &tail);
        }
        // The rest sits under the title's two lines.
        svg.at((0.0, 16.0), |svg| {
            if self.pattern == Pattern::Each {
                svg.text(
                    (8.0, 40.0),
                    "lf-small",
                    "Each rank creates its own file: 16 creates at the MDS.",
                );
                for p in 0..RANKS {
                    let (col, row) = (f64::from(p % 4), f64::from(p / 4));
                    let (x, y) = (8.0 + col * 97.0, 52.0 + row * 34.0);
                    svg.rect((x, y, 91.0, 28.0), 3.0, "lf-c1");
                    svg.text(
                        (x + 45.5, y + 18.0),
                        "lf-mid lf-small",
                        &format!("file {p}: lock 0→"),
                    );
                }
            } else {
                svg.text(
                    (8.0, 34.0),
                    "lf-tiny lf-muted",
                    "Locks held at the end, per object, by rank",
                );
                let span = self.object_span() as f64;
                for (o, locks) in self.run.locks.iter().enumerate() {
                    let y = 40.0 + o as f64 * 18.0;
                    svg.text((8.0, y + 11.0), "lf-tiny", &format!("obj {o}"));
                    svg.rect((40.0, y, 352.0, 14.0), 2.0, "lf-box");
                    for l in locks {
                        let x0 = 40.0 + 352.0 * (l.start as f64 / span).min(1.0);
                        let to_end = l.end == EOF || l.end as f64 >= span;
                        let x1 = if to_end {
                            392.0
                        } else {
                            40.0 + 352.0 * ((l.end + 1) as f64 / span)
                        };
                        let w = (x1 - x0).max(1.0);
                        svg.rect((x0, y, w, 14.0), 2.0, &format!("lf-c{}", l.owner % 6 + 1));
                        if w >= 14.0 {
                            let label = if l.end == EOF {
                                format!("{}→", l.owner)
                            } else {
                                l.owner.to_string()
                            };
                            svg.text((x0 + w / 2.0, y + 11.0), "lf-mid lf-tiny", &label);
                        }
                    }
                }
            }
            // Callbacks per round.
            let (px, py, ph) = (40.0, 198.0, 56.0);
            let most = self.run.callbacks.iter().copied().max().unwrap_or(0).max(1);
            svg.text((8.0, py + 10.0), "lf-tiny lf-muted", "call-");
            svg.text((8.0, py + 22.0), "lf-tiny lf-muted", "backs");
            svg.text(
                (px - 2.0, py + 8.0),
                "lf-end lf-tiny lf-muted",
                &most.to_string(),
            );
            let bw = 352.0 / self.run.callbacks.len() as f64;
            for (i, &c) in self.run.callbacks.iter().enumerate() {
                let h = ph * f64::from(c) / f64::from(most);
                let x = px + i as f64 * bw;
                svg.rect(
                    (x + 1.0, py + ph - h.max(0.5), bw - 2.0, h.max(0.5)),
                    1.0,
                    if i < ROUNDS as usize {
                        "lf-fill-warn"
                    } else {
                        "lf-fill-bad"
                    },
                );
            }
            svg.line((px, py + ph), (392.0, py + ph), "lf-line");
            svg.line((216.0, py), (216.0, py + ph + 4.0), "lf-rule lf-dash");
            svg.text((128.0, py + ph + 13.0), "lf-mid lf-tiny lf-muted", "pass 1");
            svg.text((304.0, py + ph + 13.0), "lf-mid lf-tiny lf-muted", "pass 2");
            svg.text(
                (8.0, 290.0),
                "lf-small",
                &format!(
                    "{}, {}: {} in pass 1, {} in pass 2",
                    counted(self.run.requests as usize, "lock request", "lock requests"),
                    counted(self.run.total() as usize, "callback", "callbacks"),
                    self.run.pass(0),
                    self.run.pass(1)
                ),
            );
            svg.text(
                (8.0, 308.0),
                "lf-small lf-muted",
                if self.pattern == Pattern::Each {
                    "A file each: 16 creates, 16 locks, no callback"
                } else {
                    "One file: 1 create. A file each: 16 creates, 16 locks"
                },
            );
        });
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "pattern",
                "Pattern",
                &["a file each", "segments", "strided"],
                Pattern::ALL
                    .iter()
                    .position(|&p| p == self.pattern)
                    .unwrap_or(0),
            ),
            slider(
                "block",
                "Block",
                (0.0, (BLOCKS.len() - 1) as f64, 1.0),
                self.block as f64,
                bytes(u64_f(BLOCKS[self.block])),
            ),
            slider(
                "stripe",
                "Stripe size",
                (0.0, (STRIPES.len() - 1) as f64, 1.0),
                self.stripe as f64,
                bytes(u64_f(STRIPES[self.stripe])),
            ),
            toggle("shift", "1-byte header first", self.shift),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(i) = action.picked("pattern") {
            self.pattern = Pattern::ALL[i.min(2)];
            changed = true;
        }
        if let Some(v) = action.set("block") {
            self.block = stop(v, 0, 3) as usize;
            changed = true;
        }
        if let Some(v) = action.set("stripe") {
            self.stripe = stop(v, 0, 2) as usize;
            changed = true;
        }
        if action.pressed() == Some("shift") {
            self.shift = !self.shift;
            changed = true;
        }
        if changed {
            self.rerun();
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} takes {} and {}, {} in the first pass and {} in the second; a file each would take 16 lock requests and no callback, at the price of 16 creates.",
            self.what(),
            counted(self.run.requests as usize, "lock request", "lock requests"),
            counted(self.run.total() as usize, "callback", "callbacks"),
            self.run.pass(0),
            self.run.pass(1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "shared" => flag(want, self.pattern != Pattern::Each),
            "pass2" => is(want, f64::from(self.run.pass(1))),
            "pattern" => want == self.pattern.key(),
            "shift" => flag(want, self.shift),
            _ => false,
        })
    }
}

// One file read over 32 OSTs, some busy: stripe-count.

const OSTS: u32 = 32;
/// The file: 64 GB.
const FILE_GB: f64 = 64.0;
/// GB/s a free OST gives this job: LUMI-P's 240 / 32.
const FREE: f64 = 7.5;
/// GB/s a busy OST gives it: a quarter.
const BUSY: f64 = FREE / 4.0;
/// GB/s of one client's link: 100 Gb/s.
const LINK: f64 = 12.5;
const MAX_CLIENTS: u32 = 32;

/// A file read by many clients.
#[derive(Clone, Debug)]
pub struct Count {
    count: u32,
    clients: u32,
    busy: u32,
}

impl Count {
    pub fn new(spec: &FigureSpec) -> Self {
        let busy = spec.number("busy", 1.0);
        Self {
            count: stop(spec.number("count", 4.0), 1, OSTS),
            clients: stop(spec.number("clients", 16.0), 1, MAX_CLIENTS),
            busy: if busy >= 4.0 {
                4
            } else if busy >= 1.0 {
                1
            } else {
                0
            },
        }
    }

    fn is_busy(ost: u32, busy: u32) -> bool {
        match busy {
            1 => ost == 7,
            4 => ost % 8 == 7,
            _ => false,
        }
    }

    /// GB/s of the read: each object holds 1/count of the file, so the
    /// slowest object sets the pace, and the clients' links cap it.
    fn rate_of(count: u32, clients: u32, busy: u32) -> f64 {
        let slowest = (0..count)
            .map(|o| if Self::is_busy(o, busy) { BUSY } else { FREE })
            .fold(f64::INFINITY, f64::min);
        (f64::from(count) * slowest).min(f64::from(clients) * LINK)
    }

    fn rate(&self) -> f64 {
        Self::rate_of(self.count, self.clients, self.busy)
    }

    /// Whether the clients' links, not the OSTs, limit the read.
    fn link_bound(&self) -> bool {
        f64::from(self.clients) * LINK <= self.rate() + 1e-9
    }

    fn slowed(&self) -> bool {
        self.count > 1
            && Self::rate_of(self.count, self.clients, self.busy)
                < Self::rate_of(self.count - 1, self.clients, self.busy) - 1e-9
    }

    /// The smallest count above 8 that reads faster than 7, with 16
    /// clients and one busy OST.
    fn beats_seven() -> u32 {
        let seven = Self::rate_of(7, 16, 1);
        (9..=OSTS)
            .find(|&c| Self::rate_of(c, 16, 1) > seven + 1e-9)
            .unwrap_or(OSTS)
    }

    fn limit(&self) -> String {
        if self.link_bound() {
            format!("the clients' links ({} × 12.5 GB/s)", self.clients)
        } else if (0..self.count).any(|o| Self::is_busy(o, self.busy)) {
            "the busy OST, whose share every other object waits for".to_owned()
        } else {
            format!("the stripe count ({} × 7.5 GB/s)", self.count)
        }
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Count {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "lfs setstripe -c {}: a 64 GB file, {}",
                self.count,
                counted(self.clients as usize, "client", "clients")
            ),
        );
        for ost in 0..OSTS {
            let (col, row) = (f64::from(ost % 16), f64::from(ost / 16));
            let (x, y) = (8.0 + col * 24.0, 28.0 + row * 46.0);
            let used = ost < self.count;
            let busy = Self::is_busy(ost, self.busy);
            let class = match (used, busy) {
                (true, true) => "lf-fill-bad",
                (true, false) => "lf-fill-accent",
                (false, true) => "lf-fill-warn",
                (false, false) => "lf-box",
            };
            svg.rect((x, y, 22.0, 26.0), 2.0, class);
            svg.text((x + 11.0, y + 17.0), "lf-mid lf-tiny", &ost.to_string());
            if busy {
                svg.text((x + 11.0, y + 37.0), "lf-mid lf-tiny lf-muted", "busy");
            }
        }
        svg.text(
            (8.0, 136.0),
            "lf-tiny lf-muted",
            "Filled: holds an object of the file. Busy: shared with 3 other jobs.",
        );
        // The rate as a bar against the most any count could give.
        let best = Self::rate_of(OSTS, self.clients, 0).max(1.0);
        svg.rect((8.0, 148.0, 384.0, 16.0), 3.0, "lf-box");
        svg.rect(
            (8.0, 148.0, (384.0 * self.rate() / best).max(1.5), 16.0),
            3.0,
            if self.slowed() {
                "lf-fill-bad"
            } else {
                "lf-fill-good"
            },
        );
        svg.text(
            (8.0, 182.0),
            "lf-small",
            &format!(
                "{} GB/s, {} s for the file",
                tidy(self.rate(), 2),
                tidy(FILE_GB / self.rate(), 2)
            ),
        );
        svg.text(
            (8.0, 202.0),
            "lf-small",
            &format!("Limited by {}", self.limit()),
        );
        svg.text(
            (8.0, 222.0),
            "lf-small lf-muted",
            &if self.count > 1 {
                format!(
                    "One stripe fewer: {} GB/s",
                    tidy(Self::rate_of(self.count - 1, self.clients, self.busy), 2)
                )
            } else {
                "One stripe: one OST serves the whole file".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "count",
                "Stripe count",
                (1.0, f64::from(OSTS), 1.0),
                f64::from(self.count),
                self.count.to_string(),
            ),
            slider(
                "clients",
                "Clients",
                (1.0, f64::from(MAX_CLIENTS), 1.0),
                f64::from(self.clients),
                self.clients.to_string(),
            ),
            pick(
                "busy",
                "Busy OSTs",
                &["none", "OST 7", "7, 15, 23, 31"],
                match self.busy {
                    0 => 0,
                    1 => 1,
                    _ => 2,
                },
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("count") {
            self.count = stop(v, 1, OSTS);
        }
        if let Some(v) = action.set("clients") {
            self.clients = stop(v, 1, MAX_CLIENTS);
        }
        if let Some(i) = action.picked("busy") {
            self.busy = [0, 1, 4][i.min(2)];
        }
    }

    fn readout(&self) -> String {
        format!(
            "A 64 GB file with stripe count {} read by {} with {} reads at {} GB/s in {} s, limited by {}; with one stripe fewer it would read at {} GB/s.",
            self.count,
            counted(self.clients as usize, "client", "clients"),
            counted(self.busy as usize, "busy OST", "busy OSTs"),
            tidy(self.rate(), 2),
            tidy(FILE_GB / self.rate(), 2),
            self.limit(),
            tidy(
                Self::rate_of(self.count.max(2) - 1, self.clients, self.busy),
                2
            ),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "slowed" => flag(want, self.slowed()),
            "busy" => is(want, f64::from(self.busy)),
            "clients" => is(want, f64::from(self.clients)),
            "count" => is(want, f64::from(self.count)),
            _ => false,
        })
    }
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    #[test]
    fn the_text_numbers() {
        assert_eq!(place(10 * MIB + 5, MIB, 4), (10, 2, 2_097_157));
        assert_eq!(place(100 * MIB + 7, 4 * MIB, 8), (25, 1, 12_582_919));
        assert_eq!(fewest_for_all(MIB, 4), 2_097_154);
        assert_eq!(lumi_p_objects(20_000_000_000), 13);
        assert_eq!(lumi_p_objects(244_000_000), 1);
        assert_eq!(lumi_p_objects(1_000_000_000), 5);
        // Little's law on the 32-deep run: 32 / 97.56 µs.
        let q = little(32.0, 97.56);
        assert!((q - 328_003.3).abs() < 1.0);
        assert!((q - 327_000.0).abs() / 327_000.0 < 0.004);
        // The span of ROMIO's independent write: 1021 blocks of 4 KiB.
        assert_eq!((1020 + 1) * 4096, 4_182_016);
        // 1 MiB reads at 2 750 MiB/s for 10 s, 8 commands of 128 KiB each.
        assert_eq!(MIB / (128 * KIB), 8);
        assert!((217_710.0_f64 / 27_500.0 - 7.9).abs() < 0.05);
        // The misaligned writes: 17 times slower.
        assert!((1002.0_f64 / 56.9 - 17.6).abs() < 0.05);
        // The misaligned run: 569 MiB in 4 KiB writes, one pass of the
        // 512 MiB region (131 072 writes over 131 073 pages), then 14 592
        // writes after the wrap, touching about 26 000 pages.
        assert_eq!(569 * 256, 145_664);
        assert_eq!(512 * 256 + 1, 131_073);
        assert_eq!(145_664 - 131_072, 14_592);
        let n = 131_073.0_f64;
        let after = n * (1.0 - (-2.0 * 14_592.0 / n).exp());
        assert!((after - 26_163.0).abs() < 1.0);
        assert!((n + after - 157_236.0).abs() < 1.0);
        // The buffered shared file reached 91% of a file each.
        assert!((2477.0_f64 / 2711.0 - 0.914).abs() < 0.001);
        assert_eq!(prose(12_582_919), "12 582 919");
    }

    #[test]
    fn a_read_touches_the_objects_of_its_stripes() {
        let mut f = Map::new(&fig("stripe-map"));
        // 4 MiB at 0 on 1 MiB stripes over 4 objects: all four.
        assert_eq!(f.touched().len(), 4);
        assert_eq!(f.touched()[&2], (0, MIB));
        // Byte 10 MiB + 5 lands on object 2 at 2 MiB + 5.
        f.act(&set("off", 160.0));
        f.act(&set("len", 1.0));
        assert_eq!(f.touched().len(), 1);
        assert_eq!(f.touched()[&2], (2 * MIB, 2 * MIB + STEP));
        assert!(f.readout().contains("object 2"));
        // The fewest steps that touch all four: from 1 MiB − 64 KiB, 2 MiB + 128 KiB.
        f.act(&set("off", 15.0));
        f.act(&set("len", 34.0));
        assert_eq!(f.touched().len(), 4);
        f.act(&set("len", 33.0));
        assert_eq!(f.touched().len(), 3);
        // The question's byte: 100 MiB on 4 MiB stripes over 8, object 1 at 12 MiB.
        let mut g = Map::new(&fig("stripe-map").set("size", 3).set("count", 8));
        g.act(&set("off", 1600.0));
        g.act(&set("len", 1.0));
        assert_eq!(g.touched()[&1], (12 * MIB, 12 * MIB + STEP));
    }

    #[test]
    fn onetarget_needs_a_stripe_that_holds_the_read() {
        let goal = "len=4194304&objects=1&count=4";
        let mut f = Map::new(&fig("stripe-map"));
        assert!(!f.reached(goal));
        f.act(&set("size", 3.0));
        assert!(f.reached(goal));
        f.act(&set("off", 1.0));
        assert!(!f.reached(goal));
        // Every state that meets it, over every size and offset.
        for size in 0..MAP_SIZES.len() {
            for off in 0..=MAX_OFF {
                let g = Map {
                    size,
                    count: 4,
                    off,
                    len: 64,
                };
                let s = MAP_SIZES[size];
                let at = u64::from(off) * STEP % s;
                let fits = s >= 4 * MIB && at + 4 * MIB <= s;
                assert_eq!(g.reached(goal), fits, "{size} {off}");
            }
        }
        assert!(f.draw().contains("lfs setstripe -c 4 -S 4M"));
    }

    #[test]
    fn locks_follow_the_source_rules() {
        // Alone on an object: the whole object.
        assert_eq!(grant((0, PAGE - 1), &[], &[]), (0, EOF));
        // Another lock below: start pinned, end free.
        let below = Lock {
            owner: 1,
            start: 0,
            end: MIB - 1,
        };
        assert_eq!(grant((2 * MIB, 3 * MIB - 1), &[below], &[]), (2 * MIB, EOF));
        // A lock above bounds the end.
        let above = Lock {
            owner: 2,
            start: 8 * MIB,
            end: EOF,
        };
        assert_eq!(
            grant((2 * MIB, 3 * MIB - 1), &[below, above], &[]),
            (2 * MIB, 8 * MIB - 1)
        );
        // A waiting request above stops the growth at its edge.
        assert_eq!(
            grant((0, MIB - 1), &[], &[(3, (4 * MIB, 5 * MIB - 1))]),
            (0, 4 * MIB - 1)
        );
        // Requests are whole pages.
        assert_eq!(extents(1, PAGE + 1, MIB)[&0], (0, 2 * PAGE - 1));
        // A write over two stripes touches two objects.
        assert_eq!(extents(MIB - 1, MIB + 1, MIB).len(), 2);
    }

    #[test]
    fn shared_runs() {
        let base = Shared::of(Pattern::Strided, 2, 1, false);
        assert_eq!((base.requests, base.pass(0), base.pass(1)), (384, 128, 16));
        let seg = Shared::of(Pattern::Segments, 2, 1, false);
        assert_eq!((seg.requests, seg.pass(0), seg.pass(1)), (144, 8, 0));
        assert_eq!(seg.pass_requests, [136, 8]);
        let seg1 = Shared::of(Pattern::Segments, 2, 1, true);
        assert_eq!((seg1.requests, seg1.pass(0), seg1.pass(1)), (183, 23, 30));
        let str1 = Shared::of(Pattern::Strided, 2, 1, true);
        assert_eq!(str1.pass(1), 405);
        let each = Shared::of(Pattern::Each, 2, 1, false);
        assert_eq!((each.requests, each.total()), (16, 0));
        // Segments aligned: each object's locks end as one per rank's part.
        for locks in &seg.locks {
            let mut owners: Vec<u32> = locks.iter().map(|l| l.owner).collect();
            assert_eq!(owners.len(), 17);
            assert!(locks.windows(2).all(|w| w[0].end + 1 == w[1].start));
            assert_eq!(locks[0].start, 0);
            assert_eq!(locks[16].end, EOF);
            // Rank 0 holds two pieces; each lock covers its owner's 2 MiB.
            assert_eq!((owners[0], owners[1]), (0, 0));
            owners.dedup();
            assert_eq!(owners, (0..RANKS).collect::<Vec<_>>());
            assert!(
                locks[2..16]
                    .iter()
                    .all(|l| l.start == u64::from(l.owner) * 2 * MIB
                        && l.end == (u64::from(l.owner) + 1) * 2 * MIB - 1)
            );
        }
    }

    #[test]
    fn lockfree_states_are_the_ones_the_text_names() {
        let goal = "shared=1&pass2=0";
        let start = Shared::new(&fig("stripe-shared"));
        assert!(!start.reached(goal));
        let mut found = Vec::new();
        for pattern in [Pattern::Segments, Pattern::Strided] {
            for block in 0..BLOCKS.len() {
                for stripe in 0..STRIPES.len() {
                    for shift in [false, true] {
                        let r = Shared::of(pattern, block, stripe, shift);
                        if r.pass(1) == 0 {
                            found.push((
                                pattern,
                                BLOCKS[block] / KIB,
                                STRIPES[stripe] / KIB,
                                shift,
                            ));
                        }
                    }
                }
            }
        }
        let want = vec![
            (Pattern::Segments, 64, 256, false),
            (Pattern::Segments, 256, 256, false),
            (Pattern::Segments, 256, 1024, false),
            (Pattern::Segments, 1024, 256, false),
            (Pattern::Segments, 1024, 1024, false),
            (Pattern::Segments, 1024, 4096, false),
            (Pattern::Segments, 4096, 256, false),
            (Pattern::Segments, 4096, 1024, false),
            (Pattern::Segments, 4096, 4096, false),
            (Pattern::Strided, 64, 1024, false),
            (Pattern::Strided, 64, 4096, false),
            (Pattern::Strided, 256, 4096, false),
            (Pattern::Strided, 1024, 256, false),
            (Pattern::Strided, 4096, 256, false),
            (Pattern::Strided, 4096, 1024, false),
        ];
        assert_eq!(found, want);
        // Segments fail exactly where a segment (16 blocks) is no longer than a stripe.
        for block in 0..BLOCKS.len() {
            for stripe in 0..STRIPES.len() {
                let quiet = Shared::of(Pattern::Segments, block, stripe, false).pass(1) == 0;
                assert_eq!(quiet, 16 * BLOCKS[block] > STRIPES[stripe]);
            }
        }
        // The settling strided ones pay 16 to 128 callbacks first.
        for &(p, b, s, _) in want.iter().filter(|w| w.0 == Pattern::Strided) {
            let bi = BLOCKS.iter().position(|&x| x == b * KIB).unwrap_or(0);
            let si = STRIPES.iter().position(|&x| x == s * KIB).unwrap_or(0);
            let first = Shared::of(p, bi, si, false).pass(0);
            assert!((16..=128).contains(&first), "{b} {s} {first}");
        }
        // Reached by the controls.
        let mut f = start;
        f.act(&choose("pattern", 1));
        assert!(f.reached(goal));
        f.act(&press("shift"));
        assert!(!f.reached(goal));
        assert_eq!(f.run.pass(1), 30);
    }

    #[test]
    fn header_callbacks_are_at_the_boundaries() {
        // 30 = 2 × 15: the explanation's count.
        let r = Shared::of(Pattern::Segments, 2, 1, true);
        assert_eq!(r.pass(1), 2 * (RANKS - 1));
        // Every write straddles two stripes.
        let (a, b) = Shared::write(Pattern::Segments, MIB, true, 3, 5);
        assert_eq!(extents(a, b, MIB).len(), 2);
    }

    #[test]
    fn shared_draws_what_it_counts() {
        let f = Shared::new(&fig("stripe-shared").set("pattern", "segments"));
        let d = f.draw();
        assert!(d.contains("obj 7") && d.contains("pass 2"));
        assert!(d.contains("144 lock requests"));
        assert!(
            f.readout()
                .contains("8 callbacks, 8 in the first pass and 0")
        );
        let e = Shared::new(&fig("stripe-shared").set("pattern", "each"));
        assert!(e.draw().contains("file 15"));
        assert!(e.readout().contains("no callback"));
    }

    #[test]
    fn count_rates() {
        assert!((Count::rate_of(7, 16, 1) - 52.5).abs() < 1e-9);
        assert!((Count::rate_of(8, 16, 1) - 15.0).abs() < 1e-9);
        assert_eq!(Count::beats_seven(), 29);
        assert!((Count::rate_of(28, 16, 1) - 52.5).abs() < 1e-9);
        assert!((Count::rate_of(32, 16, 4) - 60.0).abs() < 1e-9);
        assert!((Count::rate_of(32, 16, 0) - 200.0).abs() < 1e-9);
        // One client: the link limits from 2 stripes on, busy or not.
        assert!((Count::rate_of(2, 1, 1) - 12.5).abs() < 1e-9);
        assert!((Count::rate_of(8, 1, 1) - 12.5).abs() < 1e-9);
    }

    #[test]
    fn slowed_is_reached_only_at_eight() {
        let goal = "slowed=1&busy=1&clients=16";
        let mut f = Count::new(&fig("stripe-count"));
        assert!(!f.reached(goal));
        for c in 1..=OSTS {
            f.act(&set("count", f64::from(c)));
            assert_eq!(f.reached(goal), c == 8, "{c}");
        }
        f.act(&set("count", 8.0));
        assert!(f.draw().contains("busy"));
        assert!(f.readout().contains("15 GB/s"));
        f.act(&set("clients", 1.0));
        assert!(!f.reached(goal));
        f.act(&choose("busy", 2));
        assert_eq!(f.busy, 4);
    }
}
