//! The memory bandwidth lesson: why a memory-bound loop stops gaining from
//! cores, and what decides where.
//!
//! Its figures: a socket's memory channels added up beside what scanning
//! cores ask for, a memory-bound loop's speed-up and efficiency against
//! cores, a two-socket machine whose pages were placed by first touch, and
//! a loading pipeline that runs at the pace of its slowest stage.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![bandwidth()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "bw-channels" => Box::new(Channels::new(spec)),
        "bw-saturate" => Box::new(Saturate::new(spec)),
        "bw-numa" => Box::new(Numa::new(spec)),
        "bw-pipeline" => Box::new(Pipeline::new(spec)),
        _ => return None,
    })
}

fn bandwidth() -> Lesson {
    Lesson::new("performance", "bandwidth", "Memory bandwidth and why more cores stop helping", 22)
        .summary("Work out a machine's memory bandwidth from its channels, predict the core count at which a memory-bound loop stops scaling, count the bytes a kernel really moves, place data on a two-socket machine so that every channel is used, and name the stage that limits a loading pipeline.")
        .text(
            "The roofline lesson gave every loop two ceilings: the machine's peak arithmetic rate, and the loop's arithmetic intensity × the **memory bandwidth** B, the bytes a second that memory can deliver. Under the second one a loop is memory-bound, and nothing done to its arithmetic helps. That lesson took B as a given number. This one takes it apart: where B comes from, why one core cannot draw all of it, why the cores of a socket have to share it, and what that means for a scan, a `DataLoader` and the road to a GPU.

B is set by wires. A memory module is connected to the processor by a **channel** with 64 data wires. A **transfer** puts one bit on each of them, so it moves 64 bits: 8 bytes. The name of a memory type is its number of transfers a second, in millions:

```
DDR4-3200:  3 200 million transfers a second × 8 bytes = 25.6 GB/s
DDR5-4800:  4 800 million transfers a second × 8 bytes = 38.4 GB/s
```

DDR stands for double data rate: one transfer on each edge of the clock, so DDR4-3200 runs on a clock of 1 600 MHz. A module's other name states the result in MB/s: a DDR4-3200 module is a PC4-25600.

This is a ceiling in the strict sense. However a loop is written, and however many cores run it, one channel hands over no more than this.",
        )
        .number(
            "channel",
            "A new laptop has DDR5-5600 memory. What is the most that one channel of it can carry, in GB/s? (1 GB = 10⁹ bytes.)",
            44.8,
            "GB/s",
            "5 600 million transfers a second × 8 bytes = 44 800 MB/s = 44.8 GB/s, and such a module is sold as PC5-44800.

The slip to avoid is the unit of a transfer. It moves 64 *bits*: 5 600 million × 64 = 358.4 Gbit/s, which is the same 44.8 GB/s. And 5.6 GB/s, from reading the name as MB/s, forgets that a transfer is 8 bytes and not one.",
        )
        .hint("The name is the number of transfers a second, in millions. How many bytes does one transfer move?")
        .text(
            "A processor has several channels and uses them side by side, so a socket's ceiling is the number of channels × the rate of one. Round figures for classes of machine (look up your own):

- A laptop or desktop processor has 2 channels: 2 × 25.6 = 51.2 GB/s with DDR4-3200, 2 × 44.8 = 89.6 GB/s with DDR5-5600.
- A server socket typically has 8, and 12 on recent ones: 8 × 25.6 = 204.8 GB/s with DDR4-3200, 12 × 38.4 = 460.8 GB/s with DDR5-4800.
- A two-socket server has that twice, with a catch that takes up the second half of this lesson.

That looks like plenty until you divide by the cores. A two-socket cluster node with 64 cores and 8 channels of DDR4-3200 on each socket has 409.6 GB/s for 128 cores: 3.2 GB/s a core when all of them scan memory.

Three things stand between the theoretical figure and a program.

**A channel with no module carries nothing.** A server with 8 channels and 4 modules has half its bandwidth, whatever the capacity of the modules: 256 GB as 8 × 32 GB scans twice as fast as 256 GB as 4 × 64 GB. `sudo dmidecode --type memory` lists every slot with the size and the speed of what is in it.

**The measured figure is lower.** The data wires are not busy in every cycle: memory needs a gap when it turns from reading to writing or from one module to another, and it stops now and then to refresh its cells. A careful measurement reaches about 80% of the theoretical figure on a well set up server.

**A virtual machine has a share.** Your two-core server is a guest on a large host. Its cores draw on the host's channels together with every other guest's, so its bandwidth is not something you can compute, and it is not the same at every hour.

Apple's laptops stretch the same formula. Their memory sits beside the processor on a much wider bus, and Apple quotes the result: 200 GB/s for the M1 Pro and 400 GB/s for the M1 Max. That is what 6 400 million transfers a second give on a bus 32 or 64 bytes wide: 204.8 and 409.6 GB/s. The GPU of the chip uses the same memory, which is why Apple calls it *unified*, and why such a laptop scans memory about as fast as a server socket. (The M1 Max's CPU cores alone were measured at about half of its 400; the GPU can use the rest.)",
        )
        .figure(
            fig("bw-channels"),
            "A socket's memory channels and what they can carry, beside what a number of cores ask for when each scans memory at 10 GB/s. It starts as a server that was delivered half full: 4 modules of DDR4-3200 in a socket with 8 channels, and 16 cores scanning. Fill the channels, then change the memory type.",
        )
        .goal(
            "feed",
            "24 cores each scan memory at 10 GB/s. Eight channels of DDR4-3200 cannot feed them. Switch to DDR5-4800, and feed them with the fewest channels that will do.",
            fig("bw-channels").set("channels", 8).set("cores", 24),
            "type=ddr5-4800&cores=24&fed=1&channels_max=7",
            "The cores ask for 24 × 10 = 240 GB/s. A channel of DDR5-4800 carries 38.4 GB/s, and 240 ÷ 38.4 = 6.25: six channels fall short at 230.4 GB/s, seven do it with 268.8 GB/s.

The eight channels of DDR4-3200 carry 204.8 GB/s, so the same 24 cores got 85% of what they asked for. To feed them, DDR4-3200 would need 240 ÷ 25.6 = 9.4, so 10 channels, which is more than that socket has.

Read the figure the other way round as well. On the full DDR4 socket, 204.8 ÷ 10 = 20.5: the 21st scanning core gets less than half of what it asks for, and the 22nd adds nothing at all. The next figure is about those cores.",
        )
        .hint("How many GB/s do the 24 cores ask for in all, and what does one channel of DDR5-4800 carry?")
        .text(
            "Why does one core not empty the channels by itself? A core fetches memory one cache line per miss, and it keeps only so many misses in flight: the cache-friendly data lesson put that at ten or more. Each miss takes the 100 ns or so that memory needs to answer. A core that keeps 16 misses in flight therefore pulls at most

```
16 lines × 64 bytes ÷ 100 ns = 10.24 GB/s
```

That is the order of size to expect. The prefetcher keeps more lines in flight than the loop alone would, so real cores do somewhat better: about 10 to 25 GB/s for one core, depending on the processor and its memory. It is still far below the 204.8 GB/s of the socket, so a memory-bound loop does gain from more cores at first: every core brings a queue of misses of its own.

The gain ends when the cores together ask for more than the channels carry. For n cores that each ask for d GB/s, on a socket that delivers B:

```
throughput = min(n × d, B)
speed-up   = min(n, B ÷ d)
efficiency = speed-up ÷ n
```

Below B ÷ d cores the loop scales like any other. Above it, every further core takes a share of a stream that no longer grows: the speed-up stays at B ÷ d, and the **efficiency**, the speed-up for each core you use, falls as 1 ÷ n. Nothing in the loop is serial, so this is not the ceiling of Amdahl's law. It is a second one, and it is often reached first.

A real machine rounds the corner: the last cores before the limit already add less than the first did. The corner of the model is where to expect the bend.

A compute-bound loop on the same machine keeps climbing, because its data stays in the caches and every core has caches of its own. That contrast is the test. A loop that stops gaining at 6 or 8 threads on a 32-core socket, while a compute-bound one goes on, has run out of memory bandwidth and not out of cores.",
        )
        .figure(
            fig("bw-saturate"),
            "A memory-bound loop on up to 64 cores, with a compute-bound loop dashed beside it. It starts with 4 cores that each ask for 12 GB/s, on a memory that delivers 100 GB/s. Add cores, and watch first the speed-up and then the efficiency.",
        )
        .goal(
            "half",
            "Each core asks for 12 GB/s and the memory delivers 100 GB/s. Find the smallest number of cores at which the efficiency is under 50%: where more than half of what you pay for is waiting.",
            fig("bw-saturate"),
            "demand=12&supply=100&eff_max=50&cores_max=17",
            "100 ÷ 12 = 8.33, so from 9 cores on the channels are full and the speed-up stays at 8.33×. The efficiency is then 8.33 ÷ n, which is under one half once n is above 2 × 8.33 = 16.67: at 16 cores it is 52.1%, and at 17 it is 49%.

On all 64 cores it is 13%. The run is no slower with 64 cores than with 9, but a cluster bills core-hours: the ninth core added a third of a core's work, and the 55 after it added nothing.

Now leave the machine alone and lower what one core asks for. At 3 GB/s a core, 32 cores still run at 100%. The loop that moves fewer bytes for the same work is the loop that scales. That was the roofline lesson's advice under the sloped roof (smaller types, fused loops, blocking), and this is its second reward.",
        )
        .hint("First find the speed-up at which the channels are full. The efficiency is that speed-up ÷ the cores.")
        .text(
            r#"B is a measured quantity, and the usual measurement is **STREAM**, a benchmark that John McCalpin wrote in the 1990s and that computing centres and vendors still quote. It runs four loops over `f64` arrays far larger than the caches, several times each, and reports the best rate of each in bytes a second:

```
copy:   c[i] = a[i]              16 bytes counted
scale:  b[i] = q * c[i]          16
add:    c[i] = a[i] + b[i]       24
triad:  a[i] = b[i] + q * c[i]   24
```

It counts 8 bytes for every array an iteration reads or writes. **Triad** is the one usually quoted: two reads, one write, and the multiply and add that the roofline lesson met in `axpy`.

The count leaves something out. A store to a line that is not in the cache cannot simply write. The core has to own the whole line, so it first *reads* the line from memory, changes 8 bytes of it, and writes the line back later. This is the **write-allocate** read. With it, one iteration of triad moves 8 bytes of `b`, 8 of `c`, 8 of `a` read for the write-allocate and 8 of `a` written: 32 bytes of traffic where STREAM counts 24. Copy moves 24 where 16 are counted.

When a loop overwrites whole lines, that read is waste, and processors have ways round it. x86 has **streaming stores** (non-temporal stores such as `movntpd`), which send whole lines to memory past the cache: the C library's `memcpy` and `memset` switch to them for large blocks, and published STREAM figures were often produced with them. Arm cores such as your server's notice a run of whole-line writes and stop fetching those lines by themselves. So before you turn a STREAM figure into traffic, ask how it was run.

The loop is short enough to write yourself:

```rust
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let n = 4_000_000; // three arrays of 32 MB each
    let (b, c) = (vec![1.0f64; n], vec![2.0f64; n]);
    let mut a = vec![0.5f64; n];
    let q = black_box(3.0);

    let mut best = f64::MAX;
    for _ in 0..10 {
        let start = Instant::now();
        for ((x, y), z) in a.iter_mut().zip(&b).zip(&c) {
            *x = y + q * z;
        }
        best = best.min(start.elapsed().as_secs_f64());
        black_box(&mut a);
    }
    let counted = 24.0 * n as f64;
    println!("triad: {:.1} GB/s as STREAM counts it", counted / best / 1e9);
}
```

```bash
rustc -O triad.rs && ./triad
```

On the shared server, runs of this program over one session printed anything from 11.8 to 24.5 GB/s. Take that spread as the result: it is what one virtual core was given at each moment, with other processes and other guests on the same channels, and not a property of the machine. Your numbers will differ from these and from each other. The lab measures it with care, on one thread and on all.

A second anchor needs no benchmark: one core copies a large block with `memcpy` at about 10 GB/s on a server. A stage of your pipeline that moves a few hundred MB/s is not waiting for memory."#,
        )
        .number(
            "triad",
            "A socket's memory moves 40 GB/s in all. A triad `a[i] = b[i] + q * c[i]` over `f64` arrays runs on enough cores to use every byte of that, with ordinary stores, so every write first reads its line. How many million iterations a second does it complete?",
            1250.0,
            "million a second",
            "Each iteration moves 32 bytes: 8 from `b`, 8 from `c`, 8 read from `a` for the write-allocate and 8 written to `a`. 40 × 10⁹ ÷ 32 = 1 250 million iterations a second.

STREAM would count 24 bytes for each of them and report 1 250 million × 24 = 30 GB/s: three quarters of what the wires carried.

With streaming stores the same 40 GB/s serve 40 × 10⁹ ÷ 24 = 1 667 million iterations, a third more work from the same memory, and STREAM reports the whole 40. No other factor in this lesson is that large and costs no hardware.

The tempting answer is that 1 667 million, which forgets the read that a write causes. And 5 000 million, from 40 ÷ 8, counts one array of the three.",
        )
        .hint("Count the bytes one iteration moves between memory and the core, the hidden read of `a` included.")
        .text(
            "A server with two sockets has two sets of channels, and the modules on each belong to that socket: 2 × 204.8 = 409.6 GB/s on paper. A socket with its memory is a **NUMA node**. A core can use the other node's memory as well, but those bytes come off the other socket's channels and then cross the **link** between the sockets, which carries less than the channels do.

So the 409.6 GB/s exist only when each socket's cores work on memory of their own node. Where a page lands is decided by **first touch**, which is demand paging seen from a second socket. The Linux course's lesson on virtual memory showed that an allocation hands out addresses only, and that a page gets its frame at the first access, in a page fault. On a NUMA machine the kernel takes that frame from the node of the core on which the faulting thread is running. Not the thread that allocated: the thread that first *wrote*.

`lscpu` shows how a machine is built. On your server its list contains:

```
Socket(s):                               1
NUMA node(s):                            1
NUMA node0 CPU(s):                       0,1
```

One node, so nothing there can be remote. `numactl --hardware` says more (`sudo apt install numactl`). On a two-socket server with 16 cores to a socket it prints something like this:

```
available: 2 nodes (0-1)
node 0 cpus: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15
node 0 size: 128740 MB
node 0 free: 121066 MB
node 1 cpus: 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31
node 1 size: 129017 MB
node 1 free: 125532 MB
node distances:
node   0   1
  0:  10  21
  1:  21  10
```

The distances come from a table in the firmware: 10 means local, and 21 says that node 1's memory is about twice as far from node 0's cores. Read them as a ranking, not as a measurement.

The next figure is a two-socket machine as a bandwidth model, in round numbers: the channels of each node deliver 100 GB/s, the link carries 40 GB/s in each direction, and each socket has enough cores to ask for more than it can get.",
        )
        .figure(
            fig("bw-numa"),
            "Two sockets, each with a memory node of its own. The strip on top is one large array, page by page, marked with the node that holds each page. It starts the way most programs run: one thread wrote the array first, and then workers on both sockets read it. Change who placed the pages and where the workers are pinned, and follow the GB/s.",
        )
        .goal(
            "worst",
            "Predict first: which placement gets the least out of this machine? Then set it.",
            fig("bw-numa"),
            "worst=1",
            "One thread on socket 0 wrote the pages, and the workers are pinned to socket 1. Every byte crosses the link, so its 40 GB/s is all the workers get: a fifth of the machine's 200 GB/s, and less than half of what one socket gives when it is left alone.

It looks contrived and it happens. A job script binds the workers to the second socket after the main thread did its set-up on the first. Or a scheduler hands a job its cores on one socket after the data was read in on the other.

The runner-up is more common in code that tried. The array was initialised in parallel, but the work loop hands the parts out in another order, so each socket works on the half that the other one placed. Everything is remote, in both directions: 2 × 40 = 80 GB/s.

With the array on one node and workers on both it is 100 GB/s, of which 40 cross the link. Node 0's channels are the only source, and the cores waiting on the far side add nothing to the total.",
        )
        .hint("What is the narrowest thing in the drawing, and how do you make every byte pass through it?")
        .goal(
            "full",
            "Workers on both sockets get 100 GB/s here. Bring the machine to the full 200 GB/s it has.",
            fig("bw-numa"),
            "work=both&total=200",
            "Let each worker write its own part first, pinned where it will work later, and keep the same split in the work loop. First touch then puts each half on the node of the socket that uses it. Nothing crosses the link and both sets of channels run full: 100 + 100 = 200 GB/s. Moving the workers cannot do it: one node's channels give 100 GB/s, whichever socket you choose.

If you cannot change the program, change its launch: `numactl --interleave=all ./prog` deals the pages out to the nodes in turn. Every worker then finds half its pages local and half remote, and the link's 40 GB/s caps the remote half: 80 GB/s for each socket, 160 GB/s in all. That is less than the best and well above the 100 GB/s you started from, without a line of code.

For workers on one socket only, interleaving is a loss: 80 GB/s against the 100 GB/s they have locally.",
        )
        .hint("The channels of both nodes must be busy and the link idle. Who has to write a page for it to land beside its reader?")
        .text(
            r#"The commands that set a placement and show it:

```bash
numactl --cpunodebind=0 --membind=0 ./prog
```

runs `prog` on the cores of node 0 with memory from node 0 only: one socket's worth, all of it local. It is the right launch for a program that fits in one socket, and for a benchmark that has to be repeatable.

```bash
numactl --interleave=all ./prog
```

spreads the pages over the nodes in turn: the repair at launch for a program that initialises with one thread.

```bash
taskset -c 0-15 ./prog
```

binds to a list of cores, as in the Linux course's lesson on processes. It says nothing about memory, but first touch follows the cores.

`numastat -p <pid>` (it comes with `numactl`) shows how many MB of a running process lie on each node: check a placement, do not assume it. The kernel's own counters need no package. On your server, `cat /sys/devices/system/node/node0/numastat` printed:

```
numa_hit 2226313116
numa_miss 0
numa_foreign 0
interleave_hit 97
local_node 2226155267
other_node 0
```

`numa_miss` counts pages that were wanted from another node and had to be taken from this one, and `other_node` counts pages handed to a thread that was running on another node. Both are zero where there is one node. Mind what they count: allocations. The trap in the figure, pages written on one socket and read from the other, leaves no trace in them. It shows in `numastat -p`, as a process whose memory lies on one node while its threads run on both.

Programs built on OpenMP, which includes many numerical libraries, take their pinning from the environment:

```bash
OMP_NUM_THREADS=16 OMP_PLACES=cores OMP_PROC_BIND=spread ./prog
```

`OMP_PLACES=cores` makes every core one place, and `OMP_PROC_BIND` keeps each thread on its place. `spread` spaces the threads out over the machine, so 16 threads on 32 cores use both sockets and both sets of channels; `close` packs them onto neighbouring cores, on one socket.

In your own Rust, first touch is in your hands, and the detail is the allocation:

```rust
use std::thread;

fn main() {
    let n = 13_107_200; // 100 MiB of f64
    let threads = 2;

    let mut a = vec![0.0f64; n];
    let chunk = n.div_ceil(threads);
    thread::scope(|s| {
        for part in a.chunks_mut(chunk) {
            s.spawn(move || part.fill(1.0));
        }
    });
    println!("{}", a[n / 2]);
}
```

`vec![0.0; n]` asks the allocator for zeroed memory. For a block this large that is fresh pages from the kernel, which are zero already, so nothing is written and nothing is placed. With a line added after each step that prints `VmRSS` from `/proc/self/status`, the program showed 1 MiB resident at the start on your server, still 1 MiB after the `vec!`, and 105 MiB after the threads: the pages came into being under the threads that will use them. `vec![1.0; n]` would have written every page from the main thread, onto its node.

The scoped threads are not pinned, so the scheduler may still move them: bind the process with `numactl` or `taskset`, or pin each thread with the `sched_setaffinity` system call. Linux can also migrate pages towards the threads that use them (automatic NUMA balancing), but it does so slowly. Do not plan on it.

Last, **hyperthreads**, the two hardware threads of one core, add no bandwidth. They share the core's caches and its queue of misses, and the channels were shared already. `lscpu` shows them as `Thread(s) per core: 2`. For a memory-bound loop, count cores."#,
        )
        .multi(
            "more",
            "A scan over a large `f64` array runs on all 32 cores of one socket and is memory-bound. The socket has 8 channels, and 4 of them hold a module. Which of these changes raise the number of values it scans in a second?",
            &[
                "Put modules in the four empty channels",
                "Switch on hyper-threading and run 64 threads",
                "Store the values as `f32`",
                "Move to a processor with a higher clock frequency and the same memory",
                "Add a second socket with modules of its own, and let its cores first-touch and scan half of the array",
            ],
            &[0, 2, 4],
            "Three of them, and each either adds wires or moves fewer bytes.

Filling the empty channels doubles what the socket can carry: 8 × 25.6 = 204.8 GB/s where it had 102.4 with DDR4-3200. Storing `f32` leaves the GB/s as they are and halves the bytes in a value, so twice as many values pass. A second socket brings channels of its own, and they count because its half of the array lies on its own node.

Hyper-threading adds threads to cores that are already waiting for bytes. A higher clock frequency makes the cores wait faster. Both would help a compute-bound loop, and that is the trap: they are the first things people reach for, and on a memory-bound loop they change nothing you can measure.",
        )
        .text(
            "For data work this means that the stages of a job scale by different laws, and that a stage's speed in GB/s tells you which law it obeys.

A scan of an uncompressed column that is already in memory (a filter, a sum, a NumPy reduction over an array larger than the caches) does a few cycles of work for each value and runs at the speed of memory: 10 GB/s or so on one core. It is **bandwidth-bound**. It gains from cores until the channels are full, and its floor is bytes ÷ B in any engine.

Decoding is another kind of work. Reading Parquet means decompressing pages with Snappy or Zstandard and undoing the dictionary and run-length encodings: tens to hundreds of cycles for each value, and an output of a few hundred MB/s to a GB/s or two for each core, depending on the codec and the data. That is far below what a core can pull from memory, so decoding is **CPU-bound**: the channels are nowhere near full, and it scales with cores almost to the last one.

One query can hold both. The scan over decoded data stops gaining at 8 threads, and the decoding in front of it gains up to 64. Give a query engine such as DuckDB or Polars more threads, and it speeds up the second and not the first.

A PyTorch `DataLoader` with `num_workers=32` obeys the same rules. Each worker is a process that reads, decodes and augments samples. If decoding is the limit, 32 workers on 16 cores do the work of 16. If the storage is the limit, they deliver what the storage delivers. If the samples are ready-made tensors that the workers only copy, the workers are memory-bound and stop at the bandwidth. In none of the three does 32 workers mean 32 times.",
        )
        .about(
            "scan",
            "A column of 64 GB is in memory, and a memory-bound scan of it runs on enough cores to fill the channels. At the theoretical bandwidth, how many seconds does one pass take on a desktop with 2 channels of DDR4-3200?",
            1.25,
            0.01,
            "s",
            "Two channels carry 2 × 25.6 = 51.2 GB/s, and 64 ÷ 51.2 = 1.25 s.

On a server socket with all 8 channels filled it is 64 ÷ 204.8 = 0.3125 s: four times faster from the channel count alone, with the same kind of memory and whatever the cores are. A real pass takes about a quarter longer on either machine, because a measured bandwidth is 80% or so of the theoretical one.

And the cheapest speed-up is on neither machine. The same column as `f32` is 32 GB, and takes half the time on both.",
        )
        .hint("Bytes ÷ bandwidth. What do two channels carry together?")
        .text(
            "The last stretch of the road to a GPU is a set of wires too, and the same arithmetic prices it. A graphics card sits in a **PCIe** slot with 16 **lanes**. A lane of PCIe 4.0 carries 16 Gbit/s, of which 128 bits in every 130 are payload:

```
16 lanes × 16 Gbit/s × 128 ÷ 130 ÷ 8 bits = 31.5 GB/s
```

A lane of PCIe 3.0 carries 8 Gbit/s, which makes 15.75 GB/s for the 16, and a lane of PCIe 5.0 carries 32, which makes 63 GB/s. A card in a slot that is wired with 8 lanes gets half. These are ceilings: packet headers take their share, and a measured copy from pinned memory reaches about 80% of them. To see what a card negotiated (run it while the card is busy, since an idle card lowers its link to save power):

```bash
nvidia-smi --query-gpu=pcie.link.gen.current,pcie.link.width.current --format=csv
```

To use the link fully, the bytes have to leave from **pinned** memory: pages that the kernel has promised not to move or swap out, so that the driver can give their physical addresses to the card, which then fetches the bytes itself. A tensor in ordinary memory is first copied by the CPU into a pinned buffer: one more pass through the host's memory, at `memcpy` speed, on one core. `DataLoader(pin_memory=True)` does that copy ahead of time: a thread in the main process copies each finished batch into pinned memory while the GPU is busy with the last one, and `.to(device, non_blocking=True)` then lets the transfer run while Python goes on. The pass through memory still happens. It is just off the critical path.

On the card, the GPU has memory of its own with a bandwidth of another order: NVIDIA's data sheet for the A100 with 40 GB gives 1 555 GB/s, about fifty times the link that feeds it. That ratio is behind the first rule of GPU work: carry the data across once, and keep it there.

The same ratio exists inside the CPU, and it closes the circle with the lesson on loop order and blocking. The ceiling of this lesson belongs to main memory. A core that performs two 32-byte loads in a cycle at 3 GHz reads 2 × 32 × 3 × 10⁹ = 192 GB/s from its L1 cache, and every core has an L1 of its own, so that figure grows with the cores where the channels do not. A blocked algorithm, which works on tiles that stay in the cache, draws on the channels once for each tile and on the cache many times. It is not under this lesson's ceiling, and that is why the matrix multiply at the end of this course scales with cores when a plain scan cannot.",
        )
        .about(
            "link",
            "A training job sends each image to the GPU as a `float32` tensor of 3 × 224 × 224 values. About how many thousand images a second can cross a PCIe 4.0 link of 16 lanes, at 31.5 GB/s?",
            52.3,
            0.5,
            "thousand a second",
            "3 × 224 × 224 = 150 528 values of 4 bytes are 602 112 bytes for one image, and 31.5 × 10⁹ ÷ 602 112 ≈ 52 300 images a second.

A fast GPU trains a ResNet-50 at a few thousand images a second, so this link is not what holds a vision model back. Whatever does is further up the pipeline, and the next figure finds it.

Sent as `uint8`, one byte for each value, and converted to `float32` on the GPU, the same link carries four times as many: about 209 000.",
        )
        .hint("First the bytes in one image: values × 4. Then bytes a second ÷ bytes an image.")
        .figure(
            fig("bw-pipeline"),
            "A loading pipeline as three stages in a row, on a machine with 16 cores and a memory that moves 80 GB/s: the storage, the DataLoader's workers, and the copy to the GPU. A bar is what that stage could pass on by itself, in samples a second, on a scale where each mark is ten times the last. The slowest stage sets the pace. It starts with JPEG files on a network disk that delivers 0.1 GB/s, and 4 workers. Add workers, and watch which stage takes over as the limit.",
        )
        .goal(
            "copylimit",
            "Make the copy to the GPU the one stage that limits this pipeline.",
            fig("bw-pipeline"),
            "limit=copy",
            "With JPEG files it cannot be done on this machine. A worker decodes and augments about 100 images a second, so 16 cores manage 1 600, and the narrowest link here carries 13 082 `float32` images a second. Decoding is CPU-bound and stays the limit, which is why real pipelines add cores or move the decoding to the GPU long before anybody asks about the link.

The copy becomes the limit only when nothing is left to decode: tensors stored ready-made, storage that delivers 10 GB/s or more, at least 4 workers, and a link of 8 lanes of PCIe 3.0. Then the workers can pass on 16 608 tensors a second, and the link carries 13 082.

Watch the workers on the way. A worker that only copies passes on 2.5 GB/s in this model: a sample is copied about four times between the page cache and pinned memory, and one core copies about 10 GB/s. Every copy reads and writes each byte (a large `memcpy` uses streaming stores, so count no write-allocate read), so on a memory that moves 80 GB/s all the workers together pass on 80 ÷ (4 × 2) = 10 GB/s. The fourth worker is the last that adds anything: 16 cores, and the stage stops at 4 workers. That stage is memory-bound, and it is this lesson once more, inside a DataLoader.

The rates of the model are round numbers for a kind of machine, not measurements of yours. The method is what carries over: express every stage in samples a second, and work on the smallest.",
        )
        .hint("Try it with JPEG files first: how many can 16 cores decode in a second, and what does the narrowest link carry? Then change what a sample is.")
        .text(
            "**What you can do now**

- Work out the theoretical bandwidth of a channel and of a socket from the memory type and the channels in use, and say why a half-filled server is half as fast.
- Predict the core count at which a memory-bound loop stops scaling, and its efficiency beyond it.
- Count the bytes a kernel moves, the write-allocate read included, and turn a bandwidth into iterations a second or a scan time.
- Read a machine's NUMA layout, place data by first touch with the threads that use it, and repair a placement at launch with `numactl`.
- Tell a bandwidth-bound stage from a CPU-bound one, and find the stage that limits a loading pipeline, the PCIe link included.

Next: false sharing and other parallel surprises.",
        )
}

