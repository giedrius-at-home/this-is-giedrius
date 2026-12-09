# Assignments: "Parallel programming" (course id `parallel`)

Eight lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
function name, signature, default and rule yourself against a primary
source of ONE named release, which you look up and name in the lesson:

- Rust's standard library documentation for the toolchain of this
  repository (1.99.1): `std::thread`, `std::sync`, `std::sync::atomic`,
  `std::sync::mpsc`, `std::net`;
- Rayon: the documentation on docs.rs of the newest release (say which)
  and its source and design notes on GitHub (`rayon-rs/rayon`, the
  README files under `rayon-core/src`), at that release's tag;
- the OpenMP API specification (say which version: 5.2 or 6.0, from
  openmp.org) and GCC's libgomp manual for the GCC you ran (15.2 here);
- the MPI standard (say which version: 4.1 or 5.0, from mpi-forum.org),
  and the documentation of ONE implementation at a named release (Open
  MPI or MPICH) for what is the implementation's own (the eager limit,
  `mpirun` flags, the collective algorithms);
- for machines: the system pages of SURF (Snellius), CSC/EuroHPC (LUMI)
  and Forschungszentrum Jülich (JUPITER), and the TOP500 list of a named
  date. Do not give a node count, core count or interconnect from
  memory.

Where an outline and a source disagree, the source wins; say so in your
report.

This is the first course of the stage "Compute at scale". The stage
before it, "Data systems", ended with Spark, Kafka and Delta from the
inside; the Foundation stage gave him what this course stands on, and
you lean on these lessons by name and do not re-teach them:
`rust.threads` (threads, `Mutex`, channels, `Send` and `Sync`),
`rust.atomics` (atomics and memory ordering), `performance.sharing`
(false sharing), `performance.bandwidth` (memory bandwidth and why more
cores stop helping), `performance.scaling` (Amdahl and Gustafson, the
algebra), `performance.measuring` (measuring without fooling yourself),
`linux.networking` (sockets) and, from the stage before,
`query.parallel` (morsels) and `dataflow` (shuffles, stragglers). After
this course he can find and remove a data race, parallelise a loop and
say what speed-up to expect and why he did not get it, explain what a
work-stealing pool does with his closure, write a message-passing
program that cannot deadlock, decompose a grid across processes, and
produce a strong- and a weak-scaling curve that a reviewer would
believe.

He prefers Rust. Shared memory is taught with std threads and Rayon
first, and OpenMP is shown beside it as what the field's C, C++ and
Fortran codes use, so that he can read one. Message passing is taught
with MPI's own vocabulary and its C signatures (he read C in the
lesson `rust.c`), because MPI is what every machine in this course
runs; the code he WRITES in the lab and the build is plain Rust over
`std::net` sockets or processes, and each lesson says what real MPI
does differently (the launcher, communicators, datatypes, the eager
and rendezvous protocols, shared-memory and InfiniBand transports
instead of TCP).

## What can be run on this machine, and what cannot

This server has 2 cores, Rust 1.99.1 (standard library only: Rayon is
NOT in the cargo registry and nothing may be downloaded), GCC 15.2
with libgomp (so a small C program with `-fopenmp` CAN be compiled and
run, with at most 2 threads), and Python 3. There is no MPI of any
kind and none may be installed.

- std-thread Rust and OpenMP C snippets: compile and run them here,
  small and short, and show real output. Anything timed here is on two
  shared cores: a scaling curve from this machine stops at 2 threads
  and the text says so; never extrapolate it.
- Rayon code: written from the documentation and source of the named
  release, and flagged in your report as NOT RUN (it cannot be compiled
  here). Keep to calls the documentation shows plainly. Give the
  commands he runs on his own machine (`cargo add rayon`, `cargo run
  --release`).
- MPI code and `mpirun` output: from the standard and the named
  implementation's documentation, flagged NOT RUN, with the exact
  commands for his machines: on Linux (Debian or Ubuntu: `sudo apt
  install openmpi-bin libopenmpi-dev`; Fedora: the `openmpi` and
  `openmpi-devel` packages and `module load mpi`) and on macOS (`brew
  install open-mpi`); `mpicc`, `mpirun -n 4 ./a.out`. Check the package
  names against the distributions' package pages.
- Never present a number that was not run as measured. A number from a
  figure's model is the model's, and the caption gives its assumptions.

Files are `crates/learn-content/src/parallel/<file>.rs`; lesson ids
are `parallel.<name>` (`Lesson::new("parallel", "<name>", ...)`).

The running example is a heat equation on a plate: a grid of
temperatures, each step replacing every cell by the average of its
four neighbours (a five-point Jacobi stencil), with fixed edges. It is
the build's subject. Use it where it fits (lessons 2, 6 and 8 and the
lab), and another example where it does not (a histogram of the trips
of the stage before, a sum, a word count).

