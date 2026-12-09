//! The lab: race, steal, exchange, measure.
//!
//! Its material is under `learn/labs/parallel`: a small crate with no
//! dependencies (a counter that races, the heat equation's plate swept on
//! threads, ranks as threads over TCP on 127.0.0.1, a scaling run), a
//! Python script for the scaling table, two OpenMP programs in C, and two
//! MPI programs in C for part two. Part one was run on a 2-core ARM server
//! with Rust 1.99.1 and GCC 15.2, and every output it quotes came from
//! there. Part two needs Rayon and Open MPI, neither of which that server
//! has: it was written from the documentation of Rayon 1.12.0, the MPI 4.1
//! standard and Open MPI 5.0.8, and then run on the learner's laptop
//! `laptopone` (Ryzen 7 5700U, 8 cores, 16 threads, Ubuntu 26.04.1 with its
//! Open MPI 5.0.10 package, Rust 1.99.1), the ring across two laptops with
//! `laptoptwo` (i5-8265U, 4 cores) over an Ethernet cable; every output it
//! quotes came from there. The tests below compute every number the
//! questions rely on and check the ones the text quotes.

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

/// `cargo test --release` in the lab's folder (the lines that matter).
const TEST_RUN: &str = "running 2 tests
test tests::a_link_carries_the_bits ... ok
test tests::threads_give_the_serial_bits ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
...";

/// `race` three ways on 2 threads.
const RACE_LOADSTORE: &str =
    "run  1: loadstore on 2 threads: 1507111 of 2000000, lost 492889 (4.2 ms)
run  2: loadstore on 2 threads: 1079879 of 2000000, lost 920121 (4.6 ms)
run  3: loadstore on 2 threads: 1000000 of 2000000, lost 1000000 (3.8 ms)
run  4: loadstore on 2 threads: 1000000 of 2000000, lost 1000000 (3.8 ms)
run  5: loadstore on 2 threads: 1299349 of 2000000, lost 700651 (4.8 ms)
run  6: loadstore on 2 threads: 1398846 of 2000000, lost 601154 (3.8 ms)
run  7: loadstore on 2 threads: 1518791 of 2000000, lost 481209 (3.8 ms)
run  8: loadstore on 2 threads: 1000000 of 2000000, lost 1000000 (4.0 ms)
run  9: loadstore on 2 threads: 1000000 of 2000000, lost 1000000 (3.8 ms)
run 10: loadstore on 2 threads: 1246180 of 2000000, lost 753820 (4.3 ms)
10 of 10 runs lost updates";
const RACE_FETCHADD: &str = "run  1: fetchadd on 2 threads: 2000000 of 2000000, lost 0 (11.4 ms)
run  2: fetchadd on 2 threads: 2000000 of 2000000, lost 0 (11.0 ms)
...
run 10: fetchadd on 2 threads: 2000000 of 2000000, lost 0 (10.3 ms)
0 of 10 runs lost updates";
const RACE_PRIVATE: &str = "run  1: private on 2 threads: 2000000 of 2000000, lost 0 (4.2 ms)
run  2: private on 2 threads: 2000000 of 2000000, lost 0 (3.0 ms)
...
run 10: private on 2 threads: 2000000 of 2000000, lost 0 (4.2 ms)
0 of 10 runs lost updates";

/// `counter.c` at `-O0`, then at `-O2`, with two threads.
const COUNTER_RUN: &str = "plain     count = 2000000 of 2000000
plain     count = 1411851 of 2000000
plain     count = 1000000 of 2000000
atomic    count = 2000000 of 2000000
reduction count = 2000000 of 2000000
plain     count = 2000000 of 2000000
plain     count = 2000000 of 2000000";
/// The ThreadSanitizer report of `counter plain`, paths and build ids cut.
const TSAN_PLAIN: &str = "==================
WARNING: ThreadSanitizer: data race (pid=4242)
  Read of size 4 at 0xffffffffeeec by thread T1:
    #0 main._omp_fn.0 counter.c:21 (counter_tsan+0xd14)
    #1 <null> <null> (libgomp.so.1+0x20708)

  Previous write of size 4 at 0xffffffffeeec by main thread:
    #0 main._omp_fn.0 counter.c:20 (counter_tsan+0xd3c)
    #1 GOMP_parallel <null> (libgomp.so.1+0x17b0c)
    #2 <null> <null> (libc.so.6+0x22f18)

  Location is stack of main thread.

  Thread T1 (tid=4244, running) created by main thread at:
    #0 pthread_create tsan_interceptors_posix.cpp:1078 (libtsan.so.2+0x5e83c)
    #1 <null> <null> (libgomp.so.1+0x20ba8)
    #2 <null> <null> (libc.so.6+0x22f18)

SUMMARY: ThreadSanitizer: data race counter.c:21 in main._omp_fn.0
==================
ThreadSanitizer: reported 1 warnings
plain     count = 2000000 of 2000000";
/// The ThreadSanitizer report of `counter atomic`, the same cut.
const TSAN_ATOMIC: &str = "==================
WARNING: ThreadSanitizer: data race (pid=4260)
  Read of size 4 at 0xffffffffeeec by main thread:
    #0 main counter.c:36 (counter_tsan+0xedc)

  Previous atomic write of size 4 at 0xffffffffeeec by thread T1:
    #0 main._omp_fn.1 counter.c:25 (counter_tsan+0xd94)
    #1 <null> <null> (libgomp.so.1+0x20708)

  Location is stack of main thread.

  Thread T1 (tid=4267, running) created by main thread at:
    #0 pthread_create tsan_interceptors_posix.cpp:1078 (libtsan.so.2+0x5e83c)
    #1 <null> <null> (libgomp.so.1+0x20ba8)
    #2 <null> <null> (libc.so.6+0x22f18)

SUMMARY: ThreadSanitizer: data race counter.c:36 in main
==================
ThreadSanitizer: reported 1 warnings
atomic    count = 2000000 of 2000000";

/// `stencil` on three plates.
const STENCIL_RUN: &str = "plate 320 x 320 (1600 KiB in two grids), 400 sweeps
serial          34.93 ms  checksum 363616.9663402972
2 threads      121.97 ms  checksum 363616.9663402972
every cell equal to the bit
plate 2048 x 2048 (65536 KiB in two grids), 10 sweeps
serial          47.98 ms  checksum 480849.5279312134
2 threads       33.42 ms  checksum 480849.5279312134
every cell equal to the bit
plate 12 x 12 (2 KiB in two grids), 50 sweeps
serial           0.01 ms  checksum 3455.3493100183487
7 threads        7.78 ms  checksum 3455.3493100183487
every cell equal to the bit";

/// `omp_schedule` with chunk 1 and 2 on two threads, chunk 1 on four.
const SCHED_RUN: &str = "2 threads, 12 iterations, iteration i takes i + 1 ms
static       0 0 0 0 0 0 1 1 1 1 1 1   done at  21.8  57.8 ms
static, 1    0 1 0 1 0 1 0 1 0 1 0 1   done at  38.2  42.5 ms
dynamic, 1   0 1 0 1 0 1 0 1 0 1 0 1   done at  36.6  42.4 ms
2 threads, 12 iterations, iteration i takes i + 1 ms
static       0 0 0 0 0 0 1 1 1 1 1 1   done at  21.7  57.9 ms
static, 2    0 0 1 1 0 0 1 1 0 0 1 1   done at  33.4  45.4 ms
dynamic, 2   1 1 0 0 1 1 0 0 1 1 0 0   done at  45.7  33.6 ms
4 threads, 12 iterations, iteration i takes i + 1 ms
static       0 0 0 1 1 1 2 2 2 3 3 3   done at   6.4  15.3  24.3  33.3 ms
static, 1    0 1 2 3 0 1 2 3 0 1 2 3   done at  15.2  18.2  21.2  24.2 ms
dynamic, 1   0 1 2 3 0 1 2 3 0 1 2 3   done at  15.2  18.2  21.3  24.2 ms";

/// `ring` and `exchange`.
const RING_RUN: &str = "lap 1: token back at rank 0 from rank 3, value 4
lap 2: token back at rank 0 from rank 3, value 8
lap 3: token back at rank 0 from rank 3, value 12
12 hops in 547 us: about 45.6 us a hop
lap 1: token back at rank 0 from rank 7, value 8
lap 2: token back at rank 0 from rank 7, value 16
lap 3: token back at rank 0 from rank 7, value 24
16000 hops in 267274 us: about 16.7 us a hop";
const PROC_NET: &str = "4096	16384	4194304
4096	131072	33554432";
const EXCHANGE_RUN: &str = "65536 bytes each way, both write first: both peers finished in 10 ms
262144 bytes each way, both write first: both peers finished in 11 ms
1048576 bytes each way, both write first: both peers finished in 10 ms
2097152 bytes each way, both write first: both peers finished in 22 ms
4194304 bytes each way, both write first: no byte moved for 1 s; hung. Peer A had handed 2720256 bytes to the kernel and read 0; peer B had handed 2720256 and read 0
8388608 bytes each way, both write first: no byte moved for 1 s; hung. Peer A had handed 2681856 bytes to the kernel and read 0; peer B had handed 2621440 and read 0";
const ORDERED_RUN: &str =
    "67108864 bytes each way, A writes first, B reads first: both peers finished in 183 ms";

/// `halo` on 1, 3 and 4 ranks, the last with the update first.
const HALO_RUN: &str = "serial: 100 steps of a 20 x 12 plate, checksum 4259.772747199014, centre cell (10, 6) = 11.118851293085484
1 ranks over TCP (rows 18), exchange then update: checksum 4259.772747199014
240 of 240 cells equal to the bit
serial: 100 steps of a 20 x 12 plate, checksum 4259.772747199014, centre cell (10, 6) = 11.118851293085484
3 ranks over TCP (rows 6 6 6), exchange then update: checksum 4259.772747199014
240 of 240 cells equal to the bit
serial: 100 steps of a 20 x 12 plate, checksum 4259.772747199014, centre cell (10, 6) = 11.118851293085484
4 ranks over TCP (rows 5 5 4 4), update then exchange: checksum 4214.659941104526
180 cells differ, the most at (10, 5): 10.5874 against 11.1189";

