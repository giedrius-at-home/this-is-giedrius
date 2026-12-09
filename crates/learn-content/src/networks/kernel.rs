//! Lesson 3: where the kernel costs time: copies and interrupts.
//!
//! Its figures: one message's way from the wire to the program, priced
//! stage by stage on the receiving core, with the MTU, GRO and the way
//! the program waits for data; a NIC's interrupt coalescing played frame
//! by frame by the rule of `include/uapi/linux/ethtool.h`; flows hashed
//! onto receive queues and cores by a Toeplitz hash and an indirection
//! table; and the cores a host spends copying received bytes at a line
//! rate.
//!
//! Kernel behaviour is from Linux at tag v7.0, read from git.kernel.org
//! on 9 December 2026: `Documentation/networking/napi.rst`,
//! `scaling.rst`, `segmentation-offloads.rst`, `msg_zerocopy.rst`,
//! `iou-zcrx.rst` and `af_xdp.rst`; `Documentation/admin-guide/sysctl/
//! net.rst` and `networking/ip-sysctl.rst`; `net/core/dev.c`
//! (`net_rx_action`, `napi_complete_done`, `__netif_receive_skb_core`),
//! `net/core/gro.c` (`skb_gro_receive`), `net/core/net-procfs.c`
//! (`softnet_seq_show`), `net/core/sock.c`, `drivers/net/loopback.c`,
//! `include/linux/netdevice.h` and `include/uapi/linux/ethtool.h`,
//! `errqueue.h` and `asm-generic/socket.h`. DPDK is quoted from its
//! 26.11.0 documentation, NCCL from its 2.32.3 documentation and
//! `splice` from Linux man-pages 6.19. The loopback runs, the `/proc`
//! files and the read-only `ethtool` queries were run on this machine
//! (Ubuntu 26.04.1, kernel 7.0, a virtual machine with a `virtio_net`
//! card); every per-stage cost in the figures is the model's choice.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![kernel()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "kern-path" => Box::new(Journey::new(spec)),
        "kern-irq" => Box::new(Coalesce::new(spec)),
        "kern-rss" => Box::new(Spread::new(spec)),
        "kern-copy" => Box::new(Copies::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// Bytes of IPv4, TCP and its timestamps in front of each segment's data.
const HEADERS: f64 = 52.0;
/// Bytes of line time a frame takes beyond its IP packet: Ethernet header
/// 14, FCS 4, preamble and delimiter 8, gap 12.
const FRAMING: f64 = 38.0;
/// Bytes of line time a full segment takes beyond its data.
const PER_FRAME: f64 = HEADERS + FRAMING;
/// The device's `gro_ipv4_max_size` (and `gro_max_size`) here.
const GRO_MAX: f64 = 65_536.0;

/// Nanoseconds `bytes` of line time take at `gbps` (a Gb/s is a bit a
/// nanosecond).
fn line_ns(bytes: f64, gbps: f64) -> f64 {
    bytes * 8.0 / gbps
}

/// The data a full segment carries at `mtu`.
fn mss(mtu: f64) -> f64 {
    mtu - HEADERS
}

/// The frames `bytes` of data take at `mtu`.
fn frames_for(bytes: f64, mtu: f64) -> f64 {
    (bytes / mss(mtu)).ceil().max(1.0)
}

/// The full segments GRO merges into one packet: `skb_gro_receive` refuses
/// a segment once the packet, IP and TCP headers included, would reach
/// `gro_ipv4_max_size`.
fn gro_segments(mtu: f64) -> f64 {
    ((GRO_MAX - 1.0 - HEADERS) / mss(mtu)).floor()
}

/// The ring all-reduce of the course's running example: 2.6 GB of
/// gradients over 16 nodes, 2(N − 1)/N of it sent by each node.
fn step_bytes() -> f64 {
    2.0 * 15.0 / 16.0 * 2.6e9
}

/// Frames in a batch under coalescing, for frames `spacing` ns apart: the
/// ones that arrive before the first has waited `usecs` ns, or `frames`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn steady_batch(spacing: f64, usecs: f64, frames: u32) -> u32 {
    if usecs <= 0.0 {
        return frames.max(1);
    }
    let by_time = (usecs / spacing).ceil().max(1.0) as u32;
    by_time.min(frames.max(1))
}