// Helpers.

/// `value` to at most `places` decimals, with no trailing zeros.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// Tenths of a GB/s as they are written: 2 048 is "204.8", 1 000 is "100".
fn tenths(value: u32) -> String {
    if value.is_multiple_of(10) {
        (value / 10).to_string()
    } else {
        format!("{}.{}", value / 10, value % 10)
    }
}

/// A whole count with its thousands apart: "13 082".
fn whole_count(value: f64) -> String {
    grouped(value.max(0.0).round() as u128)
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// A parameter as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: u32, (min, max): (u32, u32)) -> u32 {
    u32::try_from(
        spec.whole(name, i64::from(default))
            .clamp(i64::from(min), i64::from(max)),
    )
    .unwrap_or(default)
}

/// Whether `value` is the number `want` names, to one part in a thousand.
fn near(value: f64, want: &str) -> bool {
    want.parse::<f64>()
        .is_ok_and(|want| (value - want).abs() <= want.abs().max(1.0) * 1e-3)
}

/// What one memory channel carries at most, in GB/s, at `transfers`
/// million transfers a second: each moves 64 bits, 8 bytes.
pub fn channel_gbs(transfers: u32) -> f64 {
    f64::from(transfers) * 8.0 / 1000.0
}

/// What a PCIe link of `lanes` lanes carries, in GB/s, when a lane signals
/// `gbit` Gbit/s and 128 bits in every 130 are payload (PCIe 3.0 and
/// later).
pub fn link_gbs(lanes: u32, gbit: u32) -> f64 {
    f64::from(lanes * gbit) * 128.0 / 130.0 / 8.0
}

