# The reference solution of container-runtime

If you are doing the build: close this folder. It will still be here when
your eight milestones pass, and reading it before then takes away the
reason to do the build.

This crate exists for one purpose: to prove that the starter's tests in
`../../container-runtime/tests` can pass. It is the starter with every
body filled in, written to be plainly correct, not fast or clever. It is
not the model answer; a finished build may be shaped quite differently
inside and be better for it.

Its `tests` directory is a copy of the starter's, file for file. One
test is this crate's own: a unit test in `src/mounts.rs` that checks the
mount flags written out in the starter against the `libc` crate.

```bash
cargo test --locked --manifest-path learn/builds/.reference/container-runtime/Cargo.toml
diff -r learn/builds/container-runtime/tests learn/builds/.reference/container-runtime/tests
```

When the starter's interface or tests change, change this crate with
them, copy the tests across, and run both commands above and

```bash
cargo test --manifest-path learn/builds/container-runtime/Cargo.toml --no-run
```

## What this proves, and what it does not

The reference was written on a machine with no root and no unprivileged
user namespaces. What ran there:

- every test of `m1_spec`, `m2_cgroup`, `m3_tar`, `m4_layers`,
  `m5_mounts` and `m6_init`. The three `a_real_cgroup_…` tests of
  `m2_cgroup` ran inside `systemd-run --user --scope -p Delegate=yes`
  and skip themselves anywhere else;
- in `m7_namespaces`: the three pure tests, and
  `box_says_why_when_it_may_not_make_namespaces`;
- in `m8_run`: the four tests of what `box run` does before it needs a
  privilege, each along its unprivileged path.

What has never run, there or anywhere: the 13 container tests of
`m7_namespaces` and the 9 of `m8_run`, which print
`skipped: needs root or unprivileged user namespaces (see README)` and
pass, and with them everything in `src/container.rs` from the first
`unshare` on, and the wrappers `unshare`, `mount`, `umount_detach`,
`pivot_root` and `sethostname` in `src/sys.rs`. That code was written
from the manual pages and read with care, and it is unproven until
somebody runs

```bash
cd learn/builds/.reference/container-runtime
cargo test --test m7_namespaces --config "target.'cfg(unix)'.runner = 'sudo --preserve-env=RUST_BACKTRACE'"
cargo test --test m8_run --config "target.'cfg(unix)'.runner = 'sudo --preserve-env=RUST_BACKTRACE'"
```

on a Linux machine that can be thrown away. If a test fails there, the
fault may be in the test, in this crate, or in both.
