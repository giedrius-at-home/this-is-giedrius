//! Lesson 4: RDMA: bypassing the kernel.
//!
//! Its figures: an RDMA WRITE from one host into another stepped from the
//! registration to the completion, beside the same transfer over TCP
//! sockets, with the target NIC's checks that can refuse it; a burst of
//! SENDs against a receive queue, with RNR NAKs, go-back-N and the retry
//! count; the queue pairs and pinned receive memory of an all-to-all
//! against a NIC's cache of QP state; and the cost of registering a buffer
//! against the time to send it.
//!
//! The verbs, their arguments and their man-page text are from rdma-core
//! 61.0 (`libibverbs/man`, `librdmacm/man`, `libibverbs/examples/
//! rc_pingpong.c`, `providers/rxe/rxe.c`, `providers/mlx5/man`,
//! `providers/efa/man`, `Documentation/libibverbs.md`), read on 9
//! December 2026. Kernel behaviour is from Linux at tag v7.0:
//! `Documentation/infiniband/user_verbs.rst`, `include/rdma/ib_verbs.h`
//! and the software RoCE driver, `drivers/infiniband/sw/rxe/` (`rxe_resp.c`,
//! `rxe_comp.c`, `rxe_req.c`, `rxe_qp.c`, `rxe_mr.c`), which stands in for
//! the InfiniBand specification: that is not free, and was not read. NCCL
//! is quoted from its 2.32.3 documentation, GPUDirect RDMA from NVIDIA's
//! documentation for CUDA 13.5, iWARP from RFC 5040. Nothing that touches
//! RDMA was run: this server has no RDMA device. The read-only looks at
//! `/sys/class/infiniband`, `rdma`, `modinfo` and `ulimit` were run here.
//! Every rate, cost and size in the figures is the model's choice.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![rdma()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "rdma-write" => Box::new(Write::new(spec)),
        "rdma-send" => Box::new(Burst::new(spec)),
        "rdma-qp" => Box::new(Pairs::new(spec)),
        "rdma-reg" => Box::new(Register::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// The ring all-reduce of the course's running example: 2.6 GB of
/// gradients over 16 nodes, 2(N − 1)/N of it sent by each node.
fn step_bytes() -> f64 {
    2.0 * 15.0 / 16.0 * 2.6e9
}

/// One core's copy rate, GB/s (lesson 3).
const COPY_GBS: f64 = 10.0;

/// Seconds of one core's copying for a step over TCP: a copy out of the
/// sender's program and one into the receiver's, for 4.875 GB each way.
fn step_copy_s() -> f64 {
    2.0 * step_bytes() / (COPY_GBS * 1e9)
}

/// Seconds the step's bytes take on a 200 Gb/s wire.
fn step_wire_s() -> f64 {
    step_bytes() * 8.0 / 200e9
}

/// Lesson 3's price, in ns, of receiving one 64 KiB message on the target's
/// core, at an MTU of 1 500 with GRO and a sleeping reader: interrupts
/// shared by 64 frames at 1 µs, the driver 50 ns and GRO 20 ns a frame, IP
/// and TCP 400 ns a packet, one system call of 300 ns, the copy at 10 GB/s.
fn sockets_target_ns() -> f64 {
    let frames = (65_536.0_f64 / 1448.0).ceil();
    let packets = (frames / 45.0).ceil();
    1000.0 * frames / 64.0
        + 50.0 * frames
        + 20.0 * frames
        + 400.0 * packets
        + 300.0
        + 65_536.0 / COPY_GBS
}

/// The local ACK timeout of an RC queue pair, µs: 4.096 µs × 2^`code`.
fn ack_timeout_us(code: u32) -> f64 {
    4.096 * 2_f64.powi(i32::try_from(code).unwrap_or(0))
}

#[allow(clippy::too_many_lines)]
fn rdma() -> Lesson {
    let copy_s = step_copy_s();
    let wire_s = step_wire_s();
    let target = sockets_target_ns();
    let pingpong_ms = ack_timeout_us(14) / 1000.0;
    let nccl_s = ack_timeout_us(20) / 1e6;
    let clean = burst(6, true, 7);
    let one_short = burst(5, true, 7);
    let no_reposts = burst(5, false, 7);
    let fails = burst(5, true, 0);
    let node16 = qps(16, 4, Kind::Rc);
    let pinned16 = pinned(16, 4, Kind::Rc);
    let node256 = qps(256, 4, Kind::Rc);
    let pinned256 = pinned(256, 4, Kind::Rc);
    let srq16 = pinned(16, 4, Kind::Srq);
    let first8 = first_overflow(8, Kind::Rc);
    let first4 = first_overflow(4, Kind::Rc);
    let mib = 1_048_576.0;
    let two_mib = 2.0 * mib;
    let four_mib = 4.0 * mib;
    let reuse_needed = reuses_under(mib, PAGE_SMALL, 0.1);
    Lesson::new("networks", "rdma", "RDMA: bypassing the kernel", 30)
        .summary("Name the verbs objects and the calls that connect a queue pair, follow an RDMA WRITE from the doorbell to the completion with no system call, no copy and no target CPU, say which check refuses a bad one, predict an RNR stall, count queue pairs and pinned memory for an all-to-all, and size when registering a buffer pays.")
        .text(&format!(
            r#"
*Where the kernel costs time* ended on a bill. In a TCP all-reduce every byte crosses the kernel, and a core copies it. Count both ends for the running example: each node sends 4.875 GB a step and receives 4.875 GB, a copy out of the sender's program into its socket buffer and another out of the receiver's socket buffer into its program, at about 10 GB/s a core: 2 × 4.875 / 10 = {} core-seconds of `memcpy` per node per step, on top of the protocol work for every packet, for bytes the wire carries in {} s.

**Remote direct memory access**, RDMA, removes that work instead of shrinking it. It promises three things. A program on one machine reads or writes memory on another through the two NICs, and once the set-up is done:

- there is **no system call** on the data path: the program hands work to its NIC directly;
- there is **no copy** by a CPU: one NIC reads the bytes where they lie and the other writes them where they belong, both by DMA;
- for a one-sided operation, the **target's CPU is not involved**: its program does not even learn that the bytes arrived.

This lesson is about the objects that make that possible, the operations, what they cost, and what they assume of the network.
"#,
            tidy(copy_s, 3),
            tidy(wire_s, 3),
        ))
        .text(
            r#"
**The objects**, by the names of libibverbs, the user-space library of rdma-core (its man pages at release 61.0, which Ubuntu 26.04 ships). The kernel's side is the `ib_uverbs` module, which Linux 7.0 documents in `Documentation/infiniband/user_verbs.rst`, "Userspace verbs access".

- The **device context**, from `ibv_open_device`: an open RDMA device.
- A **protection domain**, PD, from `ibv_alloc_pd`: a group of objects. A queue pair reaches only memory registered in its own PD.
- A **memory region**, MR, from `ibv_reg_mr(pd, addr, length, access)`: a buffer the NIC may use. Registering pins its pages and yields two keys (`ibv_reg_mr(3)`): the **local key**, `lkey`, which "is used as the lkey field of struct ibv_sge when posting buffers", and the **remote key**, `rkey`, which "is used by remote processes to perform Atomic and RDMA operations". `access` says what a remote side may do: `IBV_ACCESS_REMOTE_WRITE`, `IBV_ACCESS_REMOTE_READ`, `IBV_ACCESS_REMOTE_ATOMIC`.
- A **completion queue**, CQ, from `ibv_create_cq`: where the NIC reports finished work.
- A **queue pair**, QP, from `ibv_create_qp`: a send queue and a receive queue, each tied to a CQ, with a transport type, `IBV_QPT_RC` for most of this lesson. A new QP is in state RESET, and `ibv_modify_qp` moves it on: to INIT (its port and access flags), to RTR, ready to receive (the peer's QP number, the peer's first packet sequence number, the path), and to RTS, ready to send (its own first sequence number, the ACK timeout, the retry counts). The man page lists the attributes each move requires.
- **Work requests**, posted with `ibv_post_send` and `ibv_post_recv`, and **completions**, taken with `ibv_poll_cq`.

The sequence in C, the calls as the man pages give them (not compiled here: this server has neither the library nor a device):

```c
struct ibv_device **list = ibv_get_device_list(NULL);
struct ibv_context *ctx = ibv_open_device(list[0]);
struct ibv_pd *pd = ibv_alloc_pd(ctx);
struct ibv_mr *mr = ibv_reg_mr(pd, buf, 65536,
        IBV_ACCESS_LOCAL_WRITE | IBV_ACCESS_REMOTE_WRITE);
struct ibv_cq *cq = ibv_create_cq(ctx, 64, NULL, NULL, 0);
struct ibv_qp_init_attr init = {
    .send_cq = cq, .recv_cq = cq, .qp_type = IBV_QPT_RC,
    .cap = { .max_send_wr = 64, .max_recv_wr = 64,
             .max_send_sge = 1, .max_recv_sge = 1 },
};
struct ibv_qp *qp = ibv_create_qp(pd, &init);
/* RESET -> INIT -> RTR -> RTS with ibv_modify_qp, as rc_pingpong.c does */

struct ibv_sge sge = { .addr = (uintptr_t)buf, .length = 65536,
                       .lkey = mr->lkey };
struct ibv_send_wr wr = {
    .wr_id = 1, .sg_list = &sge, .num_sge = 1,
    .opcode = IBV_WR_RDMA_WRITE, .send_flags = IBV_SEND_SIGNALED,
    .wr.rdma = { .remote_addr = peer_addr, .rkey = peer_rkey },
}, *bad;
ibv_post_send(qp, &wr, &bad);
struct ibv_wc wc;
while (ibv_poll_cq(cq, 1, &wc) == 0)
    ;  /* spin until the NIC reports it */
/* wc.status is IBV_WC_SUCCESS, or says what went wrong */
```

`peer_addr` and `peer_rkey` are the other side's buffer and key: it must send them before anyone can write to it.
"#,
        )
        .order(
            "setup",
            "Put these calls in the order a program must make them before its first RDMA WRITE goes out.",
            &[
                "ibv_alloc_pd on the open device",
                "ibv_create_qp in that protection domain",
                "ibv_modify_qp to INIT",
                "ibv_modify_qp to RTR, with the peer's QP number and first PSN",
                "ibv_modify_qp to RTS",
                "ibv_post_send",
            ],
            "A QP is created inside a protection domain, so the PD comes first, and a new QP is in RESET. The man page of `ibv_modify_qp` gives the only way forward for an RC QP, \"Reset --> Init --> RTR --> RTS\", with the attributes each step requires: INIT needs the port and the access flags; RTR needs `IBV_QP_DEST_QPN` and `IBV_QP_RQ_PSN`, facts about the *other* side, which is why the two programs must have talked before this step; RTS needs the QP's own `IBV_QP_SQ_PSN`, its timeout and retry counts. Only a QP in RTS sends.
\nThe tempting mistake is to think RTR comes after the first send, as if the QP learned its peer from the traffic. The man page's table for an RC QP names the peer among the attributes the move to RTR requires: \"RTR: IBV_QP_STATE, IBV_QP_AV, IBV_QP_PATH_MTU, IBV_QP_DEST_QPN, IBV_QP_RQ_PSN, IBV_QP_MAX_DEST_RD_ATOMIC, IBV_QP_MIN_RNR_TIMER\". Without the peer's QP number and PSN the QP cannot reach RTR, so it cannot receive at all.",
        )
        .hint("A QP lives inside a PD. And RTR is the step that needs facts about the other side.")
        .text(
            r#"
**How the kernel is bypassed.** `user_verbs.rst`: "Userspace communicates with the kernel for slow path, resource management operations via the /dev/infiniband/uverbsN character devices. Fast path operations are typically performed by writing directly to hardware registers mmap()ed into userspace, with no system call or context switch into the kernel."

So the set-up is system calls: opening the device, allocating the PD, registering memory, creating and moving the QP are each a system call on that file. The kernel keeps track of every object, "so that kernel pointers are never exposed to userspace" and so that it can clean up when the process exits. The data path is not: `ibv_post_send` writes the work request into the send queue, which is memory the NIC reads, and then writes to the **doorbell**, a register of the NIC mapped into the program's address space, to say there is work. Completions come back the same way: the NIC writes them into the CQ in memory, and `ibv_poll_cq` reads them there.

There is one exception you will meet. Software RoCE, the kernel driver `rdma_rxe` that the lab uses, has no hardware to ring. In rdma-core 61.0, `providers/rxe/rxe.c`, its doorbell, `post_send_db`, is a `write()` to the device file: a system call for every post. It speaks the verbs, so programs run unchanged, but it costs what a kernel path costs; and on the target it is the kernel, on the target's CPU, that checks the keys, writes the bytes and acknowledges: the one-sided promise holds only with hardware.

**On this server** there is no RDMA device. The core module, `ib_core`, is loaded and the soft RoCE driver is on disk, but adding a soft RoCE link needs root:

```
$ ls /sys/class/infiniband
$ rdma link show
$ lsmod | grep ib_core
ib_core               573440  0
$ modinfo rdma_rxe | grep -E '^(filename|description|depends)'
filename:       /lib/modules/7.0.0-1017-oracle/kernel/drivers/infiniband/sw/rxe/rdma_rxe.ko.zst
description:    Soft RDMA transport
depends:        ib_uverbs,ib_core,udp_tunnel,ip6_udp_tunnel
$ ulimit -l
8192
```

The directory is there but empty: `ib_core` is loaded (running `rdma` loads it by itself, through its netlink alias: `modinfo ib_core` lists `alias: net-pf-16-proto-20`, NETLINK_RDMA), but no RDMA device is registered. `rdma link show` (iproute2 6.19.0) printed nothing: no links. The last line comes back below.
"#,
        )
        .text(
            r#"
**The operations.** A work request names one (`ibv_post_send(3)`, `ibv_wr_post(3)`):

- **SEND** and **RECEIVE**, two-sided. The receiver has posted buffers with `ibv_post_recv`; each arriving SEND fills the next one, and the receiver gets a completion.
- **RDMA WRITE**, one-sided. The sender names a remote address and an `rkey`, and the target's NIC writes the bytes there. No receive is used and the target gets no completion.
- **RDMA READ**, one-sided: bytes of remote memory come back into a local buffer.
- **RDMA WRITE with immediate**: a write that carries 32 bits more, and "causes the remote side to get a IBV_WC_RECV_RDMA_WITH_IMM containing the 32 bits of immediate data". It uses a posted receive, and it is how a writer tells the target that the data is there.
- **Atomics**, compare-and-swap and fetch-and-add on 64 bits of remote memory, with a warning: they "are only atomic so long as all writes to memory go only through the same RDMA hardware. It is not atomic with writes performed by the CPU".

One-sided does not mean unchecked. The first packet of a WRITE carries the remote address, the `rkey` and the whole length, and the target's NIC checks them before it writes a byte. The kernel's software RoCE driver shows the checks in code (Linux 7.0, `drivers/infiniband/sw/rxe`): `lookup_mr` in `rxe_mr.c` refuses a key with no region behind it, a region of another PD, or one registered without the access asked for, and `mr_check_range` refuses an address range outside the region. On a reliable connection a refusal goes back as a NAK, the sender's work request completes with `IBV_WC_REM_ACCESS_ERR`, and in rxe both QPs go to the error state.
"#,
        )
        .figure(
            fig("rdma-write"),
            &format!(
                "Host A writes 64 KiB into host B's memory. Press Next step to go through it: first the set-up, done once, then the data path. Pick RDMA WRITE or TCP sockets for the same 64 KiB, and pick a fault at B to see which check refuses the write. Each host's rows are its program's memory, its queues (or its socket buffer), its kernel and its NIC; the counts below are of the data path. B's CPU time under sockets is lesson 3's model for a 64 KiB message at an MTU of 1 500: {}.",
                ns_label(target)
            ),
        )
        .goal(
            "quiet",
            "Complete an RDMA WRITE in which B's CPU does nothing at all.",
            fig("rdma-write"),
            "path=rdma&ok=1&target_cpu=0",
            &format!(
                "Nine presses with RDMA WRITE and no fault. On the data path: 0 system calls, 0 copies by a CPU, 0 interrupts, and B's CPU did nothing; A's CPU wrote a work request, rang the doorbell and read one completion. Pick TCP sockets and step the same 64 KiB: two system calls, two copies, an interrupt on each side, and about {} of B's core in lesson 3's prices.
\nRDMA did not make the work vanish. The set-up still went through the kernel, four of them counted here (the two registrations and the key exchange); opening the device, the PD, the CQ, the QP and its three moves are more, paid once for buffers used again and again. And the work moved to the NICs: they check keys, cut packets, acknowledge and retransmit. One more thing is missing on B's side: any word that the bytes arrived. B's program must learn it another way: a WRITE with immediate, a SEND after the WRITE, or a flag in the data that it polls.",
                ns_label(target)
            ),
        )
        .hint("Keep the fault at none and step to the end. Then try the same with TCP sockets to compare.")
        .goal(
            "refuse",
            "Now make an RDMA WRITE fail at B's NIC.",
            fig("rdma-write"),
            "path=rdma&refused=1",
            "Any of the three faults does it, and each fails a different check at B's NIC. A wrong rkey fails the lookup: no region of B's has that key. 64 KiB into a 32 KiB region fails the range check, `mr_check_range`, since the first packet names the whole length. A region registered without `IBV_ACCESS_REMOTE_WRITE` fails the access check inside `lookup_mr`. In each case nothing is written, B's NIC sends a NAK, and A's work request completes with `IBV_WC_REM_ACCESS_ERR`.
\nThis is what makes one-sided operations safe to offer: B decided, when it registered, which bytes a remote side may touch and how, and its NIC enforces that on every request without asking B's CPU.",
        )
        .hint("Pick one of the faults, keep RDMA WRITE, and step through to the completion.")
        .choice(
            "whichcheck",
            "B registered a 32 KiB region with `IBV_ACCESS_REMOTE_WRITE` and sent A its address and rkey. A posts an RDMA WRITE of 64 KiB to that address with that rkey, on an RC queue pair. What does A's completion say?",
            &[
                "IBV_WC_REM_ACCESS_ERR: B's NIC refused it at the range check, and nothing was written",
                "IBV_WC_SUCCESS: the first 32 KiB were written and the rest dropped",
                "IBV_WC_REM_INV_REQ_ERR: the message was too long for B's receive buffer",
                "IBV_WC_LOC_PROT_ERR: A's NIC refused it before sending",
            ],
            0,
            "The first packet of the WRITE carries the address, the rkey and the length of all 64 KiB, and B's NIC checks the whole range against the region before it writes anything. In rxe, `mr_check_range` fails, the responder answers with a NAK of class \"remote access error\", and the requester completes the work request with `IBV_WC_REM_ACCESS_ERR`.
\n`IBV_WC_REM_INV_REQ_ERR` is the tempting one: it is what a *SEND* gets when it is longer than the buffer the receiver posted (rxe's `RESPST_ERR_LENGTH`), but a WRITE uses no posted buffer. `IBV_WC_LOC_PROT_ERR` is about A's own side, its lkey and its buffer, which are fine here. And the range check refuses it whole: nothing is written. (A write that fails later, after the retries run out, can leave part of the buffer written; on error, the target's buffer is not to be trusted.)",
        )
        .text(&format!(
            r#"
**Two-sided: SEND and the receive queue.** A SEND carries no address. It lands in the next buffer the receiver posted with `ibv_post_recv`, in order, and if the receiver has posted none, an RC responder cannot drop it silently. It answers **receiver not ready**, an RNR NAK, and the sender waits and tries again. The software RoCE driver shows the rules (Linux 7.0):

- The NAK carries the receiver's `min_rnr_timer`, a 5-bit code for how long to wait. `rc_pingpong.c` in rdma-core sets 12, which `include/rdma/ib_verbs.h` names `IB_RNR_TIMER_000_64` and `rxe_comp.c` turns into 640 µs.
- The sender's `rnr_retry`, set on the move to RTS, counts the retries. `rxe_comp.c` takes one away for each RNR NAK, "if (qp->comp.rnr_retry != 7)": so 7 means for ever, and `rc_pingpong.c` sets 7. And an ACK sets the count back to the full value (`reset_retry_counters`), so it counts RNR NAKs in a row, not in all.
- When none is left, the work request completes with `IBV_WC_RNR_RETRY_EXC_ERR`, the QP goes to the error state, and every request queued behind it completes with `IBV_WC_WR_FLUSH_ERR`.

And RC delivers in order. Once message 5 is refused, messages 6, 7 and 8, already on the wire, arrive out of sequence, and the responder answers the first with a sequence-error NAK and drops them (`check_psn` in `rxe_resp.c`). After the wait, the sender starts again from message 5: `req_retry` in `rxe_req.c` rewinds to the oldest request not yet acknowledged. That is **go-back-N**.

A receiver must therefore keep receives posted ahead of the traffic. `ibv_rc_pingpong` posts {} of them by default (`rx_depth = 500` in `rc_pingpong.c`; its man page says 1000, the code and its `--help` say 500).
"#,
            grouped(500),
        ))
        .figure(
            fig("rdma-send").set("posted", 2),
            "Host A sends a burst of 8 SENDs of 4 KiB over one RC queue pair to host B, one arriving every microsecond. Set how many receives B's program posted before the burst, whether it posts a fresh one after it has handled each message (2.5 µs a message), and the sender's rnr_retry. Each row is one try of the sender, starting with the oldest message not yet delivered: ok (it found a receive), RNR (the queue was empty), drop (out of sequence after the RNR), error or flush. The RNR wait is 640 µs, `min_rnr_timer` 12 as in rc_pingpong.c, and a NAK is taken to reach the sender at once: the model's choices.",
        )
        .goal(
            "posted",
            "With B's program reposting and rnr_retry at 7, find the smallest number of receives posted before the burst that lets all eight sends through without a single RNR NAK.",
            fig("rdma-send").set("posted", 2),
            "posted=6&reposts=1&clean=1",
            &format!(
                "Six. Messages arrive every microsecond, and the program gives a receive back only every 2.5 µs, so it falls behind: by the eighth arrival, at 8 µs, it has reposted 2, and 6 + 2 = 8 receives cover 8 messages. With 5 the eighth message finds the queue empty: one RNR NAK, a wait of 640 µs, and the burst takes {} instead of {}, about {} times longer for one missing buffer.
\nWithout reposting it takes all 8. With 5 and no reposting the three last messages never find a receive, and with rnr_retry 7 the sender tries for ever ({} tries shown, still stuck). With 5 and rnr_retry 0, the first RNR NAK is fatal: message {} completes with `IBV_WC_RNR_RETRY_EXC_ERR` and the QP is in error. This is why receivers post deep, and why a process that receives from many senders, over many QPs, lets them share one deep queue: the shared receive queue of the next section.",
                us_label(one_short.done_at.unwrap_or(0.0)),
                us_label(clean.done_at.unwrap_or(0.0)),
                tidy(one_short.done_at.unwrap_or(0.0) / clean.done_at.unwrap_or(1.0), 0),
                no_reposts.tries.len(),
                fails.error_at.map_or(0, |k| k + 1),
            ),
        )
        .hint("Count the reposts B's program has made by the time the eighth message arrives.")
        .text(&format!(
            r#"
**Transports.** A QP's type is fixed when it is created (`ibv_create_qp(3)`):

- **RC**, reliable connected: one QP talks to exactly one remote QP. The NICs acknowledge, retransmit and deliver in order, and every operation is allowed: SEND, RDMA WRITE and READ, atomics.
- **UC**, unreliable connected: connected, but nothing is acknowledged; SEND and WRITE, no READ or atomics.
- **UD**, unreliable datagram: one QP sends to any QP, each work request naming its destination (the `ud` part of `struct ibv_send_wr`); SEND only, of one MTU at most, with no guarantee of delivery.

The table in `ibv_post_send(3)` gives exactly which opcodes each type takes. RC is the default because it is the only one of these three that gives a program one-sided operations *and* reliability in the NIC. Its price is state: a QP for every peer, on both ends, each with its queues, sequence numbers and timers, which the NIC must keep at hand. In an **all-to-all**, where each of N processes talks to every other, each process needs N − 1 QPs and the job N(N − 1): 64 processes need 63 each, {} in all. A ring all-reduce needs only two neighbours per process; a shuffle, as in a Spark job, or `MPI_Alltoall`, needs them all.

Vendors answer the square with transports of their own. NVIDIA's mlx5 NICs have **dynamically connected** QPs: one initiator QP, a DCI, reaches any target, each work request naming the target's DCT number (`mlx5dv_create_qp(3)` and `mlx5dv_wr_post(3)` in rdma-core). AWS's EFA has **SRD**, which "provides reliable out-of-order delivery, transparently utilizing multiple network paths to reduce network tail latency", with an interface "similar to UD" (`efadv_create_qp_ex(3)`). RDMA also runs over TCP, as iWARP, whose RFC 5040 protocol "enables a kernel bypass implementation"; and over UDP, as RoCEv2. The next lesson compares the fabrics.
"#,
            grouped(64 * 63),
        ))
        .figure(
            fig("rdma-qp"),
            &format!(
                "QP state and pinned receive memory on one node for an all-to-all in which each process connects to every process on the other nodes (on its own node, processes talk through shared memory). Slide the nodes, or press −1 and +1; pick the processes a node and the transport. The model's choices: a NIC that keeps the state of {} QPs in its cache (1 MiB at 256 bytes a QP), a receive queue of 64 buffers of 8 KiB for each RC QP, and one shared or datagram queue of {} buffers of 8 KiB for each process.",
                grouped(CACHE_QPS.into()),
                grouped(SHARED_DEPTH.into()),
            ),
        )
        .goal(
            "overflow",
            "With 8 processes a node over RC, find the smallest job whose QP state no longer fits the NIC's cache.",
            fig("rdma-qp"),
            "ppn=8&kind=rc&first=1",
            &format!(
                "{} nodes. Each of the 8 processes has a QP to each of the 8 processes on every other node: 8 × 8 × (n − 1) = 64(n − 1) QPs a node. 64 × 64 = 4 096 fits the cache exactly at 65 nodes; at 66, 64 × 65 = 4 160 do not. With 4 processes a node it first overflows at {} nodes, since the count goes as the square of the processes a node.
\nIn the model, a QP whose state is not in the cache must be fetched from host memory over PCIe before its packet can be handled, which is what dynamically connected QPs and SRD are built to avoid. A shared receive queue does not help here: it shares the buffers, not the QP state. Pick UD and the count is 8 a node at any size; the price is SENDs of one MTU and reliability that the program must bring itself.",
                first8, first4,
            ),
        )
        .hint("Per node: processes a node × processes on the other nodes. When does that pass 4 096?")
        .number(
            "pinned",
            "The running example's 16 nodes run 4 processes each, one per GPU. Suppose they exchange all-to-all over RC, every process with every process on other nodes, and each QP's receive queue holds 64 buffers of 8 KiB, all registered. How many MiB of receive buffers does each node pin?",
            pinned16 / mib,
            "MiB",
            &format!(
                "{} MiB. Each of the 4 processes has a QP to each of the 60 processes on the other 15 nodes: 4 × 60 = {} QPs a node, and each pins 64 × 8 KiB = 512 KiB: {} × 512 KiB = {} KiB = {} MiB.
\nIt grows with the job. On 256 nodes it is {} QPs and {} MiB a node, for buffers that are mostly empty. A **shared receive queue** (`ibv_create_srq`) lets all of a process's QPs take buffers from one queue, sized for the traffic and not for the number of peers: with {} buffers of 8 KiB a process, {} MiB a node at any size. The tempting 7.5 MiB counts one QP per remote node, 15 of them; but a QP joins two processes, so each of the 4 processes needs its own QP to each of the 60.",
                tidy(pinned16 / mib, 0),
                node16,
                node16,
                grouped((pinned16 / 1024.0) as u128),
                tidy(pinned16 / mib, 0),
                grouped(node256.into()),
                grouped((pinned256 / mib) as u128),
                grouped(SHARED_DEPTH.into()),
                tidy(srq16 / mib, 0),
            ),
        )
        .hint("QPs a node = processes a node × processes on the other nodes; each QP pins 64 × 8 KiB.")
        .text(
            r#"
**Connecting.** Before RTR a QP needs facts about the other side: its QP number, its first packet sequence number, its address. RDMA cannot carry them, since nothing is connected yet, so they go **out of band**. `rc_pingpong.c` opens a TCP connection (port 18515 by default) and writes one string each way, `"%04x:%06x:%06x:%s"`: the port's LID, the QP number, the PSN and the GID. An RDMA WRITE also needs the peer's address and rkey, sent the same way.

The **RDMA connection manager**, `librdmacm`, does this for you with calls modelled on sockets: `rdma_cm(7)`, "a communication manager used to setup reliable, connected and unreliable datagram data transfers", which names peers by IP address. Its test program is `rping`. On the lab's two laptops, in part two, after enabling soft RoCE, these are the commands, from the man pages of rdma-core 61.0 and iproute2 6.19.0 (not run here; the interface name and addresses are examples):

```
sudo modprobe rdma_rxe
sudo rdma link add rxe0 type rxe netdev enp0s31f6
rdma link show
ibv_devices
ibv_devinfo -d rxe0 -v
ibv_rc_pingpong -d rxe0 -g 1
ibv_rc_pingpong -d rxe0 -g 1 192.168.1.10
rping -s -a 192.168.1.10 -v -C 3
rping -c -a 192.168.1.10 -v -C 3
```

`rdma link add NAME type TYPE netdev NETDEV` is the form `rdma link help` printed here; NETDEV is the laptop's wired interface, from `ip -br link`. `ibv_devinfo -v` prints the port's GID table, each entry with its type, "RoCE v1" or "RoCE v2"; `-g` names the index of the entry that holds the laptop's IPv4 address. The first `ibv_rc_pingpong` waits as the server; the second, on the other laptop, names the first. `rping -s` is the server, bound to its own address, and `rping -c` the client.
"#,
        )
        .text(
            r#"
**What registration costs.** `ibv_reg_mr` is a system call, and the kernel does real work in it. `user_verbs.rst`: "Direct userspace I/O requires that memory regions that are potential I/O targets be kept resident at the same physical address. The ib_uverbs module manages pinning and unpinning memory regions via get_user_pages() and put_page() calls." Every page is pinned, and the NIC is given the region's page addresses for its own translation table: it works with the program's virtual addresses, and must turn them into physical ones without the CPU's help.

Pinned pages are counted: the module "checks that unprivileged processes do not exceed their RLIMIT_MEMLOCK limit". rdma-core's `Documentation/libibverbs.md` says the limit covers "all of your registered memory regions as well as the memory used internally by IB resources such as queue pairs (QPs) and completion queues (CQs)", and tells you to raise a small `ulimit -l`. On this server it is 8 192 KiB: one 8 MiB buffer at most, less once the queues are counted. A node that registers gigabytes for training has it raised.

So programs register once and reuse. NCCL, by default, moves data through internal buffers of its own; its **user buffer registration** "allows NCCL to directly send/receive/operate data through the user buffer without extra internal copy (zero-copy)", once the program has registered its buffers with `ncclCommRegister` (NCCL 2.32.3).
"#,
        )
        .figure(
            fig("rdma-reg"),
            "The cost of registering a buffer against the time to send it once over a 200 Gb/s link, for sizes from 4 KiB to 1 GiB. Registering costs 10 µs, the system call and the NIC's table entry, plus 250 ns for each page pinned and translated: the model's choices, not a measurement; real costs depend on the NIC, the driver and the kernel. Pick the page size; slide the message size and how many messages share one registration. The plot is registration time over wire time per message, on a log scale; the dashed line is 10%.",
        )
        .goal(
            "pays",
            "With 2 MiB huge pages and a fresh registration for every message, find the smallest message size at which registering adds less than 10%.",
            fig("rdma-reg"),
            "pages=2m&reuse=1&smallest=1",
            &format!(
                "4 MiB. Registering 4 MiB takes 10 µs + 2 × 0.25 µs = 10.5 µs and sending it {}: {}%. At 2 MiB it is 10.25 µs against {}, {}%. With huge pages the per-page part is tiny and the fixed 10 µs is what must be hidden, so the message must take ten times as long on the wire.
\nNow pick 4 KiB pages: no size gets under 10%. Each page costs 250 ns to register and 163.84 ns to send at 200 Gb/s, so registration costs at least {}% of every message, however large. Per-message registration is a loss with small pages, and that is the case to plan for: reuse.",
                us_label(wire_ns(four_mib) / 1000.0),
                tidy(100.0 * overhead(four_mib, PAGE_HUGE, 1), 1),
                us_label(wire_ns(two_mib) / 1000.0),
                tidy(100.0 * overhead(two_mib, PAGE_HUGE, 1), 1),
                tidy(100.0 * REG_PAGE_NS / wire_ns(PAGE_SMALL), 0),
            ),
        )
        .hint("Pick the huge pages, keep one message per registration, and slide the size up until the point drops under the dashed line.")
        .number(
            "reuse",
            "With 4 KiB pages, a 1 MiB buffer is registered and then sent again and again over the 200 Gb/s link. How many messages must share one registration for it to add less than 10% to each?",
            f64::from(reuse_needed),
            "messages",
            &format!(
                "{}. Registering 1 MiB is 10 µs + 256 pages × 0.25 µs = {}; sending it takes 1 048 576 × 8 / 200 ns = {}. Shared by n messages, the overhead is {} / (n × {}), which is under 10% when n > {}: so {}. At 17 it is {}%.
\nThe answer to remember is the shape: registration is about as dear as sending the bytes once or twice, so a buffer used once should not be registered at all (copy it into one that is), and a buffer used often should be registered once. That is what NCCL's internal buffers and its user buffer registration do.",
                reuse_needed,
                us_label(reg_ns(mib, PAGE_SMALL) / 1000.0),
                us_label(wire_ns(mib) / 1000.0),
                us_label(reg_ns(mib, PAGE_SMALL) / 1000.0),
                us_label(wire_ns(mib) / 1000.0),
                tidy(reg_ns(mib, PAGE_SMALL) / (0.1 * wire_ns(mib)), 2),
                reuse_needed,
                tidy(100.0 * reg_ns(mib, PAGE_SMALL) / (17.0 * wire_ns(mib)), 1),
            ),
        )
        .hint("Registration time over (n × wire time) < 0.1: solve for n and round up.")
        .with(fig("rdma-reg").set("size", 1_048_576))
        .text(
            r#"
**Waiting for a completion.** `ibv_poll_cq` never blocks: it returns the completions the queue holds, perhaps none. A program that spins on it sees a completion as soon as the NIC writes it, and uses a whole core to do so: the same trade as busy polling in *Where the kernel costs time*. The other way is events. `ibv_req_notify_cq` asks for one, and `ibv_get_cq_event` "waits for the next completion event in the completion event channel", asleep in the kernel until the NIC's interrupt. The request is "one shot": after each event the program asks again and then empties the CQ with `ibv_poll_cq`, since more may have arrived meanwhile. `ibv_rc_pingpong` polls by default; `-e` makes it "sleep while waiting for work completion events".

**GPUDirect RDMA.** Gradients live in GPU memory. Without help the NIC reaches them only after a copy into pinned host memory: a trip over PCIe and a pass through the host's memory. NVIDIA's documentation (for CUDA 13.5): "GPUDirect RDMA is a technology introduced in Kepler-class GPUs and CUDA 5.0 that enables a direct path for data exchange between the GPU and a third-party peer device using standard features of PCI Express", network interfaces first among its examples. The NIC then DMAs straight from the GPU's memory, registered like any region. `ibv_reg_dmabuf_mr` "registers a dma-buf based memory region", and NCCL 2.32.3 uses it by default (`NCCL_DMABUF_ENABLE` is 1): "The Linux dma-buf subsystem allows GPU Direct RDMA capable NICs to read and write CUDA buffers directly without CPU involvement." That is how NCCL moves gradients between nodes. The catch is the PCIe tree of *More than one GPU in a machine*: the documentation warns that "the two devices must share the same upstream PCI Express root complex", and NCCL's `NCCL_NET_GDR_LEVEL` sets how far apart a GPU and a NIC may be for it, from `LOC`, "Never use GPU Direct RDMA", through `PIX`, "on the same PCI switch", to `SYS`, "even across the SMP interconnect between NUMA nodes". Which NIC sits under which switch decides it.
"#,
        )
        .text(&format!(
            r#"
**What RDMA assumes of the network.** RC's reliability lives in the NIC, and it is simple. Every packet has a sequence number and the responder accepts only the next one. A lost packet that no later packet reveals is noticed only when its acknowledgement does not come within the **local ACK timeout**, and then the sender resends everything from the oldest unacknowledged request: go-back-N again. The timeout is the QP's `timeout` attribute, set on the move to RTS, a 5-bit code: NCCL's documentation gives it as "4.096 µs * 2 ^ timeout", and so does a comment in `rxe_qp.c`, "According to the spec, timeout = 4.096 * 2 ^ attr->timeout [us]" (the specification itself is not free, and was not read). `rc_pingpong.c` sets 14: 4.096 µs × 2¹⁴ = {} ms. NCCL 2.32.3's `NCCL_IB_TIMEOUT` is 20 by default, with `NCCL_IB_RETRY_CNT` 7. The two sources differ on what a retry count of 7 means: `rxe_comp.c` takes a retry away only "if (qp->comp.retry_cnt != 7)", so under rxe 7 never gives up, while NCCL's documentation counts 7 retries, "30 seconds" in all.

Compare TCP in *TCP: reliability and congestion control*: SACK, fast retransmit after three duplicate ACKs, a retransmission timeout from measured round trips with a floor of 200 ms. RC has none of that. A gap is noticed when the next packet arrives out of sequence: the responder sends a sequence-error NAK and the sender goes back N from the lost packet, resending everything after it. If nothing follows the lost packet, or the NAK is lost too, only the timeout reveals it. The design is right only on a fabric that almost never drops a packet.
"#,
            tidy(pingpong_ms, 1),
        ))
        .about(
            "acktimeout",
            "NCCL 2.32.3 sets the ACK timeout code to 20 by default. How many seconds does an RC sender wait for a lost packet's acknowledgement before it resends?",
            nccl_s,
            0.01,
            "s",
            &format!(
                "{} s: 4.096 µs × 2²⁰ = 4.096 × 1 048 576 µs = {} µs. NCCL's own table says \"4.3 seconds\", and with `NCCL_IB_RETRY_CNT` 7, \"30 seconds\" before NCCL raises an error. The running example's step puts its 4.875 GB on the wire in {} s: a lost packet that no later packet reveals stalls that QP for about {} steps' worth of transfer.
\nWhy so long? A timeout shorter than the worst delay in the fabric resends packets that were only queued, and NCCL says a larger value \"can help on very large networks\". The timeout is there for failures, not for congestion: RC leaves it to the fabric not to drop packets at all. How InfiniBand and RoCE manage that is the next lesson.",
                tidy(nccl_s, 2),
                grouped(ack_timeout_us(20).round() as u128),
                tidy(wire_s, 3),
                tidy(nccl_s / wire_s, 0),
            ),
        )
        .hint("4.096 µs × 2 to the power 20.")
        .text(
            "**What you can do now**

- Name the verbs objects, device context, PD, MR with its lkey and rkey, CQ and QP, and the calls that create them and take a QP from RESET through INIT and RTR to RTS.
- Say which calls go through the kernel and which do not, and what the doorbell is.
- Follow an RDMA WRITE from the work request to the completion, count its system calls, copies and interrupts against a TCP transfer, and say which check at the target refuses a bad one.
- Predict what an empty receive queue does to a burst of SENDs: RNR NAKs, the wait, go-back-N, and the error when the retries run out.
- Count the QPs and pinned memory of an all-to-all over RC, and say what a shared receive queue, UD, DC and SRD change.
- Size when registering a buffer pays, and why buffers are registered once and reused.
- Compute an RC queue pair's ACK timeout from its code, and say why RC needs a fabric that does not drop.

Next: the fabrics RDMA runs on.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A whole number, grouped.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
}

/// A time in nanoseconds as people say it.
fn ns_label(ns: f64) -> String {
    if ns < 999.5 {
        format!("{} ns", tidy(ns, 0))
    } else {
        us_label(ns / 1000.0)
    }
}

/// A time in microseconds as people say it.
fn us_label(us: f64) -> String {
    if us < 99.95 {
        format!("{} \u{00b5}s", tidy(us, 1))
    } else if us < 999.5 {
        format!("{} \u{00b5}s", tidy(us, 0))
    } else if us < 999_500.0 {
        format!("{} ms", tidy(us / 1000.0, 2))
    } else {
        format!("{} s", tidy(us / 1e6, 2))
    }
}

// An RDMA WRITE, step by step: rdma-write.

/// How A's bytes reach B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Rdma,
    Tcp,
}

/// What is wrong at B, for an RDMA WRITE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Key,
    Range,
    Access,
}

impl Fault {
    const ALL: [Self; 4] = [Self::None, Self::Key, Self::Range, Self::Access];

    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Key => "key",
            Self::Range => "range",
            Self::Access => "access",
        }
    }

    /// The check at B's NIC that refuses the write.
    fn check(self) -> &'static str {
        match self {
            Self::None => "no check",
            Self::Key => "the key lookup",
            Self::Range => "the range check",
            Self::Access => "the access check",
        }
    }
}

