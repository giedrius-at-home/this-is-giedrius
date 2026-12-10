# Assignments: "Systems programming in Rust" (course id `rust`)

Ten lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
number and line of code yourself (rustc 1.99 and gcc are on this
machine; compile and run every snippet you show, in a scratch directory
you remove afterwards). Rust code in a lesson is edition 2024.

He has finished "How bits move" and "Fluent Linux" (the shell, files,
processes and signals, system calls, virtual memory, ssh, systemd,
containers, networking, /proc). He writes Python fluently and has read
some Rust; assume the syntax of the Rust book's first chapters, and
teach the model underneath. Compare with Python where it sharpens the
point (reference counting, the GIL, exceptions), briefly.

Files are `crates/learn-content/src/rust/<file>.rs`; lesson ids are
`rust.<name>` (`Lesson::new("rust", "<name>", ...)`).

## 1. ownership.rs · `rust.ownership` · prefix `own-` · "Ownership is a model of memory"

Cover: every value has one owner; a move transfers it and leaves the old
name unusable (what is copied is the 24-byte `String` header, not the
heap bytes); `Copy` against `Clone`; `Drop` at the end of scope, in
reverse order of declaration (RAII: memory, files, locks); borrowing:
any number of `&T` or exactly one `&mut T`, never both, and no reference
outlives its owner; why that one rule removes use-after-free, double
free, iterator invalidation and data races at once; a `Vec` that
reallocates on `push` while a reference points into it (what C++ does,
what Python does instead, what the compiler says: quote the real
E0502 message from a real compile); lifetimes as regions of code,
non-lexical lifetimes, elision, an explicit `'a` on a function that
returns one of two references, `'static`; `&str` against `String`,
`&[T]` against `Vec<T>`; when the tree of ownership is not enough:
`Box`, `Rc`/`Arc` (counts, cycles leak, `Weak`), `RefCell`/`Mutex`
(the borrow rule checked at run time); designing ownership before
writing: who owns the data, who only looks.
Figures, for example: `own-moves` (a short program stepped line by
line: stack slots and heap blocks, moved-from names struck out, drops
freeing; picks for `let b = a`, `a.clone()`, passing to a function,
returning); `own-borrows` (a program's lines with each borrow drawn as
a bar over the lines it lives for; he switches lines on and off or
moves the last use; a small checker computes whether a `&mut` overlaps
another borrow and names the conflicting lines; goals: make it compile
by moving one use; produce the E0502 conflict); `own-vec` (a `Vec` with
length and capacity, a reference into it, `push` until it reallocates:
the old block is freed and the reference dangles, which is what the
borrow rule forbids; capacity doubling and the count of elements
copied); `own-rc` (strong and weak counts as he clones and drops, a
cycle that never reaches zero).
Calculations: bytes copied by a move of a `String` holding 1 MB; heap
allocations and frees in a snippet; capacity and total elements copied
after n pushes with doubling; the strong count at a marked line.
Next: what a value looks like in bytes.

## 2. layout.rs · `rust.layout` · prefix `lay-` · "What a value looks like in bytes"

