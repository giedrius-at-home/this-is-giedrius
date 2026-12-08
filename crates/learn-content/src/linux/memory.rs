//! Lesson 5: virtual memory, page tables and the page cache.
//!
//! Its figures: an address walked through the page table, the reach of a
//! TLB, a process's pages with the frames behind them, and a machine's RAM
//! shared between programs and the page cache.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![memory()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "vm-walk" => Box::new(Walk::new(spec)),
        "vm-tlb" => Box::new(Tlb::new(spec)),
        "vm-touch" => Box::new(Touch::new(spec)),
        "vm-cache" => Box::new(PageCache::new(spec)),
        _ => return None,
    })
}

fn memory() -> Lesson {
    Lesson::new("linux", "memory", "Virtual memory and the page cache", 18)
        .summary("Read free and top correctly, explain an out-of-memory kill, and say why huge pages help a large model.")
        .text(
            "No address your program sees is an address in the RAM chips. A pointer holds a **virtual address**: a number in the process's own **address space**. Two processes can both use the address `0x7f3a1c2d4e58` and never see each other's data, because the processor translates every virtual address to a **physical** one before memory is reached. The caches lesson ended on this note; here is the mechanism.

Translation works in blocks called **pages**. Physical memory is cut into blocks of the same size, called **frames**. Ask your server for the size:

```bash
getconf PAGESIZE
```

```
4096
```

4 KiB is the page size on x86-64 and on most ARM64 Linux machines. macOS on Apple silicon answers `16384`: its pages are 16 KiB. Processors also offer **huge pages**, 2 MiB and 1 GiB on x86-64; they come back below.

For each process the kernel keeps a **page table**: the map from that process's pages to frames. The kernel writes it. A part of the processor, the **MMU** (memory management unit), reads it on every access to memory.",
        )
        .text(
            "One flat table with an entry for every page would be hopeless: a 48-bit address space in 4 KiB pages has 2³⁶ pages, and at 8 bytes an entry that is 512 GiB of table for each process. So the page table is a **tree**, and only the branches in use exist.

With 4 KiB pages a 48-bit address is cut into five fields:

- the low **12 bits** are the **offset** within the page, because 2¹² = 4 096;
- the other 36 bits are four **indices** of **9 bits**, one for each level of the tree.

Every table in the tree has 2⁹ = 512 entries of 8 bytes, so a table is exactly one page. A register in the processor (CR3 on x86-64, TTBR0 on ARM64) holds the frame of the top table, level 4. The level-4 index picks an entry there, which gives the frame of a level-3 table; the level-3 index picks an entry in that one; and so on down. The level-1 entry gives the frame of the page itself, and the physical address is the start of that frame plus the offset. The offset is never translated. This is the **page walk**: four reads of memory to find where one read should go.

You have cut an address like this before. A cache takes tag, set index and offset from the same bits: there the low 6 bits name a byte in a 64-byte line, here the low 12 name a byte in a 4 KiB page.

What one entry covers follows from the sizes. A level-1 entry maps one page, 4 KiB. A level-2 entry covers 512 of those, 2 MiB. A level-3 entry covers 512 × 2 MiB = 1 GiB. That is where the huge page sizes come from: a level-2 entry may point straight at a 2 MiB frame, and then the walk is one level shorter and the offset is 21 bits.",
        )
        .figure(
            fig("vm-walk"),
            "An address cut as the hardware cuts it, and the walk it causes. Press a hex digit and give it a new value, and watch which index moves. Then switch to 2 MiB pages: a level drops out and the offset grows.",
        )
        .goal(
            "index",
            "Change this address so that its level-1 index is 256 and its offset is 0xABC. Keep the pages at 4 KiB.",
            fig("vm-walk"),
            "page=4K&l1=256&offset=ABC",
            "The offset is the low 12 bits, which are exactly three hex digits: the address must end in ABC. This is why every boundary in `/proc/self/maps` ends in `000`: a mapping is made of whole pages.

The indices are 9 bits wide and a hex digit is 4, so they do not line up with digits. The level-1 index is bits 12 to 20: two whole digits and the lowest bit of a third. 256 is 1 0000 0000 in binary, so that lowest bit is on and the two digits are zero: 0x7F3A1C300ABC is one answer. Index 256 is the middle of a level-1 table, so this page starts 256 × 4 KiB = 1 MiB into the 2 MiB that the table maps.",
        )
        .hint("The offset is the last three hex digits. Above it, the level-1 index takes the next two digits and one bit more: 256 is that one bit on and the two digits 0.")
        .number(
            "tables",
            "A process has 1 GiB of memory mapped and in use, all of it in 4 KiB pages. Every page needs its own 8-byte entry in a level-1 table. How many MiB of level-1 tables is that?",
            2.0,
            "MiB",
            "1 GiB ÷ 4 KiB = 262 144 pages, and 262 144 × 8 bytes = 2 097 152 bytes: 2 MiB, which is 512 tables of one page each. The levels above add almost nothing: 512 tables need 512 entries at level 2, one more page.

So page tables cost about 0.2% of what they map, and a process with 100 GiB resident carries about 200 MiB of them. The kernel counts them: `PageTables` in `/proc/meminfo` for the whole machine, `VmPTE` in `/proc/<pid>/status` for one process. In 2 MiB pages the same 1 GiB needs 512 entries in all: one 4 KiB table.",
        )
        .hint("First count the pages: 1 GiB ÷ 4 KiB. Each needs 8 bytes.")
        .text(
            "Four reads of memory to find out where to make one would undo everything the caches lesson built. So the processor caches translations as well, in the **TLB** (translation lookaside buffer): a small table of recent pairs of page and frame, consulted on every access. On a hit the translation costs nothing you could measure. On a miss the MMU does the walk: up to four reads, each of which may itself miss the data caches.

A TLB is small. A core's first level has on the order of a hundred entries, and its second level one to three thousand. What matters is how much memory those entries cover, the TLB's **reach**:

```
reach = entries × page size
```

With 1 536 entries and 4 KiB pages the reach is 1 536 × 4 KiB = 6 MiB. A program that stays inside 6 MiB worth of pages never misses. One that jumps at random over 16 GiB, a large hash table or an embedding table looked up by token id, finds almost none of its pages there and pays for a walk on nearly every access.

The number of entries cannot grow much. The pages can.",
        )
        .figure(
            fig("vm-tlb").set("data", 4),
            "A model of a TLB's reach. Grow the data from 4 MiB to 16 GiB and watch the misses. Then change the page size. The share of misses assumes the accesses are spread evenly over the data, and the times are typical ones.",
        )
        .goal(
            "cover",
            "A hash table of 16 GiB is probed at random. Bring the share of accesses that miss the TLB under 1%. The table stays 16 GiB.",
            fig("vm-tlb").set("data", 16384),
            "data=16&miss_max=1",
            "With 4 KiB pages even 4 096 entries reach 16 MiB, a thousandth of the table. Pages of 2 MiB multiply the reach by 512: 1 536 entries reach 3 GiB, and the misses fall from 99.96% to about 81%. Each miss is cheaper too, since the walk has three levels and the tables it reads are small enough to stay in the cache. To cover all 16 GiB you need 1 GiB pages: 16 entries are enough.

Real cores keep a separate, much smaller set of entries for 1 GiB pages. On some Intel server generations it is only 16, which is exactly enough here.",
        )
        .hint("More entries barely help. What multiplies the reach by 512, and then by 512 again?")
        .text(
            "Linux gives a program bigger pages in two ways.

**Transparent huge pages** (THP): the kernel backs a large region with 2 MiB pages by itself, when it can find 2 MiB of free frames in a row. One file holds the policy:

```bash
cat /sys/kernel/mm/transparent_hugepage/enabled
```

```
always [madvise] never
```

The brackets mark the setting in force. With `madvise`, as on your server, a region gets huge pages only if the program asked for them with the `madvise` system call. `always` tries for every large region, and `never` turns the feature off. `grep AnonHugePages /proc/meminfo` shows how much memory is backed this way at the moment.

**Explicit huge pages** are set aside by the administrator, often at boot, and are the usual way to get 1 GiB pages.

For a model the gain is the one in the figure. 40 GiB of weights or of embeddings in 4 KiB pages is about 10 million pages, against a TLB of a couple of thousand entries. In 2 MiB pages it is 20 480 pages, with a shorter walk on each miss. The price: a huge page is resident all at once, so memory you barely touch is paid for 2 MiB at a time, and the kernel sometimes stalls while it moves pages about to make room for one. That is why some databases ask you to turn THP off.",
        )
        .text(
            "Now the other half: an entry in the page table may be **empty**.

When a program asks for memory, with `malloc` for a large block or with `mmap` directly, the kernel only records that a range of addresses now belongs to the process. No frame is handed out. The first time the program touches a page of the range, the MMU finds no entry and raises a **page fault**. The kernel takes a free frame, fills it with zeros, writes the entry and lets the instruction run again. The program notices nothing. This is **demand paging**.

A fault that needs no disk is a **minor fault** and takes about a microsecond. One that must read the page from disk is a **major fault**, and costs what the disk costs.

So every process has two sizes:

- its **virtual size**, every address it has reserved: `VSZ` in `ps`, `VIRT` in `top`;
- its **resident set size**, the pages that have a frame now: `RSS` in `ps`, `RES` in `top`.

```bash
ps -o pid,vsz,rss,comm -p $$
```

```
    PID    VSZ   RSS COMMAND
1346748   6080  3200 bash
```

Both are in KiB: this shell has reserved about 6 MiB and holds about 3 MiB. A page shared with other processes, such as one of the C library, counts in full in the RSS of each, so RSS values do not add up to the memory in use. **PSS** (proportional set size) splits every shared page among its users: `grep '^Pss:' /proc/<pid>/smaps_rollup`.",
        )
        .figure(
            fig("vm-touch"),
            "One process with room for 12 pages of addresses, on a machine with 16 frames. Reserve some pages, then press a page to write to it, and watch VSZ and RSS part ways.",
        )
        .goal(
            "lazy",
            "Bring the parent to a virtual size of 8 pages of which only 2 are resident.",
            fig("vm-touch"),
            "vsz=8&rss=2",
            "Reserve twice, then write to any two pages. Eight pages of addresses and two frames: the kernel has promised 32 KiB and delivered 8 KiB. `top` would show this process with a VIRT four times its RES, and nothing is wrong with it. RES is what the process costs the machine; VIRT is only what it may come to cost.",
        )
        .hint("Reserving changes VSZ only. A page becomes resident when you write to it.")
        .text(
            "The same on your server, with nothing but Python's standard library. This script reserves 128 MiB, then writes **one byte** into each page of the first 32 MiB:

```python
import mmap

def sizes():
    with open(\"/proc/self/status\") as f:
        return [line.split()[1] for line in f if line.startswith((\"VmSize\", \"VmRSS\"))]

m = mmap.mmap(-1, 128 * 2**20)        # anonymous memory, no file
print(\"reserved\", sizes())
for at in range(0, 32 * 2**20, mmap.PAGESIZE):
    m[at] = 1                          # one byte per page
print(\"touched \", sizes())
```

NumPy behaves the same way, because a large array is one `mmap` underneath. `np.empty(10**9)` returns at once: 8 GB reserved, nothing touched. `np.zeros(10**9)` is as quick, since a fresh page from the kernel is zero already. The time and the memory are spent when you write: `a[:] = 1` faults on every page of the array. (Try it with `10**8` on your server: 8 GB is more than it has to spare.) This is also why a process showing 40 GiB under VIRT may be perfectly healthy: read RES.",
        )
        .number(
            "onebyte",
            "Before you run the script: it prints `VmSize` and `VmRSS` twice, in kB. By how many MiB does `VmRSS` grow between the two lines?",
            32.0,
            "MiB",
            "Memory is handed out in whole pages. One byte written to a page makes all 4 KiB of it resident, so the 8 192 pages of the first 32 MiB each get a frame: 8 192 × 4 KiB = 32 MiB. The bytes written, 8 192 of them, are 8 KiB; that is not what RSS counts. On your server the script printed:

```
reserved ['148560', '11412']
touched  ['148560', '44180']
```

`VmSize` jumped by 128 MiB at the `mmap` and did not move again. `VmRSS` grew by 44 180 − 11 412 = 32 768 kB, and the kernel counted 8 192 more minor faults for the process, one for each page.",
        )
        .hint("How much of a page becomes resident when one byte of it is written?")
        .text(
            "The kernel hands out addresses freely because many are never touched. The sum of what all processes have reserved may be far more than the RAM: this is **overcommit**. Under the default setting only a single request larger than all of RAM and swap together is refused, so ten processes can each reserve 12 GiB on a 16 GiB machine.

The bill comes at a page fault. When the kernel needs a frame and can free none, not even by dropping cached files, it runs the **OOM killer** (out of memory). It gives every process a score, mostly the share of memory the process holds (`/proc/<pid>/oom_score`), and sends `SIGKILL` to the highest. Note who dies and when: the biggest process, at some later touch of a page. The `malloc` that asked for too much returned long ago.

What you see is little. The shell prints `Killed` and there is no traceback, because `SIGKILL` cannot be caught. The kernel log has the rest:

```bash
sudo dmesg -T | grep -i -E 'oom|killed process'
```

```bash
journalctl -k | grep -i 'killed process'
```

Look for a line that starts `Out of memory: Killed process 4242 (python)` and goes on with the sizes of the victim. On Ubuntu `dmesg` needs `sudo`, and `journalctl -k` shows kernel messages only to root and to members of the `adm` or `systemd-journal` group.

In a container or a Slurm job the limit is not the machine's RAM but the job's **cgroup** (the containers lesson). The kernel kills inside the group as soon as the group passes its limit, however much memory the node has free, and logs `Memory cgroup out of memory`. Docker then reports `OOMKilled`, and Slurm gives the job the state `OUT_OF_MEMORY`.",
        )
        .number(
            "status",
            "A training script is killed by the OOM killer. The shell that started it then runs `echo $?`. What number does it print?",
            137.0,
            "",
            "The kernel sent signal 9, `SIGKILL`, and a shell reports a process ended by signal n as 128 + n: 128 + 9 = 137. A container killed for memory exits with the same code in Docker and Kubernetes.

137 alone says only `SIGKILL`: someone typing `kill -9` produces it too. The kernel log tells the two apart. You can see the number without harming anything: `sh -c 'kill -9 $$'; echo $?` prints `Killed` and then 137.",
        )
        .hint("A shell reports death by signal n as 128 + n. Which signal does the OOM killer send?")
        .text(
            "`fork` makes a child that is a copy of its parent, memory included. Copying 30 GiB would take seconds, and it is not done. The child gets a copy of the *page table*, pointing at the same frames, and every writable page is marked read-only in both processes. Reads go on as before. The first **write** to a shared page faults, and the kernel copies that one page to a fresh frame for the writer. This is **copy-on-write**.

A PyTorch `DataLoader` with `num_workers=8` starts eight worker processes. When they are started by `fork` and the parent holds a 20 GiB dataset, the workers begin by sharing all of it, which costs almost nothing. Then memory creeps up, worker by worker. The cause is Python: every object keeps its **reference count** in its own header, and merely reading an object, taking it out of a list, writes that count. A write to the page means a copy of the page. Walk a list of a million small objects and every page they lie on ends up copied into every worker.

The fix is to keep the data out of Python objects. A NumPy array, an Arrow table or a memory-mapped file is one object with one count, and a reader never writes to its gigabytes of payload.

> `fork` was Python's default way to start a process on Linux up to version 3.13. Python 3.14, which your server runs, defaults to `forkserver`, as macOS has long defaulted to `spawn`: each worker then starts empty and gets its own copy of the dataset. You choose with the `DataLoader`'s `multiprocessing_context`.",
        )
        .goal(
            "cow",
            "The parent holds 8 resident pages. Fork a child, and then bring the two to share all but one page.",
            fig("vm-touch").set("pages", 8).set("touched", 8),
            "shared=7&frames=9",
            "The fork used no frame: 8 frames, mapped twice. One write, by either process, copied one page: 9 frames, 7 of them shared.

Now read the counters. RSS says 8 for the parent and 8 for the child, 16 pages, while only 9 frames are in use. Summing RSS over a `DataLoader`'s workers counts every shared page once for each worker and makes a healthy job look as if it were about to burst. PSS divides a shared page among its users, and it does add up: 4.5 + 4.5 = 9.",
        )
        .hint("Fork first. Then one write in the child, or in the parent, is enough.")
        .text(
            "A file can be mapped as well. `mmap` of a file puts the file's pages into the address space, and reads nothing yet. Touch a page, and a fault brings that page of the file in. This is how `np.memmap`, Arrow's memory-mapped files and safetensors open tens of GiB in an instant: they map the file and let page faults load what is used. The frames are the same for every process that maps the file, so eight workers mapping one 20 GiB file hold one copy between them.

Those frames belong to the **page cache**: the kernel's cache of file contents. Ordinary `read` and `write` go through it too. A file you have read stays in RAM for as long as nobody else needs the frames, so the second read never reaches the disk. RAM that holds nothing does no work, so on a machine that has been up for a while nearly all of it is page cache. Your server:

```bash
free -h
```

```
               total        used        free      shared  buff/cache   available
Mem:            11Gi       3.7Gi       140Mi       889Mi       8.9Gi       7.9Gi
Swap:             0B          0B          0B
```

- `free`: frames that hold nothing at all. It is small on a healthy machine.
- `buff/cache`: the page cache.
- `available`: the kernel's estimate of what programs could still get: `free` plus the cache that can be dropped. **This is the number to read.**
- `used`: what cannot be given up. Most of it is **anonymous** memory, the heaps and stacks of processes, which no file stands behind.
- `shared`: memory-backed files and shared memory. It sits inside `buff/cache` but cannot be dropped, which is why `available` here is less than `free` plus `buff/cache`.

macOS has no `free`; `vm_stat` prints the same kind of counts, in pages.",
        )
        .figure(
            fig("vm-cache"),
            "A machine with 16 GiB and no swap. Press a file to read it, and press it again. Then allocate memory for your process and see what gives way first, and what happens when nothing is left to give.",
        )
        .goal(
            "available",
            "Bring the machine to a state where `free` is at most 1 GiB while `available` is at least 12 GiB.",
            fig("vm-cache"),
            "free_max=1&available_min=12",
            "Read all three files: 14 GiB of page cache, nothing free, and 14 GiB available, because every one of those cached pages can be dropped the moment a program needs the frame. This is the normal state of a busy machine, and exactly what your server's `free -h` shows. An alert on `free` would fire all day on a healthy file server; alert on `available`.

Go on allocating and the cache gives way 2 GiB at a time, the file read longest ago first. Only when there is no cache left to drop does the OOM killer act.",
        )
        .hint("Reading a file fills the cache. What does a cached page count as: free, or available?")
        .text(
            "Writes go through the cache too. `write` copies your bytes into pages of the cache, marks them **dirty** and returns. The kernel writes them to disk later, within about 30 seconds by default. That is fast, and a risk: after a power cut, data that was only in RAM is gone. `sync` flushes everything. A program that must not lose data calls `fsync` on the file and waits for it: a database does at every commit, and a careful checkpoint writer does before it renames the new file over the old one.

For a benchmark you sometimes want a cold cache. Root can drop the clean cache:

```bash
sync; echo 3 | sudo tee /proc/sys/vm/drop_caches
```

It is harmless, only slow afterwards, since everything has to be read from disk again. You never need it to get memory back: the kernel gives up cache by itself the moment a program asks.

Dropping a clean file page costs nothing, because the file still has the data. An anonymous page has no file. If the machine has **swap**, the kernel can write idle anonymous pages there and reuse their frames, and touching one later is a major fault. Remember the ladder: memory answers in about 100 ns, an NVMe SSD in about 100 µs. A page that comes back from swap costs a thousand memory reads, and a machine that swaps in earnest spends its time on those. It still answers, only so slowly that it seems dead. This is why many servers, yours among them (`Swap: 0B`), run without swap and let the OOM killer end things quickly.",
        )
        .multi(
            "reading",
            "A training job runs on a node with 64 GiB and no swap. `top` shows the job with VIRT 80.0g and RES 20.0g. `free -h` shows total 62Gi, used 22Gi, free 310Mi, buff/cache 41Gi and available 40Gi. Tick every statement that is true.",
            &[
                "The node is almost out of memory: only 310 MiB is free.",
                "A VIRT larger than the node's RAM is not a fault in itself: reserved pages take no frame until they are touched.",
                "About 40 GiB can still be handed to programs, most of it by dropping page cache.",
                "If the job goes on to touch the other 60 GiB it has reserved, a process will be OOM-killed.",
                "Reading the dataset's files again would be slow now, because the cache is full.",
            ],
            &[1, 2, 3],
            "`free` is small because the kernel has put the idle RAM to work as page cache; `available`, 40 GiB, is what counts. A full cache is not a slow one: it is full of the files just read, so reading them again is served from RAM.

VIRT is only a reservation, and 80 GiB on a 64 GiB node is allowed by overcommit. It becomes a problem when it is used: touching 60 GiB more needs 60 GiB of frames, only 40 GiB can be found, and there is no swap to move anything out to. The kernel will drop all the cache, and then kill the process with the highest score, which is the job.",
        )
        .text(
            "**What you can do now**

- Cut a virtual address into its four 9-bit indices and its offset, and say what a page walk reads.
- Work out a TLB's reach, and say when 2 MiB or 1 GiB pages pay off.
- Tell reserved from resident memory in `top` and `ps`, and predict RSS from what a program has touched.
- Recognise an OOM kill (`Killed`, status 137, the kernel log), and know that in a container the limit is the cgroup's.
- Say why forked workers share memory at first, why Python un-shares it, and how a memory-mapped file avoids both the copy and the load.
- Read `free -h`: `available` is the number, and a small `free` is normal.

Next: the first lab, on a live machine; then ssh and tmux.",
        )
}