// The parts of the drawing a stage lights.
const A_MEM: u16 = 1;
const A_Q: u16 = 1 << 1;
const A_K: u16 = 1 << 2;
const A_NIC: u16 = 1 << 3;
const B_MEM: u16 = 1 << 4;
const B_Q: u16 = 1 << 5;
const B_K: u16 = 1 << 6;
const B_NIC: u16 = 1 << 7;
const WIRE: u16 = 1 << 8;
const WIRE_BACK: u16 = 1 << 9;

/// What the transfer has cost so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    /// System calls of the set-up, paid once.
    setup: u32,
    calls_a: u32,
    calls_b: u32,
    /// Passes over the bytes by a CPU.
    copies: u32,
    irq_a: u32,
    irq_b: u32,
    /// Whether B's CPU has done anything for this transfer.
    b_cpu: bool,
}

impl Tally {
    fn add(&mut self, more: &Tally) {
        self.setup += more.setup;
        self.calls_a += more.calls_a;
        self.calls_b += more.calls_b;
        self.copies += more.copies;
        self.irq_a += more.irq_a;
        self.irq_b += more.irq_b;
        self.b_cpu |= more.b_cpu;
    }
}

/// One step of the transfer.
#[derive(Clone, Debug, PartialEq)]
struct Stage {
    says: &'static str,
    more: &'static str,
    lit: u16,
    adds: Tally,
}

