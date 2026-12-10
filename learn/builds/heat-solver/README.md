# heat-solver

The build of the course *Parallel programming*: the heat equation on a
plate, solved by Jacobi iteration on one core, on threads, and on ranks
that share nothing and exchange halos over a message layer you write,
with a scaling study a reviewer would believe.

- **The serial solver**: a plate with fixed edges, the five-point
  stencil, the residual, a run to a tolerance.
- **Threads**: the same step over strips of rows with
  `std::thread::scope`, equal to the serial solver to the bit, and a sum
  over the plate that keeps its bits on any number of threads.
- **A decomposition**: who owns which rows by the remainder rule, who is
  whose neighbour, where the halo rows live.
- **A message layer**: ranks with `send(dest, tag, bytes)` and
  `recv(source, tag)`, matching, the non-overtaking rule and a queue of
  unexpected messages, over channels and over TCP with length-prefixed
  frames.
- **The distributed solver**: every rank owns a strip, exchanges its
  halos, then updates, in an order that cannot hang; equal to the
  serial solver to the bit.
- **Collectives**: a broadcast and a reduction down and up a binomial
  tree, and the decision to stop taken by all the ranks together.
- **The study**: serial, threads and ranks (as threads, and as
  processes over TCP) timed at the sizes and counts you choose, written
  as CSV with the speed-up, the efficiency and the Karp-Flatt fraction.

The structure is the one every MPI code has: ranks, tagged messages, a
halo exchange, collectives. The layer underneath is yours, over
`std::net`; what real MPI does differently is set out below, and the
last, optional, step ports the exchange to real MPI.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body you write is a `todo!`. The tests in
`tests/` are the specification. There are no dependencies: threads,
channels and sockets from the standard library are enough, and the
crate forbids `unsafe`.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/heat-solver ~/code/heat-solver
   cd ~/code/heat-solver
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_serial
   ```

3. Open `src/grid.rs` and `tests/m1_serial.rs` side by side, and make
   the tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

Near the top of `src/lib.rs` an `#![allow(…)]` line is there because the
parameters and imports of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. `Rank` and `TcpTransport` come without the
fields they need: a comment says what they must hold, and the fields are
yours to choose. Write private helpers wherever you like; a step of a
row that every solver shares is a good first one.

Two modules are written for you: `src/mem.rs`, the transport over
channels that the tests stand on, and `src/main.rs`, the program that
takes the measurements.

## The rules

- **Write it yourself.** No copying from an MPI library, a stencil code
  or another solver, and no asking an assistant to write the code. Ask
  it to explain an error message or a piece of Rust, the way you would
  ask a colleague. A build you did not write teaches you nothing and is
  worth nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Predict, then measure, and write both down** in the app as you go.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. The serial solver.** `cargo test --test m1_serial`

`Grid`, `step`, `run`, `solve` and `Grid::total`: the plate, one step by
a formula whose order of additions is fixed, the residual, k steps, and
a run to a tolerance, checked against values worked out by hand and a
plate whose steady state is a straight line.

**2. Threads.** `cargo test --test m2_threads`

`step_threads`, `run_threads`, `solve_threads` and `total_threads`: the
step on strips of rows under `thread::scope`, equal to the serial step to
the bit on 1, 2, 3 and 7 threads and with more threads than rows; the
residual as a reduction; a sum whose last digits stay the same because
its grouping is fixed.

**3. Decomposition.** `cargo test --test m3_decomposition`

`split`, `owner` and `strip`: the remainder rule, the owner of a row,
each rank's rows, its neighbours and its halo, on every N up to 40 and P
up to 12, more ranks than rows included. The stretch, `dims` and
`block`, cuts the plate into blocks as `MPI_Dims_create` would:
`cargo test --test m3_decomposition -- --ignored`.

**4. Messages.** `cargo test --test m4_messages`

`Comm`, `to_bytes`, `from_bytes`, `encode_frame`, `read_frame` and
`TcpTransport`: sends and receives that match by source and tag, the
queue of unexpected messages, a send on the blocking transport that
waits for its receiver, and frames over TCP on 127.0.0.1, where two
ranks that both send 16 MiB first, more than the kernel's socket
buffers hold, must both finish.