const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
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

// The page walk.

/// A virtual address has 48 bits: four indices of 9 and an offset of 12.
const ADDRESS_BITS: u32 = 48;
const INDEX_BITS: u32 = 9;
const SMALL_OFFSET: u32 = 12;
/// An entry of a page table is 8 bytes, so 512 of them fill a 4 KiB page.
const ENTRY_BYTES: u64 = 8;
/// The top of the tree, and how many levels it has with 4 KiB pages.
const TOP_LEVEL: u32 = 4;

/// A size of page the hardware can map with one entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageSize {
    /// 4 KiB: mapped by a level-1 entry.
    Small,
    /// 2 MiB: mapped by a level-2 entry.
    Huge,
    /// 1 GiB: mapped by a level-3 entry.
    Giant,
}

impl PageSize {
    const ALL: [Self; 3] = [Self::Small, Self::Huge, Self::Giant];

    /// The level whose entry maps a page of this size (1 is the lowest).
    pub fn last_level(self) -> u32 {
        match self {
            Self::Small => 1,
            Self::Huge => 2,
            Self::Giant => 3,
        }
    }

    pub fn offset_bits(self) -> u32 {
        SMALL_OFFSET + INDEX_BITS * (self.last_level() - 1)
    }

    pub fn bytes(self) -> u64 {
        1 << self.offset_bits()
    }

    /// How many tables a walk reads.
    pub fn levels(self) -> u32 {
        TOP_LEVEL + 1 - self.last_level()
    }

