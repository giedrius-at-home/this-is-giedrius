//! Lesson 5: InfiniBand and RoCE.
//!
//! Its figures: an RDMA WRITE over RoCEv2 cut into packets at a path MTU,
//! each packet's headers with their sizes; two senders, a switch and a slow
//! receiver, with priority flow control on or off; the PFC headroom a port
//! needs for a cable, a speed and an MTU, by the formula of Linux's mlx5
//! driver; and three flows into one port under DCQCN, against PFC alone.
//!
//! Sources, read on 9 December 2026. Linux at tag v7.0: the software RoCE
//! driver `drivers/infiniband/sw/rxe/` (`rxe_hdr.h`, `rxe_opcode.c`,
//! `rxe_param.h`, `rxe_icrc.c`, `rxe_qp.c`, `rxe.h`, `Kconfig`), `siw`'s
//! `Kconfig`, `include/rdma/ib_verbs.h`, `include/uapi/linux/if_ether.h`,
//! `include/uapi/linux/dcbnl.h`, `drivers/infiniband/core/verbs.c` and
//! `sysfs.c`, `drivers/net/ethernet/mellanox/mlx5/core/en/port_buffer.c`
//! and `.h`, `drivers/infiniband/hw/mlx5/cong.c`. rdma-core 61.0's
//! `libibverbs/examples/devinfo.c`. OpenSM 3.3.24's `opensm(8)`,
//! `osm_subnet.c` and `osm_base.h`. Crupnicoff (Mellanox), "InfiniBand
//! Credit-Based Link-Layer Flow-Control", IEEE 802.1 DCB tutorial, March
//! 2014. IEEE Std
//! 802.1Qbb-2011 (clause 36.1.3 and Annex O). The DCQCN paper (Zhu and
//! others, SIGCOMM 2015) and Guo and others (SIGCOMM 2016). IANA's service
//! name and port registry. The IBTA's roadmap page. NVIDIA's ConnectX-7
//! user manual. HPE's Slingshot product page and LUMI's network page. The
//! Ultra Ethernet Consortium's specification page and the 1.1 release
//! notes. Blumrich, Jiang and Dennison, "Exploiting Idle Resources in a
//! High-Radix Switch for Supplemental Storage" (NVIDIA, SC18). The
//! InfiniBand specification itself is given to IBTA members and was not
//! read. Nothing that touches RDMA was run on this server, which has no
//! RDMA device; the `ibv_devinfo` fields quoted were printed by soft RoCE
//! on two laptops of the course's lab (rdma-core 61.0, Linux 7.0).
//! Every rate, threshold and size of a figure not named here is the
//! model's choice.