#[allow(clippy::too_many_lines)]
fn kernel() -> Lesson {
    let frame100 = line_ns(1538.0, 100.0);
    let frame200 = line_ns(1538.0, 200.0);
    let jumbo200 = line_ns(9038.0, 200.0);
    let per = gro_segments(1500.0);
    let step_frames = (step_bytes() / mss(1500.0)).ceil();
    let step_packets = (step_frames / per).ceil();
    let base = work(65_536.0, 1500.0, true, Reader::Sleep);
    let bare = work(65_536.0, 1500.0, false, Reader::Sleep);
    let zc = work(65_536.0, 1500.0, true, Reader::ZeroCopy);
    let zc9 = work(65_536.0, 9000.0, true, Reader::ZeroCopy);
    let zc9_bare = work(65_536.0, 9000.0, false, Reader::ZeroCopy);
    let copy9 = work(65_536.0, 9000.0, true, Reader::Sleep);
    let small = work(64.0, 1500.0, true, Reader::Sleep);
    let small_busy = work(64.0, 1500.0, true, Reader::Busy);
    let ten = 1e9 / line_ns(1538.0, 10.0);
    let batch = steady_batch(line_ns(1538.0, 10.0), 50_000.0, 128);
    let irqs = ten / f64::from(batch);
    let copy_cores_200 = 200.0 / 8.0 / COPY_GBS;
    let step_core_s = step_bytes() / (COPY_GBS * 1e9);
    let step_wire = step_bytes() * 8.0 / 200e9;
    Lesson::new("networks", "kernel", "Where the kernel costs time: copies and interrupts", 30)
        .summary("Follow a received packet from the NIC's ring through the interrupt, NAPI, GRO, TCP and the copy into your program; price each step against a frame's time budget; size interrupt coalescing, receive queues and the cores a copy needs; and say what busy polling, zero-copy, io_uring, AF_XDP and DPDK change.")
        .text(&format!(
            r#"
*TCP: reliability and congestion control* ended on a cost it did not count: every byte of a TCP connection passes through the kernel, and the kernel spends time on it. This lesson follows one received packet from the wire to your program, prices each stage, and then looks at what can be switched off or gone around.

Start with the budget. At 100 Gb/s a full Ethernet frame takes 1 538 bytes of line time (*Frames, packets, segments*): 1 538 × 8 / 100 = {} ns, {} frames a second. At the running example's 200 Gb/s it is {} ns. *How bits move* put one miss to main memory at about 100 ns. A receiver that handled frames one at a time on one core would have about one cache miss of time for each: to find the frame, build the kernel's record of it, run IP and TCP, queue the data on a socket and wake the program.

It cannot be done that way, and the receive path is built so as not to do it that way. Hardware does the per-frame work it can. The kernel handles frames in batches, so that one interrupt, one pass of IP and TCP and one system call serve many frames. And the work is spread over cores. Each of these has a price, mostly paid in latency, and the rest of the lesson is about those prices.
"#,
            tidy(frame100, 2),
            whole(1e9 / frame100),
            tidy(frame200, 1),
        ))
        .about(
            "budget",
            "With jumbo frames, an MTU of 9 000, how many nanoseconds apart do full frames arrive on a 200 Gb/s link?",
            jumbo200,
            0.5,
            "ns",
            &format!(
                "{} ns. A full frame takes the MTU plus 38 bytes of line time (Ethernet header 14, FCS 4, preamble 8, gap 12): 9 038 bytes, 72 304 bits, and a link of 200 Gb/s sends 200 bits a nanosecond, so 72 304 / 200 = {} ns. That is about six times the {} ns at an MTU of 1 500: six times fewer frames for the same data, so six times fewer passes of everything done once per frame. This, not the few per cent of header bytes saved, is why clusters run jumbo frames.
\nThe tempting 360 ns counts only the 9 000 bytes of the IP packet; the wire also carries the Ethernet header, the FCS, the preamble and the gap.",
                tidy(jumbo200, 1),
                tidy(jumbo200, 2),
                tidy(frame200, 1),
            ),
        )
        .hint("A frame's line time is its MTU plus 38 bytes; a link of 200 Gb/s sends 200 bits every nanosecond.")
        .text(&format!(
            r#"
**The path of a received packet**, in Linux 7.0:

1. **The ring.** The driver gives the network card, the **NIC**, rings of descriptors, each pointing at an empty buffer in memory. The NIC writes each arriving frame into the next buffer by **DMA**, direct memory access, without the CPU, and marks the descriptor done. `ethtool -g` shows a ring's size: 256 descriptors on this server.
2. **The interrupt.** `Documentation/networking/napi.rst`: "In basic operation the device notifies the host about new events via an interrupt. The host then schedules a NAPI instance to process the events." **NAPI** is the kernel's receive mechanism (the name "no longer stands for anything in particular"). The handler does little more than schedule it, and masks the interrupt: "Drivers should keep the interrupts masked after scheduling the NAPI instance - until NAPI polling finishes any further interrupts are unnecessary."
3. **The poll.** In a **softirq**, the deferred half of interrupt work that the kernel runs soon after the handler returns, `net_rx_action` calls the driver's poll, which takes finished descriptors off the ring, wraps each frame in an `sk_buff` (the kernel's record of a packet) and gives the ring a fresh buffer. One poll takes at most its **budget**, the instance's weight: 64 frames, `NAPI_POLL_WEIGHT`, the default that `netif_napi_add` gives and the most drivers are advised to use (`include/linux/netdevice.h`); this server's `virtio_net` uses 64 (`/sys/module/virtio_net/parameters/napi_weight`). One softirq run stops after `net.core.netdev_budget` frames in all, 300 here, or `netdev_budget_usecs`, 2 000 µs here; then `net_rx_action` (`net/core/dev.c`) counts a `time_squeeze` and leaves the rest for its next run. A poll that empties the ring ends with `napi_complete_done`, and only then does the driver unmask the interrupt.
4. **GRO**, generic receive offload, merges consecutive segments of one flow into one large packet before IP sees them: up to {per} full segments of 1 448 bytes, because `skb_gro_receive` (`net/core/gro.c`) refuses a segment once the packet would reach the device's `gro_ipv4_max_size` (`gro_max_size` for IPv6), 65 536 bytes here for both, counting the IP and TCP headers. `napi_complete_done` sends what GRO holds up the stack.
5. **IP and TCP** run once per merged packet: the checks, the socket lookup, the sequence numbers, an ACK to schedule.
6. **The socket.** The data waits in the socket's receive queue, within `tcp_rmem`, and the kernel wakes the thread blocked in `recv`.
7. **The copy.** `recv` is a system call (*System calls: asking the kernel*; the Linux lab's `dd` run came to about 300 ns a call), and it copies the bytes from the kernel's buffers into yours: a pass over every byte at memory speed, about 10 GB/s for one core (*Memory bandwidth and why more cores stop helping*).

One training step of the running example, 4.875 GB at an MTU of 1 500, is {} frames through stages 1 to 4, and with GRO at best {} packets through stage 5, if every merged packet reached the limit.
"#,
            whole(step_frames),
            whole(step_packets),
        ))
        .order(
            "rxpath",
            "Put the steps of receiving one TCP segment in the order they happen.",
            &[
                "The NIC writes the frame into a ring buffer by DMA",
                "The NIC raises an interrupt, and the handler schedules NAPI",
                "The driver's poll takes the frame off the ring, in a softirq",
                "GRO merges it with the next segments of its flow",
                "IP and TCP process the merged packet",
                "The data waits in the socket's receive queue",
                "recv copies it into the program's memory",
            ],
            "The NIC acts first and alone: the frame is in memory before any core knows it exists. The interrupt only says that something arrived; the real work runs later, in the softirq, a budget's worth at a time. GRO must come before IP and TCP, since its whole point is that they run once per merged packet instead of once per frame. The data then sits in the socket until the program asks for it, and the copy is the last step, made by the program's own system call, on the program's own time.
\nThe order to remember is where the batching happens: the interrupt is shared by a poll's frames, IP and TCP by GRO's segments, and the system call by however much data waited in the socket.",
        )
        .hint("The NIC acts before any core does. And GRO exists to make the protocol code run fewer times.")
        .text(
            r#"
**On this server.** The virtual NIC, a `virtio_net` card (its interface is shown here as `eth0`), has one queue pair, and its receive interrupt has gone to CPU0 every time since the machine started:

```
$ grep -E ' CPU0|virtio1-(input|output)' /proc/interrupts
           CPU0       CPU1
 80:    2930247          0 ITS-PCI-MSIX-0000:00:06.0   1 Edge      virtio1-input.0
 81:          0     964379 ITS-PCI-MSIX-0000:00:06.0   2 Edge      virtio1-output.0
$ grep -E 'CPU0|NET_RX' /proc/softirqs
                    CPU0       CPU1
      NET_RX:    5440215    2590141
$ ethtool -c eth0 | grep -E 'Adaptive|^(rx|tx)-(usecs|frames):'
Adaptive RX: off  TX: n/a
rx-usecs:	0
rx-frames:	1
tx-usecs:	0
tx-frames:	1
$ ethtool -l eth0 | tail -1
Combined:	1
$ cat /proc/net/softnet_stat
004e97ba 00000000 00000094 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000
00184475 00000000 00000001 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000000 00000001 00000000 00000000
```

`/proc/net/softnet_stat` has one line per core and fifteen hexadecimal columns, which `softnet_seq_show` in `net/core/net-procfs.c` writes at v7.0 in this order: packets **processed**, packets **dropped** at the backlog, **time_squeeze** (a softirq run that used up its packet or time budget), six zeros kept for counters that no longer exist, the times another core woke this one with an inter-processor interrupt to process packets that RPS steered to it, the flow-limit count, the backlog's length, the core's number, and the two parts of that length. CPU0 has processed 0x004e97ba = 5 150 650 packets and run out of budget 0x94 = 148 times; CPU1 has processed 1 590 389.

`rx-usecs 0` and `rx-frames 1` mean no coalescing at all: an interrupt for every frame, which a figure below prices.
"#,
        )
        .figure(
            fig("kern-path"),
            "One message's way from the wire into the program, priced on the core that receives it, on a 100 Gb/s link. The rows are the stages of the receive path with their CPU time for the whole message; below, that time against the time the link takes to deliver the message, and the latency of a lone message from its first frame to the program. The prices are the model's choices: an interrupt 1 µs, shared by a poll's 64 frames under load; the driver 50 ns a frame; GRO 20 ns a frame; IP and TCP 400 ns a packet; a system call 300 ns, an io_uring completion 50 ns; the copy at 10 GB/s; a sleeping reader's wake-up 2 µs; and a NIC that raises its interrupt 8 µs after a lone frame. Slide the message size; pick the MTU and the way the program waits; switch GRO.",
        )
        .goal(
            "fill",
            "With 64 KiB messages, find a configuration in which one core keeps up with the 100 Gb/s link.",
            fig("kern-path"),
            "size=65536&fills=1",
            &format!(
                "Zero-copy receive, with GRO on, at either MTU: at 1 500 the core needs {} for a message the link delivers in {}, and at 9 000 only {}. Even with GRO off, jumbo frames with zero-copy get there: {} against {}, since 8 frames make only 8 passes of IP and TCP.
\nNo configuration that keeps the copy gets there. Copying 65 536 bytes at 10 GB/s takes {} by itself, more than the link's {} for the whole message: at 10 GB/s a core copies 80 Gb/s at most. With the copy, GRO and an MTU of 1 500 the core manages {} Gb/s; jumbo frames raise it to {} Gb/s, since the per-frame stages shrink sixfold, but the copy stays. Without GRO it is {} Gb/s: 46 passes of IP and TCP instead of 2. Busy polling changes nothing here: under load the reader is never asleep, and busy polling buys latency, not throughput.",
                ns_label(zc.cpu),
                ns_label(zc.link),
                ns_label(zc9.cpu),
                ns_label(zc9_bare.cpu),
                ns_label(zc9_bare.link),
                ns_label(65_536.0 / COPY_GBS),
                ns_label(base.link),
                tidy(base.core_gbps(65_536.0), 1),
                tidy(copy9.core_gbps(65_536.0), 1),
                tidy(bare.core_gbps(65_536.0), 1),
            ),
        )
        .hint("Look at the largest row once GRO is on. Which way of waiting for data removes it?")
        .goal(
            "lowlat",
            "Now with 64-byte messages, the size of a small request or a key-value lookup: bring a lone message's latency under 1 µs.",
            fig("kern-path").set("size", 64),
            "size=64&under_us=1",
            &format!(
                "Busy polling: {} from the first bit on the wire to the program, against {} for a reader that sleeps. A sleeping reader pays three waits the busy poller does not: the NIC's coalescing timer, the interrupt, and the wake-up of the thread. The busy poller's thread spins in the kernel and finds the frame in the ring itself, before any interrupt.
\nThe price is a core. The spinning thread holds its core for up to the `SO_BUSY_POLL` time on every wait, so a thread that polls continuously costs a core to save some 11 µs a message, while the work per message stays the same, {}: it is a trade of a core for latency. MTU and GRO hardly matter for a message of one frame. Zero-copy receive does not help either: for 64 bytes the copy takes {}, and the reader still sleeps.",
                ns_label(small_busy.latency),
                ns_label(small.latency),
                ns_label(small.cpu),
                ns_label(64.0 / COPY_GBS),
            ),
        )
        .hint("Of a sleeping reader's latency, the coalescing timer, the interrupt and the wake-up are most of it. Which way of waiting skips all three?")
        .text(
            r#"
**Small writes on this server.** A Python 3.14 script sends 8 MiB over loopback three times, in writes of 64 bytes, 4 KiB and 64 KiB, and counts the calls on both sides, the data segments TCP sent (from `ss`), and the softirqs and packets of the whole machine meanwhile:

```python
import socket, subprocess, threading, time

TOTAL = 8 << 20  # 8 MiB for each write size

def net_rx():
    for line in open("/proc/softirqs"):
        if line.split()[0] == "NET_RX:":
            return sum(int(x) for x in line.split()[1:])

def processed():
    return sum(int(l.split()[0], 16) for l in open("/proc/net/softnet_stat"))

def run(size):
    srv = socket.socket()
    srv.bind(("127.0.0.1", 0))
    srv.listen(1)
    port = srv.getsockname()[1]
    reads = [0, 0]  # recv calls, bytes

    def receive():
        conn, _ = srv.accept()
        while b := conn.recv(1 << 16):
            reads[0] += 1
            reads[1] += len(b)
        conn.close()

    t = threading.Thread(target=receive)
    t.start()
    cli = socket.create_connection(("127.0.0.1", port))
    rx0, p0 = net_rx(), processed()
    chunk = b"x" * size
    calls = 0
    for _ in range(TOTAL // size):
        cli.sendall(chunk)
        calls += 1
    while reads[1] < TOTAL:  # wait until the receiver has it all
        time.sleep(0.01)
    info = subprocess.run(
        ["ss", "-tniH", "state", "established", f"dport = :{port}"],
        capture_output=True, text=True,
    ).stdout.split()
    segs = next(f for f in info if f.startswith("data_segs_out:"))
    cli.shutdown(socket.SHUT_WR)
    t.join()
    rx1, p1 = net_rx(), processed()
    cli.close()
    srv.close()
    print(f"{size:>6} B writes: {calls} send calls, {segs}, "
          f"{reads[0]} recv calls for {reads[1]} bytes, "
          f"NET_RX +{rx1 - rx0}, softnet processed +{p1 - p0}")

for size in (64, 4096, 65536):
    run(size)
```

It printed:

```
    64 B writes: 131072 send calls, data_segs_out:14836, 14784 recv calls for 8388608 bytes, NET_RX +29368, softnet processed +29721
  4096 B writes: 2048 send calls, data_segs_out:238, 208 recv calls for 8388608 bytes, NET_RX +255, softnet processed +405
 65536 B writes: 128 send calls, data_segs_out:147, 129 recv calls for 8388608 bytes, NET_RX +103, softnet processed +235
```

Read it line by line.

- The bytes are the same each time. The 64-byte writer made 1 024 times as many `send` calls as the 64 KiB one, 131 072 against 128, and each is a system call of some hundreds of nanoseconds before a byte moves. For small writes the calls are the cost.
- TCP did not send 131 072 segments: it sent 14 836, about 565 bytes each. Linux joins small writes while earlier packets of the flow still wait to leave (`tcp_autocorking`, 1 here: "When applications do consecutive small write()/sendmsg() system calls, we try to coalesce these small writes as much as possible", `ip-sysctl.rst`), and Nagle's algorithm (RFC 9293 section 3.7.4) holds back a small segment while data is unacknowledged. A program that sets `TCP_NODELAY` for latency gives up the second.
- `softnet processed` grew by about twice the data segments, 29 721 for 14 836. On loopback every packet, each data segment and each ACK, goes up the receive side of the stack: `loopback_xmit` hands it to `__netif_rx` (`drivers/net/loopback.c`), and `__netif_receive_skb_core` counts it in `processed`. The few left over are the machine's other traffic. Loopback raises no hardware interrupt at all; the NET_RX softirq does the work.
- The 64 KiB writer sent 147 segments for 128 writes: a write of 65 536 bytes does not fit in one segment of at most 65 483 (loopback's MTU is 65 536, and an IP packet stops at 65 535 bytes).

The counts change from run to run: a second run gave 9 704 segments for the 64-byte writes, since how many writes TCP can join depends on how fast the other side's ACKs come back. Timings on this shared two-core machine are not trusted, so none are shown.
"#,
        )
        .text(
            r#"
**Interrupt coalescing.** An interrupt per frame, as this server's NIC is set, is the dearest case. A NIC can wait and raise one interrupt for several frames. `ethtool -C` sets when, and the kernel's header for it, `include/uapi/linux/ethtool.h`, gives the rule: interrupts "should be coalesced until (usecs > 0 && time_since_first_completion >= usecs) || (max_frames > 0 && completed_frames >= max_frames)". `rx-usecs` is "How many usecs to delay an RX interrupt after a packet arrives", `rx-frames` the "Maximum number of packets to receive before an RX interrupt", and "To disable coalescing, set usecs = 0 and max_frames = 1": exactly the setting above. The header adds: "Some implementations ignore the value of max_frames and use the condition time_since_first_completion >= usecs"; the figure below assumes the count is honoured.

Every interrupt saved is CPU saved, paid for in latency: the first frame of a batch waits for the rest. **Adaptive** coalescing, in the drivers that have it, moves between the two by itself, "to improve latency under low packet rates and improve throughput under high packet rates". NAPI adds batching of its own on top: while a poll runs the interrupt stays masked, so a busy queue raises few interrupts whatever the setting, and `gro_flush_timeout` with `napi_defer_hard_irqs` can keep it masked for longer (napi.rst, "Software IRQ coalescing"). Changing the setting takes root, `sudo ethtool -C eth0 adaptive-rx off rx-usecs 50 rx-frames 64`: part two of this course's lab, not run here.
"#,
        )
        .figure(
            fig("kern-irq").set("msg", 1).set("rate", 5000),
            "Messages arriving over a 100 Gb/s link at the rate you set: a 64-byte message is one frame, a 64 KiB message 46 frames back to back. The NIC follows the rule of `ethtool.h`: an interrupt once the first waiting frame has waited rx-usecs, or once rx-frames frames are waiting. Top: the frames over the time shown; middle: how long each batch waited; bottom: the interrupts. Each interrupt costs 1 µs of a core, the model's choice, and NAPI's masking, which lowers the count further under load, is left out.",
        )
        .goal(
            "coalesce",
            "64 KiB messages arrive 5 000 times a second. Bring the interrupts under 10 000 a second while no frame waits more than 50 µs.",
            fig("kern-irq").set("msg", 1).set("rate", 5000),
            "msg=1&rate=5000&irqs_below=10000&wait_at_most=50",
            "One interrupt per message does it: 5 000 a second. Any rx-frames from 47 up with an rx-usecs between 6 and 50 does it. So does rx-frames 46 with any rx-usecs except 1 to 5, since the count then fires on each message's last frame before the timer can. A message's 46 frames arrive within about 5.5 µs and the next message 200 µs later, so a timer of 6 to 50 µs catches the whole message and nothing after it.
\nSet the timer above 50 µs with rx-frames over 46 and the first frame waits too long. Set it under 6 µs and the timer splits each message into two or more batches, 10 000 interrupts a second or more. And set rx-frames to 64 with rx-usecs 0, the frame count alone: a message never brings 64 frames, so its frames wait for the next message, 200 µs later. That is why the rule has a timer: under light traffic the count alone can wait for ever.",
        )
        .hint("A message is 46 frames within about 5.5 µs, and the next one comes 200 µs later. Let one interrupt cover exactly one message.")
        .about(
            "irqrate",
            "Full frames arrive steadily at 10 Gb/s, 812 744 a second. The NIC is set to rx-usecs 50 and rx-frames 128. How many interrupts a second does it raise?",
            irqs,
            100.0,
            "interrupts a second",
            &format!(
                "About {}. Frames come every 1 538 × 8 / 10 = 1 230.4 ns. The timer runs from the first frame of a batch, and the frames that arrive before it has waited 50 µs are the ones at 0, 1.23, …, 49.2 µs: 50 000 / 1 230.4 = {}, so {} frames. That is fewer than 128, so the timer, not the count, ends each batch, and the next batch starts with the frame after it, {} × 1 230.4 ns after the last one began: {} / {} = {} interrupts a second.
\nThe quick answer, one interrupt every 50 µs, 20 000 a second, is not it: a batch is a whole number of frames, 41, and 41 frames span 41 × 1 230.4 = 50 446 ns, a little more than 50 µs, so there are fewer batches a second. Without coalescing it would be 812 744 interrupts a second, one a frame: at 1 µs each, 81% of a core in handlers alone.",
                whole(irqs),
                tidy(50_000.0 / line_ns(1538.0, 10.0), 2),
                batch,
                batch,
                whole(ten),
                batch,
                whole(irqs),
            ),
        )
        .hint("How many frames arrive within 50 µs of the first one? Is that more or fewer than 128?")
        .text(
            r#"
**The send path** runs the other way, with batching of its own. `send` copies your bytes into the socket's send buffer (`tcp_wmem`, 4 MiB at most here), TCP cuts the stream into segments, IP adds its header, the driver posts descriptors and the NIC reads the bytes by DMA. The cutting is per-segment work, and two offloads move it (`Documentation/networking/segmentation-offloads.rst`):

- **TSO**, TCP segmentation offload: "TCP segmentation allows a device to segment a single frame into multiple frames with a data payload size specified in skb_shinfo()->gso_size." TCP and IP build one packet of up to 64 KiB with one header, and the NIC cuts it into frames and writes each frame's headers.
- **GSO**, generic segmentation offload, "a pure software offload that is meant to deal with cases where device drivers cannot perform the offloads described above": the large packet goes through TCP, IP and the queueing layer whole and "will have its data broken out over multiple skbuffs" only at the end.
- **Checksum offload**: the NIC computes the TCP checksum of *Frames, packets, segments*. "TSO is normally disabled if the Tx checksum offload for a given device is disabled": the NIC must fill in each frame's checksum.

GRO is the mirror of GSO: "Ideally any frame assembled by GRO should be segmented to create an identical sequence of frames using GSO". On this server's NIC, the lines marked `[fixed]`, which cannot be changed, left out:

```
$ ethtool -k eth0 | grep -v fixed
Features for eth0:
tx-checksumming: on
	tx-checksum-ip-generic: on
scatter-gather: on
	tx-scatter-gather: on
tcp-segmentation-offload: on
	tx-tcp-segmentation: on
	tx-tcp-ecn-segmentation: on
	tx-tcp-mangleid-segmentation: off
	tx-tcp6-segmentation: on
generic-segmentation-offload: on
generic-receive-offload: on
tx-nocache-copy: off
rx-gro-hw: on
rx-gro-list: off
rx-udp-gro-forwarding: off
```

`rx-gro-hw` is GRO done by the NIC itself; on this virtual machine that is the host's side of `virtio_net`. `ip -d link show` gives the limits for this interface: `gso_max_size 65536`, `gro_max_size 65536`, and for IPv4 `gso_ipv4_max_size 65536` and `gro_ipv4_max_size 65536`.
"#,
        )
        .text(
            r#"
**Spreading over cores.** One core cannot take 100 Gb/s of full frames, so the work is split by flow (`Documentation/networking/scaling.rst`):

- **RSS**, receive side scaling, in the NIC: several receive queues, each with its own interrupt, which can be given its own core. "The filter used in RSS is typically a hash function over the network and/or transport layer headers-- for example, a 4-tuple hash over IP addresses and TCP ports of a packet." The hash's low bits index an **indirection table** of queue numbers; the hash is "usually a Toeplitz hash", and the table should be "at least 4 times larger than the queue count".
- **RPS**, receive packet steering, "logically a software implementation of RSS": the interrupted core takes each packet's flow hash (from the NIC or computed) and queues it on the backlog of the core that hash picks, waking that core with an inter-processor interrupt. It is off until set (`rps_cpus` is 0 here).
- **RFS**, receive flow steering, sends a flow's packets to the core where the thread that reads it last ran, "to increase datacache hitrate".
- **XPS**, transmit packet steering, picks a transmit queue by the sending core or by the receive queue the flow came in on.

Each keeps a flow's packets on one queue or core at a time, on purpose: the packets of one connection handled on two cores at once could reach TCP out of order. RPS spreads work "without introducing reordering", and RFS moves a flow only when no packets of it are still outstanding on the old core. The document names the price: "The trade-off to sending all packets from the same flow to the same CPU is CPU load imbalance if flows vary in packet rate." This server's NIC has a single queue, so all its receive interrupts land on CPU0, as `/proc/interrupts` showed.
"#,
        )
        .figure(
            fig("kern-rss"),
            "Flows from four senders to port 5201 of one host. Each flow is hashed by a Toeplitz hash of its addresses and ports with a fixed 40-byte key of the model's own; the hash's low 7 bits pick an entry of a 128-entry indirection table that holds the queues in turn, and each queue has its own core. A mouse flow offers 5 Gb/s, an elephant 60 Gb/s, and a core takes 40 Gb/s of receive work (about what the first figure gives with GRO and the copy at an MTU of 1 500): the model's choices. Press a flow to make it an elephant or a mouse again; add or remove flows; pick the number of queues.",
        )
        .goal(
            "onecore",
            "With 4 queues, make a set of flows in which one core is saturated and the other three are idle.",
            fig("kern-rss"),
            "queues=4&saturated=1&idle=3",
            "Remove flows until one is left and make it an elephant: its 60 Gb/s land on one queue, its core saturates at 40, and three cores have nothing to do. Now pick 8 queues: the elephant stays on one core and seven are idle. More queues spread more *flows*; a single flow's 4-tuple has one hash, so one queue, so one core, however many there are. Only more flows help.
\nThat is a training job's situation: a ring all-reduce over TCP is a few very large flows, one to each neighbour. Libraries split them on purpose. NCCL's socket transport (its documentation, version 2.32.3) has `NCCL_SOCKET_NTHREADS` helper threads per connection and `NCCL_NSOCKS_PERTHREAD` sockets per thread, and says of the first: \"For generic 100G networks, this value can be manually set to 4.\" Several sockets are several 4-tuples, which RSS can put on several cores.",
        )
        .hint("A flow always lands on the same queue. What happens with a single flow that offers more than a core can take?")
        .text(&format!(
            r#"
**The copy.** Everything so far works on frames and packets, and batching shrinks it. The copy works on bytes: `recv` reads each byte from the kernel's buffer and writes it into yours, and no batching makes that smaller. At 200 Gb/s, 25 GB/s arrive. One core's `memcpy` runs at about 10 GB/s on a server, so copying alone needs {} cores, all the time. And memory sees each byte three times: the NIC's DMA writes it, the copy reads it and writes it again: 75 GB/s in this count, over a third of the 204.8 GB/s of the eight-channel DDR4-3200 socket in *Memory bandwidth and why more cores stop helping*; that lesson's write-allocate read can add a fourth pass, and a buffer that stays in cache saves some. Each further copy in your own program, chunks joined into one `bytes`, a buffer turned into a tensor, costs as much again.
"#,
            tidy(copy_cores_200, 1),
        ))
        .figure(
            fig("kern-copy"),
            "Received bytes on their way from the NIC into the program, and the cores a host spends copying them. The NIC writes each byte into memory by DMA, which costs no core; each copy after that reads it and writes it once, at the rate one core copies; the memory traffic counts those three passes, leaving out a write-allocate read, which can add a fourth, and what a cache saves. Slide the line rate, the copies each byte goes through, and one core's copy rate. Below: the cores the copies keep busy at full line rate, the memory traffic, and the core-seconds of copying for one training step of the running example. Headers and the rest of the receive path are left out.",
        )
        .goal(
            "twocores",
            "With one copy and a core that copies 10 GB/s, find the line rate at which copying alone keeps two cores busy.",
            fig("kern-copy"),
            "copies=1&rate=10&cores=2",
            "160 Gb/s. 160 Gb/s is 20 GB/s, and at 10 GB/s a core that is two cores doing nothing but `memcpy`. At 100 Gb/s it is 1.25 cores, at 400 Gb/s five.
\nCompare what the network asks of the rest of the path: with GRO and an MTU of 9 000 the per-packet work at 160 Gb/s is a fraction of a core. The copy is the part that grows with the bytes, and the bytes are what a faster link brings. A second copy in the program doubles it to four cores.",
        )
        .hint("Two cores at 10 GB/s copy 20 GB/s. How many Gb/s is that?")
        .about(
            "stepcopy",
            "One training step receives 4.875 GB on each node. With one copy at 10 GB/s, how many core-seconds of copying does a node spend on one step?",
            step_core_s,
            0.001,
            "s",
            &format!(
                "{} s: 4.875 × 10⁹ bytes / 10 × 10⁹ bytes a second. The wire delivers those bytes in {} s at 200 Gb/s, so while the transfer runs, the copy keeps about {} cores busy: 0.4875 / 0.195.
\nOn a node whose CPUs also feed four GPUs, run the data loader and decode the next batch, two and a half cores taken by `memcpy` during every all-reduce are noticed. And that is with a single copy; a TCP-based all-reduce also needs the CPU for the protocol of every packet. Doing without both is the point of the next lesson.",
                tidy(step_core_s, 4),
                tidy(step_wire, 3),
                tidy(step_core_s / step_wire, 1),
            ),
        )
        .hint("Divide the bytes by one core's copy rate.")
        .text(
            r#"
**What can be switched off or gone around**, each with its interface:

- **Busy polling.** A thread waiting in `recv` polls the NIC's queue itself instead of sleeping until the interrupt: "As is the case with any busy polling it trades off CPU cycles for lower latency" (napi.rst). It is set per socket with `SO_BUSY_POLL`. `net.core.busy_read` sets the default for every socket ("Approximate time in us to busy loop waiting for packets on the device queue"; "a value of 50 is recommended" if you enable it globally); `net.core.busy_poll` sets how long `poll` and `select` spin on such sockets. Both are 0 here. An unprivileged process may set `SO_BUSY_POLL` at v7.0 (`net/core/sock.c` checks only that it is not negative; on this machine Python set it to 50 and read 50 back; socket(7) in man-pages 6.19 still says raising it "requires CAP_NET_ADMIN", but the code has not checked since at least 6.6), while `SO_PREFER_BUSY_POLL`, which keeps the interrupts masked, needs `CAP_NET_ADMIN`.
- **`MSG_ZEROCOPY`** on send (`Documentation/networking/msg_zerocopy.rst`): the kernel pins your pages and the NIC reads them, instead of a copy. "As a result, MSG_ZEROCOPY is generally only effective at writes over around 10 KB." The buffer is shared until the kernel says so: it queues a completion "on the socket error queue", and the program must not change the bytes before then. Over loopback, "all packets generated with MSG_ZEROCOPY that are looped to a local socket will incur a deferred copy". This script asks for it on loopback here:

```python
import select, socket, struct, threading

SO_ZEROCOPY, MSG_ZEROCOPY = 60, 0x4000000

srv = socket.socket()
srv.bind(("127.0.0.1", 0))
srv.listen(1)
got = 0

def receive():
    global got
    conn, _ = srv.accept()
    while b := conn.recv(1 << 16):
        got += len(b)

t = threading.Thread(target=receive)
t.start()
cli = socket.create_connection(srv.getsockname())
cli.setsockopt(socket.SOL_SOCKET, SO_ZEROCOPY, 1)
buf = bytearray(1 << 20)
for _ in range(4):
    cli.sendall(buf, MSG_ZEROCOPY)
p = select.poll()
p.register(cli, 0)
p.poll(1000)  # POLLERR when a notification is queued
_, anc, _, _ = cli.recvmsg(0, 256, socket.MSG_ERRQUEUE)
for level, kind, data in anc:
    errno, origin, _, code, _, lo, hi = struct.unpack("=IBBBBII", data[:16])
    print(f"origin {origin}, calls {lo}..{hi}, ee_code {code}")
cli.close()
t.join()
print(f"received {got} bytes")
```

```
origin 5, calls 0..3, ee_code 1
received 4194304 bytes
```

Origin 5 is `SO_EE_ORIGIN_ZEROCOPY`; calls 0 to 3, all four sends, are complete in one notification; and `ee_code` 1 is `SO_EE_CODE_ZEROCOPY_COPIED` (`include/uapi/linux/errqueue.h`): the kernel copied after all, as the document says it must on loopback. (A first run reported calls 0..2; the fourth completion was still to come.)
"#,
        )
        .text(
            r#"
- **`sendfile` and `splice`** move data between file descriptors inside the kernel. *Streaming and logs* showed Kafka serving a log segment from the page cache to a socket with `sendfile`. `splice` "moves data between two file descriptors without copying between kernel address space and user address space", one of them a pipe (`splice(2)`, man-pages 6.19).
- **io_uring zero-copy receive** (`Documentation/networking/iou-zcrx.rst`, first in the kernel at v6.15) receives payloads "directly into userspace memory"; it "is different to TCP_ZEROCOPY_RECEIVE in that there are no strict alignment requirements and no need to mmap()/munmap()": another way to receive without a copy. Meanwhile "the packet headers are processed by the kernel TCP stack as normal". It needs NIC features: header/data split, flow steering and RSS, set up with `ethtool` beforehand. That is the zero-copy receive of the first figure.
- **AF_XDP** takes frames before the stack: an XDP program in the driver redirects them, and "AF_XDP sockets enable the possibility for XDP programs to redirect frames to a memory buffer in a user-space application" (`af_xdp.rst`), through rings shared with the kernel. No TCP: the program gets frames.
- **DPDK** takes the whole NIC away from the kernel. Its poll-mode drivers "bypass the traditional kernel network stack", and "access Rx and Tx descriptors directly in a polling mode without relying on interrupts" (DPDK 26.11.0 documentation). The program owns the rings, spins on its cores, and brings its own protocol, if any.

Every one of them keeps something. Busy polling and zero-copy keep the kernel's TCP in the path of every packet and the CPU on every header. AF_XDP drops the kernel's stack and DPDK the kernel's driver too, and with them TCP: the program must bring its own reliability, and a DPDK core per queue spins. And unless the NIC places the data, the CPU still touches every byte at least once.
"#,
        )
        .multi(
            "zerocopy",
            "Which of these hold for `MSG_ZEROCOPY` at Linux 7.0?",
            &[
                "It is generally only worth it for writes over about 10 KB",
                "The kernel tells the program when it may reuse the buffer, through the socket's error queue",
                "Over loopback the data is still copied, later",
                "Passing the flag guarantees that the copy is avoided",
                "The program may overwrite the buffer as soon as send returns",
            ],
            &[0, 1, 2],
            "The first three are the document's own words. Zero-copy replaces a copy with pinning pages and a completion, which costs more than copying a small buffer, hence \"only effective at writes over around 10 KB\". The completion arrives on the error queue, and over loopback the copy is deferred, not avoided: the run above got `SO_EE_CODE_ZEROCOPY_COPIED`.
\nThe flag is \"a hint to the kernel to apply copy avoidance, and a contract that the kernel will queue a completion notification. It is not a guarantee that the copy is elided.\" And the buffer belongs to the kernel until its completion arrives: \"the process cannot immediately overwrite the buffer after system call return without possibly modifying the data in flight\". The tempting wrong answer is the last: with a plain `send`, returning means the bytes are copied and the buffer is yours again; with `MSG_ZEROCOPY` it does not.",
        )
        .text(
            "**What you can do now**

- Follow a received packet through the ring, the interrupt, NAPI's poll and its budget, GRO, IP and TCP, the socket and the copy, and say what each costs and what batches it.
- Compute a frame's time budget at a line rate and MTU, and say why jumbo frames cut the work per byte.
- Read `/proc/interrupts`, `/proc/softirqs`, `/proc/net/softnet_stat` and `ethtool -c`, `-k`, `-l` and `-g` on a live machine.
- Size interrupt coalescing: the interrupts a second and the latency a setting adds.
- Say why RSS, RPS and RFS spread flows and not bytes, so that one elephant flow stays on one core.
- Count the cores a line rate costs in copies, and say what busy polling, `MSG_ZEROCOPY`, `sendfile`, io_uring zero-copy receive, AF_XDP and DPDK each remove and keep.

Next: taking the kernel out.",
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
        format!("{} \u{00b5}s", tidy(ns / 1000.0, 1))
    }
}

// One message's way to the program: kern-path.

/// The model's prices, in nanoseconds.
const IRQ_NS: f64 = 1000.0;
/// Frames one poll takes under load, so the frames an interrupt serves.
const POLL_WEIGHT: f64 = 64.0;
const DRIVER_NS: f64 = 50.0;
const GRO_NS: f64 = 20.0;
const TCP_NS: f64 = 400.0;
const CALL_NS: f64 = 300.0;
/// Reading a completion from io_uring's ring.
const RING_NS: f64 = 50.0;
const WAKE_NS: f64 = 2000.0;
/// One core's copy rate, GB/s: bytes a nanosecond.
const COPY_GBS: f64 = 10.0;
/// The NIC's interrupt delay after a lone frame.
const TIMER_NS: f64 = 8000.0;
const LINK_GBPS: f64 = 100.0;

/// How the program waits for its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reader {
    Sleep,
    Busy,
    ZeroCopy,
}