fn stage(says: &'static str, more: &'static str, lit: u16, adds: Tally) -> Stage {
    Stage {
        says,
        more,
        lit,
        adds,
    }
}

/// The steps of the transfer for a path and a fault.
fn stages(path: Path, fault: Fault) -> Vec<Stage> {
    let none = Tally::default();
    match path {
        Path::Rdma => {
            let ok = fault == Fault::None;
            vec![
                stage(
                    "Set-up: A and B each register a buffer, ibv_reg_mr",
                    "two system calls; the NICs learn the pages and keys",
                    A_MEM | A_K | A_NIC | B_MEM | B_K | B_NIC,
                    Tally { setup: 2, ..none },
                ),
                stage(
                    "Set-up: B sends A its buffer's address and rkey",
                    "out of band, over TCP: two more system calls",
                    A_K | B_K,
                    Tally { setup: 2, ..none },
                ),
                stage(
                    "A writes a work request into its send queue",
                    "RDMA WRITE, 64 KiB, B's address and rkey",
                    A_MEM | A_Q,
                    none,
                ),
                stage(
                    "A rings the doorbell: one store to the NIC",
                    "a NIC register mapped into A's address space",
                    A_Q | A_NIC,
                    none,
                ),
                stage(
                    "A's NIC reads the request, then the bytes, by DMA",
                    "it checks A's lkey; A's CPU is free",
                    A_MEM | A_NIC,
                    none,
                ),
                stage(
                    "The bytes cross the wire in packets",
                    "the first names B's address, the rkey, the length",
                    A_NIC | WIRE | B_NIC,
                    none,
                ),
                stage(
                    "B's NIC checks the rkey, the PD, the access, the range",
                    match fault {
                        Fault::None => "all pass: it writes the 64 KiB into B's memory",
                        Fault::Key => "no region of B's has that rkey: nothing written",
                        Fault::Range => "64 KiB do not fit in 32 KiB: nothing written",
                        Fault::Access => "no remote write allowed: nothing written",
                    },
                    if ok { B_NIC | B_MEM } else { B_NIC },
                    none,
                ),
                if ok {
                    stage(
                        "B's NIC sends the ACK",
                        "B's program and B's CPU have not been told",
                        B_NIC | WIRE_BACK,
                        none,
                    )
                } else {
                    stage(
                        "B's NIC sends a NAK: remote access error",
                        "in rxe, B's QP goes to the error state too",
                        B_NIC | B_Q | WIRE_BACK,
                        none,
                    )
                },
                stage(
                    "A's NIC writes a completion into A's CQ",
                    if ok {
                        "A polls it: IBV_WC_SUCCESS"
                    } else {
                        "IBV_WC_REM_ACCESS_ERR, and A's QP is in error"
                    },
                    A_NIC | A_Q,
                    none,
                ),
            ]
        }
        Path::Tcp => vec![
            stage(
                "A calls send(): a system call",
                "the 64 KiB start in A's program memory",
                A_MEM | A_K,
                Tally { calls_a: 1, ..none },
            ),
            stage(
                "A's kernel copies the 64 KiB into the socket buffer",
                "a pass over every byte by A's CPU",
                A_MEM | A_Q | A_K,
                Tally { copies: 1, ..none },
            ),
            stage(
                "TCP and IP cut segments; A's NIC reads them",
                "by DMA, out of the socket buffer",
                A_K | A_NIC,
                none,
            ),
            stage(
                "46 frames cross the wire, at an MTU of 1 500",
                "each with its Ethernet, IP and TCP headers",
                A_NIC | WIRE | B_NIC,
                none,
            ),
            stage(
                "B's NIC writes them into its ring and interrupts B",
                "B's CPU stops what it was doing",
                B_NIC | B_K,
                Tally {
                    irq_b: 1,
                    b_cpu: true,
                    ..none
                },
            ),
            stage(
                "B's kernel runs NAPI, GRO, IP and TCP",
                "the data waits in B's socket buffer",
                B_K | B_Q,
                Tally {
                    b_cpu: true,
                    ..none
                },
            ),
            stage(
                "B's thread wakes; recv(), a system call, copies it",
                "a pass over every byte by B's CPU",
                B_Q | B_K | B_MEM,
                Tally {
                    calls_b: 1,
                    copies: 1,
                    b_cpu: true,
                    ..none
                },
            ),
            stage(
                "B's kernel sends the ACK; A's NIC interrupts A",
                "A's kernel frees the socket buffer",
                WIRE_BACK | A_NIC | A_K,
                Tally { irq_a: 1, ..none },
            ),
        ],
    }
}

