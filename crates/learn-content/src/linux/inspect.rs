//! Lesson 10: reading /proc and /sys, asking the kernel what is going on.
//!
//! Its figures: two readings of a process's and the machine's CPU ticks,
//! the machine's memory as `/proc/meminfo` counts it, a model machine seen
//! through `vmstat 1`, and three sick machines to diagnose with the tools
//! of the first minute.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![inspect()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "procfs-cpu" => Box::new(Ticks::new(spec)),
        "procfs-meminfo" => Box::new(Meminfo::new(spec)),
        "procfs-vmstat" => Box::new(Vmstat::new(spec)),
        "procfs-diagnose" => Box::new(Diagnose::new(spec)),
        _ => return None,
    })
}

fn inspect() -> Lesson {
    Lesson::new("linux", "inspect", "Asking the kernel what is going on", 20)
        .summary("Sit down at a slow machine and say within minutes which resource is saturated and which process is responsible, from the kernel's own counters.")
        .text(
            "When a machine is slow, the kernel already knows why. It counts every tick of CPU time each process gets, every page of memory, every block read from a disk, every packet. It publishes those counters as files, in two directories:

- **`/proc`** (procfs): one directory per process, named by its PID, and files about the machine as a whole;
- **`/sys`** (sysfs): the devices and the kernel's settings, as a tree.

Neither is on any disk. Nothing is stored behind `/proc/loadavg`: when a program calls `read` on it (a system call, as in the system calls lesson), the kernel writes the text at that moment from its own tables. That is why `ls` gives its size as 0, and why two reads a second apart differ.

```bash
ls -l /proc/loadavg
cat /proc/loadavg
```

```
-r--r--r-- 1 root root 0 Dec  8 10:41 /proc/loadavg
0.42 0.31 0.27 1/412 31874
```

`top`, `ps`, `free`, `htop`, `vmstat` and monitoring agents such as the Prometheus node exporter are all readers of these files: they open them, parse the text and do arithmetic. (A GPU is the exception: `nvidia-smi` asks the NVIDIA driver.) So this lesson is not a list of tools. It is where their numbers come from, and a method for reading them.

> macOS has no `/proc` and no `/sys`; its `ps`, `top` and `vm_stat` ask the kernel in other ways. Do this lesson on the server.",
        )
        .text(
            "Every process has a directory `/proc/<pid>/`, and `/proc/self` is whichever process is reading. Start with who a process is and what it holds open:

- `cmdline`: the arguments it was started with, separated by zero bytes. `environ`: its environment as it was at the start, in the same form.
- `cwd` and `exe`: symbolic links to its working directory and to the program file it runs.
- `fd/`: one symbolic link per open file descriptor (the files lesson), named by its number.
- `limits`: its resource limits, soft and hard.

```bash
tr '\\0' ' ' < /proc/4242/cmdline; echo
ls -l /proc/4242/fd
```

```
python train.py --workers 16
total 0
lrwx------ 1 you you 64 Dec  8 10:41 0 -> /dev/pts/3
l-wx------ 1 you you 64 Dec  8 10:41 1 -> /home/you/run/train.log
l-wx------ 1 you you 64 Dec  8 10:41 2 -> /home/you/run/train.log
lr-x------ 1 you you 64 Dec  8 10:41 3 -> /data/shards/train-0007.tar
lrwx------ 1 you you 64 Dec  8 10:41 4 -> socket:[88213]
lr-x------ 1 you you 64 Dec  8 10:41 5 -> /tmp/index.bin (deleted)
```

Descriptor 5 is a file that was deleted while open. Its blocks stay allocated until the process closes it: this is where disk space goes that `du` cannot find.

The limit you will meet is `Max open files`, the most descriptors one process may hold at a time. The soft limit, which `ulimit -n` prints, is 1 024 by default on most distributions. One `open` or `socket` call past it fails with the error `EMFILE` (the system calls lesson), which programs report as `Too many open files`.

```bash
ls /proc/4242/fd | wc -l
grep 'open files' /proc/4242/limits
```

```
1021
Max open files            1024                 524288               files
```

This process is three descriptors from failing. `ulimit -n 4096` in the shell, before the program is started, raises the soft limit; it can go as far as the hard limit in the second column.",
        )
        .number(
            "fds",
            "A training job's main process gets its batches from 16 DataLoader workers. PyTorch hands each tensor over in shared memory, and by default the main process keeps one file descriptor open for every tensor it has received and not yet freed. Say that comes to 80 descriptors for each worker. How many descriptors is that in the main process?",
            1280.0,
            "descriptors",
            "16 × 80 = 1 280, and the process has its standard input, output and error and its own files besides. That is past the default soft limit of 1 024, so some `open` fails with `EMFILE` and the job dies with `Too many open files`, usually far from the line that caused it.

Note where the count is taken. The limit is per process, and each worker has its own descriptor table and its own limit: sixteen workers holding 80 files each are no problem, one process holding 1 280 is. A server with one socket per connection meets the same wall at about a thousand clients.

The cures are to raise the limit before starting (`ulimit -n 65536`, if the hard limit allows) or to hold fewer descriptors (in PyTorch, `torch.multiprocessing.set_sharing_strategy('file_system')`).",
        )
        .hint("Multiply, then compare with the soft limit that `ulimit -n` prints.")
        .text(
            "What the process is doing is in a few more files. `status` is written for people. Seven of its lines:

```
Name:   python
State:  S (sleeping)
VmSize: 21483120 kB
VmRSS:   6291456 kB
Threads:        12
voluntary_ctxt_switches:        184220
nonvoluntary_ctxt_switches:     9310
```

`State` is `R` (running, or runnable and waiting for a core), `S` (sleeping), `D` (uninterruptible sleep: nearly always waiting for a disk or a network filesystem), `T` (stopped) or `Z` (zombie). `VmSize` is the address space it has mapped and `VmRSS` the part that is in RAM now (the memory lesson). A voluntary context switch is the process giving up its core to wait for something. A nonvoluntary one is the scheduler taking the core away because another task was due: many of those mean it competes for CPU.

`smaps_rollup` adds up its memory over every mapping listed in `maps`. `Rss` counts each of its pages in RAM in full. `Pss`, the proportional share, divides each shared page by the number of processes sharing it. Workers forked from one parent share most of their pages, so adding up their `Rss` counts the same memory once per worker; adding up `Pss` does not.

`io` has `read_bytes` and `write_bytes`: what it made the storage read and write. `cgroup` names its cgroup and `ns/` its namespaces (the containers lesson). `oom_score` is its rank for the OOM killer: the highest goes first.

`stat` holds the same on one line, for programs to parse. Its fields 14 and 15 are **`utime`** and **`stime`**: the CPU time the process has used in its own code and inside the kernel, over all its threads, since it started. They are counted in **clock ticks**, and `getconf CLK_TCK` says how many make a second: 100 on Linux. A total since the start says nothing about now, so read it twice:

```
CPU use = (Δutime + Δstime) ÷ CLK_TCK ÷ Δt
```

The result is in cores. `top` shows it as a percentage of **one** core, so a process with four busy threads reads 400%.",
        )
        .text(
            "The machine as a whole is counted the same way. The first line of `/proc/stat` adds up all the cores, in the same ticks, since boot:

```
cpu  9204100 3120 1310550 61882400 402760 0 21840 0 0 0
```

In order: `user`, `nice` (user code at lowered priority), `system`, `idle`, `iowait`, `irq`, `softirq`, `steal`, and two columns for virtual machines this one hosts. The lines `cpu0`, `cpu1` and so on give the same for each core. Every tick of every core lands in exactly one of the first eight columns, so over an interval their differences add up to cores × Δt × `CLK_TCK`, and each column's share of that sum is a percentage. That is the whole of `top`'s summary line:

```
%Cpu(s): 37.5 us,  2.5 sy,  0.0 ni, 20.0 id, 40.0 wa,  0.0 hi,  0.0 si,  0.0 st
```

Two columns need care. **`iowait`** (`wa`) is idle time with a note attached: a core had nothing to run while some task was waiting for I/O it had started. It says work is stuck behind storage, not that the CPU is busy; give those cores other work and `wa` vanishes, although the I/O is as slow as before. **`steal`** (`st`) is time in which the hypervisor ran another virtual machine while yours wanted the core: on a cloud machine, your neighbours.

`/proc/loadavg` is the other number people quote:

```
6.12 5.80 3.95 2/431 31874
```

The **load averages** over the last 1, 5 and 15 minutes, then the tasks runnable now over the tasks in total, then the newest PID. `uptime` prints the same three. Load is the average number of tasks that are runnable (state `R`: on a core or queued for one) **or in uninterruptible sleep** (state `D`). Counting `D` is particular to Linux, and it means load alone cannot tell a CPU problem from an I/O problem. Compare it with the number of cores, from `nproc` or `/sys/devices/system/cpu/online`. `/proc/cpuinfo` describes each core, and `/proc/uptime` holds the seconds since boot.",
        )
        .figure(
            fig("procfs-cpu"),
            "Two readings of one process and of the machine, taken together. The process is the only busy one on a 4-core machine. Move the differences and the interval, and follow the arithmetic.",
        )
        .goal(
            "mix",
            "Make the process use 150% of one core while the machine spends 40% of its time in iowait.",
            fig("procfs-cpu"),
            "proc=150&wa=40",
            "Over 5 s, 150% of a core is 1.5 × 5 × 100 = 750 ticks of `utime` + `stime`, in any split. The machine has 4 × 5 × 100 = 2 000 ticks to account for, so 40% iowait is 800 of them.

Notice the two scales: the process at 150% is only 37.5% of this machine, because `top` measures a process against one core and the machine against all of them. And lengthen the interval without adding ticks: both percentages fall. A percentage is always a difference divided by an interval, never a single reading.",
        )
        .hint("There are 100 ticks to a second, so the process's percentage is its ticks ÷ the seconds. The machine's whole is cores × seconds × 100 ticks.")
        .number(
            "cpupct",
            "Ten seconds apart, a process's `stat` shows `utime` 51 200 and then 53 600, and `stime` 3 050 and then 3 250. `CLK_TCK` is 100. What CPU percentage does `top` show for it over that interval?",
            260.0,
            "%",
            "Δutime = 2 400 and Δstime = 200: 2 600 ticks, which is 26 s of CPU time in 10 s of wall time. That is 2.6 cores, shown as 260%, so it has at least three threads running.

Of its time, 200 ÷ 2 600, about 8%, was inside the kernel, in system calls: a normal share. A process that is mostly `stime` is asking the kernel for something in a tight loop, and `strace -c` (the system calls lesson) says what.",
        )
        .hint("Add the two differences, divide by 100 to get seconds of CPU time, then by the 10 s that passed.")
        .number(
            "iowait",
            "An 8-core machine. Two readings of the `cpu` line of `/proc/stat`, 5 s apart:

```
cpu  1200400 0 310200 9408800 96600 0 0 0 0 0
cpu  1200800 0 310400 9411200 97600 0 0 0 0 0
```

What percentage does `top` report as `wa` for that interval?",
            25.0,
            "%",
            "The differences are 400 user, 200 system, 2 400 idle and 1 000 iowait: 4 000 ticks, which is 8 cores × 5 s × 100, as it must be. So `wa` is 1 000 ÷ 4 000 = 25%, beside 10% `us`, 5% `sy` and 60% `id`.

Read it as: for a quarter of all core-time, a core sat idle with I/O outstanding. Only 15% of the machine is computing. Whatever is slow here is waiting for storage.",
        )
        .hint("Subtract column by column. The fifth number is iowait, and the sum of the differences is the whole.")
        .choice(
            "load6",
            "`uptime` on a 4-core machine shows `load average: 6.10, 5.85, 5.90`. `top` shows `3.0 us,  2.0 sy,  0.0 ni, 23.0 id, 72.0 wa`. Is the machine short of CPU?",
            &[
                "Yes: six tasks want four cores, so two are always queued.",
                "No: the cores are 5% busy. About six tasks are in state D, waiting for I/O, and Linux counts them in the load.",
                "No: a load of 6 is only a problem above 8, twice the number of cores.",
                "It cannot be said without the per-core numbers.",
            ],
            1,
            "Load counts tasks in state `R` and in state `D`. If six tasks were runnable on four cores, the cores would be 100% busy. They are 5% busy, so nearly all six are in `D`: blocked on a disk or a network filesystem. `wa` at 72% says the same from the CPU's side.

The first answer is the reading from other Unix systems, where load is the run queue only. Nor is there a safe multiple of the cores: a load of 3 made of three tasks stuck on a dead NFS mount is a problem, and a load of 8 on 8 cores of batch work is a machine doing its job. `vmstat 1`, below, splits the load into its two parts.",
        )
        .text(
            "Memory has one file, `/proc/meminfo`, and `free` is a reader of it. The lines that matter, on a machine with 32 GiB that has just read a large dataset:

```
MemTotal:       33554432 kB
MemFree:          262144 kB
MemAvailable:   29622272 kB
Buffers:          131072 kB
Cached:         30015488 kB
Dirty:             48120 kB
AnonPages:       2097152 kB
Shmem:             65536 kB
SwapTotal:       8388608 kB
SwapFree:        8388608 kB
HugePages_Total:       0
```

- `MemTotal`: the RAM the kernel manages. On a real machine it is a little less than what is installed.
- `MemFree`: RAM holding nothing at all.
- `Buffers` and `Cached`: the page cache (the memory lesson), file data kept in RAM because it was read or written. `Dirty` is the part that was written to and is not yet saved to disk.
- `AnonPages`: memory programs allocated for themselves, their heaps and stacks. No file is behind it, so it can only stay or go to swap.
- `Shmem`: shared memory and `tmpfs` files such as those in `/dev/shm`. It is counted inside `Cached` but, like anonymous memory, cannot simply be dropped.
- `SwapTotal`, `SwapFree`: swap space on disk.
- `HugePages_Total`: pages of 2 MiB set aside in advance; zero unless someone configured them.
- **`MemAvailable`**: the kernel's own estimate of how much a new program could get without swapping: the free memory plus the cache that can be dropped, less a reserve.

`free -h` prints the same. On current versions its `used` is `total` − `available`:

```
               total        used        free      shared  buff/cache   available
Mem:            32Gi       3.8Gi       256Mi        64Mi        28Gi        28Gi
Swap:          8.0Gi          0B       8.0Gi
```

On a machine that has been up for a while, `MemFree` is always small: the kernel keeps every file page it has read until something else wants the room, because unused RAM does no work. So `free` is the wrong column to worry about, and `available` is the right one.",
        )
        .figure(
            fig("procfs-meminfo"),
            "The same machine after a fresh boot, as a bar. In this model the kernel holds 1 GiB for itself, keeps 0.25 GiB free and will not drop the last 0.5 GiB of file pages. Grow the programs, read files, and watch which fields move.",
        )
        .goal(
            "cachefull",
            "Bring the machine to the state that frightens people for no reason: less than 1 GiB free, while a new job could still get 20 GiB or more.",
            fig("procfs-meminfo"),
            "free_max=1&avail_min=20",
            "Read files until the page cache has filled the room. `MemFree` falls to the 0.25 GiB the kernel keeps back, and `MemAvailable` hardly moves, because every cached page can be dropped the moment a program asks. This is a healthy machine, and the cache is why the second pass over a dataset is faster than the first.

Now grow the programs instead. The cache shrinks first and `MemAvailable` falls gigabyte for gigabyte. Only when it reaches zero does swapping begin or, with no swap, the OOM killer. Real trouble looks like that: low `MemAvailable`, swap traffic, and a line such as `Out of memory: Killed process 4242 (python)` in `sudo dmesg -T`.",
        )
        .hint("Leave the programs small and move the other slider.")
        .about(
            "avail",
            "A machine with 128 GB of RAM shows:

```
MemTotal:       131890000 kB
MemFree:           838860 kB
MemAvailable:    41943040 kB
Buffers:           419430 kB
Cached:          60817408 kB
Shmem:           18874368 kB
```

How many GiB can a new job count on without pushing the machine into swap? (1 GiB = 1 048 576 kB.)",
            40.0,
            0.5,
            "GiB",
            "`MemAvailable` is the kernel's answer: 41 943 040 kB ÷ 1 048 576 = 40 GiB.

`MemFree`, 0.8 GiB, is far too low, because it ignores the cache. `MemFree` + `Buffers` + `Cached`, about 59 GiB, is too high, and that is why the kernel does the sum for you: 18 GiB of that cache is `Shmem`, tensors in `/dev/shm` and other shared memory, which cannot be dropped. Before `MemAvailable` existed, people added free and cached by hand and were wrong in exactly this way.",
        )
        .hint("One of the six lines is the kernel's own estimate. Convert it from kB.")
        .text(
            "The rest of the machine is counted in the same style, a total since boot that you read twice:

- `/proc/vmstat`: memory events. `pgfault`, `pgmajfault` (faults that had to read from disk), `pswpin` and `pswpout` (pages swapped in and out), `oom_kill`.
- `/proc/diskstats`: per disk, the reads and writes completed, the sectors moved (512 bytes each) and the milliseconds spent. `iostat` is two readings of this file.
- `/proc/net/dev`: per network interface, the bytes, packets, errors and drops, received and sent.
- `/proc/interrupts`: how often each device interrupted each core. `/proc/mounts`: what is mounted where.

One newer set of files answers directly what the others only hint at. `/proc/pressure/cpu`, `memory` and `io` hold **pressure stall information**. This is `io`:

```
some avg10=31.20 avg60=28.75 avg300=12.04 total=4117760211
full avg10=24.85 avg60=22.10 avg300=9.31 total=3206411870
```

`some` is the share of time in which at least one task was stalled for want of the resource. `full` is the share in which every task that had work was stalled at once, so nothing got done (for `cpu` only `some` means anything machine-wide). The averages cover the last 10, 60 and 300 seconds, in percent; `total` is in microseconds since boot. These lines say: for a quarter of the last ten seconds, all work on this machine stood still, waiting for storage.

`/sys` is the same idea for devices, a tree with one value per file:

- `/sys/devices/system/cpu/online`: the cores in use, such as `0-3`. `cpu0/cache/` beneath it describes that core's caches, as you read them in the lab of the first course.
- `/sys/devices/system/node/`: one directory per NUMA node, with its cores and its memory.
- `/sys/block/sda/queue/`: a disk's request queue. `rotational` is 1 for a spinning disk (a virtual disk may say 1 as well), and `scheduler` shows the active I/O scheduler in brackets.
- `/sys/class/net/eth0/statistics/`: the counters of `/proc/net/dev`, one per file. `/sys/class/net/eth0/speed` is the link's speed in Mbit/s, or −1 on a virtual interface.
- `/sys/fs/cgroup/`: the cgroup tree of the containers lesson, where every group has its own `cpu.stat`, `memory.current` and pressure files.

The kernel's settings live under `/proc/sys`, and `sysctl` reads them with dots for slashes:

```bash
sysctl vm.swappiness fs.file-max
cat /proc/sys/vm/swappiness
```

```
vm.swappiness = 60
fs.file-max = 9223372036854775807
60
```

`vm.swappiness` sets how readily the kernel swaps anonymous memory out instead of dropping cache. `fs.file-max` is the limit on open files for the whole machine, so large that the per-process limit is the one you hit. Writing to these files changes the running kernel and needs root: on a machine you share, only read them.",
        )
        .about(
            "link",
            "A file server has a 1 Gbit/s link. Two readings of its interface's received-bytes counter in `/proc/net/dev`, 10 s apart, are 8 412 665 000 and 9 537 665 000. What percentage of the link's capacity is it receiving?",
            90.0,
            1.0,
            "%",
            "1 125 000 000 bytes in 10 s is 112.5 MB/s. Times 8 is 900 Mbit/s: 90% of a 1 Gbit/s link, whose ceiling is 125 MB/s. That link is the bottleneck: nothing sent over it will go faster, however fast the disks at either end are. It is the usual reason a dataset on a file server loads at just over 100 MB/s.

Mind the factor of 8: links are sold in bits per second and files are measured in bytes. And utilisation is only one of three things to check: `ip -s link` also shows the interface's `errors` and `dropped` counters, which should not be climbing.",
        )
        .hint("Bytes per second first, then bits per second: a byte is 8 bits, and 1 Gbit/s is 1 000 000 000 bits a second.")
        .text(
            "Counters are no use without a question. Brendan Gregg's **USE method** supplies it: for every resource, check its **utilisation** (how busy it is), its **saturation** (how much work is queued because it is busy) and its **errors**. Saturation is what makes things slow: a resource at 100% with nothing queued is merely well used.

- **CPU**. Utilisation: `us` + `sy`. Saturation: more runnable tasks than cores (`r` in `vmstat`, the load average, CPU pressure).
- **Memory**. Utilisation: `MemAvailable` against `MemTotal`. Saturation: swapping (`si` and `so` above zero), memory pressure. Errors: OOM kills in `sudo dmesg -T`.
- **Disk**. Utilisation: `%util` in `iostat -x 1`. Saturation: its queue length `aqu-sz` and waiting time `r_await`, tasks in state `D`, high `wa`, I/O pressure.
- **Network**. Utilisation: bytes per second against the link speed (`sar -n DEV 1`, or `/proc/net/dev` read twice). Saturation and errors: the drops and errors of `ip -s link`.

One tool shows the first three at once. `vmstat 1` prints a line a second:

```
procs -----------memory---------- ---swap-- -----io---- -system-- -------cpu-------
 r  b   swpd   free   buff  cache   si   so    bi    bo   in   cs us sy id wa st gu
 0  6      0 262144  98304 9601024    0    0 158720   112 1688 2734  1  2 25 72  0  0
```

- `r`: tasks runnable, on a core or queued for one. `b`: tasks blocked in uninterruptible sleep.
- `swpd`, `free`, `buff`, `cache`: swap in use, `MemFree`, `Buffers`, and `Cached` plus the reclaimable slab (`SReclaimable`), in KiB.
- `si`, `so`: KiB swapped in and out per second. `bi`, `bo`: KiB read from and written to disks per second.
- `in`, `cs`: interrupts and context switches per second.
- `us sy id wa st`: the shares of `/proc/stat` that you computed above. Newer versions add `gu`, time spent running virtual machines.

The first line `vmstat` prints is the average since boot: ignore it. The line above is a 4-core machine with nothing queued for a core, six tasks blocked, 155 MiB a second coming off a disk and 72% iowait: saturated storage.",
        )
        .figure(
            fig("procfs-vmstat"),
            "A model machine: 4 cores, 16 GiB of RAM, 8 GiB of swap and one disk that reads 160 MB a second, one request at a time. A CPU-bound task never sleeps. An I/O-bound task reads the disk in a loop and computes for a tenth of the time. Each line is one second. First make `r` twice the number of cores, and see which columns do not move.",
        )
        .goal(
            "idleslow",
            "Make a machine on which work is stalled although the CPUs are at most 20% busy (`us` + `sy`).",
            fig("procfs-vmstat"),
            "waiting=1&busy_max=20",
            "With the CPU-bound tasks gone, two I/O-bound tasks are enough: the disk serves one request at a time, so with two readers one is always queued. `b` shows the blocked tasks, `bi` sits at the disk's limit, `wa` is high, and `us` + `sy` is a few percent. This is the usual shape of a starved training job: the GPU waits for the loader, and the loader waits for storage in state `D`. More workers only lengthen the queue: `b` grows and `bi` stays where it was.

Too much memory gets you there as well. Once the programs want more than fits, `si` and `so` leave zero, their threads spend their time waiting for their own pages to come back, and `us` collapses.

Either way a CPU graph shows an idle machine. Compare the one you made first: `r` at 8, `us` near 100, nothing blocked.",
        )
        .hint("A task that waits for the disk uses no CPU. Take the CPU-bound tasks away and add readers.")
        .text(
            "When you sit down at a sick machine, do not open `top` and stare. Gregg's checklist, written when he was at Netflix, is ten commands that take about a minute and look at every resource once:

1. `uptime`: the load averages. Rising or falling, and how do they compare with the cores?
2. `dmesg -T | tail`: the kernel's last messages. OOM kills, disk errors, a link that dropped. (His list has plain `dmesg | tail`; `-T` prints the times as dates.)
3. `vmstat 1`: the run queue, swapping and the CPU split, second by second.
4. `mpstat -P ALL 1`: the split per core. One core at 100% and the rest idle is a single thread at its limit, which the average hides.
5. `pidstat 1`: CPU per process, second by second. Who.
6. `iostat -xz 1`: per disk, the throughput, waiting time, queue length and `%util`.
7. `free -m`: memory, and its `available` column.
8. `sar -n DEV 1`: bytes and packets per interface.
9. `sar -n TCP,ETCP 1`: connections opened, and retransmissions.
10. `top`: everything once more, to check what you concluded.

`uptime`, `vmstat`, `free` and `top` come with the `procps` package and `dmesg` with `util-linux`, so they are on every machine. `mpstat`, `pidstat`, `iostat` and `sar` are in the **`sysstat`** package, which often is not installed (`sudo apt install sysstat`). On Ubuntu, `dmesg` needs `sudo`. Where `sysstat` is missing, you know what its tools read, and `/proc/pressure/` gives the saturation of three resources in three small files.",
        )
        .figure(
            fig("procfs-diagnose"),
            "Three machines of 4 cores and 16 GiB, each with one fault. Pick a tool to see its output, computed from what runs there. In the per-process view, press a row to mark a process. You can end the marked process and see what the tools say five minutes later.",
        )
        .goal(
            "culprit",
            "Machine B: \"training has been crawling for ten minutes\". Find the process responsible, end it, and leave the machine with nothing saturated.",
            fig("procfs-diagnose").set("machine", "b"),
            "machine=b&sat=none",
            "`uptime` shows a load near 6 on 4 cores, and climbing. `vmstat` settles what kind: `r` is 1 and `b` is 5, with `wa` about 70%, so it is not the CPU. `iostat` confirms the disk: `%util` 100, with five requests in its queue.

Then who. Sorting by `%CPU` points at `ffmpeg`, which is innocent: one busy core out of four. The disk's question is answered by the `kB_rd/s` column, where `rclone` reads four times what the training job does, through its four parallel transfers. End it and `b` falls to 1, the queue is gone and training has the disk to itself.

The order matters: first which resource, from its saturation, and only then which process, in the column for that resource. On machine A the same method ends at `%CPU`; on machine C at `RSS` and `majflt/s`.",
        )
        .hint("Look at `vmstat` before the processes: is it `r` or `b` that is high? Then read the per-process column that belongs to that resource.")
        .text(
            "Three cases, as you will meet them.

**The GPU sits at 30%.** `nvidia-smi` shows low utilisation during training: the GPU is waiting for batches, so look at the DataLoader workers. If each is near 100% CPU, with `us` high and `r` above the number of cores, decoding and augmentation are the bottleneck: use more cores, lighter transforms, or data preprocessed once. If instead they sit in state `D`, with `wa` and I/O pressure high and CPU to spare, storage is the bottleneck: typically millions of small files on a network filesystem. Copy the dataset to a local disk, or pack it into large shard files. `iostat` sees only local disks; for a network filesystem the evidence is the `D` states, `/proc/pressure/io` and the interface's counters.

**\"The machine has no free memory.\"** `free` is 300 MiB and someone wants to reboot. Check `available`: if it is tens of GiB, with `si` and `so` at zero and no memory pressure, the RAM is holding page cache and the machine is healthy.

**A service is slow in bursts, and every graph is calm.** It runs with a CPU limit (`--cpus 2` on a container, or `CPUQuota=200%` in a systemd unit), which is `200000 100000` in its cgroup's `cpu.max`: 200 ms of CPU time in every 100 ms period. The program sees all 16 cores of the host and starts 16 threads. Under load they burn the 200 ms in 12.5 ms, and the kernel then stops the whole group for the other 87.5 ms. The machine is mostly idle, the load is low, and requests wait. The evidence is in the group's own counters (its path is in `/proc/<pid>/cgroup`):

```bash
cat /sys/fs/cgroup/system.slice/model-server.service/cpu.stat
```

```
usage_usec 81652311000
user_usec 77204100000
system_usec 4448211000
nr_periods 412300
nr_throttled 268000
throttled_usec 21440000000
```

`nr_throttled` ÷ `nr_periods` is the share of periods in which the group ran out of quota: 65% here. Raise the limit, or set the number of threads to match it.",
        )
        .text(
            "**What you can do now**

- Read a process's command line, open files, limits, state and memory from `/proc/<pid>/`.
- Turn two readings of a counter into a rate: CPU percent from ticks, bytes per second from an interface.
- Say what `us`, `sy`, `id`, `wa` and the load average count, and why a high load can mean idle CPUs.
- Judge memory by `MemAvailable`, not by `MemFree`.
- Read a line of `vmstat 1`, name the saturated resource, and only then look for the process.
- Run the first-minute checklist, and find CPU throttling in a cgroup's `cpu.stat`.

Next: the second lab, where you set up a service, a network and a container by hand. After it comes the build: a container runtime.",
        )
}