impl Reader {
    const ALL: [Self; 3] = [Self::Sleep, Self::Busy, Self::ZeroCopy];

    fn key(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Busy => "busy",
            Self::ZeroCopy => "zc",
        }
    }
}

/// What one message costs the receiving core.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Work {
    frames: f64,
    packets: f64,
    /// Interrupts, driver, GRO, IP and TCP, the call, the copy.
    stages: [f64; 6],
    cpu: f64,
    /// The link's time for the message, framing included.
    link: f64,
    /// A lone message, from its first frame to the program.
    latency: f64,
}

impl Work {
    fn fills(&self) -> bool {
        self.cpu <= self.link
    }

    /// The data one core keeps up with, Gb/s, at most the link's.
    fn core_gbps(&self, bytes: f64) -> f64 {
        bytes * 8.0 / self.cpu.max(self.link)
    }

    fn link_gbps(&self, bytes: f64) -> f64 {
        bytes * 8.0 / self.link
    }
}

fn work(bytes: f64, mtu: f64, gro: bool, reader: Reader) -> Work {
    let frames = frames_for(bytes, mtu);
    let packets = if gro {
        (frames / gro_segments(mtu)).ceil()
    } else {
        frames
    };
    let zc = reader == Reader::ZeroCopy;
    let stages = [
        IRQ_NS * frames / POLL_WEIGHT,
        DRIVER_NS * frames,
        if gro { GRO_NS * frames } else { 0.0 },
        TCP_NS * packets,
        if zc { RING_NS } else { CALL_NS },
        if zc { 0.0 } else { bytes / COPY_GBS },
    ];
    let cpu = stages.iter().sum();
    let link = line_ns(bytes + PER_FRAME * frames, LINK_GBPS);
    let waits = if reader == Reader::Busy {
        link
    } else {
        link.max(TIMER_NS) + IRQ_NS + WAKE_NS
    };
    let latency = waits + stages[1..].iter().sum::<f64>();
    Work {
        frames,
        packets,
        stages,
        cpu,
        link,
        latency,
    }
}