/// The speed-up of a memory-bound loop on `cores` cores that each ask for
/// `demand` GB/s of a memory that delivers `supply` GB/s: the cores, until
/// the channels are full.
pub fn speedup(cores: u32, demand: f64, supply: f64) -> f64 {
    f64::from(cores).min(supply / demand)
}

// A socket's channels, added up.

/// A socket's memory channels and what they can carry, beside what cores
/// that scan memory ask for.
#[derive(Clone, Debug)]
pub struct Channels {
    /// Which of [`Channels::TYPES`] the memory is.
    kind: usize,
    /// The channels with a module in them.
    channels: u32,
    /// The cores scanning.
    cores: u32,
}

impl Channels {
    /// A memory type, with its transfers a second in millions.
    const TYPES: [(&'static str, u32); 4] = [
        ("DDR4-2400", 2400),
        ("DDR4-3200", 3200),
        ("DDR5-4800", 4800),
        ("DDR5-6400", 6400),
    ];
    /// The channels drawn: as many as a recent server socket has.
    const SLOTS: u32 = 12;
    const CORES: u32 = 64;
    /// What one scanning core asks for, in GB/s.
    const ASK: u32 = 10;
    /// The right end of the scale, in tenths of a GB/s.
    const SCALE: u32 = 6400;

    /// `type` is the memory's name, `channels` how many are in use and
    /// `cores` how many scan.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = spec.text("type", "DDR4-3200");
        Self {
            kind: Self::TYPES
                .iter()
                .position(|(known, _)| known.eq_ignore_ascii_case(name))
                .unwrap_or(1),
            channels: whole(spec, "channels", 4, (1, Self::SLOTS)),
            cores: whole(spec, "cores", 16, (1, Self::CORES)),
        }
    }

    fn name(&self) -> &'static str {
        Self::TYPES[self.kind].0
    }

    /// Millions of transfers a second.
    fn transfers(&self) -> u32 {
        Self::TYPES[self.kind].1
    }

    /// What one channel carries, in tenths of a GB/s (whole for every
    /// type here, so the sums below are exact).
    fn each(&self) -> u32 {
        (channel_gbs(self.transfers()) * 10.0).round() as u32
    }

    /// What the channels in use carry together, in tenths of a GB/s.
    pub fn supply(&self) -> u32 {
        self.channels * self.each()
    }

    /// What the cores ask for, in tenths of a GB/s.
    pub fn asked(&self) -> u32 {
        self.cores * Self::ASK * 10
    }

    /// Whether the channels can carry all that the cores ask for.
    pub fn fed(&self) -> bool {
        self.supply() >= self.asked()
    }

    /// The share of what they ask for that the cores get, in percent.
    fn share(&self) -> u32 {
        (100.0 * f64::from(self.supply().min(self.asked())) / f64::from(self.asked())).round()
            as u32
    }

    /// "16 cores scanning at 10 GB/s each ask for 160 GB/s".
    fn asking(&self) -> String {
        if self.cores == 1 {
            format!(
                "1 core scanning at {} GB/s asks for {} GB/s",
                Self::ASK,
                tenths(self.asked())
            )
        } else {
            format!(
                "{} cores scanning at {} GB/s each ask for {} GB/s",
                self.cores,
                Self::ASK,
                tenths(self.asked())
            )
        }
    }
}

impl Figure for Channels {
    fn size(&self) -> (u32, u32) {
        (400, 218)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let each = self.each();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "Memory channels: {} in use, each {}",
                self.channels,
                self.name()
            ),
        );
        for slot in 0..Self::SLOTS {
            let x = 8.0 + 32.0 * f64::from(slot);
            let used = slot < self.channels;
            svg.rect(
                (x, 20.0, 30.0, 26.0),
                3.0,
                if used { "lf-c1" } else { "lf-box" },
            );
            if used {
                svg.text((x + 15.0, 37.0), "lf-mid lf-small", &tenths(each));
            } else {
                svg.text((x + 15.0, 37.0), "lf-mid lf-small lf-muted", "0");
            }
        }
        svg.text(
            (200.0, 68.0),
            "lf-mid lf-big",
            &format!(
                "{} × {} GB/s = {} GB/s",
                self.channels,
                tenths(each),
                tenths(self.supply())
            ),
        );
        svg.text(
            (200.0, 86.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "one channel: {} million transfers a second × 8 bytes",
                grouped(u128::from(self.transfers()))
            ),
        );

        // What the channels carry and what the cores ask for, on one scale.
        let x = |value: u32| 8.0 + f64::from(value) * 384.0 / f64::from(Self::SCALE);
        svg.text(
            (8.0, 108.0),
            "lf-small lf-bold",
            &format!("The channels can carry {} GB/s", tenths(self.supply())),
        );
        for channel in 0..self.channels {
            let from = x(channel * each);
            svg.rect(
                (from, 114.0, x((channel + 1) * each) - from - 1.0, 14.0),
                2.0,
                "lf-c1",
            );
        }
        svg.text((8.0, 148.0), "lf-small lf-bold", &self.asking());
        let (supply, asked) = (self.supply(), self.asked());
        let got = supply.min(asked);
        svg.rect((8.0, 154.0, x(got) - 8.0, 14.0), 2.0, "lf-c3");
        if asked > supply {
            svg.rect(
                (x(supply), 154.0, x(asked) - x(supply), 14.0),
                2.0,
                "lf-fill-bad",
            );
        }
        for mark in 0..=4u32 {
            let value = mark * Self::SCALE / 4;
            let at = x(value);
            svg.line((at, 171.0), (at, 175.0), "lf-rule");
            let (class, label) = match mark {
                0 => ("lf-tiny lf-muted", "0".to_owned()),
                4 => ("lf-end lf-tiny lf-muted", format!("{} GB/s", tenths(value))),
                _ => ("lf-mid lf-tiny lf-muted", tenths(value)),
            };
            svg.text((at, 187.0), class, &label);
        }
        let (class, verdict) = if self.fed() {
            (
                "lf-good",
                format!(
                    "The channels can feed them, with {} GB/s to spare.",
                    tenths(supply - asked)
                ),
            )
        } else {
            (
                "lf-bad",
                format!(
                    "The cores get {} of the {} GB/s they ask for: {}%.",
                    tenths(supply),
                    tenths(asked),
                    self.share()
                ),
            )
        };
        svg.text(
            (200.0, 208.0),
            &format!("lf-mid lf-small lf-bold {class}"),
            &verdict,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = Self::TYPES.iter().map(|(name, _)| *name).collect();
        vec![
            pick("type", "Memory type", &names, self.kind),
            slider(
                "channels",
                "Channels in use",
                (1.0, f64::from(Self::SLOTS), 1.0),
                f64::from(self.channels),
                counted(self.channels as usize, "channel", "channels"),
            ),
            slider(
                "cores",
                "Cores scanning",
                (1.0, f64::from(Self::CORES), 1.0),
                f64::from(self.cores),
                counted(self.cores as usize, "core", "cores"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("type") {
            self.kind = option.min(Self::TYPES.len() - 1);
        }
        if let Some(value) = action.set("channels") {
            self.channels = stop(value, 1, Self::SLOTS);
        }
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 1, Self::CORES);
        }
    }

    fn readout(&self) -> String {
        let carry = format!(
            "{} of {} can carry {} × {} = {} GB/s at most",
            counted(self.channels as usize, "channel", "channels"),
            self.name(),
            self.channels,
            tenths(self.each()),
            tenths(self.supply())
        );
        if self.fed() {
            format!(
                "{carry}; {}, so the channels can feed them with {} GB/s to spare.",
                self.asking(),
                tenths(self.supply() - self.asked())
            )
        } else {
            format!(
                "{carry}; {}, so they get {}% of what they ask for.",
                self.asking(),
                self.share()
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "type" => want.eq_ignore_ascii_case(self.name()),
            "channels" => want.parse() == Ok(self.channels),
            "channels_max" => want.parse::<u32>().is_ok_and(|most| self.channels <= most),
            "cores" => want.parse() == Ok(self.cores),
            "fed" => (want == "1") == self.fed(),
            "gbs" => near(f64::from(self.supply()) / 10.0, want),
            _ => false,
        })
    }
}

// A memory-bound loop against the cores it runs on.

/// A memory-bound loop on a number of cores that share one memory.
#[derive(Clone, Debug)]
pub struct Saturate {
    cores: u32,
    /// What one core asks for, in GB/s.
    demand: u32,
    /// What the memory delivers to all of them, in GB/s.
    supply: u32,
}

impl Saturate {
    const CORES: u32 = 64;
    const DEMAND: (u32, u32) = (1, 20);
    const SUPPLY: (u32, u32) = (20, 400);

    /// `cores` run the loop, each asks for `demand` GB/s, and the memory
    /// delivers `supply` GB/s.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            cores: whole(spec, "cores", 4, (1, Self::CORES)),
            demand: whole(spec, "demand", 12, Self::DEMAND),
            supply: whole(spec, "supply", 100, Self::SUPPLY) / 10 * 10,
        }
    }

    /// The speed-up at which the channels are full: B ÷ d.
    fn limit(&self) -> f64 {
        f64::from(self.supply) / f64::from(self.demand)
    }

    /// The fewest cores that ask for all the memory delivers.
    pub fn knee(&self) -> u32 {
        self.supply.div_ceil(self.demand)
    }

    fn asked(&self) -> u32 {
        self.cores * self.demand
    }

    /// Whether the cores ask for all the memory delivers, or more.
    pub fn full(&self) -> bool {
        self.asked() >= self.supply
    }

    pub fn speedup(&self) -> f64 {
        speedup(self.cores, f64::from(self.demand), f64::from(self.supply))
    }

    /// The speed-up for each core, in percent.
    pub fn efficiency(&self) -> f64 {
        100.0 * self.speedup() / f64::from(self.cores)
    }

    fn many(&self) -> String {
        counted(self.cores as usize, "core", "cores")
    }
}

impl Figure for Saturate {
    fn size(&self) -> (u32, u32) {
        (400, 314)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let most = f64::from(Self::CORES);
        let x = |cores: f64| 36.0 + cores * 5.5;
        let y = |times: f64| 204.0 - times * 2.5;
        svg.text((8.0, 13.0), "lf-small lf-bold", "Speed-up against cores");
        svg.text(
            (8.0, 30.0),
            "lf-small lf-muted",
            "dashed: a compute-bound loop",
        );
        svg.text(
            (392.0, 30.0),
            "lf-end lf-small lf-accent",
            "solid: this loop, memory-bound",
        );
        // The axes, with a mark every 16.
        svg.line((x(0.0), y(0.0)), (x(most), y(0.0)), "lf-line lf-thin");
        svg.line((x(0.0), y(0.0)), (x(0.0), y(most)), "lf-line lf-thin");
        for mark in [16.0, 32.0, 48.0, 64.0] {
            svg.line((x(mark), y(0.0)), (x(mark), y(0.0) + 4.0), "lf-rule");
            svg.line((x(0.0) - 4.0, y(mark)), (x(most), y(mark)), "lf-rule");
            if mark < most {
                svg.text((x(mark), 218.0), "lf-mid lf-tiny lf-muted", &tidy(mark, 0));
            } else {
                svg.text((x(mark), 218.0), "lf-end lf-tiny lf-muted", "64 cores");
            }
            svg.text(
                (x(0.0) - 6.0, y(mark) + 3.0),
                "lf-end lf-tiny lf-muted",
                &format!("{}×", tidy(mark, 0)),
            );
        }
        // Every core counts for a compute-bound loop.
        svg.line(
            (x(0.0), y(0.0)),
            (x(most), y(most)),
            "lf-line lf-thin lf-dash",
        );
        // This loop: the cores, until the channels are full.
        let limit = self.limit().min(most);
        let mut path = format!(
            "M{:.1} {:.1} L{:.1} {:.1}",
            x(0.0),
            y(0.0),
            x(limit),
            y(limit)
        );
        if limit < most {
            let _ = write!(path, " L{:.1} {:.1}", x(most), y(limit));
            svg.line((x(limit), y(limit)), (x(limit), y(0.0)), "lf-rule lf-dash");
        }
        svg.path(&path, "lf-none lf-accent-line");
        let (cores, times) = (f64::from(self.cores), self.speedup());
        svg.line(
            (x(cores), y(times)),
            (x(cores), y(0.0)),
            "lf-accent-line lf-thin",
        );
        svg.circle((x(cores), y(times)), 4.5, "lf-on");

        let delivered = self.asked().min(self.supply);
        svg.text(
            (8.0, 240.0),
            "lf-small",
            &format!(
                "Asked: {} × {} = {} GB/s. Delivered: {} GB/s.",
                self.cores,
                self.demand,
                self.asked(),
                delivered
            ),
        );
        svg.text(
            (8.0, 257.0),
            "lf-small lf-muted",
            &format!(
                "The channels are full at {} ÷ {} = {} cores.",
                self.supply,
                self.demand,
                tidy(self.limit(), 2)
            ),
        );
        let share = self.efficiency();
        let class = if share >= 90.0 {
            "good"
        } else if share >= 50.0 {
            "warn"
        } else {
            "bad"
        };
        svg.text(
            (8.0, 277.0),
            &format!("lf-bold lf-{class}"),
            &format!(
                "Speed-up {}× on {}: efficiency {}%",
                tidy(times, 2),
                self.many(),
                tidy(share, 1)
            ),
        );
        // The efficiency as a bar, with a mark at one half.
        svg.rect((8.0, 284.0, 384.0, 12.0), 3.0, "lf-box");
        svg.rect(
            (8.0, 284.0, 384.0 * share / 100.0, 12.0),
            3.0,
            &format!("lf-fill-{class}"),
        );
        svg.line((200.0, 284.0), (200.0, 299.0), "lf-line lf-thin");
        svg.text((8.0, 309.0), "lf-tiny lf-muted", "0%");
        svg.text((200.0, 309.0), "lf-mid lf-tiny lf-muted", "50%");
        svg.text((392.0, 309.0), "lf-end lf-tiny lf-muted", "100%");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cores",
                "Cores",
                (1.0, f64::from(Self::CORES), 1.0),
                f64::from(self.cores),
                self.many(),
            ),
            slider(
                "demand",
                "One core asks for",
                (f64::from(Self::DEMAND.0), f64::from(Self::DEMAND.1), 1.0),
                f64::from(self.demand),
                format!("{} GB/s", self.demand),
            ),
            slider(
                "supply",
                "The memory delivers",
                (f64::from(Self::SUPPLY.0), f64::from(Self::SUPPLY.1), 10.0),
                f64::from(self.supply),
                format!("{} GB/s", self.supply),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("cores") {
            self.cores = stop(value, 1, Self::CORES);
        }
        if let Some(value) = action.set("demand") {
            self.demand = stop(value, Self::DEMAND.0, Self::DEMAND.1);
        }
        if let Some(value) = action.set("supply") {
            self.supply = stop(value / 10.0, Self::SUPPLY.0 / 10, Self::SUPPLY.1 / 10) * 10;
        }
    }