/// Clock ticks in a second, as `getconf CLK_TCK` gives it on Linux.
const CLK_TCK: u32 = 100;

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

/// A rate or a count rounded to a whole number that is not negative.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rounded(value: f64) -> u64 {
    if value.is_nan() {
        return 0;
    }
    value.round().max(0.0) as u64
}

/// MiB as a size in GiB that people say: "28.25 GiB".
fn gib(mib: u32) -> String {
    format!("{} GiB", tidy(f64::from(mib) / 1024.0, 2))
}

/// The names of what is saturated, as a phrase: "the CPU and the disk".
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

// Two readings of the CPU counters.

/// The CPU a process used between two readings of its `stat`, as `top`
/// shows it: a percentage of one core. `utime` and `stime` are the
/// differences, in clock ticks.
pub fn cpu_percent(utime: u32, stime: u32, seconds: u32) -> f64 {
    f64::from(utime + stime) / f64::from(CLK_TCK) / f64::from(seconds.max(1)) * 100.0
}

/// `part` as a percentage of `whole`.
pub fn share(part: u32, whole: u32) -> f64 {
    if whole == 0 {
        0.0
    } else {
        100.0 * f64::from(part) / f64::from(whole)
    }
}

/// One process's `utime` and `stime` and the machine's `cpu` line, each
/// read twice, an interval apart. The process is the only busy one.
#[derive(Clone, Debug)]
pub struct Ticks {
    cores: u32,
    /// What the process's `utime` and `stime` gained, in ticks.
    user: u32,
    system: u32,
    /// What the machine's `iowait` gained, in ticks.
    wait: u32,
    /// The interval between the readings, in seconds.
    secs: u32,
}

