# runtime-parts

The build of the course *Systems programming in Rust*: three parts that
every runtime has, written from the standard library alone.

- **Allocators.** An arena that frees everything at once, and a free
  list that splits blocks and joins them again, good enough to be the
  allocator under `Vec`, `String` and `HashMap`.
- **A thread pool.** Workers, a queue, a clean shutdown, and a `map`
  that runs closures which borrow from your stack.
- **Lock-free queues.** A ring for one producer and one consumer, and a
  queue for many of each, with atomics and no lock.

Tokio, Rayon, the allocator behind `Box` and every database engine are
made of parts like these. When you have written them you know what a
`Vec::push` costs when it grows, why a pool beats a thread for each
task, and what "lock-free" does and does not buy.

This folder is the starter. `src/` holds the whole public interface with
its documentation, and every body is a `todo!`. The tests in `tests/`
are the specification. There are no dependencies.

## Start

1. Copy this folder into a new repository of your own. The finished
   build is yours and goes into your portfolio, so it should live in your
   history from the first commit.

   ```bash
   cp -r learn/builds/runtime-parts ~/code/runtime-parts
   cd ~/code/runtime-parts
   git init
   git add .
   git commit -m "The starter"
   ```

2. Run the first milestone's tests. They all fail, each at the `todo!`
   of a function you have yet to write.

   ```bash
   cargo test --test m1_bump
   ```

3. Open `src/alloc.rs` and `tests/m1_bump.rs` side by side, and make the
   tests pass one at a time. To read the interface as pages:

   ```bash
   cargo doc --open
   ```

It needs Rust 1.88 or later (`rustup update`).

## The rules

- **Write it yourself.** No copying from another allocator, pool or
  queue, and no asking an assistant to write the code. Ask it to explain
  an error message or a piece of Rust, the way you would ask a
  colleague. A build you did not write teaches you nothing and is worth
  nothing in a portfolio.
- **The tests are the specification.** Do not change them. When a test
  and your reading of the documentation disagree, read the
  documentation again, then the test's comment.
- **In order.** Each milestone stands on the ones before it.
- **Do not open `.reference`.** The course's repository has a reference
  solution beside this folder. It exists to prove that the tests can
  pass. Reading it before you finish takes away the reason to do this.
- **Measure, and write the numbers down** in the app as you go, with the
  prediction you made first.

## The rule for `unsafe`

This build is where you write `unsafe`, and the course's application
forbids it everywhere else. Here it is allowed under one rule, which is
the rule of the lesson on unsafe Rust:

- every `unsafe` block is as small as it can be, and has a `// SAFETY:`
  comment that says why the operation is sound at that place, in terms
  of something your type always keeps true;
- every `unsafe fn` and `unsafe impl` says what it requires or promises;
- safe code that uses your types must not be able to cause undefined
  behaviour, whatever it does.

`Cargo.toml` makes Clippy refuse a block without its comment. The
comment is not a formality: writing down why a block is sound is how you
find the ones that are not. A reviewer of your repository will read
those comments first.

## The milestones

Each has one test file. A milestone is done when its command passes and
all the earlier ones still do.

**1. A bump allocator.** `cargo test --test m1_bump`

`align_up` and `Bump`, an arena over a buffer it borrows. Allocation
aligns an address and moves a mark; `reset` frees everything. Afterwards
you can do the alignment arithmetic in your head, and you have seen the
borrow checker enforce an allocator's rule: no reset while a value is in
use.

**2. A free list.** `cargo test --test m2_free_list`

`Heap`: first fit, blocks split on allocation and joined with their
free neighbours when they come back. The free list is kept inside the
free memory itself. Afterwards you know what fragmentation is, why
`dealloc` is told the layout, and what an allocator's bookkeeping costs.

**3. The heap under `Vec`.** `cargo test --test m3_global`

`SpinLock`, and `LockedHeap`, which implements `GlobalAlloc` over a
region taken from the system. The tests then run `Vec`, `String`,
`HashMap`, `BTreeMap`, `Box` and several threads on it. Afterwards you
have written a lock from one atomic, and your allocator has served real
programs.

**4. A thread pool.** `cargo test --test m4_pool`

`ThreadPool`: named workers, a queue behind a `Mutex`, sleeping on a
`Condvar`, `wait`, a count of panics, and a `Drop` that finishes the
queue and joins the workers. Afterwards you know the condition-variable
loop by heart, and where a pool's lock must not be held.

**5. Results from the pool.** `cargo test --test m5_map`

`ThreadPool::map`: results in order, from a closure and items that
borrow. One `unsafe` block erases a lifetime, and the rest of the
function exists to make that sound. Afterwards you know what
`thread::scope` guarantees and how.