Cover: `size_of`, `align_of`; alignment and padding; rustc reorders
fields, `#[repr(C)]` does not (a struct of `u8, u32, u16` is 8 bytes in
Rust and 12 in C order: verify by compiling); enums: tag and payload,
the niche (`Option<&T>`, `Option<Box<T>>`, `Option<NonZeroU32>` cost
nothing extra; `Option<u32>` is 8 bytes); thin and fat pointers (`&T`
8 bytes; `&[T]` and `&str` pointer and length, 16; `&dyn Trait` pointer
and vtable, 16); `String` and `Vec<T>` 24 bytes on the stack plus the
heap block; `Box<T>`; zero-sized types; `#[repr(transparent)]`,
`#[repr(align(64))]` (tie to false sharing in the bits course);
`#[repr(packed)]` and why references into it are refused; the stack
(frames, 8 MiB for the main thread by default on Linux, 2 MiB for a
spawned Rust thread, what overflows it) against the heap (an allocator
call, tens of nanoseconds, fragmentation in a sentence); `Vec<Vec<f32>>`
against one flat `Vec<f32>` indexed `i * cols + j` (headers, separate
allocations, pointer chasing: tie to the caches lesson); reading bytes
into values (`u32::from_le_bytes`, why casting a `&[u8]` to a struct
needs no padding and a fixed layout); the ties: a NumPy structured
dtype, an Arrow record batch, a C header.
Figures, for example: `lay-struct` (he orders a struct's fields and
picks `repr(Rust)` or `repr(C)`; the bytes are drawn with padding, the
size and alignment computed; goals: 16 bytes for a given field set in
C order; the order that has no padding); `lay-enum` (an enum's
variants and payloads: where the tag goes, the size, and `Option<T>`
for a pick of `T` showing the niche); `lay-pointers` (thin pointer,
slice, `String`, `Vec`, `Box<dyn Trait>` drawn as stack words with
arrows to heap blocks and a vtable; a pick changes the type; sizes
computed); `lay-stack` (frames pushed by calls, a recursion-depth
slider and a frame-size pick: the depth at which 8 MiB or 2 MiB is
exhausted).
Calculations: sizes of given structs in both representations; how many
of a struct fit a 64-byte line; recursion depth before overflow; bytes
of headers in a 1 000 × 1 000 `Vec<Vec<f32>>` against the flat one.
Next: traits, generics and what they cost.

## 3. traits.rs · `rust.traits` · prefix `trait-` · "Traits, generics and what they cost"

Cover: a trait as a set of methods a type promises; generics with
bounds; monomorphisation (one compiled copy per concrete type: no call
overhead, inlining, larger binaries, longer compiles); `dyn Trait`: the
vtable (drop, size, alignment, the methods), an indirect call that
cannot be inlined (tie to branch prediction), one copy of the code;
which traits can be made into objects, in one paragraph; `impl Trait`
in argument and in return position; associated types (`Iterator::Item`);
iterators: lazy, pulled one element at a time through the whole chain,
compiled to the loop you would have written (check the claim on a small
example's assembly or a timing you call "about"); closures: each has
its own anonymous type holding what it captured, `Fn`, `FnMut`,
`FnOnce`, `move`; `Box<dyn Fn(...)>` when types must be erased; the
standard traits he will derive and bound on (`Debug`, `Clone`, `Copy`,
`PartialEq`, `Eq`, `Hash`, `Ord`, `Default`, `From`/`Into`, `AsRef`,
`Deref`, `Drop`, `Sized`); blanket implementations and the orphan rule;
against Python (every call a dictionary lookup at run time) and C++
(templates and virtual functions) in a few lines.
Figures, for example: `trait-mono` (a generic function and a set of
call sites he switches on: the compiled copies appear, with a count and
an estimate of code size; a toggle makes the parameter `&dyn Trait`:
one copy and a vtable per type); `trait-vtable` (a call through
`&dyn Shape` stepped: the fat pointer, the load of the method's address
from the vtable, the indirect call; a pick of the concrete type);
`trait-iter` (a chain such as `.map().filter().take(2)` over a short
list, pulled one element at a time: which closure runs when, the count
of calls of each; controls change `take` and the list; goals: make
`map` run exactly three times; show that nothing runs without a
consumer); `trait-closure` (what a closure captures by reference, by
mutable reference or by move, the struct the compiler makes of it, and
which of the three traits it implements).
Calculations: the number of copies compiled; `size_of` for
`Box<dyn Trait>` against `Box<T>`; closure calls in a chain; the size
of a closure from its captures.
Next: errors, panics and unwinding.

## 4. errors.rs · `rust.errors` · prefix `err-` · "Errors, panics and unwinding"

Cover: `Option` and `Result` as ordinary enums (tie to the layout
lesson); `?` written out as the `match` it stands for, with the
`From::from` conversion; designing an error type: an enum per library,
`std::error::Error`, `Box<dyn Error>`, the roles of `thiserror` and
`anyhow` in two sentences (named, not taught); combinators (`map`,
`and_then`, `ok_or`, `unwrap_or`, `ok()?`); `unwrap` and `expect`: when
each is honest; a panic: the message, unwinding frame by frame with
every live value's `Drop` run (locks released, files closed), the
thread ends; exit status 101 for the main thread; `JoinHandle::join`
returning `Err` for another thread; a poisoned `Mutex`; a panic while
panicking aborts; `panic = "abort"` in the profile (smaller code, no
cleanup, status 134 = 128 + SIGABRT: tie to the processes lesson);
`catch_unwind` and why a panic must not cross into C; drop order
(locals in reverse, fields in declaration order); `process::exit` runs
no destructors; integer overflow: a panic in a debug build, wrapping in
release, and `checked_`, `wrapping_`, `saturating_`, `overflowing_`
(tie to the bits course); out of memory aborts; against Python's
exceptions (invisible in signatures) and C's `errno` (tie to the
system calls lesson). Verify the exit statuses by running real
programs.
Figures, for example: `err-chain` (three functions calling each other
with `?`; he picks which call fails and with what; the error is drawn
travelling up, converted by `From` at each boundary, and the final
`Result` shown; a toggle replaces a `?` with `unwrap`); `err-unwind`
(a stack of frames holding a file, a `MutexGuard`, a `Vec`: panic at a
chosen depth and step the unwinding; the order of drops, where a
`catch_unwind` stops it, what `panic = "abort"` skips, the exit status;
goals: end with the lock released and status 101; end with status
134); `err-overflow` (`u8` or `i8` arithmetic on two sliders under
debug, release, checked, wrapping, saturating: the result or the panic,
with the bits).
Calculations: the exit status of a given program; the order and number
of drops; `250u8 + 10` in the four modes; `i8::MIN - 1` wrapped.
Next: unsafe Rust and the rules it must keep.