/// `scaling` and `speedup.py`.
const SCALING_RUN: &str = "available_parallelism: 2; thread counts [0, 1, 2] (0 = serial)
plate 48 x 48 (36 KiB in two grids), 1000 sweeps:
  serial     min     1.92 ms  median     1.93 ms  max     1.95 ms
  1 thread   min    42.75 ms  median    44.24 ms  max    50.34 ms
  2 threads  min    76.25 ms  median   134.52 ms  max   173.68 ms
plate 320 x 320 (1600 KiB in two grids), 400 sweeps:
  serial     min    31.97 ms  median    34.07 ms  max    38.30 ms
  1 thread   min    99.45 ms  median   111.03 ms  max   358.44 ms
  2 threads  min   126.71 ms  median   140.79 ms  max   200.34 ms
plate 2048 x 2048 (65536 KiB in two grids), 10 sweeps:
  serial     min    46.63 ms  median    47.67 ms  max    48.24 ms
  1 thread   min    42.07 ms  median    43.78 ms  max    48.85 ms
  2 threads  min    23.87 ms  median    24.82 ms  max    25.31 ms
wrote scaling.csv";
const SPEEDUP_RUN: &str = "plate 48 x 48, 1000 sweeps; serial min 1.92 ms
   p    min ms  median ms  speed-up  efficiency  Karp-Flatt e
   1     42.75      44.24     0.045       0.045
   2     76.25     134.52     0.025       0.013       78.428
plate 320 x 320, 400 sweeps; serial min 31.97 ms
   p    min ms  median ms  speed-up  efficiency  Karp-Flatt e
   1     99.45     111.03     0.321       0.321
   2    126.71     140.79     0.252       0.126        6.928
plate 2048 x 2048, 10 sweeps; serial min 46.63 ms
   p    min ms  median ms  speed-up  efficiency  Karp-Flatt e
   1     42.07      43.78     1.108       1.108
   2     23.87      24.82     1.954       0.977        0.024";

// Part two, on `laptopone`: Ryzen 7 5700U, 8 cores, 16 threads, Ubuntu
// 26.04.1, Open MPI 5.0.10, Rust 1.99.1, Rayon 1.12.0, on mains.

/// The Rayon sweep the learner writes as `src/main.rs`.
const RAYON_MAIN: &str = r#"use rayon::prelude::*;
use std::time::Instant;

fn plate(n: usize) -> Vec<f64> {
    let mut g = vec![0.0; n * n];
    g[..n].fill(100.0);
    g
}

fn sweep(old: &[f64], new: &mut [f64], n: usize) {
    new[n..n * (n - 1)]
        .par_chunks_mut(n)
        .enumerate()
        .for_each(|(k, row)| {
            let i = k + 1;
            for j in 1..n - 1 {
                row[j] = 0.25
                    * (old[(i - 1) * n + j] + old[(i + 1) * n + j] + old[i * n + j - 1]
                        + old[i * n + j + 1]);
            }
        });
}

fn main() {
    let args: Vec<usize> = std::env::args().skip(1).map(|a| a.parse().unwrap()).collect();
    let (n, sweeps) = (args[0], args[1]);
    let threads = rayon::current_num_threads();
    for run in 0..=5 {
        let (mut a, mut b) = (plate(n), plate(n));
        let start = Instant::now();
        for _ in 0..sweeps {
            sweep(&a, &mut b, n);
            std::mem::swap(&mut a, &mut b);
        }
        let s = start.elapsed().as_secs_f64();
        let sum: f64 = a.iter().sum();
        if run > 0 {
            println!("{n},{sweeps},{threads},{run},{s:.6},{sum}"); // run 0 is the warm-up
        }
    }
}"#;

/// `speedup.py rayon.csv`: laptopone's serial rows and Rayon's runs.
const RAYON_2048: &str = "plate 2048 x 2048, 10 sweeps; serial min 86.14 ms
   p    min ms  median ms  speed-up  efficiency  Karp-Flatt e
   1    124.13     124.78     0.694       0.694
   2     79.80      80.76     1.079       0.540        0.853
   4     60.95      61.11     1.413       0.353        0.610
   8     56.61      57.21     1.522       0.190        0.608";
const RAYON_48: &str = "plate 48 x 48, 1000 sweeps; serial min 1.13 ms
   p    min ms  median ms  speed-up  efficiency  Karp-Flatt e
   1     12.50      12.53     0.090       0.090
   2     12.98      13.10     0.087       0.043       22.036
   4     14.56      14.59     0.077       0.019       16.889
   8     16.43      16.51     0.069       0.009       16.522";
/// The rows of `scaling` on laptopone that the Rayon rows are set against:
/// (plate, threads, min ms).
const LAPTOP_SCALING: [(u32, u32, f64); 4] = [
    (2048, 8, 57.26),
    (48, 0, 1.13),
    (48, 1, 41.58),
    (48, 8, 171.64),
];

/// `ompi_info --version`.
const OMPI_VERSION: &str = "Open MPI v5.0.10

https://www.open-mpi.org/community/help/";
/// What `mpirun` prints when PRRTE's help files are missing (here with
/// `--version`; the same frame comes with every message it has to give).
const HELP_MISSING: &str =
    "--------------------------------------------------------------------------
Sorry!  You were supposed to get help about:
    version
But I couldn't open the help file:
    /usr/lib/x86_64-linux-gnu/pmix2/share/pmix/help-schizo-ompi.txt: No such file or directory
    /usr/lib/x86_64-linux-gnu/prrte3/share/prte/help-schizo-ompi.txt: No such file or directory.
Sorry!
--------------------------------------------------------------------------
Open MPI v5.0.10";
/// `mpirun -n 4 ./ring_mpi 1000`.
const MPI_RING: &str = "lap 1: token back at rank 0 from rank 3, value 4
lap 2: token back at rank 0 from rank 3, value 8
lap 3: token back at rank 0 from rank 3, value 12
4000 hops in 817 us: about 0.2 us a hop";
/// The Rust ring on the same laptop, `ring 4 1000`, its last line.
const RUST_RING_LAPTOP: &str = "4000 hops in 81415 us: about 20.4 us a hop";
/// The lines of `lscpu` that count.
const LSCPU: &str =
    "Model name:                              AMD Ryzen 7 5700U with Radeon Graphics
Thread(s) per core:                      2
Core(s) per socket:                      8
Socket(s):                               1";
/// `mpirun -n 16 ./ring_mpi 1000`.
const MPI_TOO_MANY: &str =
    "--------------------------------------------------------------------------
Sorry!  You were supposed to get help about:
    prte-rmaps-base:alloc-error
But I couldn't open the help file:
    /usr/lib/x86_64-linux-gnu/pmix2/share/pmix/help-prte-rmaps-base.txt: No such file or directory
    /usr/lib/x86_64-linux-gnu/prrte3/share/prte/help-prte-rmaps-base.txt: No such file or directory.
Sorry!
--------------------------------------------------------------------------";
/// The first lines of that message, from the copy Ubuntu puts under
/// `/usr/share/doc/libprrte-dev`.
const ALLOC_ERROR_DOC: &str = "There are not enough slots available in the system to satisfy the %d
slots that were requested by the application:

  %s

Either request fewer procs for your application, or make more slots
available for use.";
/// `mpirun --oversubscribe -n 16 ./ring_mpi 1000`, three runs.
const MPI_OVER: &str = "lap 1: token back at rank 0 from rank 15, value 16
lap 2: token back at rank 0 from rank 15, value 32
lap 3: token back at rank 0 from rank 15, value 48
16000 hops in 16947 us: about 1.1 us a hop
...
16000 hops in 22458 us: about 1.4 us a hop
...
16000 hops in 14585 us: about 0.9 us a hop";
/// `mpirun --use-hwthread-cpus -n 16 ./ring_mpi 1000`, its last line in
/// three runs.
const MPI_HWT: &str = "16000 hops in 7245 us: about 0.5 us a hop
16000 hops in 4284 us: about 0.3 us a hop
16000 hops in 4164 us: about 0.3 us a hop";
/// `--report-bindings`, the first lines, oversubscribed and on threads.
const BINDINGS: &str = "[laptopone:4242] Rank 0 is not bound (or bound to all available processors)
[laptopone:4242] Rank 1 is not bound (or bound to all available processors)
...
[laptopone:4250] Rank 0 bound to package[0][hwt:L0]
[laptopone:4250] Rank 1 bound to package[0][hwt:L1]
...";

/// `unsafe_exchange` at 1024 bytes, then the doubling.
const UX_SMALL: &str = "1024 bytes each way, both MPI_Send first: done in 0.024 ms";
const UX_LOOP: &str = "2048 bytes each way, both MPI_Send first: done in 0.026 ms
unsafe_exchange: still in the exchange after 10 s: hung
unsafe_exchange: still in the exchange after 10 s: hung
--------------------------------------------------------------------------
Sorry!  You were supposed to get help about:
    prun:non-zero-exit
But I couldn't open the help file:
    /usr/lib/x86_64-linux-gnu/pmix2/share/pmix/help-prun.txt: No such file or directory
    /usr/lib/x86_64-linux-gnu/prrte3/share/prte/help-prun.txt: No such file or directory.
Sorry!
--------------------------------------------------------------------------
unsafe_exchange: still in the exchange after 10 s: hung
unsafe_exchange: still in the exchange after 10 s: hung
...";
/// The two `ompi_info` greps.
const OMPI_SM: &str = r#"MCA btl sm: parameter "btl_sm_rndv_eager_limit" (current value: "32768", data source: default, level: 4 tuner/basic, type: size_t, synonyms: btl_vader_rndv_eager_limit)
            Size (in bytes, including header) of "phase 1" fragment sent for all large messages (must be >= 0 and <= eager_limit)