    fn readout(&self) -> String {
        let asking = if self.cores == 1 {
            format!("1 core asks for {} GB/s", self.demand)
        } else {
            format!(
                "{} cores that each ask for {} GB/s ask for {} GB/s",
                self.cores,
                self.demand,
                self.asked()
            )
        };
        let knee = counted(self.knee() as usize, "core", "cores");
        if self.full() {
            format!(
                "{asking} and the memory delivers {} GB/s, so the speed-up is {}× and the efficiency {}%: the channels are full from {knee} on.",
                self.supply,
                tidy(self.speedup(), 2),
                tidy(self.efficiency(), 1)
            )
        } else {
            format!(
                "{asking} of the {} GB/s the memory delivers, so the speed-up is the ideal {}× and the efficiency 100%: the channels fill at {knee}.",
                self.supply,
                tidy(self.speedup(), 2)
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "cores" => want.parse() == Ok(self.cores),
            "cores_max" => want.parse::<u32>().is_ok_and(|most| self.cores <= most),
            "cores_min" => want.parse::<u32>().is_ok_and(|least| self.cores >= least),
            "demand" => want.parse() == Ok(self.demand),
            "supply" => want.parse() == Ok(self.supply),
            "eff_max" => want
                .parse::<f64>()
                .is_ok_and(|most| self.efficiency() < most),
            "eff_min" => want
                .parse::<f64>()
                .is_ok_and(|least| self.efficiency() >= least),
            "full" => (want == "1") == self.full(),
            _ => false,
        })
    }
}

// Two sockets, and where first touch put the pages.

/// What each of two sockets' workers get, in GB/s, when `share[s][n]` is
/// the part of socket `s`'s data that lies on node `n`, a node's channels
/// deliver `node` GB/s and the link carries `link` GB/s each way.
///
/// The rates of the sockets that have workers rise together until a limit
/// is met; whoever draws on that limit stops there, and the rest go on.
pub fn fair(share: [[f64; 2]; 2], active: [bool; 2], node: f64, link: f64) -> [f64; 2] {
    // Each limit: what one GB/s of each socket's workers takes of it, and
    // its size. Two sets of channels, and the link in its two directions.
    let limits = [
        ([share[0][0], share[1][0]], node),
        ([share[0][1], share[1][1]], node),
        ([share[0][1], 0.0], link),
        ([0.0, share[1][0]], link),
    ];
    let used = |takes: &[f64; 2], rate: &[f64; 2]| takes[0] * rate[0] + takes[1] * rate[1];
    let mut rate = [0.0; 2];
    let mut growing = active;
    while growing[0] || growing[1] {
        let mut step = f64::INFINITY;
        for (takes, size) in &limits {
            let pull: f64 = takes
                .iter()
                .zip(&growing)
                .filter(|(_, grows)| **grows)
                .map(|(take, _)| take)
                .sum();
            if pull > 0.0 {
                step = step.min((size - used(takes, &rate)) / pull);
            }
        }
        if !step.is_finite() {
            break;
        }
        for (rate, grows) in rate.iter_mut().zip(&growing) {
            if *grows {
                *rate += step;
            }
        }
        for (takes, size) in &limits {
            if used(takes, &rate) >= size - 1e-9 {
                for (take, grows) in takes.iter().zip(growing.iter_mut()) {
                    if *take > 0.0 {
                        *grows = false;
                    }
                }
            }
        }
    }
    rate
}

/// Who wrote the array's pages first, and so where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    /// One thread on socket 0: every page on node 0.
    One,
    /// `numactl --interleave=all`: the nodes in turn.
    Interleaved,
    /// Each worker its own part, and the work loop keeps that split.
    Same,
    /// Each worker a part, but the work loop hands the parts out the
    /// other way round.
    Other,
}

impl Placed {
    const ALL: [Self; 4] = [Self::One, Self::Interleaved, Self::Same, Self::Other];

    fn key(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::Interleaved => "interleaved",
            Self::Same => "same",
            Self::Other => "other",
        }
    }
}

/// Where the workers are pinned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Socket(usize),
    Both,
}

impl Work {
    const ALL: [Self; 3] = [Self::Socket(0), Self::Socket(1), Self::Both];

    fn key(self) -> &'static str {
        match self {
            Self::Socket(0) => "0",
            Self::Socket(_) => "1",
            Self::Both => "both",
        }
    }
}

/// A machine with two sockets, an array placed by first touch, and
/// workers that read it.
#[derive(Clone, Debug)]
pub struct Numa {
    placed: Placed,
    work: Work,
}

impl Numa {
    /// What one node's channels deliver, in GB/s.
    const NODE: f64 = 100.0;
    /// What the link between the sockets carries each way, in GB/s.
    const LINK: f64 = 40.0;
    /// The pages of the array that are drawn.
    const PAGES: usize = 16;

    /// `placed` is who wrote the pages first (`one`, `interleaved`, `same`
    /// or `other`), `work` where the workers are pinned (`0`, `1` or
    /// `both`).
    pub fn new(spec: &FigureSpec) -> Self {
        let placed = spec.text("placed", "one");
        let work = spec.text("work", "both");
        Self {
            placed: Placed::ALL
                .into_iter()
                .find(|p| p.key() == placed)
                .unwrap_or(Placed::One),
            work: Work::ALL
                .into_iter()
                .find(|w| w.key() == work)
                .unwrap_or(Work::Both),
        }
    }

    /// Whether socket `s` has workers.
    fn active(&self) -> [bool; 2] {
        match self.work {
            Work::Socket(s) => [s == 0, s == 1],
            Work::Both => [true, true],
        }
    }

    /// The part of the data of socket `s`'s workers on each node.
    fn share(&self, s: usize) -> [f64; 2] {
        let on = |node: usize| if node == 0 { [1.0, 0.0] } else { [0.0, 1.0] };
        match (self.placed, self.work) {
            (Placed::One, _) => on(0),
            (Placed::Interleaved, _) => [0.5, 0.5],
            (Placed::Other, Work::Both) => on(1 - s),
            // Workers that wrote their own parts, or that are all on one
            // socket, have their pages on their own node.
            (Placed::Same | Placed::Other, _) => on(s),
        }
    }

    /// What each socket's workers get, in GB/s.
    pub fn rates(&self) -> [f64; 2] {
        fair(
            [self.share(0), self.share(1)],
            self.active(),
            Self::NODE,
            Self::LINK,
        )
    }

    /// What socket `s`'s workers get from their own node.
    fn local(&self, s: usize) -> f64 {
        self.rates()[s] * self.share(s)[s]
    }

    /// What socket `s`'s workers get through the link.
    fn remote(&self, s: usize) -> f64 {
        self.rates()[s] * self.share(s)[1 - s]
    }

    /// What node `n`'s channels deliver: to their own socket, and to the
    /// other one through the link.
    fn given(&self, n: usize) -> f64 {
        self.local(n) + self.remote(1 - n)
    }

    /// What all the workers get.
    pub fn total(&self) -> f64 {
        self.rates().iter().sum()
    }

    /// What crosses the link, both ways together.
    pub fn crossing(&self) -> f64 {
        self.remote(0) + self.remote(1)
    }

    /// The node that holds page `page` of the array.
    fn page_node(&self, page: usize) -> usize {
        let half = usize::from(page >= Self::PAGES / 2);
        match (self.placed, self.work) {
            (Placed::One, _) => 0,
            (Placed::Interleaved, _) => page % 2,
            (Placed::Same | Placed::Other, Work::Both) => half,
            (Placed::Same | Placed::Other, Work::Socket(s)) => s,
        }
    }

    /// Whether no other placement gives less.
    fn worst(&self) -> bool {
        Self::every().all(|other| other.total() >= self.total() - 1e-9)
    }

    /// Every placement there is.
    fn every() -> impl Iterator<Item = Self> {
        Placed::ALL
            .into_iter()
            .flat_map(|placed| Work::ALL.into_iter().map(move |work| Self { placed, work }))
    }

    /// Why the total is what it is.
    fn reason(&self) -> (&'static str, String) {
        let (crossing, total) = (self.crossing(), self.total());
        let idle = (0..2).find(|n| self.given(*n) == 0.0);
        if crossing == 0.0 {
            match idle {
                None => (
                    "lf-good",
                    "Every byte is local, and both nodes' channels run full.".to_owned(),
                ),
                Some(node) => (
                    "lf-warn",
                    format!(
                        "Every byte is local, but only node {}'s channels are used.",
                        1 - node
                    ),
                ),
            }
        } else if crossing >= total - 1e-9 {
            (
                "lf-bad",
                format!(
                    "Every byte crosses the link, which carries {} GB/s each way.",
                    tidy(Self::LINK, 1)
                ),
            )
        } else {
            let then = match (idle, self.work) {
                (Some(node), _) => format!("and node {node} gives nothing."),
                (None, Work::Both) => "which caps what each socket gets.".to_owned(),
                (None, Work::Socket(_)) => "which holds the local half back too.".to_owned(),
            };
            (
                "lf-warn",
                format!("{} GB/s crosses the link, {then}", tidy(crossing, 1)),
            )
        }
    }
}

impl Figure for Numa {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            "One array, 16 pages: the number is the node that holds a page",
        );
        for page in 0..Self::PAGES {
            let x = 8.0 + 24.0 * page as f64;
            let node = self.page_node(page);
            svg.rect(
                (x, 20.0, 22.0, 22.0),
                3.0,
                if node == 0 { "lf-c1" } else { "lf-c2" },
            );
            svg.text(
                (x + 11.0, 35.0),
                "lf-mid lf-small",
                if node == 0 { "0" } else { "1" },
            );
        }
        // Who reads which pages.
        match self.work {
            Work::Both => {
                let first = usize::from(self.placed == Placed::Other);
                svg.line((8.0, 47.0), (198.0, 47.0), "lf-line lf-thin");
                svg.line((202.0, 47.0), (392.0, 47.0), "lf-line lf-thin");
                svg.text(
                    (103.0, 60.0),
                    "lf-mid lf-small",
                    &format!("socket {first}'s workers read these"),
                );
                svg.text(
                    (297.0, 60.0),
                    "lf-mid lf-small",
                    &format!("socket {}'s workers read these", 1 - first),
                );
            }
            Work::Socket(s) => {
                svg.line((8.0, 47.0), (392.0, 47.0), "lf-line lf-thin");
                svg.text(
                    (200.0, 60.0),
                    "lf-mid lf-small",
                    &format!("socket {s}'s workers read all of it"),
                );
            }
        }

        let (rates, active) = (self.rates(), self.active());
        for s in 0..2 {
            let left = if s == 0 { 8.0 } else { 242.0 };
            let mid = left + 75.0;
            svg.rect(
                (left, 70.0, 150.0, 46.0),
                6.0,
                if active[s] { "lf-c3" } else { "lf-box" },
            );
            svg.text((mid, 88.0), "lf-mid lf-bold", &format!("Socket {s}"));
            if active[s] {
                svg.text(
                    (mid, 106.0),
                    "lf-mid lf-small",
                    &format!("workers get {} GB/s", tidy(rates[s], 1)),
                );
            } else {
                svg.text((mid, 106.0), "lf-mid lf-small lf-muted", "no workers here");
            }

            let given = self.given(s);
            svg.rect(
                (left, 196.0, 150.0, 52.0),
                6.0,
                if s == 0 { "lf-c1" } else { "lf-c2" },
            );
            svg.text((mid, 213.0), "lf-mid lf-bold", &format!("Node {s} memory"));
            svg.text(
                (mid, 228.0),
                "lf-mid lf-small",
                &format!("gives {} of {} GB/s", tidy(given, 1), tidy(Self::NODE, 1)),
            );
            svg.text(
                (mid, 242.0),
                "lf-mid lf-small",
                &format!(
                    "{} local + {} remote",
                    tidy(self.local(s), 1),
                    tidy(self.remote(1 - s), 1)
                ),
            );
            if given > 0.0 {
                let class = if self.local(s) > 0.0 {
                    "lf-good-line"
                } else {
                    "lf-bad-line"
                };
                svg.arrow((mid, 194.0), (mid, 118.0), class);
                let label = format!("{} GB/s", tidy(given, 1));
                if s == 0 {
                    svg.text((mid + 8.0, 160.0), "lf-small", &label);
                } else {
                    svg.text((mid - 8.0, 160.0), "lf-end lf-small", &label);
                }
            }
        }

        // The link between the sockets, one arrow for each direction.
        let (to_one, to_zero) = (self.remote(1), self.remote(0));
        if to_one > 0.0 {
            svg.arrow((161.0, 84.0), (239.0, 84.0), "lf-bad-line");
            svg.text(
                (200.0, 79.0),
                "lf-mid lf-small lf-bad",
                &format!("{} GB/s", tidy(to_one, 1)),
            );
        }
        if to_zero > 0.0 {
            svg.arrow((239.0, 106.0), (161.0, 106.0), "lf-bad-line");
            svg.text(
                (200.0, 101.0),
                "lf-mid lf-small lf-bad",
                &format!("{} GB/s", tidy(to_zero, 1)),
            );
        }
        if to_one == 0.0 && to_zero == 0.0 {
            svg.line((161.0, 93.0), (239.0, 93.0), "lf-line lf-thin lf-dash");
            svg.text((200.0, 88.0), "lf-mid lf-small lf-muted", "idle");
        }
        svg.text(
            (200.0, 132.0),
            "lf-mid lf-small lf-muted",
            &format!("link: {} GB/s each way", tidy(Self::LINK, 1)),
        );

        svg.text(
            (200.0, 270.0),
            "lf-mid lf-bold",
            &format!(
                "The workers get {} GB/s of the machine's {} GB/s",
                tidy(self.total(), 1),
                tidy(2.0 * Self::NODE, 1)
            ),
        );
        let (class, reason) = self.reason();
        svg.text((200.0, 289.0), &format!("lf-mid lf-small {class}"), &reason);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "placed",
                "The pages were placed by",
                &[
                    "One thread",
                    "Interleaving",
                    "Each worker",
                    "Workers, swapped",
                ],
                Placed::ALL
                    .iter()
                    .position(|p| *p == self.placed)
                    .unwrap_or(0),
            ),
            pick(
                "work",
                "Workers pinned to",
                &["Socket 0", "Socket 1", "Both sockets"],
                Work::ALL.iter().position(|w| *w == self.work).unwrap_or(2),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("placed") {
            self.placed = Placed::ALL[option.min(Placed::ALL.len() - 1)];
        }
        if let Some(option) = action.picked("work") {
            self.work = Work::ALL[option.min(Work::ALL.len() - 1)];
        }
    }

    fn readout(&self) -> String {
        let how = match (self.placed, self.work) {
            (Placed::One, _) => {
                "One thread on socket 0 wrote the array first, so every page is on node 0".to_owned()
            }
            (Placed::Interleaved, _) => {
                "The pages were dealt out to the two nodes in turn".to_owned()
            }
            (Placed::Same, Work::Both) => {
                "Each worker wrote its own part first, so every page is on the node of the socket that reads it".to_owned()
            }
            (Placed::Other, Work::Both) => {
                "Each worker wrote a part first, but works on the part that the other socket wrote".to_owned()
            }
            (Placed::Same | Placed::Other, Work::Socket(s)) => format!(
                "The workers wrote the array first and all of them are on socket {s}, so every page is on node {s}"
            ),
        };
        let whom = match self.work {
            Work::Socket(s) => format!("the workers on socket {s}"),
            Work::Both => "the workers on both sockets".to_owned(),
        };
        format!(
            "{how}; {whom} get {} GB/s of the machine's {} GB/s: {} GB/s from their own node and {} GB/s through the link.",
            tidy(self.total(), 1),
            tidy(2.0 * Self::NODE, 1),
            tidy(self.total() - self.crossing(), 1),
            tidy(self.crossing(), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "placed" => want == self.placed.key(),
            "work" => want == self.work.key(),
            "total" => near(self.total(), want),
            "total_min" => want.parse::<f64>().is_ok_and(|least| self.total() >= least),
            "remote" => near(self.crossing(), want),
            "worst" => (want == "1") == self.worst(),
            _ => false,
        })
    }
}

