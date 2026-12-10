# The reference solution of riscv-emu

If you are doing the build: close this folder. It will still be here when
your seven milestones pass, and reading it before then takes away the
reason to do the build.

This crate exists for one purpose: to prove that the starter's tests in
`../../riscv-emu/tests` can all pass. It is the starter with every body
filled in, written to be plainly correct, not fast or clever. It is not
the model answer; a finished build may be shaped quite differently inside
and be better for it.

It has no copy of the tests. Its `Cargo.toml` points at the starter's own
test files and bench, so what passes here is exactly what the starter
asks for.

```bash
cargo test --manifest-path learn/builds/.reference/riscv-emu/Cargo.toml
```

One test file is this crate's own. `tests/hex_words.rs` assembles the
comment beside every instruction word in the starter's tests and bench
(`0x00500093, // addi x1, x0, 5`) and checks that the word is right. Its
small assembler is written separately from the decoder in `src/lib.rs`,
so a mistake in one does not hide in the other.

When the starter's interface or tests change, change this crate with
them, and run both:

```bash
cargo test --manifest-path learn/builds/.reference/riscv-emu/Cargo.toml
cargo test --manifest-path learn/builds/riscv-emu/Cargo.toml --no-run
```