impl Ticks {
    /// The process's counters at the first reading.
    const UTIME: u32 = 81_250;
    const STIME: u32 = 6_400;
    /// The machine's at the first reading: user, nice, system, idle, iowait.
    const MACHINE: [u32; 5] = [9_204_100, 3_120, 1_310_550, 61_882_400, 402_760];

    /// `user`, `sys` and `wait` are the differences in ticks, `secs` the
    /// interval and `cores` the machine's cores.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            cores: whole(spec, "cores", 4, (1, 8)),
            user: whole(spec, "user", 300, (0, 2000)),
            system: whole(spec, "sys", 50, (0, 1000)),
            wait: whole(spec, "wait", 0, (0, 3000)),
            secs: whole(spec, "secs", 5, (1, 10)),
        };
        me.fit();
        me
    }

    /// Every tick the machine has to account for in the interval.
    fn total(&self) -> u32 {
        self.cores * self.secs * CLK_TCK
    }

    /// No more ticks are handed out than the interval holds.
    fn fit(&mut self) {
        let total = self.total();
        self.user = self.user.min(total);
        self.system = self.system.min(total - self.user);
        self.wait = self.wait.min(total - self.user - self.system);
    }

    fn idle(&self) -> u32 {
        self.total() - self.user - self.system - self.wait
    }

    /// The process, as a percentage of one core.
    fn process(&self) -> f64 {
        cpu_percent(self.user, self.system, self.secs)
    }

    /// The machine's `us`, `sy`, `id` and `wa`, in percent.
    fn split(&self) -> [f64; 4] {
        let total = self.total();
        [
            share(self.user, total),
            share(self.system, total),
            share(self.idle(), total),
            share(self.wait, total),
        ]
    }

    /// The machine's differences: user, nice, system, idle, iowait.
    fn moved(&self) -> [u32; 5] {
        [self.user, 0, self.system, self.idle(), self.wait]
    }
}

impl Figure for Ticks {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let first = "reading 1, t = 0 s".to_owned();
        let second = format!("reading 2, t = {} s", self.secs);

        // The process.
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "One process: /proc/4242/stat",
        );
        for (x, name) in [(270.0, "utime (field 14)"), (392.0, "stime (field 15)")] {
            svg.text((x, 30.0), "lf-end lf-tiny lf-muted", name);
        }
        let rows = [
            (&first, Self::UTIME, Self::STIME, "lf-mono lf-small"),
            (
                &second,
                Self::UTIME + self.user,
                Self::STIME + self.system,
                "lf-mono lf-small",
            ),
        ];
        for (i, (label, utime, stime, class)) in rows.into_iter().enumerate() {
            let y = 46.0 + 16.0 * i as f64;
            svg.text((8.0, y), "lf-small", label);
            svg.text((270.0, y), &format!("lf-end {class}"), &utime.to_string());
            svg.text((392.0, y), &format!("lf-end {class}"), &stime.to_string());
        }
        svg.line((150.0, 67.0), (392.0, 67.0), "lf-rule");
        svg.text((8.0, 82.0), "lf-small lf-bold", "difference, in ticks");
        svg.text(
            (270.0, 82.0),
            "lf-end lf-mono lf-small lf-bold",
            &self.user.to_string(),
        );
        svg.text(
            (392.0, 82.0),
            "lf-end lf-mono lf-small lf-bold",
            &self.system.to_string(),
        );
        svg.text(
            (200.0, 102.0),
            "lf-mid lf-small",
            &format!(
                "({} + {}) ticks ÷ {CLK_TCK} ÷ {} s = {} cores",
                self.user,
                self.system,
                self.secs,
                tidy(self.process() / 100.0, 2)
            ),
        );
        svg.text(
            (200.0, 124.0),
            "lf-mid lf-big",
            &format!("the process: {}% of one core", tidy(self.process(), 1)),
        );
        svg.line((8.0, 136.0), (392.0, 136.0), "lf-rule");

        // The machine.
        svg.text(
            (8.0, 152.0),
            "lf-small lf-bold",
            &format!(
                "The machine: the cpu line of /proc/stat, {} cores",
                self.cores
            ),
        );
        let columns = [
            (136.0, "user"),
            (184.0, "nice"),
            (250.0, "system"),
            (322.0, "idle"),
            (392.0, "iowait"),
        ];
        for (x, name) in columns {
            svg.text((x, 168.0), "lf-end lf-tiny lf-muted", name);
        }
        let moved = self.moved();
        let lines: [(&str, [u32; 5], &str); 3] = [
            ("reading 1", Self::MACHINE, "lf-mono lf-small"),
            (
                "reading 2",
                std::array::from_fn(|i| Self::MACHINE[i] + moved[i]),
                "lf-mono lf-small",
            ),
            ("difference", moved, "lf-mono lf-small lf-bold"),
        ];
        for (i, (label, values, class)) in lines.into_iter().enumerate() {
            let y = 184.0 + 16.0 * i as f64;
            svg.text(
                (8.0, y),
                if i == 2 {
                    "lf-small lf-bold"
                } else {
                    "lf-small"
                },
                label,
            );
            for ((x, _), value) in columns.into_iter().zip(values) {
                svg.text((x, y), &format!("lf-end {class}"), &value.to_string());
            }
        }
        svg.text(
            (200.0, 236.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "of {} ticks = {} cores × {} s × {CLK_TCK} ticks a second",
                grouped(u128::from(self.total())),
                self.cores,
                self.secs
            ),
        );
        // The split as a bar, each part with its name.
        let [us, sy, id, wa] = self.split();
        let parts = [
            (us, "us", "lf-c1"),
            (sy, "sy", "lf-c2"),
            (id, "id", "lf-box"),
            (wa, "wa", "lf-fill-warn"),
        ];
        let mut x = 8.0;
        for (percent, name, class) in parts {
            let width = 384.0 * percent / 100.0;
            if width > 0.0 {
                svg.rect((x, 244.0, width, 20.0), 2.0, class);
            }
            if width >= 30.0 {
                svg.text((x + width / 2.0, 258.0), "lf-mid lf-small", name);
            }
            x += width;
        }
        svg.text(
            (200.0, 284.0),
            "lf-mid lf-mono lf-small",
            &format!("%Cpu(s): {us:4.1} us, {sy:4.1} sy, {id:4.1} id, {wa:4.1} wa"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "user",
                "Δutime, the process",
                (0.0, 2000.0, 25.0),
                f64::from(self.user),
                format!("{} ticks", self.user),
            ),
            slider(
                "sys",
                "Δstime, the process",
                (0.0, 1000.0, 25.0),
                f64::from(self.system),
                format!("{} ticks", self.system),
            ),
            slider(
                "wait",
                "Δiowait, the machine",
                (0.0, 3000.0, 50.0),
                f64::from(self.wait),
                format!("{} ticks", self.wait),
            ),
            slider(
                "secs",
                "Interval",
                (1.0, 10.0, 1.0),
                f64::from(self.secs),
                format!("{} s", self.secs),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let total = self.total();
        if let Some(value) = action.set("user") {
            self.user = stop(value, 0, 2000).min(total - self.system - self.wait);
        }
        if let Some(value) = action.set("sys") {
            self.system = stop(value, 0, 1000).min(total - self.user - self.wait);
        }
        if let Some(value) = action.set("wait") {
            self.wait = stop(value, 0, 3000).min(total - self.user - self.system);
        }
        if let Some(value) = action.set("secs") {
            self.secs = stop(value, 1, 10);
            self.fit();
        }
    }

    fn readout(&self) -> String {
        let [us, sy, id, wa] = self.split();
        format!(
            "Over {} s the process used {} + {} = {} ticks, which is {}% of one core; the machine's {} cores spent {}% in user code, {}% in the kernel, {}% idle and {}% in iowait.",
            self.secs,
            self.user,
            self.system,
            self.user + self.system,
            tidy(self.process(), 1),
            self.cores,
            tidy(us, 1),
            tidy(sy, 1),
            tidy(id, 1),
            tidy(wa, 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let [us, sy, id, wa] = self.split();
        let near = |value: f64, want: &str| {
            want.parse::<f64>()
                .is_ok_and(|want| (value - want).abs() < 0.05)
        };
        all_wanted(goal, |key, want| match key {
            "proc" => near(self.process(), want),
            "us" => near(us, want),
            "sy" => near(sy, want),
            "id" => near(id, want),
            "wa" => near(wa, want),
            "secs" => want.parse() == Ok(self.secs),
            _ => false,
        })
    }
}

// Memory, as /proc/meminfo counts it.

/// What the kernel keeps free whatever is asked of it, in MiB.
const KEPT_FREE: u32 = 256;
/// File pages in use that are not dropped (the code of running programs).
const FILE_FLOOR: u32 = 512;

/// Where a machine's memory ends up, in MiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settled {
    /// The programs' memory that is in RAM, and the part pushed to swap.
    pub resident: u32,
    pub swapped: u32,
    /// The page cache, free memory and what a new program could get.
    pub files: u32,
    pub free: u32,
    pub available: u32,
    /// More is wanted than RAM and swap hold.
    pub oom: bool,
}

/// The model of memory the figures share. The kernel holds `kernel` MiB,
/// keeps [`KEPT_FREE`] free and never drops the last [`FILE_FLOOR`] of
/// file pages. The programs get the `want` they ask for while it fits;
/// what does not fit goes to swap. The page cache holds the `files` read
/// so far, squeezed into the room that is left.
pub fn settle(ram: u32, kernel: u32, swap: u32, want: u32, files: u32) -> Settled {
    let fit = ram - kernel - KEPT_FREE - FILE_FLOOR;
    let resident = want.min(fit);
    let over = want - resident;
    let room = ram - kernel - KEPT_FREE - resident;
    let files = files.clamp(FILE_FLOOR, room);
    let free = ram - kernel - resident - files;
    Settled {
        resident,
        swapped: over.min(swap),
        files,
        free,
        available: (free - KEPT_FREE) + (files - FILE_FLOOR),
        oom: over > swap,
    }
}

/// A size in MiB as `free -h` prints it: one decimal under ten, whole
/// above.
fn human(mib: u32) -> String {
    if mib == 0 {
        return "0B".to_owned();
    }
    let (value, unit) = if mib >= 1024 {
        (f64::from(mib) / 1024.0, "Gi")
    } else {
        (f64::from(mib), "Mi")
    };
    let short = format!("{value:.1}");
    if short.len() <= 3 {
        format!("{short}{unit}")
    } else {
        format!("{}{unit}", value.trunc())
    }
}

/// The two rows of `free`, drawn under its header: where each column
/// ends, and the values as text.
fn draw_free(svg: &mut Svg, top: f64, mem: [String; 6], swap: [String; 3]) {
    const EDGES: [f64; 6] = [104.0, 152.0, 200.0, 252.0, 322.0, 392.0];
    const NAMES: [&str; 6] = ["total", "used", "free", "shared", "buff/cache", "available"];
    for (x, name) in EDGES.into_iter().zip(NAMES) {
        svg.text((x, top), "lf-end lf-mono lf-tiny lf-muted", name);
    }
    svg.text((8.0, top + 13.0), "lf-mono lf-tiny", "Mem:");
    for (x, value) in EDGES.into_iter().zip(mem) {
        let class = if x > 390.0 {
            "lf-end lf-mono lf-tiny lf-accent lf-bold"
        } else {
            "lf-end lf-mono lf-tiny"
        };
        svg.text((x, top + 13.0), class, &value);
    }
    svg.text((8.0, top + 26.0), "lf-mono lf-tiny", "Swap:");
    for (x, value) in EDGES.into_iter().zip(swap) {
        svg.text((x, top + 26.0), "lf-end lf-mono lf-tiny", &value);
    }
}

/// How a machine's memory stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    Roomy,
    CacheFull,
    Tight,
    Swapping,
    Oom,
}

impl Standing {
    fn key(self) -> &'static str {
        match self {
            Self::Roomy => "roomy",
            Self::CacheFull => "cachefull",
            Self::Tight => "tight",
            Self::Swapping => "swapping",
            Self::Oom => "oom",
        }
    }
}

/// A machine's memory as a bar built from the fields of `/proc/meminfo`,
/// with `free -h` and the lines themselves beneath it.
#[derive(Clone, Debug)]
pub struct Meminfo {
    /// What the programs ask for, in GiB.
    anon: u32,
    /// The file data read since boot, in GiB.
    read: u32,
    swap: bool,
}

impl Meminfo {
    const RAM: u32 = 32 * 1024;
    const KERNEL: u32 = 1024;
    const SWAP: u32 = 8 * 1024;
    /// File pages read while booting.
    const BOOT_FILES: u32 = 1024;
    /// The parts of the page cache `meminfo` lists apart.
    const BUFFERS: u32 = 128;
    const SHMEM: u32 = 64;

    /// `anon` is the programs' memory and `read` the file data read, both
    /// in GiB; `swap=0` takes the swap away.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            anon: whole(spec, "anon", 2, (1, 44)),
            read: whole(spec, "read", 0, (0, 64)),
            swap: spec.text("swap", "1") != "0",
        }
    }

    fn swap_size(&self) -> u32 {
        if self.swap { Self::SWAP } else { 0 }
    }

    fn settled(&self) -> Settled {
        settle(
            Self::RAM,
            Self::KERNEL,
            self.swap_size(),
            self.anon * 1024,
            Self::BOOT_FILES + self.read * 1024,
        )
    }

    fn standing(&self) -> Standing {
        let now = self.settled();
        if now.oom {
            Standing::Oom
        } else if now.swapped > 0 {
            Standing::Swapping
        } else if now.available < Self::RAM / 10 {
            Standing::Tight
        } else if now.free <= 1024 {
            Standing::CacheFull
        } else {
            Standing::Roomy
        }
    }

    /// The standing in a sentence, for the drawing.
    fn verdict(&self) -> String {
        match self.standing() {
            Standing::Roomy => "Healthy: plenty is free.".to_owned(),
            Standing::CacheFull => "Healthy: little is free because the cache is full.".to_owned(),
            Standing::Tight => "Tight: the programs have squeezed the cache out.".to_owned(),
            Standing::Swapping => format!(
                "Saturated: {} of the programs is in swap.",
                gib(self.settled().swapped)
            ),
            Standing::Oom => "Out of memory: the OOM killer ends a process.".to_owned(),
        }
    }

    /// The lines of `/proc/meminfo` the figure shows, in kB.
    fn lines(&self) -> [(&'static str, u64); 8] {
        let now = self.settled();
        let kb = |mib: u32| u64::from(mib) * 1024;
        [
            ("MemTotal:", kb(Self::RAM)),
            ("MemFree:", kb(now.free)),
            ("MemAvailable:", kb(now.available)),
            ("Buffers:", kb(Self::BUFFERS)),
            ("Cached:", kb(now.files - Self::BUFFERS)),
            ("AnonPages:", kb(now.resident)),
            ("SwapTotal:", kb(self.swap_size())),
            ("SwapFree:", kb(self.swap_size() - now.swapped)),
        ]
    }

    /// The `Mem:` and `Swap:` rows of `free -h`.
    fn free_rows(&self) -> ([String; 6], [String; 3]) {
        let now = self.settled();
        (
            [
                human(Self::RAM),
                human(Self::RAM - now.available),
                human(now.free),
                human(Self::SHMEM),
                human(now.files),
                human(now.available),
            ],
            [
                human(self.swap_size()),
                human(now.swapped),
                human(self.swap_size() - now.swapped),
            ],
        )
    }
}