/// The message sizes the slider offers.
const SIZES: [f64; 8] = [
    64.0,
    256.0,
    1024.0,
    4096.0,
    16_384.0,
    65_536.0,
    262_144.0,
    1_048_576.0,
];

/// One message's way from the wire to the program.
#[derive(Clone, Debug)]
pub struct Journey {
    size: usize,
    jumbo: bool,
    gro: bool,
    reader: Reader,
}

impl Journey {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("size", 65_536.0);
        let size = SIZES
            .iter()
            .position(|&s| s >= want - 1e-6)
            .unwrap_or(SIZES.len() - 1);
        let reader = match spec.text("reader", "sleep") {
            "busy" => Reader::Busy,
            "zc" => Reader::ZeroCopy,
            _ => Reader::Sleep,
        };
        Self {
            size,
            jumbo: spec.number("mtu", 1500.0) >= 9000.0,
            gro: !spec.flag("nogro"),
            reader,
        }
    }

    fn bytes(&self) -> f64 {
        SIZES[self.size]
    }

    fn mtu(&self) -> f64 {
        if self.jumbo { 9000.0 } else { 1500.0 }
    }

    fn now(&self) -> Work {
        work(self.bytes(), self.mtu(), self.gro, self.reader)
    }
}

impl Figure for Journey {
    fn size(&self) -> (u32, u32) {
        (400, 322)
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let w = self.now();
        let frames = w.frames as usize;
        let packets = w.packets as usize;
        let head = if self.gro {
            format!(
                "A {} message: {}, {} after GRO",
                bytes(self.bytes()),
                counted(frames, "frame", "frames"),
                counted(packets, "packet", "packets")
            )
        } else {
            format!(
                "A {} message: {}, GRO off",
                bytes(self.bytes()),
                counted(frames, "frame", "frames")
            )
        };
        svg.text((8.0, 16.0), "lf-small lf-bold", &head);
        let zc = self.reader == Reader::ZeroCopy;
        let rows: [(&str, String); 7] = [
            ("NIC writes it by DMA", "no CPU".to_owned()),
            ("Interrupts", ns_label(w.stages[0])),
            ("NAPI poll, driver", ns_label(w.stages[1])),
            (
                "GRO",
                if self.gro {
                    ns_label(w.stages[2])
                } else {
                    "off".to_owned()
                },
            ),
            ("IP and TCP", ns_label(w.stages[3])),
            (
                if zc {
                    "io_uring completion"
                } else {
                    "recv system call"
                },
                ns_label(w.stages[4]),
            ),
            (
                "Copy to user",
                if zc {
                    "none".to_owned()
                } else {
                    ns_label(w.stages[5])
                },
            ),
        ];
        let (bar_x, bar_w) = (158.0, 150.0);
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 28.0 + 25.0 * i as f64;
            svg.rect((4.0, y, 392.0, 22.0), 3.0, "lf-soft");
            svg.text((10.0, y + 15.0), "lf-small", label);
            let share = if i == 0 { 0.0 } else { w.stages[i - 1] / w.cpu };
            if share > 0.0 {
                svg.rect(
                    (bar_x, y + 5.0, (bar_w * share).max(1.5), 12.0),
                    2.0,
                    "lf-fill-accent",
                );
            }
            svg.text((390.0, y + 15.0), "lf-end lf-small lf-mono", value);
        }
        // The core's time against the link's.
        let top = w.cpu.max(w.link);
        let cy = 212.0;
        let pairs = [
            (
                "CPU a message",
                w.cpu,
                if w.fills() {
                    "lf-fill-good"
                } else {
                    "lf-fill-bad"
                },
            ),
            ("Link a message", w.link, "lf-c2"),
        ];
        for (i, (label, ns, class)) in pairs.iter().enumerate() {
            let y = cy + 22.0 * i as f64;
            svg.text((8.0, y + 13.0), "lf-small", label);
            svg.rect((104.0, y + 3.0, 204.0 * ns / top, 13.0), 2.0, class);
            svg.text((390.0, y + 13.0), "lf-end lf-small lf-mono", &ns_label(*ns));
        }
        let msgs = 1e9 / w.cpu;
        svg.text(
            (8.0, 276.0),
            "lf-small",
            &format!(
                "One core: {} messages a second, {} of {} Gb/s",
                whole(msgs),
                tidy(w.core_gbps(self.bytes()), 1),
                tidy(w.link_gbps(self.bytes()), 1)
            ),
        );
        svg.text(
            (8.0, 294.0),
            if w.fills() {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            if w.fills() {
                "it keeps up with the link"
            } else {
                "it cannot keep up with the link"
            },
        );
        svg.text(
            (8.0, 314.0),
            "lf-small",
            &format!(
                "A lone message reaches the program after {}",
                ns_label(w.latency)
            ),
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        let reader = Reader::ALL
            .iter()
            .position(|r| *r == self.reader)
            .unwrap_or(0);
        vec![
            slider(
                "size",
                "Message size",
                (0.0, (SIZES.len() - 1) as f64, 1.0),
                self.size as f64,
                bytes(self.bytes()),
            ),
            pick("mtu", "MTU", &["1 500", "9 000"], usize::from(self.jumbo)),
            toggle("gro", "GRO", self.gro),
            pick(
                "reader",
                "The program",
                &["recv, sleeping", "recv, busy polling", "zero-copy receive"],
                reader,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, SIZES.len() as u32 - 1) as usize;
        }
        if let Some(i) = action.picked("mtu") {
            self.jumbo = i == 1;
        }
        if action.pressed() == Some("gro") {
            self.gro = !self.gro;
        }
        if let Some(i) = action.picked("reader") {
            self.reader = Reader::ALL[i.min(2)];
        }
    }

    fn readout(&self) -> String {
        let w = self.now();
        format!(
            "A {} message at an MTU of {} is {} and {}; one core spends {} on it and keeps up with {} messages a second, {} Gb/s, where the link delivers {} Gb/s of data; a lone one reaches the program {} after its first frame.",
            bytes(self.bytes()),
            grouped(self.mtu() as u128),
            counted(w.frames as usize, "frame", "frames"),
            if self.gro {
                counted(w.packets as usize, "packet after GRO", "packets after GRO")
            } else {
                "GRO is off".to_owned()
            },
            ns_label(w.cpu),
            whole(1e9 / w.cpu),
            tidy(w.core_gbps(self.bytes()), 1),
            tidy(w.link_gbps(self.bytes()), 1),
            ns_label(w.latency),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let w = self.now();
        all_wanted(goal, |key, want| match key {
            "size" => is(want, self.bytes()),
            "mtu" => is(want, self.mtu()),
            "gro" => flag(want, self.gro),
            "reader" => want == self.reader.key(),
            "fills" => flag(want, w.fills()),
            "under_us" => want.parse::<f64>().is_ok_and(|us| w.latency < us * 1000.0),
            _ => false,
        })
    }
}

// Interrupt coalescing: kern-irq.

/// The message rates the slider offers, a second.
const RATES: [f64; 10] = [
    1_000.0,
    2_000.0,
    5_000.0,
    10_000.0,
    20_000.0,
    50_000.0,
    100_000.0,
    200_000.0,
    500_000.0,
    1_000_000.0,
];

/// Frames in a 64 KiB message at an MTU of 1 500.
const BIG_FRAMES: usize = 46;

/// One batch of frames: the first's arrival and the interrupt, in ns.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Batch {
    first: f64,
    fire: f64,
}

/// The batches fired so far.
#[derive(Clone, Debug, Default)]
struct Tally {
    batches: Vec<Batch>,
    fired: usize,
    wait_sum: f64,
    max_wait: f64,
}

impl Tally {
    /// An interrupt `at` for the batch (first arrival, size, arrivals' sum).
    #[allow(clippy::cast_precision_loss)]
    fn fire(&mut self, at: f64, (first, count, sum): (f64, usize, f64)) {
        self.batches.push(Batch { first, fire: at });
        self.fired += count;
        self.wait_sum += at * count as f64 - sum;
        self.max_wait = self.max_wait.max(at - first);
    }
}

/// What a coalescing setting does to a stream of messages.
#[derive(Clone, Debug, PartialEq)]
struct IrqRun {
    /// Time between messages, ns.
    period: f64,
    /// Time between the frames of a message, ns.
    spacing: f64,
    frames_each: usize,
    per_sec: f64,
    batch: f64,
    /// The longest and the average wait of a frame, ns.
    max_wait: f64,
    mean_wait: f64,
    batches: Vec<Batch>,
}

/// Interrupt coalescing against a stream of messages.
#[derive(Clone, Debug)]
pub struct Coalesce {
    big: bool,
    rate: usize,
    usecs: u32,
    frames: u32,
}

impl Coalesce {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.number("rate", 10_000.0);
        Self {
            big: spec.number("msg", 0.0) >= 1.0,
            rate: RATES
                .iter()
                .position(|&r| r >= want - 1e-6)
                .unwrap_or(RATES.len() - 1),
            usecs: stop(spec.number("usecs", 0.0), 0, 200),
            frames: stop(spec.number("frames", 1.0), 1, 128),
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn run(&self) -> IrqRun {
        let (n, data) = if self.big {
            (BIG_FRAMES, 65_536.0)
        } else {
            (1, 64.0)
        };
        let msg_line = line_ns(data + PER_FRAME * n as f64, LINK_GBPS);
        let period = (1e9 / RATES[self.rate]).max(msg_line);
        let spacing = msg_line / n as f64;
        let usecs = f64::from(self.usecs) * 1000.0;
        let limit = self.frames as usize;
        let mut tally = Tally::default();
        // The batch waiting: its first arrival, its size, its arrivals' sum.
        let mut open: Option<(f64, usize, f64)> = None;
        let mut seen = 0usize;
        'stream: for k in 0.. {
            for j in 0..n {
                let t = f64::from(k) * period + j as f64 * spacing;
                if let Some(b) = open
                    && usecs > 0.0
                    && b.0 + usecs <= t
                {
                    tally.fire(b.0 + usecs, b);
                    open = None;
                }
                let b = open.map_or((t, 1, t), |(f, c, s)| (f, c + 1, s + t));
                if b.1 >= limit {
                    tally.fire(t, b);
                    open = None;
                } else {
                    open = Some(b);
                }
                seen += 1;
                if seen >= 200_000 || tally.batches.len() >= 400 {
                    break 'stream;
                }
            }
        }
        let count = tally.batches.len().max(1) as f64;
        let batch = tally.fired as f64 / count;
        let frame_rate = n as f64 * 1e9 / period;
        IrqRun {
            period,
            spacing,
            frames_each: n,
            per_sec: frame_rate / batch.max(1.0),
            batch,
            max_wait: tally.max_wait,
            mean_wait: tally.wait_sum / (tally.fired.max(1) as f64),
            batches: tally.batches,
        }
    }
}

impl Figure for Coalesce {
    fn size(&self) -> (u32, u32) {
        (400, 232)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.run();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} messages ({}) at {} a second",
                if self.big { "64 KiB" } else { "64-byte" },
                counted(r.frames_each, "frame", "frames"),
                whole(1e9 / r.period)
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-tiny lf-muted",
            &format!(
                "rx-usecs {}, rx-frames {}: interrupt {} at {}",
                self.usecs,
                self.frames,
                if self.usecs == 0 {
                    "only".to_owned()
                } else {
                    format!("after {} \u{00b5}s or", self.usecs)
                },
                counted(self.frames as usize, "frame", "frames")
            ),
        );
        let window = (3.0 * r.period).clamp(20_000.0, 600_000.0);
        let (x0, span) = (8.0, 384.0);
        let x_of = |t: f64| x0 + span * (t / window).min(1.0);
        svg.text((x0, 46.0), "lf-tiny lf-muted", "frames arriving");
        let mut k = 0.0;
        while k * r.period < window {
            let start = k * r.period;
            let end = start + r.spacing * (r.frames_each as f64 - 1.0);
            if r.frames_each == 1 {
                svg.line((x_of(start), 51.0), (x_of(start), 69.0), "lf-line");
            } else {
                let w = (x_of(end) - x_of(start)).max(2.0);
                svg.rect((x_of(start), 51.0, w, 18.0), 1.0, "lf-c1");
            }
            k += 1.0;
        }
        svg.text((x0, 84.0), "lf-tiny lf-muted", "waiting for the interrupt");
        svg.text((x0, 118.0), "lf-tiny lf-muted", "interrupts");
        let mut shown = 0usize;
        for b in r.batches.iter().take_while(|b| b.first < window) {
            let (a, z) = (x_of(b.first), x_of(b.fire));
            svg.rect((a, 89.0, (z - a).max(1.0), 9.0), 1.0, "lf-fill-warn");
            if b.fire <= window {
                svg.line((z, 122.0), (z, 140.0), "lf-accent-line");
                shown += 1;
            }
        }
        svg.line((x0, 146.0), (x0 + span, 146.0), "lf-rule");
        svg.text((x0, 158.0), "lf-tiny lf-muted", "0 \u{00b5}s");
        svg.text(
            (x0 + span, 158.0),
            "lf-end lf-tiny lf-muted",
            &format!(
                "{} \u{00b5}s, {} shown",
                tidy(window / 1000.0, 0),
                counted(shown, "interrupt", "interrupts")
            ),
        );
        svg.text(
            (8.0, 180.0),
            "lf-small",
            &format!(
                "{} interrupts a second, {} frames each",
                whole(r.per_sec),
                tidy(r.batch, 1)
            ),
        );
        svg.text(
            (8.0, 199.0),
            if r.max_wait > 50_000.0 + 1e-6 {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &format!(
                "longest wait {} \u{00b5}s, average {} \u{00b5}s",
                tidy(r.max_wait / 1000.0, 1),
                tidy(r.mean_wait / 1000.0, 1)
            ),
        );
        svg.text(
            (8.0, 218.0),
            "lf-small",
            &format!(
                "handlers: {}% of a core at 1 \u{00b5}s an interrupt",
                tidy(r.per_sec * IRQ_NS / 1e9 * 100.0, 1)
            ),
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "msg",
                "Messages",
                &["64 B, 1 frame", "64 KiB, 46 frames"],
                usize::from(self.big),
            ),
            slider(
                "rate",
                "Messages a second",
                (0.0, (RATES.len() - 1) as f64, 1.0),
                self.rate as f64,
                whole(RATES[self.rate]),
            ),
            slider(
                "usecs",
                "rx-usecs",
                (0.0, 200.0, 1.0),
                f64::from(self.usecs),
                format!("{} \u{00b5}s", self.usecs),
            ),
            slider(
                "frames",
                "rx-frames",
                (1.0, 128.0, 1.0),
                f64::from(self.frames),
                self.frames.to_string(),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("msg") {
            self.big = i == 1;
        }
        if let Some(v) = action.set("rate") {
            self.rate = stop(v, 0, RATES.len() as u32 - 1) as usize;
        }
        if let Some(v) = action.set("usecs") {
            self.usecs = stop(v, 0, 200);
        }
        if let Some(v) = action.set("frames") {
            self.frames = stop(v, 1, 128);
        }
    }

    fn readout(&self) -> String {
        let r = self.run();
        format!(
            "{} messages at {} a second with rx-usecs {} and rx-frames {} raise {} interrupts a second, {} frames each; a frame waits at most {} \u{00b5}s and {} \u{00b5}s on average, and the handlers take {}% of a core.",
            if self.big { "64 KiB" } else { "64-byte" },
            whole(1e9 / r.period),
            self.usecs,
            self.frames,
            whole(r.per_sec),
            tidy(r.batch, 1),
            tidy(r.max_wait / 1000.0, 1),
            tidy(r.mean_wait / 1000.0, 1),
            tidy(r.per_sec * IRQ_NS / 1e9 * 100.0, 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let r = self.run();
        all_wanted(goal, |key, want| {
            let n = want.parse::<f64>();
            match key {
                "msg" => flag(want, self.big),
                "rate" => is(want, RATES[self.rate]),
                "irqs_below" => n.is_ok_and(|v| r.per_sec < v),
                "wait_at_most" => n.is_ok_and(|v| r.max_wait <= v * 1000.0 + 1e-6),
                _ => false,
            }
        })
    }
}

// Flows onto queues and cores: kern-rss.

/// The model's 40-byte hash key, from a fixed generator.
#[allow(clippy::cast_possible_truncation)]
fn rss_key() -> [u8; 40] {
    let mut x: u32 = 0x2545_f491;
    let mut key = [0u8; 40];
    for b in &mut key {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *b = (x >> 16) as u8;
    }
    key
}

/// The Toeplitz hash of `input` under `key`: for each set bit of the
/// input, the 32 bits of the key that start at that bit are XORed in.
fn toeplitz(key: &[u8; 40], input: &[u8]) -> u32 {
    let mut window = u32::from_be_bytes([key[0], key[1], key[2], key[3]]);
    let mut hash = 0;
    for (i, byte) in input.iter().enumerate() {
        for bit in 0..8 {
            if byte & (0x80 >> bit) != 0 {
                hash ^= window;
            }
            let next = 32 + i * 8 + bit;
            window = (window << 1) | u32::from((key[next / 8] >> (7 - next % 8)) & 1);
        }
    }
    hash
}

/// Flow `i`: its sender's last address byte and its source port.
#[allow(clippy::cast_possible_truncation)]
fn flow_tuple(i: usize) -> (u8, u16) {
    let host = 2 + (i % 4) as u8;
    let port = 32_768 + ((i * 7919 + 1237) % 28_232) as u16;
    (host, port)
}

/// The receive queue flow `i` lands on, of `queues`.
fn queue_of(i: usize, queues: usize) -> usize {
    let (host, port) = flow_tuple(i);
    let [p0, p1] = port.to_be_bytes();
    let [d0, d1] = 5201u16.to_be_bytes();
    let input = [10, 0, 0, host, 10, 0, 0, 1, p0, p1, d0, d1];
    let entry = (toeplitz(&rss_key(), &input) & 127) as usize;
    entry % queues
}

const QUEUES: [usize; 4] = [1, 2, 4, 8];
const MOUSE: f64 = 5.0;
const ELEPHANT: f64 = 60.0;
const CORE_GBPS: f64 = 40.0;
const MOST_FLOWS: usize = 12;

/// Flows hashed onto queues, one core each.
#[derive(Clone, Debug)]
pub struct Spread {
    queues: usize,
    /// Each flow: whether it is an elephant.
    flows: Vec<bool>,
}

impl Spread {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.whole("queues", 4).max(1) as usize;
        Self {
            queues: QUEUES.iter().position(|&q| q >= want).unwrap_or(3),
            flows: vec![false; spec.whole("flows", 6).clamp(0, MOST_FLOWS as i64) as usize],
        }
    }

    fn count(&self) -> usize {
        QUEUES[self.queues]
    }

    fn rate(elephant: bool) -> f64 {
        if elephant { ELEPHANT } else { MOUSE }
    }

    /// What each core is offered, Gb/s.
    fn loads(&self) -> Vec<f64> {
        let mut loads = vec![0.0; self.count()];
        for (i, &e) in self.flows.iter().enumerate() {
            loads[queue_of(i, self.count())] += Self::rate(e);
        }
        loads
    }

    fn saturated(&self) -> usize {
        self.loads().iter().filter(|&&l| l >= CORE_GBPS).count()
    }

    fn idle(&self) -> usize {
        self.loads().iter().filter(|&&l| l == 0.0).count()
    }

    fn delivered(&self) -> f64 {
        self.loads().iter().map(|l| l.min(CORE_GBPS)).sum()
    }

    fn offered(&self) -> f64 {
        self.loads().iter().sum()
    }
}

impl Figure for Spread {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let q = self.count();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} hashed onto {}, one core each",
                counted(self.flows.len(), "flow", "flows"),
                counted(q, "queue", "queues")
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-tiny lf-muted",
            "Toeplitz hash of the addresses and ports \u{2192} 128-entry table \u{2192} queue",
        );
        if self.flows.is_empty() {
            svg.text((14.0, 58.0), "lf-small lf-muted", "no flows: add one");
        }
        for (i, &e) in self.flows.iter().enumerate() {
            let y = 40.0 + 20.0 * i as f64;
            let (host, port) = flow_tuple(i);
            let to = queue_of(i, q);
            let label = format!(
                "Flow {} from 10.0.0.{host} port {port}, on queue {to}: press to make it {}",
                i + 1,
                if e { "a mouse" } else { "an elephant" }
            );
            svg.hit(&format!("flow:{i}"), &label, |s| {
                s.rect(
                    (8.0, y, 242.0, 18.0),
                    3.0,
                    if e { "lf-bit lf-chosen" } else { "lf-bit" },
                );
            });
            svg.text(
                (12.0, y + 13.0),
                "lf-small lf-mono",
                &format!("10.0.0.{host}:{port}"),
            );
            svg.text((112.0, y + 13.0), "lf-small", &format!("\u{2192} q{to}"));
            svg.text(
                (245.0, y + 13.0),
                if e {
                    "lf-end lf-small lf-bold"
                } else {
                    "lf-end lf-small"
                },
                &format!(
                    "{} {} Gb/s",
                    if e { "elephant" } else { "mouse" },
                    Self::rate(e)
                ),
            );
        }
        let loads = self.loads();
        let row = (240.0 / q as f64).min(32.0);
        for (c, &load) in loads.iter().enumerate() {
            let y = 40.0 + row * c as f64;
            svg.text(
                (260.0, y + 11.0),
                "lf-tiny",
                &format!("q{c}, core {c}: {} of {}", tidy(load, 0), CORE_GBPS),
            );
            let bar_y = y + 14.0;
            let h = (row - 18.0).clamp(4.0, 12.0);
            svg.rect((260.0, bar_y, 132.0, h), 2.0, "lf-box");
            let share = (load / CORE_GBPS).min(1.0);
            if share > 0.0 {
                let class = if load >= CORE_GBPS {
                    "lf-fill-bad"
                } else {
                    "lf-fill-good"
                };
                svg.rect((260.0, bar_y, 132.0 * share, h), 2.0, class);
            }
        }
        svg.text(
            (8.0, 296.0),
            "lf-small",
            &format!(
                "delivered {} of {} Gb/s offered",
                tidy(self.delivered(), 0),
                tidy(self.offered(), 0)
            ),
        );
        svg.text(
            (8.0, 313.0),
            "lf-small",
            &format!(
                "{} saturated, {} idle",
                counted(self.saturated(), "core", "cores"),
                self.idle()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("add", "Add a flow", self.flows.len() < MOST_FLOWS),
            button("remove", "Remove the last flow", !self.flows.is_empty()),
            pick("queues", "Queues", &["1", "2", "4", "8"], self.queues),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("add") if self.flows.len() < MOST_FLOWS => self.flows.push(false),
            Some("remove") => {
                self.flows.pop();
            }
            _ => {}
        }
        if let Some(i) = action.picked("queues") {
            self.queues = i.min(3);
        }
        if let Some(i) = action.hit("flow:").and_then(|s| s.parse::<usize>().ok())
            && let Some(e) = self.flows.get_mut(i)
        {
            *e = !*e;
        }
    }