MCA btl sm: parameter "btl_sm_eager_limit" (current value: "4096", data source: default, level: 4 tuner/basic, type: size_t, synonyms: btl_vader_eager_limit)"#;
const OMPI_TCP: &str = r#"MCA btl tcp: parameter "btl_tcp_rndv_eager_limit" (current value: "65536", data source: default, level: 4 tuner/basic, type: size_t)
            Size (in bytes, including header) of "phase 1" fragment sent for all large messages (must be >= 0 and <= eager_limit)
MCA btl tcp: parameter "btl_tcp_eager_limit" (current value: "65536", data source: default, level: 4 tuner/basic, type: size_t)
            Messages smaller than this size (in bytes) will not use the RDMA pipeline protocol.  Instead, they will be split into fragments of max_send_size and sent using send/receive semantics (must be >=0, and is automatically adjusted up to at least (eager_limit+btl_rdma_pipeline_send_length); only relevant when the PUT flag is set)"#;
/// The sizes about the shared-memory limit: the last that completed, the
/// first that hung, and the limit `ompi_info` printed.
const SM_EDGE: (u32, u32, u32) = (4016, 4017, 4096);
/// The doubling over `tcp,self` on one laptop.
const UX_TCP: &str = "16384 bytes each way, both MPI_Send first: done in 0.228 ms
32768 bytes each way, both MPI_Send first: done in 0.274 ms
unsafe_exchange: still in the exchange after 10 s: hung
unsafe_exchange: still in the exchange after 10 s: hung
...";
/// `MPI_Sendrecv` of 1 MiB.
const UX_SENDRECV: &str = "1048576 bytes each way, MPI_Sendrecv: done in 0.637 ms";

/// The ring across the two laptops, over the cable, process ids replaced.
const TWO_MAP: &str = "========================   JOB MAP   ========================
Data for JOB prterun-laptopone-4242@1 offset 0 Total slots allocated 4
    Mapping policy: BYSLOT:NOOVERSUBSCRIBE  Ranking policy: SLOT Binding policy: NUMA:IF-SUPPORTED
    Cpu set: N/A  PPR: N/A  Cpus-per-rank: N/A  Cpu Type: CORE

Data for node: laptopone	Num slots: 2	Max slots: 0	Num procs: 2
        Process jobid: prterun-laptopone-4242@1 App: 0 Process rank: 0 Bound: package[0][core:L0-7]
        Process jobid: prterun-laptopone-4242@1 App: 0 Process rank: 1 Bound: package[0][core:L0-7]

Data for node: laptoptwo	Num slots: 2	Max slots: 0	Num procs: 2
        Process jobid: prterun-laptopone-4242@1 App: 0 Process rank: 2 Bound: package[0][core:L0-3]
        Process jobid: prterun-laptopone-4242@1 App: 0 Process rank: 3 Bound: package[0][core:L0-3]

=============================================================
lap 1: token back at rank 0 from rank 3, value 4
lap 2: token back at rank 0 from rank 3, value 8
lap 3: token back at rank 0 from rank 3, value 12
4000 hops in 165454 us: about 41.4 us a hop";
/// Four more runs of it, the last line of each.
const TWO_MORE: &str = "4000 hops in 103828 us: about 26.0 us a hop
4000 hops in 101562 us: about 25.4 us a hop
4000 hops in 141150 us: about 35.3 us a hop
4000 hops in 175489 us: about 43.9 us a hop";
/// The same ring with no `btl_tcp_if_include`: Wi-Fi and the tailnet too.
const TWO_ANY_NET: &str = "4000 hops in 2045949 us: about 511.5 us a hop";
/// `ping -c 5 10.42.0.1`, its last line.
const PING: &str = "rtt min/avg/max/mdev = 0.581/0.788/1.268/0.245 ms";

/// The schedule question: iterations, their cost i + 1 ms, two threads.
const ITERS: u32 = 12;
/// The Karp-Flatt question: the serial time and the time on 4 threads, ms.
const Q_KF: (f64, f64, f64) = (80.0, 25.0, 4.0);

/// When each thread finishes under `schedule(static, chunk)` with
/// `threads` threads, iteration i costing i + 1 ms.
fn cyclic_done(threads: u32, chunk: u32) -> Vec<u32> {
    let mut done = vec![0; threads as usize];
    for i in 0..ITERS {
        done[((i / chunk) % threads) as usize] += i + 1;
    }
    done
}

