# The reference solution of matmul

If you are doing the build: close this folder. It will still be here when
your seven milestones pass, and reading it before then takes away the
reason to do the build.

This crate exists for one purpose: to prove that the starter's tests in
`../../matmul/tests` can all pass. It is the starter with every body
filled in, written to be plainly correct first and fast second. It is
not the model answer; a finished build may be shaped quite differently
inside and be better for it.

Its `tests/` and `examples/` are copies of the starter's and must stay
identical to them, so that what passes here is exactly what the starter
asks for:

```bash
diff -r learn/builds/matmul/tests learn/builds/.reference/matmul/tests
diff -r learn/builds/matmul/examples learn/builds/.reference/matmul/examples
cargo test --locked --manifest-path learn/builds/.reference/matmul/Cargo.toml
```

The documentation comments of the public items are the starter's too,
word for word: they are the specification. The two differ in one
constant, `TILE`, which is the learner's to measure.

## What it does and does not show

Every `unsafe` block is in `src/kernel.rs` and has a `// SAFETY:`
comment, and Clippy refuses one without (`undocumented_unsafe_blocks`
in `Cargo.toml`).

The tests show that every version computes the product it is specified
to compute, to the last bit, at the edges of every block. They do not
show that anything is fast. No test reads a clock, and the bench in
`examples/` is run by hand.

A kernel is tested only where it can run. On an AArch64 machine the
NEON kernel is compiled and tested, and the AVX2 kernel is not even
compiled; on an x86-64 machine it is the other way round. Where this
crate is checked in CI decides which of the two is covered there. The
AVX2 kernel was written on an AArch64 machine and has not been run by
its author: build and test it on x86-64 before you rely on it, and
after every change to `src/kernel.rs`:

```bash
cargo test --locked --manifest-path learn/builds/.reference/matmul/Cargo.toml --test m5_simd -- --nocapture
```

The output names the kernel the processor runs and lists what was
skipped.

The block sizes in `Blocking::default` and the tile in `TILE` were
chosen on one small ARM server and are not tuned for any other machine.

When the starter's interface or tests change, change this crate with
them, and run both:

```bash
cargo test --locked --manifest-path learn/builds/.reference/matmul/Cargo.toml
cargo test --manifest-path learn/builds/matmul/Cargo.toml --no-run
```