## 1. races.rs · `parallel.races` · prefix `race-` · "Races, and why they are hard to see"

Cover: two threads and one counter: `count += 1` is a load, an add and
a store, and the interleavings that lose an update (enumerate them for
two increments: how many interleavings, how many give 1 instead of 2);
the definition of a data race (two accesses to one location, at least
one a write, not ordered by synchronisation) against a race condition
(a result that depends on timing, possible with no data race at all:
check-then-act on a map behind a lock); what a data race IS in C and
C++ (undefined behaviour: the compiler may assume it does not happen;
the loop that never ends because a flag was hoisted out of it) against
what safe Rust allows (no data races, by `Send` and `Sync`: lean on
`rust.threads`; race conditions, deadlocks and wrong orderings remain
possible); why a race hides: it needs a particular interleaving within
a window of nanoseconds, the probability per run from window and
period, why adding a `println!` makes it vanish, why it appears on the
cluster's 128 cores and not on the laptop, why `-O0` and `-O2` differ;
tools that find them: ThreadSanitizer (what it instruments and
records: vector clocks and shadow memory in one paragraph; the
slow-down and memory cost FROM ITS DOCUMENTATION; how it is switched
on for C with `-fsanitize=thread`, and for Rust only on nightly, which
he is told plainly and not asked to do here), Miri and loom for Rust
by name, with what each explores; the repairs, each with its cost: a
lock (and its contention), an atomic (lean on `rust.atomics`), giving
each thread its own data and combining at the end (the pattern the
rest of the course is built on), a channel. Close on the idea that
shapes the course: share nothing while working, combine at the end.
Run here: a small std-thread Rust program with an `AtomicU64` used
wrongly (a separate `load` and `store`, which is a race condition
without a data race) that loses updates on two cores, and the
`fetch_add` that does not; a C program with a plain `int` counter and
`-fopenmp` or pthreads, its lost updates, and the same under
`-fsanitize=thread` if this GCC supports it on AArch64 (try it; if it
does not link, say so and mark it NOT RUN).
Figures, for example: `race-steps` (two threads, each with load, add,
store; he chooses whose step runs next; the registers and the shared
value at each moment; goals: end with a lost update; end right with a
schedule that interleaves); `race-count` (all interleavings of n
increments by two threads enumerated by the model: how many end at
each final value; goal: the n at which fewer than a tenth of the
schedules are right); `race-window` (a model, labelled as one: a
window of w nanoseconds within a period of p, threads and runs
against the chance of seeing the bug at least once; goal: the runs
needed for a 99 percent chance at a stated window); `race-fix` (the
same counter behind a lock, as an atomic and as two private counters
summed at the end, with the model's cost of each per increment and
the cache line moving between cores: lean on `performance.sharing`;
goal: the fastest correct variant at 8 threads).
Calculations: interleavings of two threads of three steps each (the
binomial); the fraction that lose an update; the chance of at least
one failure in n runs at probability p; the lost updates seen in a
real run as a share.
Next: making a loop parallel without writing a thread.

## 2. dataparallel.rs · `parallel.loops` · prefix `dpar-` · "Data parallelism with Rayon and OpenMP"