    fn name(self) -> &'static str {
        match self {
            Self::Small => "4 KiB",
            Self::Huge => "2 MiB",
            Self::Giant => "1 GiB",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Small => "4K",
            Self::Huge => "2M",
            Self::Giant => "1G",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|p| p.key().eq_ignore_ascii_case(key))
            .unwrap_or(Self::Small)
    }

    fn at(option: usize) -> Self {
        Self::ALL[option.min(Self::ALL.len() - 1)]
    }

    fn option(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// How much memory one entry of a table at `level` covers: 4 KiB at
/// level 1, and 512 times more at each level above.
pub fn covers(level: u32) -> u64 {
    1 << (SMALL_OFFSET + INDEX_BITS * (level - 1))
}

/// The index `address` gives into the table at `level` (4 is the top).
pub fn index(address: u64, level: u32) -> u64 {
    (address / covers(level)) & ((1 << INDEX_BITS) - 1)
}

/// The part of `address` that is not translated.
pub fn offset(address: u64, page: PageSize) -> u64 {
    address & (page.bytes() - 1)
}

/// The figure's machine has 16 GiB: this many 4 KiB frames.
const WALK_FRAMES: u64 = 1 << 22;

/// A fixed scramble (the finishing step of SplitMix64), so that the
/// made-up page table gives the same answer for the same page every time.
fn mix(seed: u64) -> u64 {
    let mut x = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// The frame where the made-up tree keeps the table of `level` that
/// `address` is looked up in. It depends only on the bits above that
/// level's index, as in a real tree; the top table is the same for all.
fn table_frame(address: u64, level: u32) -> u64 {
    let above = if level >= TOP_LEVEL {
        0
    } else {
        address / covers(level + 1)
    };
    mix(above * 8 + u64::from(level)) % WALK_FRAMES
}

/// The first 4 KiB frame of the page the made-up tree maps `address` to.
/// A huge page is as many frames in a row, starting on its own boundary.
fn page_frame(address: u64, page: PageSize) -> u64 {
    let frames = page.bytes() / (4 * KIB);
    (mix((address / page.bytes()) ^ 0x5EED) % (WALK_FRAMES / frames)) * frames
}

/// The physical address the made-up tree gives `address`.
fn physical(address: u64, page: PageSize) -> u64 {
    page_frame(address, page) * 4 * KIB + offset(address, page)
}

/// Addresses to start from, as they look on x86-64 Linux, and zero.
const WALK_PRESETS: [(&str, u64); 4] = [
    ("A library", 0x7F3A_1C2D_4E58),
    ("The program", 0x55D4_C0A0_1A2C),
    ("The stack", 0x7FFD_4A3B_9C14),
    ("Zero", 0),
];

/// The address is written as this many hex digits.
const HEX_DIGITS: usize = (ADDRESS_BITS / 4) as usize;

/// One field of the address, as the drawing shows it.
struct Field {
    name: String,
    value: String,
    low: u32,
    bits: u32,
    class: &'static str,
}

/// The tint of each level, 1 to 4, and of the offset: the offset keeps the
/// colour it had in the cache lesson.
const LEVEL_CLASS: [&str; 4] = ["lf-c5", "lf-c3", "lf-c2", "lf-c1"];
const OFFSET_CLASS: &str = "lf-c4";

/// A 48-bit virtual address, cut into indices and offset, and the walk
/// through a page table that it causes.
#[derive(Clone, Debug)]
pub struct Walk {
    address: u64,
    page: PageSize,
    /// The hex digit a picked value replaces, 0 on the left.
    selected: usize,
}

impl Walk {
    /// `preset` picks the starting address (0 to 3), `addr` gives one
    /// outright, and `page` is `4K`, `2M` or `1G`.
    pub fn new(spec: &FigureSpec) -> Self {
        let preset = usize::try_from(spec.whole("preset", 0).clamp(0, 3)).unwrap_or(0);
        let address = u64::try_from(spec.whole("addr", -1))
            .map_or(WALK_PRESETS[preset].1, |a| a & ((1 << ADDRESS_BITS) - 1));
        Self {
            address,
            page: PageSize::from_key(spec.text("page", "4K")),
            selected: 0,
        }
    }

    fn digit(&self, at: usize) -> u64 {
        (self.address >> (4 * (HEX_DIGITS - 1 - at))) & 0xF
    }

    fn set_digit(&mut self, at: usize, value: u64) {
        let shift = 4 * (HEX_DIGITS - 1 - at);
        self.address = (self.address & !(0xF << shift)) | ((value & 0xF) << shift);
    }

    fn offset_text(&self) -> String {
        let digits = self.page.offset_bits().div_ceil(4) as usize;
        format!("0x{:0digits$X}", offset(self.address, self.page))
    }

    /// The levels a walk reads, from the top down.
    fn walked(&self) -> impl Iterator<Item = u32> {
        (self.page.last_level()..=TOP_LEVEL).rev()
    }

    /// The fields from the highest bits to the lowest.
    fn fields(&self) -> Vec<Field> {
        let mut fields: Vec<Field> = self
            .walked()
            .map(|level| Field {
                name: format!("level {level}"),
                value: index(self.address, level).to_string(),
                low: SMALL_OFFSET + INDEX_BITS * (level - 1),
                bits: INDEX_BITS,
                class: LEVEL_CLASS[(level - 1) as usize],
            })
            .collect();
        fields.push(Field {
            name: format!("offset, {} bits", self.page.offset_bits()),
            value: self.offset_text(),
            low: 0,
            bits: self.page.offset_bits(),
            class: OFFSET_CLASS,
        });
        fields
    }

    /// Where the entry read at `level` leads.
    fn leads_to(&self, level: u32) -> String {
        if level > self.page.last_level() {
            format!(
                "→ level-{} table in frame 0x{:X}",
                level - 1,
                table_frame(self.address, level - 1)
            )
        } else {
            let frame = page_frame(self.address, self.page);
            match self.page {
                PageSize::Small => format!("→ the page, in frame 0x{frame:X}"),
                page => format!("→ {} page at frame 0x{frame:X}", page.name()),
            }
        }
    }

    fn address_text(&self) -> String {
        format!("0x{:012X}", self.address)
    }

    fn physical_text(&self) -> String {
        format!("0x{:09X}", physical(self.address, self.page))
    }
}

impl Figure for Walk {
    fn size(&self) -> (u32, u32) {
        (400, 302)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "a 48-bit virtual address: press a digit, then pick its value",
        );
        let (left, unit) = (8.0, 8.0);
        for at in 0..HEX_DIGITS {
            let x = left + 4.0 * unit * at as f64;
            let value = self.digit(at);
            let chosen = at == self.selected;
            let label = format!("Hex digit {} of 12, now {value:X}: choose it", at + 1);
            svg.hit(&format!("digit:{at}"), &label, |s| {
                s.rect(
                    (x + 1.5, 20.0, 29.0, 30.0),
                    5.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text((x + 16.0, 42.0), "lf-mid lf-digit", &format!("{value:X}"));
            });
        }
        // One cell for each bit under its hex digit, tinted by its field;
        // a bit that is 1 has a dark mark.
        let fields = self.fields();
        for field in &fields {
            for bit in field.low..field.low + field.bits {
                let x = left + unit * f64::from(ADDRESS_BITS - 1 - bit);
                svg.rect((x + 0.5, 55.0, unit - 1.0, 13.0), 1.5, field.class);
                if self.address >> bit & 1 == 1 {
                    svg.rect((x + 2.0, 57.5, unit - 4.0, 8.0), 1.0, "lf-on");
                }
            }
            let from = left + unit * f64::from(ADDRESS_BITS - field.low - field.bits);
            let to = left + unit * f64::from(ADDRESS_BITS - field.low);
            svg.path(
                &format!("M{} 71 v5 H{} v-5", from + 1.0, to - 2.0),
                "lf-none lf-line",
            );
            let middle = (from + to) / 2.0;
            svg.text((middle, 90.0), "lf-mid lf-small lf-muted", &field.name);
            svg.text((middle, 105.0), "lf-mid lf-bold lf-mono", &field.value);
        }
        svg.text(
            (200.0, 124.0),
            "lf-mid lf-small lf-muted",
            "the page walk: the MMU reads one entry at each level",
        );
        for level in (1..=TOP_LEVEL).rev() {
            let y = 130.0 + 32.0 * f64::from(TOP_LEVEL - level);
            if level < self.page.last_level() {
                svg.rect((8.0, y, 384.0, 28.0), 5.0, "lf-box");
                svg.text(
                    (16.0, y + 18.0),
                    "lf-small lf-muted",
                    &format!(
                        "level {level} table: not read, a level-{} entry maps {}",
                        self.page.last_level(),
                        self.page.name()
                    ),
                );
                continue;
            }
            svg.rect(
                (8.0, y, 384.0, 28.0),
                5.0,
                LEVEL_CLASS[(level - 1) as usize],
            );
            svg.text(
                (16.0, y + 18.0),
                "lf-small",
                &format!("level {level} table"),
            );
            svg.text(
                (100.0, y + 18.5),
                "lf-bold lf-mono",
                &format!("entry {}", index(self.address, level)),
            );
            svg.text((384.0, y + 18.0), "lf-end lf-small", &self.leads_to(level));
        }
        svg.text(
            (200.0, 277.0),
            "lf-mid lf-big",
            &format!("physical address {}", self.physical_text()),
        );
        svg.text(
            (200.0, 295.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "frame 0x{:X} × 4 KiB + offset {} · {} of memory",
                page_frame(self.address, self.page),
                self.offset_text(),
                counted(self.page.levels() as usize, "read", "reads")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let preset = WALK_PRESETS.iter().position(|p| p.1 == self.address);
        let names: Vec<&str> = WALK_PRESETS.iter().map(|p| p.0).collect();
        vec![
            pick(
                "digit",
                "Chosen digit",
                &[
                    "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F",
                ],
                self.digit(self.selected) as usize,
            ),
            pick("preset", "Start from", &names, preset.unwrap_or(usize::MAX)),
            pick(
                "page",
                "Page size",
                &["4 KiB", "2 MiB", "1 GiB"],
                self.page.option(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(preset) = action.picked("preset") {
            self.address = WALK_PRESETS[preset.min(WALK_PRESETS.len() - 1)].1;
            self.selected = 0;
        }
        if let Some(page) = action.picked("page") {
            self.page = PageSize::at(page);
        }
        if let Some(at) = action.hit("digit:").and_then(|d| d.parse::<usize>().ok())
            && at < HEX_DIGITS
        {
            self.selected = at;
        }
        if let Some(value) = action.picked("digit")
            && value < 16
        {
            // Set the chosen digit and move on to the next, as typing does.
            self.set_digit(self.selected, value as u64);
            self.selected = (self.selected + 1).min(HEX_DIGITS - 1);
        }
    }

    fn readout(&self) -> String {
        let indices: Vec<String> = self
            .walked()
            .map(|level| format!("level-{level} index {}", index(self.address, level)))
            .collect();
        format!(
            "With {} pages the address {} has {} and the {}-bit offset {}: {} lead to frame 0x{:X}, so the physical address is {} (the figure makes up the frame numbers).",
            self.page.name(),
            self.address_text(),
            indices.join(", "),
            self.page.offset_bits(),
            self.offset_text(),
            counted(self.page.levels() as usize, "read", "reads"),
            page_frame(self.address, self.page),
            self.physical_text()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let hex = |want: &str| {
            u64::from_str_radix(want.trim_start_matches("0x").trim_start_matches("0X"), 16)
        };
        let index_is = |level: u32, want: &str| {
            level >= self.page.last_level() && want.parse() == Ok(index(self.address, level))
        };
        all_wanted(goal, |key, want| match key {
            "l1" => index_is(1, want),
            "l2" => index_is(2, want),
            "l3" => index_is(3, want),
            "l4" => index_is(4, want),
            "offset" => hex(want) == Ok(offset(self.address, self.page)),
            "addr" => hex(want) == Ok(self.address),
            "page" => want.eq_ignore_ascii_case(self.page.key()),
            "reads" => want.parse() == Ok(self.page.levels()),
            _ => false,
        })
    }
}

// The TLB's reach.

/// How much memory a TLB of `entries` covers with pages of `page` bytes.
pub fn reach(entries: u64, page: u64) -> u64 {
    entries * page
}

/// The share of accesses that miss the TLB when a program touches `data`
/// bytes evenly at random: the part of the data outside the reach. A
/// model: a real program's accesses are never spread quite evenly.
pub fn miss_share(reach: u64, data: u64) -> f64 {
    (1.0 - reach as f64 / data as f64).max(0.0)
}

/// The bytes of entries that the tables of `level` hold to map `data`
/// bytes of memory.
pub fn entry_bytes(data: u64, level: u32) -> u64 {
    data.div_ceil(covers(level)) * ENTRY_BYTES
}

/// The model's cost of one read of a walk: entries that fit in about an
/// L2 cache are read from the cache, the rest from main memory. Typical
/// times, as on the ladder of the caches lesson.
const CACHE_HOLDS: u64 = MIB;
const CACHED_NS: f64 = 4.0;
const MEMORY_NS: f64 = 100.0;

fn read_ns(entries: u64) -> f64 {
    if entries <= CACHE_HOLDS {
        CACHED_NS
    } else {
        MEMORY_NS
    }
}

/// The model's time for one walk of the tables that map `data` bytes.
pub fn walk_ns(data: u64, page: PageSize) -> f64 {
    (page.last_level()..=TOP_LEVEL)
        .map(|level| read_ns(entry_bytes(data, level)))
        .sum()
}

/// The numbers of entries the slider stops at.
const TLB_ENTRIES: [u64; 11] = [16, 32, 64, 128, 256, 512, 1024, 1536, 2048, 3072, 4096];
/// The data is 2 to this power bytes: 1 MiB to 1 TiB.
const TLB_DATA: (u32, u32) = (20, 40);

/// A TLB's reach against the data a program walks at random.
#[derive(Clone, Debug)]
pub struct Tlb {
    /// Which of [`TLB_ENTRIES`].
    entries: usize,
    page: PageSize,
    /// The data's size as a power of two.
    data: u32,
}

impl Tlb {
    /// `entries` (the nearest stop), `page` (`4K`, `2M` or `1G`) and
    /// `data` in MiB.
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted = u64::try_from(spec.whole("entries", 1536)).unwrap_or(1536);
        let entries = (0..TLB_ENTRIES.len())
            .min_by_key(|i| TLB_ENTRIES[*i].abs_diff(wanted))
            .unwrap_or(7);
        let mib = u64::try_from(spec.whole("data", 16384).max(1)).unwrap_or(16384);
        Self {
            entries,
            page: PageSize::from_key(spec.text("page", "4K")),
            data: (mib.ilog2() + 20).clamp(TLB_DATA.0, TLB_DATA.1),
        }
    }

    fn count(&self) -> u64 {
        TLB_ENTRIES[self.entries]
    }

    fn data_bytes(&self) -> u64 {
        1 << self.data
    }

    fn reach(&self) -> u64 {
        reach(self.count(), self.page.bytes())
    }

    fn miss(&self) -> f64 {
        miss_share(self.reach(), self.data_bytes())
    }

    fn walk(&self) -> f64 {
        walk_ns(self.data_bytes(), self.page)
    }

    /// What translation adds to the average access.
    fn added(&self) -> f64 {
        self.miss() * self.walk()
    }

    fn miss_text(&self) -> String {
        format!("{}%", tidy(self.miss() * 100.0, 2))
    }
}

impl Figure for Tlb {
    fn size(&self) -> (u32, u32) {
        (400, 284)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (reach, data) = (self.reach(), self.data_bytes());
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "the data a program jumps around in at random",
        );
        svg.rect((8.0, 20.0, 384.0, 26.0), 5.0, "lf-box");
        let covered = (reach as f64 / data as f64).min(1.0);
        svg.rect(
            (8.0, 20.0, (384.0 * covered).max(2.0), 26.0),
            5.0,
            "lf-fill-good",
        );
        svg.text(
            (8.0, 62.0),
            "lf-small lf-good",
            &format!("within the TLB's reach: {}", bytes(reach.min(data) as f64)),
        );
        svg.text(
            (392.0, 62.0),
            "lf-end lf-small",
            &format!("data: {}", bytes(data as f64)),
        );
        svg.text(
            (200.0, 88.0),
            "lf-mid lf-big",
            &format!(
                "reach = {} × {} = {}",
                grouped(u128::from(self.count())),
                self.page.name(),
                bytes(reach as f64)
            ),
        );
        let misses = if reach >= data {
            "the reach covers all the data: no misses".to_owned()
        } else {
            format!(
                "misses ≈ 1 − {} ÷ {} = {} of accesses",
                bytes(reach as f64),
                bytes(data as f64),
                self.miss_text()
            )
        };
        svg.text((200.0, 108.0), "lf-mid", &misses);
        svg.text(
            (200.0, 130.0),
            "lf-mid lf-small lf-muted",
            "a miss walks the page table: one read at each level",
        );
        for level in (1..=TOP_LEVEL).rev() {
            let y = 137.0 + 24.0 * f64::from(TOP_LEVEL - level);
            if level < self.page.last_level() {
                svg.rect((8.0, y, 384.0, 20.0), 4.0, "lf-box");
                svg.text(
                    (16.0, y + 14.0),
                    "lf-small lf-muted",
                    &format!("level {level}: not read with {} pages", self.page.name()),
                );
                continue;
            }
            let entries = entry_bytes(data, level);
            let cached = entries <= CACHE_HOLDS;
            svg.rect(
                (8.0, y, 384.0, 20.0),
                4.0,
                if cached { "lf-c2" } else { "lf-fill-warn" },
            );
            svg.text(
                (16.0, y + 14.0),
                "lf-small",
                &format!("level {level}: {} of entries", bytes(entries as f64)),
            );
            svg.text(
                (384.0, y + 14.0),
                "lf-end lf-small",
                &if cached {
                    format!("fits in the cache: {} ns", tidy(CACHED_NS, 0))
                } else {
                    format!("from main memory: {} ns", tidy(MEMORY_NS, 0))
                },
            );
        }
        svg.text(
            (200.0, 250.0),
            "lf-mid",
            &format!(
                "a walk ≈ {} ns, paid on {} of accesses",
                tidy(self.walk(), 0),
                self.miss_text()
            ),
        );
        svg.text(
            (200.0, 273.0),
            "lf-mid lf-big",
            &format!("translation adds ≈ {} ns per access", tidy(self.added(), 1)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "entries",
                "TLB entries",
                (0.0, (TLB_ENTRIES.len() - 1) as f64, 1.0),
                self.entries as f64,
                grouped(u128::from(self.count())),
            ),
            pick(
                "page",
                "Page size",
                &["4 KiB", "2 MiB", "1 GiB"],
                self.page.option(),
            ),
            slider(
                "data",
                "Data walked at random",
                (f64::from(TLB_DATA.0), f64::from(TLB_DATA.1), 1.0),
                f64::from(self.data),
                bytes(self.data_bytes() as f64),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("entries") {
            self.entries = stop(value, 0, TLB_ENTRIES.len() as u32 - 1) as usize;
        }
        if let Some(page) = action.picked("page") {
            self.page = PageSize::at(page);
        }
        if let Some(value) = action.set("data") {
            self.data = stop(value, TLB_DATA.0, TLB_DATA.1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "A TLB of {} entries with {} pages reaches {}. Jumping at random over {}, about {} of accesses miss it (a model: 1 − reach ÷ data); a miss walks {}, about {} ns, so translation adds about {} ns to the average access.",
            grouped(u128::from(self.count())),
            self.page.name(),
            bytes(self.reach() as f64),
            bytes(self.data_bytes() as f64),
            self.miss_text(),
            counted(self.page.levels() as usize, "level", "levels"),
            tidy(self.walk(), 0),
            tidy(self.added(), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let percent = self.miss() * 100.0;
        all_wanted(goal, |key, want| match key {
            // The data's size in GiB.
            "data" => want
                .parse::<f64>()
                .is_ok_and(|gib| gib * GIB as f64 == self.data_bytes() as f64),
            "page" => want.eq_ignore_ascii_case(self.page.key()),
            "entries" => want.parse() == Ok(self.count()),
            "miss_max" => want.parse::<f64>().is_ok_and(|bound| percent <= bound),
            "miss_min" => want.parse::<f64>().is_ok_and(|bound| percent >= bound),
            _ => false,
        })
    }
}

// Pages and the frames behind them.

/// The figure's address space has room for this many pages, the machine
/// has this many frames, and pages are reserved and freed in blocks.
const SLOTS: usize = 12;
const FRAMES: usize = 16;
const BLOCK: usize = 4;

/// One page of a process's address space.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Not part of the process: touching it is a segmentation fault.
    Unmapped,
    /// Reserved, with no frame yet.
    Reserved,
    /// Backed by this frame.
    Frame(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Parent,
    Child,
}

impl Who {
    fn name(self) -> &'static str {
        match self {
            Self::Parent => "parent",
            Self::Child => "child",
        }
    }
}

/// What the last action did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touched {
    Nothing,
    Reserved,
    Full,
    Freed {
        frames: usize,
    },
    NothingToFree,
    Fault {
        who: Who,
        page: usize,
        frame: usize,
    },
    Copied {
        who: Who,
        page: usize,
        from: usize,
        to: usize,
    },
    Wrote {
        who: Who,
        page: usize,
        frame: usize,
    },
    Segfault {
        who: Who,
        page: usize,
    },
    NoFrame {
        who: Who,
        page: usize,
    },
    Forked {
        shared: usize,
    },
    ChildEnded {
        frames: usize,
    },
}

/// A process's pages, the machine's frames, and what reserving, touching
/// and forking do to each.
#[derive(Clone, Debug)]
pub struct Touch {
    parent: [Page; SLOTS],
    child: Option<[Page; SLOTS]>,
    /// How many pages point at each frame.
    users: [u8; FRAMES],
    faults: usize,
    copies: usize,
    last: Touched,
    /// How it started: pages reserved, pages touched, and a child or not.
    start: (usize, usize, bool),
}

impl Touch {
    /// `pages` are reserved at the start (in blocks of four), the first
    /// `touched` of them written to, and `fork` starts with a child.
    pub fn new(spec: &FigureSpec) -> Self {
        let count =
            |name: &str| usize::try_from(spec.whole(name, 0).clamp(0, SLOTS as i64)).unwrap_or(0);
        Self::started((count("pages"), count("touched"), spec.flag("fork")))
    }

    fn started(start: (usize, usize, bool)) -> Self {
        let mut me = Self {
            parent: [Page::Unmapped; SLOTS],
            child: None,
            users: [0; FRAMES],
            faults: 0,
            copies: 0,
            last: Touched::Nothing,
            start,
        };
        let (pages, touched, fork) = start;
        for _ in 0..pages.div_ceil(BLOCK) {
            me.reserve();
        }
        for page in 0..touched {
            me.write(Who::Parent, page);
        }
        if fork {
            me.fork();
        }
        me.last = Touched::Nothing;
        me
    }

    fn pages(&self, who: Who) -> Option<&[Page; SLOTS]> {
        match who {
            Who::Parent => Some(&self.parent),
            Who::Child => self.child.as_ref(),
        }
    }

    /// The pages of addresses `who` has reserved.
    fn vsz(&self, who: Who) -> usize {
        self.pages(who).map_or(0, |pages| {
            pages.iter().filter(|p| **p != Page::Unmapped).count()
        })
    }

    /// The pages of `who` that have a frame.
    fn rss(&self, who: Who) -> usize {
        self.pages(who).map_or(0, |pages| {
            pages.iter().filter(|p| matches!(p, Page::Frame(_))).count()
        })
    }

    /// The frames of `who`, each divided by the number of its users.
    fn pss(&self, who: Who) -> f64 {
        self.pages(who).map_or(0.0, |pages| {
            pages
                .iter()
                .filter_map(|p| match p {
                    Page::Frame(frame) => Some(1.0 / f64::from(self.users[*frame])),
                    _ => None,
                })
                .fold(0.0, |sum, part| sum + part)
        })
    }

    fn frames_used(&self) -> usize {
        self.users.iter().filter(|u| **u > 0).count()
    }

    /// The frames both processes point at.
    fn shared(&self) -> usize {
        self.users.iter().filter(|u| **u > 1).count()
    }

    fn free_frame(&self) -> Option<usize> {
        self.users.iter().position(|u| *u == 0)
    }

    fn reserve(&mut self) {
        let reserved = self.vsz(Who::Parent);
        if reserved + BLOCK > SLOTS {
            self.last = Touched::Full;
            return;
        }
        for page in &mut self.parent[reserved..reserved + BLOCK] {
            *page = Page::Reserved;
        }
        self.last = Touched::Reserved;
    }

    /// Gives back the parent's last block of pages, as `munmap` does.
    fn free(&mut self) {
        let reserved = self.vsz(Who::Parent);
        if reserved < BLOCK {
            self.last = Touched::NothingToFree;
            return;
        }
        let before = self.frames_used();
        for page in &mut self.parent[reserved - BLOCK..reserved] {
            if let Page::Frame(frame) = *page {
                self.users[frame] -= 1;
            }
            *page = Page::Unmapped;
        }
        self.last = Touched::Freed {
            frames: before - self.frames_used(),
        };
    }

    fn fork(&mut self) {
        if self.child.is_some() {
            return;
        }
        for page in &self.parent {
            if let Page::Frame(frame) = page {
                self.users[*frame] += 1;
            }
        }
        self.child = Some(self.parent);
        self.last = Touched::Forked {
            shared: self.shared(),
        };
    }

    fn end_child(&mut self) {
        let Some(child) = self.child.take() else {
            return;
        };
        let before = self.frames_used();
        for page in child {
            if let Page::Frame(frame) = page {
                self.users[frame] -= 1;
            }
        }
        self.last = Touched::ChildEnded {
            frames: before - self.frames_used(),
        };
    }

    /// `who` writes to its page `at`.
    fn write(&mut self, who: Who, at: usize) {
        let Some(page) = self.pages(who).and_then(|pages| pages.get(at)).copied() else {
            return;
        };
        let (now, last) = match page {
            Page::Unmapped => (page, Touched::Segfault { who, page: at }),
            Page::Reserved => match self.free_frame() {
                Some(frame) => {
                    self.users[frame] = 1;
                    self.faults += 1;
                    (
                        Page::Frame(frame),
                        Touched::Fault {
                            who,
                            page: at,
                            frame,
                        },
                    )
                }
                None => (page, Touched::NoFrame { who, page: at }),
            },
            Page::Frame(frame) if self.users[frame] > 1 => match self.free_frame() {
                Some(to) => {
                    self.users[frame] -= 1;
                    self.users[to] = 1;
                    self.faults += 1;
                    self.copies += 1;
                    (
                        Page::Frame(to),
                        Touched::Copied {
                            who,
                            page: at,
                            from: frame,
                            to,
                        },
                    )
                }
                None => (page, Touched::NoFrame { who, page: at }),
            },
            Page::Frame(frame) => (
                page,
                Touched::Wrote {
                    who,
                    page: at,
                    frame,
                },
            ),
        };
        match who {
            Who::Parent => self.parent[at] = now,
            Who::Child => {
                if let Some(child) = self.child.as_mut() {
                    child[at] = now;
                }
            }
        }
        self.last = last;
    }

    /// What the last action did: `short` for the drawing, in full for
    /// the readout.
    fn told(&self, short: bool) -> String {
        match self.last {
            Touched::Nothing => if short {
                "nothing has happened yet"
            } else {
                "Nothing has happened yet."
            }
            .to_owned(),
            Touched::Reserved => if short {
                "reserved 4 pages: VSZ grew, no frame was used"
            } else {
                "Reserving 4 pages made VSZ grow and used no frame."
            }
            .to_owned(),
            Touched::Full => if short {
                "this address space has no room for more"
            } else {
                "The figure's address space has no room for 4 more pages."
            }
            .to_owned(),
            Touched::Freed { frames } => {
                let back = counted(frames, "frame", "frames");
                if short {
                    format!("freed 4 pages: {back} went back to the machine")
                } else {
                    format!("Freeing the last 4 pages gave {back} back to the machine.")
                }
            }
            Touched::NothingToFree => if short {
                "nothing is reserved, so nothing to free"
            } else {
                "Nothing is reserved, so there is nothing to free."
            }
            .to_owned(),
            Touched::Fault { who, page, frame } => {
                if short {
                    format!(
                        "page fault: the {}'s page {page} got frame {frame}",
                        who.name()
                    )
                } else {
                    format!(
                        "The first write to the {}'s page {page} was a page fault, and the page got frame {frame}.",
                        who.name()
                    )
                }
            }
            Touched::Copied {
                who,
                page,
                from,
                to,
            } => {
                if short {
                    format!(
                        "copy-on-write: the {}'s page {page} copied, f{from} → f{to}",
                        who.name()
                    )
                } else {
                    format!(
                        "The {} wrote to shared page {page}: copy-on-write copied it from frame {from} to frame {to}.",
                        who.name()
                    )
                }
            }
            Touched::Wrote { who, page, frame } => {
                if short {
                    format!(
                        "the {} wrote to page {page}: frame {frame} is its own, no fault",
                        who.name()
                    )
                } else {
                    format!(
                        "The {} wrote to page {page}, which has frame {frame} to itself: no fault.",
                        who.name()
                    )
                }
            }
            Touched::Segfault { who, page } => {
                if short {
                    format!(
                        "segmentation fault: the {}'s page {page} is not mapped",
                        who.name()
                    )
                } else {
                    format!(
                        "Page {page} is not mapped in the {}: a write there is a segmentation fault (SIGSEGV).",
                        who.name()
                    )
                }
            }
            Touched::NoFrame { who, page } => {
                if short {
                    format!(
                        "no frame is free for the {}'s page {page}: the OOM killer's turn",
                        who.name()
                    )
                } else {
                    format!(
                        "No frame is free for the {}'s page {page}: on a real machine the OOM killer would now pick a process.",
                        who.name()
                    )
                }
            }
            Touched::Forked { shared } => {
                let frames = counted(shared, "frame", "frames");
                if short {
                    format!("forked: no frame was used, {frames} now shared")
                } else {
                    format!("The fork used no frame: parent and child now share {frames}.")
                }
            }
            Touched::ChildEnded { frames } => {
                let back = counted(frames, "frame", "frames");
                if short {
                    format!("the child ended: {back} of its own went back")
                } else {
                    format!("The child ended and {back} of its own went back to the machine.")
                }
            }
        }
    }

    fn counters(&self, who: Who) -> String {
        format!(
            "{}: VSZ {} · RSS {} · PSS {}",
            who.name(),
            counted(self.vsz(who), "page", "pages"),
            self.rss(who),
            tidy(self.pss(who), 1)
        )
    }

    fn draw_pages(&self, svg: &mut Svg, who: Who, top: f64) {
        svg.text((8.0, top + 19.0), "lf-small lf-bold", who.name());
        let Some(pages) = self.pages(who) else {
            svg.rect((56.0, top, 334.0, 30.0), 5.0, "lf-box");
            svg.text(
                (223.0, top + 19.0),
                "lf-mid lf-small lf-muted",
                "no child process yet: press Fork",
            );
            return;
        };
        let key = match who {
            Who::Parent => 'p',
            Who::Child => 'c',
        };
        let own = match who {
            Who::Parent => "lf-c2",
            Who::Child => "lf-c5",
        };
        for (at, page) in pages.iter().enumerate() {
            let x = 56.0 + 28.0 * at as f64;
            let (class, text, state) = match page {
                Page::Unmapped => ("lf-box", "–".to_owned(), "not mapped".to_owned()),
                Page::Reserved => (
                    "lf-bit",
                    "res".to_owned(),
                    "reserved, no frame yet".to_owned(),
                ),
                Page::Frame(frame) if self.users[*frame] > 1 => (
                    "lf-c4",
                    format!("f{frame}"),
                    format!("in frame {frame}, shared"),
                ),
                Page::Frame(frame) => (own, format!("f{frame}"), format!("in frame {frame}")),
            };
            let label = format!("The {}'s page {at}, {state}: write to it", who.name());
            svg.hit(&format!("{key}:{at}"), &label, |s| {
                s.rect((x, top, 26.0, 30.0), 4.0, class);
                s.text(
                    (x + 13.0, top + 19.0),
                    if *page == Page::Unmapped {
                        "lf-mid lf-small lf-muted"
                    } else {
                        "lf-mid lf-small"
                    },
                    &text,
                );
            });
        }
    }

    /// A line from each page that has a frame to that frame.
    fn draw_lines(&self, svg: &mut Svg, who: Who, from: f64, to: f64) {
        let Some(pages) = self.pages(who) else {
            return;
        };
        for (at, page) in pages.iter().enumerate() {
            if let Page::Frame(frame) = page {
                let class = if self.users[*frame] > 1 {
                    "lf-line lf-thin lf-dash"
                } else {
                    "lf-line lf-thin"
                };
                svg.line(
                    (69.0 + 28.0 * at as f64, from),
                    (65.5 + 21.0 * *frame as f64, to),
                    class,
                );
            }
        }
    }

    /// Who points at `frame`.
    fn owners(&self, frame: usize) -> (bool, bool) {
        let holds = |pages: Option<&[Page; SLOTS]>| {
            pages.is_some_and(|pages| pages.contains(&Page::Frame(frame)))
        };
        (holds(Some(&self.parent)), holds(self.child.as_ref()))
    }
}

impl Figure for Touch {
    fn size(&self) -> (u32, u32) {
        (400, 332)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (223.0, 13.0),
            "lf-mid lf-small lf-muted",
            "pages of virtual addresses: press one to write to it",
        );
        self.draw_lines(&mut svg, Who::Parent, 52.0, 110.0);
        self.draw_lines(&mut svg, Who::Child, 200.0, 142.0);
        self.draw_pages(&mut svg, Who::Parent, 22.0);
        svg.text((8.0, 124.0), "lf-small lf-bold", "frames");
        svg.text((8.0, 138.0), "lf-small lf-muted", "of RAM");
        for frame in 0..FRAMES {
            let x = 56.0 + 21.0 * frame as f64;
            let (class, owner) = match self.owners(frame) {
                (true, true) => ("lf-c4", "P+C"),
                (true, false) => ("lf-c2", "P"),
                (false, true) => ("lf-c5", "C"),
                (false, false) => ("lf-box", ""),
            };
            svg.rect((x, 110.0, 19.0, 32.0), 3.0, class);
            svg.text(
                (x + 9.5, 123.0),
                "lf-mid lf-small lf-muted",
                &frame.to_string(),
            );
            if !owner.is_empty() {
                svg.text(
                    (x + 9.5, 137.0),
                    if owner.len() > 1 {
                        "lf-mid lf-tiny"
                    } else {
                        "lf-mid lf-small lf-bold"
                    },
                    owner,
                );
            }
        }
        self.draw_pages(&mut svg, Who::Child, 200.0);
        svg.text(
            (200.0, 248.0),
            "lf-mid lf-small lf-muted",
            "– not mapped · res = reserved, no frame · f3 = in frame 3",
        );
        svg.text((200.0, 268.0), "lf-mid", &self.counters(Who::Parent));
        svg.text(
            (200.0, 286.0),
            "lf-mid",
            &if self.child.is_some() {
                self.counters(Who::Child)
            } else {
                "child: none".to_owned()
            },
        );
        svg.text(
            (200.0, 305.0),
            "lf-mid lf-bold",
            &format!(
                "{} of {FRAMES} frames in use · {} shared · {}",
                self.frames_used(),
                self.shared(),
                counted(self.copies, "copy made", "copies made")
            ),
        );
        svg.text((200.0, 323.0), "lf-mid lf-small", &self.told(true));
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button(
                "reserve",
                "Reserve 4 pages",
                self.vsz(Who::Parent) + BLOCK <= SLOTS,
            ),
            button("free", "Free the last 4", self.vsz(Who::Parent) >= BLOCK),
            button(
                "fork",
                if self.child.is_some() {
                    "End the child"
                } else {
                    "Fork"
                },
                true,
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("reserve") => self.reserve(),
            Some("free") => self.free(),
            Some("fork") if self.child.is_some() => self.end_child(),
            Some("fork") => self.fork(),
            Some("reset") => *self = Self::started(self.start),
            _ => {}
        }
        for (prefix, who) in [("p:", Who::Parent), ("c:", Who::Child)] {
            if let Some(at) = action.hit(prefix).and_then(|at| at.parse::<usize>().ok())
                && at < SLOTS
            {
                self.write(who, at);
            }
        }
    }

    fn readout(&self) -> String {
        let size = |pages: usize| bytes((pages as u64 * 4 * KIB) as f64);
        let child = if self.child.is_some() {
            format!(
                "the child has VSZ {} and RSS {}, and they share {}",
                counted(self.vsz(Who::Child), "page", "pages"),
                self.rss(Who::Child),
                counted(self.shared(), "frame", "frames")
            )
        } else {
            "there is no child".to_owned()
        };
        format!(
            "The parent has reserved {} (VSZ {}) and {} of them {} a frame (RSS {}); {child}; {} of {FRAMES} frames {} in use after {} and {}. {}",
            counted(self.vsz(Who::Parent), "page", "pages"),
            size(self.vsz(Who::Parent)),
            self.rss(Who::Parent),
            if self.rss(Who::Parent) == 1 {
                "has"
            } else {
                "have"
            },
            size(self.rss(Who::Parent)),
            self.frames_used(),
            if self.frames_used() == 1 { "is" } else { "are" },
            counted(self.faults, "page fault", "page faults"),
            counted(self.copies, "copy", "copies"),
            self.told(false)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "vsz" => want.parse() == Ok(self.vsz(Who::Parent)),
            "rss" => want.parse() == Ok(self.rss(Who::Parent)),
            "child" => (want == "1") == self.child.is_some(),
            "child_vsz" => self.child.is_some() && want.parse() == Ok(self.vsz(Who::Child)),
            "child_rss" => self.child.is_some() && want.parse() == Ok(self.rss(Who::Child)),
            "shared" => self.child.is_some() && want.parse() == Ok(self.shared()),
            "frames" => want.parse() == Ok(self.frames_used()),
            "copies" => want.parse() == Ok(self.copies),
            "faults" => want.parse() == Ok(self.faults),
            _ => false,
        })
    }
}

// The machine's RAM: programs, the page cache and what is free.

/// The figure's machine, in GiB: its RAM, what other processes hold for
/// good, and the sizes of the files on its disk.
const RAM: u32 = 16;
const OTHERS: u32 = 2;
const FILES: [(&str, u32); 3] = [("A", 4), ("B", 4), ("C", 6)];
/// What one press allocates, and what one press writes.
const ALLOCATED: u32 = 2;
const WRITTEN: u32 = 1;

/// What the last action did, in GiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cached {
    Nothing,
    Read {
        file: usize,
        from_cache: u32,
        from_disk: u32,
        evicted: u32,
    },
    Allocated {
        evicted: u32,
        flushed: u32,
    },
    Killed {
        held: u32,
    },
    Wrote {
        evicted: u32,
        flushed: u32,
    },
    Flushed {
        dirty: u32,
    },
    Ended {
        freed: u32,
    },
}

/// A machine's RAM, shared between programs and the page cache.
#[derive(Clone, Debug)]
pub struct PageCache {
    /// Anonymous memory of the owner's process.
    mine: u32,
    /// How much of each file is in the cache.
    cached: [u32; FILES.len()],
    /// The files in the cache, the one read longest ago first.
    order: Vec<usize>,
    /// Written pages not yet on disk, and written pages that are.
    dirty: u32,
    written: u32,
    kills: usize,
    last: Cached,
}

impl PageCache {
    /// `cached` starts with every file read, `mine` with that many GiB
    /// allocated, and `dirty` with that many GiB written and not flushed.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            mine: 0,
            cached: [0; FILES.len()],
            order: Vec::new(),
            dirty: 0,
            written: 0,
            kills: 0,
            last: Cached::Nothing,
        };
        if spec.flag("cached") {
            for file in 0..FILES.len() {
                me.read(file);
            }
        }
        let mine = u32::try_from(spec.whole("mine", 0).clamp(0, i64::from(RAM))).unwrap_or(0);
        for _ in 0..mine / ALLOCATED {
            me.allocate();
        }
        let dirty = u32::try_from(spec.whole("dirty", 0).clamp(0, i64::from(RAM))).unwrap_or(0);
        for _ in 0..dirty / WRITTEN {
            me.write();
        }
        me.kills = 0;
        me.last = Cached::Nothing;
        me
    }

    /// The page cache: file pages, clean and dirty.
    fn cache(&self) -> u32 {
        self.cached.iter().sum::<u32>() + self.written + self.dirty
    }

    /// Memory no file stands behind.
    fn anonymous(&self) -> u32 {
        OTHERS + self.mine
    }

    fn free(&self) -> u32 {
        RAM - self.anonymous() - self.cache()
    }

    /// What programs could still get: free frames, and cache that can be
    /// dropped (dirty pages once they are written out).
    fn available(&self) -> u32 {
        self.free() + self.cache()
    }

    /// Finds up to `want` GiB of frames: free ones first, then clean
    /// cache (written-out pages, then files, the one read longest ago
    /// first, never `keep`), and last dirty pages, which must be written
    /// to disk before their frames can go. Gives what it found, how much
    /// clean cache it dropped and how much it had to write out.
    fn take(&mut self, want: u32, keep: Option<usize>) -> (u32, u32, u32) {
        let mut got = self.free().min(want);
        let mut evicted = 0;
        let part = self.written.min(want - got);
        self.written -= part;
        got += part;
        evicted += part;
        for file in self.order.clone() {
            if Some(file) == keep {
                continue;
            }
            let part = self.cached[file].min(want - got);
            self.cached[file] -= part;
            got += part;
            evicted += part;
        }
        let flushed = self.dirty.min(want - got);
        self.dirty -= flushed;
        got += flushed;
        self.order.retain(|file| self.cached[*file] > 0);
        (got, evicted, flushed)
    }

    fn read(&mut self, file: usize) {
        let size = FILES[file].1;
        let from_cache = self.cached[file];
        let from_disk = size - from_cache;
        let (got, evicted, flushed) = self.take(from_disk, Some(file));
        self.cached[file] += got;
        self.order.retain(|f| *f != file);
        if self.cached[file] > 0 {
            self.order.push(file);
        }
        self.last = Cached::Read {
            file,
            from_cache,
            from_disk,
            evicted: evicted + flushed,
        };
    }

    fn allocate(&mut self) {
        let held = self.mine;
        let (got, evicted, flushed) = self.take(ALLOCATED, None);
        if got < ALLOCATED {
            // Nothing is left to reclaim: the biggest process is killed,
            // and every frame it held is free again.
            self.mine = 0;
            self.kills += 1;
            self.last = Cached::Killed { held };
        } else {
            self.mine += ALLOCATED;
            self.last = Cached::Allocated { evicted, flushed };
        }
    }

    fn write(&mut self) {
        let held = self.mine;
        let (got, evicted, flushed) = self.take(WRITTEN, None);
        if got < WRITTEN {
            self.mine = 0;
            self.kills += 1;
            self.last = Cached::Killed { held };
        } else {
            self.dirty += WRITTEN;
            self.last = Cached::Wrote { evicted, flushed };
        }
    }

    fn sync(&mut self) {
        self.last = Cached::Flushed { dirty: self.dirty };
        self.written += self.dirty;
        self.dirty = 0;
    }

    fn end(&mut self) {
        self.last = Cached::Ended { freed: self.mine };
        self.mine = 0;
    }

    /// What the last action did: `short` for the drawing.
    fn told(&self, short: bool) -> String {
        let gib = |n: u32| format!("{n} GiB");
        match self.last {
            Cached::Nothing => if short {
                "nothing has happened yet"
            } else {
                "Nothing has happened yet."
            }
            .to_owned(),
            Cached::Read {
                file,
                from_cache,
                from_disk,
                evicted,
            } => {
                let name = FILES[file].0;
                let made_room = if evicted > 0 {
                    format!(", and {} of older cache made room", gib(evicted))
                } else {
                    String::new()
                };
                match (from_disk, short) {
                    (0, true) => format!(
                        "read {name}: all {} from the page cache, none from disk",
                        gib(from_cache)
                    ),
                    (0, false) => format!(
                        "File {name} was read again: all {} came from the page cache and nothing from disk.",
                        gib(from_cache)
                    ),
                    (_, true) => format!(
                        "read {name}: {} from disk, {} from the page cache",
                        gib(from_disk),
                        gib(from_cache)
                    ),
                    (_, false) => format!(
                        "File {name} was read: {} came from disk and {} from the page cache{made_room}.",
                        gib(from_disk),
                        gib(from_cache)
                    ),
                }
            }
            Cached::Allocated { evicted, flushed } => match (evicted + flushed, short) {
                (0, true) => "allocated 2 GiB from free memory".to_owned(),
                (0, false) => "Your process allocated 2 GiB out of free memory.".to_owned(),
                (dropped, true) => {
                    format!("allocated 2 GiB: {} of cache was dropped", gib(dropped))
                }
                (dropped, false) => format!(
                    "Your process allocated 2 GiB, and the kernel dropped {} of page cache to find the frames{}.",
                    gib(dropped),
                    if flushed > 0 {
                        ", writing the dirty pages to disk first"
                    } else {
                        ""
                    }
                ),
            },
            Cached::Killed { held } => {
                if short {
                    format!(
                        "no frame left: OOM kill, your process ({}) exits 137",
                        gib(held)
                    )
                } else {
                    format!(
                        "No frame could be found and no cache was left to drop: the OOM killer ended your process, which held {}, with exit status 137.",
                        gib(held)
                    )
                }
            }
            Cached::Wrote { evicted, flushed } => match (evicted + flushed, short) {
                (0, true) => "wrote 1 GiB: it is in RAM, dirty, not yet on disk".to_owned(),
                (0, false) => {
                    "The write of 1 GiB returned at once: the data is in dirty pages of the cache, not yet on disk.".to_owned()
                }
                (_, true) => "wrote 1 GiB into frames taken from older cache".to_owned(),
                (dropped, false) => format!(
                    "The write of 1 GiB went into frames taken from {} of older cache, and is not yet on disk.",
                    gib(dropped)
                ),
            },
            Cached::Flushed { dirty } => {
                if short {
                    format!("flushed {} to disk: the pages stay, now clean", gib(dirty))
                } else {
                    format!(
                        "The flush wrote {} of dirty pages to disk; they stay in the cache, clean.",
                        gib(dirty)
                    )
                }
            }
            Cached::Ended { freed } => {
                if short {
                    format!("your process ended: {} freed, the cache stays", gib(freed))
                } else {
                    format!(
                        "Your process ended and its {} are free again; the page cache stays.",
                        gib(freed)
                    )
                }
            }
        }
    }
}

/// A count of GiB as `free -h` writes it: "0B", "3.0Gi", "12Gi".
fn free_h(gib: u32) -> String {
    match gib {
        0 => "0B".to_owned(),
        1..=9 => format!("{gib}.0Gi"),
        _ => format!("{gib}Gi"),
    }
}

impl Figure for PageCache {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "16 GiB of RAM, and what each part of it holds",
        );
        let unit = 384.0 / f64::from(RAM);
        let parts = [
            ("others", OTHERS, "lf-c1"),
            ("yours", self.mine, "lf-c2"),
            ("A", self.cached[0], "lf-c4"),
            ("B", self.cached[1], "lf-c4"),
            ("C", self.cached[2], "lf-c4"),
            ("out", self.written, "lf-c4"),
            ("dirty", self.dirty, "lf-fill-warn"),
            ("free", self.free(), "lf-box"),
        ];
        let mut x = 8.0;
        for (name, gib, class) in parts {
            if gib == 0 {
                continue;
            }
            let width = unit * f64::from(gib);
            svg.rect((x, 20.0, width, 34.0), 3.0, class);
            // The name inside, where the part is wide enough for it.
            if width >= name.len() as f64 * 6.2 + 4.0 {
                svg.text((x + width / 2.0, 41.0), "lf-mid lf-small", name);
            }
            x += width;
        }
        // A bracket under each of the three kinds.
        let anonymous = unit * f64::from(self.anonymous());
        let cache = unit * f64::from(self.cache());
        let mut from = 8.0;
        for width in [anonymous, cache, unit * f64::from(self.free())] {
            if width > 0.0 {
                svg.path(
                    &format!("M{} 57 v5 H{} v-5", from + 1.0, from + width - 2.0),
                    "lf-none lf-line",
                );
            }
            from += width;
        }
        svg.text(
            (8.0, 77.0),
            "lf-small",
            &format!("anonymous {} GiB", self.anonymous()),
        );
        let dirty = if self.dirty > 0 {
            format!(", {} dirty", self.dirty)
        } else {
            String::new()
        };
        svg.text(
            ((8.0 + anonymous + cache / 2.0).clamp(184.0, 246.0), 77.0),
            "lf-mid lf-small",
            &format!("page cache {} GiB{dirty}", self.cache()),
        );
        svg.text(
            (392.0, 77.0),
            "lf-end lf-small",
            &format!("free {} GiB", self.free()),
        );
        // The line `free -h` would print.
        svg.text(
            (8.0, 99.0),
            "lf-small lf-muted",
            "what free -h prints for this machine",
        );
        svg.rect((8.0, 105.0, 384.0, 44.0), 5.0, "lf-soft");
        let columns = [
            ("total", RAM, 96.0),
            ("used", self.anonymous(), 152.0),
            ("free", self.free(), 208.0),
            ("buff/cache", self.cache(), 304.0),
            ("available", self.available(), 386.0),
        ];
        svg.text((14.0, 140.0), "lf-mono", "Mem:");
        for (name, gib, x) in columns {
            svg.text((x, 121.0), "lf-end lf-small lf-mono lf-muted", name);
            svg.text((x, 140.0), "lf-end lf-mono lf-bold", &free_h(gib));
        }
        svg.text(
            (8.0, 169.0),
            "lf-small lf-muted",
            "files on disk: press one to read it",
        );
        for (file, (name, size)) in FILES.iter().enumerate() {
            let x = 8.0 + 130.0 * file as f64;
            let cached = self.cached[file];
            let state = match cached {
                0 => "not in RAM".to_owned(),
                n if n == *size => format!("all {size} GiB in RAM"),
                n => format!("{n} of {size} GiB in RAM"),
            };
            let label = format!("File {name}, {size} GiB, {state}: read it");
            svg.hit(&format!("read:{file}"), &label, |s| {
                s.rect(
                    (x, 176.0, 124.0, 42.0),
                    6.0,
                    if cached == *size { "lf-c4" } else { "lf-bit" },
                );
                s.text(
                    (x + 62.0, 193.0),
                    "lf-mid lf-bold",
                    &format!("file {name} · {size} GiB"),
                );
                s.text((x + 62.0, 210.0), "lf-mid lf-small", &state);
            });
        }
        svg.text((200.0, 244.0), "lf-mid lf-small", &self.told(true));
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("alloc", "Allocate 2 GiB", true),
            button("write", "Write 1 GiB to a file", true),
            button("sync", "Flush (sync)", self.dirty > 0),
            button("reset", "End your process", self.mine > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("alloc") => self.allocate(),
            Some("write") => self.write(),
            Some("sync") if self.dirty > 0 => self.sync(),
            Some("reset") if self.mine > 0 => self.end(),
            _ => {}
        }
        if let Some(file) = action.hit("read:").and_then(|f| f.parse::<usize>().ok())
            && file < FILES.len()
        {
            self.read(file);
        }
    }

    fn readout(&self) -> String {
        format!(
            "Of {RAM} GiB, {} GiB is anonymous memory ({} GiB of it your process's), {} GiB is page cache ({} GiB of it dirty) and {} GiB is free, so free -h shows used {}, free {}, buff/cache {} and available {}. {}",
            self.anonymous(),
            self.mine,
            self.cache(),
            self.dirty,
            self.free(),
            free_h(self.anonymous()),
            free_h(self.free()),
            free_h(self.cache()),
            free_h(self.available()),
            self.told(false)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let number = |want: &str, holds: fn(u32, u32) -> bool, value: u32| {
            want.parse::<u32>().is_ok_and(|bound| holds(value, bound))
        };
        all_wanted(goal, |key, want| match key {
            "free" => number(want, |v, b| v == b, self.free()),
            "free_max" => number(want, |v, b| v <= b, self.free()),
            "available_min" => number(want, |v, b| v >= b, self.available()),
            "available_max" => number(want, |v, b| v <= b, self.available()),
            "cache" => number(want, |v, b| v == b, self.cache()),
            "cache_min" => number(want, |v, b| v >= b, self.cache()),
            "dirty" => number(want, |v, b| v == b, self.dirty),
            "mine" => number(want, |v, b| v == b, self.mine),
            "kills" => want.parse() == Ok(self.kills),
            "oom" => (want == "1") == matches!(self.last, Cached::Killed { .. }),
            // The last action was a read served wholly from the cache.
            "hit" => (want == "1") == matches!(self.last, Cached::Read { from_disk: 0, .. }),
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

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("linux.memory.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("linux.memory.{key}");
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

    /// Everything the lesson says, in one string.
    fn said(lesson: &Lesson) -> String {
        let mut out = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => out.push_str(body),
                Step::Figure { caption, .. } => out.push_str(caption),
                Step::Question(q) => {
                    out.push_str(&q.prompt);
                    out.push_str(&q.explain);
                    out.push_str(&q.hint);
                }
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn the_lesson_is_shaped_as_the_rules_ask() {
        let lesson = memory();
        assert_eq!(lesson.id, "linux.memory");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((8..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && numbers >= 3,
            "{goals} goals, {numbers} numbers"
        );
        // Never more than two texts in a row, and a figure is followed by
        // a question.
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {at}");
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                    "the figure at step {at} has nothing to do after it"
                );
            }
        }
        let figures: std::collections::BTreeSet<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                Step::Question(q) => q.figure.as_ref().map(|f| f.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures.into_iter().collect::<Vec<_>>(),
            ["vm-cache", "vm-tlb", "vm-touch", "vm-walk"]
        );
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: the first lab"));
        // No em dash, and no combining mark, anywhere.
        let all = said(&lesson);
        assert!(!all.contains('\u{2014}'));
        assert!(!all.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        // The markup closes what it opens: outside code blocks, every
        // paragraph has its backticks and its asterisks in pairs.
        let mut fenced = false;
        for line in all.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            } else if !fenced {
                let prose: String = line.split('`').step_by(2).collect();
                assert_eq!(line.matches('`').count() % 2, 0, "{line}");
                assert_eq!(prose.matches("**").count() % 2, 0, "{line}");
                assert_eq!(
                    prose.replace("**", "").matches('*').count() % 2,
                    0,
                    "{line}"
                );
            }
        }
        assert!(!fenced, "a code block is left open");
    }

    /// Every number the text states, worked out here.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let lesson = memory();
        let all = said(&lesson);
        let small = PageSize::Small.bytes();
        assert_eq!(small, 4 * KIB);
        assert_eq!(PageSize::Huge.bytes(), 2 * MIB);
        assert_eq!(PageSize::Giant.bytes(), GIB);
        assert_eq!(
            [PageSize::Small, PageSize::Huge, PageSize::Giant].map(PageSize::offset_bits),
            [12, 21, 30]
        );
        assert_eq!(
            [PageSize::Small, PageSize::Huge, PageSize::Giant].map(PageSize::levels),
            [4, 3, 2]
        );
        // 2³⁶ pages of 8-byte entries are 512 GiB of flat table.
        let pages = (1_u64 << ADDRESS_BITS) / small;
        assert_eq!(pages, 1 << 36);
        assert_eq!(pages * ENTRY_BYTES, 512 * GIB);
        // A table of 512 entries is one page; each level covers 512 times
        // the one below.
        assert_eq!((1 << INDEX_BITS) * ENTRY_BYTES, small);
        assert_eq!([1, 2, 3, 4].map(covers), [4 * KIB, 2 * MIB, GIB, 512 * GIB]);
        assert_eq!(4 * INDEX_BITS + SMALL_OFFSET, ADDRESS_BITS);

        // The answer the goal's explanation gives.
        let answer = 0x7F3A_1C30_0ABC;
        assert!(all.contains("0x7F3A1C300ABC"));
        assert_eq!(index(answer, 1), 256);
        assert_eq!(offset(answer, PageSize::Small), 0xABC);
        assert_eq!(256 * small, MIB);

        // The level-1 tables of a mapped 1 GiB.
        let entries = GIB / small;
        assert_eq!(entries, 262_144);
        assert_eq!(entries * ENTRY_BYTES, 2_097_152);
        assert_eq!(
            asked(&lesson, "tables"),
            (entries * ENTRY_BYTES / MIB) as f64
        );
        assert_eq!(entry_bytes(GIB, 1), 2 * MIB);
        assert_eq!(entry_bytes(GIB, 1) / small, 512);
        assert_eq!(entry_bytes(GIB, 2), small);
        // About 0.2% of what they map: 200 MiB for 100 GiB.
        let share = ENTRY_BYTES as f64 / small as f64;
        assert!((share * 100.0 - 0.2).abs() < 0.01);
        assert!((entry_bytes(100 * GIB, 1) as f64 / MIB as f64 - 200.0).abs() < 1.0);

        // The TLB's reach.
        assert_eq!(reach(1536, small), 6 * MIB);
        assert_eq!(reach(1536, PageSize::Huge.bytes()), 3 * GIB);
        assert_eq!(reach(4096, small), 16 * MIB);
        assert_eq!(16 * GIB / reach(4096, small), 1024);
        assert_eq!(reach(16, PageSize::Giant.bytes()), 16 * GIB);
        assert_eq!(PageSize::Huge.bytes() / small, 512);
        let miss = |page: PageSize| miss_share(reach(1536, page.bytes()), 16 * GIB) * 100.0;
        assert_eq!(tidy(miss(PageSize::Small), 2), "99.96");
        assert_eq!(tidy(miss(PageSize::Huge), 2), "81.25");
        assert_eq!(miss(PageSize::Giant), 0.0);

        // A model of 40 GiB, in pages.
        assert_eq!(40 * GIB / small, 10_485_760);
        assert_eq!(40 * GIB / PageSize::Huge.bytes(), 20_480);

        // The script: 32 MiB touched a page at a time, as measured.
        let touched = 32 * MIB / small;
        assert_eq!(touched, 8192);
        assert_eq!(asked(&lesson, "onebyte"), (touched * small / MIB) as f64);
        assert_eq!(touched * small / KIB, 44_180 - 11_412);
        assert_eq!(touched / KIB, 8);
        // np.empty(10**9) of 8-byte floats.
        assert_eq!(1_000_000_000_u64 * 8, 8_000_000_000);

        // Killed by signal 9.
        const SIGKILL: u32 = 9;
        assert_eq!(asked(&lesson, "status"), f64::from(128 + SIGKILL));

        // The ladder: an SSD read, 100 µs, against a memory read, 100 ns.
        let (ssd_ns, memory_ns) = (100_000.0, MEMORY_NS);
        assert_eq!(ssd_ns / memory_ns, 1000.0);

        // The last question's node: what is left is less than is asked.
        let (virt, res, available) = (80, 20, 40);
        assert_eq!(virt - res, 60);
        assert!(virt - res > available);
        assert_eq!(62 - available, 22);
    }

    #[test]
    fn an_address_is_cut_into_indices_and_offset() {
        // 0x7F3A1C2D4E58 by hand: in binary the low 12 bits are 0xE58,
        // then 9 bits at a time upwards.
        let address = 0x7F3A_1C2D_4E58_u64;
        assert_eq!(offset(address, PageSize::Small), 0xE58);
        assert_eq!((address >> 12) & 0x1FF, 212);
        assert_eq!(
            [4, 3, 2, 1].map(|level| index(address, level)),
            [254, 232, 225, 212]
        );
        assert_eq!(offset(address, PageSize::Huge), 0x0D_4E58);
        assert_eq!(offset(address, PageSize::Giant), 0x1C2D_4E58);
        // The fields put together again give the address.
        for (_, address) in WALK_PRESETS {
            let rebuilt = (1..=4)
                .map(|level| index(address, level) * covers(level))
                .sum::<u64>()
                + offset(address, PageSize::Small);
            assert_eq!(rebuilt, address);
        }
        assert_eq!(
            [4, 3, 2, 1].map(|level| index(0x7FFD_4A3B_9C14, level)),
            [255, 501, 81, 441]
        );
    }

    #[test]
    fn the_walk_follows_the_address() {
        let mut walk = Walk::new(&fig("vm-walk"));
        assert!(walk.reached("page=4K&reads=4&l4=254&l3=232&l2=225&l1=212&offset=0xE58"));
        let drawing = walk.draw();
        for wanted in [
            "data-hit=\"digit:0\"",
            "data-hit=\"digit:11\"",
            "level 4 table",
            "entry 212",
            "offset, 12 bits",
            "physical address 0x",
            "4 reads of memory",
        ] {
            assert!(drawing.contains(wanted), "{wanted}");
        }
        assert!(walk.readout().contains("level-1 index 212"));
        assert!(walk.readout().contains("0x7F3A1C2D4E58"));

        // Within a page only the offset moves: the frame stays.
        let frame = page_frame(walk.address, walk.page);
        let before = physical(walk.address, walk.page);
        walk.act(&hit("digit:11"));
        walk.act(&choose("digit", 0x9));
        assert_eq!(walk.address, 0x7F3A_1C2D_4E59);
        assert_eq!(page_frame(walk.address, walk.page), frame);
        assert_eq!(physical(walk.address, walk.page), before + 1);
        assert_eq!(physical(walk.address, walk.page), frame * 4096 + 0xE59);
        // Another page has another frame, and the tables above it stay.
        walk.act(&hit("digit:8"));
        walk.act(&choose("digit", 0x5));
        assert_eq!(index(walk.address, 1), 213);
        assert_ne!(page_frame(walk.address, walk.page), frame);
        assert_eq!(
            table_frame(walk.address, 1),
            table_frame(0x7F3A_1C2D_4E58, 1)
        );
        assert_eq!(table_frame(walk.address, 4), table_frame(0, 4));
        assert!(page_frame(walk.address, walk.page) < WALK_FRAMES);

        // Huge pages: a level drops out and the offset grows.
        walk.act(&choose("preset", 0));
        walk.act(&choose("page", 1));
        assert!(walk.reached("page=2M&reads=3&offset=0D4E58&l2=225"));
        assert!(!walk.reached("l1=212"), "there is no level 1 now");
        assert_eq!(page_frame(walk.address, walk.page) % 512, 0);
        let drawing = walk.draw();
        assert!(drawing.contains("offset, 21 bits"));
        assert!(drawing.contains("level 1 table: not read, a level-2 entry maps 2 MiB"));
        assert!(drawing.contains("3 reads of memory"));
        walk.act(&choose("page", 2));
        assert!(walk.reached("page=1G&reads=2&offset=1C2D4E58"));
        assert_eq!(page_frame(walk.address, walk.page) % (512 * 512), 0);
        assert!(walk.draw().contains("offset, 30 bits"));
        walk.act(&choose("preset", 3));
        assert!(walk.reached("addr=0&l4=0&offset=0"));

        // A start given outright.
        let given = Walk::new(&fig("vm-walk").set("addr", 0x40_0000).set("page", "2M"));
        assert!(given.reached("addr=400000&l2=2&offset=0&page=2m"));
    }

    #[test]
    fn the_index_goal_is_reached_by_typing_digits() {
        let lesson = memory();
        let (mut walk, wanted) = goal(&lesson, "index");
        assert!(!walk.reached(&wanted));
        // Bits 12 to 20: the digit that holds bit 20 becomes odd, the two
        // below it 0, and the offset's three digits follow.
        walk.act(&hit("digit:6"));
        for digit in [0x3, 0x0, 0x0, 0xA, 0xB, 0xC] {
            walk.act(&choose("digit", digit));
        }
        assert!(walk.reached(&wanted), "{}", walk.readout());
        assert!(walk.reached("addr=7F3A1C300ABC"));
        // Not with huge pages: level 1 is gone.
        walk.act(&choose("page", 1));
        assert!(!walk.reached(&wanted));
    }

    #[test]
    fn the_tlb_reaches_entries_times_page() {
        let mut tlb = Tlb::new(&fig("vm-tlb").set("data", 4));
        assert!(tlb.reached("entries=1536&page=4K&miss_max=0"));
        assert!(tlb.draw().contains("reach = 1\u{202f}536 × 4 KiB = 6 MiB"));
        assert!(tlb.draw().contains("no misses"));
        tlb.act(&set("data", 34.0));
        assert!(tlb.reached("data=16&miss_min=99.9"));
        assert!(tlb.readout().contains("99.96%"), "{}", tlb.readout());
        // 16 GiB in 4 KiB pages: 32 MiB of level-1 entries, read from
        // main memory; the three levels above fit in the cache.
        assert_eq!(entry_bytes(16 * GIB, 1), 32 * MIB);
        assert_eq!(entry_bytes(16 * GIB, 2), 64 * KIB);
        assert_eq!(entry_bytes(16 * GIB, 3), 128);
        assert_eq!(entry_bytes(16 * GIB, 4), 8);
        assert_eq!(walk_ns(16 * GIB, PageSize::Small), 112.0);
        assert_eq!(walk_ns(16 * GIB, PageSize::Huge), 12.0);
        assert_eq!(walk_ns(16 * GIB, PageSize::Giant), 8.0);
        let drawing = tlb.draw();
        assert!(drawing.contains("level 1: 32 MiB of entries"));
        assert!(drawing.contains("from main memory: 100 ns"));
        assert!(drawing.contains("a walk ≈ 112 ns, paid on 99.96% of accesses"));
        assert!(drawing.contains("translation adds ≈ 112 ns per access"));
        tlb.act(&choose("page", 1));
        assert!(tlb.reached("page=2M&miss_max=81.25&miss_min=81.25"));
        assert!(tlb.draw().contains("level 1: not read with 2 MiB pages"));
        assert!(tlb.draw().contains("adds ≈ 9.8 ns per access"));
        // The slider's ends.
        tlb.act(&set("entries", 0.0));
        assert!(tlb.reached("entries=16"));
        tlb.act(&set("entries", 99.0));
        assert!(tlb.reached("entries=4096"));
        tlb.act(&set("data", 99.0));
        assert!(tlb.reached("data=1024"));
        tlb.act(&set("data", f64::NAN));
        assert!(tlb.reached("data=0.0009765625"));
        // A start given by its numbers.
        let given = Tlb::new(&fig("vm-tlb").set("entries", 2000).set("page", "1G"));
        assert!(given.reached("entries=2048&page=1G&data=16&miss_max=0"));
    }

    #[test]
    fn only_bigger_pages_cover_sixteen_gib() {
        let lesson = memory();
        let (mut tlb, wanted) = goal(&lesson, "cover");
        assert!(!tlb.reached(&wanted));
        // Every entry the slider has, in 4 KiB and in 2 MiB pages, is not
        // enough.
        tlb.act(&set("entries", (TLB_ENTRIES.len() - 1) as f64));
        assert!(!tlb.reached(&wanted));
        tlb.act(&choose("page", 1));
        assert!(!tlb.reached(&wanted), "{}", tlb.readout());
        assert!(tlb.reached("miss_min=50&miss_max=50"));
        // 1 GiB pages are, even with the fewest entries.
        tlb.act(&choose("page", 2));
        tlb.act(&set("entries", 0.0));
        assert!(tlb.reached(&wanted), "{}", tlb.readout());
        // Shrinking the data is not an answer.
        tlb.act(&choose("page", 0));
        tlb.act(&set("data", 20.0));
        assert!(!tlb.reached(&wanted));
    }

    #[test]
    fn a_page_gets_a_frame_when_it_is_touched() {
        let lesson = memory();
        let (mut touch, wanted) = goal(&lesson, "lazy");
        assert!(touch.reached("vsz=0&rss=0&frames=0&child=0"));
        // Nothing is mapped yet: a write is a segmentation fault.
        touch.act(&hit("p:0"));
        assert!(touch.readout().contains("SIGSEGV"));
        assert!(touch.reached("rss=0&faults=0"));
        touch.act(&press("reserve"));
        touch.act(&press("reserve"));
        assert!(touch.reached("vsz=8&rss=0&frames=0"));
        assert!(!touch.reached(&wanted));
        touch.act(&hit("p:0"));
        touch.act(&hit("p:5"));
        assert!(touch.reached(&wanted), "{}", touch.readout());
        assert!(touch.reached("frames=2&faults=2&copies=0"));
        // A second write to the same page is no fault.
        touch.act(&hit("p:5"));
        assert!(touch.reached("faults=2&rss=2"));
        assert!(touch.readout().contains("no fault"));
        let drawing = touch.draw();
        for wanted in [
            "data-hit=\"p:11\"",
            "parent: VSZ 8 pages · RSS 2 · PSS 2",
            "child: none",
            "2 of 16 frames in use",
            "no child process yet",
            ">res<",
            ">f1<",
        ] {
            assert!(drawing.contains(wanted), "{wanted}");
        }
        assert!(touch.readout().contains("(VSZ 32 KiB)"));
        assert!(touch.readout().contains("(RSS 8 KiB)"));
        // Freeing gives the frames back; the last block held one.
        touch.act(&press("free"));
        assert!(touch.reached("vsz=4&rss=1&frames=1"));
        touch.act(&press("reset"));
        assert!(touch.reached("vsz=0&rss=0&frames=0&faults=0"));
        // The address space fills; a fourth block has no room.
        for _ in 0..4 {
            touch.act(&press("reserve"));
        }
        assert!(touch.reached("vsz=12"));
    }

    #[test]
    fn a_fork_shares_until_someone_writes() {
        let lesson = memory();
        let (mut touch, wanted) = goal(&lesson, "cow");
        assert!(touch.reached("vsz=8&rss=8&frames=8&child=0&faults=8"));
        touch.act(&press("fork"));
        assert!(touch.reached("child=1&shared=8&frames=8&child_rss=8&child_vsz=8"));
        assert!(!touch.reached(&wanted));
        touch.act(&hit("c:3"));
        assert!(touch.reached(&wanted), "{}", touch.readout());
        assert!(touch.reached("copies=1&rss=8&child_rss=8"));
        // PSS adds up to the frames in use; RSS does not.
        let mut touch = Touch::new(&fig("vm-touch").set("pages", 8).set("touched", 8));
        touch.act(&press("fork"));
        touch.act(&hit("c:3"));
        assert_eq!(touch.pss(Who::Parent), 4.5);
        assert_eq!(touch.pss(Who::Child), 4.5);
        assert_eq!(
            touch.pss(Who::Parent) + touch.pss(Who::Child),
            touch.frames_used() as f64
        );
        assert!(touch.draw().contains("PSS 4.5"));
        assert!(touch.draw().contains("P+C"));
        assert!(
            touch
                .draw()
                .contains("9 of 16 frames in use · 7 shared · 1 copy made")
        );
        // The parent's page 3 is now its own again: no copy when it writes.
        touch.act(&hit("p:3"));
        assert!(touch.reached("copies=1&frames=9"));
        // The parent writing a shared page copies too.
        touch.act(&hit("p:0"));
        assert!(touch.reached("copies=2&frames=10&shared=6"));
        // The parent frees its last block: the child still holds those
        // frames, so none goes back.
        touch.act(&press("free"));
        assert!(touch.reached("vsz=4&rss=4&frames=10&child_rss=8"));
        // The child ends: its own frames go, the shared ones stay.
        touch.act(&press("fork"));
        assert!(touch.reached("child=0&frames=4&rss=4"));
        assert!(touch.users.iter().all(|u| *u <= 1));
    }

    #[test]
    fn frames_run_out_before_addresses_do() {
        let mut touch = Touch::new(
            &fig("vm-touch")
                .set("pages", 12)
                .set("touched", 12)
                .set("fork", 1),
        );
        assert!(touch.reached("frames=12&shared=12&child=1"));
        for page in 0..4 {
            touch.act(&hit(&format!("c:{page}")));
        }
        assert!(touch.reached("frames=16&copies=4"));
        // The seventeenth frame does not exist.
        touch.act(&hit("c:4"));
        assert!(touch.reached("frames=16&copies=4&shared=8"));
        assert!(touch.readout().contains("OOM killer"));
        assert!(touch.draw().contains("no frame is free"));
        assert_eq!(
            touch.users.iter().map(|u| usize::from(*u)).sum::<usize>(),
            24
        );
    }

    #[test]
    fn a_file_read_twice_comes_from_the_cache() {
        let lesson = memory();
        let (mut machine, wanted) = goal(&lesson, "available");
        assert!(machine.reached("free=14&cache=0&available_min=14&available_max=14"));
        machine.act(&hit("read:0"));
        assert!(machine.reached("cache=4&free=10&hit=0"));
        assert!(machine.readout().contains("4 GiB came from disk"));
        machine.act(&hit("read:0"));
        assert!(machine.reached("cache=4&free=10&hit=1"));
        assert!(machine.readout().contains("nothing from disk"));
        assert!(!machine.reached(&wanted));
        machine.act(&hit("read:1"));
        machine.act(&hit("read:2"));
        assert!(machine.reached(&wanted), "{}", machine.readout());
        assert!(machine.reached("free=0&cache=14&available_min=14"));
        let drawing = machine.draw();
        for wanted in [
            "data-hit=\"read:2\"",
            "buff/cache",
            "available",
            ">Mem:<",
            ">16Gi<",
            ">2.0Gi<",
            ">0B<",
            ">14Gi<",
            "page cache 14 GiB",
            "all 6 GiB in RAM",
        ] {
            assert!(drawing.contains(wanted), "{wanted}");
        }
        assert!(
            machine
                .readout()
                .contains("used 2.0Gi, free 0B, buff/cache 14Gi and available 14Gi")
        );
    }

    #[test]
    fn the_cache_gives_way_before_anyone_is_killed() {
        let mut machine = PageCache::new(&fig("vm-cache").set("cached", 1));
        assert_eq!(machine.cached, [4, 4, 6]);
        // The file read longest ago goes first.
        machine.act(&press("alloc"));
        assert_eq!((machine.mine, machine.cached), (2, [2, 4, 6]));
        assert!(machine.readout().contains("dropped 2 GiB of page cache"));
        // Reading A again brings 2 GiB from disk and pushes out B's.
        machine.act(&hit("read:0"));
        assert_eq!(machine.cached, [4, 2, 6]);
        assert!(
            machine
                .readout()
                .contains("2 GiB came from disk and 2 GiB from the page cache")
        );
        // Seven allocations fit in the 14 GiB that was available; the
        // eighth finds nothing.
        for _ in 0..6 {
            machine.act(&press("alloc"));
        }
        assert!(machine.reached("mine=14&cache=0&free=0&kills=0&oom=0"));
        machine.act(&press("alloc"));
        assert!(machine.reached("oom=1&kills=1&mine=0&free=14"));
        assert!(machine.readout().contains("exit status 137"));
        assert!(machine.draw().contains("OOM kill"));
        assert_eq!(f64::from(RAM - OTHERS) / f64::from(ALLOCATED), 7.0);
    }

    #[test]
    fn written_pages_are_dirty_until_flushed() {
        let mut machine = PageCache::new(&fig("vm-cache"));
        machine.act(&press("sync"));
        assert!(machine.reached("dirty=0&cache=0"), "nothing to flush");
        machine.act(&press("write"));
        machine.act(&press("write"));
        assert!(machine.reached("dirty=2&cache=2&free=12"));
        assert!(machine.draw().contains("page cache 2 GiB, 2 dirty"));
        assert!(machine.readout().contains("not yet on disk"));
        machine.act(&press("sync"));
        assert!(machine.reached("dirty=0&cache=2&free=12"));
        assert_eq!(machine.written, 2);
        // Dirty pages are the last to go: clean ones are dropped first.
        machine.act(&press("write"));
        for _ in 0..6 {
            machine.act(&press("alloc"));
        }
        assert_eq!((machine.mine, machine.written, machine.dirty), (12, 1, 1));
        machine.act(&press("alloc"));
        assert_eq!((machine.mine, machine.written, machine.dirty), (14, 0, 0));
        assert!(
            machine
                .readout()
                .contains("writing the dirty pages to disk first")
        );
        // The process ends: its memory is free, and it can start again.
        machine.act(&press("reset"));
        assert!(machine.reached("mine=0&free=14&oom=0"));
        // With every frame anonymous, even a write has nowhere to go.
        let mut full = PageCache::new(&fig("vm-cache").set("mine", 14));
        assert!(full.reached("mine=14&free=0"));
        full.act(&press("write"));
        assert!(full.reached("oom=1&mine=0"));
        let dirty = PageCache::new(&fig("vm-cache").set("dirty", 3));
        assert!(dirty.reached("dirty=3&kills=0"));
    }

    #[test]
    fn sizes_are_written_as_free_writes_them() {
        assert_eq!(free_h(0), "0B");
        assert_eq!(free_h(3), "3.0Gi");
        assert_eq!(free_h(12), "12Gi");
        assert_eq!(tidy(81.25, 2), "81.25");
        assert_eq!(tidy(4.0, 1), "4");
        assert_eq!(stop(f64::NAN, 3, 9), 3);
        assert_eq!(stop(7.6, 3, 9), 8);
    }
}
