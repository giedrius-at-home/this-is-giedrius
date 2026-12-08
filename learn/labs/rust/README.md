# The Rust lab

Nine exercises for the course "Systems programming in Rust". The lab
lesson in Learn ("The compiler as your pair") says what to predict before
each one and what to look for after it. This folder holds the code.

Most exercises come with a test that fails until the work is done. There
is no folder of solutions: the tests and the compiler are the check.

## Setting up

It needs Rust 1.85 or newer (`cargo`) and a C compiler with its tools
(`cc`, `ar`, `nm`), which Rust needs for linking anyway. There are no
dependencies and nothing is downloaded. Copy the folder out of the
repository, so the work is your own:

```bash
cp -r learn/labs/rust ~/rust-lab
```

```bash
cd ~/rust-lab
```

```bash
cargo build
```

If `cargo` answers that it could not choose a version, the machine has a
toolchain for the repository only and no default one. `rustup default
stable` sets one.

`cargo build` succeeds from the start. A plain `cargo test` does not: it
compiles every test, and the five of exercise 1 are there to be refused.
Run one test at a time, as the table says.

## The exercises

| | The work | Where | Check |
| --- | --- | --- | --- |
| 1 | Five programs the borrow checker refuses (E0382, E0499, E0502, E0505, E0597): change who owns and who borrows, and copy nothing | `tests/e1a.rs` to `tests/e1e.rs` | `cargo test --test e1a` and so on to `e1e` |
| 2 | Predict sizes and alignments, then shrink a `repr(C)` struct by reordering its fields | `src/bin/sizes.rs`, `src/e2_record.rs` | `cargo run --bin sizes`, `cargo test --test e2` |
| 3 | A generic function against the same function through `dyn`: count the copies with `nm` | `src/bin/mono.rs`, `src/bin/dynamic.rs`, `src/e3_shapes.rs` | `cargo test --test e3` |
| 4 | A thread panics while holding a lock and a file: the drops, the poisoned mutex, the exit status, and all of it again with `panic = "abort"` | `src/bin/unwind.rs` | `cargo test --test e4` |
| 5 | An unsafe function with a bug, to find by reasoning: bytes seen as `u32`s in place | `src/e5_view.rs` | `cargo test --test e5` |
| 6 | C called from Rust through `build.rs`, then Rust called from a C `main` | `build.rs`, `ffi/`, `src/e6_stats.rs` | `cargo test --test e6`, and the two commands at the top of `ffi/export.rs` |
| 7 | A counter that loses updates, fixed three ways and timed | `src/e7_counter.rs`, `src/bin/counter.rs` | `cargo test --test e7`, `cargo run --release --bin counter` |
| 8 | A bounded channel holding its sender back | `src/bin/backpressure.rs`, `src/e8_channel.rs` | `cargo run --bin backpressure -- 3`, `cargo test --test e8` |
| 9 | An executor written by hand: `block_on` with a waker that unparks the thread | `src/e9_executor.rs`, `src/bin/polls.rs` | `cargo test --test e9`, `cargo run --bin polls` |

Read each file before you run it: none takes more than a minute or two,
and each says at its top what is given and what is yours to write.

## What else is in the folder

- `build.rs`: run by Cargo before the crate is compiled. It compiles
  `ffi/stats.c` with `cc`, puts the object into a static library with
  `ar`, and tells Cargo to link it. So every build of this crate needs
  `cc` and `ar`.
- `ffi/stats.h`, `ffi/stats.c`: the C library of exercise 6.
- `ffi/export.rs`, `ffi/main.c`: the other direction. They are not part
  of the crate: you compile them by hand, with `rustc` and `cc`.
- `Cargo.toml` defines a profile named `abort` for exercise 4:
  `cargo build --profile abort --bin unwind` puts a second build of that
  program in `target/abort/`.

## Things to know before you start

- Exercise 4's `abort` build ends on purpose with the signal SIGABRT, and
  so does the debug build of exercise 5's test until the function is
  fixed. On a machine that collects crash reports each such run makes
  one. Run them once, as the lab says, and not in a loop.
- `unwind.log` is written by exercise 4 into the folder, and
  `target/libexport.a` (about 24 MB) and `target/from_c` by exercise 6.
  `.gitignore` lists what is not under `target`. To start again from
  nothing, delete the folder and copy it out anew.
- Nothing here needs root, changes a system setting or signals a process.
  The largest things it does: a build folder of a few hundred megabytes,
  and four threads counting for under a second.
- On macOS everything works except the commands of exercise 3 that ask
  for sizes (`nm -S` and `size`): a Mach-O program does not record them. The
  count of symbols works on both.