Cover: a loop whose iterations do not depend on each other is the
easy and common case: how to tell (no iteration reads what another
writes; a loop-carried dependence and the prefix sum as the standard
counter-example; a reduction as the dependence that can be
reorganised because the operator is associative); the same loop three
ways, side by side: (a) by hand with `std::thread::scope` and
`chunks_mut` (lean on `rust.threads`), (b) Rayon: `par_iter`,
`par_iter_mut`, `par_chunks_mut`, `map`, `sum`, `reduce` with its
identity and why the operator must be associative, `fold` against
`reduce` and what `fold` returns, (c) OpenMP in C: `#pragma omp
parallel for`, `reduction(+:sum)`, `private` and `shared` and the bug
of a variable shared by default; what the Rust compiler refuses that
the C compiler accepts (a closure that mutates a captured sum: quote
the real error text only if you compiled the std-thread equivalent
here and saw it); how the iterations are divided: OpenMP's
`schedule(static)`, `dynamic` and `guided` with their chunk sizes and
defaults FROM THE SPECIFICATION, against Rayon's recursive splitting
(one paragraph; the next lesson explains it) and `with_min_len`; when
each division wins: equal iterations against a triangular loop or
skewed work; floating-point sums: a parallel sum adds in another
order and gives another last digit (lean on `performance.precision`),
and whether the result is the same from run to run (OpenMP static: say
what the specification promises; Rayon: what its documentation says
about `sum` on floats); the number of threads: `OMP_NUM_THREADS`,
`RAYON_NUM_THREADS`, `available_parallelism`, and what happens inside
a container with a CPU limit (lean on `linux.containers`); the cost of
going parallel: a fork-join has a fixed overhead, so a loop of
microseconds gets slower; first-touch placement of memory on a machine
with more than one socket (NUMA) in two paragraphs with the rule
"initialise in parallel what you compute in parallel".
Run here: the stencil's row loop and a sum, with `thread::scope` on 1
and 2 threads (times marked "about, on two shared cores"); the OpenMP
versions with `OMP_NUM_THREADS=1` and `2`, and `schedule(static,1)`
against `schedule(dynamic,1)` printing which thread took which
iteration (`omp_get_thread_num()`): real output. Rayon code: NOT RUN.
Figures, for example: `dpar-deps` (a loop body he chooses from five;
the model draws which iteration reads what another wrote; goals: mark
each body as safe, a reduction, or not parallel as written);
`dpar-schedule` (16 iterations with costs he shapes as flat,
triangular or one heavy; 4 threads; static, static with chunk 1,
dynamic and guided: the time line of each thread and the finish time
by the model; goals: the schedule that is best for the triangle; a
load where static is best); `dpar-reduce` (eight numbers reduced by a
tree he can reshape and an operator he picks: sum of integers, sum of
floats, subtraction, maximum: the result against the serial one;
goals: an operator and tree that give a wrong answer; a float sum that
differs in the last digits); `dpar-overhead` (a model: iterations,
time an iteration and a fixed fork-join cost against speed-up on p
threads; goal: the loop size at which 8 threads break even).
Calculations: chunk boundaries of `schedule(static)` for n and p;
finish time of static against dynamic on a stated triangular load;
break-even size from a stated overhead; the two float sums by hand for
four stated values.
Next: what the pool underneath does with the pieces.

## 3. stealing.rs · `parallel.stealing` · prefix `steal-` · "Work stealing"

Cover: the problem a pool must solve: work that creates work
(recursion: quicksort, a tree walk, `par_iter` splitting a range in
halves), with pieces of unknown size; a single shared queue and why
it is a bottleneck (one lock, one cache line: lean on
`performance.sharing`); work stealing: each worker owns a deque,
pushes and pops its own work at the bottom (newest first, hot in its
cache), and an idle worker steals from the TOP of another's (oldest,
therefore the largest piece of a recursive split); why oldest-first
for the thief is the point; `rayon::join(a, b)`: what it does step by
step FROM RAYON'S SOURCE AND README at the named tag (push b, run a,
then pop b back if nobody stole it, otherwise wait, stealing other
work meanwhile), so a `join` with no idle thief costs little more
than two calls; `scope` and `spawn` by name; how `par_iter` is built
on `join` (the splitter, when it stops splitting, and what a steal
does to that decision: from the source or the documentation, cited);
the Chase-Lev deque by name and its one idea (owner and thieves at
opposite ends, a compare-and-swap only when they meet on the last
item: lean on `rust.atomics`), with the paper in the reading; the
bounds, stated as the theorem with its source (Blumofe and Leiserson:
expected time T1/P + O(T∞), in words: work over workers plus the
critical path) and what "parallelism = T1/T∞" tells him about a
program before running it; what goes wrong: blocking inside a pool
thread (a lock, I/O, a channel `recv`) and why Rayon's documentation
warns about it; a nested pool and oversubscription; tasks too small
(the cutoff and why a sequential base case matters); the same idea
elsewhere, by name with one line each: Tokio's scheduler (async tasks,
lean on `rust.futures`), Go's runtime, Java's ForkJoinPool, OpenMP
tasks (`#pragma omp task`, `taskwait`), Cilk as the origin, Intel
oneTBB.
Run here: a small work-stealing-free comparison he can read: a
recursive sum over `thread::scope` that spawns a thread a level (and
dies of thread count at depth) against one with a cutoff, with thread
counts printed; an OpenMP task version of the same recursion with
`OMP_NUM_THREADS=2`. Rayon `join`: NOT RUN.
Figures, for example: `steal-deques` (four workers with deques; a
recursive task splits when run; he steps the simulation: push, pop,
steal, with every deque drawn; goals: see the first steal take the
largest piece; reach a state where every worker is busy);
`steal-order` (the same workload with thieves stealing oldest against
newest: steals needed and finish time by the model; goal: the policy
with fewer steals, said before running); `steal-dag` (a task graph he
shapes by depth and fan-out: T1, T∞, the parallelism and the bound for
P workers, against the model's simulated time; goals: a graph whose
parallelism is under 2; the P beyond which more workers gain under 5
percent); `steal-cutoff` (a model: recursion with a base-case size and
a stated cost a task: total time on P workers; goal: the cutoff within
5 percent of the best).
Calculations: T1, T∞ and parallelism of a balanced binary recursion of
stated size and leaf cost; the bound for P = 8; tasks created by a
recursion with a stated cutoff; steals in a small trace he follows by
hand.
Next: programs that share no memory at all.