    fn readout(&self) -> String {
        let loads: Vec<String> = self.loads().iter().map(|l| tidy(*l, 0)).collect();
        format!(
            "{} on {}: the cores are offered {} Gb/s, each taking at most {}; {} of {} Gb/s is delivered, with {} saturated and {} idle.",
            counted(self.flows.len(), "flow", "flows"),
            counted(self.count(), "queue", "queues"),
            loads.join(", "),
            CORE_GBPS,
            tidy(self.delivered(), 0),
            tidy(self.offered(), 0),
            counted(self.saturated(), "core", "cores"),
            self.idle(),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "queues" => is(want, self.count() as f64),
            "flows" => is(want, self.flows.len() as f64),
            "saturated" => is(want, self.saturated() as f64),
            "idle" => is(want, self.idle() as f64),
            _ => false,
        })
    }
}

// The copies: kern-copy.

/// Received bytes and the cores their copies take.
#[derive(Clone, Debug)]
pub struct Copies {
    gbps: u32,
    copies: u32,
    rate: u32,
}

impl Copies {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            gbps: stop(spec.number("gbps", 100.0) / 10.0, 1, 40) * 10,
            copies: stop(spec.number("copies", 1.0), 0, 4),
            rate: stop(spec.number("rate", 10.0), 2, 40),
        }
    }

    /// GB/s arriving.
    fn arriving(&self) -> f64 {
        f64::from(self.gbps) / 8.0
    }

    fn cores(&self) -> f64 {
        self.arriving() * f64::from(self.copies) / f64::from(self.rate)
    }

    /// GB/s of memory traffic: the NIC's writes, and a read and a write a
    /// copy.
    fn memory(&self) -> f64 {
        self.arriving() * (1.0 + 2.0 * f64::from(self.copies))
    }

    /// Core-seconds of copying for one training step.
    fn step(&self) -> f64 {
        step_bytes() * f64::from(self.copies) / (f64::from(self.rate) * 1e9)
    }
}