/// An RDMA WRITE, or the same bytes over TCP, step by step.
#[derive(Clone, Debug)]
pub struct Write {
    path: Path,
    fault: Fault,
    /// Steps done.
    at: usize,
}

impl Write {
    pub fn new(spec: &FigureSpec) -> Self {
        let fault = match spec.text("fault", "none") {
            "key" => Fault::Key,
            "range" => Fault::Range,
            "access" => Fault::Access,
            _ => Fault::None,
        };
        Self {
            path: if spec.text("path", "rdma") == "tcp" {
                Path::Tcp
            } else {
                Path::Rdma
            },
            fault,
            at: 0,
        }
    }

    fn stages(&self) -> Vec<Stage> {
        stages(self.path, self.fault)
    }

    fn tally(&self) -> Tally {
        let mut t = Tally::default();
        for s in self.stages().iter().take(self.at) {
            t.add(&s.adds);
        }
        t
    }

    fn done(&self) -> bool {
        self.at >= self.stages().len()
    }

    /// Whether the fault applies: only an RDMA WRITE has B's checks.
    fn faulty(&self) -> bool {
        self.path == Path::Rdma && self.fault != Fault::None
    }

    fn ok(&self) -> bool {
        self.done() && !self.faulty()
    }

    fn refused(&self) -> bool {
        // Refused once B's NIC has checked.
        self.faulty() && self.at >= 7
    }