// A loading pipeline: storage, workers, and the copy to the GPU.

/// A stage of the loading pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Storage,
    Workers,
    Copy,
}

impl Stage {
    const ALL: [Self; 3] = [Self::Storage, Self::Workers, Self::Copy];

    fn key(self) -> &'static str {
        match self {
            Self::Storage => "storage",
            Self::Workers => "workers",
            Self::Copy => "copy",
        }
    }

    /// The stage inside a sentence.
    fn said(self) -> &'static str {
        match self {
            Self::Storage => "the storage",
            Self::Workers => "the workers",
            Self::Copy => "the copy to the GPU",
        }
    }
}

/// What a sample is on the way through the pipeline.
struct Sample {
    key: &'static str,
    /// Its bytes in storage.
    stored: u32,
    /// Its bytes as it is sent to the GPU.
    sent: u32,
    /// Whether it is stored ready to send, so that a worker only copies.
    ready: bool,
}

/// Samples through a loading pipeline of three stages in a row.
#[derive(Clone, Debug)]
pub struct Pipeline {
    /// Which of [`Pipeline::SAMPLES`] a sample is.
    kind: usize,
    /// Which of [`Pipeline::STORAGE`] the storage delivers.
    storage: usize,
    workers: u32,
    /// Which of [`Pipeline::LINKS`] leads to the GPU.
    link: usize,
}

impl Pipeline {
    /// The values of one image: 3 colours × 224 × 224.
    const VALUES: u32 = 3 * 224 * 224;
    const SAMPLES: [Sample; 3] = [
        Sample {
            key: "jpeg",
            stored: 100_000,
            sent: Self::VALUES * 4,
            ready: false,
        },
        Sample {
            key: "f32",
            stored: Self::VALUES * 4,
            sent: Self::VALUES * 4,
            ready: true,
        },
        Sample {
            key: "u8",
            stored: Self::VALUES,
            sent: Self::VALUES,
            ready: true,
        },
    ];
    /// What the storage can deliver, in GB/s.
    const STORAGE: [f64; 8] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0];
    /// A PCIe link: its name, its lanes and the Gbit/s of a lane.
    const LINKS: [(&'static str, u32, u32); 4] = [
        ("PCIe 3.0 ×8", 8, 8),
        ("PCIe 3.0 ×16", 16, 8),
        ("PCIe 4.0 ×16", 16, 16),
        ("PCIe 5.0 ×16", 16, 32),
    ];
    const CORES: u32 = 16;
    const WORKERS: u32 = 64;
    /// The images a worker decodes and augments in a second.
    const DECODE: f64 = 100.0;
    /// The times a sample is copied on its way through a worker to pinned
    /// memory, each copy a read and a write of every byte.
    const COPIES: f64 = 4.0;
    /// What one core copies, in GB/s.
    const MEMCPY: f64 = 10.0;
    /// What the machine's memory moves in all, in GB/s.
    const MEMORY: f64 = 80.0;
    /// What a worker that only copies passes on, in GB/s.
    const PASS: f64 = Self::MEMCPY / Self::COPIES;
    /// What all the workers together can pass on, in GB/s: the memory's
    /// bandwidth over the reads and writes a sample costs.
    const HOST: f64 = Self::MEMORY / (Self::COPIES * 2.0);

    /// `kind` is what a sample is (`jpeg`, `f32` or `u8`), `storage` the
    /// GB/s the storage delivers, `workers` their number and `link` which
    /// of the four links leads to the GPU.
    pub fn new(spec: &FigureSpec) -> Self {
        let kind = spec.text("kind", "jpeg");
        let storage = spec.number("storage", 0.1);
        Self {
            kind: Self::SAMPLES
                .iter()
                .position(|s| s.key == kind)
                .unwrap_or(0),
            storage: (0..Self::STORAGE.len())
                .min_by(|a, b| {
                    let off = |i: &usize| (Self::STORAGE[*i] - storage).abs();
                    off(a).total_cmp(&off(b))
                })
                .unwrap_or(0),
            workers: whole(spec, "workers", 4, (1, Self::WORKERS)),
            link: whole(spec, "link", 2, (0, 3)) as usize,
        }
    }

    fn sample(&self) -> &'static Sample {
        &Self::SAMPLES[self.kind]
    }

    /// The workers that have a core to run on.
    fn busy(&self) -> u32 {
        self.workers.min(Self::CORES)
    }

    /// Whether workers that only copy ask for all the memory lets them.
    fn capped(&self) -> bool {
        self.sample().ready && f64::from(self.busy()) * Self::PASS >= Self::HOST
    }

    /// What the link to the GPU carries, in GB/s.
    fn link_gbs(&self) -> f64 {
        let (_, lanes, gbit) = Self::LINKS[self.link];
        link_gbs(lanes, gbit)
    }

    /// The samples a second each stage could pass on by itself, in the
    /// order of [`Stage::ALL`].
    pub fn rates(&self) -> [f64; 3] {
        let sample = self.sample();
        let busy = f64::from(self.busy());
        let workers = if sample.ready {
            (busy * Self::PASS).min(Self::HOST) * 1e9 / f64::from(sample.stored)
        } else {
            busy * Self::DECODE
        };
        [
            Self::STORAGE[self.storage] * 1e9 / f64::from(sample.stored),
            workers,
            self.link_gbs() * 1e9 / f64::from(sample.sent),
        ]
    }

    /// The samples a second the pipeline delivers: its slowest stage.
    pub fn rate(&self) -> f64 {
        self.rates().into_iter().fold(f64::INFINITY, f64::min)
    }

    /// The stages that run at the pipeline's pace.
    pub fn limits(&self) -> Vec<Stage> {
        let rate = self.rate();
        Stage::ALL
            .into_iter()
            .zip(self.rates())
            .filter(|(_, own)| *own <= rate * (1.0 + 1e-9))
            .map(|(stage, _)| stage)
            .collect()
    }

    /// The one stage that limits the pipeline, when there is one.
    pub fn limit(&self) -> Option<Stage> {
        match self.limits().as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    /// A size in kB, as it is written: "602 kB".
    fn kb(bytes: u32) -> String {
        format!("{} kB", (f64::from(bytes) / 1000.0).round())
    }

    fn many(&self) -> String {
        counted(self.workers as usize, "worker", "workers")
    }

    /// How each stage's rate comes about.
    fn sums(&self) -> [String; 3] {
        let sample = self.sample();
        let thing = if sample.ready { "tensor" } else { "file" };
        let workers = if !sample.ready {
            if self.workers > Self::CORES {
                format!(
                    "{} on {} cores: {} × {} images a second",
                    self.many(),
                    Self::CORES,
                    Self::CORES,
                    Self::DECODE
                )
            } else {
                format!("{} × {} images a second", self.many(), Self::DECODE)
            }
        } else if self.capped() {
            format!(
                "memory lets {} copy {} GB/s ÷ {}",
                self.many(),
                Self::HOST,
                Self::kb(sample.stored)
            )
        } else {
            format!(
                "{} × {} GB/s ÷ {} a tensor",
                self.many(),
                Self::PASS,
                Self::kb(sample.stored)
            )
        };
        [
            format!(
                "{} GB/s ÷ {} a {thing}",
                tidy(Self::STORAGE[self.storage], 1),
                Self::kb(sample.stored)
            ),
            workers,
            format!(
                "{}: {} GB/s ÷ {} a tensor",
                Self::LINKS[self.link].0,
                tidy(self.link_gbs(), 1),
                Self::kb(sample.sent)
            ),
        ]
    }

    /// What holds the pipeline at its pace.
    fn reason(&self) -> String {
        let sample = self.sample();
        match self.limit() {
            Some(Stage::Storage) => {
                "The storage is the limit: more workers add nothing.".to_owned()
            }
            Some(Stage::Workers) if self.capped() => {
                "The workers only copy, and memory bandwidth caps them.".to_owned()
            }
            Some(Stage::Workers) if !sample.ready && self.workers >= Self::CORES => format!(
                "All {} cores are decoding: more workers add nothing.",
                Self::CORES
            ),
            Some(Stage::Workers) => format!(
                "The workers are the limit: each passes on {} a second.",
                whole_count(self.rates()[1] / f64::from(self.busy()))
            ),
            Some(Stage::Copy) => format!(
                "The link to the GPU is the limit: it carries {} GB/s.",
                tidy(self.link_gbs(), 1)
            ),
            None => {
                let level = self.level();
                let mut letters = level.chars();
                let first: String = letters
                    .next()
                    .into_iter()
                    .flat_map(char::to_uppercase)
                    .collect();
                format!(
                    "{first}{} are level: neither limits alone.",
                    letters.as_str()
                )
            }
        }
    }

    /// The stages that share the pipeline's pace: "the storage and the
    /// workers".
    fn level(&self) -> String {
        let names: Vec<&str> = self.limits().into_iter().map(Stage::said).collect();
        match names.as_slice() {
            [first, second, third] => format!("{first}, {second} and {third}"),
            _ => names.join(" and "),
        }
    }
}