**5. Halo exchange.** `cargo test --test m5_halo`

`Rank` and `run_ranks`: each rank's strip with fresh halos, the exchange
and then the update, the plate gathered on rank 0, equal to the serial
plate to the bit on 1 to 8 ranks, and an exchange that completes on the
transport where every send blocks.

**6. Collectives.** `cargo test --test m6_collectives`

`rounds`, `broadcast`, `reduce`, `allreduce` and `solve_ranks`: the
binomial tree, its messages and its rounds counted, a reduction whose
operands keep their order, and the ranks stopping together where the
serial solver stops.

**7. The study.** `cargo test --test m7_study`

`min`, `median`, `speedup`, `efficiency`, `karp_flatt`, `time_reps`,
`Row` and `csv`: the arithmetic of a scaling table on given times, and
its CSV character for character.

Run everything at any time with `cargo test`, and the stretch too with
`cargo test -- --include-ignored`. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

## Conventions

The tests compare bits, bytes and text exactly, so these are fixed. Each
is set out in full in the documentation of its module.

- **The plate** is row-major, edges included; the edges never change.
- **A step** computes `0.25 * (up + down + left + right)`, added in that
  order. That order is what lets every solver give the same bits.
- **The residual** is the largest change of an inner cell in a step; a
  run stops after the first step whose residual is below the tolerance.
- **The sum** of a plate is each inner row from the left, then the row
  sums from the top.
- **Strips**: n = q·P + m inner rows, the first m ranks get q + 1, rank
  r starts at r·q + min(r, m); a rank with no rows has no neighbours.
- **A rank's array** is its rows with a halo row above and below; a halo
  another rank fills starts at 0.0.
- **Tags**: a row sent up has tag 1, down 2, a strip gathered 3; the
  collectives use their own tags above 0xFFFF0000.
- **A frame** is a `u32` length of what follows, a `u32` source, a `u32`
  tag and the data, all little-endian; a value is 8 little-endian bytes.
- **The trees** number the ranks from the root; a rank's own partial is
  on the left of the operator.
- **The CSV** has the header
  `scaling,mode,p,rows,cols,steps,reps,min_s,median_s,max_s,speedup,efficiency,karp_flatt`,
  times in seconds with six decimals, the rest with three.

Everything not listed is yours to choose: how the threads divide the
rows, the order of the exchange (as long as it cannot hang), the fields
of `Rank` and `TcpTransport`.

## How the tests are written

**The same bits.** Every parallel solver is compared with the serial
one cell by cell with `f64::to_bits`, after every step or after k steps.
A cell computed from the wrong halo, or by a different order of
additions, fails on the first step.

**No timing, except to catch a hang.** No test looks at a clock's value
or asks for a speed-up, and every test passes on a machine of one core.
The tests that could hang run your code on a thread of their own: every
test that receives or reads a stream, and every world over TCP, its
making included. The exchange runs against the given transport in its
blocking mode, where a send waits until the other rank has taken the
message. They wait 30 seconds, far more than the code needs, and then
fail saying what hangs.
A thread that hangs is left behind, and the test program still ends.
One test does the opposite: it watches two ranks that both send first
for 2 seconds and expects them still to be waiting.

**Rounds carried in the messages.** The collectives' tests wrap the
transport in one that counts (`tests/common`): every message carries the
round of its sender, so the rounds of a tree are counted the same on
every run, however the threads are scheduled.

**Sockets** bind 127.0.0.1 with port 0, so the system picks a free port,
and are shut when their rank is dropped.

**Run them harder.** Safe Rust has no data races, so ThreadSanitizer has
little to find here; what can still go wrong is an order of messages or
a hang that one schedule hides. Run the suite many times, and on one
core, where threads take turns in other orders (Linux):

```bash
for i in $(seq 20); do cargo test -q || break; done
taskset -c 0 cargo test
```

## Where it is simpler than MPI

Each of these is a good paragraph for the write-up. The lessons that
say more are named.

