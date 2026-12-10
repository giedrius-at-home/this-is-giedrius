# Part two: the same transfer over RDMA (optional, not tested)

Part one moved a file with your own transport over UDP: every byte
copied into a socket, through the kernel, out of a socket, and every
loss repaired by your code. Here the same file goes as RDMA WRITEs over
a reliable-connected (RC) queue pair, as in the lesson *RDMA: bypassing
the kernel*: the NIC does the reliability (the RC transport's
acknowledgements and retries), the target posts nothing but one
receive, and the writer learns that the data is in place from its
completion queue.

Nothing in this folder is run by `cargo test`. It is a checklist and a
measurement, and it is for two Linux machines of your own, each with an
RDMA device, such as the lab's two laptops joined by a cable: real
hardware, or software RoCE (`rxe`) over Ethernet, as in the lab *From a
handshake to soft RoCE*. Setting up a soft-RoCE link (`rdma link add
rxe0 type rxe netdev <interface>`) needs root and loads kernel modules
(`rdma_rxe` and the verbs modules), so do it only on machines that are
yours. Once it is there, `rdma link show` lists it, and `ibv_devinfo -v`
shows the GID table. With rxe, the GID of RoCE v2 over IPv4 is usually
index 1 (`::ffff:a.b.c.d`), and `active_mtu` is 1024.

## The rule on `unsafe`

The crate of part one forbids `unsafe` (`[lints.rust] unsafe_code =
"forbid"` in its `Cargo.toml`), and stays that way. Part two goes in a
crate of its own beside it, say `rdma-write/`, whose `Cargo.toml` says
`unsafe_code = "deny"` and allows it only where a verb needs it, each
`unsafe` block with a `// SAFETY:` comment saying why the memory it
hands to the NIC outlives the work request. A registered buffer the NIC
may write must not move or be freed while a work request names it:
this is the one thing the borrow checker cannot see for you.

## The libraries

- **`ibverbs` 0.9.2** (crates.io), bindings to libibverbs with a safe
  layer over the device, the PD, the CQ, registered memory and the QP's
  handshake. Its `-sys` crate builds rdma-core's libibverbs itself, so
  expect to need a C compiler, `cmake` and `libclang`.
- **`sideway` 0.4.3**, the alternative: newer bindings that follow the
  `ibv_wr_*` "extended" verbs, linked against the system's libibverbs.
- **C**, the fallback, given in full in `rdma_write.c` in this folder:
  the same transfer against libibverbs, about 330 lines. Use it when
  neither crate builds on your machine, or to check your Rust against it.
  It is for a lab of your own machines: the target allocates what the
  writer asks for, trusting it, and its hop limit of 1 reaches only a
  peer on the same link.

The two crates' descriptions are the course's reading of their pages,
not a build: neither crate was compiled for this course (the course's
machines could not fetch them). Read the documentation of the version
you pin on docs.rs before you write against it, and expect to check what
a safe wrapper promises about the lifetime of registered memory. The C
program, as it is now, was compiled and run on the laptops (Run 31 of
the course's run log; the table below).

```bash
gcc -O2 -Wall -o rdma_write rdma_write.c -libverbs
# on the target (here 10.42.0.1):
./rdma_write recv 18515 1
# on the writer:
./rdma_write send big.bin 10.42.0.1 18515 64 1
```

## The checklist

Each step is one call in the lesson's list; do them in order, and say
in your write-up which are system calls and which are not.

1. Open the device and allocate a protection domain.
2. Register the buffer: the writer's with local access only, the
   target's with `IBV_ACCESS_REMOTE_WRITE`. Keep the target's address
   and `rkey`.
3. Create a completion queue and an RC queue pair in that PD; move it
   to INIT.
4. Exchange, over a TCP connection, each side's QP number, first PSN,
   LID and GID, and the target's address, `rkey` and size.
5. Move both QPs to RTR (with the peer's numbers) and RTS.
6. On the target, post one receive: the WRITE WITH_IMM at the end
   consumes it.
7. On the writer, post RDMA WRITEs of a chunk each (64 KiB, say), at
   most a queue's depth outstanding; the last one is
   `IBV_WR_RDMA_WRITE_WITH_IMM`, its immediate the length. Poll the CQ
   for each completion, and stop at an error status.
8. On the target, poll the CQ for `IBV_WC_RECV_RDMA_WITH_IMM`, then
   compute the digest of the buffer (`fnv1a64`, as in `src/digest.rs`)
   and compare it with the writer's.
9. Tear down in reverse order: QP, CQ, MR, PD, device.

## The measure

Predict first: of the two ends, which uses more CPU time, and by how
much compared with part one's receiver?

Move the same file both ways: with part one's `rudp` (`rudp recv` on
the target, `rudp send` on the writer) and with RDMA. On each, record
the target's CPU time (user and system: `getrusage`, which the C program
prints, or `time` in the shell), the wall time and the goodput.

Registered memory is locked memory, and `ulimit -l` caps it; a buffer
above it fails at `ibv_reg_mr` (the program says so). On the course's
laptops `ulimit -l` is 8192 KiB, and in Run 26, with the program before
its last corrections, a 64 MiB file failed at registration with `Cannot
allocate memory` while a 6 MiB file went through. The corrected
program's 64 MiB attempt (Run 31) did not reach registration: the
writer's connection was refused. Keep the file under the limit, or
raise the limit in `/etc/security/limits.conf` if the machine is yours.

What the course measured between two laptops over a 1 Gb/s cable with
soft RoCE (rxe, RoCE v2, MTU 1024), a 6 MiB file, with the run each row
is from:

| | goodput | target's process CPU |
|---|---|---|
| `rdma_write` as it is now, 64 KiB WRITEs (Run 31) | 114.6 MB/s (917 Mb/s), 0.055 s | user 0.057 s, sys 0.006 s |
| `rudp`, Reno, no injected loss (Run 26, the reference before its last two corrections) | 185.6 Mb/s, 0.27 s | user 0.033 s, sys 0.036 s |

The RDMA target's user time is about its wall time because the C program
polls its completion queue without sleeping: that is the price of
polling, not of moving bytes. The bytes were moved by rxe in the
target's kernel, in softirq context, which the process's `getrusage`
does not count at all; `rudp`'s system time is its own `recv` calls and
their copies. With hardware RDMA the NIC does that work, and a target
that waits on a completion channel instead of polling uses almost no
CPU. Say which you measured.
