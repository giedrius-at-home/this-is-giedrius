//! The lab: nine exercises at a terminal, with the compiler, the tests and
//! the linker as the reviewers.
//!
//! Its material is the crate under `learn/labs/rust`. Every command in it
//! was run on an Ubuntu server on ARM with rustc 1.99, and the output quoted
//! is that server's, with its names, paths and thread ids made neutral. Every
//! exercise was solved to prove that its test can pass; the solutions are
//! not shipped. No question asks for a figure that depends on the machine.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// The lab's own struct of exercise 2, so that the tests can check the
/// sizes and offsets the lab quotes for it.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../learn/labs/rust/src/e2_record.rs"]
mod e2_record;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

fn lab() -> Lesson {
    let lab = Lesson::new("rust", "lab", "The compiler as your pair", 90)
        .lab()
        .summary("Do nine exercises at a terminal with the compiler, the tests and the linker as your reviewers: settle borrow errors by changing ownership, shrink a struct, count monomorphised copies, watch a panic unwind and abort, repair an unsafe function, cross into C and back, cure a lost update, bound a channel and write an executor.")
        .text(
            "The lessons gave you a model: who owns a value, what it looks like in bytes, what a trait costs, how a panic unwinds, what `unsafe` promises, how Rust and C meet, how threads share, how a future is polled. This lab makes you use the model at a terminal. There are nine exercises, and each time you **predict first**, then run, then explain what you see.

The title is meant literally. In most of the exercises something refuses you: the borrow checker, a test, the linker, a check inside the standard library. Read every refusal to its last line before you change anything. It says which rule was broken and where, and the exercise is to change the program until the rule holds, never to quieten the message.

You need Rust 1.85 or newer and a C compiler with its tools (`cc`, `ar`, `nm`), which Rust needs for linking anyway. Nothing is downloaded. Everything works on the server and on your Mac, except three commands of the third exercise, which its step marks. The output shown here is an ARM server's, with rustc 1.99. Your addresses, thread numbers and times will differ, and the questions ask only for what does not.",
        )
        .task(
            "**Get the lab.** From the root of the repository, copy it out, so that what you change is yours:

```bash
cp -r learn/labs/rust ~/rust-lab
```

```bash
cd ~/rust-lab
```

```bash
cargo build
```

The build ends with a line starting `Finished`. It has already used the C compiler: before it compiled the crate, Cargo compiled and ran `build.rs`, which builds the small C library of the sixth exercise. If the build stops inside `build.rs` because `cc` could not be started, install a C compiler first: `sudo apt install build-essential` on the server, which needs root, or `xcode-select --install` on the Mac. If `cargo` answers that it could not choose a version, `rustup default stable` sets a default toolchain.

Do not run a plain `cargo test`: it compiles every test, and five of them are there to be refused. Each exercise has a test of its own, such as `cargo test --test e2`, which fails until you have done the work. There is no folder of solutions.

`README.md` has a table of the nine exercises. The files in `src/` and `tests/` carry the number of their exercise, and each says at its top what is given and what is yours to write. Read a file before you run it.",
        );
    let lab = ownership_part(lab);
    let lab = values_part(lab);
    let lab = boundary_part(lab);
    concurrency_part(lab).text(
        "**What you can do now**

- Read E0382, E0499, E0502, E0505 and E0597 as two places in conflict, and settle each by changing who owns or who borrows.
- Predict a type's size and alignment, find the padding in a `repr(C)` struct and remove it.
- Count the copies a generic function is compiled to, and say what `dyn` saves and what it costs.
- Say what a panic drops, what it poisons and what status it leaves, with unwinding and with `abort`.
- Check an `unsafe` call against its contract point by point, and say what a debug build checks for you and what it cannot.
- Build a C library from a build script, call it through a safe wrapper, and export a Rust function to a C program.
- Recognise a lost update and cure it three ways, and bound a channel so that a slow consumer holds its producer back.
- Write `block_on`, and count the polls of a task.

Keep the folder. Change a type, a bound or an ordering, and predict again before you run it.

Next: the course's build, an allocator, a thread pool and a lock-free queue, where the unsafe code is yours and the tests are the only reviewer.",
    )
}