## 5. unsafe_rust.rs · `rust.unsafe` · prefix `unsafe-` · "Unsafe Rust and the rules it must keep"

(`Lesson::new("rust", "unsafe", ...)`.) Cover: `unsafe` grants exactly
five things (dereference a raw pointer, call an unsafe function, touch
a mutable static, implement an unsafe trait, read a union's field) and
switches nothing off; the contract moves from the compiler to you;
undefined behaviour: the list that matters (dangling, unaligned or
out-of-bounds access, reading uninitialised memory, an invalid value
such as a `bool` of 3 or a null reference, breaking the aliasing rule
for `&mut`, a data race) and why it is worse than a crash (the
optimiser assumes it never happens); raw pointers `*const T`/`*mut T`,
`ptr.add(n)` moving `n * size_of::<T>()` bytes, `read`/`write`,
`NonNull`, `MaybeUninit`, `slice::from_raw_parts`; soundness: a safe
function must be impossible to misuse, the module is the boundary, the
invariant is written down (`Vec`: pointer, length ≤ capacity, the first
`len` initialised), every block carries `// SAFETY:`; `split_at_mut` as
the classic; `Send` and `Sync` as unsafe traits in two sentences
(lesson 8 uses them); the detectors: Miri
(`cargo +nightly miri test`), AddressSanitizer; where he will meet
unsafe: FFI to CUDA or BLAS, SIMD intrinsics, allocators and lock-free
structures (the course's build). A true tie: this app's own workspace
sets `unsafe_code = "forbid"` (see the root `Cargo.toml`), so it has
none; the build crates are outside the workspace because they need it.
Figures, for example: `unsafe-vec` (a hand-made vector: a buffer with
pointer, length, capacity; buttons push, pop, `set_len`, read at an
index through the raw pointer; breaking the invariant names the exact
undefined behaviour, such as "reads 4 uninitialised bytes" or "8 bytes
past the allocation"; goals: grow past capacity soundly; produce a
read of uninitialised memory); `unsafe-ptr` (an array of `u32` at an
address: `add`, casts to `*const u8` and `*const u64`; whether a
dereference is in bounds, aligned and initialised, and the bytes it
reads: tie to byte order); `unsafe-alias` (two references or pointers
into one array, a sequence of uses; a small model of the borrow stack
says which use invalidates which; `split_at_mut` gives two live
mutable halves; goals: get two mutable halves with no violation).
Calculations: the address after `p.add(3)` for `*const u32` at
`0x1000`; whether an address is aligned for `u64`; the bytes covered by
`from_raw_parts(p, 4)` of `u16`; the `Layout` for an array of n values.
Next: reading C.

## 6. c.rs · `rust.c` · prefix `c-` · "Reading C"

Cover (gcc is on this machine: compile and run everything): why C:
the kernel's interface, CUDA, MPI, BLAS and Python's extension API are
all C interfaces; a C program for a Rust reader: declarations against
definitions, headers, the preprocessor (`#include`, `#define`, include
guards, `#ifdef`); from source to program: compile each file to an
object, link the objects and libraries; symbols (`nm`), "undefined
reference", static `.a` against shared `.so`, `ldd`,
`LD_LIBRARY_PATH` and the classic "libsomething.so: cannot open shared
object file"; the types (`int` 32 bits and `long` 64 on Linux and
macOS, `size_t`, `<stdint.h>`); pointers and arrays (`a[i]` is
`*(a + i)`, an array passed to a function is a pointer and its length
is lost); strings as bytes ending in NUL (`strlen` walks, a buffer too
small overflows into its neighbour); structs (tie to the layout
lesson); `malloc`/`free` and the four bugs Rust rules out; function
pointers and callbacks with a `void *` for user data; errors by return
value and `errno` (tie to the system calls lesson); undefined
behaviour in C (signed overflow, out of bounds); reading a real
prototype (`ssize_t read(int fd, void *buf, size_t count);`) and a
manual page's synopsis; a Makefile: targets, prerequisites, recipes,
variables, the timestamp rule, `-O2 -g -Wall -I -L -l`; CMake and
`pkg-config` in a sentence each.
Figures, for example: `c-pointers` (a strip of memory with an `int`
array and two pointers; he applies statements from a pick (`p++`,
`*p = 7`, `q = &a[3]`, `q - p`); addresses and values update; a step
out of bounds is flagged as undefined; goals: make `a[2]` hold 9 using
only `p`); `c-string` (a `char buf[8]` beside another variable;
`strcpy` of a chosen string: bytes and the NUL drawn, the overflow
trampling the neighbour, `strlen` counted; goals: the longest string
that fits; make the neighbour change); `c-link` (two source files and
a library with the symbols each defines and needs; press "link": the
symbols resolve or the linker's real error is shown for a missing
definition, a missing `-l`, a duplicate; goals: a clean link);
`c-make` (a small Makefile as a graph with timestamps; he touches a
file and runs `make`: which recipes run, in order; goals: cause
exactly one recompile and the link).
Calculations: the address of `p + 3` for `int *p`; bytes a string
needs; `sizeof` a struct in C; how many recipes run after touching a
header.
Next: calling C from Rust and Rust from C.

## 7. ffi.rs · `rust.ffi` · prefix `ffi-` · "Across the boundary: Rust and C"

Cover (verify with `rustc` and `cc` directly; no crates can be
downloaded): an ABI: how arguments and results travel (integer
arguments in `x0` to `x7` on AArch64, `rdi, rsi, rdx, rcx, r8, r9` on
x86-64 System V: tie to the processor lesson), symbol names and
mangling; declaring C functions in edition 2024
(`unsafe extern "C" { fn ...; }`), `#[link(name = "...")]`; exporting
Rust (`#[unsafe(no_mangle)] pub extern "C" fn`), `crate-type`
`cdylib` and `staticlib`; `#[repr(C)]` (tie to the layout lesson);
type mapping (`c_int`, `c_char`, `usize` and `size_t`, pointers);
strings: `CString`/`CStr` against `String`/`&str` (the copy, the NUL,
the error on an interior NUL); ownership across the boundary: whoever
allocated frees, with the same allocator (`Box::into_raw` and
`Box::from_raw`, `CString::into_raw`); the opaque handle pattern
(`create`, methods taking the pointer, `destroy`) and a safe wrapper
type whose `Drop` calls `destroy`; callbacks (`extern "C" fn` plus
`*mut c_void`); errors as codes; a panic must not unwind into C;
`build.rs`, the `cc` crate, `bindgen` and `cbindgen` in a sentence
each, `-sys` crates; static against dynamic linking (tie to the C
lesson); the Python tie: PyO3 and maturin, how Polars, tokenizers,
pydantic-core and safetensors are Rust under Python, the GIL released
around long Rust calls, a NumPy array handed over as pointer, length
and strides without a copy.
Figures, for example: `ffi-call` (a call `scale(ptr, len, factor)`
stepped across the boundary: which register carries which argument for
a pick of the two ABIs, the return register; a struct by pointer
against by value); `ffi-string` (a Rust `String` (pointer, length,
capacity, no NUL) and the C string made from it: the allocation, the
copy, the NUL; an interior NUL refused; buttons for who frees it and
with what, the outcome named: correct, leak, or undefined behaviour
for a mismatched allocator; goals: a round trip with no leak);
`ffi-handle` (the life of an opaque handle: create, use, destroy,
pressed in any order: use-after-free, double free and leak are each
named when they happen; with the safe wrapper switched on the wrong
orders cannot be pressed; goals: two objects created and destroyed
cleanly).
Calculations: the register of the third integer argument on each ABI;
bytes a `CString` of a given UTF-8 text allocates; the size of a
`repr(C)` struct from its C declaration; allocations in a round trip.
Next: threads, locks and channels.

## 8. threads.rs · `rust.threads` · prefix `thr-` · "Threads, locks and channels"

Cover: `thread::spawn` and `join`, `move` closures and the `'static`
bound, `thread::scope` for borrowing; `Send` and `Sync` stated exactly
(`T: Sync` when `&T: Send`), why `Rc` is not `Send` and `RefCell` not
`Sync`, and that this is how "fearless" is enforced; `Arc<Mutex<T>>`:
the lock owns the data, the guard unlocks on drop, poisoning (tie to
the errors lesson); `RwLock`; a data race (ruled out) against a race
condition and a deadlock (not ruled out); lock ordering; `Condvar` in a
paragraph; channels: `mpsc::channel`, `sync_channel(n)` and
backpressure (tie to the pipe's buffer in the shell lesson), ownership
moving through a channel; what a thread costs (a stack of 2 MiB
reserved, tens of microseconds to start: hence pools; the build writes
one); contention: a counter behind one `Mutex` with eight threads is
slower than one thread (the cache line travels: tie to the bits
course), the critical section as Amdahl's serial fraction; work
stealing and Rayon's `par_iter` in a paragraph; against Python: the
GIL lets one thread run bytecode at a time (free-threaded builds exist
from 3.13), which is why a DataLoader uses processes; threads against
a container's CPU quota (tie to the containers lesson). Quote the real
compiler errors (E0373, E0277 for `Rc`) from real compiles.
Figures, for example: `thr-race` (two threads each doing
`counter += 1` as load, add, store; he steps either thread; with no
synchronisation updates are lost, with a `Mutex` a thread waits, with
an atomic the three steps are one; goals: lose an update so that two
increments leave 1; note in the caption that safe Rust refuses to
compile the unsynchronised version); `thr-deadlock` (two threads, two
locks, each thread's order of acquisition picked; he steps them; the
waits-for graph is drawn and a cycle is named as the deadlock; goals:
reach a deadlock; then finish both by fixing the order);
`thr-channel` (producers, a bounded channel with a capacity slider,
and a consumer, stepped in ticks with rates he sets: the buffer
filling, the sender blocked, throughput settling at the slower side;
goals: a steady state where nobody blocks for long with the smallest
buffer); `thr-pool` (a queue of tasks and a pool-size slider: the
timeline of which worker runs what, the makespan, against a thread per
task with its start cost).
Calculations: the possible final values of a racy counter; speed-up
with a 10% critical section on 8 threads; address space reserved by
1 000 threads; the throughput of a two-stage pipeline.
Next: atomics and memory ordering.

## 9. atomics.rs · `rust.atomics` · prefix `atom-` · "Atomics and memory ordering"

Cover: the atomic types and their operations (`load`, `store`,
`fetch_add`, `swap`, `compare_exchange` and the retry loop,
`compare_exchange_weak`); what the hardware does (x86 `lock`-prefixed
instructions; ARM's exclusive load and store pair, or the single
instructions of the LSE extension, which his server's `atomics` CPU
flag shows); the five orderings and what each promises: `Relaxed` (the
operation is atomic, nothing more), `Release` on a store and `Acquire`
on a load (everything written before the store is visible after the
load: happens-before), `AcqRel`, `SeqCst` (one global order); why it
matters on his machines: x86 is strongly ordered (only a store
followed by a load of another location can be seen out of order),
ARM is weakly ordered, so a wrong `Relaxed` that passes on an Intel
laptop fails on an ARM server or an Apple laptop; the store-buffer
test (two threads each store 1 to their own flag and load the other's:
both can read 0 unless `SeqCst`) and the message-passing test (data
written, then a flag: needs `Release`/`Acquire`); rules of thumb: a
counter that is only reported is `Relaxed`, a flag that publishes data
is `Release`/`Acquire`, `SeqCst` when in doubt; a spin lock from an
`AtomicBool` and `hint::spin_loop`; `Arc`'s count as the standard
library does it (`Relaxed` to increment, `Release` to decrement, an
`Acquire` fence before freeing: read the real source in
`~/.rustup/toolchains/*/lib/rustlib/src` if it is installed); the ABA
problem and why freeing memory is the hard part of lock-free code
(hazard pointers and epochs named only); false sharing between atomics
(tie); the tools: Loom, ThreadSanitizer, Miri; this is the theory of
the build's lock-free queue.
Figures, for example: `atom-cas` (two or three threads incrementing
through a compare-exchange loop, stepped: load, compute, compare and
swap succeeding or failing and retrying; retries counted; goals: make
one compare-exchange fail and still end with the right total);
`atom-buffer` (the store-buffer test: two cores, each with a store
buffer in front of shared memory; he steps stores, flushes and loads;
a pick of ordering, where `SeqCst` drains the buffer before the load;
goals: both threads read 0; show it cannot happen under `SeqCst`);
`atom-publish` (the message-passing test on a model of a weakly
ordered machine: the writer's two stores may become visible in either
order under `Relaxed`; picks for ordering and for x86 or ARM; goals:
make the reader see the flag but stale data; find the weakest
orderings that forbid it); `atom-aba` (a lock-free stack's `pop`
interrupted while another thread pops two nodes and pushes the first
back: the compare-exchange succeeds and the head points at freed
memory; stepped; goals: trigger it).
Calculations: the outcomes of the store-buffer test under each
ordering (three against four); interleavings of two three-step threads
(20); retries in a given schedule; the cost of a contended against an
uncontended `fetch_add` ("about", with the reason).
Next: async, futures and executors.

## 10. futures.rs · `rust.futures` · prefix `async-` · "Async: futures and executors"

Cover: the problem: ten thousand connections that mostly wait; a
thread each (address space, context switches: tie to the processes
lesson) against one thread asking the kernel which sockets are ready
(`epoll`: tie to the system calls lesson); a `Future` is a value with
one method, `poll`, returning `Pending` or `Ready`; an `async fn` is
compiled into a state machine, an enum with a variant per `.await`
holding the variables alive across it (its size is the largest
variant: tie to the layout lesson); futures are lazy: nothing runs
until polled; the executor: a queue of tasks that are ready to be
polled; the `Waker`: how a task that returned `Pending` gets back into
the queue when its socket is ready; scheduling is co-operative: a task
runs until its next `.await`, so a blocking call or a long computation
stalls every task on that thread (`spawn_blocking`, `yield_now`);
`Pin` in two paragraphs (a state may hold a reference into itself, so
it must not move); `Send` and spawned tasks on a multi-threaded
runtime (holding an `Rc` or a `std::sync::MutexGuard` across an
`.await`); Tokio: `spawn`, `join!`, `select!`, cancellation is
dropping the future (and what "cancel safe" means), timeouts, bounded
channels for backpressure; where async belongs (servers, clients of
object stores and databases, anything waiting on many things) and
where it does not (CPU-bound work: threads or Rayon); against Python's
`asyncio` (the same model on one thread) honestly. He writes a tiny
executor in the lab, so show the 30-line `block_on` idea here with
real code that compiles on std alone.
Figures, for example: `async-machine` (an `async fn` with two awaits
drawn as its state machine; he presses "poll" and "the socket is
ready"; each poll returns `Pending` or `Ready` and moves the state;
the variables each state holds and the future's size are shown; goals:
reach `Ready` in the fewest polls; show a poll that changes nothing);
`async-executor` (one executor thread, a ready queue and three tasks
with scripts of compute and wait; stepped in ticks: who runs, who
waits on what; a toggle makes one task block for 50 ms instead of
awaiting; the worst latency is computed; goals: keep every task's
latency under a bound by moving the blocking work off the thread);
`async-memory` (connections slider against a thread each or a task
each: reserved and touched memory, with the sizes as controls; goals:
ten thousand connections under 100 MB); `async-select` (two futures
raced by `select!`: the loser is dropped in its current state; what it
had half done is shown; goals: lose a message, then make the branch
cancel safe).
Calculations: total time of three 100 ms requests awaited in turn
against joined; the fewest polls for a given future; memory for
10 000 threads reserved against touched against tasks; how many
requests queue behind one 50 ms blocking call at 1 000 requests a
second.
Next: the lab, and then the build: an allocator, a thread pool and a
lock-free queue.

## Lab. lab.rs · `rust.lab` · "The compiler as your pair"

(Follow `brief-lab.md`.) Material: `learn/labs/rust/`, a crate outside
the workspace with no dependencies. Exercises he does at the terminal,
each one predicted first: (1) programs that do not compile, to fix by
changing ownership and not by cloning everything (read E0382, E0499,
E0502, E0505, E0597 from real output); (2) a `sizes` binary printing
`size_of` and `align_of` for a list of types he first predicts, and a
struct to shrink by reordering under `repr(C)`; (3) monomorphised
against `dyn`: count the symbols with `nm` and look at the binary
size; (4) a panic while holding a lock and a file: watch the drops,
the poisoned mutex, the exit status, and again with
`panic = "abort"`; (5) a small unsafe function with a bug to find by
reasoning (and under Miri if he installs nightly: optional, say how);
(6) a C file compiled with `cc` and called from Rust through a
`build.rs` that runs `cc` and `ar` by hand, then Rust called from a C
`main`; (7) the lost update, made visible with two threads and
`Relaxed` loads and stores, then fixed three ways and timed; (8) a
bounded channel's backpressure; (9) an executor written by hand in
about 30 lines (`block_on` with a thread-parking waker) polling a
hand-written future that prints each poll. Exercises come as a
`tests/` suite where a test can check them (`cargo test --test e2`),
failing until he has done the work; a `solutions` directory is NOT
shipped, but you must have solved every exercise yourself to prove it
can be done, and say so in the report. On macOS everything works
except where you say otherwise.
Next: the build.

## Build. build.rs · "An allocator, a thread pool and a lock-free queue"

(Follow `brief-build.md`.) Starter `learn/builds/runtime-parts/`,
reference `learn/builds/.reference/runtime-parts/`, build id `runtime`.
Three pieces every runtime has, in one crate with three modules, about
six or seven milestones:
1. a bump (arena) allocator over a fixed buffer: alignment arithmetic,
   exhaustion, reset;
2. a free-list allocator implementing `GlobalAlloc`: splitting,
   coalescing neighbours on free, alignment, never handing out
   overlapping blocks (tests check with patterns written through every
   live block, random-looking sequences from a fixed generator, and
   full reuse after everything is freed);
3. the same allocator installed as `#[global_allocator]` in a test
   binary that then runs ordinary `Vec`/`String`/`HashMap` code;
4. a thread pool: a fixed number of workers, a queue behind a `Mutex`
   and `Condvar`, `execute`, a clean shutdown on drop that finishes
   queued work, a panicking job that does not kill the pool;
5. results from the pool: a scoped `map` or `join` returning values in
   order;
6. a bounded single-producer single-consumer ring buffer with atomics
   only (`Acquire`/`Release`, no lock), with the indices on separate
   cache lines;
7. a bounded multi-producer multi-consumer queue with atomics only
   (per-slot sequence numbers, as in Dmitry Vyukov's design), then the
   pool run on it.
`unsafe` is needed and allowed in this crate; every block carries its
`// SAFETY:` comment in the reference, and the interface documents the
invariants. Tests are deterministic stress tests sized for two shared
cores; the README says how to run them under Miri and ThreadSanitizer
on a machine with nightly, and why Loom would be the next step.
Measures (he predicts first): allocations a second against the system
allocator on a workload the starter provides; tasks a second through
the pool against a thread per task; queue operations a second against
`Mutex<VecDeque>` and `std::sync::mpsc`. The only dependency allowed
is none; use `std::alloc::System` or a static buffer as the backing
memory so that no `libc` is needed.