impl Figure for Copies {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} Gb/s arriving: {} GB/s into memory",
                self.gbps,
                tidy(self.arriving(), 2)
            ),
        );
        // The buffers each byte passes through.
        let names: Vec<&str> = if self.copies == 0 {
            vec!["NIC", "program"]
        } else {
            ["NIC", "kernel", "program", "copy 2", "copy 3", "copy 4"][..2 + self.copies as usize]
                .to_vec()
        };
        let n = names.len() as f64;
        let gap = 22.0;
        let w = (384.0 - gap * (n - 1.0)) / n;
        for (i, name) in names.iter().enumerate() {
            let x = 8.0 + (w + gap) * i as f64;
            svg.rect(
                (x, 38.0, w, 30.0),
                4.0,
                if i == 0 { "lf-c2" } else { "lf-c1" },
            );
            svg.text(
                (x + w / 2.0, 57.0),
                if n > 4.0 {
                    "lf-mid lf-tiny"
                } else {
                    "lf-mid lf-small"
                },
                name,
            );
            if i > 0 {
                svg.arrow((x - gap + 2.0, 53.0), (x - 2.0, 53.0), "lf-line");
                let what = if i == 1 { "DMA" } else { "copy" };
                svg.text((x - gap / 2.0, 82.0), "lf-mid lf-tiny lf-muted", what);
            }
        }
        // The cores the copies keep busy.
        let cores = self.cores();
        svg.text(
            (8.0, 108.0),
            "lf-small",
            &format!("cores spent copying: {}", tidy(cores, 2)),
        );
        let shown = 16usize;
        for i in 0..shown {
            let x = 8.0 + 24.0 * i as f64;
            svg.rect((x, 116.0, 20.0, 20.0), 3.0, "lf-box");
            let fill = (cores - i as f64).clamp(0.0, 1.0);
            if fill > 0.0 {
                svg.rect((x, 116.0, 20.0 * fill, 20.0), 3.0, "lf-fill-warn");
            }
        }
        if cores > shown as f64 {
            svg.text(
                (392.0, 150.0),
                "lf-end lf-tiny lf-bad",
                "more than 16 cores",
            );
        }
        svg.text(
            (8.0, 170.0),
            "lf-small",
            &format!(
                "memory traffic {} GB/s: NIC writes {}, copies {}",
                tidy(self.memory(), 1),
                tidy(self.arriving(), 1),
                tidy(self.memory() - self.arriving(), 1)
            ),
        );
        svg.text(
            (8.0, 190.0),
            "lf-small",
            &format!(
                "one core copies {} GB/s; {} of each byte",
                self.rate,
                counted(self.copies as usize, "copy", "copies")
            ),
        );
        svg.text(
            (8.0, 214.0),
            "lf-small",
            &format!(
                "a training step's 4.875 GB: {} core-seconds of copying",
                tidy(self.step(), 3)
            ),
        );
        svg.text(
            (8.0, 234.0),
            "lf-tiny lf-muted",
            "the DMA costs no core; headers and the protocol are left out",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "gbps",
                "Line rate",
                (10.0, 400.0, 10.0),
                f64::from(self.gbps),
                format!("{} Gb/s", self.gbps),
            ),
            slider(
                "copies",
                "Copies of each byte",
                (0.0, 4.0, 1.0),
                f64::from(self.copies),
                self.copies.to_string(),
            ),
            slider(
                "rate",
                "One core copies",
                (2.0, 40.0, 1.0),
                f64::from(self.rate),
                format!("{} GB/s", self.rate),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("gbps") {
            self.gbps = stop(v / 10.0, 1, 40) * 10;
        }
        if let Some(v) = action.set("copies") {
            self.copies = stop(v, 0, 4);
        }
        if let Some(v) = action.set("rate") {
            self.rate = stop(v, 2, 40);
        }
    }

    fn readout(&self) -> String {
        format!(
            "At {} Gb/s, {} GB/s arrive; with {} at {} GB/s a core, copying alone keeps {} cores busy, memory carries {} GB/s, and one training step costs {} core-seconds of copying.",
            self.gbps,
            tidy(self.arriving(), 2),
            counted(self.copies as usize, "copy", "copies"),
            self.rate,
            tidy(self.cores(), 2),
            tidy(self.memory(), 1),
            tidy(self.step(), 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gbps" => is(want, f64::from(self.gbps)),
            "copies" => is(want, f64::from(self.copies)),
            "rate" => is(want, f64::from(self.rate)),
            "cores" => want
                .parse::<f64>()
                .is_ok_and(|c| (self.cores() - c).abs() < 1e-9),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(tidy(line_ns(1538.0, 100.0), 2), "123.04");
        assert_eq!(whole(1e9 / line_ns(1538.0, 100.0)), whole(8_127_438.0));
        assert_eq!(tidy(line_ns(1538.0, 200.0), 1), "61.5");
        assert_eq!(tidy(line_ns(9038.0, 200.0), 2), "361.52");
        assert_eq!(gro_segments(1500.0), 45.0);
        assert_eq!(gro_segments(9000.0), 7.0);
        // 45 segments and their headers stay under 65 536 bytes; 46 do not.
        let seg = mss(1500.0);
        assert!(HEADERS + 45.0 * seg < GRO_MAX && HEADERS + 46.0 * seg >= GRO_MAX);
        assert!((step_bytes() - 4.875e9).abs() < 1.0);
        let frames = (step_bytes() / 1448.0).ceil();
        assert_eq!(frames, 3_366_713.0);
        assert_eq!((frames / 45.0).ceil(), 74_816.0);
        // Coalescing at 10 Gb/s with rx-usecs 50.
        let spacing = line_ns(1538.0, 10.0);
        assert_eq!(tidy(spacing, 1), "1230.4");
        assert_eq!(steady_batch(spacing, 50_000.0, 128), 41);
        let irqs = 1e9 / spacing / 41.0;
        assert_eq!(whole(irqs), whole(19_823.0));
        assert_eq!(whole(41.0 * spacing), whole(50_446.0));
        assert_eq!(whole(1e9 / spacing), whole(812_744.0));
        // The copy.
        assert!((200.0 / 8.0 / COPY_GBS - 2.5).abs() < 1e-12);
        assert!((step_bytes() / 10e9 - 0.4875).abs() < 1e-9);
        assert_eq!(tidy(step_bytes() * 8.0 / 200e9, 3), "0.195");
        // The softnet_stat columns quoted.
        assert_eq!(u32::from_str_radix("004e97ba", 16), Ok(5_150_650));
        assert_eq!(u32::from_str_radix("00000094", 16), Ok(148));
        assert_eq!(u32::from_str_radix("00184475", 16), Ok(1_590_389));
        // The loopback run.
        assert_eq!(8_388_608 / 64, 131_072);
        assert_eq!(131_072 / 128, 1024);
        assert_eq!(tidy(8_388_608.0 / 14_836.0, 0), "565");
        assert_eq!(65_535 - 52, 65_483);
    }

    #[test]
    fn the_receive_path_prices_each_stage() {
        let base = work(65_536.0, 1500.0, true, Reader::Sleep);
        assert_eq!(base.frames, 46.0);
        assert_eq!(base.packets, 2.0);
        assert!((base.cpu - 11_592.35).abs() < 1e-6);
        assert!((base.link - 5_574.08).abs() < 1e-6);
        assert!(!base.fills());
        assert_eq!(tidy(base.core_gbps(65_536.0), 1), "45.2");
        assert_eq!(tidy(base.link_gbps(65_536.0), 1), "94.1");
        assert_eq!(ns_label(base.cpu), "11.6 \u{00b5}s");
        let bare = work(65_536.0, 1500.0, false, Reader::Sleep);
        assert_eq!(bare.packets, 46.0);
        assert_eq!(tidy(bare.core_gbps(65_536.0), 1), "18.5");
        let zc = work(65_536.0, 1500.0, true, Reader::ZeroCopy);
        assert!((zc.cpu - 4_788.75).abs() < 1e-6);
        assert!(zc.fills());
        let zc9 = work(65_536.0, 9000.0, true, Reader::ZeroCopy);
        assert_eq!((zc9.frames, zc9.packets), (8.0, 2.0));
        assert!((zc9.cpu - 1_535.0).abs() < 1e-6);
        let copy9 = work(65_536.0, 9000.0, true, Reader::Sleep);
        assert!(!copy9.fills());
        assert_eq!(tidy(copy9.core_gbps(65_536.0), 1), "62.9");
        // The copy alone is longer than the link's time for the message.
        assert!(65_536.0 / COPY_GBS > base.link);
        // Busy polling buys latency, not throughput.
        let busy = work(65_536.0, 1500.0, true, Reader::Busy);
        assert_eq!(busy.cpu, base.cpu);
        let small = work(64.0, 1500.0, true, Reader::Sleep);
        let small_busy = work(64.0, 1500.0, true, Reader::Busy);
        assert!((small.latency - 11_776.4).abs() < 1e-6);
        assert!((small_busy.latency - 788.72).abs() < 1e-6);
        assert_eq!(ns_label(small_busy.latency), "789 ns");
        assert_eq!(ns_label(small.latency), "11.8 \u{00b5}s");
        assert!((small.cpu - 776.4 - 15.625).abs() < 1e-6);
    }

    #[test]
    fn zero_copy_fills_the_link() {
        let mut f = Journey::new(&fig("kern-path"));
        assert!(!f.reached("size=65536&fills=1"));
        assert!(f.draw().contains("cannot keep up"));
        f.act(&choose("reader", 1));
        assert!(
            !f.reached("fills=1"),
            "busy polling does not add throughput"
        );
        f.act(&choose("mtu", 1));
        assert!(!f.reached("fills=1"), "jumbo frames do not remove the copy");
        f.act(&choose("reader", 2));
        assert!(f.reached("size=65536&fills=1&reader=zc&mtu=9000"));
        // Even without GRO, jumbo frames and zero-copy keep up.
        f.act(&press("gro"));
        assert!(f.reached("size=65536&fills=1&gro=0&mtu=9000"));
        let w = f.now();
        assert_eq!((w.frames, w.packets), (8.0, 8.0));
        assert!((w.cpu - 3_775.0).abs() < 1e-6 && (w.link - 5_300.48).abs() < 1e-6);
        assert_eq!(
            (ns_label(w.cpu), ns_label(w.link)),
            ("3.8 \u{00b5}s".to_owned(), "5.3 \u{00b5}s".to_owned())
        );
        f.act(&press("gro"));
        f.act(&choose("mtu", 0));
        assert!(f.reached("size=65536&fills=1"));
        let draw = f.draw();
        assert!(draw.contains("io_uring completion") && draw.contains("none"));
        assert!(draw.contains("it keeps up with the link"));
        f.act(&press("gro"));
        assert!(!f.reached("fills=1"));
        assert!(f.draw().contains("GRO off"));
        assert!(f.readout().contains("GRO is off"));
    }

    #[test]
    fn busy_polling_brings_a_small_message_under_a_microsecond() {
        let mut f = Journey::new(&fig("kern-path").set("size", 64));
        assert_eq!(f.bytes(), 64.0);
        assert!(!f.reached("size=64&under_us=1"));
        f.act(&choose("reader", 2));
        assert!(!f.reached("under_us=1"));
        f.act(&choose("reader", 1));
        assert!(f.reached("size=64&under_us=1&reader=busy"));
        f.act(&press("gro"));
        assert!(f.reached("size=64&under_us=1"));
        f.act(&set("size", 7.0));
        assert_eq!(f.bytes(), 1_048_576.0);
        assert!(f.readout().contains("1 MiB"));
        assert!(f.readout().contains("725 frames"));
    }

    #[test]
    fn coalescing_follows_the_rule_of_ethtool_h() {
        // No coalescing: an interrupt a frame.
        let f = Coalesce::new(&fig("kern-irq").set("msg", 1).set("rate", 5000));
        let goal = "msg=1&rate=5000&irqs_below=10000&wait_at_most=50";
        assert!(!f.reached(goal));
        let r = f.run();
        assert!((r.per_sec - 230_000.0).abs() < 1e-6);
        assert_eq!(r.max_wait, 0.0);
        // The frame count alone, at the message's size.
        let mut f = f;
        f.act(&set("frames", 46.0));
        assert!(f.reached(goal));
        let r = f.run();
        assert!((r.per_sec - 5000.0).abs() < 1e-6);
        assert!((r.max_wait - 45.0 * r.spacing).abs() < 1e-6);
        // A count the message never reaches waits for the next message.
        f.act(&set("frames", 64.0));
        assert!(!f.reached(goal));
        assert!(f.run().max_wait > 190_000.0);
        // A timer within the gap: one interrupt a message.
        f.act(&set("usecs", 50.0));
        assert!(f.reached(goal));
        f.act(&set("usecs", 51.0));
        assert!(!f.reached(goal));
        f.act(&set("usecs", 6.0));
        assert!(f.reached(goal));
        f.act(&set("usecs", 5.0));
        f.act(&set("frames", 128.0));
        assert!(!f.reached(goal), "a 5 µs timer splits the message in two");
        assert!((f.run().per_sec - 10_000.0).abs() < 1e-6);
        // rx-frames 46: the count fires before any timer of 6 µs or more.
        f.act(&set("frames", 46.0));
        for usecs in [0.0, 6.0, 50.0, 200.0] {
            f.act(&set("usecs", usecs));
            assert!(f.reached(goal), "rx-frames 46, rx-usecs {usecs}");
        }
        // A timer of 2 µs cuts each message into three batches.
        f.act(&set("usecs", 2.0));
        assert!(!f.reached(goal));
        assert_eq!(whole(f.run().per_sec), whole(14_996.0));
        for usecs in 1..=5 {
            f.act(&set("usecs", f64::from(usecs)));
            assert!(!f.reached(goal), "rx-usecs {usecs}");
        }
        // Over 50 µs with a count above 46, the first frame waits too long.
        f.act(&set("frames", 47.0));
        f.act(&set("usecs", 51.0));
        assert!(!f.reached(goal));
        assert!(f.draw().contains("interrupts a second"));
        assert!(f.readout().contains("rx-usecs 5"));
    }

    #[test]
    fn a_steady_stream_matches_the_formula() {
        // 64-byte messages 2 µs apart (500 000 a second), rx-usecs 41:
        // the frames at 0, 2, ..., 40 µs, 21 of them.
        let mut f = Coalesce::new(&fig("kern-irq").set("rate", 500_000));
        f.act(&set("usecs", 41.0));
        f.act(&set("frames", 128.0));
        let r = f.run();
        assert_eq!(steady_batch(2000.0, 41_000.0, 128), 21);
        assert!((r.batch - 21.0).abs() < 1e-9);
        assert!((r.per_sec - 500_000.0 / 21.0).abs() < 1e-6);
        assert!((r.max_wait - 41_000.0).abs() < 1e-6);
        // The count stops it first.
        f.act(&set("frames", 8.0));
        assert!((f.run().batch - 8.0).abs() < 1e-9);
        assert_eq!(steady_batch(2000.0, 41_000.0, 8), 8);
        // A link-full stream of 64 KiB messages: back to back.
        let mut f = Coalesce::new(&fig("kern-irq").set("msg", 1).set("rate", 1_000_000));
        let r = f.run();
        assert!((r.period - 5_574.08).abs() < 1e-6);
        f.act(&choose("msg", 0));
        assert!(f.draw().contains("64-byte messages"));
    }

    #[test]
    fn the_hash_is_toeplitz_and_matches_a_python_reference() {
        // Computed by a Python script with the same key and tuples.
        let key = rss_key();
        assert_eq!(key[0], 0x73);
        assert_eq!(key[39], 0x55);
        let (host, port) = flow_tuple(0);
        assert_eq!((host, port), (2, 34_005));
        let [p0, p1] = port.to_be_bytes();
        let input = [10, 0, 0, host, 10, 0, 0, 1, p0, p1, 0x14, 0x51];
        assert_eq!(toeplitz(&key, &input), 0x0594_d167);
        let four: Vec<usize> = (0..12).map(|i| queue_of(i, 4)).collect();
        assert_eq!(four, [3, 1, 2, 1, 3, 0, 3, 2, 3, 2, 3, 0]);
        let eight: Vec<usize> = (0..12).map(|i| queue_of(i, 8)).collect();
        assert_eq!(eight, [7, 1, 6, 1, 3, 4, 3, 2, 3, 6, 3, 4]);
        // Toeplitz is linear: the hash of an XOR is the XOR of the hashes.
        let a = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
        let b = [200u8, 7, 0, 99, 1, 1, 1, 1, 0, 0, 255, 3];
        let x: Vec<u8> = a.iter().zip(&b).map(|(p, q)| p ^ q).collect();
        assert_eq!(toeplitz(&key, &x), toeplitz(&key, &a) ^ toeplitz(&key, &b));
    }

    #[test]
    fn one_elephant_saturates_one_core_however_many_queues() {
        let mut f = Spread::new(&fig("kern-rss"));
        let goal = "queues=4&saturated=1&idle=3";
        assert!(!f.reached(goal));
        assert_eq!(f.loads(), vec![5.0, 10.0, 5.0, 10.0]);
        assert_eq!(f.idle(), 0);
        f.act(&Action::Hit("flow:0".into()));
        assert!(f.flows[0]);
        assert_eq!(f.saturated(), 1);
        assert!(!f.reached(goal));
        for _ in 0..5 {
            f.act(&press("remove"));
        }
        assert!(f.reached(goal));
        assert_eq!(f.delivered(), 40.0);
        assert!(f.draw().contains("elephant 60 Gb/s"));
        assert!(f.readout().contains("1 core saturated and 3 idle"));
        f.act(&choose("queues", 3));
        assert!(f.reached("queues=8&saturated=1&idle=7"));
        // Back to a mouse, then flows added: the cores fill.
        f.act(&Action::Hit("flow:0".into()));
        for _ in 0..20 {
            f.act(&press("add"));
        }
        assert_eq!(f.flows.len(), MOST_FLOWS);
        assert!(f.controls().iter().any(|c| matches!(
            c,
            Control::Button {
                id: "add",
                enabled: false,
                ..
            }
        )));
        for _ in 0..20 {
            f.act(&press("remove"));
        }
        assert!(f.draw().contains("no flows"));
    }

    #[test]
    fn copying_at_line_rate_takes_cores() {
        let mut f = Copies::new(&fig("kern-copy"));
        let goal = "copies=1&rate=10&cores=2";
        assert!(!f.reached(goal));
        assert!((f.cores() - 1.25).abs() < 1e-12);
        f.act(&set("gbps", 160.0));
        assert!(f.reached(goal));
        assert!((f.memory() - 60.0).abs() < 1e-9);
        f.act(&set("gbps", 200.0));
        assert!((f.cores() - 2.5).abs() < 1e-12);
        assert!((f.memory() - 75.0).abs() < 1e-9);
        assert!((f.step() - 0.4875).abs() < 1e-9);
        assert!(f.readout().contains("2.5 cores"));
        f.act(&set("copies", 0.0));
        assert_eq!(f.cores(), 0.0);
        assert!(f.draw().contains("program"));
        f.act(&set("copies", 4.0));
        f.act(&set("rate", 2.0));
        f.act(&set("gbps", 400.0));
        assert!((f.cores() - 100.0).abs() < 1e-9);
        assert!(f.draw().contains("more than 16 cores"));
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = kernel();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let mut texts = 0;
        for step in &lesson.steps {
            if matches!(step, learn_types::Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row");
            } else {
                texts = 0;
            }
        }
    }
}