## 4. messages.rs · `parallel.messages` · prefix `rank-` · "Message passing: ranks, sends, receives"

Cover: why another model: a cluster is many machines with no shared
memory (a Snellius or LUMI node count and cores a node FROM THE
SYSTEM'S OWN PAGE, dated), and threads stop at one node; the model:
P processes, each with its own memory and a rank 0..P-1, that
co-operate only by messages; "single program, multiple data": every
rank runs the same program and branches on its rank; MPI as the
standard (a specification, not a library: the Forum, the version you
name, the two free implementations Open MPI and MPICH, and the
vendors' derived from them); the six calls that make a program, with
their C signatures FROM THE STANDARD: `MPI_Init`, `MPI_Comm_size`,
`MPI_Comm_rank`, `MPI_Send`, `MPI_Recv`, `MPI_Finalize`; the
arguments of a send (buffer, count, datatype, destination, tag,
communicator) and of a receive (source, tag, status; the wildcards
`MPI_ANY_SOURCE` and `MPI_ANY_TAG`; the count in the status and
`MPI_Get_count`); matching: a receive takes the first message that
fits its (source, tag, communicator) and the non-overtaking rule
between one pair of ranks, exactly as the standard words it; what
`MPI_Send` promises and does not: it returns when the buffer may be
reused, which may be before the receive (small messages copied:
"eager") or only once the receiver has posted (large: "rendezvous");
the limit between them is the implementation's (name the Open MPI or
MPICH parameter and its default for one transport FROM ITS
DOCUMENTATION, with the release); so a program that works with small
messages hangs with large ones (lesson 7 takes it up); the modes
`MPI_Ssend`, `MPI_Bsend`, `MPI_Rsend` in a sentence each;
non-blocking `MPI_Isend`, `MPI_Irecv`, `MPI_Wait`, `MPI_Waitall` and
what a request is; `MPI_Sendrecv`; the cost of a message: the model
`t = α + β·n` (latency and time a byte), with α and β for a named
interconnect only if you find a source (otherwise give the model with
symbols and a figure's stated choices), and what it means for
grain: one message of a megabyte against a thousand of a kilobyte;
launching: `mpirun -n 4 ./ring`, what the launcher starts and how the
ranks find each other, in a paragraph; Slurm's `srun` by name (the
course "Schedulers" comes later). Then the same in plain Rust, which
is what he writes: ranks as processes or threads joined by
`std::net::TcpStream` or by channels, a length-prefixed frame (lean
on `linux.networking`), a `send(dest, tag, bytes)` and a
`recv(source, tag)` with a queue of unmatched messages, and what this
lacks against MPI (datatypes for heterogeneous machines, communicators
that isolate a library's messages, a transport over shared memory and
InfiniBand with no kernel in the path, the launcher). mpi4py in three
lines, because he is fluent in Python: the lowercase `send` pickles,
the uppercase `Send` takes a buffer.
Run here: a ring in std Rust (threads with channels, then processes
or threads over 127.0.0.1 sockets) passing a token round P ranks:
real output. All MPI and mpi4py code: NOT RUN, with the commands.
Figures, for example: `rank-ring` (P ranks in a ring passing a token;
he steps; each rank's code line and mailbox; goals: the token back at
rank 0; the number of messages for two laps predicted); `rank-match`
(messages in flight with source and tag, and receives he posts with a
source, a tag or wildcards: which message each takes by the standard's
rule; goals: receive in an order other than the sending order, legally;
a receive that can never be matched); `rank-eager` (two ranks, a
message size slider and an eager limit: who blocks where, on a time
line; goals: a size at which `MPI_Send` returns before the receive; a
size at which it waits); `rank-cost` (the model t = α + β·n with
stated α and β: total time to move a megabyte in k messages; goal: the
message size above which the latency term is under 10 percent).
Calculations: time for a stated message under stated α and β; messages
and time for a ring of P ranks; the count a receive reports for a
message of stated bytes and datatype; the frame length of a
length-prefixed message.
Next: operations on all ranks at once.

## 5. collectives.rs · `parallel.collectives` · prefix `coll-` · "Collectives: broadcast, reduce, scatter, gather"

Cover: an operation every rank of a communicator calls together;
`MPI_Bcast`, `MPI_Reduce` (the operators `MPI_SUM`, `MPI_MAX`,
`MPI_MINLOC` and user-defined ones; associative always, commutative
by declaration), `MPI_Allreduce`, `MPI_Scatter` and `MPI_Gather` with
the `v` variants and their counts and displacements, `MPI_Allgather`,
`MPI_Barrier`, with signatures FROM THE STANDARD and a picture of who
holds what before and after; why they exist: the library may use a
better algorithm than a loop of sends: a broadcast down a binomial
tree takes ⌈log2 P⌉ rounds instead of P−1 (derive it: the holders
double each round), a reduction up the same tree; a ring and other
shapes by name, because the course "Distributed training" returns to
all-reduce over a ring against a tree for gradients (say so, do not
teach it here); that the implementation chooses the algorithm by
message size and rank count (name where Open MPI or MPICH documents
its choice, at the release; do not state thresholds you did not read);
what the standard guarantees about a reduction's order and what it
does not (floating-point results may differ between runs or rank
counts unless the implementation takes care: quote the standard's
advice); collectives and the non-overtaking of point-to-point: they
do not mix or match with sends; non-blocking collectives
(`MPI_Ibcast`) by name; the pattern of a whole program: rank 0 reads
the input, broadcasts parameters, scatters data, everyone computes,
reduce or gather the results (and why "rank 0 reads everything" stops
scaling: memory and time on one rank, the serial fraction of
`performance.scaling`; parallel I/O by name); the tie to what he
knows: scatter, compute, gather is map and reduce (lean on
`dataflow`), a `treeAggregate` in Spark is a reduction tree, a shuffle
is an all-to-all (`MPI_Alltoall`).
Run here: a broadcast and a sum reduction over a binomial tree among
P = 8 threads joined by channels in std Rust, printing the round in
which each rank receives: real output, and the linear version for
comparison. MPI code: NOT RUN.
Figures, for example: `coll-tree` (P ranks and a broadcast, linear
against binomial: he steps the rounds and sees who holds the value;
goals: every rank reached at P = 13 in the least rounds; the round
count for P = 1 000 predicted); `coll-reduce` (eight ranks with
values, an operator and a tree against a chain; the partial results
at each step; for floats the two results side by side; goal: values
for which chain and tree differ); `coll-scatter` (an array of n
elements scattered over P ranks with `Scatterv` counts and
displacements he edits; the figure refuses overlaps and gaps or shows
what they do; goals: an even split of 10 over 4 as the usual rule
gives it; a split proportional to stated speeds); `coll-time` (the
model: rounds times (α + β·n) for linear, binomial and a pipelined
chain against P and message size, labelled a model; goal: the P at
which the tree is ten times faster than linear).
Calculations: rounds of a binomial broadcast for stated P; messages
in total for each algorithm; counts and displacements for n over P
with a remainder; time of a broadcast under a stated α and β.
Next: cutting a grid into pieces that talk only at their edges.

## 6. halo.rs · `parallel.halo` · prefix `halo-` · "Domain decomposition and halo exchange"

Cover: the stencil (the running example) reads its four neighbours,
so a rank that owns a block of the grid needs one layer of cells it
does not own: the halo (ghost cells); a step is "exchange halos, then
update the interior", and why the order of those two matters for
Jacobi (two arrays: old and new) against Gauss-Seidel (in place: a
dependence, lean on lesson 2; red-black ordering by name);
decomposition in one dimension (strips) and in two (blocks): the
cells a rank owns, its neighbours, the cells it sends per step;
surface against volume: for an N × N grid on P ranks, strips send
2·N cells per rank and blocks 4·N/√P, and the work is N²/P: compute
the ratio and say when strips are still right (few ranks, and one
contiguous row is one message with no packing); the remainder when P
does not divide N, and who gets it; `MPI_Cart_create`,
`MPI_Cart_shift`, `MPI_Dims_create` and `MPI_PROC_NULL` at a physical
edge FROM THE STANDARD; sending a column, which is not contiguous in
a row-major array: pack it into a buffer or describe it with
`MPI_Type_vector` (count, blocklength, stride); the exchange written
so that it cannot deadlock (`MPI_Sendrecv` in each direction, or all
`Irecv` then all `Isend` then `Waitall`: lesson 7 explains why);
corners, and when a nine-point stencil needs them; wider halos for
wider stencils, and exchanging a halo of width k every k steps as the
trade between messages and recomputation, in a paragraph; what the
halo costs: the model of lesson 4 per neighbour per step against the
update's time a cell, and hence the smallest block worth giving a
rank; the same structure outside stencils, by name: a graph partition
with its cut edges (METIS), particles with their cut-off radius, and
a convolution's border when an image is split across devices; load
balance when cells cost differently, by name. In plain Rust, as he
will write it in the build: each rank owns a `Vec<f64>` with one halo
row above and below, and exchanges rows as frames over the transport
of lesson 4.
Run here: a one-dimensional strip decomposition of a small plate
among 2 and 4 threads with channels in std Rust, with a test that the
result equals the serial solver's bit for bit after k steps (Jacobi
makes that possible: say why), and the bug of updating before
exchanging shown by its wrong numbers. MPI code: NOT RUN.
Figures, for example: `halo-grid` (a 12 × 12 plate cut into strips
or blocks over P he picks: owned cells, halo cells and neighbours of
a rank he selects, counted by the model; goals: a decomposition where
a rank has four neighbours; the one with the fewest cells sent in
total at P = 4); `halo-step` (two ranks and one boundary: he orders
the operations send, receive, update for each rank and runs a step;
the values against the serial ones; goals: a right step; a stale halo
that gives a visibly wrong cell); `halo-surface` (N and P against
cells computed and cells sent per rank, for strips and blocks, and
the ratio; goal: the P at which a strip sends more than 10 percent of
what it computes at stated N); `halo-vector` (a row-major array and a
column to send: he sets count, blocklength and stride of
`MPI_Type_vector` and sees which elements are picked; goals: the right
column; the left halo column of an array with halos).
Calculations: cells owned by rank r for N over P with a remainder;
cells sent per step by strips against blocks at stated N and P; the
communication-to-computation ratio; count, blocklength and stride for
a stated column; the block size at which exchange time equals update
time under stated costs.
Next: the ways such a program hangs, and designs that cannot.