    fn b_written(&self) -> bool {
        match self.path {
            Path::Rdma => !self.faulty() && self.at >= 7,
            Path::Tcp => self.at >= 7,
        }
    }

    fn b_cpu_text(&self, t: &Tally) -> String {
        match (self.path, t.b_cpu) {
            (Path::Rdma, _) | (Path::Tcp, false) => "nothing".to_owned(),
            (Path::Tcp, true) => {
                if self.done() {
                    format!(
                        "{} of work, lesson 3's model",
                        ns_label(sockets_target_ns())
                    )
                } else {
                    "busy with this transfer".to_owned()
                }
            }
        }
    }

    fn box_texts(&self) -> [String; 6] {
        let rdma = self.path == Path::Rdma;
        let at = self.at;
        let b_mem = if self.b_written() {
            "buffer: A's 64 KiB".to_owned()
        } else if self.refused() {
            "buffer: unchanged".to_owned()
        } else {
            "buffer: old bytes".to_owned()
        };
        let a_q = if rdma {
            let sq = if (3..9).contains(&at) {
                "SQ: 1 request"
            } else {
                "SQ: empty"
            };
            let cq = match (at >= 9, self.faulty()) {
                (false, _) => "CQ: empty",
                (true, false) => "CQ: success",
                (true, true) => "CQ: error",
            };
            format!("{sq}, {cq}")
        } else if (2..8).contains(&at) {
            "socket buffer: 64 KiB".to_owned()
        } else if at >= 8 {
            "socket buffer: freed".to_owned()
        } else {
            "socket buffer: empty".to_owned()
        };
        let b_q = if rdma {
            if self.faulty() && at >= 8 {
                "QP in error; RQ not used".to_owned()
            } else {
                "RQ not used, CQ empty".to_owned()
            }
        } else if (6..7).contains(&at) {
            "socket buffer: 64 KiB".to_owned()
        } else {
            "socket buffer: empty".to_owned()
        };
        let (a_k, b_k) = if rdma {
            ("kernel: set-up only", "kernel: set-up only")
        } else {
            ("kernel: send, TCP, IP", "kernel: NAPI, TCP, recv")
        };
        [
            "64 KiB to send".to_owned(),
            a_q,
            a_k.to_owned(),
            b_mem,
            b_q,
            b_k.to_owned(),
        ]
    }

    fn status(&self) -> (String, &'static str) {
        if self.at == 0 {
            return ("Press Next step to begin.".to_owned(), "lf-small lf-muted");
        }
        if self.refused() {
            let what = format!("Refused at B's NIC by {}.", self.fault.check());
            return (what, "lf-small lf-bad");
        }
        if self.done() {
            return (
                "Done: B's buffer holds A's 64 KiB.".to_owned(),
                "lf-small lf-good",
            );
        }
        (
            format!("Step {} of {}.", self.at, self.stages().len()),
            "lf-small lf-muted",
        )
    }
}

impl Figure for Write {
    fn size(&self) -> (u32, u32) {
        (400, 322)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let stages = self.stages();
        let lit = if self.at == 0 {
            0
        } else {
            stages[self.at - 1].lit
        };
        let texts = self.box_texts();
        let on = |part: u16| {
            if lit & part != 0 {
                "lf-box lf-chosen"
            } else {
                "lf-box"
            }
        };
        let hosts = [
            (4.0, "Host A, sender", [A_MEM, A_Q, A_K, A_NIC], 0),
            (206.0, "Host B, target", [B_MEM, B_Q, B_K, B_NIC], 3),
        ];
        for (x, name, parts, first) in hosts {
            svg.text((x + 95.0, 14.0), "lf-mid lf-small lf-bold", name);
            svg.rect((x, 22.0, 190.0, 38.0), 4.0, on(parts[0]));
            svg.text((x + 8.0, 37.0), "lf-small lf-bold", "Program memory");
            svg.text((x + 8.0, 53.0), "lf-small", &texts[first]);
            svg.rect((x, 66.0, 190.0, 28.0), 4.0, on(parts[1]));
            svg.text((x + 8.0, 84.0), "lf-small", &texts[first + 1]);
            svg.rect((x, 100.0, 190.0, 24.0), 4.0, on(parts[2]));
            svg.text((x + 8.0, 116.0), "lf-small", &texts[first + 2]);
            svg.rect((x, 130.0, 190.0, 26.0), 4.0, on(parts[3]));
            svg.text(
                (x + 8.0, 147.0),
                "lf-small",
                if self.path == Path::Rdma {
                    "NIC: QP state, keys, DMA"
                } else {
                    "NIC: rings, DMA"
                },
            );
        }
        // The wire between the NICs.
        let wire_class = if lit & (WIRE | WIRE_BACK) != 0 {
            "lf-accent-line"
        } else {
            "lf-line"
        };
        svg.line((99.0, 156.0), (99.0, 176.0), wire_class);
        svg.line((301.0, 156.0), (301.0, 176.0), wire_class);
        svg.line((99.0, 176.0), (301.0, 176.0), wire_class);
        svg.text((200.0, 171.0), "lf-mid lf-tiny lf-muted", "wire");
        if lit & WIRE != 0 {
            svg.arrow((130.0, 183.0), (270.0, 183.0), "lf-accent-line");
        }
        if lit & WIRE_BACK != 0 {
            svg.arrow((270.0, 183.0), (130.0, 183.0), "lf-accent-line");
        }
        if self.at > 0 {
            let s = &stages[self.at - 1];
            svg.text(
                (8.0, 204.0),
                "lf-small lf-bold",
                &format!("{}. {}", self.at, s.says),
            );
            svg.text((8.0, 219.0), "lf-small", s.more);
        }
        let t = self.tally();
        svg.text(
            (8.0, 242.0),
            "lf-small",
            &format!(
                "Data path: system calls A {}, B {}; CPU copies {}",
                t.calls_a, t.calls_b, t.copies
            ),
        );
        svg.text(
            (8.0, 259.0),
            "lf-small",
            &format!("Interrupts: A {}, B {}", t.irq_a, t.irq_b),
        );
        svg.text(
            (8.0, 276.0),
            "lf-small",
            &format!("B's CPU on this transfer: {}", self.b_cpu_text(&t)),
        );
        svg.text(
            (8.0, 293.0),
            "lf-small lf-muted",
            &if self.path == Path::Rdma {
                format!(
                    "Set-up so far: {}, paid once",
                    counted(t.setup as usize, "system call", "system calls")
                )
            } else {
                "Set-up: connect and accept, once".to_owned()
            },
        );
        let (status, class) = self.status();
        svg.text((8.0, 314.0), class, &status);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let fault = Fault::ALL
            .iter()
            .position(|f| *f == self.fault)
            .unwrap_or(0);
        vec![
            button("next", "Next step", !self.done()),
            button("again", "Start again", self.at > 0),
            pick(
                "path",
                "Transfer",
                &["RDMA WRITE", "TCP sockets"],
                usize::from(self.path == Path::Tcp),
            ),
            pick(
                "fault",
                "At B",
                &["no fault", "wrong rkey", "region too small", "read-only"],
                fault,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("next") if !self.done() => self.at += 1,
            Some("again") => self.at = 0,
            _ => {}
        }
        if let Some(i) = action.picked("path") {
            self.path = if i == 1 { Path::Tcp } else { Path::Rdma };
            self.at = 0;
        }
        if let Some(i) = action.picked("fault") {
            self.fault = Fault::ALL[i.min(3)];
            self.at = 0;
        }
    }

    fn readout(&self) -> String {
        let t = self.tally();
        let what = match self.path {
            Path::Rdma => "An RDMA WRITE of 64 KiB from A into B",
            Path::Tcp => "64 KiB sent from A to B over TCP sockets",
        };
        let now = if self.at == 0 {
            "has not started".to_owned()
        } else {
            let s = &self.stages()[self.at - 1];
            format!(
                "is at step {} of {}: {}, {}",
                self.at,
                self.stages().len(),
                s.says,
                s.more
            )
        };
        let end = if self.refused() {
            format!("; it was refused by {} at B's NIC", self.fault.check())
        } else if self.done() {
            "; it is done".to_owned()
        } else {
            String::new()
        };
        let fault_note = if self.path == Path::Tcp && self.fault != Fault::None {
            " (the fault applies to RDMA only)"
        } else {
            ""
        };
        format!(
            "{what} {now}{end}{fault_note}. On the data path so far: {} on A and {} on B, {}, {} on A and {} on B; B's CPU has done {}; set-up took {}.",
            counted(t.calls_a as usize, "system call", "system calls"),
            t.calls_b,
            counted(t.copies as usize, "copy by a CPU", "copies by a CPU"),
            counted(t.irq_a as usize, "interrupt", "interrupts"),
            t.irq_b,
            if t.b_cpu { "work for it" } else { "nothing" },
            counted(t.setup as usize, "system call", "system calls"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let t = self.tally();
        all_wanted(goal, |key, want| match key {
            "path" => {
                want == match self.path {
                    Path::Rdma => "rdma",
                    Path::Tcp => "tcp",
                }
            }
            "fault" => want == self.fault.key(),
            "done" => flag(want, self.done()),
            "ok" => flag(want, self.ok()),
            "refused" => flag(want, self.refused()),
            "target_cpu" => flag(want, t.b_cpu),
            _ => false,
        })
    }
}

// A burst of SENDs against a receive queue: rdma-send.

/// SENDs in the burst.
const BURST: usize = 8;
/// Time between arrivals, µs.
const GAP_US: f64 = 1.0;
/// The receiving program's time to handle a message and repost, µs.
const HANDLE_US: f64 = 2.5;
/// The wait an RNR NAK asks for: `min_rnr_timer` 12, 0.64 ms.
const RNR_US: f64 = 640.0;
/// Tries drawn before a stuck burst is called stuck.
const MAX_TRIES: usize = 8;

/// What happened to a message in one try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Delivered in an earlier try.
    Before,
    Ok,
    Rnr,
    Drop,
    Error,
    Flush,
}

/// One try of the sender: when its first message left, and each fate.
#[derive(Clone, Debug, PartialEq)]
struct Try {
    start: f64,
    fates: [Fate; BURST],
}

/// A burst played out.
#[derive(Clone, Debug, PartialEq)]
struct BurstRun {
    tries: Vec<Try>,
    naks: usize,
    /// When the last message arrived, if all did.
    done_at: Option<f64>,
    /// The message that completed in error, if one did.
    error_at: Option<usize>,
    stuck: bool,
}

impl BurstRun {
    fn clean(&self) -> bool {
        self.done_at.is_some() && self.naks == 0
    }
}

/// A burst of SENDs into `posted` receives, the program reposting or not,
/// with `retry` RNR retries (7: for ever).
#[allow(clippy::cast_precision_loss)]
fn burst(posted: usize, reposts: bool, retry: u32) -> BurstRun {
    let mut avail = posted;
    let mut pending: Vec<f64> = Vec::new();
    let mut busy = 0.0_f64;
    let mut next = 0usize;
    let mut start = 0.0_f64;
    let mut left = retry;
    let mut tries = Vec::new();
    let mut naks = 0usize;
    loop {
        let mut fates = [Fate::Before; BURST];
        let mut nak: Option<(usize, f64)> = None;
        let mut last = start;
        for (k, fate) in fates.iter_mut().enumerate().skip(next) {
            let arrive = start + (k - next + 1) as f64 * GAP_US;
            if nak.is_some() {
                *fate = Fate::Drop;
                continue;
            }
            avail += pending.iter().filter(|&&t| t <= arrive).count();
            pending.retain(|&t| t > arrive);
            if avail > 0 {
                avail -= 1;
                *fate = Fate::Ok;
                last = arrive;
                // Its ACK sets the RNR count back to the full value.
                left = retry;
                if reposts {
                    busy = busy.max(arrive) + HANDLE_US;
                    pending.push(busy);
                }
            } else {
                *fate = Fate::Rnr;
                nak = Some((k, arrive));
            }
        }
        let Some((k, at)) = nak else {
            tries.push(Try { start, fates });
            return BurstRun {
                tries,
                naks,
                done_at: Some(last),
                error_at: None,
                stuck: false,
            };
        };
        naks += 1;
        if left == 0 {
            fates[k] = Fate::Error;
            for f in fates.iter_mut().skip(k + 1) {
                *f = Fate::Flush;
            }
            tries.push(Try { start, fates });
            return BurstRun {
                tries,
                naks,
                done_at: None,
                error_at: Some(k),
                stuck: false,
            };
        }
        if left != 7 {
            left -= 1;
        }
        tries.push(Try { start, fates });
        if tries.len() >= MAX_TRIES {
            return BurstRun {
                tries,
                naks,
                done_at: None,
                error_at: None,
                stuck: true,
            };
        }
        next = k;
        start = at + RNR_US;
    }
}

/// The rnr_retry values offered.
const RETRIES: [u32; 4] = [0, 1, 3, 7];

/// A burst of SENDs against B's receive queue.
#[derive(Clone, Debug)]
pub struct Burst {
    posted: u32,
    reposts: bool,
    retry: usize,
}

impl Burst {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = stop(spec.number("retry", 7.0), 0, 7);
        Self {
            posted: stop(spec.number("posted", 2.0), 0, 8),
            reposts: !spec.flag("noreposts"),
            retry: RETRIES.iter().position(|&r| r >= want).unwrap_or(3),
        }
    }

    fn run(&self) -> BurstRun {
        burst(self.posted as usize, self.reposts, RETRIES[self.retry])
    }

    fn summary(&self, r: &BurstRun) -> String {
        if let Some(done) = r.done_at {
            if r.naks == 0 {
                format!("All 8 arrived in {}, with no RNR NAK.", us_label(done))
            } else {
                format!(
                    "All 8 arrived after {}, in {}.",
                    counted(r.naks, "RNR NAK", "RNR NAKs"),
                    us_label(done)
                )
            }
        } else if let Some(k) = r.error_at {
            format!(
                "Message {} failed: IBV_WC_RNR_RETRY_EXC_ERR; {} flushed.",
                k + 1,
                BURST - k - 1
            )
        } else {
            format!(
                "Still retrying after {} tries: rnr_retry 7 is for ever.",
                r.tries.len()
            )
        }
    }
}

impl Figure for Burst {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.run();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!("B's receive queue before the burst: {} posted", self.posted),
        );
        let (x0, cell) = (74.0, 40.0);
        for i in 0..BURST {
            let x = x0 + cell * i as f64;
            let class = if (i as u32) < self.posted {
                "lf-c1"
            } else {
                "lf-box"
            };
            svg.rect((x + 2.0, 24.0, cell - 4.0, 16.0), 2.0, class);
        }
        svg.text((8.0, 36.0), "lf-tiny lf-muted", "receives");
        svg.text((8.0, 62.0), "lf-tiny lf-muted", "try sent at");
        for i in 0..BURST {
            let x = x0 + cell * i as f64 + cell / 2.0;
            svg.text((x, 62.0), "lf-mid lf-small lf-bold", &format!("#{}", i + 1));
        }
        for (row, t) in r.tries.iter().enumerate() {
            let y = 70.0 + 22.0 * row as f64;
            svg.text((8.0, y + 14.0), "lf-small lf-mono", &us_label(t.start));
            for (i, fate) in t.fates.iter().enumerate() {
                let x = x0 + cell * i as f64;
                let (class, word, text_class) = match fate {
                    Fate::Before => continue,
                    Fate::Ok => ("lf-fill-good", "ok", "lf-mid lf-small"),
                    Fate::Rnr => ("lf-fill-warn", "RNR", "lf-mid lf-small lf-bold"),
                    Fate::Drop => ("lf-soft", "drop", "lf-mid lf-small lf-muted"),
                    Fate::Error => ("lf-fill-bad", "error", "lf-mid lf-small lf-bold"),
                    Fate::Flush => ("lf-soft", "flush", "lf-mid lf-small lf-muted"),
                };
                svg.rect((x + 2.0, y, cell - 4.0, 19.0), 2.0, class);
                svg.text((x + cell / 2.0, y + 14.0), text_class, word);
            }
        }
        let class = if r.clean() {
            "lf-small lf-good"
        } else if r.done_at.is_some() {
            "lf-small lf-warn"
        } else {
            "lf-small lf-bad"
        };
        svg.text((8.0, 268.0), class, &self.summary(&r));
        svg.text(
            (8.0, 288.0),
            "lf-small lf-muted",
            &format!(
                "rnr_retry {}; the program {}",
                RETRIES[self.retry],
                if self.reposts {
                    "reposts after each message"
                } else {
                    "does not repost"
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "posted",
                "Receives posted before the burst",
                (0.0, 8.0, 1.0),
                f64::from(self.posted),
                self.posted.to_string(),
            ),
            toggle("reposts", "B reposts after each message", self.reposts),
            pick(
                "retry",
                "rnr_retry",
                &["0", "1", "3", "7, for ever"],
                self.retry,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("posted") {
            self.posted = stop(v, 0, 8);
        }
        if action.pressed() == Some("reposts") {
            self.reposts = !self.reposts;
        }
        if let Some(i) = action.picked("retry") {
            self.retry = i.min(3);
        }
    }

    fn readout(&self) -> String {
        let r = self.run();
        format!(
            "With {} posted before a burst of 8 SENDs, the program {}reposting and rnr_retry {}, the sender made {} and met {}: {}",
            counted(self.posted as usize, "receive", "receives"),
            if self.reposts { "" } else { "not " },
            RETRIES[self.retry],
            counted(r.tries.len(), "try", "tries"),
            counted(r.naks, "RNR NAK", "RNR NAKs"),
            self.summary(&r)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.run();
        all_wanted(goal, |key, want| match key {
            "posted" => is(want, f64::from(self.posted)),
            "reposts" => flag(want, self.reposts),
            "retry" => is(want, f64::from(RETRIES[self.retry])),
            "clean" => flag(want, r.clean()),
            "error" => flag(want, r.error_at.is_some()),
            "stuck" => flag(want, r.stuck),
            _ => false,
        })
    }
}

// Queue pairs for an all-to-all: rdma-qp.

/// QP contexts the NIC's cache holds: 1 MiB at 256 bytes each.
const CACHE_QPS: u32 = 4096;
const QPC_BYTES: f64 = 256.0;
/// Buffers in each RC QP's own receive queue, and their size.
const RQ_DEPTH: f64 = 64.0;
const RECV_BUF: f64 = 8192.0;
/// Buffers in a process's shared or datagram receive queue.
const SHARED_DEPTH: u32 = 1024;
/// Processes a node offered.
const PPNS: [u32; 4] = [1, 2, 4, 8];
const MAX_NODES: u32 = 512;

/// How the processes connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Rc,
    Srq,
    Ud,
}

impl Kind {
    const ALL: [Self; 3] = [Self::Rc, Self::Srq, Self::Ud];

    fn key(self) -> &'static str {
        match self {
            Self::Rc => "rc",
            Self::Srq => "srq",
            Self::Ud => "ud",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rc => "RC",
            Self::Srq => "RC with a shared receive queue",
            Self::Ud => "UD",
        }
    }
}

/// QPs on one node's NIC.
fn qps(nodes: u32, ppn: u32, kind: Kind) -> u32 {
    match kind {
        Kind::Rc | Kind::Srq => ppn * ppn * nodes.saturating_sub(1),
        Kind::Ud => ppn,
    }
}

/// Bytes of receive buffers pinned on one node.
fn pinned(nodes: u32, ppn: u32, kind: Kind) -> f64 {
    match kind {
        Kind::Rc => f64::from(qps(nodes, ppn, kind)) * RQ_DEPTH * RECV_BUF,
        Kind::Srq | Kind::Ud => f64::from(ppn) * f64::from(SHARED_DEPTH) * RECV_BUF,
    }
}

/// A count of queue pairs, grouped: "1 QP", "4 096 QPs".
fn qp_count(n: u128) -> String {
    if n == 1 {
        "1 QP".to_owned()
    } else {
        format!("{} QPs", grouped(n))
    }
}

fn fits(nodes: u32, ppn: u32, kind: Kind) -> bool {
    qps(nodes, ppn, kind) <= CACHE_QPS
}

/// The fewest nodes whose QPs overflow the cache, if any up to `MAX_NODES`.
fn first_overflow(ppn: u32, kind: Kind) -> u32 {
    (2..=MAX_NODES).find(|&n| !fits(n, ppn, kind)).unwrap_or(0)
}

/// QP state and pinned memory against the size of the job.
#[derive(Clone, Debug)]
pub struct Pairs {
    nodes: u32,
    ppn: usize,
    kind: Kind,
}

impl Pairs {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = stop(spec.number("ppn", 4.0), 1, 8);
        Self {
            nodes: stop(spec.number("nodes", 16.0), 2, MAX_NODES),
            ppn: PPNS.iter().position(|&p| p >= want).unwrap_or(3),
            kind: match spec.text("kind", "rc") {
                "srq" => Kind::Srq,
                "ud" => Kind::Ud,
                _ => Kind::Rc,
            },
        }
    }