/// The Karp-Flatt serial fraction of a run of `t` on `p` against `t1`.
fn karp_flatt(t1: f64, t: f64, p: f64) -> f64 {
    let s = t1 / t;
    (1.0 / s - 1.0 / p) / (1.0 - 1.0 / p)
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    let static1 = cyclic_done(2, 1);
    let blocks = [(1..=6).sum::<u32>(), (7..=12).sum::<u32>()];
    let (t1, tp, p) = Q_KF;
    let kf = karp_flatt(t1, tp, p) * 100.0;
    Lesson::new("parallel", "lab", "Race, steal, exchange, measure", 90)
        .lab()
        .summary("Make a counter lose updates and repair it, read a ThreadSanitizer report, sweep the plate on threads and check it to the bit, watch OpenMP's schedules divide a loop, pass a token round a ring of ranks over TCP, make an exchange hang and repair it, cut the plate among ranks, measure a scaling table, and then do the same with Rayon and real MPI on your own machines.")
        .text(
            "This lab is the course at a terminal, in two parts.

Part one uses the lab's own programs: a small Rust crate with no dependencies and two short C files for OpenMP. You make a shared counter lose updates and repair it three ways, read what ThreadSanitizer says about the C version, sweep the heat equation's plate on threads and check the result to the bit, watch OpenMP divide a loop, pass a token round a ring of ranks that are threads joined by TCP on 127.0.0.1, find the size at which two peers that both write first hang, cut the plate among ranks and break the order of exchange and update, and measure a scaling table. **Every output shown in part one came from running it on the course's 2-core ARM server**, with Rust 1.99.1 and GCC 15.2. Its timings are about, on two shared cores, and its tables stop at 2 threads: other sessions were using the same two cores, so read them as the form of what you will see, not as results. Your counts, checksums and patterns will be the same; your times will not, and no question asks for them.

Part two needs what that server has not got: Rayon, which cannot be fetched there, and MPI, of which it has none. It was written from the documentation of Rayon 1.12.0, the MPI 4.1 standard and Open MPI 5.0.8, and then **run on one of your laptops, `laptopone`**: a Ryzen 7 5700U with 8 cores and 16 threads, Ubuntu 26.04.1 and its package of Open MPI 5.0.10, Rust 1.99.1 and Rayon 1.12.0; the optional ring across two laptops ran between `laptopone` and `laptoptwo` (an i5-8265U with 4 cores), joined by an Ethernet cable. Every output shown in part two came from there, and where the laptops did not do what the documentation led us to expect, the text says what they did instead. Its timings are about, from a laptop on mains, not a benchmark. Only the install commands for Fedora and the Mac, and the notes on Open MPI 4.1, were not run. You run it on your laptops: the Rayon stencil added to your table, Open MPI's `mpirun` with a ring and an exchange that hangs, and, if you like, the ring across two laptops.",
        )
        .task(&format!(
            r#"**Get the lab and build it.** From the root of the repository, copy the lab out, so that what you change is yours:

```bash
cp -r learn/labs/parallel ~/parallel-lab
```

```bash
cd ~/parallel-lab
```

Read `README.md`, then `src/lib.rs`: the plate, its sweep serial and in strips on threads (the `sweep` of *Data parallelism with Rayon and OpenMP*, with the side passed in), and `pair`, which opens one TCP connection on 127.0.0.1 with a port the system chooses and a 10-second limit on every read and write. Each program in `src/bin` is short; read each one before you run it. Then:

```bash
cargo test --release
```

```
{TEST_RUN}
```

The first test runs the plate on 1, 2, 3, 7 and 50 threads and compares every cell's bits with the serial plate; the second sends four awkward `f64` values over a link and gets the same bits back. From here every Rust program is run as `cargo run -q --release --bin <name> -- ...`. If `cargo` says it could not choose a version, the machine has no default toolchain: `rustup default stable` sets one."#
        ))
        .multi(
            "lose",
            "Predict before the next task. `race` makes a number of threads each add one to a counter a million times, in one of three ways. Which can end with less than threads × 1 000 000? Tick every one.",
            &[
                "`loadstore`: `let v = c.load(Relaxed); c.store(v + 1, Relaxed);` on one shared `AtomicU64`, with 2 threads",
                "`fetchadd`: `c.fetch_add(1, Relaxed)` on the same atomic, with 2 threads",
                "`private`: each thread counts in a `u64` of its own, and the counts are added after the join, with 2 threads",
                "`loadstore` with 1 thread",
            ],
            &[0],
            "Only the load followed by a store, and only with more than one thread. Each of its two steps is atomic, but the increment is not: another thread can store between this thread's load and its store, and then this store writes back a count that no longer includes the other's work. That is the race condition without a data race of *Races, and why they are hard to see*, and safe Rust compiles it without a word.

`fetch_add` makes the read, the add and the write one indivisible step, so no update can come between. The private counters share nothing while the threads run, so there is nothing to lose; the only shared step is the sum after `join`. With one thread there is no one to come between the load and the store.",
        )
        .task(&format!(
            r#"**Race a counter.** Ten runs of each way, two threads:

```bash
cargo run -q --release --bin race -- loadstore 2
```

```
{RACE_LOADSTORE}
```

```bash
cargo run -q --release --bin race -- fetchadd 2
```

```
{RACE_FETCHADD}
```

```bash
cargo run -q --release --bin race -- private 2
```

```
{RACE_PRIVATE}
```

Read `src/bin/race.rs` against what you saw. The load-then-store lost updates in every run, a different number each time; four runs ended at exactly 1 000 000, as many lost as one thread's whole work: a lost update is not a rare loss of one, it can be most of the work. `fetch_add` was right every time, and about two and a half times as slow as the private counters on these two cores, because every one of its adds needs the cache line that holds the counter, and that line moves between the cores (*False sharing and other parallel surprises*). The private counters touch only memory of their own. The times are about, on two shared cores. On your laptop try 4 and 8 threads: the share lost by `loadstore` changes, and `fetchadd` gets no faster, since every core must take the one line in turn, while `private` does."#
        ))
        .task(&format!(
            r#"**The C counter, and ThreadSanitizer.** Do this on Linux (your server or a Linux laptop): Apple's compiler on the Mac has no OpenMP. Read `counter.c`: the same counter on a plain `int`, with `plain` (no protection), `atomic` (`#pragma omp atomic`) and `reduction` (`reduction(+:count)`). Build it without optimisation first, since at `-O2` GCC turns each thread's loop into one addition and the race goes quiet (*Races, and why they are hard to see*):

```bash
gcc -O0 -fopenmp counter.c -o counter
```

```bash
for i in 1 2 3; do OMP_NUM_THREADS=2 ./counter plain; done
```

```bash
OMP_NUM_THREADS=2 ./counter atomic
```

```bash
OMP_NUM_THREADS=2 ./counter reduction
```

Then `plain` built with `-O2`, twice:

```bash
gcc -O2 -fopenmp counter.c -o counter
```

```bash
for i in 1 2; do OMP_NUM_THREADS=2 ./counter plain; done
```

On the server, all of it in that order:

```
{COUNTER_RUN}
```

At `-O0` one run in three happened to be right, and the others lost a large share of the updates, sometimes more than half; at `-O2` the race is still there and nothing shows it.

Now build it with ThreadSanitizer, `-g` for file names and line numbers:

```bash
gcc -O1 -g -fopenmp -fsanitize=thread counter.c -o counter_tsan
```

```bash
OMP_NUM_THREADS=2 ./counter_tsan plain
```

On the server (directories and build ids cut, process ids replaced):

```
{TSAN_PLAIN}
```

```bash
echo $?
```

```
66
```

Name its parts. The **headline** says what was found: a data race. The first block is the **current access**, the one TSan was checking when it saw the conflict: a read of 4 bytes by thread T1, in `main._omp_fn.0`, which is the body of the `parallel` region that GCC moved into a function of its own, at line 21 of `counter.c`, the `count++`. The second is the **previous access** it conflicts with: a write of the same address by the main thread (an OpenMP team uses the main thread as its thread 0), at line 20, the loop around it: at `-O1` GCC keeps `count` in a register for the whole loop, reading it once before and writing it once after, so the write is placed on the loop's line (and the count under TSan is always 1 000 000 or 2 000 000). Which access TSan calls current and which previous depends on which thread got there second; run it again and the two blocks can swap. Then the **location** (`count` is a local of `main`, so it is on the main thread's stack), the **thread** T1 and where it was created, inside libgomp, and the **summary**. The count came out right this time, and the race was reported anyway: TSan does not need the bad interleaving (*Races, and why they are hard to see*). The exit status is 66, so a test run under TSan fails. Then the two correct versions:

```bash
OMP_NUM_THREADS=2 ./counter_tsan atomic
```

```
{TSAN_ATOMIC}
```

The `reduction` version gave a report of the same shape, at line 29. Look at which lines it names before you go on."#
        ))
        .choice(
            "tsanatomic",
            "The `atomic` version counted right, every update was atomic, and ThreadSanitizer still reported a race. What does its report actually pair, and why?",
            &[
                "The main thread's plain read of `count` for `printf`, after the parallel region, with thread T1's atomic write inside it. The end of the region orders the two, but that happens in libgomp's barrier, which was not built with ThreadSanitizer, so TSan never saw the order: a false report.",
                "Two atomic writes by the two threads at the same moment: TSan counts any two writes to one address from two threads as a race.",
                "`#pragma omp atomic` is compiled by GCC as a plain `count++`, so the race is real and the right count was luck.",
                "The read in `printf` happens while thread T1 is still adding, because the main thread does not wait for the team at the end of `parallel`.",
            ],
            0,
            "The report says it: the current access is a **read** by the main thread at line 36, the `printf` after the region, and the previous one an **atomic write** by T1 inside it. Two atomic accesses never race in TSan's sense, so the second option cannot be what it reports. And the program is correct: the OpenMP 5.2 specification puts an implicit barrier at the end of a `parallel` region, and the team's threads finish before the main thread goes on, so the fourth option is false.

TSan finds races by vector clocks that are passed on only through synchronisation it sees (*Races, and why they are hard to see*): its own wrappers of `pthread_mutex_lock` and the like, and the atomics of instrumented code. GCC's libgomp synchronises its team with its own atomics and futex calls, in code that was not compiled with `-fsanitize=thread` (its frames in the report have no file or line), so no clock passes from T1 to the main thread at the barrier. The report is false, and the `plain` one is true, and only reading which lines each names tells them apart: a race inside the region between two `count++` is real; a race between the region and the code after it is the barrier TSan could not see. GCC's bug tracker has carried this as bug 55561, \"TSAN: Fortran/OMP yields false positives\", since 2012. So run TSan on OpenMP code built by GCC, but read every report to its lines.",
        )
        .task(&format!(
            r#"**The plate on threads.** `stencil N SWEEPS THREADS` runs the plate of *Strong and weak scaling, measured honestly* serial and then on threads, and compares the two plates cell by cell. Read `src/bin/stencil.rs`, then:

```bash
cargo run -q --release --bin stencil -- 320 400 2
```

```bash
cargo run -q --release --bin stencil -- 2048 10 2
```

```bash
cargo run -q --release --bin stencil -- 12 50 7
```

On the server:

```
{STENCIL_RUN}
```

The checksums are equal to the last digit, and every cell to the bit, at any thread count: each cell is `0.25 * (up + down + left + right)`, added in that order from the same four old values, whichever thread computes it, and the checksum adds the cells in one fixed order. Your checksums will be these exact numbers. The last run asks for 7 threads on a plate with 10 inner rows: `rows_each` is 10 ÷ 7 rounded up, 2, so `chunks_mut` makes 5 strips and only 5 threads are started; a thread count above the rows costs nothing and changes nothing. The times are about, on two shared cores: on the large plate two threads beat one this time, on the middle plate they took three and a half times as long, and the last task of part one is about why."#
        ))
        .number(
            "staticone",
            "Predict before the next task. `omp_schedule` runs a loop of 12 iterations, numbered 0 to 11, in which iteration i sleeps i + 1 ms, on 2 threads with `schedule(static, 1)`. After how many milliseconds of sleeping is thread 1 done?",
            f64::from(static1[1]),
            "ms",
            &format!(
                "`static, 1` deals chunks of one iteration to the threads in turn, in the order of their numbers (OpenMP 5.2, 11.5.3), so the pattern is fixed before the loop starts: thread 0 takes 0, 2, 4, ..., thread 1 takes 1, 3, 5, ..., 11, which cost 2 + 4 + ... + 12 = {} ms; thread 0's cost 1 + 3 + ... + 11 = {} ms.

Plain `static` gives each thread one block of 6: thread 0 sleeps 1 + ... + 6 = {} ms and thread 1 7 + ... + 12 = {} ms, so the loop ends at {} ms instead of {}. On a triangular load, dealing in turn spreads the cheap and the dear iterations; *Data parallelism with Rayon and OpenMP* drew the same in its figure.",
                static1[1], static1[0], blocks[0], blocks[1], blocks[1], static1[1],
            ),
        )
        .hint("Which iterations does thread 1 get when they are dealt one at a time, in turn? Add their costs.")
        .task(&format!(
            r#"**Schedules in OpenMP.** On Linux again. Read `omp_schedule.c`: three loops over the same 12 iterations, `schedule(static)`, `schedule(static, k)` and `schedule(dynamic, k)` with k from the command line, each printing the thread that ran each iteration and when each thread was done.

```bash
gcc -O2 -fopenmp omp_schedule.c -o omp_schedule
```

```bash
OMP_NUM_THREADS=2 ./omp_schedule 1
```

```bash
OMP_NUM_THREADS=2 ./omp_schedule 2
```

```bash
OMP_NUM_THREADS=4 ./omp_schedule 1
```

On the server:

```
{SCHED_RUN}
```

The two `static` lines are what you predicted, to within a few milliseconds of waking and sleeping, and they will be the same on every run and every machine: the division is made before the loop runs. `static` with no chunk gave GCC's blocks of 6; for 12 over 4 threads, 3 each. The `dynamic` lines are the ones to watch. Each thread takes the next chunk from a shared counter when it has finished its last, so the pattern follows the times: here, with sleeps that grow, the two threads happened to alternate exactly as `static, 1` does, and with chunk 2 thread 1 took the first chunk. Run it a few times: a `dynamic` line can change from run to run, a `static` one cannot. *Data parallelism with Rayon and OpenMP* showed `dynamic, 1` giving all ten of its iterations to one thread when each took nanoseconds: dynamic balances the time, and promises no pattern. It is still not stealing: one shared counter that every thread goes to, which is what a work-stealing pool replaces with a deque for each worker (*Work stealing*), and what you will see Rayon do in part two."#
        ))
        .multi(
            "ordered",
            "Predict before the next task. Two peers joined by one TCP connection each send the other a message of n bytes. With both writing all of theirs before reading, it hangs once n is large enough. Which of these complete at every size? Tick every one.",
            &[
                "Peer A writes then reads, peer B reads then writes.",
                "Both write first, after asking the kernel for larger socket buffers.",
                "Each peer starts a thread that reads, and writes on its own thread meanwhile.",
                "Both read first, then write.",
            ],
            &[0, 2],
            "A `write` returns once the kernel has taken the bytes, into this socket's send buffer and the other side's receive buffer (*Deadlock and how to design it out*). When both are full, the writer waits for a reader, and if both peers are writers, each waits for the other: a cycle. Ordering the peers breaks it: B reads while A writes, so A's bytes always drain, and A reads after. A reader thread on each side drains the socket whatever the writer does, the socket version of posting the receive first.

Larger buffers only move the size at which it hangs, as raising the eager limit does in MPI; and both reading first hangs at every size, since nobody ever writes.",
        )
        .task(&format!(
            r#"**Ranks over TCP: a ring, then an exchange that hangs.** Read `src/bin/ring.rs`: each rank is a thread, linked to the next rank by one TCP connection on 127.0.0.1, and passes a token on as in *Message passing: ranks, sends, receives*. The `timeout 20` in front of each run is a second guard (every program here also stops itself); on a Mac without `timeout`, leave it out.

```bash
timeout 20 cargo run -q --release --bin ring -- 4 3
```

```bash
timeout 20 cargo run -q --release --bin ring -- 8 2000
```

On the server:

```
{RING_RUN}
```

A token is all latency: every hop is a write, a wake-up of the next thread and a read, and on loopback that is microseconds, about, on two shared cores, where eight rank threads take turns. Now read `src/bin/exchange.rs`, and the kernel's settings for TCP buffers (the least, the initial and the most, in bytes):

```bash
cat /proc/sys/net/ipv4/tcp_wmem /proc/sys/net/ipv4/tcp_rmem
```

```
{PROC_NET}
```

On a Mac there is no `/proc`; skip that command. Double the size until it hangs:

```bash
for s in 64K 256K 1M 2M 4M 8M; do timeout 20 cargo run -q --release --bin exchange -- $s; done
```

```
{EXCHANGE_RUN}
```

Up to some size both peers finish; above it, each has handed the kernel about the same number of bytes and stops: both sit in `write`, waiting for a reader, and the reader is the other peer, in its `write`. The program saw no byte move for 1 s, shut the connection down and exited with status 1. Your size will differ with your kernel and its settings; it is not one you chose. Then the repaired order, far above it:

```bash
timeout 20 cargo run -q --release --bin exchange -- 64M --ordered
```

```
{ORDERED_RUN}
```"#
        ))
        .choice(
            "updatefirst",
            "Predict before the next task. `halo` runs the 20 × 12 plate of *Domain decomposition and halo exchange* for 100 steps, cut into strips among ranks. With `--update-first`, each rank updates its cells and only then exchanges its edge rows, so the very first update reads halos that still hold 0. Compared with the serial plate after 100 steps, which cells differ?",
            &[
                "Every one of the 180 inner cells: one wrong step at the cuts spreads inwards with the heat for 99 more steps.",
                "Only the rows next to the cuts between ranks, since every later step exchanges before it is used.",
                "None: the halos are filled after every update, so they are right from the second step on.",
                "It hangs: a rank updates while its neighbour waits for its rows.",
            ],
            0,
            "After the first step the halos are filled every step, and every later update is computed right from what it was given. But what it was given was already wrong: the first step put a wrong value in the edge rows, and each step lets a cell's value reach its neighbours, so after 100 steps the error has reached every inner cell. *Domain decomposition and halo exchange* found 180 of 180 with 2 and 4 strips, and a different size of error with each cut, because the wrong halos sit in different rows.

It does not hang: a row of 12 values is 96 bytes, which the kernel takes at once, so every send returns.",
        )
        .task(&format!(
            r#"**The plate cut among ranks.** Read `src/bin/halo.rs`: the serial solver, then the inner rows split as GCC's `static` does (the first ranks get one more), each rank a thread with its rows and two halo rows, linked to its neighbours by TCP, exchanging and then updating, and at the end the plates compared cell by cell.

```bash
timeout 20 cargo run -q --release --bin halo -- 1
```

```bash
timeout 20 cargo run -q --release --bin halo -- 3
```

```bash
timeout 20 cargo run -q --release --bin halo -- 4 --update-first
```

On the server:

```
{HALO_RUN}
```

The serial centre cell is the lesson's, 11.118851293085484, and the cut plates equal it to the bit, because each cell is computed from the same four values in the same order and the halo rows are those values, carried as their 64 bits by `to_le_bytes`. With the update first, the checksum changed and every inner cell differs. Try other rank counts: 18 ranks gives one row each and is still exact; 19 is refused."#
        ))
        .task(&format!(
            r#"**A scaling table.** `scaling` times the plate on three sizes, serial and on 1, 2, 4, ... threads up to the count `available_parallelism` reports, five runs each after one warm-up, and writes every run to `scaling.csv`. The sizes: 48 × 48 (36 KiB in two grids, inside a core's L1), 320 × 320 (1 600 KiB, more than one core's L2 on the server), and 2 048 × 2 048 (64 MiB, outside every cache). Read `src/bin/scaling.rs` and `speedup.py`. Close what you can on the machine, plug the laptop in, then:

```bash
cargo run -q --release --bin scaling
```

```bash
python3 speedup.py scaling.csv
```

On the server, where the count is 2:

```
{SCALING_RUN}
```

```
{SPEEDUP_RUN}
```

About, on two shared cores, with other sessions busy on them: this table stops at 2 threads, says nothing of how the curve goes on, and is here for its form. Yours goes on to your core count. `speedup.py` measures every row against the **serial** minimum (*Strong and weak scaling, measured honestly*: a baseline of the parallel code on one thread flatters it), and computes e = (1/S − 1/p) ÷ (1 − 1/p) from p = 2, as a fraction: 0.024 is 2.4%. An e above 1 means only that the run was slower than serial, where Amdahl's law has nothing to say. On the large plate two threads came within 3% of twice the serial speed, e = 2.4%; one thread there was a little faster than the serial loop, which is a difference in the code the compiler made for the two loops, not parallelism. Look at the 48 × 48 plate first, in your table and in this one: the threaded rows are slower than serial even on one thread."#
        ))
        .choice(
            "cause",
            "On the 48 × 48 plate, `1 thread` is many times slower than `serial`, on every machine. Which cause of *Strong and weak scaling, measured honestly* is that?",
            &[
                "The fork-join: `sweep` starts and joins its threads on every one of 1 000 sweeps, and a sweep of 46 × 46 cells takes far less time than starting and joining a thread.",
                "Memory bandwidth: the threads share the memory channels.",
                "Load imbalance: one strip is larger than the others.",
                "A serial part, as in Amdahl's law: the code outside the loop.",
            ],
            0,
            "With one thread there is nothing to share and nothing to balance: the same cells are computed in the same order. The only difference from `serial` is that every sweep spawns a thread and joins it, through `thread::scope`, and a whole sweep of this plate is about 2 000 updates. In the server's table the serial loop took 1.92 ms for 1 000 sweeps, about 1.9 µs a sweep, and the one-thread run 42.75 ms: (42.75 − 1.92) ÷ 1 000 ≈ 41 µs a sweep spent starting and joining a thread, twenty times the work it carried. The plate fits in L1, so bandwidth is not it either.

The cure is not fewer threads but fewer forks: a pool that waits for the next loop (Rayon, OpenMP), or threads that live for the whole run and meet at a barrier between sweeps. On the 2 048 plate a sweep takes milliseconds, the fork is lost in it, and what bends your curve there is the memory: watch e jump where your channels fill.",
        )
        .about(
            "karpflatt",
            &format!(
                "A plate runs in {} ms serial and in {} ms on {} threads. What is its Karp-Flatt serial fraction e, in percent?",
                t1, tp, p
            ),
            (kf * 100.0).round() / 100.0,
            0.1,
            "%",
            &format!(
                "S = {t1} ÷ {tp} = {}, so 1/S = {}. Then e = (1/S − 1/p) ÷ (1 − 1/p) = ({} − 0.25) ÷ 0.75 = {:.4}, that is {:.2}%.

e is the serial share that would explain this one row under Amdahl's law. One row says little: compute it for every p of your table. Level across the rows, it is a serial part; rising with p, an overhead that grows with the threads, such as the fork-join or the memory channels filling.",
                t1 / tp,
                tp / t1,
                tp / t1,
                kf / 100.0,
                kf
            ),
        )
        .hint("First the speed-up S against the serial time, then put 1/S and p = 4 into the formula.")
        .task(&format!(
            r#"**Part two: the stencil with Rayon.** From here on everything shown was run on `laptopone` (see the start of this lab), after part one's `scaling` had written its `scaling.csv` there. The code is from the documentation of rayon 1.12.0 on docs.rs, as *Data parallelism with Rayon and OpenMP* used it. On your laptop, beside the lab's folder and not inside it (inside, Cargo would take the new crate for a member of the lab's workspace):

```bash
cd ~
```

```bash
cargo new rayon-plate
```

```bash
cd rayon-plate
```

```bash
cargo add rayon@1.12.0
```

Replace `src/main.rs` with this: the sweep of that lesson with the side passed in, one `par_chunks_mut` row a piece, timed like `scaling` and printed as rows of its CSV.

```rust
{RAYON_MAIN}
```

```bash
cargo build --release
```

Take the header and the serial rows of the large plate from your table, then add Rayon's runs from 1 thread to your core count (`RAYON_NUM_THREADS` sets the pool's size; unset, it is the number of logical CPUs):

```bash
grep -E '^(n,|2048,10,0,)' ../parallel-lab/scaling.csv > rayon.csv
```

```bash
for t in 1 2 4 8; do RAYON_NUM_THREADS=$t ./target/release/rayon-plate 2048 10 >> rayon.csv; done
```

```bash
python3 ../parallel-lab/speedup.py rayon.csv
```

Stop the list at your core count: `laptopone` has 8, so the list above is its list. `cargo add` said `Adding rayon v1.12.0 to dependencies`, and the build fetched `rayon-core` 1.13.0 with it. On `laptopone`, about, on mains:

```
{RAYON_2048}
```

The last column of every row of `rayon.csv` must be the serial checksum of `stencil 2048 10`, 0 threads in your `scaling.csv`, and on `laptopone` every row had it, 480849.5279312134, from 1 to 8 threads: Rayon divides the rows differently, and each cell is still the same four values added in the same order. Then compare with the threaded rows of `scaling`. On this plate there is little to see: `scaling` on 8 threads took about {s2048_8} ms on `laptopone` and Rayon about 56.6 ms, and both stop near 1.5 times the serial speed, because each sweep reads and writes 64 MiB and the laptop's memory, not its cores, sets the pace. Rayon's one-thread row was slower than serial there (about 124 ms against 86 ms); a copy of the program with `chunks_mut` in place of `par_chunks_mut` ran in about 84 ms, so it is a cost of the parallel version on one thread and not of the arithmetic, and it is gone by 2 threads.

Repeat with `48 1000` (the `grep` pattern then `^(n,|48,1000,0,)`), where the difference is the pool:

```
{RAYON_48}
```

`scaling`'s threads are started and joined on every one of the 1 000 sweeps, and took about {s48_1} ms on 1 thread and {s48_8} ms on 8 on `laptopone`; Rayon's pool waits for the next sweep, and took about 12.5 ms on 1 and 16.4 ms on 8, ten times less at 8 threads. It is still eleven to fifteen times the serial {s48_0} ms: a sweep of this plate is about a microsecond of work, and handing it to the pool and waiting for it back costs more. What the pool does with the rows is *Work stealing*: halves pushed onto a worker's deque, and the oldest taken by idle workers."#,
            s2048_8 = LAPTOP_SCALING[0].2,
            s48_0 = LAPTOP_SCALING[1].2,
            s48_1 = LAPTOP_SCALING[2].2,
            s48_8 = LAPTOP_SCALING[3].2,
        ))
        .choice(
            "oversub",
            "Predict before the next task. Your laptop has 8 cores and nothing tells Open MPI 5.0 otherwise. You type `mpirun -n 16 ./ring_mpi 1000`. What happens?",
            &[
                "It aborts without starting any process: the host has 8 slots, one a core, and 16 were asked for. With `--oversubscribe` it starts all 16, and Open MPI then makes its waiting processes yield the processor often.",
                "It starts 16 processes, two on each core, exactly as with 8.",
                "It starts 8 and queues the other 8 until a slot is free.",
                "It starts 8 processes with 2 threads each.",
            ],
            0,
            "Open MPI 5.0.8's documentation: run on the local machine only, `mpirun` counts \"as many MPI processes as there are processor cores (not hyperthreads)\" on it, and when more processes are asked for than slots, \"Open MPI will abort without launching any processes\" unless told that oversubscribing is fine. `--oversubscribe` is, in its `mpirun` manual page, an alias for `--map-by :OVERSUBSCRIBE`.

It changes more than the count. A rank waiting in an MPI call normally spins, checking for its message, which is fastest when it has a core of its own; oversubscribed, Open MPI runs in what its documentation calls degraded mode, in which processes \"frequently yield the processor to its peers\". The documentation warns that \"it is critical that Open MPI knows that you are oversubscribing the node, or severe performance degradation can result\": a spinning rank would take the core that the rank it waits for needs.

On `laptopone` (8 cores, 16 threads, Open MPI 5.0.10) it went so: `-n 8` ran, `-n 9` and `-n 16` were refused at once with exit status 1 and no process started, and with `--oversubscribe` all 16 ran, at about 1 µs a hop against 0.2 µs for 8 ranks. Ubuntu's package also shows that 5.0.10 does what the documentation says about yielding: `ompi_info` describes `mpi_yield_when_idle` as defaulting to 1 \"when oversubscribing nodes\". Here, though, 16 ranks still had a hardware thread each, and what the next task shows costing the time is another change that oversubscribing brings: the ranks are no longer bound to processors.",
        )
        .task(&format!(
            r#"**Part two: Open MPI and the ring.** Install Open MPI. On Debian or Ubuntu:

```bash
sudo apt install openmpi-bin libopenmpi-dev
```

On Fedora, then load its MPI module in every new shell:

```bash
sudo dnf install openmpi openmpi-devel
```

```bash
module load mpi/openmpi-$(uname -m)
```

On the Mac:

```bash
brew install open-mpi
```

Check what you got: this lab was written from the documentation of Open MPI 5.0.8, and a distribution's package may be another release. Ubuntu 26.04 gives 5.0.10, which is what `laptopone` has and what every output below comes from. Ubuntu 24.04 gives 4.1.6, and there, from memory and not looked up, the shared-memory transport is called `vader` (`ompi_info --param btl vader --level 9`) and `--display map` is spelled `--display-map`.

```bash
ompi_info --version
```

```
{OMPI_VERSION}
```

Ask `ompi_info`, not `mpirun --version`. On Ubuntu 26.04 `mpirun --version` prints the version too, but first a framed notice:

```
{HELP_MISSING}
```

That is a slip of the packaging, not of your install: `mpirun` is PRRTE's launcher, and Ubuntu ships PRRTE's help texts only as documentation, under `/usr/share/doc/libprrte-dev`, not where `mpirun` looks for them. Every message `mpirun` has to give comes in that frame, with the message's name (here `version`) and without its text; you will meet two more below, and the name is enough to find the text in that folder.

Read `ring.c`: the ring of *Message passing: ranks, sends, receives*, timed with `MPI_Wtime`. It compiles without a warning with Open MPI 5.0.10's `mpicc` (GCC 15.2 underneath), even with `-Wall -Wextra`. In the lab's folder:

```bash
mpicc -O2 ring.c -o ring_mpi
```

```bash
mpirun -n 4 ./ring_mpi 1000
```

On `laptopone`:

```
{MPI_RING}
```

Three laps as you expected, then the hops and the time a hop: about 0.2 µs, in three runs. Compare that time with `ring 4 1000` of the lab's Rust, the same ring with threads over TCP on 127.0.0.1, on the same laptop:

```
{RUST_RING_LAPTOP}
```

About a hundred times as long. Open MPI's ranks on one machine pass the token through shared memory, and a rank waiting for it spins, checking memory, so a hop is one cache line moving between cores; the Rust ring's every hop is a system call, a trip through the kernel's TCP code and the wake-up of a sleeping thread. Now beyond your cores. Count them (on Linux the physical cores are `Core(s) per socket` × `Socket(s)`; on the Mac `sysctl -n hw.physicalcpu`):

```bash
lscpu
```

On `laptopone`, the lines that count:

```
{LSCPU}
```

8 cores, 16 hardware threads. Ask for 16 (use twice your count):

```bash
mpirun -n 16 ./ring_mpi 1000
```

```
{MPI_TOO_MANY}
```

That is the refusal you predicted, in the frame above: no process started and the exit status was 1 (`echo $?`). `alloc-error` is the message's name; its text, in `/usr/share/doc/libprrte-dev/help-prte-rmaps-base.txt.gz` (read it with `zless`), begins:

```
{ALLOC_ERROR_DOC}
```

and goes on to say that with no hostfile and no resource manager the slots are the processor cores. On `laptopone` `-n 8` ran and `-n 9` was refused: the limit is the 8 cores, not the 16 threads. Now tell it that oversubscribing is fine:

```bash
mpirun --oversubscribe -n 16 ./ring_mpi 1000
```

On `laptopone`, three runs:

```
{MPI_OVER}
```

About 1 µs a hop, against 0.2 µs for 8 ranks, and more uneven from run to run. Here 16 ranks still had a hardware thread each, so this is not yet ranks queueing for a processor. Give the same 16 ranks one slot a hardware thread instead, which is not oversubscribing:

```bash
mpirun --use-hwthread-cpus -n 16 ./ring_mpi 1000
```

```
{MPI_HWT}
```

About 0.3 µs a hop. What differs is where the ranks may run; `--report-bindings` prints it, first for the oversubscribed run, then for this one:

```bash
mpirun --oversubscribe --report-bindings -n 16 true
```

```bash
mpirun --use-hwthread-cpus --report-bindings -n 16 true
```

```
{BINDINGS}
```

Oversubscribed, Open MPI binds no rank, and the kernel is free to move them between processors, and most likely does, each move costing the rank its warm caches; with a slot a hardware thread, each rank stays on its own. Switching the yield of the question off (`--mca mpi_yield_when_idle 0` with `--oversubscribe`) made no difference that three runs could tell apart. With more ranks than hardware threads, 32 on this laptop, the hop went to about 3 µs: now every hop does need the next rank to get a processor."#
        ))
        .task(&format!(
            r#"**Part two: the unsafe exchange and the eager limit.** Read `unsafe_exchange.c`: two ranks each `MPI_Send` n bytes to the other, then `MPI_Recv`, the exchange MPI 4.1 calls unsafe (4.5); with `sendrecv` after the size, one `MPI_Sendrecv` instead. It keeps its own time limit: `alarm(10)` before the exchange, and each rank's handler writes one line and ends its process, after which `mpirun` reports the exit and ends whatever is left. It compiles without a warning, as `ring.c` did.

```bash
mpicc -O2 unsafe_exchange.c -o unsafe_exchange
```

```bash
mpirun -n 2 ./unsafe_exchange 1024
```

```
{UX_SMALL}
```

Double the size until it hangs; a hung size takes 10 s to report, so this loop takes about a minute:

```bash
for s in 2048 4096 8192 16384 32768 65536 131072; do mpirun -n 2 ./unsafe_exchange $s; done
```

On `laptopone` (the frame is Ubuntu's missing help text again, here for `prun:non-zero-exit`: a rank ended with a status other than 0, here 3):

```
{UX_LOOP}
```

2048 bytes went through; 4096 hung, and so did every size after it, each with both ranks' lines. Now ask Open MPI for its limits. Two ranks on one machine talk through its shared-memory transport, `sm`; between machines through `tcp`. The eager limit is a parameter of level 4, and `ompi_info` shows only level 1 unless asked:

```bash
ompi_info --param btl sm --level 9 | grep eager_limit
```

```bash
ompi_info --param btl tcp --level 9 | grep eager_limit
```

On `laptopone`, the leading spaces cut:

```
{OMPI_SM}
```

```
{OMPI_TCP}
```

`grep` also caught the `rndv_eager_limit`s and a description that mentions the limit; the lines to read are `btl_sm_eager_limit`, 4096, and `btl_tcp_eager_limit`, 65536. Open MPI 5.0.8's source sets the first to 4 KiB, or 32 KiB where the XPMEM single-copy mechanism is present (`ompi_info | grep smsc` lists only `cma` on `laptopone`, so 4 KiB it is), and the second to 64 KiB, and the parameter's description says the limit is "in bytes, including header". So the first size that hangs should be the one at the limit, not the one above it, and on `laptopone` it was: 4096 hung. Halving the gap between 2048 and 4096 found the edge exactly: {sm_ok} bytes went through and {sm_hung} hung, so the header that rides with the first fragment took the other {sm_hdr} bytes of the 4096.

Force the TCP transport on your one machine, with the command line Open MPI 5.0.8's page on TCP gives for that, less `sm` (the page warns that leaving `sm` out makes messages within a machine slower, which here is the point), and run the doubling again:

```bash
for s in 16384 32768 65536 131072; do mpirun --mca pml ob1 --mca btl tcp,self -n 2 ./unsafe_exchange $s; done
```

```
{UX_TCP}
```

The cliff moved to the TCP limit: 32 768 bytes went through, 65 536 and 131 072 hung (each with the frame, cut here). The same program, another transport, another size at which it hangs. The two ranks were on one machine and still used TCP between them, and not over 127.0.0.1: `btl_tcp_if_exclude` is `127.0.0.1/8,sppp` unless you change it, so `tcp` leaves the loopback out and connects the two ranks over one of the machine's own other addresses. On `laptopone` that was its Ethernet address (`--mca btl_base_verbose 100` prints the connections). A machine with only loopback can still do it with `--mca btl_tcp_if_include lo`, which on `laptopone` gave the same cliff: 1024 bytes through, 65 536 hung. Then the repair, at a size far above both:

```bash
mpirun -n 2 ./unsafe_exchange 1048576 sendrecv
```

```
{UX_SENDRECV}
```

One mebibyte each way in well under a millisecond, and over `tcp,self` in about 1.5 ms: `MPI_Sendrecv` lets the library post the receive before it waits on the send, so neither rank waits for the other to start reading.

These limits belong to Open MPI's `ob1` layer and its transports. On a machine with InfiniBand, Open MPI 5.0 uses another layer, UCX, with thresholds of its own; in 5.0.8's source UCX is chosen only when one of the transports in its default list is present (InfiniBand's `rc_verbs`, `ud_verbs`, `rc_mlx5`, `dc_mlx5`, `ud_mlx5`, or GPU transports), which a laptop does not have. On `laptopone`, Ubuntu's package has UCX built in, and `mpirun --mca pml_base_verbose 10 -n 2 ./unsafe_exchange 1024` showed both ranks trying `ucx` and settling on `ob1`."#,
            sm_ok = SM_EDGE.0,
            sm_hung = SM_EDGE.1,
            sm_hdr = SM_EDGE.2 - SM_EDGE.0,
        ))
        .task(&format!(
            r#"**Part two, optional: the ring across two laptops.** This ran between `laptopone` and `laptoptwo`, joined by an Ethernet cable on which `laptopone` is 10.42.0.2 and `laptoptwo` 10.42.0.1. Before it can work, all of this must be true, from Open MPI 5.0.8's page on launching with ssh: the laptop you start from can log in to the other with ssh **without a password or passphrase prompt** (the page asks for every machine to every other; with two machines, from the first to the second was enough); Open MPI is installed **in the same place** on both, best the same release from the same packages, with `mpirun` and its libraries found on the `PATH` of a non-interactive shell; and the program is at **the same path** on both. And both are on one network whose firewalls let them open TCP connections to each other, since the ranks connect directly.

On `laptopone`, a key of its own for this, without a passphrase (`-N ""`), and its public half given to `laptoptwo`:

```bash
ssh-keygen -t ed25519 -N "" -f ~/.ssh/id_learn_compute
```

```bash
ssh-copy-id -i ~/.ssh/id_learn_compute.pub you@10.42.0.1
```

with your user name on `laptoptwo` for `you`. Then tell ssh, in `~/.ssh/config` on `laptopone`, which user and key go with that address, so that Open MPI can simply say `ssh 10.42.0.1`:

```
Host 10.42.0.1
    User you
    IdentityFile ~/.ssh/id_learn_compute
    IdentitiesOnly yes
```

The first `ssh 10.42.0.1` asks you to accept `laptoptwo`'s host key: compare the fingerprint it shows with what `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub` prints on `laptoptwo` itself, and answer `yes` once. On the course's laptops the key was added by hand, with `from="10.42.0.2"` in front of it in `laptoptwo`'s `~/.ssh/authorized_keys`, so that it is good only from the other end of the cable. Check, from `laptopone`:

```bash
ssh 10.42.0.1 ompi_info --version
```

```
{OMPI_VERSION}
```

It must print the version without asking for anything. Now the same path. `mpirun` starts the remote ranks in the folder you started it from if that folder exists there, and otherwise in your home folder: on `laptopone` the remote `pwd` printed the home folder of `laptoptwo`'s user. If your user name is the same on both laptops, `~/parallel-lab` is the same path on both: build `ring_mpi` there on each, as in the last task, and run `./ring_mpi` from that folder. On the course's laptops the users differ, and the first attempt, with `./ring_mpi` and the two lab folders under the two homes, hung until `timeout` ended it. What worked is a folder of the same name on both, the binary copied into it on each, and its full path:

```bash
mkdir -p /tmp/learn-compute
```

```bash
cp ring_mpi /tmp/learn-compute/
```

those two on both laptops, each copy built on its own laptop. Then, on `laptopone`, a hostfile, one machine a line with its slots:

```bash
printf '10.42.0.2 slots=2\n10.42.0.1 slots=2\n' > hosts
```

```bash
mpirun --hostfile hosts --map-by slot --display map --mca btl_tcp_if_include 10.42.0.0/24 -n 4 /tmp/learn-compute/ring_mpi 1000
```

`--map-by slot` "assigns procs to each node up to the number of available slots on that node" (the `mpirun` page), and `--display map` prints where each rank went before the run starts. `--mca btl_tcp_if_include` names the network the ranks may use, in CIDR notation. Leave it out and `tcp` uses every network the two can reach each other on: on the course's laptops the first run, without it, connected over the Wi-Fi and over the VPN as well as the cable, and took about 0.5 ms a hop:

```
{TWO_ANY_NET}
```

With it, process ids replaced:

```
{TWO_MAP}
```

and four more runs:

```
{TWO_MORE}
```

Ranks 0 and 1 on the first laptop, 2 and 3 on the second, so each lap crosses the cable twice: from rank 1 to rank 2 and from rank 3 back to rank 0. Those two hops go over `tcp`, the other two over shared memory. Measure the network's round trip:

```bash
ping -c 5 10.42.0.1
```

```
{PING}
```

The ring's average hop was 25 to 44 µs, so a lap of four hops took 100 to 175 µs; the two shared-memory hops are a fraction of a microsecond, so each crossing of the cable took about 50 to 90 µs, hundreds of times a hop on one laptop. We had expected each crossing to cost at least half a ping, about 400 µs here, and it cost a quarter of that or less. `ping -A`, which sends the next ping as soon as the reply is in, brought the average down to about 0.5 ms and the fastest to about 0.16 ms, still more than the ring's crossings. We did not prove why; the likeliest reason is that `ping` sleeps until its reply comes, on laptops whose processors and network cards save power between packets, while the ranks spin in Open MPI's loop, checking the socket without ever sleeping. So a ping between idle laptops over-states what a message costs a program that is waiting for it; the ring's own number is the one to keep. That is α of *Message passing: ranks, sends, receives*, measured: why a cluster pays for InfiniBand, and why a halo exchange is sent in a few large messages, never many small ones. When you are done, delete `hosts`, `/tmp/learn-compute` on both laptops, and the key and the `Host` block if you do not want to keep them."#
        ))
        .text(
            "**What you can do now**

- Make a shared counter lose updates, say why a load and a store lose them and `fetch_add` does not, and repair it with data of each thread's own.
- Read a ThreadSanitizer report by its parts, and tell a true report from one caused by synchronisation TSan could not see.
- Sweep the plate on threads, check it to the bit against the serial plate, and say why the bits agree.
- Predict the pattern of `schedule(static, k)`, and say why `dynamic` gives none.
- Pass messages between ranks over TCP, make an exchange hang at a size you did not choose, and design the hang out.
- Cut a plate among ranks, and show what moving the exchange after the update does to it.
- Measure a scaling table, compute speed-up, efficiency and the Karp-Flatt fraction against the serial baseline, and name the cause that bends it.
- Run the same with Rayon, run MPI programs with `mpirun`, read an eager limit with `ompi_info`, and run a ring across two machines.

Next: the build, a heat solver with a scaling study.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Given, LessonKind, Step};

    use super::*;

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, given: &Given) -> bool {
        let id = format!("parallel.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .check(given)
            == Ok(true)
    }

    /// Every task's text, joined.
    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "parallel.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        let all = tasks();
        // Every program of the material is run by some task.
        for bin in ["race", "stencil", "ring", "exchange", "halo", "scaling"] {
            assert!(
                all.contains(&format!("--release --bin {bin} -- "))
                    || all.contains(&format!("--bin {bin}\n")),
                "{bin} is never run"
            );
        }
        for file in [
            "counter.c",
            "omp_schedule.c",
            "ring.c",
            "unsafe_exchange.c",
            "speedup.py",
        ] {
            assert!(all.contains(file), "{file} is never used");
        }
        // One command in each bash block.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
        }
        // The programs that can hang run under a second guard.
        for bin in ["ring", "exchange", "halo"] {
            assert!(
                !all.contains(&format!("\ncargo run -q --release --bin {bin}")),
                "{bin} without timeout"
            );
        }
        // The opening says where each part was run, and nothing names the
        // laptops' old names or their addresses outside the cable.
        let Step::Text { body: opening } = &lab.steps[0] else {
            unreachable!()
        };
        assert!(opening.contains("Every output shown in part one came from running it"));
        assert!(opening.contains("Every output shown in part two came from there"));
        assert!(opening.contains("Open MPI 5.0.10"));
        let text = format!("{all}\n{opening}");
        for name in ["thinkpad", "acer", "/home/"] {
            assert!(!text.to_lowercase().contains(name), "{name}");
        }
        // No address of the tailnet (100.x.y.z), only the cable's 10.42.0.x.
        for (at, _) in text.match_indices("100.") {
            let rest = &text[at + 4..];
            let digits = rest.chars().take_while(char::is_ascii_digit).count();
            assert!(
                digits == 0 || !rest[digits..].starts_with('.'),
                "an address at {at}"
            );
        }
        assert!(
            !all.contains("mpirun --version\n"),
            "use ompi_info --version"
        );
    }

    #[test]
    fn the_answers_follow_from_the_mechanisms() {
        assert!(right("lose", &Given::Multi(vec![0])));
        assert!(right("ordered", &Given::Multi(vec![0, 2])));
        for key in ["tsanatomic", "updatefirst", "cause", "oversub"] {
            assert!(right(key, &Given::Choice(0)), "{key}");
        }
        // static, 1 on 2 threads: odd iterations cost 2 + 4 + ... + 12.
        assert_eq!(cyclic_done(2, 1), [36, 42]);
        assert!(right("staticone", &Given::Text("42".into())));
        // static: blocks of 6, chunk 2 alternates pairs, 4 threads deal in turn.
        assert_eq!([(1..=6).sum::<u32>(), (7..=12).sum::<u32>()], [21, 57]);
        assert_eq!(
            cyclic_done(2, 2),
            [1 + 2 + 5 + 6 + 9 + 10, 3 + 4 + 7 + 8 + 11 + 12]
        );
        assert_eq!(cyclic_done(4, 1), [15, 18, 21, 24]);
        // Karp-Flatt: S = 3.2, e = 1/12.
        let e = karp_flatt(80.0, 25.0, 4.0);
        assert!((e - 1.0 / 12.0).abs() < 1e-12);
        assert!(right("karpflatt", &Given::Text("8.33".into())));
        // The times the text quotes from the server's runs.
        let fork: f64 = (42.75 - 1.92) / 1000.0 * 1000.0; // µs a sweep
        assert_eq!(fork.round(), 41.0);
        assert_eq!((fork / 1.92).round(), 21.0); // "twenty times"
        assert!((121.97_f64 / 34.93 - 3.5).abs() < 0.05);
        assert!((1.954_f64 / 2.0 - 1.0).abs() < 0.03);
        assert!((10.3_f64 / 4.2 - 2.5).abs() < 0.1);
        assert_eq!(RACE_LOADSTORE.matches(": 1000000 of 2000000").count(), 4);
        // 7 threads on 10 inner rows: strips of 2, so 5 threads.
        assert_eq!(10usize.div_ceil(10usize.div_ceil(7)), 5);
        // Part two, laptopone. The shared-memory edge: 4096 less a header.
        let (ok, hung, limit) = SM_EDGE;
        assert_eq!((hung - ok, limit - ok), (1, 80));
        assert!(OMPI_SM.contains("\"btl_sm_eager_limit\" (current value: \"4096\""));
        assert!(OMPI_TCP.contains("\"btl_tcp_eager_limit\" (current value: \"65536\""));
        assert!(UX_LOOP.starts_with("2048 bytes") && !UX_LOOP.contains("4096 bytes each"));
        assert!(UX_TCP.contains("32768 bytes each way") && !UX_TCP.contains("65536 bytes"));
        // The MPI ring against the Rust ring: about a hundred times.
        let hop = |line: &str| -> f64 {
            let (hops, rest) = line.rsplit_once(" hops in ").unwrap();
            let hops: f64 = hops.rsplit(' ').next().unwrap().parse().unwrap();
            let us: f64 = rest.split(' ').next().unwrap().parse().unwrap();
            us / hops
        };
        let mpi = hop(MPI_RING.lines().last().unwrap());
        let rust = hop(RUST_RING_LAPTOP);
        assert!((80.0..130.0).contains(&(rust / mpi)), "{}", rust / mpi);
        // Oversubscribed about 1 us, on hardware threads about 0.3 us.
        for line in MPI_OVER.lines().filter(|l| l.contains("hops in")) {
            assert!((0.8..1.5).contains(&hop(line)), "{line}");
        }
        for line in MPI_HWT.lines() {
            assert!((0.25..0.5).contains(&hop(line)), "{line}");
        }
        // Rayon against scaling on laptopone.
        let rayon_min = |table: &str, p: &str| -> f64 {
            let row = table
                .lines()
                .find(|l| l.split_whitespace().next() == Some(p))
                .unwrap();
            row.split_whitespace().nth(1).unwrap().parse().unwrap()
        };
        let (s48_1, s48_8) = (LAPTOP_SCALING[2].2, LAPTOP_SCALING[3].2);
        assert!((s48_8 / rayon_min(RAYON_48, "8") - 10.0).abs() < 0.6); // "ten times less"
        for p in ["1", "8"] {
            let r = rayon_min(RAYON_48, p) / LAPTOP_SCALING[1].2;
            assert!((11.0..=15.0).contains(&r.round()), "{r}"); // "eleven to fifteen"
        }
        assert!(s48_1 > rayon_min(RAYON_48, "1"));
        assert!((rayon_min(RAYON_2048, "8") - 56.61).abs() < 1e-9);
        // Across the cable: 25 to 44 us a hop, so a crossing of about 50
        // to 90 us, against half a ping of about 400 us.
        let mut hops: Vec<f64> = TWO_MORE.lines().map(hop).collect();
        hops.push(hop(TWO_MAP.lines().last().unwrap()));
        let (lo, hi) = hops
            .iter()
            .fold((f64::MAX, 0.0_f64), |(a, b), &h| (a.min(h), b.max(h)));
        assert_eq!((lo.round(), hi.round()), (25.0, 44.0));
        let crossing = |h: f64| (4.0 * h - 2.0 * mpi) / 2.0;
        assert!(crossing(lo) > 45.0 && crossing(hi) < 90.0);
        let half_ping: f64 = PING.split('/').nth(4).unwrap().parse::<f64>().unwrap() * 500.0;
        assert!((half_ping - 400.0).abs() < 10.0);
        assert!(crossing(hi) < half_ping / 4.0);
        assert!(hop(TWO_ANY_NET) > 10.0 * hi);
    }

    #[test]
    fn the_outputs_say_what_the_text_says() {
        assert!(RACE_FETCHADD.contains("0 of 10 runs lost updates"));
        assert!(RACE_PRIVATE.contains("0 of 10 runs lost updates"));
        assert!(!RACE_LOADSTORE.contains("\n0 of 10 runs"));
        assert!(TSAN_PLAIN.contains("counter.c:21") && TSAN_PLAIN.contains("2000000 of 2000000"));
        assert!(
            TSAN_ATOMIC.contains("Previous atomic write") && TSAN_ATOMIC.contains("counter.c:36")
        );
        assert_eq!(
            STENCIL_RUN.matches("every cell equal to the bit").count(),
            3
        );
        assert!(SCHED_RUN.contains("static, 1    0 1 0 1 0 1 0 1 0 1 0 1"));
        assert!(SCHED_RUN.contains("static       0 0 0 0 0 0 1 1 1 1 1 1"));
        assert!(RING_RUN.contains("lap 3: token back at rank 0 from rank 3, value 12"));
        assert!(EXCHANGE_RUN.contains("hung"));
        assert!(ORDERED_RUN.contains("both peers finished"));
        assert!(HALO_RUN.contains("centre cell (10, 6) = 11.118851293085484"));
        assert!(HALO_RUN.contains("240 of 240 cells equal to the bit"));
        assert!(HALO_RUN.contains("180 cells differ"));
        assert!(SCALING_RUN.contains("thread counts [0, 1, 2]"));
        assert!(!SPEEDUP_RUN.contains("\n   4 "));
        // Part two.
        assert!(
            RAYON_2048.contains("serial min 86.14 ms") && RAYON_48.contains("serial min 1.13 ms")
        );
        assert!(MPI_RING.contains("lap 3: token back at rank 0 from rank 3, value 12"));
        assert!(MPI_OVER.contains("lap 3: token back at rank 0 from rank 15, value 48"));
        assert!(MPI_TOO_MANY.contains("prte-rmaps-base:alloc-error"));
        assert!(HELP_MISSING.ends_with(OMPI_VERSION.lines().next().unwrap()));
        assert!(LSCPU.contains("Core(s) per socket:                      8"));
        assert!(BINDINGS.contains("is not bound") && BINDINGS.contains("[hwt:L0]"));
        assert!(UX_SMALL.contains("done") && UX_SENDRECV.contains("MPI_Sendrecv: done"));
        assert!(TWO_MAP.contains("Data for node: laptoptwo") && TWO_MAP.contains("rank: 3 Bound"));
        assert!(ALLOC_ERROR_DOC.starts_with("There are not enough slots"));
        assert!(RAYON_MAIN.contains("par_chunks_mut(n)"));
    }
}