## 7. deadlock.rs · `parallel.deadlock` · prefix `dlock-` · "Deadlock and how to design it out"

Cover: a deadlock is a cycle of waiting; the four conditions (mutual
exclusion, hold and wait, no pre-emption, circular wait: Coffman and
others, 1971) and that removing one is enough; with locks: two locks
taken in opposite orders (lean on `rust.threads`), the wait-for graph
and its cycle, and the designs that remove a condition: one lock
order for the whole program (a rank or an address order), `try_lock`
with back-off (and livelock), holding one lock at a time, giving the
data to one owner thread and talking to it by channel; that Rust's
type system prevents data races and does NOT prevent deadlock, with
`Mutex` poisoning as a different thing; the dining philosophers in
five lines as the standard picture, solved by ordering the forks;
with messages: (a) two ranks that both `MPI_Recv` first: always a
deadlock; (b) two ranks that both `MPI_Send` first: works while the
message is under the eager limit and hangs above it, so it passes the
test and fails in production (lean on lesson 4: `MPI_Send` MAY block;
the standard calls a program that relies on buffering unsafe: quote
the passage); (c) a ring where every rank sends to the right then
receives from the left: the same; the cures and what each costs:
order the operations by parity (even ranks send first, odd receive
first: and what happens to a ring with an odd count), `MPI_Sendrecv`,
non-blocking receives posted first then sends then `MPI_Waitall`,
`MPI_Bsend` with a buffer you size; a wildcard receive and a tag
mismatch as hangs that are not cycles (a receive nobody will ever
match); a collective called by only some ranks; over sockets in Rust
the same thing with the kernel's buffer in the eager limit's place:
two peers that both `write_all` a megabyte before reading block once
both socket buffers are full (lean on `linux.networking`; say what
sets the buffer size and do not give a number you did not read on
this machine from `/proc/sys/net`); finding one: a hung job shows no
error and burns its allocation, so: a time limit, a stack of every
rank (`gdb -p`, `py-spy dump` for Python, a parallel debugger by
name), MPI correctness tools by name (MUST, from RWTH Aachen: check
what it detects on its own page); in Rust `parking_lot`'s
deadlock detector by name and, for his own protocol, a timeout on
every receive in tests; designing it out as the lesson's claim: make
the communication pattern a fixed schedule that you can draw, and
check the drawing for a cycle before writing code.
Run here: two std threads and two mutexes in opposite orders, run
with a timeout so that the hang is observed and the program then
exits by itself (no stray process left: the thread is detached and
the process ends); the socket version on 127.0.0.1 with a message
size under and over what the buffers hold, the size at which it hangs
found by doubling inside a time limit, reported as "on this machine,
with these settings"; the repaired versions.
Figures, for example: `dlock-graph` (threads and locks; he steps each
thread through its acquisitions; the wait-for graph drawn live and a
cycle marked; goals: reach a deadlock; then a lock order under which
no schedule can); `dlock-ranks` (P ranks in a ring with a per-rank
order of send and receive he edits, a message size and an eager
limit: the model runs it and shows who waits for whom; goals: a
program that completes at 1 kB and hangs at 1 MB; an order that
completes at any size for P = 4; the same for P = 5);
`dlock-philosophers` (five philosophers stepped by him or by a
scheduler; goals: the deadlock; no deadlock in 1 000 model steps after
renumbering one fork); `dlock-buffers` (two peers writing then
reading over a pipe with buffers of stated size, byte counts on a
time line; goal: the largest message that completes).
Calculations: the schedules of two threads taking two locks each and
how many deadlock; the largest message two peers can exchange
send-first under stated buffers; rounds of an even-odd exchange on a
ring of P; whether a stated wait-for graph has a cycle.
Next: measuring what all this bought.