/// Exercises 1 and 2: borrow errors, and sizes.
fn ownership_part(lab: Lesson) -> Lesson {
    lab.choice(
        "grows",
        "This Python loop is meant to append the double of every even number in the list:

```python
v = [1, 2, 3, 4]
for x in v:
    if x % 2 == 0:
        v.append(x * 2)
```

It never ends: every number it appends is even, and the loop reaches it later and appends again. Here is the same loop in Rust, where `v` is a `&mut Vec<u32>`:

```rust
for x in v.iter() {
    if x % 2 == 0 {
        v.push(x * 2);
    }
}
```

What happens?",
        &[
            "It compiles, and loops until memory runs out, as in Python",
            "It is refused: the loop holds a shared borrow of the vector from its first line to its last, and `push` needs a mutable one",
            "It compiles, and stops after the four original numbers, because `iter()` took a copy of the vector",
            "It compiles, and panics at run time when `push` moves the buffer",
        ],
        1,
        "It is refused, with E0502. `v.iter()` borrows the vector for as long as the iterator is in use, which is the whole loop, and `push` takes `&mut`. Any number of readers or one writer, never both.

The rule protects something real, and each language shows another face of it. Python's list iterator keeps an index and asks for the length again at every step, so it follows the list as it grows, for ever. A C++ iterator keeps a pointer into the buffer: the `push_back` that has to move the buffer leaves it dangling, and the next step reads freed memory. Rust has no check for this at run time, so nothing would panic. It refuses the program.

In the first exercise you get this message and four of its relatives. Each names two places: where a borrow or a move began, and where the value was then used in a way the borrow forbids. The cure is always to stop the two from overlapping, by changing who owns or who borrows. It is never `.clone()`.",
    )
    .task(
        "**Five refusals.** `tests/e1a.rs` to `tests/e1e.rs` are five small programs, each with a test, and none of them compiles. Take them one at a time:

```bash
cargo test --test e1a
```

```
error[E0382]: borrow of moved value: `batch`
  --> tests/e1a.rs:25:16
   |
20 |     let batch = Batch {
   |         ----- move occurs because `batch` has type `Batch`, which does not implement the `Copy` trait
...
23 |     let sum = total(batch);
   |                     ----- value moved here
24 |     assert_eq!(sum, 12);
25 |     assert_eq!(batch.rows.len(), 3);
   |                ^^^^^^^^^^ value borrowed here after move
```

Read it as a statement about memory. Line 23 gave the batch away, to a function that only wanted to look at it, and line 25 uses a name that owns nothing any more. Under this the compiler offers two ways out. Take the one that changes who owns, and not the one that copies: `Batch` is not `Clone` on purpose, and each file has a second test that fails when `.clone()`, `.to_owned()`, `.to_vec()` or `.to_string()` appears in it.

The other four:

```bash
cargo test --test e1b
```

```bash
cargo test --test e1c
```

```bash
cargo test --test e1d
```

```bash
cargo test --test e1e
```

For each one, before you change a line, say which two lines are in conflict and which of them can give way.

- `e1b`, E0499: two `&mut` into one slice, alive together. The halves do not overlap, but the borrow checker does not reason about index ranges. The message's `help` names the function that does, and the unsafe lesson showed you its inside.
- `e1c`, E0502: the loop of the question. Its `help` offers two ways out. Take the one that makes no second collection.
- `e1d`, E0505: `line` is moved into the log while `method` still borrows from it. Ask what the function needs after the move: a `&str`, or something smaller that can be copied out before it?
- `e1e`, E0597: `seen` keeps references into a `String` that is dropped at the end of every turn of the loop. A borrow cannot outlive its owner, so something must own those strings for as long as `seen` is used. Nothing has to be copied for that: the lowered line is a new `String` already, and it can be cut short (`truncate`) and moved.

You are done when each of the five commands ends with `test result: ok. 2 passed`.",
    )
    .number(
        "record",
        "`Record` is laid out as written, because a C program reads the same file:

```rust
#[repr(C)]
pub struct Record {
    pub live: u8,
    pub offset: u64,
    pub kind: u8,
    pub length: u32,
    pub check: u16,
}
```

What is `size_of::<Record>()`?",
        32.0,
        "bytes",
        "Walk the fields in order. Each starts at the next multiple of its own alignment:

- `live` at 0;
- `offset` at 8, after 7 bytes of padding;
- `kind` at 16;
- `length` at 20, after 3 bytes of padding;
- `check` at 24, ending at 26.

The struct's alignment is that of its largest field, 8, and its size is rounded up to a multiple of it: 6 more bytes, 32 in all. The fields hold 1 + 8 + 1 + 4 + 2 = 16 bytes, so half of the struct is padding.

Ordered from the largest alignment to the smallest (`offset`, `length`, `check`, `live`, `kind`), every field starts where the one before it ended, and the struct takes 16 bytes. Without `repr(C)` rustc does that reordering by itself, which is why you seldom see the waste in pure Rust. A layout that is shared with C, or written to a file, is one you order yourself. For a hundred million records it is the difference between 3.2 GB and 1.6 GB, and between two records and four to a 64-byte cache line.",
    )
    .hint("Each field starts at a multiple of its own alignment, and the whole size is a multiple of the largest alignment.")
    .task(
        "**Sizes on paper, then on the machine.** Open `src/bin/sizes.rs` and read the list of types in `main`. Before you run it, write down the size and the alignment you expect on every line. Take most care over `(u8, u32)`, `[u16; 3]`, `()`, `&[u8]`, `Box<dyn Debug>`, `Vec<u64>`, `Option<u32>`, `Option<NonZeroU32>`, `Option<Box<u8>>` and `Option<String>`.

```bash
cargo run --bin sizes
```

On a 64-bit machine the middle of the output is this:

```
-- pointers
&u8                    size  8   align 8
&[u8]                  size 16   align 8
&str                   size 16   align 8
&dyn Debug             size 16   align 8
Box<u8>                size  8   align 8
Box<[u8]>              size 16   align 8
Box<dyn Debug>         size 16   align 8
-- owners of a heap block
String                 size 24   align 8
Vec<u8>                size 24   align 8
Vec<u64>               size 24   align 8
-- Option, with and without a niche
Option<u8>             size  2   align 1
Option<u32>            size  8   align 4
Option<NonZeroU32>     size  4   align 4
Option<&u8>            size  8   align 8
Option<Box<u8>>        size  8   align 8
Option<String>         size 24   align 8
```

Check each line against your paper, and explain every one you had wrong before you go on.

- A reference to a slice, a `str` or a `dyn` is two words: the address and a length, or the address and a vtable. A `Box` follows the same rule.
- `Vec<u64>` is 24 bytes, as `Vec<u8>` is: the three words do not depend on what the heap block holds.
- `Option<u32>` needs a tag beside the number and is 8 bytes. `Option<NonZeroU32>`, `Option<&u8>` and `Option<Box<u8>>` keep `None` in a value the payload can never have, and cost nothing. So does `Option<String>`: a capacity can never be more than `isize::MAX`, today's standard library tells the compiler so, and `None` is kept among the capacities that cannot be. (The non-null pointer would do by itself; the capacity has room for many more, so even `Option<Option<String>>` is 24 bytes.)
- `AsWritten` and `Reordered`, further down, have the same three fields. The first is `repr(C)` and takes 12 bytes. The second was reordered by the compiler and takes 8.

The last lines are the `Record` of the question, with the offset of each field:

```
Record                 size 32   align 8
   offsets: live 0, offset 8, kind 16, length 20, check 24
   the fields hold 16 bytes, so 16 are padding
```

Now shrink it. In `src/e2_record.rs` keep `#[repr(C)]`, keep every field and its type, and change only the order, until this passes:

```bash
cargo test --test e2
```

Run `sizes` once more and read the new offsets: each field starts where the one before it ends.",
    )
}