impl Figure for Meminfo {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let now = self.settled();
        let unit = 384.0 / f64::from(Self::RAM);
        let at = |mib: u32| 8.0 + unit * f64::from(mib);
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "32 GiB of RAM, by what holds it",
        );
        // The bar: kernel, programs, page cache, free.
        let parts = [
            (Self::KERNEL, "", "lf-c4"),
            (now.resident, "programs", "lf-c1"),
            (now.files, "page cache", "lf-c2"),
            (now.free, "free", "lf-box"),
        ];
        let mut from = 0;
        for (size, name, class) in parts {
            let width = unit * f64::from(size);
            svg.rect((at(from), 20.0, width, 30.0), 2.0, class);
            if width >= 64.0 && !name.is_empty() {
                svg.text((at(from) + width / 2.0, 39.0), "lf-mid lf-small", name);
            }
            from += size;
        }
        // What a new program could get: the cache that can go, and the
        // free memory above what the kernel keeps back.
        if now.available > 0 {
            let x1 = at(Self::KERNEL + now.resident + FILE_FLOOR);
            let x2 = at(Self::RAM - KEPT_FREE);
            svg.path(&format!("M{x1} 54 v6 H{x2} v-6"), "lf-none lf-accent-line");
            svg.text(
                (((x1 + x2) / 2.0).clamp(92.0, 308.0), 76.0),
                "lf-mid lf-accent lf-bold",
                &format!("MemAvailable: {}", gib(now.available)),
            );
        } else {
            svg.text((392.0, 76.0), "lf-end lf-bad lf-bold", "MemAvailable: 0");
        }
        let legend = [
            (8.0, 96.0, "lf-c4", format!("kernel: {}", gib(Self::KERNEL))),
            (
                206.0,
                96.0,
                "lf-c1",
                format!("programs: {}", gib(now.resident)),
            ),
            (
                8.0,
                112.0,
                "lf-c2",
                format!("page cache: {}", gib(now.files)),
            ),
            (206.0, 112.0, "lf-box", format!("free: {}", gib(now.free))),
        ];
        for (x, y, class, text) in legend {
            svg.rect((x, y - 9.0, 10.0, 10.0), 2.0, class);
            svg.text((x + 16.0, y), "lf-small", &text);
        }
        if self.swap {
            let width = unit * f64::from(Self::SWAP);
            svg.rect((8.0, 122.0, width, 9.0), 2.0, "lf-box");
            if now.swapped > 0 {
                svg.rect(
                    (8.0, 122.0, unit * f64::from(now.swapped), 9.0),
                    2.0,
                    "lf-fill-bad",
                );
            }
            svg.text(
                (16.0 + width, 131.0),
                "lf-small",
                &format!(
                    "swap: {} of {} used",
                    tidy(f64::from(now.swapped) / 1024.0, 2),
                    gib(Self::SWAP)
                ),
            );
        } else {
            svg.text((8.0, 131.0), "lf-small lf-muted", "no swap");
        }

        svg.text((8.0, 150.0), "lf-mono lf-tiny lf-muted", "$ free -h");
        let (mem, swap) = self.free_rows();
        draw_free(&mut svg, 163.0, mem, swap);

        svg.text((8.0, 208.0), "lf-mono lf-tiny lf-muted", "/proc/meminfo");
        for (i, (name, value)) in self.lines().into_iter().enumerate() {
            let x = if i < 4 { 8.0 } else { 210.0 };
            let y = 221.0 + 13.0 * (i % 4) as f64;
            let class = if name == "MemAvailable:" {
                "lf-mono lf-tiny lf-accent lf-bold"
            } else {
                "lf-mono lf-tiny"
            };
            svg.text((x, y), class, name);
            svg.text(
                (x + 182.0, y),
                &format!("lf-end {class}"),
                &format!("{value} kB"),
            );
        }
        let class = match self.standing() {
            Standing::Roomy | Standing::CacheFull => "lf-mid lf-good",
            Standing::Tight => "lf-mid lf-warn",
            Standing::Swapping | Standing::Oom => "lf-mid lf-bad",
        };
        svg.text((200.0, 284.0), class, &self.verdict());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "anon",
                "Memory the programs ask for",
                (1.0, 44.0, 1.0),
                f64::from(self.anon),
                format!("{} GiB", self.anon),
            ),
            slider(
                "read",
                "File data read since boot",
                (0.0, 64.0, 2.0),
                f64::from(self.read),
                format!("{} GiB", self.read),
            ),
            toggle("swap", "8 GiB of swap", self.swap),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(value) = action.set("anon") {
            self.anon = stop(value, 1, 44);
        }
        if let Some(value) = action.set("read") {
            self.read = stop(value, 0, 64);
        }
        if action.pressed() == Some("swap") {
            self.swap = !self.swap;
        }
    }

    fn readout(&self) -> String {
        let now = self.settled();
        let standing = match self.standing() {
            Standing::Roomy => "healthy, with plenty free".to_owned(),
            Standing::CacheFull => {
                "healthy, because the full cache can be dropped at once".to_owned()
            }
            Standing::Tight => "tight, with the cache squeezed out".to_owned(),
            Standing::Swapping => format!("saturated, with {} in swap", gib(now.swapped)),
            Standing::Oom => "out of memory, and the OOM killer ends a process".to_owned(),
        };
        format!(
            "Of 32 GiB the programs hold {}, the page cache {} and {} is free, so MemAvailable is {}: {standing}.",
            gib(now.resident),
            gib(now.files),
            gib(now.free),
            gib(now.available)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let now = self.settled();
        let against = |mib: u32, want: &str, holds: fn(f64, f64) -> bool| {
            want.parse::<f64>()
                .is_ok_and(|want| holds(f64::from(mib), want * 1024.0))
        };
        all_wanted(goal, |key, want| match key {
            "free_max" => against(now.free, want, |have, bound| have <= bound),
            "free_min" => against(now.free, want, |have, bound| have >= bound),
            "avail_max" => against(now.available, want, |have, bound| have <= bound),
            "avail_min" => against(now.available, want, |have, bound| have >= bound),
            "swapped_min" => against(now.swapped, want, |have, bound| have >= bound),
            "state" => want == self.standing().key(),
            "swap" => (want == "1") == self.swap,
            _ => false,
        })
    }
}

// A model machine, for `vmstat` and for the tools of the first minute.

/// The machine the last two figures run on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Host {
    cores: u32,
    /// RAM and swap, in MiB.
    ram: u32,
    swap: u32,
}

impl Host {
    /// What the kernel holds for itself, and the `Buffers` part of the
    /// page cache, in MiB.
    const KERNEL: u32 = 512;
    const BUFFERS: u32 = 96;

    fn new(cores: u32) -> Self {
        Self {
            cores,
            ram: 16 * 1024,
            swap: 8 * 1024,
        }
    }

    /// The most file pages that fit beside `resident` MiB of programs.
    fn room(self, resident: u32) -> u32 {
        self.ram - Self::KERNEL - KEPT_FREE - resident
    }
}

/// What the disk reads in a second when it never rests, in KiB.
const DISK_KIB: f64 = 160_000.0;
/// What swapping moves each way in a second at most, in KiB: single
/// pages, far apart.
const SWAP_KIB: f64 = 40_000.0;
/// An I/O-bound thread with the disk to itself: the share of its time it
/// waits for the disk, and the share it computes.
const IO_ON_DISK: f64 = 0.9;
const IO_ON_CPU: f64 = 0.1;
/// The size of one read request and of one page, in KiB.
const REQUEST_KIB: f64 = 128.0;
const PAGE_KIB: f64 = 4.0;

/// What runs on the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Load {
    /// Threads that compute and never sleep.
    cpu: u32,
    /// Threads that read the disk in a loop.
    io: u32,
    /// The memory the programs ask for, in MiB.
    want: u32,
}

/// What the machine settles to under a load. Times are in cores: 1.0 is
/// one core busy all the time.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Steady {
    cores: u32,
    /// Threads on a core or queued for one, and threads in state D.
    runnable: f64,
    blocked: f64,
    user: f64,
    system: f64,
    iowait: f64,
    /// The CPU time of the I/O-bound threads, in cores.
    io_cpu: f64,
    /// File data read and pages swapped each way, in KiB a second.
    read_kib: f64,
    swap_kib: f64,
    /// The disk time asked for, as a share of the disk: above 1 it queues.
    disk_demand: f64,
    /// The share of its time a computing thread waits for its own pages.
    stall: f64,
    memory: Settled,
}

/// The model. A CPU-bound thread wants a whole core. An I/O-bound thread
/// with the disk to itself waits for it [`IO_ON_DISK`] of the time; the
/// disk serves one request at a time, so more readers share its
/// [`DISK_KIB`]. Programs that want more memory than fits have the rest
/// in swap, and their computing threads then wait for pages in
/// proportion to the share that is swapped. A core with nothing to run
/// counts as iowait while a blocked thread is outstanding for it.
fn steady(host: Host, load: Load) -> Steady {
    let memory = settle(host.ram, Host::KERNEL, host.swap, load.want, FILE_FLOOR);
    let over = load.want - memory.resident;
    let stall = if over == 0 || load.cpu == 0 {
        0.0
    } else {
        (4.0 * f64::from(over) / f64::from(load.want)).min(0.9)
    };
    let ready = f64::from(load.cpu) * (1.0 - stall);
    let stalled = f64::from(load.cpu) * stall;
    let file_demand = IO_ON_DISK * f64::from(load.io);
    let disk_demand = file_demand + stall;
    let scale = if disk_demand > 1.0 {
        1.0 / disk_demand
    } else {
        1.0
    };
    let read_kib = DISK_KIB * file_demand * scale;
    let swap_kib = SWAP_KIB * stall * scale;
    let io_cpu = IO_ON_CPU / IO_ON_DISK * file_demand * scale;
    let runnable = ready + io_cpu;
    let blocked = f64::from(load.io) - io_cpu + stalled;
    // Reclaiming and swapping pages costs kernel time.
    let reclaim = 0.25 * stall * scale;
    let cores = f64::from(host.cores);
    let wanted_user = 0.97 * ready + 0.2 * io_cpu;
    let wanted_system = 0.03 * ready + 0.8 * io_cpu + reclaim;
    let wanted = wanted_user + wanted_system;
    let busy = wanted.min(cores);
    let fits = if wanted > 0.0 { busy / wanted } else { 0.0 };
    Steady {
        cores: host.cores,
        runnable,
        blocked,
        user: wanted_user * fits,
        system: wanted_system * fits,
        iowait: (cores - busy).min(blocked),
        io_cpu,
        read_kib,
        swap_kib,
        disk_demand,
        stall,
        memory,
    }
}

impl Steady {
    /// The `r` and `b` of `vmstat`.
    fn r(&self) -> u32 {
        u32::try_from(rounded(self.runnable)).unwrap_or(u32::MAX)
    }

    fn b(&self) -> u32 {
        u32::try_from(rounded(self.blocked)).unwrap_or(u32::MAX)
    }

    /// `us`, `sy`, `id` and `wa` in whole percent, adding up to 100.
    fn percents(&self) -> [u32; 4] {
        let percent =
            |time: f64| u32::try_from(rounded(100.0 * time / f64::from(self.cores))).unwrap_or(100);
        let us = percent(self.user).min(100);
        let sy = percent(self.system).min(100 - us);
        let wa = percent(self.iowait).min(100 - us - sy);
        [us, sy, 100 - us - sy - wa, wa]
    }

    /// `us` + `sy`, in percent.
    fn busy(&self) -> u32 {
        let [us, sy, ..] = self.percents();
        us + sy
    }

    /// Requests the disk completes in a second: reads, and pages each way.
    fn reads(&self) -> f64 {
        self.read_kib / REQUEST_KIB + self.swap_kib / PAGE_KIB
    }

    fn writes(&self) -> f64 {
        self.swap_kib / PAGE_KIB
    }

    fn cpu_saturated(&self) -> bool {
        self.r() > self.cores
    }

    /// More disk time is asked for than there is.
    fn disk_saturated(&self) -> bool {
        self.disk_demand >= 1.0
    }

    /// The programs want more than fits in RAM.
    fn memory_saturated(&self) -> bool {
        self.memory.swapped > 0 || self.memory.oom
    }

    /// The names of the saturated resources, for a goal.
    fn saturated(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.cpu_saturated() {
            out.push("cpu");
        }
        if self.memory_saturated() {
            out.push("memory");
        }
        if self.disk_saturated() {
            out.push("disk");
        }
        out
    }

    /// Whether `want` ("cpu", "disk", "memory" or "none") holds.
    fn is_saturated(&self, want: &str) -> bool {
        let now = self.saturated();
        if want == "none" {
            now.is_empty()
        } else {
            now.contains(&want)
        }
    }

    /// Work is stalled for something other than a core.
    fn waiting(&self) -> bool {
        self.disk_saturated() || self.stall > 0.0
    }
}

/// A sequence that looks like the small noise of a real machine, and is
/// the same every time.
#[derive(Clone, Copy, Debug)]
struct Noise(u32);

impl Noise {
    /// `value` moved by up to `percent` either way.
    fn near(&mut self, value: f64, percent: f64) -> u64 {
        if self.0 == 0 {
            return rounded(value);
        }
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let unit = f64::from(self.0 >> 8) / f64::from(1_u32 << 24) * 2.0 - 1.0;
        rounded(value * (1.0 + percent / 100.0 * unit))
    }

    /// No noise at all.
    fn none() -> Self {
        Self(0)
    }
}

/// One line of `vmstat 1`. Memory is in KiB, as `vmstat` prints it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Line {
    r: u32,
    b: u32,
    swpd: u64,
    free: u64,
    buff: u64,
    cache: u64,
    si: u64,
    so: u64,
    bi: u64,
    bo: u64,
    interrupts: u64,
    switches: u64,
    us: u32,
    sy: u32,
    id: u32,
    wa: u32,
    cores: u32,
}

/// The line `vmstat` prints for one second of `now`, with `files` KiB in
/// the page cache, `swpd` KiB in swap and `moved_out` KiB swapped out in
/// this second beyond the steady traffic. `read` is the file data read.
fn line(
    host: Host,
    now: &Steady,
    (files, swpd, moved_out, read): (u64, u64, u64, u64),
    noise: &mut Noise,
) -> Line {
    let si = noise.near(now.swap_kib, 3.0);
    let so = noise.near(now.swap_kib, 3.0) + moved_out;
    let requests = now.reads() + now.writes();
    let busy = now.user + now.system;
    let shared = if now.cpu_saturated() {
        250.0 * f64::from(host.cores)
    } else {
        0.0
    };
    let [us, sy, id, wa] = now.percents();
    let buff = u64::from(Host::BUFFERS) * 1024;
    Line {
        r: now.r(),
        b: now.b(),
        swpd,
        free: u64::from(host.ram - Host::KERNEL - now.memory.resident) * 1024 - files,
        buff,
        cache: files - buff,
        si,
        so,
        bi: read + si,
        bo: noise.near(96.0, 30.0) + so,
        interrupts: noise.near(120.0 + 250.0 * busy + requests, 3.0),
        switches: noise.near(180.0 + 2.0 * requests + shared + 30.0 * now.runnable, 3.0),
        us,
        sy,
        id,
        wa,
        cores: host.cores,
    }
}