## 8. scaling.rs · `parallel.scaling` · prefix `scal-` · "Strong and weak scaling, measured honestly"

Cover: `performance.scaling` gave the algebra (Amdahl, Gustafson);
this lesson is the experiment and the write-up, and it does not
repeat the derivations; the two questions: the same problem on more
cores (strong: speed-up S(p) = T(1)/T(p), efficiency S/p) and a
problem grown with the cores (weak: constant work a core, efficiency
T(1)/T(p)); which one a user of a cluster is asking and why a
proposal for machine time wants both (name where a European call
asks for scaling data only if you find the page: the EuroHPC or SURF
access pages; otherwise say only that allocations ask for evidence of
scaling); designing the experiment: the baseline (the best serial
program, not the parallel program on one core: and say which you
used), problem sizes that fit memory at every p, core counts in
powers of two up to a full node and then whole nodes, pinning threads
and ranks (`OMP_PROC_BIND`, `OMP_PLACES`, `taskset`, `mpirun
--bind-to core`, from the documentation), a warm-up, repetitions and
what to report of them (the minimum or the median with the spread:
lean on `performance.measuring`), timing the solve and saying whether
set-up and I/O are in; what bends the curve, each with how to tell it
from the others: the serial fraction (fit Amdahl's f from two points
and check a third); memory bandwidth (the stencil is bound by it:
speed-up stops at the cores that saturate the channels, lean on
`performance.bandwidth`); communication (grows with the surface, lean
on lesson 6); load imbalance; turbo frequencies falling as cores wake
(the one-core baseline ran at a higher clock: say how to see it);
SMT; NUMA and first touch; noise from other jobs; superlinear
speed-up and its honest cause (the pieces fit a cache) against the
dishonest one (a slow baseline); the Karp-Flatt metric (the
experimentally determined serial fraction e = (1/S − 1/p)/(1 − 1/p),
from the 1990 paper) and how its trend tells overhead from a serial
part; isoefficiency in a paragraph: how fast the problem must grow to
hold efficiency; reporting: the table (p, time, speed-up, efficiency,
e), the plot with the ideal line and log axes and what a log-log plot
hides, the machine, compiler, flags, pinning and date; a checklist of
the ways scaling plots mislead (Bailey's "Twelve ways to fool the
masses", 1991, and Hoefler and Belli's SC15 paper on reporting, in
the reading); cost: core-hours = p × T(p), so efficiency of 50 percent
doubles the bill, and where on the curve to run (the knee, or the
core count that minimises time to solution under a queue: one
paragraph); and energy by name. Machines as examples, FROM THEIR OWN
PAGES and dated: a Snellius node type and LUMI or JUPITER, to say
what "one node" and "the whole machine" mean in cores.
Run here: the serial and the two-thread stencil at three plate sizes
(one inside the cache, one outside it: sizes chosen from this
machine's cache sizes read from `/sys`), five repetitions, as a table
that stops at p = 2 and says that two shared cores cannot show a
curve; this is the model of the table he fills in on his laptops.
Figures, for example: `scal-fit` (measured points he drags or picks
from three stated data sets; the model fits Amdahl's f and shows the
residual and the Karp-Flatt e per point; goals: tell the data set with
a serial part from the one with growing overhead; the f of a stated
set within tolerance); `scal-causes` (a model, labelled: serial
fraction, a bandwidth ceiling in cores, communication a rank and a
turbo drop, each a slider: the strong-scaling curve and its
efficiency; goals: a curve that is superlinear at 4 and under 50
percent at 64; the cause that a stated curve shows); `scal-weak` (work
a core held constant: time against p under the same model, and the
weak efficiency; goal: settings under which weak scaling holds 90
percent to 256 cores while strong falls under 50); `scal-bill`
(core-hours and time to solution against p for a stated job and
curve; goals: the p with the least time; the largest p whose bill is
within 25 percent of the serial one).
Calculations: speed-up and efficiency from a stated table; f from two
points; the Karp-Flatt e for each row and what its trend says;
core-hours at two core counts; the weak efficiency from times.
Next: the lab, where he measures his own machines.

## Lab. lab.rs · `parallel.lab` · "Race, steal, exchange, measure"

(Follow `brief-lab-data.md`.) Material: `learn/labs/parallel/`, a
crate outside the workspace with no dependencies (std only), plus two
small C files for OpenMP, and a README.

Part one, std Rust and the C compiler, every command run here by you
(2 cores) with real output, machine-specific parts neutralised:
(1) `race`: a binary that increments a shared counter from t threads
in three ways (a load and a store of an atomic, `fetch_add`, private
counters summed); he predicts which lose updates, runs each ten
times, and reads the code; (2) the C counter with `-fopenmp` and, if
his compiler supports it, `-fsanitize=thread`: the report's parts
named (if it could not be run here, flagged NOT RUN and written from
the ThreadSanitizer documentation); (3) `stencil`: the plate's solver
serial and with `thread::scope` strips; a checksum that must equal
the serial one; (4) `omp_schedule.c`: static against dynamic, printing
the thread of each iteration; he predicts the pattern for chunk 1;
(5) `ring`: P ranks as threads over 127.0.0.1 sockets passing a
token, then `exchange`: two peers that both write first, with a size
argument: he finds the size at which it hangs (the program has its
own time limit and exits by itself); then the repaired order;
(6) `halo`: the plate cut into strips among ranks over the lab's
sockets, checked against the serial checksum; he swaps exchange and
update and sees the checksum change; (7) a scaling table: the stencil
at 1, 2, 4, … threads up to his cores, three sizes, five repetitions,
into a CSV; he computes speed-up, efficiency and the Karp-Flatt
fraction with the lab's small script or by hand, and says which cause
of lesson 8 his curve shows.

Part two, on his own machines, NOT RUN here (no Rayon in this
machine's registry, no MPI): written from the documentation of named
releases, no output shown that was not seen: (8) the stencil's loop
with Rayon (`cargo add rayon`; `par_chunks_mut`), with
`RAYON_NUM_THREADS` from 1 to his cores, added to the table;
(9) install Open MPI (the Linux and macOS commands of the course's
introduction), compile the given `ring.c` with `mpicc`, run it with
`mpirun -n 4`, then with `--oversubscribe` beyond his cores and say
what that flag changes; (10) the given `unsafe_exchange.c` that both
sends first: find the size at which it hangs and compare with the
eager limit his Open MPI reports (`ompi_info` with the parameter's
name, from the documentation); (11) optional, with two of his
laptops on one network: a hostfile and the same ring across machines,
with what must be true first (the same MPI at the same path, ssh
without a password between them), and what to expect of the latency.
Say in a text step which parts were run when the lab was written and
which were not.
Next: the build.

## Build. build.rs · "A heat solver with a scaling study"

(Follow `brief-build-data.md`.) Starter `learn/builds/heat-solver/`,
reference `learn/builds/.reference/heat-solver/`, build id `heat`.
Standard library only (no Rayon, no MPI binding: neither can be
assumed, and the point is to write what they do), no `unsafe`. A
solver for the heat equation on a plate by Jacobi iteration, serial,
then on threads, then across processes that share nothing and
exchange halos over a transport he writes, with a scaling study. The
map's description says "then across machines with MPI": change it to
say what the build is (message passing he writes himself over
sockets, with the same structure as an MPI code, and an optional last
step that ports the exchange to real MPI on his laptops). About seven
milestones:
1. the serial solver: the grid with its boundary, one Jacobi step,
   the residual, run to a tolerance; tests against a plate whose
   steady state is known in closed form (a linear gradient) and
   against stated values after k steps on a tiny grid;
2. threads: the same step over strips with `thread::scope`, any
   thread count including more threads than rows; bit-for-bit equal
   to the serial solver at every step (tests at 1, 2, 3, 7 threads);
   a parallel residual by reduction, and why its last digits may
   differ unless the order is fixed (the test fixes the rule);
3. decomposition: who owns which rows (and, as a stretch, blocks)
   for N over P with a remainder, neighbours, the halo layout; pure
   functions, tested on many N and P including P > N;
4. a message layer: ranks with `send(dest, tag, bytes)` and
   `recv(source, tag)` with matching by source and tag, the
   non-overtaking rule and a queue of unexpected messages, over a
   trait with two transports: in-memory channels (given in the
   starter for tests, with a mode that makes every send block until
   received, so that an unsafe exchange hangs deterministically and a
   test with a time limit catches it) and TCP on 127.0.0.1 with
   length-prefixed frames;
5. halo exchange and the distributed solver: P ranks, each owning its
   strip, exchange then update, written so that it completes on the
   blocking transport; equal to the serial solver bit for bit after k
   steps at several P;
6. collectives over his layer: a broadcast and a reduction by
   binomial tree (the residual's maximum and the convergence
   decision), with tests that count rounds and messages;
7. the scaling study: a small binary that runs serial, threads and
   ranks at chosen sizes and counts, repeats, and writes the CSV of
   lesson 8 (p, time, speed-up, efficiency, Karp-Flatt); tests check
   the arithmetic on given times, not timings.
Tests are deterministic and do not depend on timing, except the
hang-detecting ones, which use a generous time limit and the
blocking in-memory transport. Sockets bind 127.0.0.1 with port 0. If
the machine has one core the thread tests still pass.
Measures (he predicts first): strong scaling of the threaded solver
at a plate inside the cache and one outside it; weak scaling of the
rank solver; the plate size under which ranks over TCP are slower
than serial; and, optional and on his own machines only, the same
exchange in C with real MPI against his sockets. The reference's
numbers from this 2-core machine may be quoted only as "two shared
cores" and never as a curve.