/// Exercises 3 to 5: generics against `dyn`, a panic, an unsafe function.
fn values_part(lab: Lesson) -> Lesson {
    lab.choice(
        "inlined",
        "`src/bin/mono.rs` has a generic `tabulate<S: Shape>(shapes: &[S])` and calls it with slices of `Circle`, `Square`, `Rect` and `Triangle`. You will turn `src/bin/dynamic.rs` into the same program with `tabulate(shapes: &[&dyn Shape])`. Both are built with `--release`, and `tabulate` is marked `#[inline(never)]` in both.

`nm` lists the functions a program contains. The eight small methods of the shapes, `area` and `name` for each of the four types, are in the list of one of the two programs and missing from the other's. Which, and why?",
        &[
            "They are in `dynamic`: a call through a vtable needs the address of a real function, so they cannot be inlined away",
            "They are in `mono`: each of the four copies of `tabulate` brings its own methods",
            "They are in `mono`: generic code is never inlined",
            "They are in `dynamic`: `dyn` switches the optimiser off",
        ],
        0,
        "In `mono` the compiler makes four copies of `tabulate`, one for each type. Inside the copy for `Circle` it knows that `shape.area()` is `Circle`'s `area`, a handful of instructions, and it pastes them in where the call was. Nothing is left that needs a function named `area`, and `nm` lists none. That is the speed of generics: the call costs nothing because there is no call.

In `dynamic` there is one `tabulate` for all four types. It reads the method's address from the vtable while the program runs, and an address has to lead to a real function. So the eight methods are there, each a few instructions long, beside four vtables of 40 bytes: drop, size, alignment, `area`, `name`.

The optimiser works as hard on `dynamic` as on `mono`. It has less to work with, because the type is not known until the program runs. You are about to count the rest: four copies of `tabulate` in `mono`, one in `dynamic`.",
    )
    .task(
        "**Count the copies.** Read `src/e3_shapes.rs` and `src/bin/mono.rs`. Build everything optimised and run the generic program:

```bash
cargo build --release
```

```bash
./target/release/mono
```

Now ask the program for its symbols. `nm` prints one line for each, and `grep -c` counts the lines that mention `tabulate`:

```bash
nm target/release/mono | grep -c tabulate
```

`4`: five calls, four types, four copies. The same lines with the names made readable (`-C`) and each function's size in decimal (`-S -t d`):

```bash
nm -C -S -t d target/release/mono | grep tabulate
```

```
0000000000035944 0000000000000164 t mono::tabulate::<rust_lab::e3_shapes::Rect>
0000000000036108 0000000000000284 t mono::tabulate::<rust_lab::e3_shapes::Circle>
0000000000036392 0000000000000232 t mono::tabulate::<rust_lab::e3_shapes::Square>
0000000000036624 0000000000000172 t mono::tabulate::<rust_lab::e3_shapes::Triangle>
```

The second column is the size: 164 + 284 + 232 + 172 = 852 bytes for the four. (A program on macOS does not record the size of a function, so do this command on the server, and the `nm` and `size` commands further down as well. The count above works on both.)

Now write the other program. `src/bin/dynamic.rs` is a copy of `mono.rs`. Change its `tabulate` to take `&[&dyn Shape]`, and its calls to pass such slices, for example `tabulate(&[&circles[0], &circles[1]])`. The test counts the copies in both programs with `nm`, and compares what the two print:

```bash
cargo test --test e3
```

When it passes, build again and look:

```bash
cargo build --release
```

```bash
nm -C -S -t d target/release/dynamic | grep -e tabulate -e e3_shapes
```

```
0000000000036520 0000000000000288 t dynamic::tabulate
0000000000036808 0000000000000024 t <rust_lab::e3_shapes::Circle as rust_lab::e3_shapes::Shape>::area
0000000000036832 0000000000000016 t <rust_lab::e3_shapes::Circle as rust_lab::e3_shapes::Shape>::name
0000000000036848 0000000000000012 t <rust_lab::e3_shapes::Rect as rust_lab::e3_shapes::Shape>::area
0000000000036860 0000000000000016 t <rust_lab::e3_shapes::Rect as rust_lab::e3_shapes::Shape>::name
0000000000036876 0000000000000020 t <rust_lab::e3_shapes::Triangle as rust_lab::e3_shapes::Shape>::area
0000000000036896 0000000000000016 t <rust_lab::e3_shapes::Triangle as rust_lab::e3_shapes::Shape>::name
0000000000036932 0000000000000012 t <rust_lab::e3_shapes::Square as rust_lab::e3_shapes::Shape>::area
0000000000036944 0000000000000016 t <rust_lab::e3_shapes::Square as rust_lab::e3_shapes::Shape>::name
```

One copy of 288 bytes, and the eight methods of the question, 132 bytes between them. Run the same command on `mono` and no method is listed: they were inlined into the four copies. The whole programs:

```bash
size target/release/mono target/release/dynamic
```

```
   text    data     bss     dec     hex filename
 318633   11984     248  330865   50c71 target/release/mono
 318497   12144     248  330889   50c89 target/release/dynamic
```

`text` is everything read-only: `dynamic` has 336 bytes less code and 192 bytes more relocations, the instructions to the loader that fill in the vtables' addresses, 136 bytes less in all. `data` holds the vtables themselves: 160 bytes more, four tables of 40. For a function this small and four types the two ways cost the same, in a program whose 320 KB are nearly all standard library. These are one server's figures; yours will be near them and not equal.

The saving grows with the function and with the number of types. A generic function of 2 KB used with 50 types is 100 KB of code and 50 passes through the optimiser. Behind `dyn` it is 2 KB and one pass. The price is on the other side: an indirect call for every method, and the inlining that `mono` got for nothing.",
    )
    .multi(
        "unwound",
        "A worker thread locks a shared `Mutex`, then opens a log through a `BufWriter`, writes two lines to it and panics. The main thread joins the worker and then returns from `main` without touching the mutex. The build is an ordinary one, in which a panic unwinds. Which of these hold?",
        &[
            "The writer is dropped before the guard, and its two lines reach the file",
            "`join` returns `Err`, and the process exits with status 0",
            "The mutex stays locked for good, since the thread that held it is gone",
            "A later `lock()` on that mutex returns `Err`",
            "The process exits with status 101",
        ],
        &[0, 1, 3],
        r#"A panic unwinds the worker's stack and drops what lived there, the last declared first: the writer, whose `Drop` writes out its buffer, and then the guard, whose `Drop` unlocks. So the lines are in the file and the lock is free. It is free and marked: a guard dropped during a panic **poisons** the mutex, and every later `lock()` returns `Err(PoisonError)`, a warning that the data may have been left half changed.

The panic ended one thread. `join` hands it to `main` as an `Err`, and the exit status is whatever `main` does next: 0 if it returns, and 101 only if the main thread panics as well, for instance by calling `unwrap()` on the poisoned lock.

With `panic = "abort"` in the profile none of this happens. Nothing is dropped, the two lines die in the writer's buffer, `join` never returns, and the whole process ends on SIGABRT with status 134. You will see both."#,
    )
    .task(
        r#"**A panic with a lock and a file in hand.** Read `src/bin/unwind.rs`. Build it, and run the program itself: `cargo run` would put its own status in the way.

```bash
cargo build --bin unwind
```

```bash
./target/debug/unwind
```

```
thread 'worker' (41250) panicked at src/bin/unwind.rs:48:25:
step 3 failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
  drop: last (declared after the file)
  drop: first (declared before the lock)
main: join returned Err, the worker panicked

thread 'main' (41249) panicked at src/bin/unwind.rs:63:29:
called `Result::unwrap()` on an `Err` value: PoisonError { .. }
```

```bash
echo $?
```

`101`. There were two panics. The worker's unwound: `last` was dropped before `first`, the reverse of their declaration, and between those two lines, without a word, went the writer and the guard. The second panic is `main`'s own, from `unwrap()` on the poisoned lock, and it is the one that made the status 101.

```bash
cat unwind.log
```

Both lines are there. Dropping the writer wrote them out.

Now the work. The worker finished two steps before it failed, and they are still in the vector inside the mutex. Change the marked line of `main` so that it takes the data out of the poisoned lock (a `PoisonError` carries the guard, and `into_inner()` hands it over), prints the steps and ends with status 0. The test runs your program and checks its output, its status and the log:

```bash
cargo test --test e4
```

Then the same program built with a profile in which a panic aborts. `Cargo.toml` defines it under `[profile.abort]`.

```bash
cargo build --profile abort --bin unwind
```

Run this one **once**: it ends on a signal, and a machine that collects crash reports files one for each run.

```bash
./target/abort/unwind
```

```
thread 'worker' (41300) panicked at src/bin/unwind.rs:48:25:
step 3 failed
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
Aborted (core dumped)
```

```bash
echo $?
```

`134`, which is 128 + 6, the number of SIGABRT. No `drop:` line and no line from `main`: `join` never returned, because the process ended inside the worker's panic. (The Mac's shell words the last line differently and shows the same status.)

```bash
wc -c unwind.log
```

`0 unwind.log`. The file was created and is empty: the two lines were in the `BufWriter`, in the process's own memory, and went with it.

```bash
rm unwind.log
```"#,
    )
    .number(
        "claimed",
        "A function is given `bytes: &[u8]`, twelve bytes long, and wants to see them as `u32`s without copying them:

```rust
let first = bytes.as_ptr().cast::<u32>();
unsafe { slice::from_raw_parts(first, bytes.len()) }
```

How many bytes **beyond the end of the buffer** does the returned slice claim?",
        36.0,
        "bytes",
        "The second argument of `from_raw_parts` counts values, not bytes. Twelve `u32`s are 12 × 4 = 48 bytes and the buffer has 12, so the slice claims 36 bytes that belong to something else or to nothing. The right count is 12 / 4 = 3.

That breaks one point of the call's contract: the pointer must be valid for `len × size_of::<T>()` bytes inside one allocation. Go through the other points in the same way and a second fault turns up. The pointer must be **aligned** for `u32`, a multiple of 4, and a `&[u8]` may start at any address. There is a third thing the function has to decide: what to answer for 14 bytes, which are three `u32`s and two bytes over.

None of these needs a crash to count. Making the reference is undefined behaviour already, whether or not anyone reads through it. So the exercise's test can show each fault without reading a byte that is not the buffer's: it looks only at the length and the address of what comes back.",
    )
    .hint("The length given to `from_raw_parts` is a number of `u32`s. How many bytes is that, and how many does the buffer have?")
    .task(
        "**Find the fault by reasoning.** Read `src/e5_view.rs`: the function of the question, as a zero-copy reader of a binary file would want it. Open the documentation of `std::slice::from_raw_parts`, and copy the points of its Safety section as comments above the `unsafe` block. Mark each one: guaranteed because `bytes` is a live `&[u8]`, or not guaranteed. Only then run the test, optimised first:

```bash
cargo test --release --test e5
```

```
---- bytes_at_an_odd_address_are_refused stdout ----
a u32 may not start at an address that is not a multiple of 4

---- four_bytes_make_one_u32 stdout ----
assertion `left == right` failed: a u32 takes four of the bytes, not one
  left: 16
 right: 4

---- left_over_bytes_are_refused stdout ----
14 bytes are three u32s and two bytes over
```

Three tests fail (their messages are shortened here), one for each thing you should have found: the length, the odd address, the two bytes over. Now the ordinary debug build, **once**:

```bash
cargo test --test e5
```

```
thread 'bytes_at_an_odd_address_are_refused' (41420) panicked at src/e5_view.rs:24:19:
unsafe precondition(s) violated: slice::from_raw_parts requires the pointer to be aligned and non-null, and the total size of the slice not to exceed `isize::MAX`

This indicates a bug in the program. This Undefined Behavior check is optional, and cannot be relied on for safety.
thread caused non-unwinding panic. aborting.
```

This time there is no test report at all: the process was aborted, signal 6 again, at the call itself. A debug build of your code carries a check of that precondition, as the unsafe lesson said. Look at what it caught and what it did not. The misaligned pointer: yes. The slice four times too long: no, because nothing at run time knows how long the buffer behind a raw pointer is. The release build has no check, and there the same call returned a slice and carried on.

Now make the function sound. It returns `None` when the address is not a multiple of 4 (`first.is_aligned()` tells you) or when the length is not a multiple of 4, and otherwise a slice of `bytes.len() / 4` values. Then write the `// SAFETY:` comment, with one clause for each point of your list. Both builds must pass:

```bash
cargo test --test e5
```

```bash
cargo test --release --test e5
```

The standard library has this function already: `bytes.align_to::<u32>()` returns the bytes before the first aligned address, the aligned middle as a `&[u32]`, and the bytes left over. It is `unsafe` as well, because for most types not every bit pattern is a valid value: think of a `bool` of 3. For `u32` every pattern is one.

Optional: Miri, which needs the nightly toolchain and a download.

```bash
rustup toolchain install nightly
```

```bash
rustup +nightly component add miri
```

```bash
cargo +nightly miri test --test e5
```

Miri interprets the tests one operation at a time and checks each against the rules. Its rules include ones a debug build cannot check, such as a slice that reaches past the end of its buffer. On your repaired function it has nothing to report.",
    )
}