- **The launcher.** `mpirun -n 4 ./heat` (Open MPI 5.0, a layer over its
  runtime PRRTE) or Slurm's `srun` starts the ranks on the machines of
  an allocation, and inside `MPI_Init` they learn how to reach each
  other. Here `heat-study` starts the ranks as processes on one machine
  and passes each the others' addresses on standard input. (*Message
  passing: ranks, sends, receives*.)
- **Communicators.** MPI keeps every message inside a communicator, and
  builds a grid of ranks with `MPI_Cart_create` and their neighbours with
  `MPI_Cart_shift`, with `MPI_PROC_NULL` past an edge. Here there is one
  world, and a neighbour that does not exist is `None`. (*Domain
  decomposition and halo exchange*.)
- **Datatypes.** MPI sends `count` elements of a type such as
  `MPI_DOUBLE`, and gathers a column with `MPI_Type_vector`. Here a
  message is bytes, and a row is packed with `to_bytes`.
- **Eager and rendezvous.** Open MPI sends a small message eagerly and a
  large one only once the receive is posted (64 KiB for TCP in 5.0.8):
  an exchange in which everyone sends first works small and hangs large.
  Here the TCP transport's reader threads take every frame as it comes,
  an eager protocol with no limit, and the in-memory transport has one
  mode of each kind. (*Deadlock and how to design it out*.)
- **Transports.** Within a node MPI moves bytes through shared memory,
  and between nodes over InfiniBand (through UCX in Open MPI 5.0); here
  every message is a TCP frame over loopback, which costs far more.
- **The exchange.** An MPI code writes it with `MPI_Sendrecv`, or posts
  `MPI_Irecv` and `MPI_Isend` and waits, and can overlap it with the
  update of the inner rows. Here it is blocking sends and receives in an
  order you choose.
- **Collectives.** MPI keeps a collective's messages apart from
  point-to-point ones by its own means, and chooses an algorithm by size
  and machine. Here they use tags of their own and always the binomial
  tree. (*Collectives: broadcast, reduce, scatter, gather*.)

## The program

`src/main.rs` comes with the starter and needs no changes: it stands on
your library, and each command works once the milestones it uses pass.
Every mode's plate is checked against the serial solver's, to the bit,
before it is timed. The tests of milestone 2 check that the threaded
solver is right, not that it is fast: a `step_threads` that calls the
serial step passes them. Whether the threads pay is what the
measurements are for. Build it with `--release` for every measurement:

```bash
cargo build --release
alias hs=target/release/heat-study
```

**One run.** The lesson's plate grown to 128 × 128, 50 steps, on two
ranks that are processes joined by TCP:

```bash
hs run --mode tcp --size 128 --p 2 --steps 50
```

The modes are `serial`, `threads`, `ranks` (ranks that are threads
joined by channels) and `tcp` (ranks that are processes of this same
program, joined by TCP on 127.0.0.1).

**Strong scaling.** The same plates on more workers. `--size` takes the
side of square plates, edges included, `--p` the counts, `--modes` the
solvers; each is timed `--reps` times, and the serial solver on each
plate is the baseline:

```bash
hs strong --size 256 --p 1,2,4 --modes threads,ranks,tcp --steps 200 --reps 5 > strong.csv
```

**Weak scaling.** `--rows-per` inner rows for each worker, so the plate
on p workers has `rows-per × p + 2` rows of `--cols` cells; the baseline
is the serial solver on the plate of one worker:

```bash
hs weak --rows-per 256 --cols 1024 --p 1,2,4 --modes ranks,tcp --steps 100 --reps 5 > weak.csv
```

The defaults are small (a 128 × 128 plate, 1 and 2 workers, 50 steps, 3
runs), so that a first run takes seconds. The CSV, one line a solver and
count, after a header:

```
scaling,mode,p,rows,cols,steps,reps,min_s,median_s,max_s,speedup,efficiency,karp_flatt
```