impl Figure for Pipeline {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (rates, limits, sums) = (self.rates(), self.limits(), self.sums());
        let names = [
            "Storage",
            if self.sample().ready {
                "Workers (copy only)"
            } else {
                "Workers (decode)"
            },
            "Copy to the GPU",
        ];
        // Ten samples a second at the left edge, a million at the right.
        let x = |rate: f64| 8.0 + (rate.max(10.0).log10() - 1.0).clamp(0.0, 5.0) * 76.8;
        for (row, stage) in Stage::ALL.into_iter().enumerate() {
            let top = 4.0 + 62.0 * row as f64;
            let slowest = limits.contains(&stage);
            svg.text((8.0, top + 12.0), "lf-bold", names[row]);
            svg.text(
                (392.0, top + 12.0),
                "lf-end lf-bold",
                &format!("{} a second", whole_count(rates[row])),
            );
            svg.text((8.0, top + 28.0), "lf-small", &sums[row]);
            if slowest {
                svg.text((392.0, top + 28.0), "lf-end lf-small lf-bad", "the limit");
            }
            svg.rect(
                (8.0, top + 35.0, x(rates[row]) - 8.0, 12.0),
                3.0,
                if slowest { "lf-fill-bad" } else { "lf-c1" },
            );
        }
        for (mark, label) in ["10", "100", "1 000", "10 000", "100 000", "1 000 000"]
            .into_iter()
            .enumerate()
        {
            let at = 8.0 + 76.8 * mark as f64;
            svg.line((at, 192.0), (at, 196.0), "lf-rule");
            let class = match mark {
                0 => "lf-tiny lf-muted",
                5 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((at, 207.0), class, label);
        }
        svg.text(
            (200.0, 221.0),
            "lf-mid lf-tiny lf-muted",
            "samples a second, each mark ten times the last",
        );
        svg.text(
            (200.0, 245.0),
            "lf-mid lf-bold",
            &format!(
                "The pipeline delivers {} samples a second",
                whole_count(self.rate())
            ),
        );
        svg.text((200.0, 265.0), "lf-mid lf-small", &self.reason());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let links: Vec<&str> = Self::LINKS.iter().map(|(name, _, _)| *name).collect();
        vec![
            pick(
                "kind",
                "A sample is stored as",
                &["JPEG file", "float32 tensor", "uint8 tensor"],
                self.kind,
            ),
            slider(
                "storage",
                "The storage delivers",
                (0.0, (Self::STORAGE.len() - 1) as f64, 1.0),
                self.storage as f64,
                format!("{} GB/s", tidy(Self::STORAGE[self.storage], 1)),
            ),
            slider(
                "workers",
                "Workers",
                (1.0, f64::from(Self::WORKERS), 1.0),
                f64::from(self.workers),
                self.many(),
            ),
            pick("link", "Link to the GPU", &links, self.link),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("kind") {
            self.kind = option.min(Self::SAMPLES.len() - 1);
        }
        if let Some(value) = action.set("storage") {
            self.storage = stop(value, 0, Self::STORAGE.len() as u32 - 1) as usize;
        }
        if let Some(value) = action.set("workers") {
            self.workers = stop(value, 1, Self::WORKERS);
        }
        if let Some(option) = action.picked("link") {
            self.link = option.min(Self::LINKS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let rates = self.rates();
        let limit = match self.limit() {
            Some(Stage::Workers) => "the workers are the limit".to_owned(),
            Some(stage) => format!("{} is the limit", stage.said()),
            None => format!("{} are level", self.level()),
        };
        let pass = if self.workers == 1 { "passes" } else { "pass" };
        format!(
            "The storage delivers {} samples a second, {} {pass} on {} and the {} link carries {}: the pipeline runs at {} samples a second, and {limit}.",
            whole_count(rates[0]),
            self.many(),
            whole_count(rates[1]),
            Self::LINKS[self.link].0,
            whole_count(rates[2]),
            whole_count(self.rate())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "limit" => self.limit().is_some_and(|stage| stage.key() == want),
            "kind" => want == self.sample().key,
            "workers" => want.parse() == Ok(self.workers),
            "workers_max" => want.parse::<u32>().is_ok_and(|most| self.workers <= most),
            "rate" => near(self.rate(), want),
            "rate_min" => want.parse::<f64>().is_ok_and(|least| self.rate() >= least),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use learn_types::{Answer, Step};

    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("performance.bandwidth.{key}");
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

    /// Everything the lesson says: its texts, captions, prompts, hints and
    /// explanations, joined.
    fn words(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{}\n{}\n{}", q.prompt, q.hint, q.explain),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Every text of a drawing, as where it starts and ends across the
    /// drawing (by a generous guess at its width), its baseline and what
    /// it says.
    fn texts(drawn: &str) -> Vec<(f64, f64, f64, String)> {
        let mut out = Vec::new();
        for piece in drawn.split("<text ").skip(1) {
            let attribute = |name: &str| {
                let from = piece.find(&format!("{name}=\"")).expect(name) + name.len() + 2;
                let len = piece[from..].find('"').expect("a closing quote");
                &piece[from..from + len]
            };
            let (x, y): (f64, f64) = (
                attribute("x").parse().expect("x is a number"),
                attribute("y").parse().expect("y is a number"),
            );
            let class = attribute("class");
            let from = piece.find('>').expect("the tag closes") + 1;
            let said = &piece[from..from + piece[from..].find("</text>").expect("it ends")];
            let said = said
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">");
            let each = if class.contains("lf-tiny") {
                5.2
            } else if class.contains("lf-small") {
                6.0
            } else if class.contains("lf-big") {
                9.6
            } else {
                7.1
            } * if class.contains("lf-bold") { 1.06 } else { 1.0 };
            let wide = each * said.chars().count() as f64;
            let start = if class.contains("lf-mid") {
                x - wide / 2.0
            } else if class.contains("lf-end") {
                x - wide
            } else {
                x
            };
            out.push((start, start + wide, y, said));
        }
        out
    }

    /// A drawing keeps inside its frame, has no number that is not one,
    /// and no two of its texts on one line run into each other.
    fn sound(figure: &dyn Figure) {
        let (width, height) = figure.size();
        let drawn = figure.draw();
        assert!(width <= 400 && height <= 340);
        assert!(!drawn.contains("NaN") && !drawn.contains("inf"), "{drawn}");
        let texts = texts(&drawn);
        assert!(!texts.is_empty());
        for (start, end, y, said) in &texts {
            assert!(
                *start >= 0.0 && *end <= f64::from(width) && *y >= 9.0 && *y <= f64::from(height),
                "\"{said}\" runs from {start} to {end} at {y}: {}",
                figure.readout()
            );
        }
        for (i, a) in texts.iter().enumerate() {
            for b in &texts[i + 1..] {
                let apart = a.1 <= b.0 || b.1 <= a.0 || (a.2 - b.2).abs() >= 9.0;
                assert!(
                    apart,
                    "\"{}\" and \"{}\" meet: {}",
                    a.3,
                    b.3,
                    figure.readout()
                );
            }
        }
        // Every shape is inside the frame too, and none is turned inside
        // out.
        for (name, most) in [
            (" x=\"", width),
            (" x1=\"", width),
            (" x2=\"", width),
            (" cx=\"", width),
            (" y=\"", height),
            (" y1=\"", height),
            (" y2=\"", height),
            (" cy=\"", height),
            (" width=\"", width),
            (" height=\"", height),
        ] {
            for piece in drawn.split(name).skip(1) {
                let value: f64 = piece[..piece.find('"').expect("a closing quote")]
                    .parse()
                    .expect("a number");
                assert!(
                    (0.0..=f64::from(most)).contains(&value),
                    "{name}{value}: {}",
                    figure.readout()
                );
            }
        }
        let readout = figure.readout();
        assert!(
            readout.ends_with('.') && !readout.contains("NaN"),
            "{readout}"
        );
    }

    #[test]
    fn every_state_draws_inside_its_frame() {
        for kind in 0..Channels::TYPES.len() {
            for channels in 1..=Channels::SLOTS {
                for cores in 1..=Channels::CORES {
                    let mut socket = Channels::new(&fig("bw-channels"));
                    socket.act(&choose("type", kind));
                    socket.act(&set("channels", f64::from(channels)));
                    socket.act(&set("cores", f64::from(cores)));
                    sound(&socket);
                }
            }
        }
        for cores in 1..=Saturate::CORES {
            for demand in Saturate::DEMAND.0..=Saturate::DEMAND.1 {
                for supply in (Saturate::SUPPLY.0..=Saturate::SUPPLY.1).step_by(20) {
                    let mut run = Saturate::new(&fig("bw-saturate"));
                    run.act(&set("cores", f64::from(cores)));
                    run.act(&set("demand", f64::from(demand)));
                    run.act(&set("supply", f64::from(supply)));
                    sound(&run);
                }
            }
        }
        for machine in Numa::every() {
            sound(&machine);
        }
        for kind in 0..Pipeline::SAMPLES.len() {
            for storage in 0..Pipeline::STORAGE.len() {
                for workers in 1..=Pipeline::WORKERS {
                    for link in 0..Pipeline::LINKS.len() {
                        let mut pipeline = Pipeline::new(&fig("bw-pipeline"));
                        pipeline.act(&choose("kind", kind));
                        pipeline.act(&set("storage", storage as f64));
                        pipeline.act(&set("workers", f64::from(workers)));
                        pipeline.act(&choose("link", link));
                        sound(&pipeline);
                    }
                }
            }
        }
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = bandwidth();
        assert_eq!(lesson.id, "performance.bandwidth");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let keys: Vec<&str> = lesson
            .questions()
            .map(|q| q.id.trim_start_matches("performance.bandwidth."))
            .collect();
        assert_eq!(
            keys,
            [
                "channel",
                "feed",
                "half",
                "triad",
                "worst",
                "full",
                "more",
                "scan",
                "link",
                "copylimit"
            ]
        );
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(numbers >= 3 && goals >= 2, "{numbers} {goals}");
        assert!(lesson.questions().all(|q| !q.explain.is_empty()));

        // Never more than two texts running, and a figure is followed by
        // a question.
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        let mut texts = 0;
        for step in &lesson.steps {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
        }
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: false sharing and other parallel surprises."));

        // Four figures, all under this lesson's prefix.
        let ids: BTreeSet<String> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.clone()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            ids.iter().map(String::as_str).collect::<Vec<_>>(),
            ["bw-channels", "bw-numa", "bw-pipeline", "bw-saturate"]
        );
        assert!(figure(&fig("bw-nothing")).is_none());
        assert!(figure(&fig("par-bandwidth")).is_none());

        // No em dashes, no combining marks, no escaped quote left in a raw
        // string, and other lessons are named, not numbered.
        let words = words(&lesson);
        assert!(!words.contains('\u{2014}'));
        assert!(!words.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        assert!(!words.contains("\\\""));
        let lower = words.to_lowercase();
        for number in 1..=12 {
            assert!(!lower.contains(&format!("lesson {number}")), "{number}");
        }
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        let lesson = bandwidth();
        let words = words(&lesson);
        let has = |part: &str| assert!(words.contains(part), "the lesson does not say {part}");

        // A channel: transfers a second × 8 bytes.
        assert_eq!(channel_gbs(3200), 25.6);
        assert_eq!(channel_gbs(4800), 38.4);
        has("3 200 million transfers a second × 8 bytes = 25.6 GB/s");
        has("4 800 million transfers a second × 8 bytes = 38.4 GB/s");
        assert_eq!(3200 / 2, 1600);
        has("a clock of 1 600 MHz");
        assert_eq!(3200 * 8, 25_600);
        has("PC4-25600");
        assert_eq!(asked(&lesson, "channel"), channel_gbs(5600));
        assert_eq!(5600 * 8, 44_800);
        has("= 44 800 MB/s = 44.8 GB/s");
        has("PC5-44800");
        assert_eq!(f64::from(5600 * 64) / 1000.0, 358.4);
        has("5 600 million × 64 = 358.4 Gbit/s");
        assert_eq!(5600.0 / 1000.0, 5.6);
        has("And 5.6 GB/s, from reading the name as MB/s");

        // A socket: channels × the rate of one.
        let sum =
            |channels: u32, transfers: u32| tidy(f64::from(channels) * channel_gbs(transfers), 1);
        assert_eq!(sum(2, 3200), "51.2");
        has("2 × 25.6 = 51.2 GB/s");
        assert_eq!(sum(2, 5600), "89.6");
        has("2 × 44.8 = 89.6 GB/s");
        assert_eq!(sum(8, 3200), "204.8");
        has("8 × 25.6 = 204.8 GB/s");
        assert_eq!(sum(12, 4800), "460.8");
        has("12 × 38.4 = 460.8 GB/s");
        assert_eq!(sum(16, 3200), "409.6");
        assert_eq!(tidy(16.0 * channel_gbs(3200) / 128.0, 2), "3.2");
        has("409.6 GB/s for 128 cores: 3.2 GB/s a core");
        has("2 × 204.8 = 409.6 GB/s");
        assert_eq!(8 * 32, 4 * 64);
        has("256 GB as 8 × 32 GB scans twice as fast as 256 GB as 4 × 64 GB");
        // Apple's figures, as the same formula on a wider bus.
        assert_eq!(tidy(6400.0 * 32.0 / 1000.0, 1), "204.8");
        assert_eq!(tidy(6400.0 * 64.0 / 1000.0, 1), "409.6");
        has("on a bus 32 or 64 bytes wide: 204.8 and 409.6 GB/s");

        // Feeding 24 cores.
        let want = 24.0 * 10.0;
        assert_eq!(tidy(want / channel_gbs(4800), 2), "6.25");
        assert_eq!(tidy(6.0 * channel_gbs(4800), 1), "230.4");
        assert_eq!(tidy(7.0 * channel_gbs(4800), 1), "268.8");
        has("24 × 10 = 240 GB/s");
        has("240 ÷ 38.4 = 6.25");
        has("six channels fall short at 230.4 GB/s, seven do it with 268.8 GB/s");
        assert_eq!(tidy(100.0 * 8.0 * channel_gbs(3200) / want, 0), "85");
        has("got 85% of what they asked for");
        assert_eq!(tidy(want / channel_gbs(3200), 1), "9.4");
        assert_eq!((want / channel_gbs(3200)).ceil(), 10.0);
        has("240 ÷ 25.6 = 9.4, so 10 channels");
        let full = 8.0 * channel_gbs(3200);
        assert_eq!(tidy(full / 10.0, 1), "20.5");
        has("204.8 ÷ 10 = 20.5");
        // The 21st core gets 4.8 of its 10 GB/s, the 22nd nothing.
        assert!(full - 200.0 > 0.0 && full - 200.0 < 5.0 && full < 210.0);
        has(
            "the 21st scanning core gets less than half of what it asks for, and the 22nd adds nothing",
        );

        // What one core pulls.
        assert_eq!(tidy(16.0 * 64.0 / 100e-9 / 1e9, 2), "10.24");
        has("16 lines × 64 bytes ÷ 100 ns = 10.24 GB/s");

        // Where the efficiency passes one half.
        let limit = 100.0 / 12.0;
        assert_eq!(tidy(limit, 2), "8.33");
        assert_eq!(tidy(2.0 * limit, 2), "16.67");
        let share =
            |cores: u32, demand: f64| 100.0 * speedup(cores, demand, 100.0) / f64::from(cores);
        assert_eq!(tidy(share(16, 12.0), 1), "52.1");
        assert_eq!(tidy(share(17, 12.0), 1), "49");
        assert_eq!(tidy(share(64, 12.0), 0), "13");
        assert_eq!(share(32, 3.0), 100.0);
        has("100 ÷ 12 = 8.33");
        has("2 × 8.33 = 16.67: at 16 cores it is 52.1%, and at 17 it is 49%");
        has("On all 64 cores it is 13%");
        has("At 3 GB/s a core, 32 cores still run at 100%");
        assert_eq!((limit.ceil(), 64.0 - limit.ceil()), (9.0, 55.0));
        assert_eq!(tidy(limit - 8.0, 2), "0.33");
        has("the ninth core added a third of a core's work, and the 55 after it added nothing");

        // STREAM's count against the traffic.
        let (counted, moved) = (3.0 * 8.0, 4.0 * 8.0);
        assert_eq!((counted, moved), (24.0, 32.0));
        has("32 bytes of traffic where STREAM counts 24");
        has("Copy moves 24 where 16 are counted");
        let each_second = 40e9 / moved;
        assert_eq!(asked(&lesson, "triad"), each_second / 1e6);
        assert_eq!(each_second * counted / 1e9, 30.0);
        has("40 × 10⁹ ÷ 32 = 1 250 million iterations a second");
        has("1 250 million × 24 = 30 GB/s: three quarters");
        assert_eq!(counted / moved, 0.75);
        assert_eq!(tidy(40e9 / counted / 1e6, 0), "1667");
        has("40 × 10⁹ ÷ 24 = 1 667 million iterations, a third more");
        assert_eq!(tidy(moved / counted, 3), "1.333");
        assert_eq!(40.0 / 8.0, 5.0);
        has("5 000 million, from 40 ÷ 8");
        // The triad program counts as STREAM does, over three arrays of
        // 32 MB.
        assert_eq!(4_000_000 * 8, 32_000_000);
        has("let n = 4_000_000; // three arrays of 32 MB each");
        has("let counted = 24.0 * n as f64;");
        assert_eq!(13_107_200 * 8, 100 * 1024 * 1024);
        has("let n = 13_107_200; // 100 MiB of f64");

        // A scan is bytes ÷ bandwidth.
        let desktop = 2.0 * channel_gbs(3200);
        assert_eq!(asked(&lesson, "scan"), 64.0 / desktop);
        assert_eq!(64.0 / (8.0 * channel_gbs(3200)), 0.3125);
        has("64 ÷ 51.2 = 1.25 s");
        has("64 ÷ 204.8 = 0.3125 s");
        // At 80% of the bandwidth a pass takes a quarter longer.
        assert_eq!(1.0 / 0.8, 1.25);
        has("A real pass takes about a quarter longer on either machine");
        has("reaches about 80% of the theoretical figure");
        // The empty channels of the question with several answers.
        assert_eq!(tidy(4.0 * channel_gbs(3200), 1), "102.4");
        has("8 × 25.6 = 204.8 GB/s where it had 102.4");
        let Answer::Multi { options, correct } = &question(&lesson, "more").answer else {
            panic!("more is not a question with several answers");
        };
        assert_eq!(
            (options.len(), correct.as_slice()),
            (5, [0, 2, 4].as_slice())
        );

        // The link to the GPU.
        let wide = link_gbs(16, 16);
        assert_eq!(tidy(wide, 1), "31.5");
        has("16 lanes × 16 Gbit/s × 128 ÷ 130 ÷ 8 bits = 31.5 GB/s");
        assert_eq!(tidy(link_gbs(16, 8), 2), "15.75");
        assert_eq!(tidy(link_gbs(16, 32), 0), "63");
        has("which makes 15.75 GB/s for the 16");
        has("which makes 63 GB/s");
        assert_eq!(link_gbs(8, 16) * 2.0, wide);
        let ratio = 1555.0 / wide;
        assert!((45.0..55.0).contains(&ratio), "{ratio}");
        has("1 555 GB/s, about fifty times the link");
        assert_eq!(2.0 * 32.0 * 3e9 / 1e9, 192.0);
        has("2 × 32 × 3 × 10⁹ = 192 GB/s");
        // Images through it.
        assert_eq!(Pipeline::VALUES, 150_528);
        let image = f64::from(Pipeline::VALUES * 4);
        assert_eq!(image, 602_112.0);
        has("3 × 224 × 224 = 150 528 values of 4 bytes are 602 112 bytes");
        for link in [31.5, wide] {
            assert!((asked(&lesson, "link") - link * 1e9 / image / 1e3).abs() < 0.1);
            assert_eq!((link * 1e9 / image / 100.0).round() * 100.0, 52_300.0);
            assert_eq!(
                (link * 1e9 / image * 4.0 / 1000.0).round() * 1000.0,
                209_000.0
            );
        }
        has("31.5 × 10⁹ ÷ 602 112 ≈ 52 300 images a second");
        has("four times as many: about 209 000");
    }

    #[test]
    fn channels_add_up() {
        let start = Channels::new(&fig("bw-channels"));
        assert_eq!(
            (start.name(), start.channels, start.cores),
            ("DDR4-3200", 4, 16)
        );
        assert_eq!(
            (start.each(), start.supply(), start.asked()),
            (256, 1024, 1600)
        );
        assert!(!start.fed());
        assert_eq!(start.share(), 64);
        let drawn = start.draw();
        for part in [
            "Memory channels: 4 in use, each DDR4-3200",
            "4 × 25.6 GB/s = 102.4 GB/s",
            "one channel: 3\u{202f}200 million transfers a second × 8 bytes",
            "The channels can carry 102.4 GB/s",
            "16 cores scanning at 10 GB/s each ask for 160 GB/s",
            "The cores get 102.4 of the 160 GB/s they ask for: 64%.",
            ">640 GB/s<",
            "lf-fill-bad",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // Four channels carry, eight slots stand empty.
        assert_eq!(drawn.matches(">25.6<").count(), 4);
        assert_eq!(drawn.matches("lf-muted\">0<").count(), 9);
        assert_eq!(
            start.readout(),
            "4 channels of DDR4-3200 can carry 4 × 25.6 = 102.4 GB/s at most; 16 cores scanning at 10 GB/s each ask for 160 GB/s, so they get 64% of what they ask for."
        );

        // Filled, the same socket feeds them.
        let mut full = start.clone();
        full.act(&set("channels", 8.0));
        assert!(full.fed() && full.reached("gbs=204.8&fed=1&channels=8"));
        assert!(
            full.readout()
                .ends_with("so the channels can feed them with 44.8 GB/s to spare.")
        );
        assert!(
            full.draw()
                .contains("The channels can feed them, with 44.8 GB/s to spare.")
        );
        assert!(!full.draw().contains("lf-fill-bad"));

        // Every type is its transfers × 8 bytes.
        for (option, (name, transfers)) in Channels::TYPES.into_iter().enumerate() {
            let mut socket = start.clone();
            socket.act(&choose("type", option));
            assert_eq!(socket.name(), name);
            assert_eq!(f64::from(socket.each()), channel_gbs(transfers) * 10.0);
            assert!(socket.reached(&format!("type={}", name.to_lowercase())));
            // The scale holds the fullest socket.
            assert!(Channels::SLOTS * socket.each() <= Channels::SCALE);
        }
        // And the most cores.
        assert_eq!(Channels::CORES * Channels::ASK * 10, Channels::SCALE);
        assert_eq!(
            Channels::TYPES.map(|(_, transfers)| tenths(transfers * 8 / 100)),
            ["19.2", "25.6", "38.4", "51.2"]
        );

        // The goal: 24 cores on the fewest channels of DDR5-4800.
        let lesson = bandwidth();
        let (mut socket, want) = goal(&lesson, "feed");
        assert!(!socket.reached(&want));
        assert!(socket.readout().contains("8 × 25.6 = 204.8 GB/s"));
        assert!(
            socket
                .readout()
                .ends_with("so they get 85% of what they ask for.")
        );
        socket.act(&choose("type", 2));
        assert!(socket.reached("fed=1&channels=8") && !socket.reached(&want));
        socket.act(&set("channels", 6.0));
        assert!(socket.reached("gbs=230.4&fed=0") && !socket.reached(&want));
        socket.act(&set("channels", 7.0));
        assert!(socket.reached(&want), "{}", socket.readout());
        assert!(socket.reached("gbs=268.8"));
        // Another number of cores is another question.
        socket.act(&set("cores", 25.0));
        assert!(socket.reached("fed=1") && !socket.reached(&want));
        // DDR4-3200 would need ten channels.
        let old = |channels: u32| {
            Channels::new(
                &fig("bw-channels")
                    .set("channels", channels)
                    .set("cores", 24),
            )
        };
        assert!(!old(9).fed() && old(10).fed());
        // On the full DDR4 socket the 21st core is the first to go short.
        let scanning =
            |cores: u32| Channels::new(&fig("bw-channels").set("channels", 8).set("cores", cores));
        assert!(scanning(20).fed() && !scanning(21).fed());

        // One of each reads as one.
        let one = Channels::new(&fig("bw-channels").set("channels", 1).set("cores", 1));
        assert_eq!(
            one.readout(),
            "1 channel of DDR4-3200 can carry 1 × 25.6 = 25.6 GB/s at most; 1 core scanning at 10 GB/s asks for 10 GB/s, so the channels can feed them with 15.6 GB/s to spare."
        );
        assert_eq!(tenths(1000), "100");
        assert_eq!(tenths(2048), "204.8");
        // A type is named without regard to case, and one that is not
        // known falls back.
        let named = |name: &str| Channels::new(&fig("bw-channels").set("type", name)).name();
        assert_eq!(named("ddr5-6400"), "DDR5-6400");
        assert_eq!(named("DDR3"), "DDR4-3200");
    }

    #[test]
    fn a_memory_bound_loop_stops_at_the_channels() {
        assert_eq!(speedup(4, 12.0, 100.0), 4.0);
        assert_eq!(speedup(9, 12.0, 100.0), 100.0 / 12.0);
        assert_eq!(speedup(64, 2.0, 400.0), 64.0);

        let lesson = bandwidth();
        let (mut run, want) = goal(&lesson, "half");
        assert!(!run.reached(&want));
        assert_eq!(
            run.readout(),
            "4 cores that each ask for 12 GB/s ask for 48 GB/s of the 100 GB/s the memory delivers, so the speed-up is the ideal 4× and the efficiency 100%: the channels fill at 9 cores."
        );
        // Only 17 cores is the answer.
        for cores in 1..=Saturate::CORES {
            run.act(&set("cores", f64::from(cores)));
            assert_eq!(run.reached(&want), cores == 17, "{cores}");
            assert_eq!(run.reached("full=1"), cores >= 9, "{cores}");
        }
        run.act(&set("cores", 16.0));
        assert!(run.readout().contains("the efficiency 52.1%"));
        run.act(&set("cores", 17.0));
        assert_eq!(
            run.readout(),
            "17 cores that each ask for 12 GB/s ask for 204 GB/s and the memory delivers 100 GB/s, so the speed-up is 8.33× and the efficiency 49%: the channels are full from 9 cores on."
        );
        let drawn = run.draw();
        for part in [
            "Speed-up against cores",
            "dashed: a compute-bound loop",
            "solid: this loop, memory-bound",
            "Asked: 17 × 12 = 204 GB/s. Delivered: 100 GB/s.",
            "The channels are full at 100 ÷ 12 = 8.33 cores.",
            "Speed-up 8.33× on 17 cores: efficiency 49%",
            "lf-fill-bad",
            "64 cores",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // Another loop or another machine is another answer.
        run.act(&set("demand", 10.0));
        assert!(!run.reached(&want));
        run.act(&set("demand", 12.0));
        run.act(&set("supply", 200.0));
        assert!(!run.reached(&want) && run.reached("eff_min=90"));

        // A loop that asks for less scales further on the same machine.
        let mut light = Saturate::new(&fig("bw-saturate").set("cores", 32).set("demand", 3));
        assert!(light.reached("eff_min=100&cores=32&full=0"));
        assert!(light.draw().contains("lf-fill-good"));
        light.act(&set("cores", 34.0));
        assert!(light.reached("full=1") && !light.reached("eff_min=100"));

        // The model, over every setting: the speed-up never falls with
        // more cores and the efficiency never rises, and the channels are
        // full from the knee on.
        for demand in Saturate::DEMAND.0..=Saturate::DEMAND.1 {
            for supply in (Saturate::SUPPLY.0..=Saturate::SUPPLY.1).step_by(10) {
                let at = |cores: u32| Saturate {
                    cores,
                    demand,
                    supply,
                };
                let knee = at(1).knee();
                assert!(knee * demand >= supply && (knee - 1) * demand < supply);
                for cores in 1..Saturate::CORES {
                    let (now, next) = (at(cores), at(cores + 1));
                    assert!(next.speedup() >= now.speedup());
                    assert!(next.efficiency() <= now.efficiency() + 1e-9);
                    assert_eq!(now.full(), cores >= knee);
                    assert!(now.efficiency() <= 100.0 + 1e-9);
                }
            }
        }
        // One core reads as one, and the sliders keep to their stops.
        let mut one = Saturate::new(&fig("bw-saturate").set("cores", 1));
        assert!(
            one.readout()
                .starts_with("1 core asks for 12 GB/s of the 100 GB/s")
        );
        assert!(
            one.draw()
                .contains("Speed-up 1× on 1 core: efficiency 100%")
        );
        one.act(&set("supply", 104.0));
        assert_eq!(one.supply, 100);
        one.act(&set("supply", 1000.0));
        one.act(&set("demand", 0.0));
        one.act(&set("cores", 500.0));
        assert_eq!((one.cores, one.demand, one.supply), (64, 1, 400));
        assert_eq!(
            Saturate::new(&fig("bw-saturate").set("supply", 255)).supply,
            250
        );
    }

    #[test]
    fn two_sockets_share_by_the_fair_rule() {
        let (node, link) = (Numa::NODE, Numa::LINK);
        let (own, zero) = ([[1.0, 0.0], [0.0, 1.0]], [[1.0, 0.0], [1.0, 0.0]]);
        let (crossed, half) = ([[0.0, 1.0], [1.0, 0.0]], [[0.5, 0.5], [0.5, 0.5]]);
        let both = [true, true];
        assert_eq!(fair(own, both, node, link), [100.0, 100.0]);
        assert_eq!(fair(own, [true, false], node, link), [100.0, 0.0]);
        // Everything on node 0: the link holds socket 1 at 40, and socket
        // 0 takes the rest of node 0's channels.
        assert_eq!(fair(zero, both, node, link), [60.0, 40.0]);
        assert_eq!(fair(zero, [false, true], node, link), [0.0, 40.0]);
        assert_eq!(fair(zero, [true, false], node, link), [100.0, 0.0]);
        assert_eq!(fair(crossed, both, node, link), [40.0, 40.0]);
        // Half of each socket's pages are remote: the link caps that half
        // at 40, and the local half keeps step with it.
        assert_eq!(fair(half, both, node, link), [80.0, 80.0]);
        assert_eq!(fair(half, [true, false], node, link), [80.0, 0.0]);
        // A link as wide as two nodes changes who is held back, not what
        // one node can give.
        assert_eq!(fair(zero, both, node, 2.0 * node), [50.0, 50.0]);
        assert_eq!(fair(half, both, node, 2.0 * node), [100.0, 100.0]);
        assert_eq!(fair(own, [false, false], node, link), [0.0, 0.0]);

        // No placement asks a node or the link for more than it has, and
        // what the nodes give is what the workers get.
        for machine in Numa::every() {
            for n in 0..2 {
                assert!(machine.given(n) <= node + 1e-9, "{}", machine.readout());
                assert!(machine.remote(n) <= link + 1e-9, "{}", machine.readout());
            }
            let given: f64 = (0..2).map(|n| machine.given(n)).sum();
            assert!((given - machine.total()).abs() < 1e-9);
            let local = machine.local(0) + machine.local(1);
            assert!((machine.total() - machine.crossing() - local).abs() < 1e-9);
        }
    }

    #[test]
    fn placement_decides_what_two_sockets_give() {
        let total = |placed, work| Numa { placed, work }.total();
        let (zero, one, both) = (Work::Socket(0), Work::Socket(1), Work::Both);
        assert_eq!(total(Placed::One, zero), 100.0);
        assert_eq!(total(Placed::One, one), 40.0);
        assert_eq!(total(Placed::One, both), 100.0);
        assert_eq!(total(Placed::Interleaved, zero), 80.0);
        assert_eq!(total(Placed::Interleaved, one), 80.0);
        assert_eq!(total(Placed::Interleaved, both), 160.0);
        assert_eq!(total(Placed::Same, zero), 100.0);
        assert_eq!(total(Placed::Same, one), 100.0);
        assert_eq!(total(Placed::Same, both), 200.0);
        assert_eq!(total(Placed::Other, zero), 100.0);
        assert_eq!(total(Placed::Other, one), 100.0);
        assert_eq!(total(Placed::Other, both), 80.0);
        assert_eq!(Numa::every().count(), 12);

        let lesson = bandwidth();
        let words = words(&lesson);
        let has = |part: &str| assert!(words.contains(part), "the lesson does not say {part}");
        has(
            "the channels of each node deliver 100 GB/s, the link carries 40 GB/s in each direction",
        );

        // As it starts: one thread wrote, both sockets read.
        let start = Numa::new(&fig("bw-numa"));
        assert_eq!((start.placed, start.work), (Placed::One, Work::Both));
        assert_eq!(start.rates(), [60.0, 40.0]);
        assert_eq!(
            start.readout(),
            "One thread on socket 0 wrote the array first, so every page is on node 0; the workers on both sockets get 100 GB/s of the machine's 200 GB/s: 60 GB/s from their own node and 40 GB/s through the link."
        );
        let drawn = start.draw();
        for part in [
            "One array, 16 pages: the number is the node that holds a page",
            "socket 0's workers read these",
            "socket 1's workers read these",
            "workers get 60 GB/s",
            "workers get 40 GB/s",
            "Node 0 memory",
            "gives 100 of 100 GB/s",
            "60 local + 40 remote",
            "Node 1 memory",
            "gives 0 of 100 GB/s",
            "0 local + 0 remote",
            "link: 40 GB/s each way",
            "The workers get 100 GB/s of the machine's 200 GB/s",
            "40 GB/s crosses the link, and node 1 gives nothing.",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        // Sixteen pages and node 0's own box are in node 0's colour.
        assert_eq!(drawn.matches("class=\"lf-c1\"").count(), 17);
        assert_eq!(drawn.matches("class=\"lf-c2\"").count(), 1);
        // One arrow up from node 0 and one across the link.
        assert_eq!(drawn.matches("<polygon").count(), 2);
        has(
            "With the array on one node and workers on both it is 100 GB/s, of which 40 cross the link",
        );

        // The worst: every byte through the link.
        let (mut machine, want) = goal(&lesson, "worst");
        assert!(!machine.reached(&want));
        machine.act(&choose("work", 1));
        assert!(machine.reached(&want), "{}", machine.readout());
        assert!(machine.reached("total=40&remote=40&placed=one&work=1"));
        assert!(machine.readout().ends_with(
            "the workers on socket 1 get 40 GB/s of the machine's 200 GB/s: 0 GB/s from their own node and 40 GB/s through the link."
        ));
        let drawn = machine.draw();
        assert!(drawn.contains("Every byte crosses the link, which carries 40 GB/s each way."));
        assert!(drawn.contains("no workers here"));
        assert!(drawn.contains("socket 1's workers read all of it"));
        assert!(drawn.contains("0 local + 40 remote"));
        assert_eq!(Numa::every().filter(Numa::worst).count(), 1);
        let least = total(Placed::One, one);
        assert_eq!(least / (2.0 * Numa::NODE), 0.2);
        assert!(least < total(Placed::Same, one) / 2.0);
        has(
            "its 40 GB/s is all the workers get: a fifth of the machine's 200 GB/s, and less than half of what one socket gives",
        );
        has("2 × 40 = 80 GB/s");
        // The runner-up: the halves swapped.
        machine.act(&choose("placed", 3));
        machine.act(&choose("work", 2));
        assert!(machine.reached("total=80&remote=80&placed=other&work=both"));
        assert!(!machine.reached(&want));
        let drawn = machine.draw();
        let (first, second) = (
            drawn
                .find("socket 1's workers read these")
                .expect("socket 1"),
            drawn
                .find("socket 0's workers read these")
                .expect("socket 0"),
        );
        assert!(first < second, "socket 1 reads the first half");
        assert_eq!(drawn.matches("<polygon").count(), 4);
        assert!(drawn.contains("Every byte crosses the link"));
        assert!(machine.readout().starts_with(
            "Each worker wrote a part first, but works on the part that the other socket wrote;"
        ));

        // The best: each worker wrote its own part.
        let (mut machine, want) = goal(&lesson, "full");
        assert!(!machine.reached(&want));
        for placed in 0..4 {
            for work in 0..3 {
                machine.act(&choose("placed", placed));
                machine.act(&choose("work", work));
                assert_eq!(machine.reached(&want), (placed, work) == (2, 2));
            }
        }
        machine.act(&choose("placed", 2));
        machine.act(&choose("work", 2));
        assert_eq!(
            machine.readout(),
            "Each worker wrote its own part first, so every page is on the node of the socket that reads it; the workers on both sockets get 200 GB/s of the machine's 200 GB/s: 200 GB/s from their own node and 0 GB/s through the link."
        );
        let drawn = machine.draw();
        assert!(drawn.contains("Every byte is local, and both nodes' channels run full."));
        assert!(drawn.contains(">idle<") && drawn.contains("100 local + 0 remote"));
        assert_eq!(drawn.matches("class=\"lf-c1\"").count(), 9);
        assert_eq!(drawn.matches("class=\"lf-c2\"").count(), 9);
        has("100 + 100 = 200 GB/s");
        // Moving the workers gives one node's worth at most.
        machine.act(&choose("work", 0));
        assert!(machine.reached("total=100&remote=0"));
        assert!(
            machine
                .draw()
                .contains("Every byte is local, but only node 0's channels are used.")
        );
        assert!(machine.readout().starts_with(
            "The workers wrote the array first and all of them are on socket 0, so every page is on node 0;"
        ));
        has("one node's channels give 100 GB/s, whichever socket you choose");

        // Interleaved at launch: 80 for each socket, and a loss for one.
        let mut dealt = Numa::new(&fig("bw-numa").set("placed", "interleaved"));
        assert_eq!(dealt.rates(), [80.0, 80.0]);
        assert!(dealt.reached("total=160&remote=80&total_min=150"));
        let drawn = dealt.draw();
        assert!(drawn.contains("80 GB/s crosses the link, which caps what each socket gets."));
        assert_eq!(drawn.matches("workers get 80 GB/s").count(), 2);
        assert_eq!(drawn.matches("40 local + 40 remote").count(), 2);
        assert!((0..Numa::PAGES).all(|p| dealt.page_node(p) == p % 2));
        has("80 GB/s for each socket, 160 GB/s in all");
        has("well above the 100 GB/s you started from");
        dealt.act(&choose("work", 0));
        assert!(dealt.reached("total=80&remote=40"));
        assert!(
            dealt
                .draw()
                .contains("40 GB/s crosses the link, which holds the local half back too.")
        );
        has("interleaving is a loss: 80 GB/s against the 100 GB/s they have locally");

        // Parameters name a placement, and nonsense falls back.
        let named = Numa::new(&fig("bw-numa").set("placed", "other").set("work", "1"));
        assert_eq!((named.placed, named.work), (Placed::Other, Work::Socket(1)));
        assert!((0..Numa::PAGES).all(|p| named.page_node(p) == 1));
        let odd = Numa::new(&fig("bw-numa").set("placed", "x").set("work", "7"));
        assert_eq!((odd.placed, odd.work), (Placed::One, Work::Both));
    }

    #[test]
    fn a_pipeline_runs_at_its_slowest_stage() {
        let lesson = bandwidth();
        let words = words(&lesson);
        let has = |part: &str| assert!(words.contains(part), "the lesson does not say {part}");

        // As it starts: JPEG files, a network disk, 4 workers.
        let start = Pipeline::new(&fig("bw-pipeline"));
        let rates = start.rates();
        assert_eq!((rates[0], rates[1]), (1000.0, 400.0));
        assert_eq!(whole_count(rates[2]), "52\u{202f}329");
        assert_eq!(start.rate(), 400.0);
        assert_eq!(start.limit(), Some(Stage::Workers));
        assert_eq!(
            start.readout(),
            "The storage delivers 1\u{202f}000 samples a second, 4 workers pass on 400 and the PCIe 4.0 ×16 link carries 52\u{202f}329: the pipeline runs at 400 samples a second, and the workers are the limit."
        );
        let drawn = start.draw();
        for part in [
            "Storage",
            "Workers (decode)",
            "Copy to the GPU",
            "0.1 GB/s ÷ 100 kB a file",
            "4 workers × 100 images a second",
            "PCIe 4.0 ×16: 31.5 GB/s ÷ 602 kB a tensor",
            "1\u{202f}000 a second",
            "400 a second",
            "52\u{202f}329 a second",
            "the limit",
            "samples a second, each mark ten times the last",
            "The pipeline delivers 400 samples a second",
            "The workers are the limit: each passes on 100 a second.",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert_eq!(drawn.matches("lf-fill-bad").count(), 1);
        assert_eq!(drawn.matches(">the limit<").count(), 1);
        has("JPEG files on a network disk that delivers 0.1 GB/s, and 4 workers");

        // More workers help until the storage is met: at 10 the two are
        // level, and from 11 the storage is the limit.
        let mut pipeline = start.clone();
        for workers in 1..=Pipeline::WORKERS {
            pipeline.act(&set("workers", f64::from(workers)));
            assert_eq!(pipeline.rate(), f64::from(100 * workers.min(10)));
            let limit = match workers {
                0..10 => Some(Stage::Workers),
                10 => None,
                _ => Some(Stage::Storage),
            };
            assert_eq!(pipeline.limit(), limit, "{workers}");
        }
        pipeline.act(&set("workers", 10.0));
        assert!(
            pipeline
                .readout()
                .ends_with("and the storage and the workers are level.")
        );
        let drawn = pipeline.draw();
        assert!(drawn.contains("The storage and the workers are level: neither limits alone."));
        assert_eq!(drawn.matches(">the limit<").count(), 2);
        pipeline.act(&set("workers", 32.0));
        assert!(
            pipeline
                .draw()
                .contains("The storage is the limit: more workers add nothing.")
        );
        assert!(pipeline.reached("limit=storage&rate=1000&workers=32"));

        // On fast storage 32 workers do what 16 cores can: 16 times one
        // worker, not 32.
        pipeline.act(&set("storage", 6.0));
        assert_eq!(pipeline.rate(), 1600.0);
        assert_eq!(pipeline.limit(), Some(Stage::Workers));
        let drawn = pipeline.draw();
        assert!(drawn.contains("32 workers on 16 cores: 16 × 100 images a second"));
        assert!(drawn.contains("All 16 cores are decoding: more workers add nothing."));
        assert!(drawn.contains("10 GB/s ÷ 100 kB a file"));
        let mut one = pipeline.clone();
        one.act(&set("workers", 1.0));
        assert_eq!(pipeline.rate() / one.rate(), 16.0);
        assert!(one.readout().contains("1 worker passes on 100"));
        has("32 workers on 16 cores do the work of 16");

        // With JPEG files the copy is never the limit, whatever is set.
        for storage in 0..Pipeline::STORAGE.len() {
            for workers in 1..=Pipeline::WORKERS {
                for link in 0..Pipeline::LINKS.len() {
                    let jpeg = Pipeline {
                        kind: 0,
                        storage,
                        workers,
                        link,
                    };
                    assert!(!jpeg.limits().contains(&Stage::Copy));
                    assert!(jpeg.rate() <= 1600.0);
                }
            }
        }
        let narrow = Pipeline {
            kind: 1,
            storage: 6,
            workers: 4,
            link: 0,
        };
        assert_eq!(whole_count(narrow.rates()[2]), "13\u{202f}082");
        assert_eq!(whole_count(narrow.rates()[1]), "16\u{202f}608");
        assert_eq!(f64::from(Pipeline::CORES) * Pipeline::DECODE, 1600.0);
        has(
            "so 16 cores manage 1 600, and the narrowest link here carries 13 082 `float32` images a second",
        );
        has("Then the workers can pass on 16 608 tensors a second, and the link carries 13 082");

        // The goal, by the way the explanation gives.
        let (mut pipeline, want) = goal(&lesson, "copylimit");
        assert!(!pipeline.reached(&want));
        pipeline.act(&choose("kind", 1));
        assert!(pipeline.reached("limit=storage&kind=f32") && !pipeline.reached(&want));
        assert!(
            pipeline
                .readout()
                .contains("the pipeline runs at 166 samples a second")
        );
        // Storage of 10 GB/s is level with what four workers can copy.
        pipeline.act(&set("storage", 6.0));
        assert!(
            pipeline
                .readout()
                .ends_with("and the storage and the workers are level.")
        );
        assert!(!pipeline.reached(&want));
        pipeline.act(&choose("link", 0));
        assert!(pipeline.reached(&want), "{}", pipeline.readout());
        assert!(pipeline.readout().ends_with(
            "the pipeline runs at 13\u{202f}082 samples a second, and the copy to the GPU is the limit."
        ));
        let drawn = pipeline.draw();
        for part in [
            "Workers (copy only)",
            "10 GB/s ÷ 602 kB a tensor",
            "memory lets 4 workers copy 10 GB/s ÷ 602 kB",
            "PCIe 3.0 ×8: 7.9 GB/s ÷ 602 kB a tensor",
            "The link to the GPU is the limit: it carries 7.9 GB/s.",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert_eq!(drawn.matches(">the limit<").count(), 1);
        // Faster storage keeps it so; a wider link does not.
        pipeline.act(&set("storage", 7.0));
        assert!(pipeline.reached(&want));
        pipeline.act(&choose("link", 1));
        assert!(pipeline.reached("limit=workers") && !pipeline.reached(&want));
        assert!(
            pipeline
                .draw()
                .contains("The workers only copy, and memory bandwidth caps them.")
        );
        // Too few workers, and they are the limit in their own right.
        pipeline.act(&choose("link", 0));
        pipeline.act(&set("workers", 3.0));
        assert!(pipeline.reached("limit=workers") && !pipeline.reached(&want));
        let drawn = pipeline.draw();
        assert!(drawn.contains("3 workers × 2.5 GB/s ÷ 602 kB a tensor"));
        assert!(drawn.contains("The workers are the limit: each passes on 4\u{202f}152 a second."));

        // Workers that only copy are memory-bound: the fourth is the last
        // that adds anything, on 16 cores.
        assert_eq!(Pipeline::PASS, 2.5);
        assert_eq!(Pipeline::HOST, 10.0);
        assert_eq!(Pipeline::MEMCPY / Pipeline::COPIES, Pipeline::PASS);
        assert_eq!(Pipeline::MEMORY / (Pipeline::COPIES * 2.0), Pipeline::HOST);
        has(
            "A worker that only copies passes on 2.5 GB/s in this model: a sample is copied about four times",
        );
        has("one core copies about 10 GB/s");
        has(
            "on a memory that moves 80 GB/s all the workers together pass on 80 ÷ (4 × 2) = 10 GB/s. The fourth worker is the last that adds anything",
        );
        has("on a machine with 16 cores and a memory that moves 80 GB/s");
        let copying = |workers: u32| Pipeline {
            kind: 1,
            storage: 7,
            workers,
            link: 3,
        };
        let image = f64::from(Pipeline::VALUES * 4);
        for workers in 1..=Pipeline::WORKERS {
            let passed = copying(workers).rates()[1];
            let bytes = (f64::from(workers) * Pipeline::PASS).min(Pipeline::HOST) * 1e9;
            assert!((passed - bytes / image).abs() < 1e-6, "{workers}");
            assert_eq!(copying(workers).capped(), workers >= 4);
            assert_eq!(
                copying(workers).limit(),
                Some(Stage::Workers),
                "storage of 20 GB/s and the widest link are out of the way"
            );
        }
        assert!(copying(3).rates()[1] < copying(4).rates()[1]);
        assert_eq!(copying(4).rates()[1], copying(64).rates()[1]);
        assert!(
            copying(16)
                .draw()
                .contains("memory lets 16 workers copy 10 GB/s ÷ 602 kB")
        );

        // One byte a value: four times the tensors through the same
        // storage, memory and link.
        let (wide, small) = (
            Pipeline {
                kind: 1,
                storage: 3,
                workers: 16,
                link: 2,
            },
            Pipeline {
                kind: 2,
                storage: 3,
                workers: 16,
                link: 2,
            },
        );
        for (a, b) in wide.rates().into_iter().zip(small.rates()) {
            assert!((b / a - 4.0).abs() < 1e-9);
        }
        assert!(small.draw().contains("1 GB/s ÷ 151 kB a tensor"));
        assert!(small.reached("kind=u8"));

        // The links are lanes × Gbit/s × 128 ÷ 130 ÷ 8.
        let gbs: Vec<String> = Pipeline::LINKS
            .iter()
            .map(|(_, lanes, gbit)| tidy(link_gbs(*lanes, *gbit), 1))
            .collect();
        assert_eq!(gbs, ["7.9", "15.8", "31.5", "63"]);
        // Parameters set a pipeline up.
        let set_up = Pipeline::new(
            &fig("bw-pipeline")
                .set("kind", "u8")
                .set("storage", 5)
                .set("workers", 100)
                .set("link", 9),
        );
        assert_eq!(
            (set_up.kind, set_up.storage, set_up.workers, set_up.link),
            (2, 5, 64, 3)
        );
    }
}