/// The two halves a line of `vmstat` is drawn in: each column's name and
/// where it ends, and each group's name and middle.
const FIRST_HALF: [(&str, f64); 8] = [
    ("r", 24.0),
    ("b", 46.0),
    ("swpd", 104.0),
    ("free", 170.0),
    ("buff", 222.0),
    ("cache", 290.0),
    ("si", 340.0),
    ("so", 392.0),
];
const SECOND_HALF: [(&str, f64); 9] = [
    ("bi", 60.0),
    ("bo", 112.0),
    ("in", 164.0),
    ("cs", 216.0),
    ("us", 252.0),
    ("sy", 288.0),
    ("id", 324.0),
    ("wa", 360.0),
    ("st", 392.0),
];

/// Draws `lines` as `vmstat` prints them, the first eight columns from
/// `top` down and the other nine from `lower` down. A number that shows
/// saturation is coloured, and the newest line is bold.
fn draw_vmstat(svg: &mut Svg, lines: &[Line], top: f64, lower: f64) {
    for (name, x) in [("procs", 30.0), ("memory", 174.0), ("swap", 350.0)] {
        svg.text((x, top), "lf-mid lf-tiny lf-muted", name);
    }
    for (name, x) in [("io", 66.0), ("system", 174.0), ("cpu", 315.0)] {
        svg.text((x, lower), "lf-mid lf-tiny lf-muted", name);
    }
    for (name, x) in FIRST_HALF {
        svg.text((x, top + 13.0), "lf-end lf-mono lf-small lf-muted", name);
    }
    for (name, x) in SECOND_HALF {
        svg.text((x, lower + 13.0), "lf-end lf-mono lf-small lf-muted", name);
    }
    for (i, line) in lines.iter().enumerate() {
        let newest = i + 1 == lines.len();
        let row = 28.0 + 14.0 * i as f64;
        let cell = |svg: &mut Svg, (x, y): (f64, f64), value: u64, alarm: &str| {
            let mut class = "lf-end lf-mono lf-small".to_owned();
            if newest {
                class.push_str(" lf-bold");
            }
            if !alarm.is_empty() {
                class.push(' ');
                class.push_str(alarm);
            }
            svg.text((x, y), &class, &value.to_string());
        };
        let first = [
            (
                u64::from(line.r),
                if line.r > line.cores { "lf-bad" } else { "" },
            ),
            (u64::from(line.b), if line.b >= 2 { "lf-warn" } else { "" }),
            (line.swpd, ""),
            (line.free, ""),
            (line.buff, ""),
            (line.cache, ""),
            (line.si, if line.si > 0 { "lf-bad" } else { "" }),
            (line.so, if line.so > 0 { "lf-bad" } else { "" }),
        ];
        for ((_, x), (value, alarm)) in FIRST_HALF.into_iter().zip(first) {
            cell(svg, (x, top + row), value, alarm);
        }
        let second = [
            (line.bi, ""),
            (line.bo, ""),
            (line.interrupts, ""),
            (line.switches, ""),
            (u64::from(line.us), ""),
            (u64::from(line.sy), ""),
            (u64::from(line.id), ""),
            (
                u64::from(line.wa),
                if line.wa >= 20 { "lf-warn" } else { "" },
            ),
            (0, ""),
        ];
        for ((_, x), (value, alarm)) in SECOND_HALF.into_iter().zip(second) {
            cell(svg, (x, lower + row), value, alarm);
        }
    }
}

/// A machine under a workload you choose, printed by `vmstat 1` a line a
/// second.
#[derive(Clone, Debug)]
pub struct Vmstat {
    host: Host,
    load: Load,
    /// The page cache and the swap in use, in KiB: they change with time.
    files: u64,
    swpd: u64,
    /// The newest lines, oldest first.
    lines: Vec<Line>,
    noise: Noise,
    /// Lines still to print before it stops by itself.
    left: u32,
}

impl Vmstat {
    /// Lines shown.
    const ROWS: usize = 5;

    /// `cpu` and `io` are the CPU-bound and I/O-bound tasks, `mem` the
    /// memory the programs ask for in GiB, `cores` the machine's cores.
    pub fn new(spec: &FigureSpec) -> Self {
        let host = Host::new(whole(spec, "cores", 4, (1, 8)));
        let mut me = Self {
            host,
            load: Load {
                cpu: whole(spec, "cpu", 2, (0, 12)),
                io: whole(spec, "io", 0, (0, 8)),
                want: whole(spec, "mem", 6, (2, 26)) * 1024,
            },
            files: 3 * 1024 * 1024,
            swpd: 0,
            lines: Vec::new(),
            noise: Noise(2024),
            left: 0,
        };
        for _ in 0..Self::ROWS {
            me.tick();
        }
        me
    }

    fn now(&self) -> Steady {
        steady(self.host, self.load)
    }

    /// One second passes and `vmstat` prints a line.
    fn tick(&mut self) {
        let now = self.now();
        // Swap fills as fast as pages can be written, and empties at once
        // when the programs give their memory back.
        let target = u64::from(now.memory.swapped) * 1024;
        let moved_out = target.saturating_sub(self.swpd).min(rounded(SWAP_KIB));
        self.swpd = (self.swpd + moved_out).min(target);
        // What is read stays in the page cache while there is room.
        let read = self.noise.near(now.read_kib, 2.0);
        let room = u64::from(self.host.room(now.memory.resident)) * 1024;
        self.files = (self.files + read).clamp(u64::from(FILE_FLOOR) * 1024, room);
        let printed = line(
            self.host,
            &now,
            (self.files, self.swpd, moved_out, read),
            &mut self.noise,
        );
        self.lines.push(printed);
        if self.lines.len() > Self::ROWS {
            self.lines.remove(0);
        }
    }

    /// What is saturated, as a heading and a reason.
    fn verdict(&self) -> (String, String) {
        let now = self.now();
        let mut names = Vec::new();
        if now.cpu_saturated() {
            names.push("the CPU");
        }
        if now.memory_saturated() {
            names.push("memory");
        }
        if now.disk_saturated() {
            names.push("the disk");
        }
        let heading = if names.is_empty() {
            "Nothing is saturated.".to_owned()
        } else {
            format!("Saturated: {}.", listed(&names))
        };
        let cores = self.host.cores;
        let reason = if now.memory.oom {
            "more is wanted than RAM and swap hold: the OOM killer acts".to_owned()
        } else if now.memory_saturated() && self.load.cpu == 0 {
            "pages are in swap, and no task is touching them".to_owned()
        } else if now.memory_saturated() {
            "si and so above zero: threads wait for their own pages".to_owned()
        } else if now.disk_saturated() {
            format!(
                "b = {} blocked on a disk that never rests; wa is idle time",
                now.b()
            )
        } else if now.cpu_saturated() {
            format!(
                "r = {} for {cores} cores: {} wait their turn",
                now.r(),
                now.r() - cores
            )
        } else {
            format!(
                "{}% of the CPU busy, nothing queued, no swapping",
                now.busy()
            )
        };
        (heading, reason)
    }
}