The times are seconds, from the start of the run to the plate gathered
on rank 0 (for `tcp`, measured on rank 0, after a broadcast that starts
every rank); the speed-up and the efficiency are taken from the minimum
against the serial minimum; the Karp-Flatt field is empty for weak
scaling and for one worker. A Karp-Flatt value above 1 means the run on
p workers was slower than the serial one on one core (a speed-up below
1); it is not a serial fraction then, only a sign that the overhead
swamps the work. The table is the one the lesson *Strong and
weak scaling, measured honestly* asks for; plot it as that lesson says,
speed-up on log axes with the ideal drawn, the efficiency under it.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure with `--release` on a machine that is doing nothing else, with
the counts stopping at its physical cores (`lscpu -e` on Linux), pinned
with `taskset -c 0-7` on Linux; on the Mac there is no `taskset`, so run
it plugged in and say so. Note the machine, the compiler and the date.
The course's server has two shared cores: it can run every command, but
it cannot show a curve, so there are no numbers from it here.

**Strong scaling of the threads, inside the cache and outside it.** A
256 × 256 plate is two grids of 512 KiB, which fit in the caches of
most laptops; a 4 096 × 4 096 one is two grids of 128 MiB, which do not.
Predict the speed-up on all your cores for each, from the lesson on
memory bandwidth: a step reads and writes every cell for three additions
and a multiplication.

```bash
taskset -c 0-7 hs strong --size 256 --p 1,2,4,8 --modes threads --steps 2000 --reps 5 > strong-256.csv
taskset -c 0-7 hs strong --size 4096 --p 1,2,4,8 --modes threads --steps 20 --reps 5 > strong-4096.csv
```

**Weak scaling of the ranks.** 256 inner rows a rank of 2 048 cells, as
processes over TCP. Predict the weak efficiency at your largest count
from what one rank sends a step (two rows of 2 048 values, 16 KiB each)
against what it computes.

```bash
taskset -c 0-7 hs weak --rows-per 256 --cols 2048 --p 1,2,4,8 --modes tcp --steps 100 --reps 5 > weak.csv
```

**Where ranks over TCP stop paying.** Four ranks as processes against
the serial solver, on plates from 64 to 2 048 cells a side. Predict the
side below which four ranks are slower than one core, from the cost of
a message over loopback and the time of a cell; then find it.

```bash
taskset -c 0-3 hs strong --size 64,128,256,512,1024,2048 --p 4 --modes tcp --steps 100 --reps 5 > crossover.csv
```

Read each table with the lesson's eye: the minimum and the spread, the
efficiency, and whether the Karp-Flatt fraction stays level (a serial
part) or rises with p (overhead that grows).

## The optional last step: real MPI

Not graded, and not part of the tests: the course's author could not
run it, because the course's server has no MPI. On one of your Linux
laptops, or the Mac, port the halo exchange to C with real MPI, and set
its time beside your `tcp` mode on the same plate.

Install Open MPI (Debian or Ubuntu, Fedora, macOS):

```bash
sudo apt install openmpi-bin libopenmpi-dev
sudo dnf install openmpi openmpi-devel
module load mpi/openmpi-$(uname -m)
brew install open-mpi
```

Write `heat.c`: the same plate, the same strips by the remainder rule,
a strip of `rows + 2` rows a rank, the exchange as the lesson *Domain
decomposition and halo exchange* writes it with `MPI_Cart_create`,
`MPI_Cart_shift` and two calls of `MPI_Sendrecv`, the update in the same
order of additions, and the time on rank 0 from `MPI_Wtime`. Then:

```bash
mpicc -O2 heat.c -o heat
mpirun -n 4 --bind-to core ./heat
```

Check its centre cell against `hs run` at the same size and steps: with
the same order of additions it should be the same to the last digit.
Then compare the time a step takes, and account for the difference
with the list above.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and how to run the study;
- the plate, the step and the exchange, with a drawing of a rank's
  array and its halos;
- why the parallel plates are equal to the serial one to the bit, and
  the one place (a sum) where that needed a rule;
- the three measurements as tables and plots, with your predictions
  beside them, the machine and the number of runs, and the explanation
  of each gap;
- what it does not do that MPI does, and, if you took the last step,
  your C and its times beside your own layer's.

Then enter the repository's address on the build's page in the app.