**6. A ring for two threads.** `cargo test --test m6_spsc`

`CachePadded` and `spsc`: a bounded ring with one producer and one
consumer, two atomic indices, `Acquire` and `Release`. Afterwards you
can say which store publishes which data, for each ordering you chose.

**7. A queue for many threads, and the pool on it.**
`cargo test --test m7_mpmc`

`Mpmc`, after Dmitry Vyukov's bounded queue, and
`ThreadPool::lock_free`, the pool with that queue in place of the locked
one. Afterwards you have written a compare-and-exchange loop that
matters, and met the lost wake-up.

Run everything at any time with `cargo test`. That runs the examples in
the documentation too: among them are programs that must **not** compile,
which is how the starter checks that the borrow checker protects your
arena. Before you commit:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
```

Near the top of `src/lib.rs`, `#![allow(unused_variables)]` is there
because the parameters of a `todo!()` body are unused. Delete it when
the last `todo!` is gone. Until you have written the `Drop` of each
type, Clippy also remarks that the tests drop values that have none.

## Conventions

The tests check exact addresses, sizes and counts, so these are fixed.
Each is set out in full in the documentation of the module.

- **The free list** (`src/alloc.rs`): blocks of 16 bytes, no headers,
  the list kept in the free blocks in order of address, first fit, and
  free neighbours joined at once.
- **The pool** (`src/pool.rs`): workers named `worker-0`, `worker-1` and
  so on; jobs leave the queue in the order they entered; dropping the
  pool finishes the queue.
- **The queues** (`src/queue.rs`): a capacity is rounded up to a power of
  two; a full queue gives the value back, an empty one answers `None`,
  and neither ever blocks.

The fields of every type are yours to choose. Where the starter has a
`PhantomData` field, it is there so that the starter compiles and is
`Send` and `Sync` as the tests ask; the comment beside it says what to do
with it.

## How the tests are written

**Tests that would hang, fail.** Concurrent code that is wrong often
waits for ever. The concurrent tests of milestones 3 to 7 run under
`within` (`tests/common/mod.rs`): a test that has not finished after
its time fails and says what it was waiting for. The tests that run on
your heap in milestone 3 cannot: if one of them hangs, your allocator
has allocated, or panicked, with its lock held. No test depends on how fast
anything runs. Where a test needs to know that two jobs are running at
the same moment, the jobs report and then wait at a `Gate` that the test
opens.

**Some faults are compile errors.** Whether a type is `Send` or `Sync`
is decided by the compiler, so the tests ask the compiler.
`assert_not_impl!` fails to compile, with "type annotations needed",
when a type implements a trait that it must not. The comment above the
line says which promise your type made by mistake.

**The global allocator comes with a switch.** A `#[global_allocator]`
must not panic: unwinding out of one is undefined behaviour, and a
panic with the lock held hangs, because the panic itself allocates. So
`tests/m3_global.rs` installs a switch, calls your allocator directly first (where a mistake
fails as an ordinary test), and only then sends a test's allocations to
your heap. The top of that file explains it. If it still ends in a
segmentation fault or an abort, or hangs, the bug is one that the earlier tests
did not catch. Go back to milestone 2 and to the direct tests at the top
of that file, and run them under Miri if you can (see below).

**Panics on purpose.** Milestones 4, 5 and 7 make jobs panic, and one
test of milestone 3 panics under the lock. Their
messages appear in the output of a failing test, and say so.

**Smaller under Miri.** The counts in the tests shrink when they run
under Miri (`times` in `tests/common/mod.rs`).

## Run them harder

The tests of milestones 6 and 7 can show that a queue is wrong. They
cannot show that it is right. A memory ordering that is too weak may
pass a million runs on an x86 laptop, which orders memory strongly, and
fail on an ARM server. Three tools look closer. None is needed to pass
the milestones. The first two need the nightly toolchain, which is one
command away on your own machine:

```bash
rustup toolchain install nightly --component miri --component rust-src
```

**Miri** interprets your program instead of running it. It checks every
use of a raw pointer and a reference against the aliasing rules, finds
reads of uninitialised memory, use after free and leaks, reports data
races, and emulates part of the weak behaviour the memory model allows,
so that a load may return an older value where your ordering permits
one. It is slow, and
it is the tool that finds what the tests cannot.

```bash
cargo +nightly miri test --test m1_bump
cargo +nightly miri test --test m2_free_list
cargo +nightly miri test --test m3_global
MIRIFLAGS="-Zmiri-many-seeds=0..16" cargo +nightly miri test --test m6_spsc
MIRIFLAGS="-Zmiri-many-seeds=0..16" cargo +nightly miri test --test m7_mpmc
```