use std::collections::VecDeque;
use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![fabrics()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "fab-bytes" => Box::new(Packets::new(spec)),
        "fab-pfc" => Box::new(Pause::new(spec)),
        "fab-headroom" => Box::new(Headroom::new(spec)),
        "fab-dcqcn" => Box::new(Dcqcn::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// The ring all-reduce of the course's running example: 2.6 GB of
/// gradients over 16 nodes, 2(N − 1)/N of it sent by each node.
fn step_bytes() -> f64 {
    2.0 * 15.0 / 16.0 * 2.6e9
}

/// Seconds the step's bytes take on a link of `gbps`.
fn step_wire_s(gbps: f64) -> f64 {
    step_bytes() * 8.0 / (gbps * 1e9)
}

/// Bytes in flight on a link of `gbps` over a round trip of `rtt_us`.
fn in_flight(gbps: f64, rtt_us: f64) -> f64 {
    gbps * 1e9 / 8.0 * rtt_us * 1e-6
}

/// The rate of one lane, Gb/s, as `ib_speed_attrs` in Linux 7.0 holds it
/// (in tenths there).
fn lane_gbps(name: &str) -> f64 {
    match name {
        "EDR" => 25.0,
        "HDR" => 50.0,
        "NDR" => 100.0,
        "XDR" => 200.0,
        _ => 0.0,
    }
}

/// Nanoseconds of one pause quantum, 512 bit times, at `gbps`.
fn quantum_ns(gbps: f64) -> f64 {
    512.0 / gbps
}

/// Microseconds of the longest pause, 65 535 quanta, at `gbps`.
fn longest_pause_us(gbps: f64) -> f64 {
    65_535.0 * quantum_ns(gbps) / 1000.0
}

/// The path MTU soft RoCE takes for an Ethernet MTU: the MTU less
/// `RXE_MAX_HDR_LENGTH` (80), rounded down to InfiniBand's sizes. The
/// text states it; the tests check it.
#[cfg(test)]
fn rxe_path_mtu(eth_mtu: u32) -> u32 {
    let room = eth_mtu.saturating_sub(80);
    [4096, 2048, 1024, 512, 256]
        .into_iter()
        .find(|&m| room >= m)
        .unwrap_or(0)
}

/// DCQCN's cut: the rate after a CNP at `alpha`.
fn cut(rate: f64, alpha: f64) -> f64 {
    rate * (1.0 - alpha / 2.0)
}

/// DCQCN's α after a CNP.
fn alpha_up(alpha: f64) -> f64 {
    (1.0 - G) * alpha + G
}

#[allow(clippy::too_many_lines)]
fn fabrics() -> Lesson {
    let window = in_flight(200.0, 10.0);
    let headroom_7m = xoff(7, 200, 9000);
    let headroom_only_reach = (0..=MAX_LEN)
        .rev()
        .find(|&len| xoff(len, 400, 9000) <= BUFFER)
        .unwrap_or(0);
    let drop30 = pfc_run(30, false);
    let on40 = pfc_run(40, true);
    let off40 = pfc_run(40, false);
    let pfc_offered = P_TICKS as u32 * F3_PCT / 100;
    let quiet = highest_quiet_k().unwrap_or(0);
    let quiet_run = dcqcn_run(true, quiet);
    let shallow = dcqcn_run(true, K_STEP);
    let louder = dcqcn_run(true, quiet + K_STEP);
    let pfc_only = dcqcn_run(false, quiet);
    let smallest = smallest_under(4096).unwrap_or(0);
    let mut recovered = cut(40.0, 0.25);
    for _ in 0..5 {
        recovered = f64::midpoint(40.0, recovered);
    }
    let alpha_1ms = (1.0 - G).powi(18);
    Lesson::new("networks", "fabrics", "InfiniBand and RoCE", 30)
        .summary("Say how InfiniBand keeps a fabric from dropping and how RoCE makes Ethernet do the same, compute a port's rate from its lanes and the bytes of a RoCEv2 packet, predict what a PAUSE does to a flow that is not congested, size the headroom a lossless port needs, and follow a DCQCN rate cut.")
        .text(&format!(
            r#"
*RDMA: bypassing the kernel* ended on a condition. An RC queue pair keeps its reliability in the NIC, and it is simple: the responder takes only the next packet in sequence, and a gap makes the sender go back N and send everything after the lost packet again. Say the round trip is 10 µs: at 200 Gb/s, {} bytes are in flight, about {} packets of 4 KiB, all sent again for one drop. A loss that no later packet reveals waits for the ACK timeout, 4.3 s at NCCL's default.

An office network drops by design: a switch with a full queue throws the next packet away, and TCP recovers. A training cluster needs a network that does not, and there are two ways to build one:

- **InfiniBand**: a whole network made for RDMA, with its own link layer, switches and management, in which a sender waits for buffer space instead of a switch dropping the packet.
- **RoCE**, RDMA over Converged Ethernet: the same transport carried by Ethernet, with Ethernet made lossless by pausing senders, and kept fast by slowing them down before it has to.

This lesson takes both apart: InfiniBand's addresses and lanes, the bytes of a RoCEv2 packet, PAUSE frames and what they break, the buffer a lossless port must keep free, and DCQCN, the congestion control that keeps PAUSE rare.
"#,
            grouped(window.round() as u128),
            tidy(window / 4096.0, 0),
        ))
        .text(
            r#"
**InfiniBand** has its own cables, link layer, switches and addresses, with the transport of the last lesson on top.

- **Addresses.** Every port has a 16-bit **local identifier**, LID, in its subnet. `include/rdma/ib_verbs.h` (Linux 7.0) starts the multicast LIDs at `0xC000` and keeps `0xFFFF` as the "permissive" one. Nobody writes LIDs into a configuration file.
- **The subnet manager** gives them out. OpenSM is the open-source one; its manual (upstream OpenSM 3.3.24, quoted here; Ubuntu 26.04 packages 3.3.23) says it "provides an implementation of an InfiniBand Subnet Manager and Administration. Such a software entity is required to run for in order to initialize the InfiniBand hardware (at least one per each InfiniBand subnet)." It sweeps the fabric, assigns the LIDs and computes each switch's **linear forwarding table**, LFT, from destination LID to output port. Its default engine, Min Hop, "is divided into two stages: computation of min-hop tables on every switch and LFT output port assignment"; others (`updn`, `ftree`, `lash`, `dfsssp`) route fat trees, meshes and tori without deadlock. With `--lmc`, "The number of LIDs assigned to each port is 2^LMC", so one port can be reached by several paths. On a node, `ibv_devinfo` prints the result: `sm_lid`, `port_lid`, `port_lmc` and `link_layer` (rdma-core 61.0, `devinfo.c`; not run here, there is no device).
- **Credits.** On every link the receiving port tells the sender how much buffer it has free, and the sender sends only against that: **credit-based flow control**, the credits of *Backpressure* in *Streaming and logs*, applied to every cable. So a switch never receives a packet it has no room for. A full buffer stops the sender behind it, and that one its own sender: pressure travels upstream hop by hop, and nothing is dropped for want of room. Not never, though: a packet stuck at the head of a queue longer than a lifetime the subnet manager sets (about 1 s by OpenSM's default) is discarded, so a lane blocked for long does lose packets and RC's timeout comes back. OpenSM's configuration file describes `head_of_queue_lifetime` as "The code of maximal time a packet can wait at the head of transmission queue. The actual time is 4.096usec * 2^<head_of_queue_lifetime>"; its default, `0x12` in `osm_base.h` (3.3.24), is 4.096 µs × 2^18 = 1.07 s, and `0x10`, 0.27 s, on switch ports that face a node. After `vl_stall_count` such drops in a row (7 by default) the port enters "the VLStalled state". (The specification is given to IBTA members and was not read here. Mellanox's tutorial for the IEEE 802.1 group, Crupnicoff, March 2014, citing "InfiniBand Specification Vol.1 Section 7.9", has the receiver track blocks "(per VL)", counts credits in "Flow Control Blocks" of "64B", and says "Credit Based Flow Control is per VL" and "InfiniBand Mandates Separate Receive Buffering Resources per VL". Blumrich, Jiang and Dennison of NVIDIA, at SC18, simulate not an InfiniBand switch but a generic tiled high-radix switch with link-level retransmission, and write that "the amount of buffering required by each port to implement link-level retransmission and credit-based flow control is directly proportional to the length of the connected link".)
- **Virtual lanes.** A link carries several **virtual lanes**, VLs, each with its own buffers and credits (Crupnicoff's slides above), so a lane that has run out waits while the others go on. A packet carries a **service level**, SL, 0 to 15, and the subnet manager writes each port's table from SL to VL (OpenSM's `qos_sl2vl`, "SL2VL Mapping table (IBA 7.6.6)", "a list of VLs corresponding to SLs 0-15"). VL15 carries the subnet manager's own packets ("VL15 SMP MADs" in OpenSM's manual). Engines like LASH and DFSSSP spread routes over lanes to break the cycles its manual calls "credit-loop-deadlocks".
"#,
        )
        .choice(
            "credits",
            "On an InfiniBand link, the receiving switch has no buffer left on VL 0. The sending port holds one packet for VL 0 and one for VL 1. What happens?",
            &[
                "The VL 0 packet waits in the sender until credits for VL 0 come back; the VL 1 packet goes, on its own credits",
                "The switch drops the VL 0 packet, and the RC sender sends it again after its ACK timeout",
                "The switch sends a PAUSE that stops the whole link, both lanes, until its buffer drains",
                "The VL 0 packet is moved to VL 15, which is kept free for emergencies",
            ],
            0,
            "Credits are counted per lane (\"Credit Based Flow Control is per VL\", in Crupnicoff's tutorial). The sender knows the switch has no room on VL 0, so it does not send that packet: it waits, in the sender's own buffer, until the switch frees space and returns credits. VL 1 has its own buffer and credits at the switch, so its packet goes at once. Nothing is dropped while credits return, so RC's go-back-N and timeout do not come into it; only a packet left at the head of its queue past the subnet manager's lifetime, about 1 s by OpenSM's default, is discarded.
\nThe PAUSE is Ethernet's answer, the subject of the next sections, and even PFC stops one priority, not a whole link. VL 15 is the subnet manager's, not a spare lane for data. The cost of credits is the one in the first option: a full lane stops its sender, and that sender's own buffer then fills, which is how congestion spreads upstream in a lossless network of any kind.",
        )
        .text(
            r#"
**Speeds.** An InfiniBand port is a number of **lanes**, each a serial link, at a rate set by its generation. The IBTA's roadmap, which its site shows only as an image, names generations by the speed of a four-lane port, per direction: EDR 100G, HDR 200G, NDR 400G, XDR 800G, with GDR 1600G and LDR 3200G planned. The kernel keeps the rate of one lane (`ib_speed_attrs` in `drivers/infiniband/core/verbs.c`, Linux 7.0, in tenths of Gb/s): EDR 25, HDR 50, NDR 100, XDR 200 Gb/s, and multiplies by the width, 1X, 2X, 4X, 8X or 12X. So a port's rate is lanes × lane rate, and on a four-lane HDR port the file `/sys/class/infiniband/<device>/ports/1/rate` reads, by `rate_show`'s format `"%d%s Gb/sec (%dX%s)"`:

```
200 Gb/sec (4X HDR)
```

Two-lane ports are common too. NVIDIA's ConnectX-7 user manual lists an "NDR200 (2 lanes x 100Gb/s per lane) port" and "HDR100 (2 lane x 50Gb/s per lane)". The running example's 200 Gb/s link is a 4X HDR port or an NDR200 one: the same speed, from half the lanes at twice the lane rate.
"#,
        )
        .about(
            "ndr",
            "The running example puts 4.875 GB of each node's gradients on the wire every step. How many seconds does that take, per direction, over one 4X NDR port, counting no headers?",
            step_wire_s(4.0 * lane_gbps("NDR")),
            0.0005,
            "s",
            &format!(
                "{} s. A 4X NDR port is 4 lanes × 100 Gb/s = 400 Gb/s, and 4.875 GB × 8 = 39 Gb, so 39 / 400 = {} s.
\nOn the 200 Gb/s link of the running example, 4X HDR or NDR200, it is {} s, and on an HDR100 port, 2 × 50 = 100 Gb/s, it is {} s. The tempting 0.012 s takes the 4.875 as gigabits: the step is in bytes, eight bits each.",
                tidy(step_wire_s(4.0 * lane_gbps("NDR")), 4),
                tidy(step_wire_s(4.0 * lane_gbps("NDR")), 4),
                tidy(step_wire_s(4.0 * lane_gbps("HDR")), 3),
                tidy(step_wire_s(2.0 * lane_gbps("HDR")), 2),
            ),
        )
        .hint("Lanes × lane rate gives Gb/s; the step is 4.875 GB, so multiply by 8 first.")
        .text(
            r#"
**RoCE** keeps InfiniBand's transport, the base transport header and all of the last lesson, and puts Ethernet under it. The kernel's software RoCE driver says it in its `Kconfig`: "This driver implements the InfiniBand RDMA transport over the Linux network stack."

- **RoCEv1** put the InfiniBand headers straight into an Ethernet frame with an EtherType of its own, `0x8915` (`ETH_P_IBOE`, "Infiniband over Ethernet", in `include/uapi/linux/if_ether.h`). There is no IP header, so no router forwards it: it lives on one Ethernet segment.
- **RoCEv2** carries them inside UDP over IP, to port **4791**. IANA's registry has `roce`, 4791/udp, "IP Routable RocE", assigned to the InfiniBand Trade Association in 2014 (the DCQCN paper cites the specification's "annex A17: RoCEv2 (IP routable RoCE)"; not read here). Being IP, it crosses routers and the leaf-and-spine fabrics of the next lesson. Its UDP *source* port is free to vary, and a sender varies it per queue pair so that the fabric's hashing spreads QPs over paths: rxe uses `RXE_ROCE_V2_SPORT` (`0xc000`) plus a 14-bit hash of the QP number (`rxe_qp.c`).

The headers of a RoCEv2 RDMA WRITE, sizes from `rxe_hdr.h` and `rxe_opcode.c` (Linux 7.0), with lesson 1's below them:

```
Ethernet 14 | IPv4 20 | UDP 8 | BTH 12 | RETH 16 | payload | ICRC 4 | FCS 4
```

The **BTH** (`struct rxe_bth`: opcode, flags, partition key, destination QP, PSN) is on every packet. The **RETH** (`struct rxe_reth`: virtual address, rkey, length) is only on the first packet of a WRITE, `RDMA_WRITE_FIRST` or `RDMA_WRITE_ONLY`; the middle and last packets carry the BTH alone. The **ICRC**, 4 bytes (`RXE_ICRC_SIZE`), is a CRC of headers and payload with the fields a router may change masked out: `rxe_icrc.c` sets the IPv4 TTL, checksum and TOS byte to all ones before it computes it. A message longer than the **path MTU**, one of InfiniBand's sizes from 256 to 4096 bytes, is cut into packets of that size. For its port, soft RoCE takes the largest that fits in the Ethernet MTU less 80 bytes of headers (`eth_mtu_int_to_enum`, `RXE_MAX_HDR_LENGTH`), and `ibv_devinfo` shows it as `active_mtu`: 1024 on a laptop's MTU of 1 500, 4096 with jumbo frames of 9 000. Two laptops in this course's lab, rdma-core 61.0 on Linux 7.0 with an MTU of 1 500, printed `active_mtu: 1024 (3)`, `transport: InfiniBand (0)` and `link_layer: Ethernet`, and listed their GIDs as "RoCE v2". A queue pair's own path MTU is set by the application or by `rdma_cm` when it connects; rxe starts a new QP at 256 (`rxe_qp.c`).
"#,
        )
        .figure(
            fig("fab-bytes"),
            "An RDMA WRITE over RoCEv2 and IPv4, with no VLAN tag, cut into packets at the path MTU you pick. Each packet carries Ethernet 14, IPv4 20, UDP 8, BTH 12, ICRC 4 and FCS 4 bytes, the first also a RETH of 16, and takes 20 bytes more of line time for the preamble and the gap (*Frames, packets, segments*). The share is of all line time: headers, preamble and gaps over everything the wire carries. The ACKs, which go the other way, are left out. Slide the size, or press the buttons for 1 KiB steps.",
        )
        .goal(
            "wmtu",
            "Find the smallest message, in whole KiB, whose headers, preambles and gaps take under 2% of its line time.",
            fig("fab-bytes"),
            "mtu=4096&smallest=1",
            &format!(
                "{} KiB, at a path MTU of 4096. A middle packet costs 82 bytes of line time for 4 096 of data: 82 / 4 178 = {}%, under 2% but only just, and the first packet's RETH adds 16. At 44 KiB, 11 packets cost 11 × 82 + 16 = 918 bytes against 45 056: {}%. At 43 KiB it still takes 11 packets, for less data: {}%. At 45 KiB a twelfth packet carries 1 KiB and costs 82 bytes more: {}%. The share saws at every packet boundary: from {} to {} KiB only messages that fill their last packet get under 2%, beyond that a nearly full last packet will do, and from {} KiB every size does.
\nAt 2048 no size gets there: a middle packet alone is 82 / 2 130 = {}%, and at 1024 it is {}%. So the path MTU is the lever, and a path MTU of 4096 needs an Ethernet MTU of at least 4 096 + 80 bytes in soft RoCE: jumbo frames, as clusters run. Soft RoCE on a laptop's MTU of 1 500 gets 1024.",
                smallest,
                tidy(100.0 * 82.0 / 4178.0, 2),
                tidy(100.0 * share(smallest * 1024, 4096), 3),
                tidy(100.0 * share((smallest - 1) * 1024, 4096), 2),
                tidy(100.0 * share((smallest + 1) * 1024, 4096), 2),
                smallest,
                first_partial_under(4096).unwrap_or(1) - 1,
                always_under_from(4096).unwrap_or(0),
                tidy(100.0 * 82.0 / 2130.0, 2),
                tidy(100.0 * 82.0 / 1106.0, 2),
            ),
        )
        .hint("Try the three MTUs first: at which one can even a middle packet get under 2%?")
        .number(
            "hdrs",
            "How many bytes of headers does the first packet of a RoCEv2 RDMA WRITE carry, over IPv4 with no VLAN tag, from the first byte of the Ethernet header to the last byte of the FCS, payload not counted?",
            f64::from(FRAME_HDR + RETH),
            "bytes",
            "78: Ethernet 14 + IPv4 20 + UDP 8 + BTH 12 + RETH 16 + ICRC 4 + FCS 4. The middle and last packets have no RETH: 62. On the wire add the preamble and start delimiter, 8, and the gap, 12: 98 and 82 bytes of line time.
\nThe ICRC is easy to forget: it is InfiniBand's own CRC, inside the frame, beside Ethernet's FCS, because the FCS is made again at every hop and the ICRC is checked end to end. And 62 is the tempting answer for a first packet, missing the RETH that tells the target where the bytes go.
\nWith PFC by the VLAN tag's priority, the next section, every frame carries a 4-byte VLAN tag: 82 and 66 bytes, 102 and 86 of line time.",
        )
        .hint("Lesson 1's three headers, the BTH and RETH, and two CRCs of 4 bytes.")
        .text(
            r#"
**Why RoCE needs lossless Ethernet**, and how it gets it. An Ethernet switch with a full queue drops; RC recovers from a drop slowly, as above. So RoCE networks make Ethernet lossless for the RDMA traffic with **priority flow control**, PFC, IEEE 802.1Qbb (the 2011 amendment, read for this lesson). A frame has a priority, 0 to 7: the 3-bit field of its VLAN tag (*Frames, packets, segments*), 4 bytes more on every frame, or, in many RoCE networks, its DSCP, which Guo and others introduced at Microsoft "to scale RDMA from layer-2 VLAN to layer-3 IP".

When a switch's buffer for one priority on one input port passes a threshold, it sends a PFC frame to the port upstream. The frame has a `priority_enable_vector`, "a 2-octet field" with bit e[n] for priority n, and a `time_vector`, "a list of eight 2-octet fields, named time[0] to time[7]", each "measured in units of pause_quanta, equal to the time required to transmit 512 bits of a frame at the data rate of the MAC", from 0 to 65 535. The upstream port stops sending that priority, and only that one, for that long; in practice, the switch sends a new frame before the time runs out to keep it stopped (the standard sets no rule for that), and a time of 0 lets it go at once ("A time value of zero in the time_vector parameter has the same effect as the timer having counted down to zero"). The seven other priorities go on, which is how TCP and RDMA share one link: RDMA in a lossless priority, TCP in lossy ones.

A quantum is 512 bits of time, so its length depends on the speed: 2.56 ns at 200 Gb/s. And the sender must stop quickly: a queue "shall go into paused state in no more than 614.4 ns" after the frame arrives, "120 pause quanta (i.e., 61 440 bit times) at the speed of 100 Gb/s" (clause 36.1.3.3).
"#,
        )
        .figure(
            fig("fab-pfc").set("load", 20),
            "A switch between two senders and two receivers, all the model's choices. A sends flow F1 to R1; B sends F2 to R1 and F3 to R2, over its one link. R1 takes packets at half the line rate, a slow receiver; R2 at the full rate. F1 and F2 are each offered the load you set, F3 always half the line rate. Without PFC, R1's queue holds 16 packets and drops what arrives after. With PFC, the switch counts the packets it holds from each sender, sends that sender a PAUSE when the count reaches 12 and a resume at 8, and each takes 2 packet times to act. A run is 400 packet times; the plot is R1's queue.",
        )
        .goal(
            "drop",
            "With PFC off, raise the load until the switch drops packets.",
            fig("fab-pfc").set("load", 20),
            "pfc=0&dropped=1",
            &format!(
                "From 30%. F1 and F2 then bring 0.6 of a packet each packet time and R1 takes 0.5, so its queue grows by a packet every 10 packet times, fills its 16 and drops: {} in this run, all of them RDMA packets on a reliable connection. At 25% they bring exactly 0.5, and the queue never grows.
\nEach drop costs far more than one packet. The next packet of that QP arrives out of sequence, the responder sends a sequence-error NAK, and the sender goes back and sends again everything after the lost one, into the same full queue. TCP would have resent one segment and halved its window; RC resends a whole window and has no window to halve. F3, going to the idle R2, loses nothing.",
                counted(drop30.dropped.iter().sum::<u32>() as usize, "drop", "drops"),
            ),
        )
        .hint("R1 takes half the line rate. When do F1 and F2 together bring more than that?")
        .multi(
            "innocent",
            "Now turn PFC on at a load of 40%. Which of these hold?",
            &[
                "No packet is dropped",
                "F3 delivers less than the half line rate it is offered, though R2 sits idle much of the time",
                "Only F2 is paused; F3 goes on, since it is going to R2",
                "R1 takes packets faster, now that the senders wait",
                "B is paused for a large share of the run",
            ],
            &[0, 1, 4],
            &format!(
                "With PFC on, the switch pauses a sender before its buffer overflows, so nothing is dropped ({} without PFC at this load). But a PAUSE stops a whole priority on a link. B's packets for R1 fill the switch, the switch pauses B, and F3, which shares B's link and priority, stops with F2: it delivers {} of the {} packets it was offered, while R2 waits. B is paused for {}% of the run. That is **head-of-line blocking**: an innocent flow stopped for another's congestion.
\nPFC cannot pause F2 alone: it knows priorities, not flows, and a priority carries many. R1 is no faster; it still takes half the line rate, and the paused senders only move the queue back into themselves.",
                counted(off40.dropped.iter().sum::<u32>() as usize, "drop", "drops"),
                on40.got[2],
                pfc_offered,
                tidy(100.0 * f64::from(on40.paused[1]) / P_TICKS as f64, 0),
            ),
        )
        .with(fig("fab-pfc").set("load", 40).set("pfc", 1))
        .about(
            "quanta",
            "A switch sends a PFC frame with time[3] = 65 535 on a 200 Gb/s link, and nothing follows it. For how many microseconds may the upstream port not send priority 3?",
            longest_pause_us(200.0),
            0.1,
            "µs",
            &format!(
                "{} µs. A quantum is the time of 512 bits: 512 / 200 Gb/s = {} ns, and 65 535 × {} ns = {} µs.
\nAt 100 Gb/s the same frame is {} µs; at 10 Gb/s, {} ms. In practice a switch keeps a port paused by sending new frames before the time runs out, and releases it with a time of 0, so the time field is a ceiling, not the length of a pause. The tempting {} µs takes a quantum as one bit time, not 512.",
                tidy(longest_pause_us(200.0), 2),
                tidy(quantum_ns(200.0), 2),
                tidy(quantum_ns(200.0), 2),
                tidy(longest_pause_us(200.0), 2),
                tidy(longest_pause_us(100.0), 1),
                tidy(longest_pause_us(10.0) / 1000.0, 2),
                tidy(longest_pause_us(200.0) / 512.0, 2),
            ),
        )
        .hint("One quantum is 512 bit times; at 200 Gb/s a bit takes 1/200 ns.")
        .text(&format!(
            r#"
**Headroom.** A PAUSE does not act at once. When the switch decides to send it, a frame of its own may be leaving and must finish; the PAUSE crosses the cable; the sender takes its response time and finishes the frame it has begun; and what is already on the cable still arrives. Annex O of 802.1Qbb adds it up for one link, "DV = 2*(Max Frame) + (PFC Frame) + 2*(Cable Delay) + 2*ID + HDs2", with the interface delays ID and a higher-layer delay HD, and works one example at 10 Gb/s over 100 m of copper: "126 024 bit times, roughly equivalent to 15.5 KBytes". A port must keep that much buffer free above the point where it sends the PAUSE, for each lossless priority: its **headroom**.

A real driver states its own model. `mlx5`, Linux's driver for NVIDIA's ConnectX NICs, sizes the headroom of the NIC's receive buffer in `port_buffer.c` (Linux 7.0): "xoff = ((301+2.16 * len [m]) * speed [Gbps] + 2.72 MTU [B])", for a cable of 7 m unless told otherwise (`MLX5E_DEFAULT_CABLE_LEN`). Its `update_xoff_threshold` then refuses a lossless buffer when `size < (xoff + max_mtu + port_buff_cell_sz)`: the headroom, plus the largest MTU, at least 9 216 bytes (`max_mtu = max(netdev->max_mtu, 9216)`), plus one cell of the NIC's buffer. For 200 Gb/s and an MTU of 9 000, in its integer arithmetic: (301 + 15) × 200 + 24 480 = {} bytes of headroom, {} with the margin and a cell of 128 bytes. If a switch kept the same for each port, 64 ports with one lossless priority would set {} bytes aside, buffer that ordinary traffic cannot use; long cables and fast links multiply it.
"#,
            grouped(headroom_7m.into()),
            grouped(needed(7, 200, 9000).into()),
            grouped((64 * headroom_7m).into()),
        ))
        .figure(
            fig("fab-headroom"),
            "The headroom one lossless priority needs on one port, by mlx5's formula in `calculate_xoff` (Linux 7.0), in its integer arithmetic: (301 + 2.16 × cable length in metres) × speed in Gb/s + 2.72 × MTU, in bytes. It fits as the driver's `update_xoff_threshold` checks: when the buffer holds the headroom plus the largest MTU, 9 216 bytes (the driver's floor, which both MTUs here are under), plus one cell of the buffer. The port's buffer for this priority, 256 KiB, and the cell, 128 bytes, are the model's choices; the cell's size depends on the device. Slide the cable length, or press the buttons for one metre; pick the speed and the MTU.",
        )
        .goal(
            "reach",
            "At 400 Gb/s with an MTU of 9 000, find the longest cable, in whole metres, for which the driver accepts the 256 KiB buffer.",
            fig("fab-headroom"),
            "speed=400&mtu=9000&longest=1",
            &format!(
                "{} m. At 124 m the driver computes 216 × 124 / 100 = 267 (it drops the fraction), and (301 + 267) × 400 + 24 480 = {} bytes of headroom; with 9 216 + 128 more that is {}, inside 262 144. At 125 m it is {}: too much. Headroom alone would reach {} m; the driver's margin for one more frame costs {} m of cable.
\nAt 200 Gb/s the same buffer reaches {} m. At 800 Gb/s with an MTU of 9 000 no cable fits at all: the fixed part alone, 301 × 800 = 240 800 bytes, plus the frames and the margin, {} bytes at 0 m, passes 256 KiB; with an MTU of 1 500, {} m does. Doubling the speed doubles every byte in flight, so a switch generation that doubles its port speed must double its headroom or shorten its cables. This is the same arithmetic as InfiniBand's credits, where a port's buffer grows with the length of its link.",
                longest_cable(400, 9000, BUFFER).unwrap_or(0),
                grouped(xoff(124, 400, 9000).into()),
                grouped(needed(124, 400, 9000).into()),
                grouped(needed(125, 400, 9000).into()),
                headroom_only_reach,
                headroom_only_reach - longest_cable(400, 9000, BUFFER).unwrap_or(0),
                longest_cable(200, 9000, BUFFER).unwrap_or(0),
                grouped(needed(0, 800, 9000).into()),
                longest_cable(800, 1500, BUFFER).unwrap_or(0),
            ),
        )
        .hint("Pick 400 Gb/s and 9 000, then slide until the headroom passes the buffer, and step back one metre.")
        .text(
            r#"
**What PFC breaks.** The figure showed the first problem: a PAUSE stops a whole priority on a link, so a flow that shares the link with a congested one stops too. At scale it spreads: a paused switch fills and pauses its own upstream ports, and they theirs, so one slow receiver can stall a tree of links. Guo and others, who ran RoCEv2 across Microsoft's datacentres ("RDMA over Commodity Ethernet at Scale", SIGCOMM 2016), report three such failures:

- **Pause storms.** "The malfunctioning NIC of server 0 continually sends pause frames to its ToR switch; The ToR switch in turn pauses all the rest ports including all the upstream ports to the Leaf switches". Their answer was two watchdogs: the NIC stops sending pause frames once its receive pipeline "has been stopped for a period of time (default to 100ms)", and the switch, independently, turns off "the lossless mode for the port" when it keeps receiving pause frames from a port it cannot drain ("These two watchdogs are complementary to each other").
- **The slow-receiver symptom.** NICs paused their switch "up to thousands of PFC pause frames per second" because of misses in the NIC's table of memory translations; 2 MB pages instead of 4 KB made those misses "less frequent", and on the switches they enabled dynamic buffer sharing among ports. It is the registration of the last lesson, seen from the network.
- **Deadlock.** When buffers that wait on each other form a cycle, each is paused by the next and none ever drains. Up-down routing in a Clos network has no such cycle, yet they hit one: "the unexpected interaction between PFC and Ethernet packet flooding broke the up-down routing". Their rule: "broadcast and multicast packets should not be put into lossless classes". InfiniBand has the same hazard with credits, which is why OpenSM's routing engines avoid credit loops.

The other half of sharing a link is **ETS**, enhanced transmission selection (IEEE 802.1Qaz), which gives each traffic class a share of the bandwidth. Linux keeps both in its DCB interface, `include/uapi/linux/dcbnl.h`: `struct ieee_ets`, with `prio_tc`, which maps the eight priorities to classes, and `tc_tx_bw`, "tc tx bandwidth indexed by traffic class"; and `struct ieee_pfc`, with `pfc_en`, a "bitmap indicating pfc enabled traffic classes" (despite the comment, drivers such as mlx5 read bit n as priority n: `lossy_count += !(pfc_en & (1 << prio))` in `port_buffer.c`), `delay`, "the allowance made for a round-trip propagation delay of the link in bits", and `requests` and `indications`, the counts of PFC frames sent and received.
"#,
        )
        .text(&format!(
            r#"
**DCQCN** (Zhu and others, "Congestion Control for Large-Scale RDMA Deployments", SIGCOMM 2015) slows senders down before PFC has to stop them. It has three parts:

- The switch, the **congestion point**, marks packets with ECN in their IP header when its egress queue is long: with probability 0 below Kmin, rising to Pmax at Kmax, and 1 above. "To mimic DCTCP, we can set Kmin=Kmax=K, and Pmax=1": mark every packet past one threshold.
- The receiving NIC, the **notification point**, answers marks with **congestion notification packets**, CNPs: "If a marked packet arrives for a flow, and no CNP has been sent for the flow in last N microseconds, a CNP is sent immediately", with N = 50 µs.
- The sending NIC, the **reaction point**, keeps a current rate RC, a target rate RT and an estimate α of the congestion, which starts at 1. On a CNP: "RT = RC; RC = RC(1 − α/2); α = (1 − g)α + g". After K = 55 µs with no CNP, α = (1 − g)α. And the rate climbs back, every 55 µs by a timer and every 10 MB by a byte counter: five rounds of **fast recovery**, RC = (RT + RC)/2, each halving the gap to the old rate; then **additive increase**, which also raises RT by a step R_AI; then a hyper increase. There is no slow start: a flow begins at line rate.

The values the paper deployed (its Figure 14): timer 55 µs, byte counter 10 MB, Kmax 200 KB, Kmin 5 KB, Pmax 1%, g = 1/256. A small g moves α slowly: a millisecond without a CNP is 18 decays, which leave α at {}. And marking must start before pausing: "For DCQCN to be effective, this threshold must be such that PFC threshold is not reached before the switch has a chance to mark packets with ECN". The NIC keeps this state per flow; Linux's mlx5 driver lists its knobs (`cong.c`), among them `rp_ai_rate`, `rp_hai_rate`, `rp_time_reset`, `rp_byte_reset`, `rp_initial_alpha_value` and `np_min_time_between_cnps`.
"#,
            tidy(alpha_1ms, 3),
        ))
        .figure(
            fig("fab-dcqcn"),
            "Three flows into one 40 Gb/s port, the speed of the paper's testbed; they start at line rate at 0, 0.3 and 0.6 ms, each from its own input port, and the run is 3 ms. Marking is the paper's DCTCP-like setting, every packet past a threshold K that you slide; its deployment used RED instead, for fairness. From the paper: g = 1/256, α starting at 1, the 55 µs timers for α and for increases, five rounds of fast recovery, at most one CNP per flow per 50 µs, and a resume two MTUs (3 000 bytes) below the PFC threshold. The model's choices: packets of 1 000 bytes, a CNP that reaches its sender 5 µs after the mark, R_AI of 40 Mb/s, no byte counter and so no hyper increase, and a PAUSE for an input port whose bytes in the queue reach 60 KB, acting 2 µs later. The upper plot is the queue, with K dashed and each PAUSE as a tick; the lower is each flow's rate.",
        )
        .goal(
            "mark",
            "With DCQCN on, find the highest marking threshold K at which the switch sends no PAUSE in the whole run.",
            fig("fab-dcqcn"),
            "dcqcn=1&pauses=0&highest=1",
            &format!(
                "{} KB. The queue then peaks at {} KB and the port delivers {} Gb/s of its 40, with {} and no PAUSE. At {} KB, PFC fires: {} in the run. Each new flow arrives at line rate, and the queue grows until the first mark, plus what arrives while the CNP travels and the cut takes effect, so K must leave that much room below the PFC threshold.
\nGo low and marking costs throughput: at {} KB the port delivers only {} Gb/s, since the senders cut so often that the queue runs dry. Turn DCQCN off and PFC alone holds the queue at its threshold: {} in 3 ms, each a moment of head-of-line blocking for whatever shares those links. DCQCN does not replace PFC (the paper: \"DCQCN does not obviate the need for PFC\"); it makes PAUSE the exception.",
                quiet,
                tidy(quiet_run.qmax / 1000.0, 0),
                tidy(quiet_run.delivered, 1),
                counted(quiet_run.cnps as usize, "CNP", "CNPs"),
                quiet + K_STEP,
                counted(louder.pauses as usize, "PAUSE", "PAUSEs"),
                K_STEP,
                tidy(shallow.delivered, 1),
                counted(pfc_only.pauses as usize, "PAUSE", "PAUSEs"),
            ),
        )
        .hint("Start high, where PAUSEs are counted, and slide K down until there are none; then check the next step up.")
        .number(
            "cut",
            "A DCQCN sender sends at 40 Gb/s with α = 0.25 when a CNP arrives. What is its rate just after the cut, in Gb/s?",
            cut(40.0, 0.25),
            "Gb/s",
            &format!(
                "{} Gb/s. RT = 40, RC = 40 × (1 − 0.25/2) = 40 × 0.875 = 35, and then α = (255/256) × 0.25 + 1/256 = {}.
\nThe first CNP of a fresh flow, with α = 1, halves the rate, and α stays at 1. Recovery needs no more CNPs: five rounds of fast recovery, 55 µs apart, bring 35 back to {} Gb/s, each round halving the gap to RT. The tempting 30 cuts by the whole α instead of α/2.",
                tidy(cut(40.0, 0.25), 0),
                tidy(alpha_up(0.25), 4),
                tidy(recovered, 2),
            ),
        )
        .hint("RC = RC × (1 − α/2), with the α the sender had before the CNP.")
        .text(
            r#"
**Other ways to the same end.**

- **iWARP** runs RDMA over TCP (RFC 5040, last lesson), with TCP's own recovery, so it needs no lossless network. Linux has a software one beside rxe, `siw`: "This driver implements the iWARP RDMA transport over the Linux TCP/IP network stack" (its `Kconfig`, Linux 7.0).
- **Soft RoCE**, `rdma_rxe`, is what your laptops run in the lab: real RoCEv2 packets to UDP 4791 that `tcpdump` shows, BTH and all, and the verbs and the protocol. Not the performance: on both ends the kernel, on the CPU, does the NIC's work, on the target too, so the last lesson's one-sided promise does not hold; and a laptop's Ethernet has no PFC or ECN marking set up. This lesson's figures are where those are tried.
- **Slingshot** is HPE's interconnect, Ethernet at the edge with congestion control of its own inside; LUMI's documentation: "All LUMI compute nodes use the HPE Cray Slingshot-11 200 Gbps network interconnect". HPE's product page: "HPE Slingshot NICs run standard IPv4 and IPv6 software using native software stacks, without encapsulation", and "Each switch detects congestion, identifies its causes, provides real-time feedback to its peers and limits the injection rate from the congestion source until congestion clears". That is HPE's own description.
- **Ultra Ethernet.** The Ultra Ethernet Consortium published its specification 1.0 on 11 June 2025, point releases 1.0.1 to 1.0.3 from September 2025 to July 2026, and 1.1 on 12 October 2026, which its page lists as the current version. The 1.1 release notes list, among other changes, "In-Network Collectives (INC)", "Unified Local Profile enhancements for scale-up networking" and "Programmable congestion management (PCM)". That is a published specification; this lesson says nothing of which products implement which version.
"#,
        )
        .text(
            "**What you can do now**

- Say how InfiniBand avoids drops: credits per virtual lane on every link, LIDs and forwarding tables from the subnet manager.
- Compute a port's rate from its lanes and lane rate, and read `200 Gb/sec (4X HDR)`.
- Lay out a RoCEv2 RDMA WRITE byte by byte, and say what the path MTU does to its overhead.
- Explain PFC: the frame, its quanta, what it stops, and the head-of-line blocking, storms and deadlocks it brings.
- Size the headroom a lossless port needs for a cable, a speed and an MTU.
- Follow DCQCN's marks, CNPs and rate cuts, and say why ECN must come before PFC.
- Place iWARP, soft RoCE, Slingshot and Ultra Ethernet beside them.

Next: how thousands of these links are arranged.",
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

/// Two buttons, one step down and one up, at height `y`.
fn steppers(svg: &mut Svg, y: f64, down: (&str, &str), up: (&str, &str)) {
    for (i, (id, label, word)) in [("less", down.0, down.1), ("more", up.0, up.1)]
        .into_iter()
        .enumerate()
    {
        let x = 8.0 + 92.0 * f64::from(u8::try_from(i).unwrap_or(0));
        svg.hit(id, label, |s| {
            s.rect((x, y, 84.0, 24.0), 4.0, "lf-bit");
            s.text((x + 42.0, y + 16.0), "lf-mid lf-small", word);
        });
    }
}

// A RoCEv2 RDMA WRITE in packets: fab-bytes.

const ETH: u32 = 14;
const IPV4: u32 = 20;
const UDP: u32 = 8;
const BTH: u32 = 12;
const RETH: u32 = 16;
const ICRC: u32 = 4;
const FCS: u32 = 4;
/// Preamble and start delimiter, 8, and the gap, 12: line time only.
const LINE: u32 = 20;
/// Headers of a packet without a RETH, Ethernet to FCS.
const FRAME_HDR: u32 = ETH + IPV4 + UDP + BTH + ICRC + FCS;
/// Line time of everything but the data, for a packet without a RETH.
const PER_PACKET: u32 = FRAME_HDR + LINE;
const MTUS: [u32; 3] = [1024, 2048, 4096];
const MAX_KIB: u32 = 1024;

/// Packets of a WRITE of `size` bytes at `mtu`.
fn packet_count(size: u32, mtu: u32) -> u32 {
    size.div_ceil(mtu).max(1)
}

/// Line time a WRITE spends on anything but data.
fn overhead(size: u32, mtu: u32) -> u32 {
    PER_PACKET * packet_count(size, mtu) + RETH
}

/// The overhead's share of the line time.
fn share(size: u32, mtu: u32) -> f64 {
    let o = f64::from(overhead(size, mtu));
    o / (f64::from(size) + o)
}

fn under(size: u32, mtu: u32) -> bool {
    share(size, mtu) < 0.02
}

/// The smallest WRITE, in KiB, under 2% at `mtu`.
fn smallest_under(mtu: u32) -> Option<u32> {
    (1..=MAX_KIB).find(|&k| under(k * 1024, mtu))
}

/// The smallest WRITE, in KiB, under 2% at `mtu` with its last packet
/// not full.
fn first_partial_under(mtu: u32) -> Option<u32> {
    (1..=MAX_KIB).find(|&k| under(k * 1024, mtu) && (k * 1024) % mtu != 0)
}

/// The size, in KiB, from which every WRITE is under 2% at `mtu`.
fn always_under_from(mtu: u32) -> Option<u32> {
    (1..=MAX_KIB).find(|&k| (k..=MAX_KIB).all(|j| under(j * 1024, mtu)))
}

/// An RDMA WRITE cut into packets.
#[derive(Clone, Debug)]
pub struct Packets {
    kib: u32,
    mtu: usize,
}

impl Packets {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = stop(spec.number("mtu", 1024.0), 0, 4096);
        Self {
            kib: stop(spec.number("kib", 4.0), 1, MAX_KIB),
            mtu: MTUS.iter().position(|&m| m == want).unwrap_or(0),
        }
    }

    fn size(&self) -> u32 {
        self.kib * 1024
    }

    fn opcodes(&self) -> String {
        let n = packet_count(self.size(), MTUS[self.mtu]);
        match n {
            1 => "1 WRITE ONLY".to_owned(),
            2 => "1 WRITE FIRST, 1 WRITE LAST".to_owned(),
            _ => format!("1 FIRST, {} MIDDLE, 1 LAST", n - 2),
        }
    }
}

impl Figure for Packets {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (size, mtu) = (self.size(), MTUS[self.mtu]);
        let n = packet_count(size, mtu);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "WRITE of {} KiB, path MTU {mtu}: {}",
                self.kib,
                counted(n as usize, "packet", "packets")
            ),
        );
        let first_data = size.min(mtu);
        let rows = [
            ("first packet: BTH and RETH", true, first_data, n >= 1, 34.0),
            (
                "every later packet: BTH only",
                false,
                mtu.min(size.saturating_sub(mtu)),
                n >= 2,
                94.0,
            ),
        ];
        for (title, reth, data, present, y) in rows {
            svg.text(
                (8.0, y),
                "lf-tiny lf-muted",
                &if present {
                    title.to_owned()
                } else {
                    format!("{title} (none here)")
                },
            );
            let mut parts: Vec<(&str, String, f64, &str)> = vec![
                ("pre", "8".to_owned(), 30.0, "lf-soft"),
                ("Eth", ETH.to_string(), 30.0, "lf-c1"),
                ("IPv4", IPV4.to_string(), 34.0, "lf-c1"),
                ("UDP", UDP.to_string(), 30.0, "lf-c1"),
                ("BTH", BTH.to_string(), 30.0, "lf-c2"),
            ];
            if reth {
                parts.push(("RETH", RETH.to_string(), 34.0, "lf-c2"));
            }
            let data_w = if reth { 98.0 } else { 132.0 };
            parts.push(("data", data.to_string(), data_w, "lf-box"));
            parts.push(("ICRC", ICRC.to_string(), 34.0, "lf-c2"));
            parts.push(("FCS", FCS.to_string(), 30.0, "lf-c1"));
            parts.push(("gap", "12".to_owned(), 30.0, "lf-soft"));
            let mut x = 8.0;
            for (name, count, w, class) in parts {
                let class = if present { class } else { "lf-soft" };
                svg.rect((x + 1.0, y + 6.0, w - 2.0, 34.0), 3.0, class);
                svg.text((x + w / 2.0, y + 20.0), "lf-mid lf-tiny", name);
                svg.text((x + w / 2.0, y + 34.0), "lf-mid lf-tiny lf-mono", &count);
                x += w;
            }
        }
        // The share, on a scale of 0 to 10%.
        let s = share(size, mtu);
        let (x0, x1, y) = (40.0, 388.0, 166.0);
        let x_of = |v: f64| x0 + (x1 - x0) * (v / 0.1).clamp(0.0, 1.0);
        svg.text(
            (8.0, 156.0),
            "lf-tiny lf-muted",
            "overhead, share of line time",
        );
        svg.rect((x0, y, x1 - x0, 16.0), 2.0, "lf-box");
        svg.rect(
            (x0, y, x_of(s) - x0, 16.0),
            2.0,
            if under(size, mtu) {
                "lf-fill-good"
            } else {
                "lf-fill-warn"
            },
        );
        let two = x_of(0.02);
        svg.line((two, y - 4.0), (two, y + 20.0), "lf-accent-line lf-dash");
        for (v, label) in [(0.0, "0%"), (0.02, "2%"), (0.05, "5%"), (0.1, "10%+")] {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if v == 0.1 {
                (x_of(v) + 2.0, "lf-end lf-tiny lf-muted")
            } else {
                (x_of(v), "lf-mid lf-tiny lf-muted")
            };
            svg.text((x, y + 32.0), class, label);
        }
        let o = overhead(size, mtu);
        svg.text(
            (8.0, 222.0),
            "lf-small",
            &format!(
                "Data {} B; headers, preambles, gaps {} B",
                grouped(size.into()),
                grouped(o.into())
            ),
        );
        svg.text(
            (8.0, 240.0),
            if under(size, mtu) {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &format!(
                "{}% overhead: {} 2%",
                tidy(100.0 * s, 3),
                if under(size, mtu) {
                    "under"
                } else {
                    "not under"
                }
            ),
        );
        svg.text((8.0, 258.0), "lf-tiny lf-muted", &self.opcodes());
        steppers(
            &mut svg,
            268.0,
            ("One KiB less", "\u{2212}1 KiB"),
            ("One KiB more", "+1 KiB"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "kib",
                "Message size",
                (1.0, f64::from(MAX_KIB), 1.0),
                f64::from(self.kib),
                format!("{} KiB", self.kib),
            ),
            pick("mtu", "Path MTU", &["1024", "2048", "4096"], self.mtu),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("kib") {
            self.kib = stop(v, 1, MAX_KIB);
        }
        if let Some(i) = action.picked("mtu") {
            self.mtu = i.min(MTUS.len() - 1);
        }
        match action.hit("") {
            Some("less") => self.kib = (self.kib - 1).max(1),
            Some("more") => self.kib = (self.kib + 1).min(MAX_KIB),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (size, mtu) = (self.size(), MTUS[self.mtu]);
        format!(
            "An RDMA WRITE of {} KiB at a path MTU of {mtu} goes as {} ({}), with {} bytes of headers, preambles and gaps against {} of data: {}% of the line time.",
            self.kib,
            counted(packet_count(size, mtu) as usize, "packet", "packets"),
            self.opcodes(),
            grouped(overhead(size, mtu).into()),
            grouped(size.into()),
            tidy(100.0 * share(size, mtu), 3)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (size, mtu) = (self.size(), MTUS[self.mtu]);
        all_wanted(goal, |key, want| match key {
            "kib" => is(want, f64::from(self.kib)),
            "mtu" => is(want, f64::from(mtu)),
            "under" => flag(want, under(size, mtu)),
            "smallest" => flag(want, smallest_under(mtu) == Some(self.kib)),
            _ => false,
        })
    }
}

// Priority flow control at one switch: fab-pfc.

/// Packet times in a run.
const P_TICKS: usize = 400;
/// R1's queue without PFC, packets.
const P_LIMIT: usize = 16;
/// Packets held from one sender at which the switch pauses it, and resumes.
const P_XOFF: u32 = 12;
const P_XON: u32 = 8;
/// Packet times a PAUSE or resume takes to act.
const P_DELAY: usize = 2;
/// R1's rate, and F3's offered rate, in % of the line rate.
const SLOW_PCT: u32 = 50;
const F3_PCT: u32 = 50;

/// What a run of the switch did.
#[derive(Clone, Debug, Default, PartialEq)]
struct PfcRun {
    /// Packets delivered of F1, F2 and F3.
    got: [u32; 3],
    dropped: [u32; 3],
    /// PAUSE frames sent to A and to B.
    pauses: [u32; 2],
    /// Packet times A and B spent paused.
    paused: [u32; 2],
    /// R1's queue after each packet time.
    queue: Vec<u32>,
    /// When packets were dropped.
    drops_at: Vec<usize>,
}

/// A run of 400 packet times with F1 and F2 offered `load` % each.
fn pfc_run(load: u32, pfc: bool) -> PfcRun {
    let rate = [load, load, F3_PCT];
    let mut credit = [0u32; 3];
    let mut to_r1: VecDeque<(usize, usize)> = VecDeque::new();
    let mut to_r2: VecDeque<(usize, usize)> = VecDeque::new();
    let mut held = [0u32; 2];
    let mut paused = [false; 2];
    let mut asked = [false; 2];
    let mut due: Vec<(usize, usize, bool)> = Vec::new();
    let mut drain = 0u32;
    let mut f3_next = false;
    let mut run = PfcRun::default();
    for t in 0..P_TICKS {
        due.retain(|&(at, port, on)| {
            if at == t {
                paused[port] = on;
                false
            } else {
                true
            }
        });
        for (c, r) in credit.iter_mut().zip(rate) {
            *c = (*c + r).min(200);
        }
        let mut arrivals = Vec::new();
        if paused[0] {
            run.paused[0] += 1;
        } else if credit[0] >= 100 {
            credit[0] -= 100;
            arrivals.push(0);
        }
        if paused[1] {
            run.paused[1] += 1;
        } else {
            let f = match (credit[1] >= 100, credit[2] >= 100) {
                (true, true) => {
                    f3_next = !f3_next;
                    Some(if f3_next { 1 } else { 2 })
                }
                (true, false) => Some(1),
                (false, true) => Some(2),
                (false, false) => None,
            };
            if let Some(f) = f {
                credit[f] -= 100;
                arrivals.push(f);
            }
        }
        if t % 2 == 1 {
            arrivals.reverse();
        }
        for f in arrivals {
            let sender = usize::from(f != 0);
            let queue = if f == 2 { &mut to_r2 } else { &mut to_r1 };
            if !pfc && queue.len() >= P_LIMIT {
                run.dropped[f] += 1;
                run.drops_at.push(t);
                continue;
            }
            queue.push_back((f, sender));
            held[sender] += 1;
        }
        drain = (drain + SLOW_PCT).min(100);
        if drain >= 100
            && let Some((f, s)) = to_r1.pop_front()
        {
            drain -= 100;
            run.got[f] += 1;
            held[s] -= 1;
        }
        if let Some((f, s)) = to_r2.pop_front() {
            run.got[f] += 1;
            held[s] -= 1;
        }
        if pfc {
            for port in 0..2 {
                if !asked[port] && held[port] >= P_XOFF {
                    asked[port] = true;
                    run.pauses[port] += 1;
                    due.push((t + P_DELAY, port, true));
                } else if asked[port] && held[port] <= P_XON {
                    asked[port] = false;
                    due.push((t + P_DELAY, port, false));
                }
            }
        }
        run.queue
            .push(u32::try_from(to_r1.len()).unwrap_or(u32::MAX));
    }
    run
}

/// Two senders, a switch and a slow receiver.
#[derive(Clone, Debug)]
pub struct Pause {
    pfc: bool,
    load: u32,
    run: PfcRun,
}

impl Pause {
    pub fn new(spec: &FigureSpec) -> Self {
        let pfc = spec.number("pfc", 0.0) > 0.5;
        let load = stop(spec.number("load", 20.0) / 5.0, 2, 10) * 5;
        Self {
            pfc,
            load,
            run: pfc_run(load, pfc),
        }
    }

    fn offered_f3() -> u32 {
        u32::try_from(P_TICKS).unwrap_or(0) * F3_PCT / 100
    }

    fn stalled(&self) -> bool {
        self.run.got[2] * 10 < Self::offered_f3() * 9
    }

    fn dropped(&self) -> u32 {
        self.run.dropped.iter().sum()
    }

    fn paused_pct(&self, port: usize) -> f64 {
        100.0 * f64::from(self.run.paused[port]) / P_TICKS as f64
    }
}

impl Figure for Pause {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = &self.run;
        // The network.
        for (y, name, says) in [(14.0, "A", "sends F1"), (62.0, "B", "F2 and F3")] {
            svg.rect((8.0, y, 66.0, 30.0), 4.0, "lf-c1");
            svg.text((41.0, y + 13.0), "lf-mid lf-small lf-bold", name);
            svg.text((41.0, y + 25.0), "lf-mid lf-tiny", says);
        }
        svg.rect((156.0, 10.0, 88.0, 86.0), 6.0, "lf-box");
        svg.text((200.0, 30.0), "lf-mid lf-small lf-bold", "switch");
        svg.text(
            (200.0, 48.0),
            "lf-mid lf-tiny",
            if self.pfc { "PFC on" } else { "PFC off" },
        );
        svg.text(
            (200.0, 62.0),
            "lf-mid lf-tiny lf-muted",
            if self.pfc {
                "pause at 12"
            } else {
                "R1 queue: 16"
            },
        );
        for (y, name, says) in [(14.0, "R1", "half rate"), (62.0, "R2", "full rate")] {
            svg.rect((326.0, y, 66.0, 30.0), 4.0, "lf-c3");
            svg.text((359.0, y + 13.0), "lf-mid lf-small lf-bold", name);
            svg.text((359.0, y + 25.0), "lf-mid lf-tiny", says);
        }
        svg.arrow((74.0, 29.0), (156.0, 29.0), "lf-line");
        svg.arrow((74.0, 77.0), (156.0, 77.0), "lf-line");
        svg.arrow((244.0, 29.0), (326.0, 29.0), "lf-line");
        svg.arrow((244.0, 77.0), (326.0, 77.0), "lf-line");
        svg.text(
            (115.0, 24.0),
            "lf-mid lf-tiny",
            &format!("F1 {}%", self.load),
        );
        svg.text(
            (115.0, 72.0),
            "lf-mid lf-tiny",
            &format!("F2 {}%, F3 {}%", self.load, F3_PCT),
        );
        svg.text((285.0, 24.0), "lf-mid lf-tiny", "F1, F2");
        svg.text((285.0, 72.0), "lf-mid lf-tiny", "F3");
        for (port, y) in [(0usize, 40.0), (1, 88.0)] {
            if r.pauses[port] > 0 {
                svg.text(
                    (115.0, y + 2.0),
                    "lf-mid lf-tiny lf-warn",
                    &format!("paused {}%", tidy(self.paused_pct(port), 0)),
                );
            }
        }
        // R1's queue over the run.
        let (x0, x1, y0, y1) = (34.0, 392.0, 116.0, 206.0);
        let top = 32.0;
        let y_of = |v: f64| y1 - (y1 - y0) * (v / top).min(1.0);
        let x_of = |t: f64| x0 + (x1 - x0) * t / P_TICKS as f64;
        svg.text((8.0, 110.0), "lf-tiny lf-muted", "R1's queue, packets");
        svg.line((x0, y1), (x1, y1), "lf-rule");
        for v in [0.0, 16.0, 32.0] {
            svg.text(
                (x0 - 4.0, y_of(v) + 3.0),
                "lf-end lf-tiny lf-muted",
                &tidy(v, 0),
            );
        }
        if !self.pfc {
            let lim = y_of(P_LIMIT as f64);
            svg.line((x0, lim), (x1, lim), "lf-bad-line lf-dash");
        }
        let mut d = String::new();
        for (t, q) in r.queue.iter().enumerate() {
            let _ = write!(
                d,
                "{}{} {} ",
                if t == 0 { "M" } else { "L" },
                x_of(t as f64),
                y_of(f64::from(*q))
            );
        }
        svg.path(d.trim_end(), "lf-none lf-line");
        for &t in r.drops_at.iter().step_by(4) {
            svg.circle((x_of(t as f64), y1 + 6.0), 2.5, "lf-fill-bad");
        }
        svg.text(
            (x1, y1 + 20.0),
            "lf-end lf-tiny lf-muted",
            "400 packet times",
        );
        let offered = Self::offered_f3();
        svg.text(
            (8.0, 248.0),
            "lf-small",
            &format!(
                "Delivered: F1 {}, F2 {}, F3 {} of {} offered",
                r.got[0], r.got[1], r.got[2], offered
            ),
        );
        let dropped = self.dropped();
        svg.text(
            (8.0, 268.0),
            if dropped > 0 {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            &format!(
                "{} dropped; {} sent",
                grouped(dropped.into()),
                counted((r.pauses[0] + r.pauses[1]) as usize, "PAUSE", "PAUSEs")
            ),
        );
        svg.text(
            (8.0, 288.0),
            if self.stalled() {
                "lf-small lf-warn"
            } else {
                "lf-small lf-muted"
            },
            &if self.stalled() {
                format!(
                    "F3 is held up: B paused {}% of the time",
                    tidy(self.paused_pct(1), 0)
                )
            } else {
                "F3 gets all it is offered".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("pfc", "Priority flow control", self.pfc),
            slider(
                "load",
                "Load of F1 and F2, each",
                (10.0, 50.0, 5.0),
                f64::from(self.load),
                format!("{}%", self.load),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("pfc") {
            self.pfc = !self.pfc;
        }
        if let Some(v) = action.set("load") {
            self.load = stop(v / 5.0, 2, 10) * 5;
        }
        self.run = pfc_run(self.load, self.pfc);
    }

    fn readout(&self) -> String {
        let r = &self.run;
        format!(
            "With PFC {} and F1 and F2 offered {}% each, the switch delivered F1 {}, F2 {} and F3 {} of {} packets, dropped {} and sent {}; B was paused {}% of the time.",
            if self.pfc { "on" } else { "off" },
            self.load,
            r.got[0],
            r.got[1],
            r.got[2],
            Self::offered_f3(),
            self.dropped(),
            counted((r.pauses[0] + r.pauses[1]) as usize, "PAUSE", "PAUSEs"),
            tidy(self.paused_pct(1), 0)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pfc" => flag(want, self.pfc),
            "load" => is(want, f64::from(self.load)),
            "dropped" => flag(want, self.dropped() > 0),
            "paused" => flag(want, self.run.pauses.iter().sum::<u32>() > 0),
            "stalled" => flag(want, self.stalled()),
            _ => false,
        })
    }
}

// PFC headroom: fab-headroom.

/// The buffer a port has for one lossless priority, bytes.
const BUFFER: u32 = 256 * 1024;
const SPEEDS: [u32; 4] = [100, 200, 400, 800];
const HR_MTUS: [u32; 2] = [1500, 9000];
const MAX_LEN: u32 = 1000;

/// The fixed part of mlx5's headroom, bytes.
fn fixed_part(gbps: u32) -> u32 {
    301 * gbps.max(40)
}

/// The cable's part, in the driver's integer arithmetic.
fn cable_part(len: u32, gbps: u32) -> u32 {
    216 * len / 100 * gbps.max(40)
}

/// The frames' part.
fn frames_part(mtu: u32) -> u32 {
    272 * mtu / 100
}

/// mlx5's `calculate_xoff` (Linux 7.0): bytes of headroom.
fn xoff(len: u32, gbps: u32, mtu: u32) -> u32 {
    (301 + 216 * len / 100) * gbps.max(40) + 272 * mtu / 100
}

/// `MINIMUM_MAX_MTU` of `port_buffer.c`: the driver adds
/// max(netdev max_mtu, 9 216); the model takes the floor.
const MAX_MTU: u32 = 9216;
/// One cell of the NIC's buffer, `port_buff_cell_sz`: the model's choice,
/// since it depends on the device.
const CELL: u32 = 128;

/// What `update_xoff_threshold` asks of a lossless buffer: the headroom,
/// the largest MTU and one cell.
fn needed(len: u32, gbps: u32, mtu: u32) -> u32 {
    xoff(len, gbps, mtu) + MAX_MTU + CELL
}

/// The longest cable, in whole metres, for which the driver accepts
/// `buffer`: it refuses when `size < xoff + max_mtu + cell`.
fn longest_cable(gbps: u32, mtu: u32, buffer: u32) -> Option<u32> {
    (0..=MAX_LEN)
        .rev()
        .find(|&len| needed(len, gbps, mtu) <= buffer)
}

/// The headroom a lossless priority needs on one port.
#[derive(Clone, Debug)]
pub struct Headroom {
    len: u32,
    speed: usize,
    mtu: usize,
}

impl Headroom {
    pub fn new(spec: &FigureSpec) -> Self {
        let speed = stop(spec.number("speed", 200.0), 0, 800);
        let mtu = stop(spec.number("mtu", 9000.0), 0, 9000);
        Self {
            len: stop(spec.number("len", 7.0), 0, MAX_LEN),
            speed: SPEEDS.iter().position(|&s| s == speed).unwrap_or(1),
            mtu: HR_MTUS.iter().position(|&m| m == mtu).unwrap_or(1),
        }
    }

    fn need(&self) -> u32 {
        needed(self.len, SPEEDS[self.speed], HR_MTUS[self.mtu])
    }

    fn fits(&self) -> bool {
        self.need() <= BUFFER
    }
}

impl Figure for Headroom {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (gbps, mtu) = (SPEEDS[self.speed], HR_MTUS[self.mtu]);
        // The link.
        svg.rect((8.0, 12.0, 84.0, 30.0), 4.0, "lf-c1");
        svg.text((50.0, 31.0), "lf-mid lf-small", "switch port");
        svg.rect((308.0, 12.0, 84.0, 30.0), 4.0, "lf-c3");
        svg.text((350.0, 31.0), "lf-mid lf-small", "sender");
        svg.line((92.0, 27.0), (308.0, 27.0), "lf-line");
        svg.text(
            (200.0, 21.0),
            "lf-mid lf-small",
            &format!("{} m at {gbps} Gb/s", self.len),
        );
        svg.text(
            (200.0, 40.0),
            "lf-mid lf-tiny lf-muted",
            &format!("MTU {}", grouped(mtu.into())),
        );
        // The headroom against the buffer, as one bar.
        let parts = [
            ("fixed: 301 B per Gb/s", fixed_part(gbps), "lf-c1"),
            (
                "cable: 2.16 B a metre per Gb/s",
                cable_part(self.len, gbps),
                "lf-c2",
            ),
            ("frames: 2.72 MTUs", frames_part(mtu), "lf-c4"),
            ("margin: 9 216 MTU + 128 cell", MAX_MTU + CELL, "lf-c3"),
        ];
        let need = self.need();
        let scale = f64::from(need.max(BUFFER)) * 1.08;
        let (x0, w, y) = (8.0, 384.0, 66.0);
        let x_of = |b: f64| x0 + w * b / scale;
        svg.rect((x0, y, w, 26.0), 3.0, "lf-soft");
        let mut at = 0.0;
        for (_, bytes, class) in parts {
            let b = f64::from(bytes);
            if b > 0.0 {
                svg.rect((x_of(at), y, x_of(at + b) - x_of(at), 26.0), 0.0, class);
            }
            at += b;
        }
        let buf = x_of(f64::from(BUFFER));
        svg.line((buf, y - 8.0), (buf, y + 34.0), "lf-accent-line lf-dash");
        if buf < 110.0 {
            svg.text((buf + 4.0, y + 48.0), "lf-tiny lf-accent", "buffer 256 KiB");
        } else {
            svg.text(
                (buf, y + 48.0),
                "lf-end lf-tiny lf-accent",
                "buffer 256 KiB",
            );
        }
        for (i, (name, bytes, class)) in parts.iter().enumerate() {
            let yy = 132.0 + 18.0 * f64::from(u8::try_from(i).unwrap_or(0));
            svg.rect((8.0, yy - 11.0, 14.0, 14.0), 2.0, class);
            svg.text((30.0, yy), "lf-small", name);
            svg.text(
                (392.0, yy),
                "lf-end lf-small lf-mono",
                &format!("{} B", grouped((*bytes).into())),
            );
        }
        svg.line((8.0, 206.0), (392.0, 206.0), "lf-rule");
        svg.text((30.0, 222.0), "lf-small lf-bold", "the driver asks");
        svg.text(
            (392.0, 222.0),
            "lf-end lf-small lf-mono lf-bold",
            &format!("{} B", grouped(need.into())),
        );
        svg.text(
            (8.0, 252.0),
            if self.fits() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &if self.fits() {
                format!(
                    "Fits: {} B of the buffer left over",
                    grouped((BUFFER - need).into())
                )
            } else {
                format!(
                    "Does not fit: {} B too many",
                    grouped((need - BUFFER).into())
                )
            },
        );
        steppers(
            &mut svg,
            266.0,
            ("One metre shorter", "\u{2212}1 m"),
            ("One metre longer", "+1 m"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "len",
                "Cable length",
                (0.0, f64::from(MAX_LEN), 1.0),
                f64::from(self.len),
                format!("{} m", self.len),
            ),
            pick(
                "speed",
                "Link speed",
                &["100 Gb/s", "200 Gb/s", "400 Gb/s", "800 Gb/s"],
                self.speed,
            ),
            pick("mtu", "MTU", &["1 500", "9 000"], self.mtu),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("len") {
            self.len = stop(v, 0, MAX_LEN);
        }
        if let Some(i) = action.picked("speed") {
            self.speed = i.min(SPEEDS.len() - 1);
        }
        if let Some(i) = action.picked("mtu") {
            self.mtu = i.min(HR_MTUS.len() - 1);
        }
        match action.hit("") {
            Some("less") => self.len = self.len.saturating_sub(1),
            Some("more") => self.len = (self.len + 1).min(MAX_LEN),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "A {} m cable at {} Gb/s with an MTU of {} needs {} bytes of headroom for one lossless priority, {} with the driver's margin of 9 216 and a 128-byte cell, which {} the port's 256 KiB.",
            self.len,
            SPEEDS[self.speed],
            grouped(HR_MTUS[self.mtu].into()),
            grouped(xoff(self.len, SPEEDS[self.speed], HR_MTUS[self.mtu]).into()),
            grouped(self.need().into()),
            if self.fits() {
                "fits in"
            } else {
                "does not fit in"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "len" => is(want, f64::from(self.len)),
            "speed" => is(want, f64::from(SPEEDS[self.speed])),
            "mtu" => is(want, f64::from(HR_MTUS[self.mtu])),
            "fits" => flag(want, self.fits()),
            "longest" => flag(
                want,
                self.fits()
                    && (self.len == MAX_LEN
                        || needed(self.len + 1, SPEEDS[self.speed], HR_MTUS[self.mtu]) > BUFFER),
            ),
            _ => false,
        })
    }
}

// DCQCN against PFC alone: fab-dcqcn.

/// The port's rate: 40 Gb/s is 5 000 bytes a microsecond.
const LINK: f64 = 5000.0;
const PKT: f64 = 1000.0;
const G: f64 = 1.0 / 256.0;
/// The α timer and the rate-increase timer, µs.
const ALPHA_US: u32 = 55;
const INC_US: u32 = 55;
/// Rounds of fast recovery.
const ROUNDS: u32 = 5;
/// R_AI: 40 Mb/s is 5 bytes a microsecond.
const R_AI: f64 = 5.0;
const CNP_GAP: usize = 50;
const CNP_DELAY: usize = 5;
const STARTS: [usize; 3] = [0, 300, 600];
const D_XOFF: f64 = 60_000.0;
const D_XON: f64 = D_XOFF - 3000.0;
const D_PAUSE_DELAY: usize = 2;
const D_US: usize = 3000;
/// Microseconds between the points drawn.
const D_SAMPLE: usize = 10;
const K_STEP: u32 = 5;
const K_MAX: u32 = 150;

/// What a run of three flows did.
#[derive(Clone, Debug, Default, PartialEq)]
struct DcqcnRun {
    /// The queue, bytes, every 10 µs.
    queue: Vec<f64>,
    /// Each flow's rate, Gb/s, every 10 µs.
    rates: [Vec<f64>; 3],
    /// When each PAUSE was sent, µs.
    pause_at: Vec<usize>,
    pauses: u32,
    cnps: u32,
    qmax: f64,
    /// Gb/s the port delivered over the run.
    delivered: f64,
}

/// Three flows into one port with marking at `k_kb` KB, or PFC alone.
#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::needless_range_loop
)]
fn dcqcn_run(dcqcn: bool, k_kb: u32) -> DcqcnRun {
    let k = f64::from(k_kb) * 1000.0;
    let mut rc = [LINK; 3];
    let mut rt = [LINK; 3];
    let mut alpha = [1.0_f64; 3];
    let mut since_cnp = [0u32; 3];
    let mut inc = [0u32; 3];
    let mut stage = [0u32; 3];
    let mut share = [0.0_f64; 3];
    let mut marks = [0.0_f64; 3];
    let mut last_cnp: [Option<usize>; 3] = [None; 3];
    let mut cnp_due: Vec<(usize, usize)> = Vec::new();
    let mut paused = [false; 3];
    let mut pause_due: [Option<usize>; 3] = [None; 3];
    let mut drained = 0.0;
    let mut run = DcqcnRun::default();
    for t in 0..D_US {
        cnp_due.retain(|&(at, f)| {
            if at == t {
                rt[f] = rc[f];
                rc[f] = cut(rc[f], alpha[f]);
                alpha[f] = alpha_up(alpha[f]);
                since_cnp[f] = 0;
                inc[f] = 0;
                stage[f] = 0;
                false
            } else {
                true
            }
        });
        let q: f64 = share.iter().sum();
        for f in 0..3 {
            if t < STARTS[f] {
                continue;
            }
            since_cnp[f] += 1;
            if since_cnp[f] >= ALPHA_US {
                alpha[f] *= 1.0 - G;
                since_cnp[f] = 0;
            }
            inc[f] += 1;
            if inc[f] >= INC_US {
                inc[f] = 0;
                stage[f] += 1;
                if stage[f] > ROUNDS {
                    rt[f] = (rt[f] + R_AI).min(LINK);
                }
                rc[f] = f64::midpoint(rt[f], rc[f]).min(LINK);
            }
            if paused[f] {
                continue;
            }
            share[f] += rc[f];
            if dcqcn && q > k {
                marks[f] += rc[f] / PKT;
                if marks[f] >= 1.0 {
                    marks[f] = marks[f].fract();
                    if last_cnp[f].is_none_or(|l| t - l >= CNP_GAP) {
                        last_cnp[f] = Some(t);
                        run.cnps += 1;
                        cnp_due.push((t + CNP_DELAY, f));
                    }
                }
            }
        }
        let q: f64 = share.iter().sum();
        let out = LINK.min(q);
        if q > 0.0 {
            for s in &mut share {
                *s -= out * *s / q;
            }
        }
        drained += out;
        let q: f64 = share.iter().sum();
        run.qmax = run.qmax.max(q);
        for f in 0..3 {
            if !paused[f] && pause_due[f].is_none() && share[f] >= D_XOFF {
                pause_due[f] = Some(t + D_PAUSE_DELAY);
                run.pauses += 1;
                run.pause_at.push(t);
            }
            if pause_due[f].is_some_and(|at| t >= at) {
                paused[f] = true;
                pause_due[f] = None;
            }
            if paused[f] && share[f] <= D_XON {
                paused[f] = false;
            }
        }
        if t % D_SAMPLE == 0 {
            run.queue.push(q);
            for f in 0..3 {
                let r = if t < STARTS[f] { 0.0 } else { rc[f] };
                run.rates[f].push(r * 8.0 / 1000.0);
            }
        }
    }
    run.delivered = drained / D_US as f64 * 8.0 / 1000.0;
    run
}

/// The highest K, in steps of 5 KB, with no PAUSE in the run.
fn highest_quiet_k() -> Option<u32> {
    (1..=K_MAX / K_STEP)
        .map(|i| i * K_STEP)
        .rev()
        .find(|&k| dcqcn_run(true, k).pauses == 0)
}

/// Three flows into one port.
#[derive(Clone, Debug)]
pub struct Dcqcn {
    on: bool,
    k: u32,
    run: DcqcnRun,
}

impl Dcqcn {
    pub fn new(spec: &FigureSpec) -> Self {
        let on = spec.number("dcqcn", 1.0) > 0.5;
        let k = stop(spec.number("k", f64::from(K_MAX)) / 5.0, 1, K_MAX / K_STEP) * K_STEP;
        Self {
            on,
            k,
            run: dcqcn_run(on, k),
        }
    }
}

impl Figure for Dcqcn {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = &self.run;
        let (x0, x1) = (40.0, 392.0);
        let n = r.queue.len().max(2) as f64 - 1.0;
        let x_of = |i: usize| x0 + (x1 - x0) * i as f64 / n;
        // The queue.
        let (qy0, qy1, qtop) = (22.0, 112.0, 200_000.0);
        let qy = |b: f64| qy1 - (qy1 - qy0) * (b / qtop).min(1.0);
        svg.text((8.0, 12.0), "lf-tiny lf-muted", "queue, KB");
        for v in [0.0, 100.0, 200.0] {
            svg.text(
                (x0 - 4.0, qy(v * 1000.0) + 3.0),
                "lf-end lf-tiny lf-muted",
                &tidy(v, 0),
            );
        }
        svg.line((x0, qy1), (x1, qy1), "lf-rule");
        if self.on {
            let ky = qy(f64::from(self.k) * 1000.0);
            svg.line((x0, ky), (x1, ky), "lf-accent-line lf-dash");
            svg.text(
                (x1, ky - 3.0),
                "lf-end lf-tiny lf-accent",
                &format!("K {} KB", self.k),
            );
        }
        let mut d = String::new();
        for (i, q) in r.queue.iter().enumerate() {
            let _ = write!(
                d,
                "{}{} {} ",
                if i == 0 { "M" } else { "L" },
                x_of(i),
                qy(*q)
            );
        }
        svg.path(d.trim_end(), "lf-none lf-line");
        for &t in &r.pause_at {
            let x = x0 + (x1 - x0) * t as f64 / D_US as f64;
            svg.line((x, qy0 - 6.0), (x, qy0), "lf-bad-line");
        }
        // The rates.
        let (ry0, ry1) = (138.0, 218.0);
        let ry = |g: f64| ry1 - (ry1 - ry0) * (g / 40.0).min(1.0);
        svg.text((8.0, 130.0), "lf-tiny lf-muted", "rate, Gb/s");
        for v in [0.0, 20.0, 40.0] {
            svg.text(
                (x0 - 4.0, ry(v) + 3.0),
                "lf-end lf-tiny lf-muted",
                &tidy(v, 0),
            );
        }
        svg.line((x0, ry1), (x1, ry1), "lf-rule");
        for (f, class) in ["lf-line", "lf-accent-line", "lf-good-line"]
            .into_iter()
            .enumerate()
        {
            let mut d = String::new();
            for (i, g) in r.rates[f].iter().enumerate() {
                let _ = write!(
                    d,
                    "{}{} {} ",
                    if i == 0 { "M" } else { "L" },
                    x_of(i),
                    ry(*g)
                );
            }
            svg.path(d.trim_end(), &format!("lf-none {class}"));
            let start = STARTS[f] / D_SAMPLE;
            svg.text(
                (x_of(start), ry1 + 13.0),
                "lf-mid lf-tiny lf-bold",
                &(f + 1).to_string(),
            );
        }
        svg.text((8.0, ry1 + 13.0), "lf-tiny lf-muted", "starts");
        svg.text(
            (8.0, 252.0),
            if r.pauses == 0 {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &format!(
                "Queue at most {} KB; {}; {}",
                tidy(r.qmax / 1000.0, 0),
                counted(r.pauses as usize, "PAUSE", "PAUSEs"),
                counted(r.cnps as usize, "CNP", "CNPs")
            ),
        );
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "The port delivered {} Gb/s of 40 ({}%)",
                tidy(r.delivered, 1),
                tidy(100.0 * r.delivered / 40.0, 0)
            ),
        );
        svg.text(
            (8.0, 292.0),
            "lf-small lf-muted",
            if self.on {
                "DCQCN on, PFC behind it"
            } else {
                "DCQCN off: PFC alone"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("dcqcn", "DCQCN", self.on),
            slider(
                "k",
                "Marking threshold K",
                (f64::from(K_STEP), f64::from(K_MAX), f64::from(K_STEP)),
                f64::from(self.k),
                format!("{} KB", self.k),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let before = (self.on, self.k);
        if action.pressed() == Some("dcqcn") {
            self.on = !self.on;
        }
        if let Some(v) = action.set("k") {
            self.k = stop(v / 5.0, 1, K_MAX / K_STEP) * K_STEP;
        }
        if before != (self.on, self.k) {
            self.run = dcqcn_run(self.on, self.k);
        }
    }

    fn readout(&self) -> String {
        let r = &self.run;
        format!(
            "With {} the queue reached {} KB, the switch sent {} and the receivers {}, the port delivered {} Gb/s of its 40, and the three flows ended at {} Gb/s.",
            if self.on {
                format!("DCQCN marking from {} KB", self.k)
            } else {
                "PFC alone".to_owned()
            },
            tidy(r.qmax / 1000.0, 0),
            counted(r.pauses as usize, "PAUSE", "PAUSEs"),
            counted(r.cnps as usize, "CNP", "CNPs"),
            tidy(r.delivered, 1),
            r.rates
                .iter()
                .map(|v| tidy(v.last().copied().unwrap_or(0.0), 1))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "dcqcn" => flag(want, self.on),
            "k" => is(want, f64::from(self.k)),
            "pauses" => is(want, f64::from(self.run.pauses)),
            "highest" => flag(
                want,
                self.on
                    && self.run.pauses == 0
                    && (self.k == K_MAX || dcqcn_run(true, self.k + K_STEP).pauses > 0),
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
        // Go-back-N at 200 Gb/s over 10 µs.
        assert!((in_flight(200.0, 10.0) - 250_000.0).abs() < 1e-6);
        assert_eq!(tidy(in_flight(200.0, 10.0) / 4096.0, 0), "61");
        // Lanes.
        assert_eq!(4.0 * lane_gbps("HDR"), 200.0);
        assert_eq!(2.0 * lane_gbps("NDR"), 200.0);
        assert_eq!(2.0 * lane_gbps("HDR"), 100.0);
        assert_eq!(4.0 * lane_gbps("NDR"), 400.0);
        assert_eq!(4.0 * lane_gbps("XDR"), 800.0);
        assert_eq!(4.0 * lane_gbps("EDR"), 100.0);
        assert!((step_wire_s(400.0) - 0.0975).abs() < 1e-12);
        assert_eq!(tidy(step_wire_s(200.0), 3), "0.195");
        assert_eq!(tidy(step_wire_s(100.0), 2), "0.39");
        // The tempting answer, 4.875 taken as gigabits, is outside the
        // tolerance of `ndr`.
        assert_eq!(tidy(4.875 / 400.0, 3), "0.012");
        assert!((4.875 / 400.0 - step_wire_s(400.0)).abs() > 0.0005);
        // Headers.
        assert_eq!(FRAME_HDR + RETH, 78);
        assert_eq!(FRAME_HDR, 62);
        assert_eq!(PER_PACKET, 82);
        assert_eq!(PER_PACKET + RETH, 98);
        assert_eq!(tidy(100.0 * 82.0 / 4178.0, 2), "1.96");
        assert_eq!(tidy(100.0 * 82.0 / 2130.0, 2), "3.85");
        assert_eq!(tidy(100.0 * 82.0 / 1106.0, 2), "7.41");
        assert_eq!(rxe_path_mtu(1500), 1024);
        assert_eq!(rxe_path_mtu(9000), 4096);
        // Pause quanta.
        assert!((quantum_ns(200.0) - 2.56).abs() < 1e-12);
        assert!((longest_pause_us(200.0) - 167.7696).abs() < 1e-9);
        assert_eq!(tidy(longest_pause_us(200.0), 2), "167.77");
        assert_eq!(tidy(longest_pause_us(100.0), 1), "335.5");
        assert_eq!(tidy(longest_pause_us(10.0) / 1000.0, 2), "3.36");
        // A quantum taken as one bit time: 65 535 bits at 200 Gb/s.
        assert_eq!(tidy(longest_pause_us(200.0) / 512.0, 2), "0.33");
        assert!((65_535.0 / 200e9 * 1e6 - longest_pause_us(200.0) / 512.0).abs() < 1e-12);
        assert_eq!(
            grouped(167_770),
            grouped((longest_pause_us(200.0) * 1000.0).round() as u128)
        );
        // 802.1Qbb: 614.4 ns is 120 quanta at 100 Gb/s.
        assert!((614.4 / quantum_ns(100.0) - 120.0).abs() < 1e-9);
        // Headroom, mlx5's formula.
        assert_eq!(xoff(7, 200, 9000), 87_680);
        assert_eq!(64 * xoff(7, 200, 9000), 5_611_520);
        assert_eq!(needed(7, 200, 9000), 97_024);
        // The driver refuses when size < xoff + max_mtu + cell.
        assert_eq!(216 * 124 / 100, 267);
        assert_eq!(xoff(124, 400, 9000), 251_680);
        assert_eq!(needed(124, 400, 9000), 261_024);
        assert_eq!(needed(125, 400, 9000), 262_224);
        assert!(needed(124, 400, 9000) <= BUFFER && needed(125, 400, 9000) > BUFFER);
        assert_eq!(longest_cable(400, 9000, BUFFER), Some(124));
        assert_eq!(longest_cable(200, 9000, BUFFER), Some(389));
        assert_eq!(longest_cable(800, 9000, BUFFER), None);
        assert_eq!(needed(0, 800, 9000), 274_624);
        assert_eq!(longest_cable(800, 1500, BUFFER), Some(4));
        // Headroom alone, the rule of the first version, reached 136 m.
        assert_eq!(xoff(136, 400, 9000), 262_080);
        assert_eq!(xoff(137, 400, 9000), 262_880);
        assert_eq!(fixed_part(800), 240_800);
        assert_eq!(
            fixed_part(400) + cable_part(124, 400) + frames_part(9000),
            xoff(124, 400, 9000)
        );
        // The text's 136 − 124 = 12 m comes from `fabrics()` itself.
        let reach = fabrics()
            .steps
            .iter()
            .find_map(|s| match s {
                Step::Question(q) if q.prompt.contains("driver accepts") => Some(q.explain.clone()),
                _ => None,
            })
            .expect("the reach goal");
        assert!(reach.starts_with("124 m."), "{reach}");
        assert!(reach.contains("reach 136 m") && reach.contains("costs 12 m"));
        assert!(reach.contains("reaches 389 m") && reach.contains("1 500, 4 m does"));
        // DCQCN.
        assert!((cut(40.0, 0.25) - 35.0).abs() < 1e-12);
        assert!((cut(40.0, 1.0) - 20.0).abs() < 1e-12);
        assert!((alpha_up(1.0) - 1.0).abs() < 1e-12);
        assert_eq!(tidy(alpha_up(0.25), 4), "0.2529");
        assert_eq!(tidy((1.0 - G).powi(18), 3), "0.932");
        let mut r = 35.0;
        for _ in 0..5 {
            r = f64::midpoint(40.0, r);
        }
        assert!((r - 39.843_75).abs() < 1e-12);
        assert_eq!(1000 / 55, 18);
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = fabrics();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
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
        assert!(body.ends_with("Next: how thousands of these links are arranged."));
        for s in &lesson.steps {
            let text = match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
            };
            assert!(!text.contains('\u{2014}'), "an em dash: {text}");
        }
    }

    #[test]
    fn a_write_gets_under_two_percent_at_forty_four_kib() {
        assert_eq!(smallest_under(4096), Some(44));
        assert_eq!(smallest_under(2048), None);
        assert_eq!(smallest_under(1024), None);
        assert_eq!(packet_count(44 * 1024, 4096), 11);
        assert_eq!(packet_count(43 * 1024, 4096), 11);
        assert_eq!(overhead(44 * 1024, 4096), 918);
        assert_eq!(tidy(100.0 * share(44 * 1024, 4096), 3), "1.997");
        assert_eq!(tidy(100.0 * share(43 * 1024, 4096), 2), "2.04");
        assert_eq!(tidy(100.0 * share(45 * 1024, 4096), 2), "2.12");
        assert_eq!(always_under_from(4096), Some(194));
        assert!(under(48 * 1024, 4096) && !under(193 * 1024, 4096));
        // The explanation's three clauses. From 44 to 94 KiB only sizes
        // that fill their last packet get under 2%.
        assert_eq!(first_partial_under(4096), Some(95));
        for k in 44..=94 {
            assert_eq!(under(k * 1024, 4096), k % 4 == 0, "{k} KiB");
        }
        // Beyond that a nearly full last packet will do: 95 KiB is 24
        // packets, the last of 3 KiB, 24 × 82 + 16 = 1 984 bytes.
        assert_eq!(packet_count(95 * 1024, 4096), 24);
        assert_eq!(overhead(95 * 1024, 4096), 1984);
        assert_eq!(tidy(100.0 * share(95 * 1024, 4096), 3), "1.999");
        for k in [99, 103, 143, 146, 147] {
            assert!(under(k * 1024, 4096) && k % 4 != 0, "{k} KiB");
        }
        assert!(!under(97 * 1024, 4096) && !under(145 * 1024, 4096));
        // And from 194 KiB every size does.
        assert!((194..=MAX_KIB).all(|k| under(k * 1024, 4096)));
        let wmtu = fabrics()
            .steps
            .iter()
            .find_map(|s| match s {
                Step::Question(q) if q.prompt.contains("smallest message") => {
                    Some(q.explain.clone())
                }
                _ => None,
            })
            .expect("the wmtu goal");
        assert!(wmtu.contains("from 44 to 94 KiB only messages that fill their last packet"));
        assert!(wmtu.contains("from 194 KiB every size does"));
        let mut f = Packets::new(&fig("fab-bytes"));
        let goal = "mtu=4096&smallest=1";
        assert!(!f.reached(goal));
        assert!(f.reached("kib=4&mtu=1024&under=0"));
        assert!(f.readout().contains("4 packets"));
        assert!(f.draw().contains("1 FIRST, 2 MIDDLE, 1 LAST"));
        f.act(&choose("mtu", 2));
        assert!(f.readout().contains("1 packet ("));
        assert!(f.draw().contains("WRITE ONLY"));
        assert!(f.draw().contains("(none here)"));
        f.act(&set("kib", 43.0));
        assert!(!f.reached(goal));
        f.act(&hit("more"));
        assert!(f.reached(goal));
        assert!(f.reached("kib=44&under=1"));
        let draw = f.draw();
        assert!(draw.contains("1.997% overhead: under 2%"));
        assert!(draw.contains("RETH") && draw.contains("ICRC"));
        f.act(&hit("more"));
        assert!(f.reached("kib=45&under=0") && !f.reached(goal));
        f.act(&set("kib", 48.0));
        assert!(f.reached("under=1") && !f.reached(goal));
        f.act(&set("kib", 45.0));
        f.act(&hit("less"));
        assert!(f.reached(goal));
        f.act(&set("kib", 1.0));
        f.act(&hit("less"));
        assert!(f.reached("kib=1"));
    }

    #[test]
    fn pfc_trades_drops_for_a_stalled_flow() {
        // Up to 25% the slow receiver keeps up.
        for load in [10, 15, 20, 25] {
            let r = pfc_run(load, false);
            assert_eq!(r.dropped, [0, 0, 0], "{load}");
        }
        let d30 = pfc_run(30, false);
        assert!(d30.dropped.iter().sum::<u32>() > 0);
        assert_eq!(d30.dropped, [25, 0, 0]);
        assert_eq!(d30.got[2], 200);
        // With PFC: nothing dropped, F3 held up.
        for load in [30, 35, 40, 45, 50] {
            let r = pfc_run(load, true);
            assert_eq!(r.dropped, [0, 0, 0], "{load}");
            assert!(r.pauses[1] > 0);
        }
        let on40 = pfc_run(40, true);
        assert_eq!(on40.got, [100, 99, 136]);
        assert_eq!(on40.paused, [161, 146]);
        assert_eq!(tidy(100.0 * 146.0 / 400.0, 0), "37");
        assert!(on40.got[2] < 180, "F3 got {}", on40.got[2]);
        assert!(on40.paused[1] > 80, "B paused {}", on40.paused[1]);
        assert!(pfc_run(40, false).dropped.iter().sum::<u32>() > 0);
        // R1 never takes more than half the line rate.
        assert!(on40.got[0] + on40.got[1] <= 200);
        let mut f = Pause::new(&fig("fab-pfc").set("load", 20));
        assert!(!f.reached("pfc=0&dropped=1"));
        assert!(f.reached("load=20&pfc=0&dropped=0&stalled=0"));
        f.act(&set("load", 25.0));
        assert!(!f.reached("dropped=1"));
        f.act(&set("load", 30.0));
        assert!(f.reached("pfc=0&dropped=1"));
        assert!(f.draw().contains("dropped"));
        f.act(&set("load", 40.0));
        f.act(&press("pfc"));
        assert!(f.reached("pfc=1&dropped=0&stalled=1&paused=1"));
        assert!(f.draw().contains("F3 is held up"));
        assert!(f.readout().contains("PFC on"));
        let g = Pause::new(&fig("fab-pfc").set("load", 40).set("pfc", 1));
        assert!(g.reached("pfc=1&load=40&stalled=1"));
    }

    #[test]
    fn headroom_reaches_124_metres_at_400() {
        let mut f = Headroom::new(&fig("fab-headroom"));
        let goal = "speed=400&mtu=9000&longest=1";
        assert!(!f.reached(goal));
        assert!(f.reached("len=7&speed=200&mtu=9000&fits=1"));
        let draw = f.draw();
        assert!(draw.contains("97 024") || draw.contains("97\u{202f}024"));
        assert!(draw.contains("margin"));
        assert!(f.readout().contains("87"));
        f.act(&choose("speed", 2));
        // Headroom alone fits at 136 m; the driver's check does not.
        f.act(&set("len", 136.0));
        assert!(f.reached("fits=0"));
        f.act(&set("len", 125.0));
        assert!(f.reached("fits=0"));
        f.act(&hit("less"));
        assert!(f.reached("len=124") && f.reached(goal));
        assert!(f.draw().contains("Fits"));
        f.act(&hit("less"));
        assert!(f.reached("fits=1") && !f.reached(goal));
        f.act(&choose("speed", 3));
        f.act(&set("len", 0.0));
        assert!(f.reached("fits=0"));
        assert!(f.draw().contains("Does not fit"));
        // At 800 Gb/s an MTU of 1 500 lets a short cable fit.
        f.act(&choose("mtu", 0));
        assert!(f.reached("mtu=1500&fits=1"));
        f.act(&set("len", 4.0));
        assert!(f.reached("fits=1&longest=1"));
        f.act(&hit("more"));
        assert!(f.reached("fits=0"));
        f.act(&set("len", 0.0));
        f.act(&hit("less"));
        assert!(f.reached("len=0"));
    }

    #[test]
    fn dcqcn_keeps_pfc_quiet_below_a_threshold() {
        let quiet = highest_quiet_k().expect("some K is quiet");
        // The quiet thresholds are exactly those up to `quiet`.
        for i in 1..=K_MAX / K_STEP {
            let k = i * K_STEP;
            assert_eq!(dcqcn_run(true, k).pauses == 0, k <= quiet, "K {k}");
        }
        assert_eq!(quiet, 85);
        let best = dcqcn_run(true, quiet);
        assert_eq!((best.pauses, best.cnps), (0, 19));
        assert_eq!(tidy(best.qmax / 1000.0, 0), "117");
        assert_eq!(tidy(best.delivered, 1), "38.7");
        assert_eq!(dcqcn_run(true, 90).pauses, 2);
        assert_eq!(tidy(dcqcn_run(true, 5).delivered, 1), "36.2");
        assert_eq!(dcqcn_run(false, 85).pauses, 669);
        let off = dcqcn_run(false, quiet);
        assert!(off.pauses > 100, "PFC alone: {}", off.pauses);
        assert_eq!(off.cnps, 0);
        // Shallow marking loses throughput; the quiet one keeps most.
        let shallow = dcqcn_run(true, K_STEP);
        let best = dcqcn_run(true, quiet);
        assert!(shallow.delivered < best.delivered);
        assert!(best.delivered > 38.0 && best.delivered <= 40.0);
        assert!(best.qmax < 3.0 * D_XOFF);
        let mut f = Dcqcn::new(&fig("fab-dcqcn"));
        let goal = "dcqcn=1&pauses=0&highest=1";
        assert!(!f.reached(goal));
        assert!(f.reached("k=150&dcqcn=1"));
        f.act(&set("k", f64::from(quiet + K_STEP)));
        assert!(!f.reached(goal));
        f.act(&set("k", f64::from(quiet)));
        assert!(f.reached(goal));
        assert!(f.draw().contains("0 PAUSEs"));
        f.act(&set("k", f64::from(quiet - K_STEP)));
        assert!(f.reached("pauses=0") && !f.reached(goal));
        f.act(&press("dcqcn"));
        assert!(f.reached("dcqcn=0") && !f.reached("pauses=0"));
        assert!(f.draw().contains("PFC alone"));
        assert!(f.readout().contains("0 CNPs"));
    }

    #[test]
    fn the_drawings_stay_inside_their_frames() {
        let specs = [
            fig("fab-bytes").set("kib", 1024),
            fig("fab-bytes").set("kib", 1).set("mtu", 4096),
            fig("fab-pfc").set("load", 50),
            fig("fab-pfc").set("load", 50).set("pfc", 1),
            fig("fab-headroom").set("len", 1000).set("speed", 800),
            fig("fab-headroom")
                .set("len", 0)
                .set("speed", 100)
                .set("mtu", 1500),
            fig("fab-dcqcn").set("k", 5),
            fig("fab-dcqcn").set("dcqcn", 0),
        ];
        for spec in specs {
            let f = figure(&spec).expect("a figure");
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