    fn ppn(&self) -> u32 {
        PPNS[self.ppn]
    }

    fn qps(&self) -> u32 {
        qps(self.nodes, self.ppn(), self.kind)
    }

    fn fits(&self) -> bool {
        fits(self.nodes, self.ppn(), self.kind)
    }

    fn first(&self) -> bool {
        !self.fits() && self.nodes > 2 && fits(self.nodes - 1, self.ppn(), self.kind)
    }

    fn pinned(&self) -> f64 {
        pinned(self.nodes, self.ppn(), self.kind)
    }
}

impl Figure for Pairs {
    fn size(&self) -> (u32, u32) {
        (400, 272)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let ppn = self.ppn();
        let total = self.nodes * ppn;
        let qps = self.qps();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} nodes \u{00d7} {} = {}, over {}",
                self.nodes,
                counted(ppn as usize, "process", "processes"),
                grouped(total.into()),
                if self.kind == Kind::Srq {
                    "RC + SRQ"
                } else {
                    self.kind.name()
                }
            ),
        );
        let reach = if self.kind == Kind::Ud {
            "each process: one QP that reaches any other".to_owned()
        } else {
            format!(
                "each process: a QP to each of the {} on other nodes",
                grouped((total - ppn).into())
            )
        };
        svg.text((8.0, 32.0), "lf-small lf-muted", &reach);
        // QP contexts against the cache.
        svg.text((8.0, 54.0), "lf-small", "QP contexts on each node's NIC");
        let top = f64::from(qps.max(CACHE_QPS)) * 1.25;
        let (x0, span) = (8.0, 384.0);
        svg.rect((x0, 60.0, span, 20.0), 3.0, "lf-soft");
        let w = (span * f64::from(qps) / top).max(1.5);
        svg.rect(
            (x0, 60.0, w, 20.0),
            3.0,
            if self.fits() {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            },
        );
        let cx = x0 + span * f64::from(CACHE_QPS) / top;
        svg.line((cx, 56.0), (cx, 86.0), "lf-accent-line");
        svg.text(
            (cx.min(330.0), 98.0),
            "lf-mid lf-tiny lf-accent",
            &format!("cache: {}", grouped(CACHE_QPS.into())),
        );
        svg.text(
            (8.0, 120.0),
            if self.fits() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "{} \u{00d7} 256 B = {}: {}",
                qp_count(qps.into()),
                bytes(f64::from(qps) * QPC_BYTES),
                if self.fits() {
                    "fits in the cache"
                } else {
                    "does not fit"
                }
            ),
        );
        // Pinned receive memory.
        svg.text(
            (8.0, 146.0),
            "lf-small",
            "Receive buffers pinned on each node",
        );
        let pinned = self.pinned();
        let ptop = pinned.max(1_073_741_824.0) * 1.1;
        svg.rect((x0, 152.0, span, 20.0), 3.0, "lf-soft");
        svg.rect(
            (x0, 152.0, (span * pinned / ptop).max(1.5), 20.0),
            3.0,
            "lf-c2",
        );
        let how = match self.kind {
            Kind::Rc => format!(
                "{} receive queues \u{00d7} 64 \u{00d7} 8 KiB",
                grouped(qps.into())
            ),
            Kind::Srq | Kind::Ud => format!(
                "{} \u{00d7} {} \u{00d7} 8 KiB",
                counted(ppn as usize, "queue", "queues"),
                grouped(SHARED_DEPTH.into())
            ),
        };
        svg.text(
            (8.0, 190.0),
            "lf-small",
            &format!("{how} = {}", bytes(pinned)),
        );
        // Buttons for one node more or less.
        for (i, (id, label, word)) in [
            ("less", "One node fewer", "\u{2212}1 node"),
            ("more", "One node more", "+1 node"),
        ]
        .iter()
        .enumerate()
        {
            let x = 8.0 + 104.0 * i as f64;
            svg.hit(id, label, |s| {
                s.rect((x, 206.0, 96.0, 26.0), 4.0, "lf-bit");
                s.text((x + 48.0, 223.0), "lf-mid lf-small", word);
            });
        }
        svg.text(
            (8.0, 258.0),
            "lf-small lf-muted",
            &format!(
                "In the whole job: {}",
                qp_count(u128::from(qps) * u128::from(self.nodes))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let kind = Kind::ALL.iter().position(|k| *k == self.kind).unwrap_or(0);
        vec![
            slider(
                "nodes",
                "Nodes",
                (2.0, f64::from(MAX_NODES), 1.0),
                f64::from(self.nodes),
                self.nodes.to_string(),
            ),
            pick("ppn", "Processes a node", &["1", "2", "4", "8"], self.ppn),
            pick("kind", "Transport", &["RC", "RC + SRQ", "UD"], kind),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("nodes") {
            self.nodes = stop(v, 2, MAX_NODES);
        }
        if let Some(i) = action.picked("ppn") {
            self.ppn = i.min(3);
        }
        if let Some(i) = action.picked("kind") {
            self.kind = Kind::ALL[i.min(2)];
        }
        match action.hit("") {
            Some("less") => self.nodes = (self.nodes - 1).max(2),
            Some("more") => self.nodes = (self.nodes + 1).min(MAX_NODES),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let qps = self.qps();
        format!(
            "{} nodes of {} over {}: each node's NIC holds {}, which {} the cache of {}, and pins {} of receive buffers.",
            self.nodes,
            counted(self.ppn() as usize, "process", "processes"),
            self.kind.name(),
            qp_count(qps.into()),
            if self.fits() { "fits in" } else { "overflows" },
            grouped(CACHE_QPS.into()),
            bytes(self.pinned())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "nodes" => is(want, f64::from(self.nodes)),
            "ppn" => is(want, f64::from(self.ppn())),
            "kind" => want == self.kind.key(),
            "fits" => flag(want, self.fits()),
            "first" => flag(want, self.first()),
            _ => false,
        })
    }
}

// Registration against the transfer: rdma-reg.

const REG_FIXED_NS: f64 = 10_000.0;
const REG_PAGE_NS: f64 = 250.0;
const PAGE_SMALL: f64 = 4096.0;
const PAGE_HUGE: f64 = 2_097_152.0;
/// The sizes the slider offers: 4 KiB to 1 GiB, powers of two.
const REG_STOPS: u32 = 19;
const MAX_REUSE: u32 = 100;

fn reg_size(stop: u32) -> f64 {
    2_f64.powi(12 + i32::try_from(stop).unwrap_or(0))
}

/// Nanoseconds to register `size` bytes in pages of `page`.
fn reg_ns(size: f64, page: f64) -> f64 {
    REG_FIXED_NS + REG_PAGE_NS * (size / page).ceil()
}

/// Nanoseconds `size` bytes take at 200 Gb/s.
fn wire_ns(size: f64) -> f64 {
    size * 8.0 / 200.0
}

/// Registration's share of each message, with `reuse` messages a
/// registration.
fn overhead(size: f64, page: f64, reuse: u32) -> f64 {
    reg_ns(size, page) / (f64::from(reuse) * wire_ns(size))
}

/// The fewest messages a registration for it to add under `share`.
fn reuses_under(size: f64, page: f64, share: f64) -> u32 {
    (1..=10_000)
        .find(|&n| overhead(size, page, n) < share)
        .unwrap_or(0)
}

/// Registering a buffer against sending it.
#[derive(Clone, Debug)]
pub struct Register {
    size: u32,
    huge: bool,
    reuse: u32,
}

impl Register {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("size", 65_536.0);
        Self {
            size: (0..REG_STOPS)
                .find(|&s| reg_size(s) >= want - 1e-6)
                .unwrap_or(REG_STOPS - 1),
            huge: spec.text("pages", "4k") == "2m",
            reuse: stop(spec.number("reuse", 1.0), 1, MAX_REUSE),
        }
    }

    fn page(&self) -> f64 {
        if self.huge { PAGE_HUGE } else { PAGE_SMALL }
    }

    fn share(&self, stop: u32) -> f64 {
        overhead(reg_size(stop), self.page(), self.reuse)
    }

    fn under(&self, stop: u32) -> bool {
        self.share(stop) < 0.1
    }
}