`-Zmiri-many-seeds` runs the tests under several different schedules of
the threads.

**ThreadSanitizer** runs the real program with every memory access
instrumented, and reports two threads that access the same memory, at
least one of them writing and not both atomically, with nothing
ordering them. It runs at a fraction of full speed, so it sees
far more interleavings than Miri does. Use the target of your machine:
`aarch64-apple-darwin` on a Mac with Apple silicon,
`aarch64-unknown-linux-gnu` on an ARM Linux server,
`x86_64-unknown-linux-gnu` on an x86 one.

```bash
RUSTFLAGS="-Zsanitizer=thread" cargo +nightly test -Zbuild-std \
    --target aarch64-apple-darwin --test m7_mpmc
```

**Loom** is the next step, and a project of its own. It is a library
that runs a small test under every interleaving, and many of the
reorderings that the memory model allows (not all: its documentation
lists what it leaves out), so a passing test comes close to a proof for
that test's size. It runs on the stable toolchain. It needs your atomics to be Loom's types when it runs,
swapped in with a `cfg`, and it is a dependency, so it belongs in your
repository after the seven milestones pass.

Say in your write-up which of these you ran and what they found.

## What to measure

Record these in the app, on the build's page. Before each one, write
down the number you expect and why. A prediction that was wrong and an
explanation of why is the best paragraph a write-up can have.

Measure on a machine that is doing nothing else, with `--release`, and
note the machine. Each bench repeats its measurement and prints the
best run.

**Allocations a second, against the system's allocator.**

```bash
cargo run --release --example bench_alloc
```

It prints three figures for the same stream of requests: the system's
allocator, your free list and your arena. Predict the order of the
three and roughly the factors between them. Then run it again with far
more blocks alive at once and predict what changes:

```bash
cargo run --release --example bench_alloc -- 2000000 16384
```

Your free list walks one list from its start. The system's allocator
keeps a list for each size and takes the first block of the right one.
The difference between the two runs is the reason real allocators keep
separate lists for separate sizes.

**Tasks a second, against a thread for each task.**

```bash
cargo run --release --example bench_pool
```

The lesson on threads put the start of a thread at tens of
microseconds. Predict the figure for a thread each from that, and the
factor your pool gains. Then predict which of your two pools is faster,
the one with the `Mutex` or the one with the lock-free queue, before the
last line tells you.

**Values a second through your queues, against the standard ones.**

```bash
cargo run --release --example bench_queue
```

Your ring and your `Mpmc`, beside a `Mutex<VecDeque>` and
`std::sync::mpsc::sync_channel`. Predict the order. Then take the
`CachePadded` off the two indices of your ring, so that they share a
cache line, measure again, and put it back: that difference is false
sharing, measured in your own code.

With two cores, a bench with four threads measures the scheduler as much
as the queue. Take the figures for two producers and two consumers on a
machine with at least four cores if you have one, and say which machine
it was.

## Going further

None of this is tested. Each is a good paragraph in the write-up.

- **A program on your heap.** Install it for a whole program, as the
  documentation of `LockedHeap` shows, and run something real on it.
- **Lists by size.** Keep a free list for each size class (16, 32, 48
  bytes and so on) in front of the general one, and measure again.
- **`realloc` in place.** Grow a block into the free block behind it
  instead of copying.
- **A ring that looks less often.** Let each end of the ring keep its
  last reading of the other end's index, and read the real one only when
  the ring looks full or empty. Measure before and after.
- **A pool that does not lock when nobody sleeps.** Count the sleeping
  workers in an atomic, and take the lock in `execute` only when the
  count is not zero. Getting this right is the store-buffer test of the
  lesson on atomics.
- **Workers that help.** Let a thread that waits in `map` run jobs
  itself, so that `map` can be called from inside a job.
- **Work stealing.** A queue for each worker, and idle workers that take
  from the others.

## Publishing

Push the repository when the seven milestones pass, and write its README
for a stranger. Replace this file: it is the course's, and the write-up
should be yours. What a reader wants to find:

- what it is, in two sentences, and a ten-line example of each part;
- the invariant of each `unsafe` part in your own words: the free list,
  `map`'s erased lifetime, the ring's two indices, the queue's turns;
- for the ring and the queue, the ordering of every atomic operation and
  the reason for it;
- which of Miri, ThreadSanitizer and Loom you ran, and what they found;
- your measurements beside your predictions, with the machine they were
  taken on, and the explanation of each surprise;
- what it does not do (the heap never grows, the pool does not steal
  work, `map` must not be nested) and what you would do next.

Then enter the repository's address on the build's page in the app.