impl Figure for Vmstat {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} cores · {} of RAM · {} of swap · one disk",
                self.host.cores,
                gib(self.host.ram),
                gib(self.host.swap)
            ),
        );
        svg.text((8.0, 30.0), "lf-mono lf-small", "$ vmstat 1");
        svg.text(
            (392.0, 30.0),
            "lf-end lf-tiny lf-muted",
            "one line, drawn in two halves",
        );
        draw_vmstat(&mut svg, &self.lines, 46.0, 152.0);
        svg.line((8.0, 142.0), (392.0, 142.0), "lf-rule");
        let (heading, reason) = self.verdict();
        let class = if self.now().saturated().is_empty() {
            "lf-mid lf-bold lf-good"
        } else {
            "lf-mid lf-bold lf-bad"
        };
        svg.text((200.0, 262.0), class, &heading);
        svg.text((200.0, 280.0), "lf-mid lf-small", &reason);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cpu",
                "CPU-bound tasks",
                (0.0, 12.0, 1.0),
                f64::from(self.load.cpu),
                self.load.cpu.to_string(),
            ),
            slider(
                "io",
                "I/O-bound tasks",
                (0.0, 8.0, 1.0),
                f64::from(self.load.io),
                self.load.io.to_string(),
            ),
            slider(
                "mem",
                "Memory the programs ask for",
                (2.0, 26.0, 1.0),
                f64::from(self.load.want / 1024),
                gib(self.load.want),
            ),
            button(
                "run",
                if self.left > 0 { "Pause" } else { "Run 10 s" },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let before = self.load;
        if let Some(value) = action.set("cpu") {
            self.load.cpu = stop(value, 0, 12);
        }
        if let Some(value) = action.set("io") {
            self.load.io = stop(value, 0, 8);
        }
        if let Some(value) = action.set("mem") {
            self.load.want = stop(value, 2, 26) * 1024;
        }
        if self.load != before {
            // A few seconds pass, to show what the change does.
            self.left = 6;
        }
        match action {
            Action::Press(id) if id == "run" => {
                self.left = if self.left > 0 { 0 } else { 10 };
            }
            Action::Tick if self.left > 0 => {
                self.tick();
                self.left -= 1;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let now = self.now();
        let [us, sy, id, wa] = now.percents();
        let names: Vec<&str> = now
            .saturated()
            .into_iter()
            .map(|name| match name {
                "cpu" => "the CPU",
                "disk" => "the disk",
                other => other,
            })
            .collect();
        let verdict = match names.len() {
            0 => "nothing is saturated".to_owned(),
            1 => format!("{} is saturated", names[0]),
            _ => format!("{} are saturated", listed(&names)),
        };
        format!(
            "With {} and {} asking for {} on {} cores and {} of RAM, vmstat settles at r = {}, b = {}, si and so at {}, us {us}, sy {sy}, id {id} and wa {wa}: {verdict}.",
            counted(self.load.cpu as usize, "CPU-bound task", "CPU-bound tasks"),
            counted(self.load.io as usize, "I/O-bound task", "I/O-bound tasks"),
            gib(self.load.want),
            self.host.cores,
            gib(self.host.ram),
            now.r(),
            now.b(),
            rounded(now.swap_kib),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let now = self.now();
        let [.., wa] = now.percents();
        let number = |want: &str| want.parse::<u32>().ok();
        all_wanted(goal, |key, want| match key {
            "r" => number(want) == Some(now.r()),
            "r_min" => number(want).is_some_and(|bound| now.r() >= bound),
            "b" => number(want) == Some(now.b()),
            "b_min" => number(want).is_some_and(|bound| now.b() >= bound),
            "cpu" => number(want) == Some(self.load.cpu),
            "io" => number(want) == Some(self.load.io),
            "mem" => number(want) == Some(self.load.want / 1024),
            "busy_max" => number(want).is_some_and(|bound| now.busy() <= bound),
            "wa_min" => number(want).is_some_and(|bound| wa >= bound),
            "waiting" => (want == "1") == now.waiting(),
            "sat" => now.is_saturated(want),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.left > 0).then_some(650)
    }
}

// Three sick machines.

/// What a process does all day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Cpu,
    Io,
    Quiet,
}

/// A process on one of the sick machines: `threads` of it do `work`, and
/// it asks for `want` MiB.
#[derive(Clone, Copy, Debug)]
struct Process {
    pid: u32,
    name: &'static str,
    work: Work,
    threads: u32,
    want: u32,
}

const fn process(pid: u32, name: &'static str, work: Work, threads: u32, want: u32) -> Process {
    Process {
        pid,
        name,
        work,
        threads,
        want,
    }
}

/// A machine with one fault: what its user says, how many minutes ago it
/// began, and what runs there.
#[derive(Clone, Copy, Debug)]
struct Case {
    key: &'static str,
    complaint: &'static str,
    minutes: f64,
    processes: [Process; 4],
}

const CASES: [Case; 3] = [
    Case {
        key: "a",
        complaint: "everything on it has been slow for half an hour",
        minutes: 30.0,
        processes: [
            process(812, "node_exporter", Work::Quiet, 1, 32),
            process(2114, "python", Work::Cpu, 1, 5120),
            process(4410, "sshd", Work::Quiet, 1, 16),
            process(9377, "zstd", Work::Cpu, 8, 1024),
        ],
    },
    Case {
        key: "b",
        complaint: "training has been crawling for ten minutes",
        minutes: 10.0,
        processes: [
            process(812, "node_exporter", Work::Quiet, 1, 32),
            process(2114, "python", Work::Io, 1, 5120),
            process(3050, "ffmpeg", Work::Cpu, 1, 768),
            process(7702, "rclone", Work::Io, 4, 512),
        ],
    },
    Case {
        key: "c",
        complaint: "the shell freezes for seconds at a time",
        minutes: 4.0,
        processes: [
            process(812, "node_exporter", Work::Quiet, 1, 32),
            process(2114, "python", Work::Cpu, 1, 3072),
            process(5561, "java", Work::Cpu, 1, 16384),
            process(9377, "zstd", Work::Cpu, 2, 512),
        ],
    },
];

/// The tools, as they are typed.
const TOOLS: [(&str, &str); 5] = [
    ("uptime", "$ uptime"),
    ("vmstat", "$ vmstat 1"),
    ("iostat", "$ iostat -xz 1"),
    ("free", "$ free -m"),
    ("pidstat", "$ pidstat -u -r -d 1"),
];

/// The load a machine carried before the fault, in tasks.
const QUIET_LOAD: f64 = 0.4;

/// The 1, 5 and 15 minute load averages, `minutes` after the number of
/// runnable and blocked tasks went from `before` to `after`: each average
/// closes the gap by a factor e every 1, 5 or 15 minutes.
fn load_averages(before: f64, after: f64, minutes: f64) -> [f64; 3] {
    [1.0, 5.0, 15.0].map(|window: f64| after + (before - after) * (-minutes / window).exp())
}

/// One process, as the per-process tools report it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Usage {
    /// Percent of one core.
    cpu: f64,
    /// Resident memory, in KiB.
    rss: u64,
    /// File data read, in KiB a second.
    read: f64,
    /// Major page faults a second.
    faults: f64,
}

/// Three machines, each with one fault, seen through the tools of the
/// first minute. A process can be marked and ended.
#[derive(Clone, Debug)]
pub struct Diagnose {
    case: usize,
    tool: usize,
    /// The process marked, and the one ended, by their place in the case.
    marked: Option<usize>,
    ended: Option<usize>,
}

impl Diagnose {
    /// Minutes between ending a process and looking again.
    const LATER: f64 = 5.0;

    /// `machine` is `a`, `b` or `c`; `tool` one of the tools' names.
    pub fn new(spec: &FigureSpec) -> Self {
        let named = |list: &[&str], want: &str| list.iter().position(|name| *name == want);
        Self {
            case: named(&CASES.map(|c| c.key), spec.text("machine", "a")).unwrap_or(0),
            tool: named(&TOOLS.map(|t| t.0), spec.text("tool", "uptime")).unwrap_or(0),
            marked: None,
            ended: None,
        }
    }

    fn host() -> Host {
        Host::new(4)
    }

    fn case(&self) -> &'static Case {
        &CASES[self.case]
    }

    /// The processes still running.
    fn running(&self) -> impl Iterator<Item = (usize, &'static Process)> {
        let ended = self.ended;
        self.case()
            .processes
            .iter()
            .enumerate()
            .filter(move |(i, _)| Some(*i) != ended)
    }

    fn load_of(processes: impl Iterator<Item = &'static Process>) -> Load {
        let mut load = Load::default();
        for p in processes {
            match p.work {
                Work::Cpu => load.cpu += p.threads,
                Work::Io => load.io += p.threads,
                Work::Quiet => {}
            }
            load.want += p.want;
        }
        load
    }

    fn load(&self) -> Load {
        Self::load_of(self.running().map(|(_, p)| p))
    }

    fn now(&self) -> Steady {
        steady(Self::host(), self.load())
    }

    /// The machine as it was before anything was ended.
    fn sick(&self) -> Steady {
        steady(Self::host(), Self::load_of(self.case().processes.iter()))
    }

    /// The load averages `uptime` prints.
    fn averages(&self) -> [f64; 3] {
        let sick = self.sick();
        let sick_load = sick.runnable + sick.blocked;
        if self.ended.is_some() {
            let now = self.now();
            load_averages(sick_load, now.runnable + now.blocked, Self::LATER)
        } else {
            load_averages(QUIET_LOAD, sick_load, self.case().minutes)
        }
    }

    /// The page cache on a machine that has been up for weeks: it fills
    /// the room. In MiB.
    fn files(&self) -> u32 {
        Self::host().room(self.now().memory.resident)
    }

    /// The line `vmstat` settles at.
    fn vmstat(&self) -> Line {
        let now = self.now();
        line(
            Self::host(),
            &now,
            (
                u64::from(self.files()) * 1024,
                u64::from(now.memory.swapped) * 1024,
                0,
                rounded(now.read_kib),
            ),
            &mut Noise::none(),
        )
    }

    /// The `Mem:` and `Swap:` rows of `free -m`.
    fn free_rows(&self) -> ([u32; 6], [u32; 3]) {
        let host = Self::host();
        let now = self.now();
        let files = self.files();
        let available = files - FILE_FLOOR;
        (
            [
                host.ram,
                host.ram - available,
                host.ram - Host::KERNEL - now.memory.resident - files,
                0,
                files,
                available,
            ],
            [
                host.swap,
                now.memory.swapped,
                host.swap - now.memory.swapped,
            ],
        )
    }

    /// The disk as `iostat -x` reports it: reads and KiB read a second,
    /// the milliseconds a request waits, KiB written a second, the
    /// requests outstanding, and the percentage of time the disk was
    /// busy. The wait follows from two of the others: outstanding ÷
    /// completed a second.
    fn disk(&self) -> [f64; 6] {
        let now = self.now();
        let outstanding = now.blocked;
        let completed = now.reads() + now.writes();
        let wait = if completed > 0.0 {
            1000.0 * outstanding / completed
        } else {
            0.0
        };
        [
            now.reads(),
            now.read_kib + now.swap_kib,
            wait,
            96.0 + now.swap_kib,
            outstanding,
            100.0 * now.disk_demand.min(1.0),
        ]
    }

    /// What the process at `at` uses, or nothing when it was ended.
    fn usage(&self, at: usize) -> Option<Usage> {
        if self.ended == Some(at) {
            return None;
        }
        let p = &self.case().processes[at];
        let now = self.now();
        let load = self.load();
        let part = |of: u32| {
            if of == 0 {
                0.0
            } else {
                f64::from(p.threads) / f64::from(of)
            }
        };
        let memory = f64::from(p.want) / f64::from(load.want.max(1));
        // A computing thread gets a whole core while there are enough,
        // and its fair share when there are not.
        let each = (1.0 - now.stall) * (f64::from(now.cores) / now.runnable.max(1.0)).min(1.0);
        let (cpu, read) = match p.work {
            Work::Cpu => (100.0 * each * f64::from(p.threads), 0.0),
            Work::Io => (
                100.0 * now.io_cpu * part(load.io),
                now.read_kib * part(load.io),
            ),
            Work::Quiet => (0.3, 0.0),
        };
        Some(Usage {
            cpu,
            rss: rounded(f64::from(now.memory.resident) * 1024.0 * memory),
            read,
            faults: if p.work == Work::Cpu {
                now.swap_kib / PAGE_KIB * memory
            } else {
                0.0
            },
        })
    }

    fn draw_uptime(&self, svg: &mut Svg) {
        let [one, five, fifteen] = self.averages();
        let (clock, up) = if self.ended.is_some() {
            ("10:47:07", "4:16")
        } else {
            ("10:42:07", "4:11")
        };
        svg.text(
            (12.0, 82.0),
            "lf-mono lf-small",
            &format!("{clock} up 23 days,  {up},  2 users,"),
        );
        svg.text(
            (12.0, 104.0),
            "lf-mono lf-bold",
            &format!("load average: {one:.2}, {five:.2}, {fifteen:.2}"),
        );
        svg.text(
            (12.0, 124.0),
            "lf-small lf-muted",
            "over the last 1, 5 and 15 minutes",
        );
        svg.text((12.0, 150.0), "lf-mono lf-small lf-muted", "$ nproc");
        svg.text(
            (12.0, 168.0),
            "lf-mono lf-small",
            &Self::host().cores.to_string(),
        );
    }

    fn draw_iostat(&self, svg: &mut Svg) {
        let now = self.now();
        let [us, sy, id, wa] = now.percents();
        svg.text((12.0, 80.0), "lf-mono lf-tiny lf-muted", "avg-cpu:");
        let cpu = [
            (150.0, "%user", us),
            (220.0, "%system", sy),
            (300.0, "%iowait", wa),
            (370.0, "%idle", id),
        ];
        for (x, name, value) in cpu {
            svg.text((x, 80.0), "lf-end lf-mono lf-tiny lf-muted", name);
            svg.text((x, 94.0), "lf-end lf-mono lf-tiny", &format!("{value}.00"));
        }
        svg.text((12.0, 120.0), "lf-mono lf-tiny lf-muted", "Device");
        svg.text((12.0, 134.0), "lf-mono lf-tiny", "nvme0n1");
        let columns = [
            (112.0, "r/s"),
            (180.0, "rkB/s"),
            (234.0, "r_await"),
            (296.0, "wkB/s"),
            (346.0, "aqu-sz"),
            (392.0, "%util"),
        ];
        for ((x, name), value) in columns.into_iter().zip(self.disk()) {
            svg.text((x, 120.0), "lf-end lf-mono lf-tiny lf-muted", name);
            svg.text((x, 134.0), "lf-end lf-mono lf-tiny", &format!("{value:.2}"));
        }
        svg.text(
            (12.0, 160.0),
            "lf-small lf-muted",
            "r_await is in milliseconds; aqu-sz is the queue's length.",
        );
        svg.text(
            (12.0, 176.0),
            "lf-small lf-muted",
            "The other columns are left out.",
        );
    }

    fn draw_processes(&self, svg: &mut Svg) {
        svg.text(
            (392.0, 58.0),
            "lf-end lf-tiny lf-muted",
            "its tables, side by side",
        );
        svg.text((44.0, 78.0), "lf-end lf-mono lf-tiny lf-muted", "PID");
        svg.text((54.0, 78.0), "lf-mono lf-tiny lf-muted", "Command");
        let columns = [
            (190.0, "%CPU"),
            (256.0, "RSS"),
            (326.0, "kB_rd/s"),
            (388.0, "majflt/s"),
        ];
        for (x, name) in columns {
            svg.text((x, 78.0), "lf-end lf-mono lf-tiny lf-muted", name);
        }
        for (at, p) in self.case().processes.iter().enumerate() {
            let y = 100.0 + 24.0 * at as f64;
            let usage = self.usage(at);
            let marked = self.marked == Some(at);
            let said = match (usage.is_some(), marked) {
                (false, _) => "ended",
                (true, true) => "marked",
                (true, false) => "not marked",
            };
            let label = format!("{}, PID {}: {said}", p.name, p.pid);
            svg.hit(&format!("proc:{at}"), &label, |s| {
                s.rect(
                    (8.0, y - 15.0, 384.0, 21.0),
                    4.0,
                    if marked { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                let class = if usage.is_some() {
                    "lf-mono lf-tiny"
                } else {
                    "lf-mono lf-tiny lf-muted"
                };
                s.text((44.0, y), &format!("lf-end {class}"), &p.pid.to_string());
                s.text((54.0, y), class, p.name);
                let Some(usage) = usage else {
                    s.text((388.0, y), "lf-end lf-small lf-muted", "ended");
                    return;
                };
                let values = [
                    format!("{:.2}", usage.cpu),
                    usage.rss.to_string(),
                    format!("{:.2}", usage.read),
                    format!("{:.2}", usage.faults),
                ];
                for ((x, _), value) in columns.into_iter().zip(values) {
                    s.text((x, y), &format!("lf-end {class}"), &value);
                }
            });
        }
    }

    /// What the tool in view shows, in words.
    fn told(&self) -> String {
        let now = self.now();
        match TOOLS[self.tool].0 {
            "uptime" => {
                let [one, five, fifteen] = self.averages();
                format!(
                    "load averages of {one:.2}, {five:.2} and {fifteen:.2} over 1, 5 and 15 minutes, on {} cores",
                    now.cores
                )
            }
            "vmstat" => {
                let line = self.vmstat();
                format!(
                    "r = {}, b = {}, si = {}, so = {}, bi = {}, us {}, sy {}, id {} and wa {}",
                    line.r, line.b, line.si, line.so, line.bi, line.us, line.sy, line.id, line.wa
                )
            }
            "iostat" => {
                let [_, read, wait, _, outstanding, util] = self.disk();
                format!(
                    "the disk reads {} kB a second and is busy {}% of the time, with {} requests in its queue and {} ms for one",
                    rounded(read),
                    tidy(util, 0),
                    tidy(outstanding, 2),
                    tidy(wait, 2)
                )
            }
            "free" => {
                let (mem, swap) = self.free_rows();
                format!(
                    "{} MiB free, {} MiB of buff/cache, {} MiB available and {} MiB of swap in use",
                    mem[2], mem[4], mem[5], swap[1]
                )
            }
            _ => {
                let rows: Vec<String> = self
                    .running()
                    .filter_map(|(at, p)| self.usage(at).map(|usage| (p, usage)))
                    .map(|(p, usage)| {
                        let mut row = format!(
                            "{} at {}% CPU with {} MiB",
                            p.name,
                            tidy(usage.cpu, 1),
                            usage.rss / 1024
                        );
                        if usage.read > 0.0 {
                            row.push_str(&format!(" reading {} kB a second", rounded(usage.read)));
                        }
                        if usage.faults > 0.0 {
                            row.push_str(&format!(
                                " and {} major faults a second",
                                rounded(usage.faults)
                            ));
                        }
                        row
                    })
                    .collect();
                rows.join("; ")
            }
        }
    }
}

impl Figure for Diagnose {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let case = self.case();
        let host = Self::host();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "Machine {}: {} cores, {} of RAM, {} of swap",
                case.key.to_uppercase(),
                host.cores,
                gib(host.ram),
                gib(host.swap)
            ),
        );
        svg.text(
            (8.0, 30.0),
            "lf-small lf-muted",
            &format!("Its user: “{}”.", case.complaint),
        );
        svg.rect((4.0, 40.0, 392.0, 152.0), 6.0, "lf-soft");
        let (name, typed) = TOOLS[self.tool];
        svg.text((12.0, 58.0), "lf-mono lf-small lf-muted", typed);
        match name {
            "uptime" => self.draw_uptime(&mut svg),
            "vmstat" => {
                draw_vmstat(&mut svg, &[self.vmstat()], 76.0, 128.0);
                svg.text(
                    (12.0, 182.0),
                    "lf-small lf-muted",
                    "One line, drawn in two halves.",
                );
            }
            "iostat" => self.draw_iostat(&mut svg),
            "free" => {
                let (mem, swap) = self.free_rows();
                draw_free(
                    &mut svg,
                    82.0,
                    mem.map(|v| v.to_string()),
                    swap.map(|v| v.to_string()),
                );
                svg.text((12.0, 136.0), "lf-small lf-muted", "In MiB.");
            }
            _ => self.draw_processes(&mut svg),
        }
        let processes = &case.processes;
        let status = match (self.ended, self.marked) {
            (Some(at), _) => format!(
                "{} was ended. This is five minutes later.",
                processes[at].name
            ),
            (None, Some(at)) => {
                format!("Marked: {}, PID {}.", processes[at].name, processes[at].pid)
            }
            (None, None) => "No process is marked.".to_owned(),
        };
        svg.text((200.0, 212.0), "lf-mid", &status);
        if self.ended.is_some() {
            let (class, text) = if self.now().saturated().is_empty() {
                ("lf-mid lf-bold lf-good", "Nothing is saturated now.")
            } else {
                (
                    "lf-mid lf-bold lf-bad",
                    "Still saturated: that was not the cause.",
                )
            };
            svg.text((200.0, 232.0), class, text);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let restart = self.marked.is_some() && self.marked == self.ended;
        vec![
            pick(
                "machine",
                "Machine",
                &["Machine A", "Machine B", "Machine C"],
                self.case,
            ),
            pick("tool", "Tool", &TOOLS.map(|t| t.0), self.tool),
            button(
                "end",
                if restart {
                    "Start it again"
                } else {
                    "End the marked process"
                },
                self.marked.is_some(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(case) = action.picked("machine") {
            self.case = case.min(CASES.len() - 1);
            self.marked = None;
            self.ended = None;
        }
        if let Some(tool) = action.picked("tool") {
            self.tool = tool.min(TOOLS.len() - 1);
        }
        if let Some(at) = action.hit("proc:").and_then(|at| at.parse::<usize>().ok())
            && at < self.case().processes.len()
        {
            self.marked = Some(at);
        }
        if action.pressed() == Some("end") && self.marked.is_some() {
            self.ended = if self.ended == self.marked {
                None
            } else {
                self.marked
            };
        }
    }

    fn readout(&self) -> String {
        let case = self.case();
        let after = match self.ended {
            None => String::new(),
            Some(at) => format!(
                ", five minutes after {} was ended, and {}",
                case.processes[at].name,
                if self.now().saturated().is_empty() {
                    "nothing is saturated"
                } else {
                    "it is still saturated"
                }
            ),
        };
        format!(
            "Machine {} through {}: {}{after}.",
            case.key.to_uppercase(),
            TOOLS[self.tool].0,
            self.told()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let case = self.case();
        let name = |at: Option<usize>| at.map_or("none", |at| case.processes[at].name);
        all_wanted(goal, |key, want| match key {
            "machine" => want == case.key,
            "tool" => want == TOOLS[self.tool].0,
            "sat" => self.now().is_saturated(want),
            "ended" => want == name(self.ended),
            "marked" => want == name(self.marked),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("linux.inspect.{key}");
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

    /// Every text step of the lesson, joined.
    fn prose(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Text { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The numbers on the line of `text` that starts with `name`.
    fn numbers(text: &str, name: &str) -> Vec<Vec<u64>> {
        text.lines()
            .filter(|line| line.starts_with(name))
            .map(|line| {
                line.split_whitespace()
                    .filter_map(|word| word.parse().ok())
                    .collect()
            })
            .collect()
    }

    /// Lets a figure run until it stops by itself.
    fn run_out(figure: &mut dyn Figure) -> u32 {
        let mut ticks = 0;
        while figure.ticking().is_some() {
            figure.act(&Action::Tick);
            ticks += 1;
            assert!(ticks <= 100, "it never stops");
        }
        ticks
    }

    #[test]
    fn a_percentage_is_ticks_over_an_interval() {
        assert_eq!(cpu_percent(2400, 200, 10), 260.0);
        assert_eq!(cpu_percent(750, 0, 5), 150.0);
        assert_eq!(cpu_percent(100, 0, 1), 100.0);
        assert_eq!(share(1000, 4000), 25.0);
        assert_eq!(share(1, 0), 0.0);
    }

    #[test]
    fn the_tick_figure_does_the_sums() {
        let mut ticks = Ticks::new(&fig("procfs-cpu"));
        assert_eq!(ticks.total(), 2000);
        assert_eq!(ticks.process(), 70.0);
        assert_eq!(ticks.split(), [15.0, 2.5, 82.5, 0.0]);
        let drawn = ticks.draw();
        for part in [
            "/proc/4242/stat",
            ">81250<",
            ">81550<",
            ">6450<",
            ">300<",
            ">9204400<",
            "of 2\u{202f}000 ticks = 4 cores × 5 s × 100 ticks a second",
            "the process: 70% of one core",
            "%Cpu(s): 15.0 us,  2.5 sy, 82.5 id,  0.0 wa",
        ] {
            assert!(drawn.contains(part), "{part} is missing from {drawn}");
        }
        assert!(ticks.readout().contains("70% of one core"));

        // 150% of a core is 750 ticks in 5 s, however they are split.
        ticks.act(&set("user", 700.0));
        ticks.act(&set("sys", 50.0));
        assert!(ticks.reached("proc=150") && !ticks.reached("wa=40"));
        assert!(ticks.reached("us=35&sy=2.5"));
        ticks.act(&set("wait", 800.0));
        assert!(ticks.reached("proc=150&wa=40"), "{}", ticks.readout());
        assert!(ticks.draw().contains("40.0 wa"));
        // The same ticks over a longer interval are a smaller share.
        ticks.act(&set("secs", 10.0));
        assert_eq!(ticks.process(), 75.0);
        assert!(ticks.reached("wa=20&secs=10"));

        // No more ticks are handed out than the interval holds.
        ticks.act(&set("secs", 1.0));
        assert_eq!(ticks.total(), 400);
        assert_eq!(ticks.user + ticks.system + ticks.wait, 400);
        assert_eq!(ticks.idle(), 0);
        ticks.act(&set("wait", 3000.0));
        assert!(ticks.user + ticks.system + ticks.wait <= 400);
        let all: f64 = ticks.split().iter().sum();
        assert!((all - 100.0).abs() < 1e-9);
        // A process cannot use more than every core.
        let mut greedy = Ticks::new(&fig("procfs-cpu").set("user", 2000).set("sys", 1000));
        assert_eq!(greedy.process(), 400.0);
        greedy.act(&set("wait", 3000.0));
        assert_eq!(greedy.wait, 0);
    }

    #[test]
    fn memory_settles_by_the_model() {
        let (ram, kernel, swap) = (Meminfo::RAM, Meminfo::KERNEL, Meminfo::SWAP);
        // A fresh boot: nearly everything is free.
        let boot = settle(ram, kernel, swap, 2 * 1024, 1024);
        assert_eq!((boot.resident, boot.files, boot.free), (2048, 1024, 28_672));
        assert_eq!(boot.available, 28_928);
        // After reading far more than fits: the cache takes the room, and
        // what a new program can get has not changed.
        let read = settle(ram, kernel, swap, 2 * 1024, 1024 + 60 * 1024);
        assert_eq!((read.files, read.free), (29_440, KEPT_FREE));
        assert_eq!(read.available, boot.available);
        // A leak squeezes the cache out, one for one.
        let leak = settle(ram, kernel, swap, 26 * 1024, 1024 + 60 * 1024);
        assert_eq!((leak.files, leak.free, leak.available), (4864, 256, 4352));
        assert_eq!(read.available - leak.available, 24 * 1024);
        // Past what fits, the rest is in swap; past swap, the OOM killer.
        let swapping = settle(ram, kernel, swap, 34 * 1024, 1024);
        assert_eq!(swapping.resident, 30_976);
        assert_eq!((swapping.swapped, swapping.available), (3840, 0));
        assert!(!swapping.oom);
        assert!(settle(ram, kernel, swap, 40 * 1024, 1024).oom);
        assert!(settle(ram, kernel, 0, 31 * 1024, 1024).oom);
        // Whatever is asked, the parts add up to the RAM.
        for want in (1..=44).map(|g| g * 1024) {
            for files in (0..=64).step_by(2).map(|g| 1024 + g * 1024) {
                let now = settle(ram, kernel, swap, want, files);
                assert_eq!(kernel + now.resident + now.files + now.free, ram);
                assert!(now.free >= KEPT_FREE && now.files >= FILE_FLOOR);
                assert!(now.available <= now.free + now.files);
            }
        }
        assert_eq!(human(32_768), "32Gi");
        assert_eq!(human(3840), "3.8Gi");
        assert_eq!(human(29_440), "28Gi");
        assert_eq!(human(8192), "8.0Gi");
        assert_eq!(human(256), "256Mi");
        assert_eq!(human(0), "0B");
        assert_eq!(gib(28_928), "28.25 GiB");
    }

    #[test]
    fn the_memory_figure_shows_the_fields_of_the_text() {
        let lesson = inspect();
        let text = prose(&lesson);
        // The machine of the text: 2 GiB of programs, a large dataset read.
        let read = Meminfo::new(&fig("procfs-meminfo").set("read", 60));
        assert_eq!(read.standing(), Standing::CacheFull);
        for (name, value) in read.lines() {
            let line = numbers(&text, name);
            assert_eq!(line.first(), Some(&vec![value]), "{name}");
        }
        let (mem, swap) = read.free_rows();
        assert_eq!(mem, ["32Gi", "3.8Gi", "256Mi", "64Mi", "28Gi", "28Gi"]);
        assert_eq!(swap, ["8.0Gi", "0B", "8.0Gi"]);
        let row = |name: &str, values: &[String]| {
            let mut row = format!("{name:<8}");
            for value in values {
                row.push_str(&format!("{value:>12}"));
            }
            row
        };
        assert!(text.contains(&row("Mem:", &mem)), "{}", row("Mem:", &mem));
        assert!(text.contains(&row("Swap:", &swap)));
        let drawn = read.draw();
        for part in [
            "29622272 kB",
            "30015488 kB",
            "MemAvailable: 28.25 GiB",
            "page cache: 28.75 GiB",
            "free: 0.25 GiB",
            ">3.8Gi<",
            "$ free -h",
            "swap: 0 of 8 GiB used",
            "Healthy: little is free because the cache is full.",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }

        let mut memory = Meminfo::new(&fig("procfs-meminfo"));
        assert_eq!(memory.standing(), Standing::Roomy);
        assert!(memory.reached("state=roomy&free_min=28&swap=1"));
        assert!(!memory.reached("free_max=1&avail_min=20"));
        memory.act(&set("read", 40.0));
        assert!(memory.reached("free_max=1&avail_min=20&state=cachefull"));
        memory.act(&set("anon", 28.0));
        assert!(memory.reached("state=tight&avail_max=3"));
        memory.act(&set("anon", 34.0));
        assert!(memory.reached("state=swapping&swapped_min=3.75&avail_max=0"));
        assert!(memory.draw().contains("swap: 3.75 of 8 GiB used"));
        assert!(memory.draw().contains("MemAvailable: 0"));
        assert!(memory.readout().contains("3.75 GiB in swap"));
        memory.act(&press("swap"));
        assert!(memory.reached("state=oom&swap=0"));
        assert!(memory.draw().contains("no swap"));
        memory.act(&press("swap"));
        memory.act(&set("anon", 44.0));
        assert!(memory.reached("state=oom"));
    }

    #[test]
    fn the_model_machine_saturates_by_its_load() {
        let host = Host::new(4);
        let under = |cpu, io, gib: u32| {
            steady(
                host,
                Load {
                    cpu,
                    io,
                    want: gib * 1024,
                },
            )
        };
        // Two busy threads on four cores: half busy, nothing queued.
        let calm = under(2, 0, 6);
        assert_eq!((calm.r(), calm.b()), (2, 0));
        assert_eq!(calm.percents(), [49, 2, 49, 0]);
        assert!(calm.saturated().is_empty() && !calm.waiting());
        // Eight for four cores: every core busy, four in the queue.
        let queued = under(8, 0, 6);
        assert_eq!((queued.r(), queued.b()), (8, 0));
        assert_eq!(queued.percents(), [97, 3, 0, 0]);
        assert_eq!(queued.saturated(), ["cpu"]);
        // One reader keeps the disk busy 90% of the time, and no queue.
        let one = under(0, 1, 6);
        assert!(!one.disk_saturated());
        assert_eq!(rounded(one.read_kib), 144_000);
        assert_eq!((one.r(), one.b()), (0, 1));
        // More readers share the same disk: b grows, bi does not.
        let readers = under(0, 6, 6);
        assert_eq!(readers.saturated(), ["disk"]);
        assert_eq!(rounded(readers.read_kib), 160_000);
        assert_eq!(rounded(under(0, 2, 6).read_kib), 160_000);
        assert_eq!((readers.r(), readers.b()), (0, 6));
        let [us, sy, id, wa] = readers.percents();
        assert_eq!((us, sy), (1, 2));
        assert!(wa >= 70 && us + sy + id + wa == 100);
        assert!(readers.waiting() && readers.busy() <= 20);
        // iowait is idle time: give the cores work and it is gone,
        // although as many threads are blocked.
        let hidden = under(4, 6, 6);
        assert_eq!(hidden.percents()[3], 0);
        assert_eq!(hidden.b(), 6);
        // More memory than fits: swapping, and the computing collapses.
        let fit = host.ram - Host::KERNEL - KEPT_FREE - FILE_FLOOR;
        assert_eq!(fit, 15_104);
        assert!(!under(2, 0, 14).memory_saturated());
        let thrash = under(2, 0, 20);
        assert_eq!(thrash.saturated(), ["memory"]);
        assert_eq!(thrash.memory.swapped, 20 * 1024 - fit);
        assert!(thrash.swap_kib > 0.0 && thrash.waiting());
        assert!(thrash.percents()[0] < calm.percents()[0] / 2);
        assert!(thrash.b() >= 1);
        assert!(under(2, 0, 26).memory.oom);
        // Nothing touches swapped pages when nothing computes.
        let asleep = under(0, 0, 20);
        assert!(asleep.memory_saturated() && asleep.swap_kib == 0.0);
        // Every split adds up, whatever the load.
        for cpu in 0..=12 {
            for io in 0..=8 {
                for gib in 2..=26 {
                    let now = under(cpu, io, gib);
                    let split = now.percents();
                    assert_eq!(split.iter().sum::<u32>(), 100, "{cpu} {io} {gib}");
                    assert!(now.user + now.system <= 4.0 + 1e-9);
                    assert!(now.iowait >= 0.0 && now.blocked >= 0.0);
                    assert!(now.read_kib <= DISK_KIB + 1e-6);
                }
            }
        }
    }

    #[test]
    fn vmstat_prints_a_line_a_second_and_stops() {
        let mut vmstat = Vmstat::new(&fig("procfs-vmstat"));
        assert_eq!(vmstat.lines.len(), Vmstat::ROWS);
        assert!(vmstat.ticking().is_none());
        let newest = *vmstat.lines.last().expect("a line");
        assert_eq!((newest.r, newest.b, newest.si, newest.so), (2, 0, 0, 0));
        // Memory adds up on every line, in KiB.
        let adds_up = |vmstat: &Vmstat| {
            let line = vmstat.lines.last().expect("a line");
            let resident = u64::from(vmstat.now().memory.resident) * 1024;
            let kernel = u64::from(Host::KERNEL) * 1024;
            assert_eq!(
                kernel + resident + line.buff + line.cache + line.free,
                16 * 1024 * 1024
            );
        };
        adds_up(&vmstat);
        let drawn = vmstat.draw();
        for part in [
            "$ vmstat 1",
            ">swpd<",
            ">cache<",
            ">wa<",
            "4 cores · 16 GiB of RAM · 8 GiB of swap · one disk",
            "Nothing is saturated.",
            "51% of the CPU busy, nothing queued, no swapping",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }

        // A change shows itself for a few seconds, then it stops.
        vmstat.act(&set("cpu", 8.0));
        assert!(vmstat.reached("r=8&sat=cpu") && !vmstat.reached("waiting=1"));
        assert_eq!(run_out(&mut vmstat), 6);
        assert_eq!(
            vmstat.lines.last().map(|l| (l.r, l.us, l.id)),
            Some((8, 97, 0))
        );
        assert!(vmstat.draw().contains("Saturated: the CPU."));
        assert!(
            vmstat
                .draw()
                .contains("r = 8 for 4 cores: 4 wait their turn")
        );

        // Readers: what is read lands in the cache, out of free memory.
        vmstat.act(&set("cpu", 0.0));
        vmstat.act(&set("io", 1.0));
        vmstat.act(&Action::Tick);
        let before = *vmstat.lines.last().expect("a line");
        vmstat.act(&Action::Tick);
        let after = *vmstat.lines.last().expect("a line");
        assert!(after.bi > 140_000 && after.bi < 148_000);
        assert_eq!(after.cache - before.cache, after.bi);
        assert_eq!(before.free - after.free, after.bi);
        assert!(!vmstat.reached("waiting=1&busy_max=20"));
        vmstat.act(&set("io", 2.0));
        assert!(vmstat.reached("waiting=1&busy_max=20&sat=disk"));
        run_out(&mut vmstat);
        adds_up(&vmstat);
        assert!(vmstat.draw().contains("Saturated: the disk."));
        assert!(vmstat.readout().contains("the disk is saturated."));
        // The cache stops growing when free memory is down to what the
        // kernel keeps.
        for _ in 0..80 {
            vmstat.tick();
        }
        let full = *vmstat.lines.last().expect("a line");
        assert_eq!(full.free, u64::from(KEPT_FREE) * 1024);
        adds_up(&vmstat);

        // Too much memory: the cache goes first, then swap fills.
        vmstat.act(&set("io", 0.0));
        vmstat.act(&set("cpu", 2.0));
        vmstat.act(&set("mem", 20.0));
        assert!(vmstat.reached("sat=memory&waiting=1&busy_max=20"));
        vmstat.act(&Action::Tick);
        let first = *vmstat.lines.last().expect("a line");
        assert_eq!(first.cache + first.buff, u64::from(FILE_FLOOR) * 1024);
        assert!(first.si > 0 && first.so > first.si);
        assert_eq!(first.swpd, 40_000);
        vmstat.act(&Action::Tick);
        assert_eq!(vmstat.lines.last().map(|l| l.swpd), Some(80_000));
        adds_up(&vmstat);
        assert!(vmstat.draw().contains("Saturated: memory."));
        // Memory given back leaves swap at once.
        vmstat.act(&set("mem", 6.0));
        vmstat.act(&Action::Tick);
        assert_eq!(
            vmstat.lines.last().map(|l| (l.swpd, l.si, l.so)),
            Some((0, 0, 0))
        );
        assert!(vmstat.reached("sat=none"));
        vmstat.act(&set("mem", 26.0));
        assert!(vmstat.draw().contains("the OOM killer acts"));

        // The button runs ten seconds, or pauses.
        let mut vmstat = Vmstat::new(&fig("procfs-vmstat"));
        vmstat.act(&press("run"));
        assert_eq!(vmstat.ticking(), Some(650));
        vmstat.act(&Action::Tick);
        vmstat.act(&press("run"));
        assert!(vmstat.ticking().is_none());
        vmstat.act(&press("run"));
        assert_eq!(run_out(&mut vmstat), 10);
        assert_eq!(vmstat.lines.len(), Vmstat::ROWS);
        // The same machine every time.
        let again = Vmstat::new(&fig("procfs-vmstat"));
        assert_eq!(again.lines, Vmstat::new(&fig("procfs-vmstat")).lines);
    }

    #[test]
    fn a_load_average_closes_the_gap() {
        let [one, five, fifteen] = load_averages(0.0, 6.0, 5.0);
        assert!(one > 5.9 && one < 6.0);
        assert!((five - 6.0 * (1.0 - (-1.0_f64).exp())).abs() < 1e-12);
        assert!(fifteen < five && five < one);
        // Falling, the short average leads the long one down.
        let [one, five, fifteen] = load_averages(6.0, 1.0, 5.0);
        assert!(one < five && five < fifteen && fifteen < 6.0 && one > 1.0);
    }

    #[test]
    fn each_sick_machine_is_cured_by_one_process() {
        let cures = [
            ("a", "cpu", "zstd"),
            ("b", "disk", "rclone"),
            ("c", "memory", "java"),
        ];
        for (key, resource, culprit) in cures {
            let mut machine = Diagnose::new(&fig("procfs-diagnose").set("machine", key));
            assert_eq!(machine.sick().saturated(), [resource], "{key}");
            assert!(machine.reached(&format!("machine={key}&sat={resource}")));
            assert!(!machine.reached("sat=none"));
            machine.act(&choose("tool", 4));
            for at in 0..machine.case().processes.len() {
                let name = machine.case().processes[at].name;
                // Nothing can be ended before it is marked.
                machine.act(&hit(&format!("proc:{at}")));
                assert!(machine.reached(&format!("marked={name}&ended=none")));
                assert!(machine.draw().contains(&format!("Marked: {name}, PID")));
                machine.act(&press("end"));
                assert!(machine.reached(&format!("ended={name}")));
                assert_eq!(
                    machine.reached("sat=none"),
                    name == culprit,
                    "{key}: ending {name}"
                );
                let drawn = machine.draw();
                assert!(drawn.contains(&format!("{name} was ended.")));
                assert!(drawn.contains(if name == culprit {
                    "Nothing is saturated now."
                } else {
                    "Still saturated: that was not the cause."
                }));
                assert!(machine.usage(at).is_none());
                // Started again, it is as sick as before.
                machine.act(&press("end"));
                assert!(machine.reached("ended=none") && !machine.reached("sat=none"));
            }
            // Another machine starts untouched.
            machine.act(&hit("proc:0"));
            machine.act(&press("end"));
            machine.act(&choose("machine", 0));
            assert!(machine.reached("machine=a&marked=none&ended=none"));
        }
    }

    #[test]
    fn the_tools_agree_about_machine_b() {
        let mut b = Diagnose::new(&fig("procfs-diagnose").set("machine", "b"));
        // uptime: a load near 6 on 4 cores, and climbing.
        let [one, five, fifteen] = b.averages();
        assert!((one - 6.0).abs() < 0.01 && five > 5.0 && fifteen < 3.5);
        assert!(b.draw().contains("load average: 6.00, 5.24, 3.12"));
        assert!(
            b.draw()
                .contains("training has been crawling for ten minutes")
        );
        // vmstat: blocked, not runnable.
        b.act(&choose("tool", 1));
        let line = b.vmstat();
        assert_eq!((line.r, line.b, line.si, line.so), (1, 5, 0, 0));
        assert_eq!((line.us, line.sy, line.id, line.wa), (25, 3, 0, 72));
        assert_eq!(line.bi, 160_000);
        assert!(b.draw().contains(">swpd<") && b.readout().contains("r = 1, b = 5"));
        // iostat: the disk never rests, and about five requests queue.
        b.act(&choose("tool", 2));
        let [reads, read, wait, _, outstanding, util] = b.disk();
        assert_eq!((reads, read, util), (1250.0, 160_000.0, 100.0));
        assert!((outstanding - 4.89).abs() < 0.01);
        assert!((wait - 1000.0 * outstanding / (reads + 0.0)).abs() < 1e-9);
        let drawn = b.draw();
        for part in [
            "$ iostat -xz 1",
            "nvme0n1",
            "r_await",
            "aqu-sz",
            ">100.00<",
            ">4.89<",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        // free: little free, much available, no swap in use.
        b.act(&choose("tool", 3));
        let (mem, swap) = b.free_rows();
        assert_eq!(mem[0], 16_384);
        assert_eq!(mem[1] + mem[5], mem[0]);
        assert_eq!(mem[2], KEPT_FREE);
        assert!(mem[5] > 8000 && swap == [8192, 0, 8192]);
        assert!(b.draw().contains("buff/cache"));
        // Per process: the busiest on the CPU is not the one on the disk.
        b.act(&choose("tool", 4));
        let usage: Vec<Usage> = (0..4).filter_map(|at| b.usage(at)).collect();
        let [_, python, ffmpeg, rclone] = usage[..] else {
            panic!("four processes");
        };
        assert!(ffmpeg.cpu > 99.0 && rclone.cpu < 10.0 && python.cpu < 3.0);
        assert_eq!(rclone.read, 4.0 * python.read);
        assert_eq!(rclone.read + python.read, 160_000.0);
        assert_eq!(ffmpeg.read, 0.0);
        let drawn = b.draw();
        for part in [
            "$ pidstat -u -r -d 1",
            "kB_rd/s",
            "majflt/s",
            ">128000.00<",
            "data-hit=\"proc:3\"",
        ] {
            assert!(drawn.contains(part), "{part} is missing");
        }
        // With rclone gone, one reader has the disk to itself.
        b.act(&hit("proc:3"));
        b.act(&press("end"));
        let line = b.vmstat();
        assert_eq!((line.r, line.b), (1, 1));
        assert!(b.disk()[5] < 100.0);
        let [one, five, fifteen] = b.averages();
        assert!(one < five && five < fifteen);
        assert!(
            b.readout()
                .ends_with("after rclone was ended, and nothing is saturated.")
        );
    }

    #[test]
    fn the_other_machines_show_their_fault_in_its_own_column() {
        // A: nine threads for four cores, shared fairly.
        let mut a = Diagnose::new(&fig("procfs-diagnose").set("tool", "pidstat"));
        let line = a.vmstat();
        assert_eq!((line.r, line.b, line.us, line.wa), (9, 0, 97, 0));
        let python = a.usage(1).expect("it runs");
        let zstd = a.usage(3).expect("it runs");
        assert!((python.cpu - 400.0 / 9.0).abs() < 1e-9);
        assert!((zstd.cpu - 8.0 * 400.0 / 9.0).abs() < 1e-9);
        assert!(a.draw().contains(">355.56<"));
        a.act(&hit("proc:3"));
        a.act(&press("end"));
        assert!((a.usage(1).expect("it runs").cpu - 100.0).abs() < 1e-9);
        assert!(a.usage(3).is_none());
        // C: more asked for than fits, so pages go to swap and back.
        let c = Diagnose::new(
            &fig("procfs-diagnose")
                .set("machine", "c")
                .set("tool", "free"),
        );
        let line = c.vmstat();
        assert!(line.si > 30_000 && line.so > 30_000 && line.b >= 3 && line.wa > 50);
        assert_eq!(line.swpd, u64::from(20_000 - 15_104_u32) * 1024);
        let (mem, swap) = c.free_rows();
        assert_eq!((mem[2], mem[5]), (KEPT_FREE, 0));
        assert_eq!(swap[1], 20_000 - 15_104);
        let java = c.usage(2).expect("it runs");
        let others = [c.usage(1).expect("it runs"), c.usage(3).expect("it runs")];
        assert!(
            others
                .iter()
                .all(|o| o.rss < java.rss && o.faults < java.faults)
        );
        // An unknown machine or tool is the first of each.
        let odd = Diagnose::new(
            &fig("procfs-diagnose")
                .set("machine", "z")
                .set("tool", "htop"),
        );
        assert!(odd.reached("machine=a&tool=uptime"));
    }

    #[test]
    fn every_goal_of_the_lesson_can_be_reached() {
        let lesson = inspect();
        let goals: Vec<&str> = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .filter_map(|q| q.id.rsplit('.').next())
            .collect();
        assert_eq!(goals, ["mix", "cachefull", "idleslow", "culprit"]);

        let (mut mix, want) = goal(&lesson, "mix");
        assert!(!mix.reached(&want));
        mix.act(&set("user", 750.0));
        mix.act(&set("sys", 0.0));
        assert!(!mix.reached(&want));
        mix.act(&set("wait", 800.0));
        assert!(mix.reached(&want), "{}", mix.readout());

        let (mut cachefull, want) = goal(&lesson, "cachefull");
        assert!(!cachefull.reached(&want));
        cachefull.act(&set("read", 64.0));
        assert!(cachefull.reached(&want), "{}", cachefull.readout());
        // Growing the programs is not the way.
        cachefull.act(&set("anon", 20.0));
        assert!(!cachefull.reached(&want));

        // More CPU work is not the way; readers alone are, and so is
        // too much memory.
        let (mut idleslow, want) = goal(&lesson, "idleslow");
        assert!(!idleslow.reached(&want));
        idleslow.act(&set("cpu", 8.0));
        assert!(!idleslow.reached(&want));
        idleslow.act(&set("io", 2.0));
        assert!(!idleslow.reached(&want));
        idleslow.act(&set("cpu", 0.0));
        assert!(idleslow.reached(&want), "{}", idleslow.readout());
        idleslow.act(&set("io", 0.0));
        idleslow.act(&set("cpu", 2.0));
        assert!(!idleslow.reached(&want));
        idleslow.act(&set("mem", 20.0));
        assert!(idleslow.reached(&want), "{}", idleslow.readout());

        let (mut culprit, want) = goal(&lesson, "culprit");
        assert!(!culprit.reached(&want));
        culprit.act(&choose("tool", 4));
        culprit.act(&hit("proc:2"));
        culprit.act(&press("end"));
        assert!(!culprit.reached(&want), "ffmpeg is innocent");
        culprit.act(&hit("proc:3"));
        culprit.act(&press("end"));
        assert!(culprit.reached(&want), "{}", culprit.readout());
        // The same on another machine is not this goal.
        culprit.act(&choose("machine", 0));
        culprit.act(&hit("proc:3"));
        culprit.act(&press("end"));
        assert!(culprit.reached("sat=none") && !culprit.reached(&want));
    }

    #[test]
    fn the_lesson_keeps_the_rules_and_its_numbers() {
        let lesson = inspect();
        assert_eq!(lesson.id, "linux.inspect");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let calculations = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(calculations >= 3);
        assert!(matches!(lesson.steps.first(), Some(Step::Text { .. })));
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
            let mut read = texts.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>();
            if let Some(spec) = spec {
                assert!(spec.id.starts_with("procfs-"), "{}", spec.id);
                let drawn = figure(spec).expect("the figure exists");
                let (width, height) = drawn.size();
                assert!(width <= 400 && height <= 340, "{}", spec.id);
                assert!(drawn.readout().ends_with('.'), "{}", spec.id);
                assert!(drawn.controls().len() <= 4, "{}", spec.id);
                read.push(drawn.draw());
                read.push(drawn.readout());
                figures.insert(spec.id.clone());
            }
            for text in read {
                assert!(!text.contains('—'), "an em dash in: {text}");
                assert!(
                    !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                    "a combining mark in: {text}"
                );
                assert!(!text.contains("NaN") && !text.contains("inf<"), "{text}");
            }
        }
        assert_eq!(figures.len(), 4);
        assert!(figure(&fig("procfs-nothing")).is_none());

        // The numbers asked for, worked out here.
        let limit = 1024.0;
        assert_eq!(asked(&lesson, "fds"), 16.0 * 80.0);
        assert!(asked(&lesson, "fds") > limit);
        assert_eq!(
            asked(&lesson, "cpupct"),
            cpu_percent(53_600 - 51_200, 3250 - 3050, 10)
        );
        assert!(
            question(&lesson, "cpupct")
                .prompt
                .contains("51 200 and then 53 600")
        );
        assert!(
            question(&lesson, "cpupct")
                .prompt
                .contains("3 050 and then 3 250")
        );
        // The two lines of /proc/stat in the question.
        let readings = numbers(&question(&lesson, "iowait").prompt, "cpu ");
        assert_eq!(readings.len(), 2);
        let moved: Vec<u32> = readings[0]
            .iter()
            .zip(&readings[1])
            .map(|(a, b)| u32::try_from(b - a).expect("a small difference"))
            .collect();
        assert_eq!(moved[..5], [400, 0, 200, 2400, 1000]);
        let total: u32 = moved.iter().sum();
        assert_eq!(total, 8 * 5 * CLK_TCK);
        assert_eq!(asked(&lesson, "iowait"), share(moved[4], total));
        // The kernel's estimate, from kB to GiB.
        let available = numbers(&question(&lesson, "avail").prompt, "MemAvailable:")[0][0];
        assert_eq!(asked(&lesson, "avail"), available as f64 / 1_048_576.0);
        let sum: u64 = ["MemFree:", "Buffers:", "Cached:"]
            .iter()
            .map(|name| numbers(&question(&lesson, "avail").prompt, name)[0][0])
            .sum();
        assert_eq!((sum as f64 / 1_048_576.0).round(), 59.0);
        // Bytes between two readings, against a link of 10⁹ bits a second.
        let received = 9_537_665_000_u64 - 8_412_665_000;
        assert_eq!(received, 1_125_000_000);
        let bits_a_second = received as f64 * 8.0 / 10.0;
        assert_eq!(asked(&lesson, "link"), 100.0 * bits_a_second / 1e9);
        assert!(
            question(&lesson, "link")
                .prompt
                .contains("8 412 665 000 and 9 537 665 000")
        );

        // And the ones the text states. The first machine line of the
        // text, and top's line, each add up.
        let text = prose(&lesson);
        assert!(text.contains("37.5 us,  2.5 sy,  0.0 ni, 20.0 id, 40.0 wa"));
        assert_eq!(37.5 + 2.5 + 20.0 + 40.0, 100.0);
        // The line of vmstat: memory adds up to 16 GiB with 6 GiB of
        // programs, and bi is 155 MiB a second.
        let sample = numbers(&text, " 0  6 ");
        let [free, buff, cache, bi] = [sample[0][3], sample[0][4], sample[0][5], sample[0][8]];
        assert_eq!(
            (free + buff + cache) / 1024 + u64::from(Host::KERNEL) + 6 * 1024,
            16 * 1024
        );
        assert_eq!(bi / 1024, 155);
        assert_eq!(sample[0][12..17].iter().sum::<u64>(), 100);
        // The throttled service: 16 threads use 200 ms in 12.5 ms, and
        // 65% of its periods ran out.
        assert_eq!(16.0 * 12.5, 200.0);
        let periods = numbers(&text, "nr_periods")[0][0] as f64;
        let throttled = numbers(&text, "nr_throttled")[0][0] as f64;
        assert_eq!((100.0 * throttled / periods).round(), 65.0);
        let each = numbers(&text, "throttled_usec")[0][0] as f64 / throttled / 1000.0;
        assert!(each <= 87.5, "{each} ms a period");
        // The pressure lines: a quarter of the last ten seconds.
        assert!(text.contains("full avg10=24.85"));
        // The process three descriptors from its limit.
        assert_eq!(1024 - 1021, 3);
    }
}