/// Exercise 6: C from Rust, and Rust from C.
fn boundary_part(lab: Lesson) -> Lesson {
    lab.choice(
        "rerun",
        "`build.rs` compiles `ffi/stats.c` with `cc`, puts the object into a static library with `ar`, and prints these four lines for Cargo to read:

```
cargo::rustc-link-search=native=<the folder libstats.a is in>
cargo::rustc-link-lib=static=stats
cargo::rerun-if-changed=ffi/stats.c
cargo::rerun-if-changed=ffi/stats.h
```

You change one line of `src/bin/sizes.rs` and run `cargo build`. Is the C library compiled again?",
        &[
            "No: Cargo runs the script again only when it or one of the two files it named has changed",
            "Yes: Cargo runs a build script before every build",
            "Yes: a change to any file of the package runs the script again",
            "No: a build script runs once, and never again until `cargo clean`",
        ],
        0,
        "Cargo keeps what the script printed and uses it again. `rerun-if-changed` is the timestamp rule of a Makefile: the script is the recipe, the two C files are its prerequisites, and it runs when one of them is newer than its last run.

The third answer is what Cargo does for a script that names no file at all: then any change in the package runs it again, which is safe and slow. The last one fails the other way: edit `stats.c` and the library has to be rebuilt, and it is.

The first two lines are the link, the `-L` and `-l` of the Reading C lesson. `static=stats` means `libstats.a`, and the linker takes from that archive what the Rust code calls. The `cc` crate does these same three steps and knows every platform's compiler and flags, which is why real crates use it and do not write the script by hand. This lab's crate may have no dependencies, so it does.",
    )
    .task(
        r#"**Across the boundary, both ways.** Read `ffi/stats.h`, `ffi/stats.c` and `build.rs`: a library, and the script that built it when you first ran `cargo build`. Make the script run again and watch it:

```bash
touch ffi/stats.c
```

```bash
cargo build -vv 2>&1 | grep '^\[rust-lab'
```

```
[rust-lab 0.1.0] build.rs runs: "cc" "-c" "-O2" "-Wall" "-fPIC" "ffi/stats.c" "-o" "/home/you/rust-lab/target/debug/build/rust-lab-26a2a1ee6d7925d9/out/stats.o"
[rust-lab 0.1.0] build.rs runs: "ar" "rcs" "/home/you/rust-lab/target/debug/build/rust-lab-26a2a1ee6d7925d9/out/libstats.a" "/home/you/rust-lab/target/debug/build/rust-lab-26a2a1ee6d7925d9/out/stats.o"
[rust-lab 0.1.0] cargo::rustc-link-search=native=/home/you/rust-lab/target/debug/build/rust-lab-26a2a1ee6d7925d9/out
[rust-lab 0.1.0] cargo::rustc-link-lib=static=stats
[rust-lab 0.1.0] cargo::rerun-if-changed=ffi/stats.c
[rust-lab 0.1.0] cargo::rerun-if-changed=ffi/stats.h
```

Run the `cargo build` line a second time, with no `touch` before it, and it prints nothing: the script did not run. That is the question's answer. The library it made:

```bash
nm target/debug/build/rust-lab-*/out/libstats.a
```

```
stats.o:
000000000000002c T stats_range
0000000000000000 T stats_sum
```

Two functions, defined (`T`), under the names the C source gave them: C does not mangle. (On macOS each name has an underscore in front.)

Now the Rust side. `src/e6_stats.rs` declares `stats_sum` in an `unsafe extern "C"` block and wraps it in a safe function `sum`. Nothing compares that declaration with the header: it is your promise. Do the same for the second function. Add `stats_range` to the block with the types `ffi/stats.h` gives it (`size_t` is `usize`, `int` is `std::ffi::c_int`, and an `int32_t *` that C writes through is `*mut i32`). Then write `range` so that an empty slice gives `None` and no caller can misuse it, with its `// SAFETY:` comment.

```bash
cargo test --test e6
```

The other direction. `ffi/export.rs` is a Rust function for a C program, and `ffi/main.c` is the program. Neither belongs to the crate. You build them by hand:

```bash
rustc --edition 2024 -O -C panic=abort --crate-type staticlib ffi/export.rs -o target/libexport.a
```

```bash
cc ffi/main.c target/libexport.a -o target/from_c
```

```
/usr/bin/aarch64-linux-gnu-ld.bfd: /tmp/ccAbCdEf.o: in function `main':
main.c:(.text+0x24): undefined reference to `lab_fnv1a'
collect2: error: ld returned 1 exit status
```

You met this error in the Reading C lesson. (The Mac's linker words it differently and means the same.) Ask the library what it has:

```bash
nm target/libexport.a | grep fnv
```

Nothing. The function is not in the library at all: nothing marked it as something a C program may call, so rustc left it out. Repair the first line of the function in `ffi/export.rs`. Two things are missing: one keeps the name as written, the other fixes how the arguments travel. Then run the `rustc` line and the `nm` line again:

```
0000000000000000 T lab_fnv1a
```

Run the `cc` line again, and then the program:

```bash
./target/from_c
```

```
fnv1a("foobar") = bf9cf968
```

`bf9cf968` is the published FNV-1a hash of that word, so a C `main` called Rust and got the right answer. Look at the two files with `ls -l target/libexport.a target/from_c`. The library is about 24 MB, because it carries Rust's standard library. The program is about 70 KB: the linker took the one function and what it needs.

If the linker on your machine complains of other missing names, ask rustc which system libraries a static library wants: add `--print native-static-libs` to the `rustc` line, and add what it prints to the end of the `cc` line. `-C panic=abort` says for the whole library what happens anyway at the edge of an `extern "C"` function: a panic cannot cross into C, and the process aborts."#,
    )
}

/// Exercises 7 to 9: a lost update, a bounded channel, an executor.
fn concurrency_part(lab: Lesson) -> Lesson {
    lab.number(
        "overwritten",
        "Two threads share an `AtomicU64`, and each runs this two million times:

```rust
let seen = count.load(Relaxed);
count.store(seen + 1, Relaxed);
```

At one moment the counter holds 41, and thread A loads it. Before A stores, thread B runs a thousand turns of its loop. Then A stores. What does the counter hold now?",
        42.0,
        "",
        "B's thousand turns took the counter from 41 to 1 041. A knows nothing of that. It holds 41 in a register, adds one and stores 42. One store wipes out a thousand increments: of the 1 001 made, one is left.

So a lost update does not mean one increment lost for each collision. How much goes depends on how long a thread sits between its load and its store, which is why the loss you are about to see is large and changes from run to run.

Each load and each store is atomic, so the program has no data race and safe Rust compiles it without a word. It is a race condition, a fault of logic, in the threads lesson's terms. The ordering has nothing to do with it either: `SeqCst` on both lines loses the same updates. The cure is to make load, add and store one step, and there are three ways.",
    )
    .hint("Which value does A still hold when it comes to store?")
    .task(
        "**A counter that loses, and three that do not.** Read `src/e7_counter.rs`. `racy` is the loop of the question on a number of threads. See what it loses, in an optimised build:

```bash
cargo run --release --bin counter
```

```
2 threads, 2000000 increments each: 4000000 wanted
racy    counted  2000000   lost  2000000      10.8 ms

thread 'main' (41500) panicked at src/e7_counter.rs:41:5:
not yet implemented: e7: one fetch_add for each increment
```

The first two lines are the experiment. The panic is the first function you have not written yet. Run it a few times. On the two-core ARM server, which was busy with other work, the count was 2 000 000, or a little more, on nearly every run: half of all the increments gone. The likely cause is the scheduler, which often stops a thread between its load and its store. The other thread runs on, and when the first resumes it stores its stale value over everything done meanwhile and counts on from there. If the other has finished by then, exactly two million are left. On idle cores the loss is smaller and varies more. Your Mac may lose another share.

Now write the three cures in `src/e7_counter.rs`, each with `thread::scope` as `racy` has it:

- `atomic`: one `fetch_add(1, Relaxed)` for each increment;
- `cas`: load once, then `compare_exchange_weak` what you saw for one more; when it fails it hands back what the counter holds now, and you try again with that;
- `locked`: the counter in a `Mutex<u64>`.

`Relaxed` is enough everywhere: the count is read only after every thread has been joined.

```bash
cargo test --test e7
```

Before the next command, write down the order you expect for the four times.

```bash
cargo run --release --bin counter
```

```
2 threads, 2000000 increments each: 4000000 wanted
racy    counted  2000000   lost  2000000      11.2 ms
atomic  counted  4000000   lost        0      27.5 ms
cas     counted  4000000   lost        0      74.1 ms
locked  counted  4000000   lost        0     157.1 ms
```

Explain your own four lines. On this server:

- `racy` is the fastest, and wrong: nothing in it makes the core wait for the cache line, since a store waits in the store buffer while the loop runs on.
- `atomic` must own the line for every increment, so the line travels between the two cores for the whole run. The bits course called that false sharing. Here the sharing is real.
- `cas` pays the same, and tries again each time the other thread got in between.
- `locked` makes two atomic operations on the lock's own word for every increment, one to lock and one to unlock, and a thread that finds the lock taken may be put to sleep by the kernel.

The times are one machine's, and they move by tens of percent between runs: compare their order, not their digits.

The fastest correct counter shares nothing. Each thread counts in a local variable and returns it through `join`, and the totals are added once at the end. Write it as a fifth function if you want to see by how much.",
    )
    .number(
        "tenth",
        "A producer sends ten items as fast as it can into a `sync_channel(3)`. The consumer takes an item, works on it for 100 ms, and takes the next. Both start at time 0, and a send or a take by itself takes no time. After how many milliseconds does the producer's **tenth** `send` return?",
        600.0,
        "ms",
        "Four sends return at once: the consumer takes the first item straight away, and the next three fill the buffer. From then on a send can return only when the consumer takes an item and so frees a slot, once every 100 ms: the fifth send at 100 ms, the sixth at 200, the tenth at 600. The consumer takes its last item at 900 ms and has finished at 1 000.

The producer could have made all ten in no time, and was held to the consumer's pace. That is backpressure. The bound decides only how far ahead the producer may run: here, three items.

With `sync_channel(0)` there is no buffer, and each send waits for its own take: the tenth returns at 900 ms. With the unbounded `channel()` all ten return at once and nine items wait in the queue. Ten is nothing. But a producer that reads batches from a disk faster than a model consumes them fills memory at the difference of the two rates, until the out-of-memory killer ends the job. It is why PyTorch's `DataLoader` limits what each worker loads ahead, with `prefetch_factor`.",
    )
    .hint("How many sends return before the buffer is full and the consumer's hands are full too? After that, one slot comes free every 100 ms.")
    .task(
        "**A channel that pushes back.** Read `src/bin/backpressure.rs`, the program of the question. Its argument is the channel's bound.

```bash
cargo run --bin backpressure -- 3
```

```
bound: 3
    0 ms   sent 0
    0 ms   sent 1
    0 ms   sent 2
    0 ms             took 0
    0 ms   sent 3
  100 ms             took 1
  100 ms   sent 4
  200 ms             took 2
  200 ms   sent 5
  300 ms             took 3
  300 ms   sent 6
  400 ms             took 4
  400 ms   sent 7
  500 ms             took 5
  500 ms   sent 8
  600 ms             took 6
  600 ms   sent 9
  700 ms             took 7
  801 ms             took 8
  901 ms             took 9
```

`sent 9` at 600 ms. Where `took 0` falls among the first lines changes from run to run, since two threads are printing, and a time may read a millisecond late. Predict the next two before you run them:

```bash
cargo run --bin backpressure -- 0
```

```bash
cargo run --bin backpressure -- unbounded
```

With 0, every `sent` line comes with its own `took`, 100 ms after the pair before. With `unbounded`, ten `sent` lines stand at 0 ms, and the takes trail behind them for a second.

Now the work. `src/e8_channel.rs` is a pipeline with a fast producer and a consumer that needs 50 µs for an item. It reports the most items that were ever made and not yet taken. Its channel has no bound, and its `bound` argument is ignored:

```bash
cargo test --test e8
```

```
with a bound of 1, 499 items were waiting at once
```

Nearly all 500: the producer had finished before the consumer got anywhere. Give the channel its bound. It is one line, and the sender's type changes with it, which the compiler works out. Then run the test again. It allows `bound + 2` items, and `tests/e8.rs` says where the two come from.",
    )
    .number(
        "polls",
        r#"`block_on` runs the task below. `Sleep` is a future that returns `Pending` on its first poll, has the task woken when its time is up, and returns `Ready` on the next poll after that. `block_on` polls only when the task has been woken.

```rust
block_on(async {
    Sleep::new("a", Duration::from_millis(200)).await;
    Sleep::new("b", Duration::from_millis(200)).await;
    42
})
```

How many times does `block_on` call `poll` on the task, counting the call that returns `Ready`?"#,
        3.0,
        "polls",
        "Three. The first poll runs the task to its first `.await`, where `a` is not ready: `Pending`. After 200 ms the timer of `a` wakes the task, and the second poll goes on from that same `.await`. Now `a` is ready, so the task runs on to `b`, which is not: `Pending` again. The third poll finds `b` ready, runs to the end and returns `Ready(42)`.

Each `Sleep` is polled twice, four polls of the inner futures in all. The executor sees one future, the task, and polls that: one poll runs from where the task stands to the next thing that is not ready. A task with n waits that all have to wait is polled n + 1 times.

Between the polls the thread does nothing at all. It is parked. That is the difference between an executor and a loop that keeps asking whether the future is ready yet: the future promises to have `wake` called, and the executor sleeps on that promise.",
    )
    .hint("A poll runs until it meets something that is not ready. How many times does this task meet such a thing?")
    .task(
        r#"**An executor of your own.** Read `src/e9_executor.rs`. `Sleep` is given: a future written by hand, which prints every poll and, on its first one, hands a clone of the task's waker to a timer thread. `block_on` is yours to write, in about fifteen lines of `std`. The file's first comment lists the three steps, and the futures lesson showed the finished thing. Write it without looking back if you can.

```bash
cargo test --test e9
```

There are four tests. A future that is ready gives its value. Two waits in turn take both their times. A pending future is waited for and not polled in a loop: the test counts the polls. And a wake that comes before the thread parks is not lost: `thread::park` returns at once when `unpark` came first, and an executor that slept without that memory would never wake here. Each test gives your `block_on` five seconds, so a hang shows as a failure and not as a terminal that stands still.

Then make the polls visible. Add one line to your loop, just before the call of `poll`:

```rust
println!("block_on: poll");
```

and run the task of the question:

```bash
cargo run --bin polls
```

```
block_on: poll
task: started
  sleep a, poll 1: Pending, a timer will wake the task
block_on: poll
  sleep a, poll 2: Ready
task: a is over
  sleep b, poll 1: Pending, a timer will wake the task
block_on: poll
  sleep b, poll 2: Ready
task: b is over
block_on returned 42 after 400 ms
```

Three polls of the task, two of each sleep, and 400 ms or a few more on a busy machine. Look where `task: a is over` stands: inside the second poll, between the last poll of `a` and the first of `b`. A poll does not stop at an `.await` whose future is ready.

One prediction more. Change the task in `src/bin/polls.rs` so that `b` is made first and awaited last. The two lines with a `Sleep` become three, and the lines that print stay where they are:

```rust
let b = Sleep::new("b", Duration::from_millis(200));
Sleep::new("a", Duration::from_millis(200)).await;
b.await;
```

How long does the task take now, and how many polls? Run it. It is still about 400 ms and three polls, and the output is the same line for line: `b` does nothing until it is polled for the first time, and that happens after `a` is over. A future is lazy, and making one starts no clock. Running the two side by side takes a `join`, which polls both from one task."#,
    )
}

#[cfg(test)]
mod tests {
    use std::io::{BufWriter, Write};
    use std::mem::{align_of, offset_of, size_of};
    use std::num::NonZeroU32;
    use std::path::Path;
    use std::pin::{Pin, pin};
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Waker};
    use std::thread;

    use learn_types::{Answer, Given, LessonKind, Step};

    use super::e2_record::Record;
    use super::*;

    /// The answer to the lab's question `key`.
    fn answer(key: &str) -> Answer {
        let id = format!("rust.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    /// Whether `typed` is accepted as the answer to `key`.
    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// The text of every task, joined.
    fn tasks() -> String {
        let steps = lab().steps;
        let bodies = steps.iter().filter_map(|s| match s {
            Step::Do { body } => Some(body.as_str()),
            _ => None,
        });
        bodies.collect::<Vec<_>>().join("\n")
    }

    /// The lab's material.
    fn material() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../learn/labs/rust")
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "rust.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.first(), Some(Step::Text { .. })));
        assert!(
            matches!(lab.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let mut tasks = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    tasks += 1;
                    assert!(body.starts_with("**"), "a task with no name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                    // One command to a block.
                    for block in body.split("```bash\n").skip(1) {
                        let command = block.split("```").next().unwrap_or_default();
                        assert_eq!(command.trim_end().lines().count(), 1, "{command}");
                    }
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => {
                    assert!(q.figure.is_none());
                    assert_eq!(q.prompt.matches("```").count() % 2, 0, "an open fence");
                    for text in [&q.prompt, &q.explain, &q.hint] {
                        assert!(!text.contains('\u{2014}'), "an em dash in {}", q.id);
                        assert!(!text.contains('\t'), "a tab in {}", q.id);
                    }
                }
            }
            let (Step::Text { body } | Step::Do { body }) = step else {
                continue;
            };
            assert!(!body.contains('\u{2014}'), "an em dash");
            assert!(!body.contains('\t'), "a tab");
        }
        // Getting the lab, and the nine exercises.
        assert_eq!(tasks, 10);
    }

    /// Every question is a prediction: the step after it is the task that
    /// runs what was predicted.
    #[test]
    fn a_prediction_comes_before_its_task() {
        let lab = lab();
        for pair in lab.steps.windows(2) {
            if let [Step::Question(q), next] = pair {
                assert!(matches!(next, Step::Do { .. }), "{} predicts no task", q.id);
            }
        }
    }

    #[test]
    fn the_material_is_there() {
        let dir = material();
        let tasks = tasks();
        assert!(tasks.contains("cp -r learn/labs/rust ~/rust-lab"));
        for file in [
            "README.md",
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "build.rs",
            "ffi/stats.h",
            "ffi/stats.c",
            "ffi/export.rs",
            "ffi/main.c",
            "src/lib.rs",
            "src/e2_record.rs",
            "src/e3_shapes.rs",
            "src/e5_view.rs",
            "src/e6_stats.rs",
            "src/e7_counter.rs",
            "src/e8_channel.rs",
            "src/e9_executor.rs",
        ] {
            assert!(dir.join(file).is_file(), "{file}");
            // Every file he edits or reads is named in a step.
            if file.starts_with("src/e") || file.starts_with("ffi/") {
                assert!(tasks.contains(file), "{file} is never mentioned");
            }
        }
        // Every exercise has its test, and a step that runs it.
        for test in [
            "e1a", "e1b", "e1c", "e1d", "e1e", "e2", "e3", "e4", "e5", "e6", "e7", "e8", "e9",
        ] {
            assert!(dir.join(format!("tests/{test}.rs")).is_file(), "{test}");
            let run = format!("cargo test --test {test}\n");
            assert!(tasks.contains(&run), "{test} is never run");
        }
        // Every program is built or run by a step.
        for (bin, run) in [
            ("sizes", "cargo run --bin sizes"),
            ("mono", "./target/release/mono"),
            ("dynamic", "target/release/dynamic"),
            ("unwind", "./target/debug/unwind"),
            ("unwind", "./target/abort/unwind"),
            ("counter", "cargo run --release --bin counter"),
            ("backpressure", "cargo run --bin backpressure -- 3"),
            ("polls", "cargo run --bin polls"),
        ] {
            assert!(dir.join(format!("src/bin/{bin}.rs")).is_file(), "{bin}");
            assert!(tasks.contains(run), "{run} is in no step");
        }
        // Build output and what the steps make stay out of the repository.
        let ignored = std::fs::read_to_string(dir.join(".gitignore")).expect("the ignore file");
        assert!(ignored.lines().any(|l| l == "target") && ignored.contains("unwind.log"));
        // The profile of the fourth exercise is defined.
        let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).expect("the manifest");
        assert!(manifest.contains("[profile.abort]") && manifest.contains("panic = \"abort\""));
        assert!(tasks.contains("cargo build --profile abort --bin unwind"));
    }

    /// What the steps quote from the material is what the material says.
    #[test]
    fn the_quotes_match_the_material() {
        let dir = material();
        let read = |file: &str| std::fs::read_to_string(dir.join(file)).expect(file);
        let tasks = tasks();
        let lab = lab();
        let prompts: Vec<&str> = lab.questions().map(|q| q.prompt.as_str()).collect();
        let prompts = prompts.join("\n");

        // The struct of the question is the struct of the file, field for
        // field (the file has a comment on each).
        let record = read("src/e2_record.rs");
        let fields: Vec<&str> = record
            .lines()
            .filter(|l| l.starts_with("    pub "))
            .collect();
        assert_eq!(fields.len(), 5);
        assert!(prompts.contains(&fields.join("\n")), "the fields of Record");

        // The lines the panics and the abort name.
        let line_of = |file: &str, needle: &str| {
            let text = read(file);
            1 + text
                .lines()
                .position(|l| l.contains(needle))
                .unwrap_or_else(|| panic!("{needle} is not in {file}"))
        };
        let step3 = line_of("src/bin/unwind.rs", "panic!(\"step 3 failed\")");
        assert!(tasks.contains(&format!("src/bin/unwind.rs:{step3}:25:")));
        let unwrap = line_of("src/bin/unwind.rs", "done.lock().unwrap()");
        assert!(tasks.contains(&format!("src/bin/unwind.rs:{unwrap}:29:")));
        let call = line_of(
            "src/e5_view.rs",
            "slice::from_raw_parts(first, bytes.len())",
        );
        assert!(tasks.contains(&format!("src/e5_view.rs:{call}:19:")));
        let todo = line_of("src/e7_counter.rs", "todo!(\"e7: one fetch_add");
        assert!(tasks.contains(&format!("src/e7_counter.rs:{todo}:5:")));
        let moved = line_of("tests/e1a.rs", "let sum = total(batch);");
        assert!(tasks.contains(&format!("{moved} |     let sum = total(batch);")));
        assert!(tasks.contains(&format!("--> tests/e1a.rs:{}:16", moved + 2)));

        // The messages the steps quote are the ones the files hold.
        for (file, said) in [
            (
                "src/bin/unwind.rs",
                "main: join returned Err, the worker panicked",
            ),
            ("src/bin/unwind.rs", "last (declared after the file)"),
            ("src/bin/unwind.rs", "first (declared before the lock)"),
            ("src/e7_counter.rs", "e7: one fetch_add for each increment"),
            ("tests/e5.rs", "a u32 takes four of the bytes, not one"),
            ("tests/e5.rs", "14 bytes are three u32s and two bytes over"),
            (
                "tests/e5.rs",
                "a u32 may not start at an address that is not a multiple of 4",
            ),
            ("ffi/main.c", "bf9cf968"),
            ("build.rs", "cargo::rustc-link-lib=static=stats"),
            ("build.rs", "cargo::rerun-if-changed=ffi/stats.h"),
            ("src/bin/polls.rs", "task: a is over"),
            ("src/e9_executor.rs", "Pending, a timer will wake the task"),
        ] {
            assert!(read(file).contains(said), "{said} is not in {file}");
            assert!(tasks.contains(said), "{said} is not quoted");
        }
        // The code of two questions is the code of the files.
        assert!(read("src/e7_counter.rs").contains(
            "let seen = count.load(Relaxed);\n                    count.store(seen + 1, Relaxed);"
        ));
        assert!(
            prompts.contains("let seen = count.load(Relaxed);\ncount.store(seen + 1, Relaxed);")
        );
        assert!(read("src/e5_view.rs").contains("let first = bytes.as_ptr().cast::<u32>();"));
        assert!(prompts.contains("let first = bytes.as_ptr().cast::<u32>();"));
        assert!(read("tests/e1c.rs").contains("for x in v.iter() {"));
        // The exported function is still unexported, as the step expects.
        assert!(!read("ffi/export.rs").contains("\n#[unsafe(no_mangle)]"));
        assert!(read("ffi/export.rs").contains("pub unsafe fn lab_fnv1a("));
        // The counter runs what its first line says.
        let counter = read("src/bin/counter.rs");
        assert!(
            counter.contains("THREADS: usize = 2") && counter.contains("EACH: u64 = 2_000_000")
        );
        assert!(tasks.contains("2 threads, 2000000 increments each: 4000000 wanted"));
    }

    /// Exercise 2: sizes, alignments and offsets, from the compiler.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn the_sizes_are_what_the_compiler_gives() {
        // The struct as shipped, through `#[path]`.
        assert_eq!(size_of::<Record>(), 32);
        assert_eq!(align_of::<Record>(), 8);
        assert!(right("record", &size_of::<Record>().to_string()));
        assert!(!right("record", "16"));
        let offsets = (
            offset_of!(Record, live),
            offset_of!(Record, offset),
            offset_of!(Record, kind),
            offset_of!(Record, length),
            offset_of!(Record, check),
        );
        assert_eq!(offsets, (0, 8, 16, 20, 24));
        let tasks = tasks();
        assert!(tasks.contains("offsets: live 0, offset 8, kind 16, length 20, check 24"));
        assert!(tasks.contains("Record                 size 32   align 8"));
        let held = 2 * size_of::<u8>() + size_of::<u64>() + size_of::<u32>() + size_of::<u16>();
        assert_eq!((held, size_of::<Record>() - held), (16, 16));

        // The order the explanation gives has no padding.
        #[repr(C)]
        #[allow(dead_code)]
        struct Sorted {
            offset: u64,
            length: u32,
            check: u16,
            live: u8,
            kind: u8,
        }
        assert_eq!(size_of::<Sorted>(), 16);
        assert_eq!(100_000_000 * size_of::<Record>(), 3_200_000_000);
        assert_eq!(100_000_000 * size_of::<Sorted>(), 1_600_000_000);
        assert_eq!((64 / size_of::<Record>(), 64 / size_of::<Sorted>()), (2, 4));

        // The lines of `sizes` the step quotes.
        macro_rules! quoted {
            ($($t:ty),* $(,)?) => {
                $(
                    let line = format!(
                        "{:<22} size {:>2}   align {}\n",
                        stringify!($t),
                        size_of::<$t>(),
                        align_of::<$t>()
                    );
                    assert!(tasks.contains(&line), "{line}");
                )*
            };
        }
        use std::fmt::Debug;
        quoted!(
            &u8,
            &[u8],
            &str,
            &dyn Debug,
            Box<u8>,
            Box<[u8]>,
            Box<dyn Debug>,
            String,
            Vec<u8>,
            Vec<u64>,
            Option<u8>,
            Option<u32>,
            Option<NonZeroU32>,
            Option<&u8>,
            Option<Box<u8>>,
            Option<String>,
        );
        // The two layouts of three fields.
        #[repr(C)]
        #[allow(dead_code)]
        struct AsWritten {
            a: u8,
            b: u32,
            c: u16,
        }
        #[allow(dead_code)]
        struct Reordered {
            a: u8,
            b: u32,
            c: u16,
        }
        assert_eq!((size_of::<AsWritten>(), size_of::<Reordered>()), (12, 8));
        // The others the step asks him to predict.
        assert_eq!((size_of::<(u8, u32)>(), align_of::<(u8, u32)>()), (8, 4));
        assert_eq!((size_of::<[u16; 3]>(), align_of::<[u16; 3]>()), (6, 2));
        assert_eq!((size_of::<()>(), align_of::<()>()), (0, 1));
    }

    /// Exercise 3: the sums the step makes of the sizes `nm` and `size`
    /// printed, and the vtable of a trait with two methods.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn the_copies_add_up() {
        let tasks = tasks();
        let quoted = |name: &str| -> Vec<u32> {
            tasks
                .lines()
                .filter(|l| l.starts_with("00000000000") && l.contains(name))
                .map(|l| {
                    let size = l.split(' ').nth(1).expect("a size");
                    size.parse().expect("a decimal size")
                })
                .collect()
        };
        let copies = quoted("mono::tabulate::<");
        assert_eq!(copies.len(), 4);
        assert_eq!(copies.iter().sum::<u32>(), 852);
        assert!(tasks.contains("164 + 284 + 232 + 172 = 852 bytes"));
        assert_eq!(quoted("dynamic::tabulate"), [288]);
        let methods = quoted(" as rust_lab::e3_shapes::Shape>::");
        assert_eq!(methods.len(), 8);
        assert_eq!(methods.iter().sum::<u32>(), 132);
        assert!(tasks.contains("the eight methods of the question, 132 bytes between them"));
        // `size`: text and data of the two programs.
        assert_eq!(318_633 - 318_497, 136);
        assert_eq!(12_144 - 11_984, 160);
        assert!(tasks.contains("136 bytes less") && tasks.contains("160 bytes more"));
        // A vtable: drop, size, alignment and the two methods.
        let vtable = 5 * size_of::<usize>();
        assert_eq!((vtable, 4 * vtable), (40, 160));

        let Answer::Choice { correct, .. } = answer("inlined") else {
            panic!("inlined is not a choice");
        };
        assert_eq!(correct, 0);
    }

    /// A sink that outlives the writer on top of it.
    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let mut held = self.0.lock().expect("the sink is never poisoned");
            held.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Pushes its name to a shared list when it is dropped.
    struct Noisy(&'static str, Arc<Mutex<Vec<&'static str>>>);

    impl Drop for Noisy {
        fn drop(&mut self) {
            let mut order = self.1.lock().expect("the list is never poisoned");
            order.push(self.0);
        }
    }

    /// Exercise 4: the worker of `unwind.rs` in small, run for real.
    #[test]
    fn a_panic_drops_flushes_and_poisons() {
        let done = Arc::new(Mutex::new(Vec::new()));
        let file = Sink::default();
        let order = Arc::new(Mutex::new(Vec::new()));
        let worker = {
            let (done, file, order) = (Arc::clone(&done), file.clone(), Arc::clone(&order));
            thread::spawn(move || {
                let _first = Noisy("first", Arc::clone(&order));
                let mut steps = done.lock().expect("nobody has panicked yet");
                let mut log = BufWriter::new(file);
                let _last = Noisy("last", order);
                for step in 1..=3 {
                    assert!(step < 3, "step 3 failed");
                    steps.push(step);
                    writeln!(log, "step {step} done").expect("the sink takes it");
                }
            })
        };
        let joined = worker.join();
        let poisoned = done.lock().is_err();
        let written = file.0.lock().expect("the sink is never poisoned").clone();
        let order = order.lock().expect("the list is never poisoned").clone();
        // The five statements of the question, in order.
        let truths = [
            written == b"step 1 done\nstep 2 done\n" && order == ["last", "first"],
            joined.is_err(),
            done.try_lock()
                .is_err_and(|e| matches!(e, std::sync::TryLockError::WouldBlock)),
            poisoned,
            false,
        ];
        let holding: Vec<usize> = (0..truths.len()).filter(|i| truths[*i]).collect();
        assert_eq!(answer("unwound").check(&Given::Multi(holding)), Ok(true));
        // The data is still there for a `main` that asks the right way.
        let steps = done
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        assert_eq!(*steps, [1, 2]);
        // The numbers the step quotes.
        let tasks = tasks();
        assert_eq!(written.len(), 24);
        assert!(tasks.contains(&format!("`{}`, which is 128 + 6", 128 + 6)));
        assert!(tasks.contains("`101`. There were two panics"));
    }

    /// Exercise 5: what the buggy call claims.
    #[test]
    fn the_slice_claims_too_much() {
        let (buffer, each) = (12, size_of::<u32>());
        assert!(right("claimed", &(buffer * each - buffer).to_string()));
        assert!(!right("claimed", &(buffer * each).to_string()));
        assert_eq!((buffer / each, 14 / each, 14 % each), (3, 3, 2));
        // A `bool` has two valid patterns of 256; a `u32` has no invalid one.
        assert_eq!(u32::from_ne_bytes([0xFF; 4]), u32::MAX);
        // The hash the C program prints: FNV-1a of "foobar".
        let mut hash: u32 = 0x811C_9DC5;
        for byte in b"foobar" {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(0x0100_0193);
        }
        assert!(tasks().contains(&format!("fnv1a(\"foobar\") = {hash:08x}\n")));
    }

    /// Exercise 7: the schedule of the question, played.
    #[test]
    fn one_store_wipes_out_a_thousand() {
        let mut count = 41_u64;
        let seen = count; // A loads
        for _ in 0..1000 {
            count += 1; // B's turns
        }
        assert_eq!(count, 1041);
        count = seen + 1; // A stores
        assert!(right("overwritten", &count.to_string()));
        assert!(!right("overwritten", "1042"));
        assert_eq!(2 * 2_000_000, 4_000_000);
    }

    /// When each of `items` sends returns, in ms, for a consumer that takes
    /// an item and then works on it for `work` ms. `bound` is the channel's
    /// room, `None` for a channel with no bound.
    fn send_times(items: usize, bound: Option<usize>, work: u64) -> Vec<u64> {
        let mut returned = Vec::new();
        let mut taken = 0;
        let mut now = 0;
        while returned.len() < items {
            // The producer sends while there is room.
            let room = |sent: usize, taken: usize| bound.is_none_or(|b| sent - taken < b);
            while returned.len() < items && room(returned.len(), taken) {
                returned.push(now);
            }
            // The consumer is free at every multiple of `work`.
            if returned.len() > taken {
                taken += 1;
            } else if returned.len() < items {
                // No buffer: the take is what lets the send return.
                returned.push(now);
                taken += 1;
            }
            // The slot it freed is filled at once.
            while returned.len() < items && room(returned.len(), taken) {
                returned.push(now);
            }
            now += work;
        }
        returned
    }

    /// Exercise 8: the timeline of the question and of the step.
    #[test]
    fn a_bound_holds_the_sender_back() {
        let bounded = send_times(10, Some(3), 100);
        assert_eq!(bounded, [0, 0, 0, 0, 100, 200, 300, 400, 500, 600]);
        assert!(right("tenth", &bounded[9].to_string()));
        assert!(!right("tenth", "700"));
        // The run the step quotes agrees with the model.
        let tasks = tasks();
        for (item, at) in bounded.iter().enumerate() {
            assert!(
                tasks.contains(&format!("{at:>5} ms   sent {item}\n")),
                "{item}"
            );
        }
        assert_eq!(send_times(10, Some(0), 100)[9], 900);
        assert_eq!(send_times(10, None, 100), [0; 10]);
    }

    /// Polls `future` until it is ready, and says how many polls that
    /// took. It polls again at once, which is right for a future that has
    /// asked to be woken before it returned `Pending`, as `Twice` does.
    fn polls_of<F: Future>(future: F) -> (u32, F::Output) {
        let mut future = pin!(future);
        let mut cx = Context::from_waker(Waker::noop());
        let mut polls = 0;
        loop {
            polls += 1;
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return (polls, output);
            }
        }
    }

    /// Pending on its first poll and ready on its second, like the lab's
    /// `Sleep` with no time to wait: it asks to be polled again at once.
    struct Twice {
        polls: u32,
    }

    impl Future for Twice {
        type Output = ();

        fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
            self.polls += 1;
            if self.polls == 1 {
                cx.waker().wake_by_ref();
                return Poll::Pending;
            }
            Poll::Ready(())
        }
    }

    /// Exercise 9: the task of the question, polled to its end.
    #[test]
    fn a_task_with_two_waits_is_polled_three_times() {
        let (polls, answer) = polls_of(async {
            Twice { polls: 0 }.await;
            Twice { polls: 0 }.await;
            42
        });
        assert_eq!(answer, 42);
        assert!(right("polls", &polls.to_string()), "{polls} polls");
        assert!(!right("polls", "2") && !right("polls", "4"));
        // One wait fewer, one poll fewer: n waits, n + 1 polls.
        assert_eq!(polls_of(Twice { polls: 0 }).0, 2);
        assert_eq!(polls_of(async { 42 }).0, 1);
        let tasks = tasks();
        assert_eq!(tasks.matches("block_on: poll\n").count(), 3);
        assert_eq!(2 * 200, 400);
        assert!(tasks.contains("block_on returned 42 after 400 ms"));

        // The second form in the step: `b` made early is still polled late.
        let order = Mutex::new(Vec::new());
        let noted = |name: &'static str| {
            let order = &order;
            async move {
                order.lock().expect("no panic").push(name);
                Twice { polls: 0 }.await;
            }
        };
        let (polls, ()) = polls_of(async {
            let b = noted("b");
            noted("a").await;
            b.await;
        });
        assert_eq!(*order.lock().expect("no panic"), ["a", "b"]);
        assert_eq!(polls, 3);
    }

    /// The choices whose answers are read off a run of the material.
    #[test]
    fn the_choices_are_the_ones_the_runs_gave() {
        for (key, correct) in [("grows", 1), ("inlined", 0), ("rerun", 0)] {
            let Answer::Choice { correct: is, .. } = answer(key) else {
                panic!("{key} is not a choice");
            };
            assert_eq!(is, correct, "{key}");
        }
        // The five errors of the first exercise are all named.
        let tasks = tasks();
        for code in ["E0382", "E0499", "E0502", "E0505", "E0597"] {
            assert!(tasks.contains(code), "{code}");
        }
        // The Python loop of the question never ends: after a pass over
        // the list as it stood, there is always an even number further on.
        let mut v = vec![1_u64, 2, 3, 4];
        let mut at = 0;
        while at < 50 {
            assert!(at < v.len(), "the loop came to the end of the list");
            if v[at].is_multiple_of(2) {
                v.push(v[at] * 2);
            }
            at += 1;
        }
        assert!(v.len() > 50);
        assert_eq!(
            answer("unwound").check(&Given::Multi(vec![0, 1])),
            Ok(false)
        );
    }
}