impl Figure for Register {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1, y0, y1) = (58.0, 388.0, 24.0, 184.0);
        // Log scale from 0.1% to 10 000%: six decades.
        let y_of = |share: f64| {
            let pct = (share * 100.0).clamp(0.1, 10_000.0);
            y1 - (y1 - y0) * (pct.log10() + 1.0) / 5.0
        };
        let x_of = |stop: u32| x0 + (x1 - x0) * f64::from(stop) / f64::from(REG_STOPS - 1);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} pages, {} a registration",
                if self.huge { "2 MiB" } else { "4 KiB" },
                counted(self.reuse as usize, "message", "messages")
            ),
        );
        for (pct, label) in [
            (0.1, "0.1%"),
            (1.0, "1%"),
            (10.0, "10%"),
            (100.0, "100%"),
            (1000.0, "1 000%"),
            (10_000.0, "10 000%"),
        ] {
            let y = y_of(pct / 100.0);
            svg.line((x0, y), (x1, y), "lf-rule");
            svg.text((x0 - 4.0, y + 3.5), "lf-end lf-tiny lf-muted", label);
        }
        let ten = y_of(0.1);
        svg.line((x0, ten), (x1, ten), "lf-accent-line lf-dash");
        let mut d = String::new();
        for s in 0..REG_STOPS {
            let (x, y) = (x_of(s), y_of(self.share(s)));
            let _ = write!(d, "{}{x} {y} ", if s == 0 { "M" } else { "L" });
        }
        svg.path(d.trim_end(), "lf-none lf-line");
        for s in 0..REG_STOPS {
            let class = if self.under(s) {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            };
            svg.circle((x_of(s), y_of(self.share(s))), 3.0, class);
        }
        svg.circle(
            (x_of(self.size), y_of(self.share(self.size))),
            6.0,
            "lf-clear lf-chosen",
        );
        for (s, label) in [(0, "4 KiB"), (4, "64 KiB"), (8, "1 MiB"), (12, "16 MiB")] {
            svg.text((x_of(s), y1 + 16.0), "lf-mid lf-tiny lf-muted", label);
        }
        svg.text((x1, y1 + 16.0), "lf-end lf-tiny lf-muted", "1 GiB");
        let size = reg_size(self.size);
        let pages = (size / self.page()).ceil();
        svg.text(
            (8.0, 226.0),
            "lf-small",
            &format!(
                "A {} buffer: {} {}; registering it takes {}",
                bytes(size),
                whole(pages),
                if pages > 1.0 { "pages" } else { "page" },
                ns_label(reg_ns(size, self.page()))
            ),
        );
        svg.text(
            (8.0, 244.0),
            "lf-small",
            &format!("Sending it at 200 Gb/s takes {}", ns_label(wire_ns(size))),
        );
        let share = self.share(self.size);
        svg.text(
            (8.0, 266.0),
            if share < 0.1 {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &format!(
                "Registration adds {}% to each message",
                tidy(100.0 * share, if share < 0.1 { 2 } else { 1 })
            ),
        );
        svg.text(
            (8.0, 286.0),
            "lf-small lf-muted",
            if share < 0.1 {
                "under the 10% line"
            } else {
                "above the 10% line"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Message size",
                (0.0, f64::from(REG_STOPS - 1), 1.0),
                f64::from(self.size),
                bytes(reg_size(self.size)),
            ),
            pick(
                "pages",
                "Pages",
                &["4 KiB", "2 MiB huge"],
                usize::from(self.huge),
            ),
            slider(
                "reuse",
                "Messages a registration",
                (1.0, f64::from(MAX_REUSE), 1.0),
                f64::from(self.reuse),
                self.reuse.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, REG_STOPS - 1);
        }
        if let Some(i) = action.picked("pages") {
            self.huge = i == 1;
        }
        if let Some(v) = action.set("reuse") {
            self.reuse = stop(v, 1, MAX_REUSE);
        }
    }

    fn readout(&self) -> String {
        let size = reg_size(self.size);
        format!(
            "A {} buffer in {} pages takes {} to register and {} to send at 200 Gb/s, so with {} a registration, registering adds {}% to each message.",
            bytes(size),
            if self.huge { "2 MiB" } else { "4 KiB" },
            ns_label(reg_ns(size, self.page())),
            ns_label(wire_ns(size)),
            counted(self.reuse as usize, "message", "messages"),
            tidy(100.0 * self.share(self.size), 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "size" => is(want, reg_size(self.size)),
            "pages" => want == if self.huge { "2m" } else { "4k" },
            "reuse" => is(want, f64::from(self.reuse)),
            "under" => flag(want, self.under(self.size)),
            "smallest" => flag(
                want,
                self.under(self.size) && (self.size == 0 || !self.under(self.size - 1)),
            ),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use learn_types::Step;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert!((step_bytes() - 4.875e9).abs() < 1.0);
        assert_eq!(tidy(step_copy_s(), 3), "0.975");
        assert_eq!(tidy(step_wire_s(), 3), "0.195");
        // Lesson 3's price of a 64 KiB message on the target's core.
        assert!((sockets_target_ns() - 11_592.35).abs() < 1e-6);
        assert_eq!(ns_label(sockets_target_ns()), "11.6 \u{00b5}s");
        // ACK timeouts: rc_pingpong's 14 and NCCL's default 20.
        assert!((ack_timeout_us(14) - 67_108.864).abs() < 1e-6);
        assert_eq!(tidy(ack_timeout_us(14) / 1000.0, 1), "67.1");
        assert!((ack_timeout_us(20) / 1e6 - 4.294_967_296).abs() < 1e-9);
        assert_eq!(tidy(ack_timeout_us(20) / 1e6 / step_wire_s(), 0), "22");
        assert_eq!(
            grouped(ack_timeout_us(20).round() as u128),
            grouped(4_294_967)
        );
        // An all-to-all of 64 processes.
        assert_eq!(64 * 63, 4032);
        // The pinned receive buffers of the running example.
        assert_eq!(qps(16, 4, Kind::Rc), 240);
        assert!((pinned(16, 4, Kind::Rc) / 1_048_576.0 - 120.0).abs() < 1e-9);
        assert_eq!(pinned(16, 4, Kind::Rc) / 1024.0, 122_880.0);
        assert_eq!(qps(256, 4, Kind::Rc), 4080);
        assert!((pinned(256, 4, Kind::Rc) / 1_048_576.0 - 2040.0).abs() < 1e-9);
        assert!((pinned(16, 4, Kind::Srq) / 1_048_576.0 - 32.0).abs() < 1e-9);
        // The first job that overflows the cache.
        assert_eq!(first_overflow(8, Kind::Rc), 66);
        assert_eq!(qps(65, 8, Kind::Rc), 4096);
        assert_eq!(qps(66, 8, Kind::Rc), 4160);
        assert_eq!(first_overflow(4, Kind::Rc), 258);
        assert_eq!(first_overflow(8, Kind::Ud), 0);
        // Registration.
        let mib = 1_048_576.0;
        assert_eq!(tidy(100.0 * overhead(4.0 * mib, PAGE_HUGE, 1), 1), "6.3");
        assert_eq!(tidy(100.0 * overhead(2.0 * mib, PAGE_HUGE, 1), 1), "12.2");
        assert_eq!(tidy(100.0 * REG_PAGE_NS / wire_ns(PAGE_SMALL), 0), "153");
        assert!((wire_ns(PAGE_SMALL) - 163.84).abs() < 1e-9);
        assert!((reg_ns(mib, PAGE_SMALL) - 74_000.0).abs() < 1e-9);
        assert!((wire_ns(mib) - 41_943.04).abs() < 1e-9);
        assert_eq!(reuses_under(mib, PAGE_SMALL, 0.1), 18);
        assert_eq!(
            tidy(reg_ns(mib, PAGE_SMALL) / (0.1 * wire_ns(mib)), 2),
            "17.64"
        );
        assert_eq!(tidy(100.0 * overhead(mib, PAGE_SMALL, 17), 1), "10.4");
        assert_eq!(us_label(reg_ns(mib, PAGE_SMALL) / 1000.0), "74 \u{00b5}s");
        assert_eq!(us_label(wire_ns(mib) / 1000.0), "41.9 \u{00b5}s");
        assert_eq!(us_label(wire_ns(4.0 * mib) / 1000.0), "168 \u{00b5}s");
        assert_eq!(us_label(wire_ns(2.0 * mib) / 1000.0), "83.9 \u{00b5}s");
        // 4 KiB pages never get under 10% per message.
        assert!((0..REG_STOPS).all(|s| overhead(reg_size(s), PAGE_SMALL, 1) > 1.5));
        // The RNR wait: IB_RNR_TIMER_000_64 is 12.
        assert_eq!(RNR_US, 640.0);
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = rdma();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        let questions = lesson.questions().count();
        assert_eq!(questions, 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        // Never more than two text steps in a row, and every figure is
        // followed by a question.
        let mut run = 0;
        for (i, s) in lesson.steps.iter().enumerate() {
            if matches!(s, Step::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three text steps in a row at {i}");
            } else {
                run = 0;
            }
            if matches!(s, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson must end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the fabrics RDMA runs on."));
        for s in &lesson.steps {
            let text = match s {
                Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Do { body } => body.clone(),
            };
            assert!(!text.contains('\u{2014}'), "an em dash: {text}");
        }
    }

    #[test]
    fn an_rdma_write_leaves_the_target_cpu_alone() {
        let mut f = Write::new(&fig("rdma-write"));
        let goal = "path=rdma&ok=1&target_cpu=0";
        assert!(!f.reached(goal));
        assert!(f.draw().contains("Press Next step"));
        for _ in 0..8 {
            f.act(&press("next"));
            assert!(!f.reached(goal));
        }
        f.act(&press("next"));
        assert!(f.reached(goal));
        assert!(f.reached("done=1&refused=0"));
        let t = f.tally();
        assert_eq!(
            (t.calls_a, t.calls_b, t.copies, t.irq_a, t.irq_b),
            (0, 0, 0, 0, 0)
        );
        assert_eq!(t.setup, 4);
        let draw = f.draw();
        assert!(draw.contains("buffer: A&#39;s 64 KiB") || draw.contains("buffer: A's 64 KiB"));
        assert!(draw.contains("CQ: success"));
        assert!(draw.contains("IBV_WC_SUCCESS"));
        assert!(draw.contains("Done"));
        // Pressing on does nothing more.
        f.act(&press("next"));
        assert_eq!(f.at, 9);
        assert!(f.readout().contains("set-up took 4 system calls"));
        // The same bytes over sockets.
        f.act(&choose("path", 1));
        assert_eq!(f.at, 0);
        for _ in 0..8 {
            f.act(&press("next"));
        }
        assert!(f.done());
        assert!(!f.reached(goal));
        assert!(f.reached("path=tcp&ok=1&target_cpu=1"));
        let t = f.tally();
        assert_eq!(
            (t.calls_a, t.calls_b, t.copies, t.irq_a, t.irq_b),
            (1, 1, 2, 1, 1)
        );
        assert!(f.draw().contains("11.6 \u{00b5}s of work"));
        f.act(&press("again"));
        assert_eq!(f.at, 0);
    }

    #[test]
    fn each_fault_fails_its_own_check() {
        for (i, check) in [
            (1, "the key lookup"),
            (2, "the range check"),
            (3, "the access check"),
        ] {
            let mut f = Write::new(&fig("rdma-write"));
            f.act(&choose("fault", i));
            assert!(!f.reached("path=rdma&refused=1"));
            assert!(f.reached(&format!("fault={}", Fault::ALL[i].key())));
            for _ in 0..6 {
                f.act(&press("next"));
            }
            assert!(!f.reached("refused=1"), "not before B's NIC checks");
            f.act(&press("next"));
            assert!(f.reached("path=rdma&refused=1"));
            assert!(f.draw().contains("nothing written"));
            assert!(f.draw().contains(check));
            f.act(&press("next"));
            f.act(&press("next"));
            assert!(f.done() && !f.reached("ok=1"));
            let draw = f.draw();
            assert!(draw.contains("IBV_WC_REM_ACCESS_ERR") && draw.contains("CQ: error"));
            assert!(draw.contains("buffer: unchanged"));
            assert!(f.readout().contains(check));
            assert!(f.reached("target_cpu=0"));
        }
        // A fault means nothing to TCP.
        let mut f = Write::new(&fig("rdma-write").set("fault", "range"));
        f.act(&choose("path", 1));
        for _ in 0..8 {
            f.act(&press("next"));
        }
        assert!(f.reached("ok=1&refused=0"));
        assert!(f.readout().contains("RDMA only"));
    }

    #[test]
    fn a_burst_meets_the_receive_queue() {
        let clean = burst(6, true, 7);
        assert!(clean.clean());
        assert_eq!(clean.done_at, Some(8.0));
        assert_eq!(clean.tries.len(), 1);
        let short = burst(5, true, 7);
        assert_eq!(short.naks, 1);
        assert_eq!(short.done_at, Some(649.0));
        assert_eq!(short.tries[0].fates[7], Fate::Rnr);
        assert_eq!(short.tries[1].fates[7], Fate::Ok);
        assert_eq!(tidy(649.0 / 8.0, 0), "81");
        // Without reposts, 8 are needed, and 5 are stuck for ever.
        assert!(burst(8, false, 7).clean());
        assert!(!burst(7, false, 7).clean());
        let stuck = burst(5, false, 7);
        assert!(stuck.stuck);
        assert_eq!(stuck.tries.len(), MAX_TRIES);
        // rnr_retry 0: the first NAK is fatal.
        let fails = burst(5, true, 0);
        assert_eq!(fails.error_at, Some(7));
        let fails2 = burst(2, true, 0);
        assert_eq!(fails2.error_at, Some(2));
        assert_eq!(
            fails2.tries[0].fates[3..]
                .iter()
                .filter(|f| **f == Fate::Flush)
                .count(),
            5
        );
        // Two posted, reposting: three NAKs, four tries, out of sequence drops.
        let two = burst(2, true, 7);
        assert_eq!(two.naks, 3);
        assert_eq!(two.tries.len(), 4);
        assert_eq!(two.tries[0].fates[3], Fate::Drop);
        assert_eq!(two.done_at, Some(1931.0));
        // An ACK resets the RNR count, so rnr_retry 1 survives NAKs that
        // are not in a row.
        let once = burst(2, true, 1);
        assert_eq!(once.naks, 3);
        assert_eq!(once.error_at, None);
        assert_eq!(once.done_at, Some(1931.0));
        for retry in [1, 3] {
            let one = burst(1, true, retry);
            assert_eq!(one.done_at, Some(4495.0));
            assert_eq!(one.naks, 7);
            assert!(!one.stuck);
        }
        // Two NAKs in a row are still fatal with rnr_retry 1.
        let row = burst(5, false, 1);
        assert_eq!(row.naks, 2);
        assert_eq!(row.error_at, Some(5));
        // Six is the smallest that is clean.
        assert!((0..6).all(|p| !burst(p, true, 7).clean()));
    }

    #[test]
    fn six_receives_let_the_burst_through() {
        let mut f = Burst::new(&fig("rdma-send").set("posted", 2));
        let goal = "posted=6&reposts=1&clean=1";
        assert!(!f.reached(goal));
        f.act(&set("posted", 5.0));
        assert!(!f.reached(goal));
        assert!(f.draw().contains("649"));
        f.act(&set("posted", 6.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("no RNR NAK"));
        assert!(f.readout().contains("1 try"));
        f.act(&press("reposts"));
        assert!(!f.reached(goal));
        f.act(&set("posted", 8.0));
        assert!(f.reached("posted=8&reposts=0&clean=1"));
        f.act(&set("posted", 5.0));
        assert!(f.reached("stuck=1"));
        assert!(f.draw().contains("for ever"));
        f.act(&choose("retry", 0));
        assert!(f.reached("error=1&retry=0"));
        let draw = f.draw();
        assert!(draw.contains("IBV_WC_RNR_RETRY_EXC_ERR") && draw.contains("error"));
    }

    #[test]
    fn the_qp_cache_overflows_at_sixty_six_nodes() {
        let mut f = Pairs::new(&fig("rdma-qp"));
        let goal = "ppn=8&kind=rc&first=1";
        assert!(!f.reached(goal));
        assert!(f.reached("nodes=16&ppn=4&fits=1"));
        assert!(f.draw().contains("120 MiB"));
        assert!(f.readout().contains("240 QPs"));
        f.act(&choose("ppn", 3));
        f.act(&set("nodes", 65.0));
        assert!(f.reached("fits=1") && !f.reached(goal));
        f.act(&hit("more"));
        assert_eq!(f.nodes, 66);
        assert!(f.reached(goal));
        assert!(f.draw().contains("does not fit"));
        f.act(&hit("more"));
        assert!(!f.reached(goal), "67 is not the first");
        f.act(&hit("less"));
        assert!(f.reached(goal));
        // A shared receive queue shares buffers, not QP state.
        f.act(&choose("kind", 1));
        assert!(f.reached("kind=srq&fits=0"));
        assert!(f.draw().contains("64 MiB"));
        f.act(&choose("kind", 2));
        assert!(f.reached("kind=ud&fits=1"));
        f.act(&set("nodes", 2.0));
        f.act(&hit("less"));
        assert_eq!(f.nodes, 2);
    }

    #[test]
    fn huge_pages_pay_from_four_mib() {
        let mut f = Register::new(&fig("rdma-reg"));
        let goal = "pages=2m&reuse=1&smallest=1";
        assert!(!f.reached(goal));
        // With 4 KiB pages no size is under 10%.
        for s in 0..REG_STOPS {
            f.act(&set("size", f64::from(s)));
            assert!(!f.reached("under=1"));
        }
        f.act(&choose("pages", 1));
        f.act(&set("size", 9.0));
        assert!(f.reached("size=2097152&under=0"));
        f.act(&set("size", 10.0));
        assert!(f.reached("size=4194304"));
        assert!(f.reached(goal));
        f.act(&set("size", 11.0));
        assert!(f.reached("under=1") && !f.reached(goal));
        // Reuse.
        let mut g = Register::new(&fig("rdma-reg").set("size", 1_048_576));
        assert!(g.reached("size=1048576&pages=4k"));
        g.act(&set("reuse", 17.0));
        assert!(!g.reached("under=1"));
        g.act(&set("reuse", 18.0));
        assert!(g.reached("under=1&reuse=18"));
        assert!(g.draw().contains("256 pages"));
        assert!(g.readout().contains("74 \u{00b5}s"));
    }

    #[test]
    fn the_drawings_stay_inside_their_frames() {
        let specs = [
            fig("rdma-write"),
            fig("rdma-send").set("posted", 0).set("noreposts", 1),
            fig("rdma-qp").set("nodes", 512).set("ppn", 8),
            fig("rdma-reg")
                .set("pages", "2m")
                .set("size", 1_073_741_824),
        ];
        for spec in specs {
            let mut f = figure(&spec).expect("a figure");
            for _ in 0..12 {
                f.act(&press("next"));
            }
            let (w, h) = f.size();
            let draw = f.draw();
            for part in draw.split(['<', '>']) {
                for (attr, limit) in [(" x=\"", w), (" y=\"", h)] {
                    if let Some(rest) = part.split(attr).nth(1) {
                        let v: f64 = rest.split('"').next().unwrap().parse().unwrap();
                        assert!(
                            (0.0..=f64::from(limit)).contains(&v),
                            "{}: {attr}{v} outside {w}×{h}",
                            spec.id
                        );
                    }
                }
            }
            assert!(!f.readout().is_empty());
        }
    }
}
