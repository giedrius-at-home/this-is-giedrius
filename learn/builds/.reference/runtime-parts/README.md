# The reference solution of runtime-parts

If you are doing the build: close this folder. It will still be here when
your seven milestones pass, and reading it before then takes away the
reason to do the build.

This crate exists for one purpose: to prove that the starter's tests in
`../../runtime-parts/tests` can all pass. It is the starter with every
body filled in, written to be plainly correct, not fast or clever. It is
not the model answer; a finished build may be shaped quite differently
inside and be better for it.

Its `tests/` and `examples/` are copies of the starter's and must stay
identical to them, so that what passes here is exactly what the starter
asks for:

```bash
diff -r learn/builds/runtime-parts/tests learn/builds/.reference/runtime-parts/tests
diff -r learn/builds/runtime-parts/examples learn/builds/.reference/runtime-parts/examples
cargo test --locked --manifest-path learn/builds/.reference/runtime-parts/Cargo.toml
```

The documentation comments of the public items are the starter's too,
word for word: they are the specification.

## What it does and does not show

Every `unsafe` block has a `// SAFETY:` comment, and Clippy refuses one
without (`undocumented_unsafe_blocks` in `Cargo.toml`).

The tests are stress tests sized for a small shared machine. They show
that nothing is lost, repeated, torn or leaked over a few hundred
thousand operations. They do not prove the memory orderings right. The
starter's README says how to run the same tests under Miri and
ThreadSanitizer on a machine with the nightly toolchain; neither is
installed where this crate is checked in CI, so the reference has been
reasoned about, not model-checked. The reasons are in the comments
beside each atomic operation in `src/queue.rs` and `src/pool.rs`.

When the starter's interface or tests change, change this crate with
them, and run both:

```bash
cargo test --locked --manifest-path learn/builds/.reference/runtime-parts/Cargo.toml
cargo test --manifest-path learn/builds/runtime-parts/Cargo.toml --no-run
```
