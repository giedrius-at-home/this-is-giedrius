//! Lesson 1: frames, packets, segments: the layers with real bytes.
//!
//! Its figures: one TCP segment carrying `GET /` as a whole Ethernet
//! frame, built field by field, with both checksums and a receiver's
//! verdict; the Internet checksum added word by word with its carries
//! folded in; the same 100 bytes of data wrapped layer by layer, with a
//! VLAN tag and a VXLAN tunnel; and a port's frames a second and goodput
//! by line rate, MTU and the data in each frame.
//!
//! Facts are from RFC 768, 791, 1071, 1191, 2018, 2474, 3168, 5737,
//! 9542, 7323, 7348, 8200, 8201 and 9293, IANA's EtherType registry (as
//! updated on 3 November 2024) and the Linux source at tag v7.0
//! (`net/ipv4/ip_input.c`, `drivers/net/loopback.c`). The sizes of
//! Ethernet's preamble, gap, minimum frame and FCS are IEEE 802.3's,
//! whose text was not read. The frame's bytes were also built by a
//! Python script on this machine, and the tests hold the model to them.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![frames()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "frame-build" => Box::new(Build::new(spec)),
        "frame-sum" => Box::new(Sum::new(spec)),
        "frame-wrap" => Box::new(Wrap::new(spec)),
        "frame-rate" => Box::new(Rate::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn frames() -> Lesson {
    Lesson::new(
        "networks",
        "frames",
        "Frames, packets, segments: the layers with real bytes",
        25,
    )
    .summary("Read an Ethernet, IPv4, IPv6, TCP or UDP header byte by byte, compute an Internet checksum by hand, and predict what headers, tunnels and the MTU cost in bytes, frames a second and goodput.")
    .text(
        r#"
In *Fluent Linux* ("Addresses, routes and sockets") you opened sockets and sent bytes through them. This lesson opens what the kernel makes of those bytes.

A **layer**, concretely, is code that takes the bytes handed down from above, puts its own **header** in front of them, and hands the result down. TCP puts 20 to 60 bytes in front of your data, and the result is a **segment**. IP puts 20 bytes (IPv4) or 40 (IPv6) in front of the segment: a **packet**. Ethernet puts 14 bytes in front and 4 behind: a **frame**. The receiver peels them off in the opposite order, and each layer reads its own header to decide who gets the rest: Ethernet's type field says "IP", IP's protocol field says "TCP", TCP's port says which socket.

Here is one whole frame: your laptop sending the five bytes `GET /` to a web server on the same switch, over a TCP connection that is already open. A Python script on this machine built it field by field from the RFCs with the `struct` module and computed both checksums. Nothing was captured (this server allows no capture), and the addresses are from the ranges reserved for documentation, RFC 9542 (which replaced RFC 7042) for the MAC addresses and RFC 5737 for the IP addresses:

```
0000  00 00 5e 00 53 02 00 00 5e 00 53 01 08 00 45 00
0010  00 39 1c 46 40 00 40 06 9a 5a c0 00 02 0a c0 00
0020  02 14 c7 38 00 50 6b 8b 45 67 32 7b 23 c6 80 18
0030  01 f6 84 e4 00 00 01 01 08 0a 00 12 d6 87 00 09
0040  fb f1 47 45 54 20 2f
```

71 bytes as the kernel hands them to the network card: 14 of Ethernet, 20 of IPv4, 32 of TCP and 5 of yours, the last five (`47 45 54 20 2f` is `GET /` in ASCII). The card adds the 4-byte FCS, 75 in all. By the end of the lesson you can read every one of them.
"#,
    )
    .text(
        r#"
**Ethernet II** is the framing that carries IP on nearly every wired network. Its layout (the sizes are IEEE 802.3's; the standard's own text was not read for this lesson):

- bytes 0 to 5, the **destination MAC address**; 6 to 11, the **source**;
- bytes 12 and 13, the **EtherType**: what the payload is. From IANA's registry: `0x0800` IPv4, `0x86DD` IPv6, `0x0806` ARP, and `0x8100` a VLAN tag (the "Customer VLAN Tag Type");
- the payload, 46 to 1 500 bytes; a shorter one is padded with zeros to 46;
- the last 4 bytes, the **frame check sequence** (FCS): a CRC-32 over the frame that the sending network card computes and the receiving card checks and strips.

So a frame is 64 to 1 518 bytes. The wire carries more that software never sees: 7 bytes of **preamble** and a 1-byte **start frame delimiter** before each frame, and an idle **interframe gap** of at least 12 bytes' time after it. A 64-byte frame occupies 84 bytes of line time; a full one, 1 538.

Every multi-byte field in every header of this lesson is **big-endian**, "network byte order", as *How bits move* ("Hex, bytes and what memory looks like") put it. The laptop's port 51 000 is `c7 38` on the wire, while its little-endian processor keeps the same number in memory as `38 c7`. That is why Rust has `u16::to_be_bytes` and C has `htons`.
"#,
    )
    .choice(
        "tagged",
        "A frame's bytes 12 and 13 are `81 00`. What do its bytes 16 and 17 hold?",
        &[
            "The EtherType of what the frame carries, such as `08 00` for IPv4",
            "The first two bytes of the IPv4 header",
            "The VLAN id",
            "The length of the frame",
        ],
        0,
        "`0x8100` in the EtherType's place means a **VLAN tag** (IEEE 802.1Q) follows: those two bytes and two more, bytes 14 and 15, which hold a 3-bit priority, a 1-bit flag and the 12-bit **VLAN id** (so at most 4 094 usable VLANs on one network). The tag is pushed in between the source address and the real EtherType, which moves to bytes 16 and 17, and the IP header starts at byte 18 instead of 14.
\nThe VLAN id is the tempting answer, but it sits in bytes 14 and 15. A tagged frame can be 1 522 bytes, 4 more than an untagged one. Switches add and remove tags at the edge of a network, so the frame your laptop sends is usually untagged and the one between two switches often is not.",
    )
    .hint("The tag is 4 bytes, and its first two are the `81 00` you see. What did they push out of bytes 12 and 13?")
    .text(
        r#"
The **IPv4 header** (RFC 791 section 3.1) is 20 bytes without options. Offsets from its first byte, which is byte 14 of the frame:

- 0: **version** (4 bits, `4`) and **IHL** (4 bits), the header's length in 32-bit words. The minimum is 5, 20 bytes; the most, 15, is 60. Together: `45`.
- 1: the old type-of-service byte, now six bits of **DSCP**, a class for the routers' queues (RFC 2474 section 3; `000000` is the default, section 4.1), and two of **ECN** (RFC 3168 section 5: `00` not ECN-capable, `01` and `10` capable, `11` congestion experienced).
- 2: **total length**, header and data, in bytes, so at most 65 535.
- 4: **identification**; 6: three **flags** (a reserved bit, DF "don't fragment" and MF "more fragments") and the 13-bit **fragment offset**, counted in 8-byte units. They matter only when a packet is cut up, the last part of this lesson.
- 8: **TTL**. Each router that forwards the packet decreases it, and at zero the packet is destroyed. `/proc/sys/net/ipv4/ip_default_ttl` on this machine says 64.
- 9: **protocol**, what the payload is: 6 TCP, 17 UDP.
- 10: **header checksum**, over the header only.
- 12 and 16: the **source** and **destination address**, 4 bytes each.

In the frame: `45 00 00 39`, version 4, 20 bytes, DSCP and ECN 0, total length `0x39` = 57 (20 + 32 + 5); `1c 46 40 00`, identification `0x1c46`, DF set, offset 0; `40 06 9a 5a`, TTL 64, TCP, checksum `0x9a5a`; then `c0 00 02 0a`, 192.0.2.10, and `c0 00 02 14`, 192.0.2.20.
"#,
    )
    .text(
        r#"
The **TCP header** (RFC 9293 section 3.1) is 20 bytes plus options. Offsets from its first byte, byte 34 of the frame:

- 0 and 2: **source** and **destination port**.
- 4: **sequence number**, the number of this segment's first data byte in the stream; 8: **acknowledgement number**, the next byte the sender expects from the other side. The next lesson lives in these two.
- 12: **data offset**, 4 bits, the header's length in 32-bit words ("where the data begins"), then 4 reserved bits; at 13, eight **control bits**: CWR, ECE, URG, ACK, PSH, RST, SYN, FIN. `18` is ACK and PSH.
- 14: **window**, how many more bytes the receiver will take, an unsigned 16-bit number; 16: **checksum**; 18: **urgent pointer**, which almost nothing uses.
- 20: **options**, each a kind byte, then (except kinds 0 and 1) a length byte and its data: 0 end of the list; 1 no-operation, used as padding; 2 **MSS**, length 4, sent only with SYN (RFC 9293 section 3.2); 3 **window scale**, length 3, a shift of at most 14 applied to every window except in the SYNs, so up to 1 GiB (RFC 7323 section 2); 4 **SACK permitted**, length 2, only with SYN (RFC 2018); 8 **timestamps**, length 10, two 4-byte clock values (RFC 7323 section 3).

In the frame: `c7 38 00 50`, port 51 000 to port 80; data offset `80`, 8 words, so 32 bytes of header; then `01 01 08 0a` and eight bytes, two no-ops and a timestamps option, 12 bytes in the layout RFC 7323 recommends in its appendix A. Linux offers it in every SYN when `/proc/sys/net/ipv4/tcp_timestamps` is 1, as it is here (1 also means a random clock offset per connection), and once both ends have agreed, it is on every segment.

**UDP** (RFC 768) is four 2-byte fields and nothing else: source port, destination port, length (of header and data, at least 8), checksum.
"#,
    )
    .figure(
        fig("frame-build"),
        "The frame above, as rows of 16 bytes: Ethernet, IPv4, TCP, your data, and the FCS the network card adds. Press a field to read its name, its place, its value and where it is defined; **−1** and **+1** change it, and every length and both checksums are computed again, unless **Keep the old checksums** holds them as they were. **Timestamps option** takes the 12 bytes of options out or puts them back. (Without it the server here still delivers, as Linux v7.0 does; RFC 7323 says a receiver SHOULD drop a segment that lacks the option once both ends agreed to it.) The control bits, the IP flags and the timestamp values are fixed: one press would turn the segment into a reset, a fragment or one that the timestamp check (PAWS) may refuse, which this model does not follow. The last line is what the server (192.0.2.20, port 80, with this one connection open, expecting this sequence number and having sent everything up to this acknowledgement number) does with the frame. Ports, numbers and the window are the model's choices.",
    )
    .goal(
        "badip",
        "Make a frame that the server's IP layer drops for a bad header checksum, although its TCP checksum is still right.",
        fig("frame-build"),
        "drop=ip&tcpok=1",
        "Switch on **Keep the old checksums**, select the TTL and press **−1**. The TTL is now 63, the header checksum still says `0x9a5a`, and the header's words with it sum to `0xfeff` instead of `0xffff`: IP drops the packet. Linux v7.0 does it in `ip_rcv_core` and counts it twice, as `InCsumErrors` (in `/proc/net/netstat`) and `InHdrErrors` (in `/proc/net/snmp`).
\nThe TCP checksum is still right because the TTL is not among what it covers: TCP's sum takes in its own header, the data and a **pseudo-header** of the two addresses, the protocol and the length, but not the TTL, the identification or DSCP. That is exactly why every router can decrease the TTL and then fix only the header checksum, which RFC 791 says is \"recomputed and verified at each point\" the header is processed.
\nIf you changed the destination address instead, both checksums break: the address is in the pseudo-header too. A packet whose address was rewritten on the way (by NAT, in your home router) needs its TCP checksum patched as well.",
    )
    .hint("Which IP field changes at every router anyway? Change it with the old checksums kept.")
    .number(
        "offset",
        "A frame carries a VLAN tag, and its IPv4 header has an IHL of 6 (one 4-byte option). At which byte of the frame, counting from 0, does the TCP window field begin?",
        56.0,
        "",
        "Ethernet with the tag is 14 + 4 = 18 bytes. An IHL of 6 is 6 × 4 = 24 bytes of IP header. The window is at offset 14 of the TCP header. 18 + 24 + 14 = 56.
\nThis is what a parser does: no field has a fixed place in the frame, only in its own header, and each header says (in IHL, in the data offset, in the EtherType) where the next begins. In the untagged frame of the figure without IP options it is 14 + 20 + 14 = 48, `01 f6` there.",
    )
    .hint("Add up the headers in front of TCP, each in bytes, then the window's offset inside the TCP header.")
    .text(
        r#"
The **Internet checksum** (RFC 1071) is the same in IP, TCP and UDP. To make it:

1. Take the bytes as 16-bit big-endian words; an odd last byte gets a zero byte after it.
2. Add them up with an **end-around carry**: whenever the sum overflows 16 bits, the carry is taken off the top and added back at the bottom. This is **ones'-complement** addition.
3. Invert every bit of the result, and write that into the checksum field, which was zero while you summed.

The receiver adds up the same words *with* the checksum in them. A word and its inversion sum to `ffff`, so an undamaged header sums to `ffff`, "all 1 bits", and the check passes; anything else fails. RFC 1071's own example sums `00 01 f2 03 f4 f5 f6 f7`: 0x0001 + 0xf203 + 0xf4f5 + 0xf6f7 = 0x2ddf0, and folding the carry, 0xddf0 + 0x2 = **0xddf2**.

As Python, as it ran on this machine:

```python
def checksum(data: bytes) -> int:
    if len(data) % 2:
        data += b"\0"
    s = sum(int.from_bytes(data[i:i + 2], "big") for i in range(0, len(data), 2))
    while s >> 16:
        s = (s & 0xFFFF) + (s >> 16)
    return ~s & 0xFFFF
```

TCP and UDP add a **pseudo-header** under their sum, never sent: over IPv4, the source and destination addresses, a zero byte, the protocol and the segment's length, 12 bytes (RFC 9293 section 3.1; RFC 768). It binds the segment to the addresses it was meant for, so a segment delivered to the wrong host fails its check.
"#,
    )
    .figure(
        fig("frame-sum"),
        "The IPv4 header of the frame as ten 16-bit words, with its checksum word set to `0000` as a sender sets it before summing. **Add the next word** adds one at a time; a sum past 16 bits shows its carry folded back in. Press a hex digit to raise it by one (or lower it, by the switch below), to change a word.",
    )
    .goal(
        "ffff",
        "Change exactly one word so that the ten words sum to `ffff`, and add every word to see it.",
        fig("frame-sum"),
        "sum=ffff&changed=1",
        "With the checksum word at `0000` the ten words sum to `0x65a5`. Put its inversion, `0x9a5a`, in the checksum word, and the sum is `0x65a5` + `0x9a5a` = `0xffff`. That is all a checksum is: the one word that brings the sum to all ones. `0x9a5a` is what the frame carries.
\nAny other single word would have done as well: raising the identification from `0x1c46` by `0x9a5a` (to `0xb6a0`) gives the same sum, because ones'-complement addition does not care which word carries the difference. That is the weakness the next steps look at.",
    )
    .hint("What must be added to `0x65a5` to make `0xffff`? Each hex digit of it is 15 minus the digit of `65a5`.")
    .word(
        "rfc1071",
        "RFC 1071's example bytes, `00 01 f2 03 f4 f5 f6 f7`, sum to `ddf2`. What checksum would a sender write for them, in hex?",
        &["220d", "0x220d"],
        "Invert every bit of `ddf2`: d (1101) becomes 2 (0010), f becomes 0, 2 becomes d. `220d`.
\nCheck it the receiver's way: `ddf2` + `220d` = `ffff`. Inverting is the same as subtracting each hex digit from f, so you can do it in your head. The sum itself, `ddf2`, is never sent: the tempting mistake is to write the sum rather than its inversion, and then an undamaged packet would sum to `bbe5`, not `ffff`.",
    )
    .with(fig("frame-sum").set("start", "rfc1071"))
    .hint("A checksum is the sum with every bit inverted: 15 minus each hex digit.")
    .text(
        r#"
What does a 16-bit sum catch? Any single damaged bit, and any damage confined to one 16-bit word, except a word of `0000` turned into `ffff` or back. What does it miss? Anything that leaves the sum the same:

- two 16-bit words swapped (addition does not care about order: RFC 1071 says so in its section 2, "the sum can be done in any order");
- one word raised by some amount and another lowered by the same;
- a word of `0000` turned into `ffff` (in ones'-complement arithmetic both are zero).

The Ethernet FCS is a CRC-32, which catches every burst of damage up to 32 bits long and does care about order. Then why have the weak sum at all? Because the FCS protects one hop. Each router, and most switches, check the frame and build a new one with a new FCS; damage done *inside* a switch or router, or in a host's memory, gets a fresh, correct CRC. The TCP checksum is the only one that goes from the sending socket to the receiving one. It is the same idea as the CRC-32 of each record in *Streaming and logs* ("Build and break a log"): a check made by the writer and verified by the final reader.

Two more facts about real machines. A network card usually computes the TCP checksum itself (**checksum offload**). And on loopback nobody computes it at all: `ethtool -k lo` here reports `tx-checksumming: on` and `rx-checksumming: on [fixed]`, and the loopback driver's own history, in its source, reads "Don't bother computing the checksums on packets received on the loopback interface".
"#,
    )
    .goal(
        "silent",
        "Change the data of the frame so that its TCP checksum comes out exactly the same as for `GET /`, so the server cannot tell from the checksum.",
        fig("frame-build").set("field", "p0"),
        "silent=1",
        "Two ways, among others. Raise data byte 0 by one (`G` to `H`) and lower data byte 2 by one (`T` to `S`): `HES /`. Both bytes are the high byte of a 16-bit word, so one word rises by 0x100 and another falls by 0x100, and the sum is unchanged. Or swap the first two words, `GE` and `T ` (the space), to get `T GE/`: the same words in another order. Either way the TCP checksum stays `0x84e4`.
\nRaising byte 0 and lowering byte 1 does *not* work: one is a word's high byte and the other a low byte, so the word changes by 0x100 − 1. A real error that slips through this way needs two damages that happen to cancel, which random noise rarely produces, while a fault that swaps whole words (a bad buffer copy) produces them every time.",
    )
    .hint("Data byte 0 and data byte 2 are each the high byte of a 16-bit word. What happens to the sum if one goes up by one and the other down by one?")
    .text(
        r#"
The **IPv6 header** (RFC 8200 section 3) is always 40 bytes: version (4 bits, `6`), **traffic class** (8 bits, the same DSCP and ECN), **flow label** (20 bits), **payload length** (16 bits, everything after these 40 bytes), **next header** (8 bits, 6 or 17 as in IPv4's protocol field), **hop limit** (8 bits, IPv4's TTL), and the two 16-byte addresses. There is no header checksum, so a router that decreases the hop limit has nothing to fix up. Options went into **extension headers** (hop-by-hop, routing, fragment, destination options, and the two of IPsec), each naming the next in a chain. TCP's and UDP's pseudo-header grows to 40 bytes (section 8.1), and since the IP header no longer checks itself, "the UDP checksum is not optional" by default (tunnels may be exempted, RFC 6936); over IPv4 a UDP checksum of zero means "none was computed" (RFC 768).

The **MTU** is the largest IP packet a link carries: 1 500 bytes on standard Ethernet. The **MSS** is the largest TCP payload, announced in the SYN; RFC 9293 section 3.7.1: it "should be equal to the effective MTU minus the fixed IP and TCP headers". Over IPv4 that is 1 500 − 20 − 20 = **1 460**. With timestamps on every segment, 12 of those bytes are options, so each full segment carries **1 448** bytes of data; over IPv6, 1 440 and 1 428. **Jumbo frames**, usually an MTU of 9 000, are not in the Ethernet standard: every card and switch on the path must be set to them. The network interface of this server, a cloud virtual machine, has an MTU of 9 000 (`/sys/class/net/enp0s6/mtu`).
"#,
    )
    .text(
        r#"
Loopback, where much of this course's experiments run, has an MTU of 65 536 here:

```
$ ip link show lo
1: lo: <LOOPBACK,UP,LOWER_UP> mtu 65536 qdisc noqueue state UNKNOWN mode DEFAULT group default qlen 1000
    link/loopback 00:00:00:00:00:00 brd 00:00:00:00:00:00
```

Linux's loopback device (v7.0, `drivers/net/loopback.c`) declares a 14-byte Ethernet header (`hard_header_len = ETH_HLEN`, `eth_header_ops`), so every packet on lo gets one, built by `eth_header` with both addresses zero and type `0x0800`, which the driver reads back off with `eth_type_trans`; no preamble, gap or FCS exists because nothing reaches a wire. An IP packet cannot exceed 65 535 bytes, its total length's limit, and `ss -tin` on a connection a Python script opened over 127.0.0.1 here shows it (line shortened):

```
cubic wscale:10,10 rto:201 rtt:0.046/0.025 mss:32768 pmtu:65535 rcvmss:536 advmss:65483 cwnd:10 bytes_sent:5 …
```

`advmss:65483` is 65 535 − 20 − 20 − 12. The SYN announced 65 495 (65 535 − 40, as RFC 9293 says, without options); once both ends had agreed on timestamps, Linux took their 12 bytes off, the same arithmetic as 1 448. (The `mss` it sends with, 32 768, is lower for reasons of the kernel's own, not explained here.) Numbers you measure on loopback are therefore not numbers for Ethernet.

Headers also nest. A **VLAN tag** adds 4 bytes. A **VXLAN** tunnel (RFC 7348, an Informational RFC), which many cloud and Kubernetes networks use to give each tenant or pod network its own flat layer 2, wraps the whole inner frame, without its FCS, in an 8-byte VXLAN header (with a 24-bit network id), a UDP header (destination port 4789), an outer IPv4 header and an outer Ethernet header: 8 + 8 + 20 + 14 = **50** bytes more. RoCEv2, the RDMA of lesson five, is the same trick: InfiniBand's transport headers carried inside UDP.
"#,
    )
    .figure(
        fig("frame-wrap"),
        "The same 100 bytes of data wrapped layer by layer, from your data at the top to the time it takes on the wire at the bottom. Each row puts a header in front (and the FCS or the gap behind) of what the row above gave it. Pick IPv4 or IPv6 and TCP (with the 12 bytes of timestamps) or UDP; add a VLAN tag on the wire or a VXLAN tunnel (over IPv4). Below: the share of line time that is data, for these 100 bytes and for full frames on a physical network with an MTU of 1 500.",
    )
    .goal(
        "worst",
        "Find the combination that wraps the 100 bytes in the most overhead.",
        fig("frame-wrap"),
        "worst=1",
        "IPv6, TCP, a VLAN tag and VXLAN: 100 bytes of data take 264 bytes of line time, so only 37.9 % of the line carries data. TCP with timestamps 32, IPv6 40, the inner Ethernet header 14, VXLAN 8, UDP 8, outer IPv4 20, Ethernet with the tag 18, FCS 4, preamble and gap 20: 164 bytes of overhead.
\nFor small messages, overhead dominates: plain TCP over IPv4 is already 90 bytes for every 100. For full frames it hardly matters: the same worst stack still carries 1 378 bytes of data in 1 542 bytes of line time, 89.4 %. Small messages (a key-value lookup, an acknowledgement, a remote procedure call) are where headers cost; bulk transfers like gradients are where they do not.",
    )
    .hint("Each pick has a larger and a smaller side. Take the larger side of every one, and watch the line-time row.")
    .number(
        "vxlan",
        "Two Kubernetes pods talk over VXLAN on a physical network whose MTU is 1 500. How many bytes of data can one TCP segment between them carry over IPv4, with timestamps on, without being fragmented?",
        1398.0,
        "bytes",
        "The outer IP packet may be 1 500 bytes. VXLAN takes 50 of them: outer IPv4 20, UDP 8, VXLAN 8, and the inner Ethernet header 14. So the inner IP packet may be at most 1 450 bytes, which is the MTU the pods' interfaces must be given. Take the inner IPv4 header (20) and TCP with timestamps (32): 1 450 − 52 = 1 398.
\nThe tempting answer is 1 448, the figure without the tunnel. A pod whose interface says 1 500 sends 1 500-byte packets that grow to 1 550 inside the tunnel; RFC 7348 section 4.3 says the tunnel endpoints \"MUST NOT fragment VXLAN packets\", so they are dropped or fragmented further on. The usual fix is the one above: an inner MTU of 1 450, or a physical MTU of 1 550 or more, which a 9 000 network gives with room to spare.",
    )
    .hint("Start from 1 500 and take off everything VXLAN puts around the inner IP packet, then the inner IP and TCP headers.")
    .text(
        r#"
Now what the wire costs. A full frame of TCP over IPv4 with timestamps occupies 1 538 bytes of line time (8 of preamble, 14 of header, 1 500 of packet, 4 of FCS, 12 of gap) and carries 1 448 bytes of data: at most 1 448 / 1 538 = **94.1 %** of the line rate reaches your program, before any loss or acknowledgement.

The smallest frame is 64 bytes, 84 with preamble and gap. A 10 Gb/s port sends at most 10¹⁰ / (84 × 8) = **14 880 952** such frames a second, one every 67.2 ns: the number a switch's datasheet means by "line rate at 64 bytes".

The running example of this course: one step of a data-parallel job, a ring all-reduce of 2.6 GB of bf16 gradients across 16 nodes, which sends 2 × 15 / 16 × 2.6 = 4.875 GB from every node (*Distributed training*, "All-reduce and the network under it"). Over a 200 Gb/s link, that is 0.195 s of pure wire time; in full TCP frames at an MTU of 1 500, 4.875 GB × 1 538 / 1 448 over 200 Gb/s is about 0.207 s. And at 200 Gb/s, full 1 538-byte frames come at 16 254 876 a second. Each one is a packet some piece of software or hardware has to handle.
"#,
    )
    .figure(
        fig("frame-rate"),
        "One port's traffic of full TCP segments over IPv4 with timestamps (or smaller ones, by the third pick). The bar is one frame's line time to scale, preamble and gap included; below, frames a second, the data rate that reaches the program, and frames a second on a log scale against a mark at 1.5 million. Pick a line rate and slide the MTU.",
    )
    .goal(
        "fewer",
        "Bring a 100 Gb/s port carrying full segments under 1.5 million frames a second.",
        fig("frame-rate"),
        "rate=100&full=1&under=1",
        "At 100 Gb/s and an MTU of 1 500, a port carries 8 127 438 frames a second. Each full frame takes MTU + 38 bytes of line time, so fewer than 1.5 million a second needs MTU + 38 > 10¹¹ / (8 × 1 500 000) = 8 333.3, an MTU of at least 8 296. The usual jumbo setting of 9 000 gives 1 383 049 frames a second and 99.0 % of the line as data.
\nWhy count frames at all? Because the bytes are not what costs a receiver: each frame is an interrupt or a poll, a buffer, a pass through the IP and TCP code. About six times fewer frames means about six times less of that work for the same data, which is why clusters run jumbo frames and why the next lessons look at what the kernel does for each one, and how RDMA does without it.",
    )
    .hint("A full frame's line time is the MTU plus 38 bytes. Slide the MTU up and watch the frame count against the mark.")
    .about(
        "perstep",
        "One training step sends 4.875 GB (4 875 000 000 bytes) from each node in full TCP segments over IPv4, with timestamps, at an MTU of 1 500. How many frames is that, per node per step?",
        3_366_713.0,
        2000.0,
        "frames",
        "Each full segment carries 1 448 bytes of data: 4 875 000 000 / 1 448 = 3 366 712.7, so 3 366 713 frames, the last one not full. At an MTU of 9 000 each carries 8 948 bytes, and the step takes 544 815 frames, six times fewer.
\nThe tempting divisor is 1 500, the MTU, which gives 3 250 000: but 52 bytes of every packet are IP and TCP headers, not your data. And 1 460 is right only without timestamps, which Linux sends by default.",
    )
    .hint("How many bytes of data does one full segment carry? 1 500 less the IPv4 header, the TCP header and its 12 bytes of timestamps.")
    .text(
        r#"
What if a packet is larger than a link on its path? IPv4 lets a router **fragment** it: cut the payload into pieces whose sizes are multiples of 8 bytes, each with a copy of the header, the same identification, its offset in 8-byte units, and MF set on all but the last. Only the destination puts them back together, and if one fragment is lost, the whole packet is lost: TCP must resend all of it, and the receiver holds the other pieces in memory meanwhile. Nobody wants that, so TCP avoids it. It sets DF on every packet and uses **path MTU discovery** (RFC 1191): a router that would have to fragment drops the packet instead and sends back an ICMP message "fragmentation needed and DF set" with the next hop's MTU, and the sender lowers its packet size. `/proc/sys/net/ipv4/ip_no_pmtu_disc` is 0 on this machine, so it is on, and the frame of the figure has DF set (`40 00`). IPv6 went further: routers never fragment, "fragmentation in IPv6 is performed only by source nodes" (RFC 8200 section 4.5), every link must carry at least 1 280 bytes (section 5), and RFC 8201 does the discovery with ICMPv6 "Packet Too Big". Both depend on those ICMP messages getting back: a firewall that drops them leaves a connection that opens and then stalls on its first full-sized segment.
"#,
    )
    .text(
        "**What you can do now**

- Say what each layer adds, and read an Ethernet, IPv4, IPv6, TCP or UDP header field by field, with each field's offset.
- Find any field's byte in a frame with VLAN tags and IP options.
- Compute an Internet checksum by hand, check one, and say what it misses that a CRC catches.
- Get the MSS from the MTU, with and without timestamps, inside a VXLAN tunnel and without.
- Compute a frame's line time, the frames a second of a port, and the share of the line that is data.
- Say why TCP avoids fragmentation, and how path MTU discovery works.

Next: what TCP does with these segments.",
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

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A count with thin spaces between its thousands.
fn num(n: u64) -> String {
    grouped(u128::from(n))
}

/// `sum` + `word` in ones'-complement arithmetic: a carry out of 16 bits
/// is added back at the bottom (RFC 1071).
fn add_folded(sum: u32, word: u32) -> u32 {
    let raw = sum + word;
    (raw & 0xffff) + (raw >> 16)
}

/// The ones'-complement sum of `data` as big-endian 16-bit words, an odd
/// last byte padded with zero.
#[allow(clippy::cast_possible_truncation)]
fn ones_sum(data: &[u8]) -> u16 {
    let mut sum = 0;
    for pair in data.chunks(2) {
        let word = (u32::from(pair[0]) << 8) | pair.get(1).map_or(0, |b| u32::from(*b));
        sum = add_folded(sum, word);
    }
    sum as u16
}

/// The Internet checksum of `data`: its sum, inverted.
fn checksum(data: &[u8]) -> u16 {
    !ones_sum(data)
}

// One TCP segment carrying "GET /", as a whole frame.

const SERVER_MAC: u64 = 0x0000_5e00_5302;
const LAPTOP_MAC: u64 = 0x0000_5e00_5301;
/// 192.0.2.10 and 192.0.2.20, from RFC 5737's TEST-NET-1.
const LAPTOP_IP: u32 = 0xc000_020a;
const SERVER_IP: u32 = 0xc000_0214;
const LAPTOP_PORT: u16 = 51_000;
const SERVER_PORT: u16 = 80;
/// The sequence number the server expects next on the connection.
const SEQ: u32 = 0x6b8b_4567;
const GET: &[u8] = b"GET /";
/// The window scale the connection agreed in its SYNs (the model's).
const SCALE: u32 = 7;
/// What the server has sent up to: its SND.UNA and SND.NXT, both.
const ACK: u32 = 0x327b_23c6;
/// The server's receive window, and the largest window it has been
/// offered: 502 × 2⁷ (the model's).
const WINDOW: u32 = 502 << SCALE;

/// Every field of the segment that is not computed from the others.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Packet {
    dmac: u64,
    smac: u64,
    ethertype: u16,
    tos: u8,
    ident: u16,
    frag: u16,
    ttl: u8,
    proto: u8,
    sip: u32,
    dip: u32,
    sport: u16,
    dport: u16,
    seq: u32,
    ack: u32,
    flags: u8,
    window: u16,
    urgent: u16,
    stamps: bool,
    tsval: u32,
    tsecr: u32,
    data: Vec<u8>,
}

impl Packet {
    fn get() -> Self {
        Self {
            dmac: SERVER_MAC,
            smac: LAPTOP_MAC,
            ethertype: 0x0800,
            tos: 0,
            ident: 0x1c46,
            frag: 0x4000,
            ttl: 64,
            proto: 6,
            sip: LAPTOP_IP,
            dip: SERVER_IP,
            sport: LAPTOP_PORT,
            dport: SERVER_PORT,
            seq: SEQ,
            ack: ACK,
            flags: 0x18,
            window: 502,
            urgent: 0,
            stamps: true,
            tsval: 0x0012_d687,
            tsecr: 0x0009_fbf1,
            data: GET.to_vec(),
        }
    }

    fn tcp_header_len(&self) -> usize {
        if self.stamps { 32 } else { 20 }
    }

    fn tcp_len(&self) -> usize {
        self.tcp_header_len() + self.data.len()
    }

    fn ip_len(&self) -> usize {
        20 + self.tcp_len()
    }

    /// The TCP segment, with `sum` in its checksum field.
    #[allow(clippy::cast_possible_truncation)]
    fn tcp(&self, sum: u16) -> Vec<u8> {
        let mut t = Vec::with_capacity(self.tcp_len());
        t.extend(self.sport.to_be_bytes());
        t.extend(self.dport.to_be_bytes());
        t.extend(self.seq.to_be_bytes());
        t.extend(self.ack.to_be_bytes());
        t.push(((self.tcp_header_len() / 4) as u8) << 4);
        t.push(self.flags);
        t.extend(self.window.to_be_bytes());
        t.extend(sum.to_be_bytes());
        t.extend(self.urgent.to_be_bytes());
        if self.stamps {
            t.extend([1, 1, 8, 10]);
            t.extend(self.tsval.to_be_bytes());
            t.extend(self.tsecr.to_be_bytes());
        }
        t.extend(&self.data);
        t
    }

    /// The IPv4 pseudo-header TCP sums under its segment.
    #[allow(clippy::cast_possible_truncation)]
    fn pseudo(&self) -> Vec<u8> {
        let mut p = Vec::with_capacity(12);
        p.extend(self.sip.to_be_bytes());
        p.extend(self.dip.to_be_bytes());
        p.extend([0, 6]);
        p.extend((self.tcp_len() as u16).to_be_bytes());
        p
    }

    /// The right TCP checksum for the segment as it is.
    fn tcp_sum(&self) -> u16 {
        let mut d = self.pseudo();
        d.extend(self.tcp(0));
        checksum(&d)
    }

    /// Whether a receiver's check passes with `written` in the field.
    fn tcp_ok(&self, written: u16) -> bool {
        let mut d = self.pseudo();
        d.extend(self.tcp(written));
        ones_sum(&d) == 0xffff
    }

    /// The IPv4 header, with `sum` in its checksum field.
    #[allow(clippy::cast_possible_truncation)]
    fn ip(&self, sum: u16) -> Vec<u8> {
        let mut h = Vec::with_capacity(20);
        h.extend([0x45, self.tos]);
        h.extend((self.ip_len() as u16).to_be_bytes());
        h.extend(self.ident.to_be_bytes());
        h.extend(self.frag.to_be_bytes());
        h.extend([self.ttl, self.proto]);
        h.extend(sum.to_be_bytes());
        h.extend(self.sip.to_be_bytes());
        h.extend(self.dip.to_be_bytes());
        h
    }

    fn ip_sum(&self) -> u16 {
        checksum(&self.ip(0))
    }

    fn ip_ok(&self, written: u16) -> bool {
        ones_sum(&self.ip(written)) == 0xffff
    }

    /// The frame as software hands it to the card: no padding, no FCS.
    fn frame(&self, ip_sum: u16, tcp_sum: u16) -> Vec<u8> {
        let mut f = Vec::with_capacity(14 + self.ip_len());
        f.extend(&self.dmac.to_be_bytes()[2..]);
        f.extend(&self.smac.to_be_bytes()[2..]);
        f.extend(self.ethertype.to_be_bytes());
        f.extend(self.ip(ip_sum));
        f.extend(self.tcp(tcp_sum));
        f
    }
}

/// Which header a run of bytes belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Eth,
    Ip,
    Tcp,
    Data,
    Card,
}

impl Layer {
    fn class(self) -> &'static str {
        match self {
            Self::Eth => "lf-c1",
            Self::Ip => "lf-c2",
            Self::Tcp => "lf-c3",
            Self::Data => "lf-c4",
            Self::Card => "lf-soft",
        }
    }

    fn header(self) -> &'static str {
        match self {
            Self::Eth => "Ethernet header",
            Self::Ip => "IPv4 header",
            Self::Tcp => "TCP header",
            Self::Data => "data",
            Self::Card => "frame",
        }
    }
}

/// One field: its key, its layer, its first byte in the frame, its size.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    key: String,
    layer: Layer,
    at: usize,
    len: usize,
}

const HEAD: [(&str, Layer, usize); 22] = [
    ("dmac", Layer::Eth, 6),
    ("smac", Layer::Eth, 6),
    ("type", Layer::Eth, 2),
    ("verihl", Layer::Ip, 1),
    ("tos", Layer::Ip, 1),
    ("len", Layer::Ip, 2),
    ("id", Layer::Ip, 2),
    ("frag", Layer::Ip, 2),
    ("ttl", Layer::Ip, 1),
    ("proto", Layer::Ip, 1),
    ("ipsum", Layer::Ip, 2),
    ("sip", Layer::Ip, 4),
    ("dip", Layer::Ip, 4),
    ("sport", Layer::Tcp, 2),
    ("dport", Layer::Tcp, 2),
    ("seq", Layer::Tcp, 4),
    ("ack", Layer::Tcp, 4),
    ("off", Layer::Tcp, 1),
    ("flags", Layer::Tcp, 1),
    ("win", Layer::Tcp, 2),
    ("tcpsum", Layer::Tcp, 2),
    ("urg", Layer::Tcp, 2),
];

const STAMPS: [(&str, Layer, usize); 4] = [
    ("nop", Layer::Tcp, 2),
    ("tskind", Layer::Tcp, 2),
    ("tsval", Layer::Tcp, 4),
    ("tsecr", Layer::Tcp, 4),
];

/// The fields that −1 and +1 change; the others are computed or fixed.
/// The TCP control bits, the IP flags and the timestamp values are fixed:
/// a press would make a reset, a fragment or a segment PAWS may refuse.
const EDITABLE: [&str; 15] = [
    "dmac", "smac", "type", "tos", "id", "ttl", "proto", "sip", "dip", "sport", "dport", "seq",
    "ack", "win", "urg",
];

/// The frame's fields in order, with the padding and FCS the card adds.
fn parts(p: &Packet) -> Vec<Part> {
    let mut list: Vec<(String, Layer, usize)> = HEAD
        .iter()
        .map(|(k, l, n)| ((*k).to_owned(), *l, *n))
        .collect();
    if p.stamps {
        list.extend(STAMPS.iter().map(|(k, l, n)| ((*k).to_owned(), *l, *n)));
    }
    list.extend((0..p.data.len()).map(|i| (format!("p{i}"), Layer::Data, 1)));
    let len: usize = list.iter().map(|x| x.2).sum();
    if len < 60 {
        list.push(("pad".to_owned(), Layer::Card, 60 - len));
    }
    list.push(("fcs".to_owned(), Layer::Card, 4));
    let mut at = 0;
    list.into_iter()
        .map(|(key, layer, len)| {
            let part = Part {
                key,
                layer,
                at,
                len,
            };
            at += len;
            part
        })
        .collect()
}

fn mac(m: u64) -> String {
    m.to_be_bytes()[2..]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn dotted(a: u32) -> String {
    a.to_be_bytes()
        .iter()
        .map(u8::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn flag_names(bits: u8) -> String {
    const NAMES: [&str; 8] = ["CWR", "ECE", "URG", "ACK", "PSH", "RST", "SYN", "FIN"];
    let set: Vec<&str> = NAMES
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (0x80 >> i) != 0)
        .map(|(_, n)| *n)
        .collect();
    if set.is_empty() {
        "none".to_owned()
    } else {
        set.join(" ")
    }
}

/// What the server does with a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    NotMine,
    NotIp,
    IpSum,
    NotHost,
    NotTcp(u8),
    TcpSum,
    Reset,
    /// Every data byte is one the server already has.
    Stale,
    /// The first byte lies beyond the receive window.
    Outside,
    /// It acknowledges bytes the server never sent.
    Unsent,
    /// Its acknowledgement is older than the largest window behind.
    OldAck,
    /// It starts this many bytes before the next byte expected.
    Partial(usize),
    /// It starts after the next byte expected.
    Held,
    Delivered,
}

impl Verdict {
    fn code(self) -> &'static str {
        match self {
            Self::NotMine => "mac",
            Self::NotIp => "type",
            Self::IpSum => "ip",
            Self::NotHost => "host",
            Self::NotTcp(_) => "proto",
            Self::TcpSum => "tcp",
            Self::Reset => "reset",
            Self::Stale => "stale",
            Self::Outside => "outside",
            Self::Unsent => "unsent",
            Self::OldAck => "oldack",
            Self::Partial(_) => "partial",
            Self::Held => "held",
            Self::Delivered => "none",
        }
    }

    fn said(self, data: usize) -> String {
        match self {
            Self::NotMine => "the card ignores it: not its MAC address".to_owned(),
            Self::NotIp => "IPv4 never sees it: another EtherType".to_owned(),
            Self::IpSum => "IP drops it: the header checksum fails".to_owned(),
            Self::NotHost => "IP drops it: not addressed to this host".to_owned(),
            Self::NotTcp(p) => match p {
                1 => "IP hands it to ICMP, which finds no valid message in it and drops it"
                    .to_owned(),
                2 => "IP hands it to IGMP, which finds no valid message in it and drops it"
                    .to_owned(),
                17 => "IP hands it to UDP, which finds no valid datagram in it and drops it"
                    .to_owned(),
                p => format!(
                    "no handler for protocol {p} (unless a module adds one): IP drops it, sends ICMP protocol unreachable"
                ),
            },
            Self::TcpSum => "TCP drops it: the checksum fails".to_owned(),
            Self::Reset => "TCP answers with a reset: no such connection".to_owned(),
            Self::Stale => {
                "TCP already has these bytes: it answers with an ACK and drops them".to_owned()
            }
            Self::Outside => {
                "it lies outside the window: TCP answers with an ACK and drops it".to_owned()
            }
            Self::Unsent => {
                "it acknowledges bytes never sent: TCP answers with an ACK and drops it".to_owned()
            }
            Self::OldAck => "TCP drops it: its acknowledgement is too old".to_owned(),
            Self::Partial(k) => format!(
                "TCP drops the {} it already has and delivers the other {}",
                counted(k, "byte", "bytes"),
                data - k
            ),
            Self::Held => "TCP holds it until the bytes before it arrive".to_owned(),
            Self::Delivered => format!(
                "TCP delivers {} to the socket on port 80",
                counted(data, "byte", "bytes")
            ),
        }
    }
}

/// The frame of `GET /`, to read and change field by field.
#[derive(Clone, Debug)]
pub struct Build {
    pkt: Packet,
    keep: bool,
    frozen: (u16, u16),
    chosen: String,
}

const X0: f64 = 36.0;
const CW: f64 = 22.0;
const Y0: f64 = 20.0;
const RH: f64 = 20.0;

impl Build {
    /// `field`: the field selected at the start (`dport`); `keep`: start
    /// with the old checksums kept.
    pub fn new(spec: &FigureSpec) -> Self {
        let pkt = Packet::get();
        let frozen = (pkt.ip_sum(), pkt.tcp_sum());
        let mut figure = Self {
            pkt,
            keep: spec.flag("keep"),
            frozen,
            chosen: spec.text("field", "dport").to_owned(),
        };
        if !figure.has(&figure.chosen.clone()) {
            "dport".clone_into(&mut figure.chosen);
        }
        figure
    }

    fn has(&self, key: &str) -> bool {
        parts(&self.pkt).iter().any(|p| p.key == key)
    }

    /// The checksums in the frame: computed, or held as they were.
    fn written(&self) -> (u16, u16) {
        if self.keep {
            self.frozen
        } else {
            (self.pkt.ip_sum(), self.pkt.tcp_sum())
        }
    }

    fn editable(key: &str) -> bool {
        EDITABLE.contains(&key) || data_index(key).is_some()
    }

    #[allow(clippy::cast_possible_truncation)]
    fn nudge(&mut self, by: i64) {
        fn step(v: u64, by: i64, bits: u32) -> u64 {
            let m = 1i128 << bits;
            (i128::from(v) + i128::from(by)).rem_euclid(m) as u64
        }
        let p = &mut self.pkt;
        match self.chosen.as_str() {
            "dmac" => p.dmac = step(p.dmac, by, 48),
            "smac" => p.smac = step(p.smac, by, 48),
            "type" => p.ethertype = step(u64::from(p.ethertype), by, 16) as u16,
            "tos" => p.tos = step(u64::from(p.tos), by, 8) as u8,
            "id" => p.ident = step(u64::from(p.ident), by, 16) as u16,
            "ttl" => p.ttl = step(u64::from(p.ttl), by, 8) as u8,
            "proto" => p.proto = step(u64::from(p.proto), by, 8) as u8,
            "sip" => p.sip = step(u64::from(p.sip), by, 32) as u32,
            "dip" => p.dip = step(u64::from(p.dip), by, 32) as u32,
            "sport" => p.sport = step(u64::from(p.sport), by, 16) as u16,
            "dport" => p.dport = step(u64::from(p.dport), by, 16) as u16,
            "seq" => p.seq = step(u64::from(p.seq), by, 32) as u32,
            "ack" => p.ack = step(u64::from(p.ack), by, 32) as u32,
            "win" => p.window = step(u64::from(p.window), by, 16) as u16,
            "urg" => p.urgent = step(u64::from(p.urgent), by, 16) as u16,
            key => {
                if let Some(i) = data_index(key).filter(|i| *i < p.data.len()) {
                    p.data[i] = step(u64::from(p.data[i]), by, 8) as u8;
                }
            }
        }
    }

    fn verdict(&self) -> Verdict {
        let p = &self.pkt;
        let (ip, tcp) = self.written();
        if p.dmac != SERVER_MAC {
            Verdict::NotMine
        } else if p.ethertype != 0x0800 {
            Verdict::NotIp
        } else if !p.ip_ok(ip) {
            Verdict::IpSum
        } else if p.dip != SERVER_IP {
            Verdict::NotHost
        } else if p.proto != 6 {
            Verdict::NotTcp(p.proto)
        } else if !p.tcp_ok(tcp) {
            Verdict::TcpSum
        } else if p.dport != SERVER_PORT || p.sport != LAPTOP_PORT || p.sip != LAPTOP_IP {
            Verdict::Reset
        } else {
            Self::tcp_verdict(p)
        }
    }

    /// RFC 9293 section 3.10.7.4 in its order: is the segment acceptable
    /// by its sequence number, then is its acknowledgement one the server
    /// can take, then what of its data is new.
    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
    fn tcp_verdict(p: &Packet) -> Verdict {
        let len = p.data.len() as i64;
        let behind = i64::from(p.seq.wrapping_sub(SEQ) as i32);
        let acked = i64::from(p.ack.wrapping_sub(ACK) as i32);
        let window = i64::from(WINDOW);
        if behind + len <= 0 {
            Verdict::Stale
        } else if behind >= window {
            Verdict::Outside
        } else if acked > 0 {
            Verdict::Unsent
        } else if acked < -window {
            Verdict::OldAck
        } else if behind < 0 {
            Verdict::Partial(usize::try_from(-behind).unwrap_or(0))
        } else if behind > 0 {
            Verdict::Held
        } else {
            Verdict::Delivered
        }
    }

    /// Whether the data changed and its TCP checksum did not.
    fn silent(&self) -> bool {
        let mut first = self.pkt.clone();
        first.data = GET.to_vec();
        self.pkt.data != first.data && self.pkt.tcp_sum() == first.tcp_sum()
    }

    /// A field's name, its value, and where it is defined.
    #[allow(clippy::too_many_lines)]
    fn about(&self, key: &str) -> (String, String, &'static str) {
        let p = &self.pkt;
        let (ip, tcp) = self.written();
        let rfc791 = "RFC 791 section 3.1";
        let rfc9293 = "RFC 9293 section 3.1";
        let ethernet = "IEEE 802.3 (Ethernet II)";
        let (name, value, source): (&str, String, &'static str) = match key {
            "dmac" => (
                "Destination MAC address",
                format!(
                    "{}{}",
                    mac(p.dmac),
                    if p.dmac == SERVER_MAC {
                        ", the server's"
                    } else {
                        ""
                    }
                ),
                ethernet,
            ),
            "smac" => (
                "Source MAC address",
                format!(
                    "{}{}",
                    mac(p.smac),
                    if p.smac == LAPTOP_MAC {
                        ", the laptop's"
                    } else {
                        ""
                    }
                ),
                ethernet,
            ),
            "type" => (
                "EtherType",
                format!(
                    "0x{:04x}{}",
                    p.ethertype,
                    match p.ethertype {
                        0x0800 => ": IPv4",
                        0x86dd => ": IPv6",
                        0x0806 => ": ARP",
                        0x8100 => ": a VLAN tag",
                        _ => "",
                    }
                ),
                "IANA's EtherType registry",
            ),
            "verihl" => (
                "Version and header length",
                "4 and 5: IPv4, 5 words, 20 bytes".to_owned(),
                rfc791,
            ),
            "tos" => (
                "DSCP and ECN",
                format!("DSCP {}, ECN {:02b}", p.tos >> 2, p.tos & 3),
                "RFC 2474 section 3; RFC 3168 section 5",
            ),
            "len" => (
                "Total length",
                format!("{} bytes, computed", p.ip_len()),
                rfc791,
            ),
            "id" => (
                "Identification",
                format!("0x{:04x} = {}", p.ident, p.ident),
                rfc791,
            ),
            "frag" => (
                "Flags and fragment offset",
                "DF set, MF clear, offset 0".to_owned(),
                rfc791,
            ),
            "ttl" => ("Time to live", p.ttl.to_string(), rfc791),
            "proto" => (
                "Protocol",
                match p.proto {
                    6 => "6: TCP".to_owned(),
                    17 => "17: UDP".to_owned(),
                    n => n.to_string(),
                },
                rfc791,
            ),
            "ipsum" => (
                "Header checksum",
                format!("0x{ip:04x}, right: 0x{:04x}", p.ip_sum()),
                rfc791,
            ),
            "sip" => ("Source address", dotted(p.sip), rfc791),
            "dip" => ("Destination address", dotted(p.dip), rfc791),
            "sport" => (
                "Source port",
                format!("{} = 0x{:04x}", p.sport, p.sport),
                rfc9293,
            ),
            "dport" => (
                "Destination port",
                format!("{} = 0x{:04x}", p.dport, p.dport),
                rfc9293,
            ),
            "seq" => ("Sequence number", num(u64::from(p.seq)), rfc9293),
            "ack" => ("Acknowledgement number", num(u64::from(p.ack)), rfc9293),
            "off" => (
                "Data offset and reserved bits",
                format!(
                    "{} words: {} bytes of header",
                    p.tcp_header_len() / 4,
                    p.tcp_header_len()
                ),
                rfc9293,
            ),
            "flags" => ("Control bits", flag_names(p.flags), rfc9293),
            "win" => (
                "Window",
                format!(
                    "{}, scaled by 2^{SCALE}: {} bytes",
                    p.window,
                    num(u64::from(p.window) << SCALE)
                ),
                "RFC 9293 section 3.1; RFC 7323 section 2",
            ),
            "tcpsum" => (
                "TCP checksum",
                format!("0x{tcp:04x}, right: 0x{:04x}", p.tcp_sum()),
                rfc9293,
            ),
            "urg" => ("Urgent pointer", p.urgent.to_string(), rfc9293),
            "nop" => ("Two no-operation options", "01 01".to_owned(), rfc9293),
            "tskind" => (
                "Timestamps option",
                "kind 8, length 10".to_owned(),
                "RFC 7323 section 3.2",
            ),
            "tsval" => (
                "TSval, the sender's clock",
                num(u64::from(p.tsval)),
                "RFC 7323 section 3.2",
            ),
            "tsecr" => (
                "TSecr, the clock echoed",
                num(u64::from(p.tsecr)),
                "RFC 7323 section 3.2",
            ),
            "pad" => (
                "Padding to 60 bytes",
                "zeros, counted in no length".to_owned(),
                ethernet,
            ),
            "fcs" => (
                "Frame check sequence",
                "a CRC-32 the card adds".to_owned(),
                ethernet,
            ),
            other => {
                let i = data_index(other).unwrap_or(0);
                let b = p.data.get(i).copied().unwrap_or(0);
                let shown = if b.is_ascii_graphic() {
                    format!("'{}'", char::from(b))
                } else if b == b' ' {
                    "a space".to_owned()
                } else {
                    "not printable".to_owned()
                };
                return (
                    format!("Data byte {i}"),
                    format!("0x{b:02x}: {shown}"),
                    "your program's bytes",
                );
            }
        };
        (name.to_owned(), value, source)
    }
}

/// `text` cut between words into lines of at most `width` characters.
fn lines_of(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

fn data_index(key: &str) -> Option<usize> {
    key.strip_prefix('p').and_then(|i| i.parse().ok())
}

impl Figure for Build {
    fn size(&self) -> (u32, u32) {
        (400, 286)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let (ip, tcp) = self.written();
        let bytes = self.pkt.frame(ip, tcp);
        let parts = parts(&self.pkt);
        let mut svg = Svg::new();
        let legend = [
            ("lf-c1", "Ethernet", 8.0),
            ("lf-c2", "IPv4", 84.0),
            ("lf-c3", "TCP", 136.0),
            ("lf-c4", "data", 182.0),
            ("lf-soft", "added by the card", 232.0),
        ];
        for (class, label, x) in legend {
            svg.rect((x, 4.0, 10.0, 10.0), 2.0, class);
            svg.text((x + 14.0, 13.0), "lf-small", label);
        }
        let total = parts.last().map_or(0, |p| p.at + p.len);
        let rows = total.div_ceil(16);
        for row in 0..rows {
            svg.text(
                (X0 - 4.0, Y0 + row as f64 * RH + 12.5),
                "lf-end lf-small lf-mono lf-muted",
                &format!("{:04x}", row * 16),
            );
        }
        for part in &parts {
            let (name, _, _) = self.about(&part.key);
            let label = format!("{name}, from byte {} of the frame", part.at);
            let chosen = part.key == self.chosen;
            let class = format!(
                "{}{}",
                part.layer.class(),
                if chosen { " lf-chosen" } else { "" }
            );
            svg.hit(&format!("f:{}", part.key), &label, |s| {
                let end = part.at + part.len;
                let mut i = part.at;
                while i < end {
                    let row = i / 16;
                    let row_end = ((row + 1) * 16).min(end);
                    let x = X0 + (i % 16) as f64 * CW;
                    let y = Y0 + row as f64 * RH;
                    let w = (row_end - i) as f64 * CW - 2.0;
                    s.rect((x, y, w, 17.0), 3.0, &class);
                    if part.key == "fcs" {
                        s.text((x + w / 2.0, y + 12.5), "lf-mid lf-small", "FCS");
                    }
                    i = row_end;
                }
                if part.key != "fcs" {
                    for j in part.at..end {
                        let b = bytes.get(j).copied().unwrap_or(0);
                        let x = X0 + (j % 16) as f64 * CW + 10.0;
                        let y = Y0 + (j / 16) as f64 * RH + 12.5;
                        s.text((x, y), "lf-mid lf-small lf-mono", &format!("{b:02x}"));
                    }
                }
            });
        }
        let Some(part) = parts.iter().find(|p| p.key == self.chosen) else {
            return svg.done();
        };
        let (name, value, source) = self.about(&part.key);
        let top = Y0 + rows as f64 * RH + 16.0;
        let start = match part.layer {
            Layer::Eth | Layer::Card => 0,
            Layer::Ip => 14,
            Layer::Tcp => 34,
            Layer::Data => 34 + self.pkt.tcp_header_len(),
        };
        let place = if part.layer == Layer::Card {
            format!(
                "byte {} of the frame, {}",
                part.at,
                counted(part.len, "byte", "bytes")
            )
        } else {
            format!(
                "byte {} of the frame, {} of the {}, {}",
                part.at,
                part.at - start,
                part.layer.header(),
                counted(part.len, "byte", "bytes")
            )
        };
        let how = if Self::editable(&part.key) {
            "−1 and +1 change it"
        } else {
            "computed or fixed"
        };
        svg.text((8.0, top), "lf-small lf-bold", &name);
        svg.text((8.0, top + 16.0), "lf-small", &place);
        svg.text((8.0, top + 32.0), "lf-small lf-mono", &value);
        svg.text(
            (8.0, top + 48.0),
            "lf-small lf-muted",
            &format!("{source}; {how}"),
        );
        let rule = top + 60.0;
        svg.line((4.0, rule), (396.0, rule), "lf-rule");
        let p = &self.pkt;
        let sums = [
            ("IP header checksum", ip, p.ip_sum(), p.ip_ok(ip)),
            ("TCP checksum", tcp, p.tcp_sum(), p.tcp_ok(tcp)),
        ];
        for (i, (what, written, right, ok)) in sums.iter().enumerate() {
            let y = rule + 18.0 + 16.0 * i as f64;
            svg.text(
                (8.0, y),
                "lf-small",
                &format!("{what}: written 0x{written:04x}, right 0x{right:04x}"),
            );
            svg.text(
                (392.0, y),
                &format!(
                    "lf-end lf-small lf-bold {}",
                    if *ok { "lf-good" } else { "lf-bad" }
                ),
                if *ok { "passes" } else { "fails" },
            );
        }
        let verdict = self.verdict();
        let class = format!(
            "lf-small lf-bold {}",
            match verdict {
                Verdict::Delivered | Verdict::Partial(_) => "lf-good",
                Verdict::Held => "lf-warn",
                _ => "lf-bad",
            }
        );
        let said = format!("The server: {}.", verdict.said(p.data.len()));
        for (i, line) in lines_of(&said, 58).iter().enumerate() {
            svg.text((8.0, rule + 56.0 + 16.0 * i as f64), &class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let can = Self::editable(&self.chosen);
        vec![
            button("down", "−1", can),
            button("up", "+1", can),
            toggle("keep", "Keep the old checksums", self.keep),
            toggle("stamps", "Timestamps option", self.pkt.stamps),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(key) = action.hit("f:") {
            if self.has(key) {
                key.clone_into(&mut self.chosen);
            }
            return;
        }
        match action.pressed() {
            Some("down") if Self::editable(&self.chosen) => self.nudge(-1),
            Some("up") if Self::editable(&self.chosen) => self.nudge(1),
            Some("keep") => {
                if !self.keep {
                    self.frozen = (self.pkt.ip_sum(), self.pkt.tcp_sum());
                }
                self.keep = !self.keep;
            }
            Some("stamps") => {
                self.pkt.stamps = !self.pkt.stamps;
                if !self.has(&self.chosen.clone()) {
                    "off".clone_into(&mut self.chosen);
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (name, value, _) = self.about(&self.chosen);
        let (ip, tcp) = self.written();
        let ok = |good: bool| if good { "passes" } else { "fails" };
        format!(
            "{name} is selected ({value}); in this frame of {} bytes before the FCS the IP header checksum {} and the TCP checksum {}, so the server: {}.",
            14 + self.pkt.ip_len(),
            ok(self.pkt.ip_ok(ip)),
            ok(self.pkt.tcp_ok(tcp)),
            self.verdict().said(self.pkt.data.len())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (ip, tcp) = self.written();
        all_wanted(goal, |key, want| match key {
            "drop" => self.verdict().code() == want,
            "ipok" => flag(want, self.pkt.ip_ok(ip)),
            "tcpok" => flag(want, self.pkt.tcp_ok(tcp)),
            "silent" => flag(want, self.silent()),
            "stamps" => flag(want, self.pkt.stamps),
            "keep" => flag(want, self.keep),
            _ => false,
        })
    }
}

// The Internet checksum, word by word.

const HEADER_WORDS: [&str; 10] = [
    "version, IHL, DSCP",
    "total length",
    "identification",
    "flags, offset",
    "TTL, protocol",
    "checksum",
    "source, high",
    "source, low",
    "destination, high",
    "destination, low",
];

/// Words summed one at a time, with digits to change.
#[derive(Clone, Debug)]
pub struct Sum {
    names: Vec<String>,
    start: Vec<u16>,
    words: Vec<u16>,
    added: usize,
    lower: bool,
}

impl Sum {
    /// `start`: `ipv4` (the frame's IPv4 header with its checksum word at
    /// zero) or `rfc1071` (the four words of RFC 1071's example);
    /// `added`: how many words are added at the start.
    pub fn new(spec: &FigureSpec) -> Self {
        let (names, words): (Vec<String>, Vec<u16>) = if spec.text("start", "ipv4") == "rfc1071" {
            (
                (0..4).map(|i| format!("word {i}")).collect(),
                vec![0x0001, 0xf203, 0xf4f5, 0xf6f7],
            )
        } else {
            let header = Packet::get().ip(0);
            (
                HEADER_WORDS.iter().map(|n| (*n).to_owned()).collect(),
                header
                    .chunks(2)
                    .map(|w| u16::from_be_bytes([w[0], w[1]]))
                    .collect(),
            )
        };
        let n = words.len();
        Self {
            names,
            start: words.clone(),
            words,
            added: usize::try_from(spec.whole("added", 0).max(0))
                .unwrap_or(0)
                .min(n),
            lower: false,
        }
    }

    /// After each word: the sum before folding, and after.
    #[allow(clippy::cast_possible_truncation)]
    fn running(&self) -> Vec<(u32, u16)> {
        let mut sum = 0u32;
        self.words
            .iter()
            .map(|w| {
                let raw = sum + u32::from(*w);
                sum = add_folded(sum, u32::from(*w));
                (raw, sum as u16)
            })
            .collect()
    }

    fn total(&self) -> u16 {
        self.running().last().map_or(0, |r| r.1)
    }

    fn so_far(&self) -> u16 {
        if self.added == 0 {
            0
        } else {
            self.running()[self.added - 1].1
        }
    }

    fn changed(&self) -> usize {
        self.words
            .iter()
            .zip(&self.start)
            .filter(|(a, b)| a != b)
            .count()
    }

    fn done(&self) -> bool {
        self.added == self.words.len()
    }
}

impl Figure for Sum {
    #[allow(clippy::cast_possible_truncation)]
    fn size(&self) -> (u32, u32) {
        (400, 24 * self.words.len() as u32 + 70)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold", "word");
        svg.text((118.0, 14.0), "lf-small lf-bold", "in hex");
        svg.text((222.0, 14.0), "lf-small lf-bold", "sum so far");
        let running = self.running();
        for (i, word) in self.words.iter().enumerate() {
            let y = 22.0 + 24.0 * i as f64;
            svg.text((8.0, y + 16.0), "lf-small", &self.names[i]);
            let digits = format!("{word:04x}");
            let class = if *word == self.start[i] {
                "lf-bit"
            } else {
                "lf-bit lf-chosen"
            };
            for (j, d) in digits.chars().enumerate() {
                let x = 118.0 + 24.0 * j as f64;
                let label = format!(
                    "{}, digit {}: {d}; press to {} it",
                    self.names[i],
                    j + 1,
                    if self.lower { "lower" } else { "raise" }
                );
                svg.hit(&format!("d:{i}:{j}"), &label, |s| {
                    s.rect((x, y, 22.0, 22.0), 3.0, class);
                    s.text((x + 11.0, y + 17.0), "lf-mid lf-digit", &d.to_string());
                });
            }
            if i < self.added {
                let (raw, folded) = running[i];
                if raw > 0xffff {
                    svg.text(
                        (222.0, y + 16.0),
                        "lf-small lf-mono",
                        &format!("0x{raw:05x} → 0x{folded:04x}"),
                    );
                    svg.text((392.0, y + 16.0), "lf-end lf-small lf-muted", "carry");
                } else {
                    svg.text(
                        (222.0, y + 16.0),
                        "lf-small lf-mono",
                        &format!("0x{folded:04x}"),
                    );
                }
            } else if i == self.added {
                svg.text((222.0, y + 16.0), "lf-small lf-muted", "next to add");
            }
        }
        let foot = 22.0 + 24.0 * self.words.len() as f64 + 18.0;
        let line = if self.done() {
            let total = self.total();
            if total == 0xffff {
                "sum 0xffff: all ones, the check passes".to_owned()
            } else {
                format!("sum 0x{total:04x}, not ffff; inverted: 0x{:04x}", !total)
            }
        } else {
            format!(
                "{} added: 0x{:04x} so far",
                counted(self.added, "word", "words"),
                self.so_far()
            )
        };
        svg.text((8.0, foot), "lf-small lf-bold", &line);
        svg.text(
            (8.0, foot + 18.0),
            "lf-small lf-muted",
            &format!(
                "{} changed from the start",
                counted(self.changed(), "word", "words")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let left = !self.done();
        vec![
            button("next", "Add the next word", left),
            button("all", "Add every word", left),
            button("again", "Start the sum again", self.added > 0),
            pick(
                "press",
                "A press on a digit",
                &["raises it", "lowers it"],
                usize::from(self.lower),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let n = self.words.len();
        if let Some(rest) = action.hit("d:") {
            let mut it = rest.split(':').filter_map(|v| v.parse::<usize>().ok());
            if let (Some(i), Some(j)) = (it.next(), it.next())
                && i < n
                && j < 4
            {
                let shift = 4 * (3 - j);
                let digit = (self.words[i] >> shift) & 0xf;
                let new = if self.lower {
                    (digit + 15) & 0xf
                } else {
                    (digit + 1) & 0xf
                };
                self.words[i] = (self.words[i] & !(0xf << shift)) | (new << shift);
            }
            return;
        }
        if let Some(o) = action.picked("press") {
            self.lower = o == 1;
        }
        match action.pressed() {
            Some("next") => self.added = (self.added + 1).min(n),
            Some("all") => self.added = n,
            Some("again") => self.added = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let n = self.words.len();
        let changed = counted(self.changed(), "word", "words");
        if self.done() {
            let total = self.total();
            let verdict = if total == 0xffff {
                "all ones, so the check passes".to_owned()
            } else {
                format!("not ffff; its inversion is 0x{:04x}", !total)
            };
            format!(
                "All {n} words added: the sum is 0x{total:04x}, {verdict}; {changed} changed from the start."
            )
        } else {
            format!(
                "{} of {n} words added: the sum so far is 0x{:04x}; {changed} changed from the start.",
                self.added,
                self.so_far()
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sum" => self.done() && format!("{:04x}", self.total()) == want,
            "changed" => want.parse::<usize>().ok() == Some(self.changed()),
            _ => false,
        })
    }
}

// 100 bytes of data, wrapped.

/// The data every row of the wrap starts from.
const DATA: u32 = 100;

/// One layer of wrapping: what it puts in front and behind.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ring {
    name: &'static str,
    front: u32,
    back: u32,
    class: &'static str,
}

/// The same data wrapped by the picked stack.
#[derive(Clone, Debug)]
pub struct Wrap {
    v6: bool,
    udp: bool,
    vlan: bool,
    vxlan: bool,
}

impl Wrap {
    /// `v6`, `udp`, `vlan`, `vxlan`: the picks at the start (all off:
    /// IPv4 and TCP, untagged, no tunnel).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            v6: spec.flag("v6"),
            udp: spec.flag("udp"),
            vlan: spec.flag("vlan"),
            vxlan: spec.flag("vxlan"),
        }
    }

    fn ip(&self) -> u32 {
        if self.v6 { 40 } else { 20 }
    }

    fn l4(&self) -> u32 {
        if self.udp { 8 } else { 32 }
    }

    fn tag(&self) -> u32 {
        if self.vlan { 4 } else { 0 }
    }

    fn rings(&self) -> Vec<Ring> {
        let mut rings = vec![
            Ring {
                name: if self.udp {
                    "UDP header"
                } else {
                    "TCP header, with timestamps"
                },
                front: self.l4(),
                back: 0,
                class: "lf-c3",
            },
            Ring {
                name: if self.v6 {
                    "IPv6 header"
                } else {
                    "IPv4 header"
                },
                front: self.ip(),
                back: 0,
                class: "lf-c2",
            },
        ];
        if self.vxlan {
            rings.extend([
                Ring {
                    name: "inner Ethernet header",
                    front: 14,
                    back: 0,
                    class: "lf-c1",
                },
                Ring {
                    name: "VXLAN header",
                    front: 8,
                    back: 0,
                    class: "lf-c5",
                },
                Ring {
                    name: "outer UDP header",
                    front: 8,
                    back: 0,
                    class: "lf-c3",
                },
                Ring {
                    name: "outer IPv4 header",
                    front: 20,
                    back: 0,
                    class: "lf-c2",
                },
            ]);
        }
        rings.extend([
            Ring {
                name: if self.vlan {
                    "Ethernet header, VLAN tag, FCS"
                } else {
                    "Ethernet header and FCS"
                },
                front: 14 + self.tag(),
                back: 4,
                class: "lf-c1",
            },
            Ring {
                name: "preamble and gap, on the wire",
                front: 8,
                back: 12,
                class: "lf-soft",
            },
        ]);
        rings
    }

    /// Bytes of line time the 100 bytes take.
    fn line(&self) -> u32 {
        DATA + self.rings().iter().map(|r| r.front + r.back).sum::<u32>()
    }

    /// Data in one full frame on a physical network of MTU 1 500.
    fn full_data(&self) -> u32 {
        let packet = if self.vxlan { 1500 - 50 } else { 1500 };
        packet - self.ip() - self.l4()
    }

    fn full_line(&self) -> u32 {
        1500 + 14 + self.tag() + 4 + 20
    }

    fn worst() -> u32 {
        (0..16)
            .map(|bits: u32| {
                Self {
                    v6: bits & 1 != 0,
                    udp: bits & 2 != 0,
                    vlan: bits & 4 != 0,
                    vxlan: bits & 8 != 0,
                }
                .line()
            })
            .max()
            .unwrap_or(0)
    }

    fn stack(&self) -> String {
        let mut s = format!(
            "{} over {}",
            if self.udp { "UDP" } else { "TCP" },
            if self.v6 { "IPv6" } else { "IPv4" }
        );
        if self.vxlan {
            s.push_str(" in VXLAN");
        }
        if self.vlan {
            s.push_str(", VLAN-tagged");
        }
        s
    }
}

fn share(part: u32, whole: u32) -> f64 {
    100.0 * f64::from(part) / f64::from(whole)
}

impl Figure for Wrap {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let scale = 380.0 / 270.0;
        let mut given = DATA;
        let bar = |s: &mut Svg, y: f64, parts: &[(u32, &str)]| {
            let mut x = 10.0;
            for (bytes, class) in parts {
                if *bytes == 0 {
                    continue;
                }
                let w = f64::from(*bytes) * scale;
                s.rect((x, y, (w - 1.0).max(1.0), 12.0), 2.0, class);
                x += w;
            }
        };
        svg.text(
            (10.0, 16.0),
            "lf-small lf-bold",
            &format!("your data: {DATA} B"),
        );
        bar(&mut svg, 21.0, &[(DATA, "lf-c4")]);
        for (i, ring) in self.rings().iter().enumerate() {
            let y = 46.0 + 30.0 * i as f64;
            let added = if ring.back > 0 {
                format!("{} + {}", ring.front, ring.back)
            } else {
                ring.front.to_string()
            };
            let now = given + ring.front + ring.back;
            svg.text(
                (10.0, y),
                "lf-small",
                &format!("+ {}: {added} B, now {now} B", ring.name),
            );
            bar(
                &mut svg,
                y + 5.0,
                &[
                    (ring.front, ring.class),
                    (given, "lf-box"),
                    (ring.back, ring.class),
                ],
            );
            given = now;
        }
        let line = self.line();
        let foot = 46.0 + 30.0 * self.rings().len() as f64 + 4.0;
        svg.text(
            (10.0, foot),
            "lf-small lf-bold",
            &format!(
                "{DATA} B of data in {line} B of line time: {:.1} % data",
                share(DATA, line)
            ),
        );
        svg.text(
            (10.0, foot + 18.0),
            "lf-small",
            &format!(
                "Full frames, MTU 1 500: {} B of data in {} B, {:.1} %",
                num(u64::from(self.full_data())),
                num(u64::from(self.full_line())),
                share(self.full_data(), self.full_line())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("net", "Network", &["IPv4", "IPv6"], usize::from(self.v6)),
            pick("l4", "Transport", &["TCP", "UDP"], usize::from(self.udp)),
            toggle("vlan", "VLAN tag", self.vlan),
            toggle("vxlan", "VXLAN tunnel", self.vxlan),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("net") {
            self.v6 = o == 1;
        }
        if let Some(o) = action.picked("l4") {
            self.udp = o == 1;
        }
        match action.pressed() {
            Some("vlan") => self.vlan = !self.vlan,
            Some("vxlan") => self.vxlan = !self.vxlan,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let line = self.line();
        format!(
            "{}: {DATA} bytes of data take {line} bytes of line time, {:.1} % data; full frames on a network of MTU 1 500 carry {} bytes of data in {} bytes, {:.1} % of the line.",
            self.stack(),
            share(DATA, line),
            num(u64::from(self.full_data())),
            num(u64::from(self.full_line())),
            share(self.full_data(), self.full_line())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "worst" => flag(want, self.line() == Self::worst()),
            "line" => want.parse::<u32>().ok() == Some(self.line()),
            _ => false,
        })
    }
}

// Frames a second.

const RATES: [u32; 5] = [1, 10, 25, 100, 400];
const SIZES: [&str; 4] = ["full", "512 B", "64 B", "none"];
/// IPv4, TCP and its timestamps: the headers inside the MTU.
const HEADERS: u32 = 20 + 32;

/// Frames a second a port of `gbps` carries when each takes `line` bytes
/// of line time.
fn frames_a_second(gbps: u32, line: u32) -> f64 {
    f64::from(gbps) * 1e9 / (8.0 * f64::from(line))
}

/// One port's frames a second and goodput.
#[derive(Clone, Debug)]
pub struct Rate {
    rate: usize,
    mtu: u32,
    size: usize,
}

impl Rate {
    /// `gbps` (1, 10, 25, 100 or 400; 10), `mtu` (576 to 9 000; 1 500),
    /// `size` (0 full segments, 1 512 B, 2 64 B, 3 none).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        let gbps = spec.whole("gbps", 10);
        Self {
            rate: RATES
                .iter()
                .position(|r| i64::from(*r) == gbps)
                .unwrap_or(1),
            mtu: stop(spec.number("mtu", 1500.0), 576, 9000) / 4 * 4,
            size: (spec.whole("size", 0).clamp(0, 3)) as usize,
        }
    }

    fn gbps(&self) -> u32 {
        RATES[self.rate]
    }

    fn mss(&self) -> u32 {
        self.mtu - HEADERS
    }

    fn data(&self) -> u32 {
        match self.size {
            0 => self.mss(),
            1 => self.mss().min(512),
            2 => 64,
            _ => 0,
        }
    }

    fn bare(&self) -> u32 {
        14 + HEADERS + self.data() + 4
    }

    fn frame(&self) -> u32 {
        self.bare().max(64)
    }

    fn pad(&self) -> u32 {
        self.frame() - self.bare()
    }

    fn line(&self) -> u32 {
        self.frame() + 20
    }

    fn fps(&self) -> f64 {
        frames_a_second(self.gbps(), self.line())
    }

    /// Data a second, in Gb/s.
    fn goodput(&self) -> f64 {
        f64::from(self.data()) * 8.0 * self.fps() / 1e9
    }

    fn time(&self) -> String {
        let ns = f64::from(self.line()) * 8.0 / f64::from(self.gbps());
        if ns < 1000.0 {
            format!("{ns:.1} ns")
        } else {
            format!("{:.3} µs", ns / 1000.0)
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(x: f64) -> u64 {
    x.floor().max(0.0) as u64
}

impl Figure for Rate {
    fn size(&self) -> (u32, u32) {
        (400, 226)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "One frame: {} B of line time, {} at {} Gb/s",
                num(u64::from(self.line())),
                self.time(),
                self.gbps()
            ),
        );
        let parts = [
            (8, "lf-soft"),
            (14, "lf-c1"),
            (20, "lf-c2"),
            (32, "lf-c3"),
            (self.data(), "lf-c4"),
            (self.pad(), "lf-soft"),
            (4, "lf-c1"),
            (12, "lf-soft"),
        ];
        let scale = 384.0 / f64::from(self.line());
        let mut x = 8.0;
        for (bytes, class) in parts {
            if bytes == 0 {
                continue;
            }
            let w = f64::from(bytes) * scale;
            svg.rect((x, 22.0, w.max(0.5), 22.0), 0.0, class);
            x += w;
        }
        svg.text(
            (8.0, 62.0),
            "lf-small",
            "preamble 8, Ethernet 14, IPv4 20, TCP 32 (with timestamps)",
        );
        let pad = if self.pad() > 0 {
            format!(", padding {}", self.pad())
        } else {
            String::new()
        };
        svg.text(
            (8.0, 78.0),
            "lf-small",
            &format!(
                "data {}{pad}, FCS 4, gap 12 bytes",
                num(u64::from(self.data()))
            ),
        );
        let fps = self.fps();
        let lines = [
            format!("frames a second: {}", num(whole(fps))),
            format!(
                "data delivered: {:.2} Gb/s, {:.1} % of the line",
                self.goodput(),
                share(self.data(), self.line())
            ),
            format!(
                "MTU {}: a full segment carries {} bytes of data",
                num(u64::from(self.mtu)),
                num(u64::from(self.mss()))
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            let class = if i == 0 {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((8.0, 104.0 + 17.0 * i as f64), class, line);
        }
        let at = |f: f64| 20.0 + 72.0 * (f.clamp(1e4, 1e9).log10() - 4.0);
        svg.text(
            (8.0, 166.0),
            "lf-small lf-muted",
            "frames a second, log scale",
        );
        let under = fps < 1.5e6;
        svg.rect(
            (20.0, 184.0, (at(fps) - 20.0).max(1.0), 12.0),
            2.0,
            if under {
                "lf-fill-good"
            } else {
                "lf-fill-warn"
            },
        );
        svg.line((20.0, 198.0), (380.0, 198.0), "lf-line");
        for (k, label) in ["10 k", "100 k", "1 M", "10 M", "100 M", "1 G"]
            .iter()
            .enumerate()
        {
            let x = 20.0 + 72.0 * k as f64;
            svg.line((x, 196.0), (x, 201.0), "lf-line");
            svg.text((x, 214.0), "lf-mid lf-small", label);
        }
        let mark = at(1.5e6);
        svg.line((mark, 178.0), (mark, 201.0), "lf-bad-line lf-dash");
        svg.text((mark + 4.0, 180.0), "lf-small", "1.5 M");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "rate",
                "Line rate",
                &["1 Gb/s", "10 Gb/s", "25 Gb/s", "100 Gb/s", "400 Gb/s"],
                self.rate,
            ),
            slider(
                "mtu",
                "MTU",
                (576.0, 9000.0, 4.0),
                f64::from(self.mtu),
                format!("{} bytes", num(u64::from(self.mtu))),
            ),
            pick("size", "Data in each frame", &SIZES, self.size),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("rate") {
            self.rate = o.min(RATES.len() - 1);
        }
        if let Some(v) = action.set("mtu") {
            self.mtu = stop(v, 576, 9000) / 4 * 4;
        }
        if let Some(o) = action.picked("size") {
            self.size = o.min(SIZES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "At {} Gb/s and an MTU of {}, each frame carries {} bytes of data in {} bytes of line time ({}): {} frames a second, delivering {:.2} Gb/s of data, {:.1} % of the line.",
            self.gbps(),
            num(u64::from(self.mtu)),
            num(u64::from(self.data())),
            num(u64::from(self.line())),
            self.time(),
            num(whole(self.fps())),
            self.goodput(),
            share(self.data(), self.line())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "rate" => want.parse::<u32>().ok() == Some(self.gbps()),
            "full" => flag(want, self.size == 0),
            "under" => flag(want, self.fps() < 1.5e6),
            "mtu" => want.parse::<u32>().ok() == Some(self.mtu),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("networks.frames.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Asked::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Asked::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn hex(text: &str) -> Vec<u8> {
        text.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).expect("hex"))
            .collect()
    }

    /// The bytes the Python script on this machine printed (the lesson's
    /// first step shows the first of them).
    const WITH_STAMPS: &str = "00 00 5e 00 53 02 00 00 5e 00 53 01 08 00 45 00
        00 39 1c 46 40 00 40 06 9a 5a c0 00 02 0a c0 00
        02 14 c7 38 00 50 6b 8b 45 67 32 7b 23 c6 80 18
        01 f6 84 e4 00 00 01 01 08 0a 00 12 d6 87 00 09
        fb f1 47 45 54 20 2f";
    const WITHOUT: &str = "00 00 5e 00 53 02 00 00 5e 00 53 01 08 00 45 00
        00 2d 1c 46 40 00 40 06 9a 66 c0 00 02 0a c0 00
        02 14 c7 38 00 50 6b 8b 45 67 32 7b 23 c6 50 18
        01 f6 90 90 00 00 47 45 54 20 2f";

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = frames();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
            if let Step::Text { body } = step {
                assert!(!body.contains('\u{2014}'), "an em dash at {i}");
            }
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["frame-build", "frame-sum", "frame-wrap", "frame-rate"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: what TCP does with these segments."));
    }

    #[test]
    fn the_frame_is_the_one_worked_by_hand() {
        let p = Packet::get();
        assert_eq!(p.frame(p.ip_sum(), p.tcp_sum()), hex(WITH_STAMPS));
        assert_eq!((p.ip_sum(), p.tcp_sum()), (0x9a5a, 0x84e4));
        let mut bare = Packet::get();
        bare.stamps = false;
        assert_eq!(bare.frame(bare.ip_sum(), bare.tcp_sum()), hex(WITHOUT));
        // The first step's dump is these bytes.
        let lesson = frames();
        let Step::Text { body } = &lesson.steps[0] else {
            panic!("it opens with text");
        };
        let dumped: Vec<u8> = body
            .lines()
            .filter(|l| l.len() > 6 && l.starts_with("00") && l.as_bytes()[4] == b' ')
            .flat_map(|l| hex(&l[6..]))
            .collect();
        assert_eq!(dumped, hex(WITH_STAMPS));
        assert_eq!(p.frame(0, 0).len(), 71);
        // The window, at 48, and the port, at 34.
        let f = hex(WITH_STAMPS);
        assert_eq!(&f[48..50], &[0x01, 0xf6]);
        assert_eq!(&f[34..36], &LAPTOP_PORT.to_be_bytes());
        assert_eq!(LAPTOP_PORT.to_be_bytes(), [0xc7, 0x38]);
        assert_eq!(LAPTOP_PORT.to_le_bytes(), [0x38, 0xc7]);
    }

    #[test]
    fn the_layout_matches_the_rfcs() {
        let p = Packet::get();
        let at = |key: &str| {
            parts(&p)
                .into_iter()
                .find(|x| x.key == key)
                .map(|x| (x.at, x.len))
                .expect("a field")
        };
        assert_eq!(at("type"), (12, 2));
        assert_eq!(at("ttl"), (22, 1));
        assert_eq!(at("ipsum"), (24, 2));
        assert_eq!(at("dip"), (30, 4));
        assert_eq!(at("sport"), (34, 2));
        assert_eq!(at("win"), (48, 2));
        assert_eq!(at("tcpsum"), (50, 2));
        assert_eq!(at("tsval"), (58, 4));
        assert_eq!(at("p0"), (66, 1));
        assert_eq!(at("fcs"), (71, 4));
        let mut bare = Packet::get();
        bare.stamps = false;
        let all = parts(&bare);
        let pad = all.iter().find(|x| x.key == "pad").expect("padding");
        assert_eq!((pad.at, pad.len), (59, 1));
        assert_eq!(all.last().map(|x| x.at + x.len), Some(64));
        // The offset question: tag 4, IHL 6, window at 14.
        assert_eq!(asked(&frames(), "offset"), f64::from(14 + 4 + 6 * 4 + 14));
    }

    #[test]
    fn the_checksum_follows_rfc_1071() {
        let example = [0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7];
        assert_eq!(ones_sum(&example), 0xddf2);
        assert_eq!(checksum(&example), 0x220d);
        // Writing the sum instead of its inversion: the receiver gets
        // the sum twice.
        let doubled = add_folded(0xddf2, 0xddf2);
        assert_eq!(doubled, 0xbbe5);
        assert!(
            question(&frames(), "rfc1071")
                .explain
                .contains(&format!("`{doubled:04x}`"))
        );
        let lesson = frames();
        let Asked::Word { accepted } = &question(&lesson, "rfc1071").answer else {
            panic!("rfc1071 is a word");
        };
        assert_eq!(accepted[0], format!("{:04x}", checksum(&example)));
        // A header with its checksum in it sums to all ones.
        let p = Packet::get();
        assert_eq!(ones_sum(&p.ip(p.ip_sum())), 0xffff);
        assert_eq!(ones_sum(&p.ip(0)), 0x65a5);
        // TTL 63 with the old checksum: the receiver's sum.
        let mut lower = p.clone();
        lower.ttl = 63;
        assert_eq!(ones_sum(&lower.ip(0x9a5a)), 0xfeff);
        // Swapped words and a balanced change keep the TCP checksum.
        for data in [&b"T GE/"[..], b"HES /"] {
            let mut q = p.clone();
            q.data = data.to_vec();
            assert_eq!(q.tcp_sum(), 0x84e4);
        }
        let mut q = p.clone();
        q.data = b"HFT /".to_vec();
        assert_ne!(q.tcp_sum(), 0x84e4, "high and low bytes do not cancel");
        // The identification raised by the checksum also makes ffff.
        assert_eq!(0x1c46 + 0x9a5a, 0xb6a0);
    }

    #[test]
    fn a_bad_ip_checksum_with_a_good_tcp_one() {
        let lesson = frames();
        let (mut f, wanted) = goal(&lesson, "badip");
        assert!(!f.reached(&wanted));
        assert!(told(f.as_ref()).contains("delivers 5 bytes"));
        // Without keeping, a TTL change is recomputed and passes.
        f.act(&hit("f:ttl"));
        f.act(&press("down"));
        assert!(!f.reached(&wanted));
        f.act(&press("up"));
        f.act(&press("keep"));
        f.act(&press("down"));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("header checksum fails"));
        // A destination address change breaks both.
        let (mut g, _) = goal(&lesson, "badip");
        g.act(&press("keep"));
        g.act(&hit("f:dip"));
        g.act(&press("up"));
        assert!(!g.reached(&wanted));
        assert!(g.reached("drop=ip&tcpok=0"));
    }

    #[test]
    fn the_receiver_reads_in_order() {
        let mut f = Build::new(&fig("frame-build"));
        assert_eq!(f.verdict(), Verdict::Delivered);
        f.act(&press("up"));
        assert_eq!(f.verdict(), Verdict::Reset);
        f.act(&press("down"));
        f.act(&hit("f:seq"));
        f.act(&press("up"));
        assert_eq!(f.verdict(), Verdict::Held);
        f.act(&press("down"));
        f.act(&hit("f:win"));
        f.act(&press("keep"));
        f.act(&press("up"));
        assert_eq!(f.verdict(), Verdict::TcpSum);
        f.act(&hit("f:dmac"));
        f.act(&press("up"));
        assert_eq!(f.verdict(), Verdict::NotMine);
        // Computed fields cannot be pressed.
        f.act(&hit("f:ipsum"));
        assert!(f.controls().iter().any(|c| matches!(
            c,
            Control::Button {
                id: "up",
                enabled: false,
                ..
            }
        )));
        // The timestamps toggle recomputes lengths and pads the frame.
        let mut g = Build::new(&fig("frame-build"));
        g.act(&press("stamps"));
        assert!(told(&g).contains("frame of 59 bytes before the FCS"));
        assert_eq!(g.verdict(), Verdict::Delivered);
        assert!(picture(&g).contains("Padding to 60 bytes"));
    }

    #[test]
    fn the_fixed_fields_cannot_be_pressed() {
        for key in ["flags", "frag", "tsval", "tsecr", "nop", "len", "tcpsum"] {
            let mut f = Build::new(&fig("frame-build").set("field", key));
            assert_eq!(f.chosen, key);
            let before = f.pkt.clone();
            f.act(&press("down"));
            f.act(&press("up"));
            f.act(&press("up"));
            assert_eq!(f.pkt, before, "{key} changed");
            assert!(
                f.controls()
                    .iter()
                    .all(|c| !matches!(c, Control::Button { enabled: true, .. }))
            );
        }
    }

    #[test]
    fn the_acknowledgement_number_is_checked() {
        let mut f = Build::new(&fig("frame-build").set("field", "ack"));
        f.act(&press("up"));
        assert_eq!(f.verdict(), Verdict::Unsent);
        assert!(told(&f).contains("acknowledges bytes never sent"));
        f.act(&press("down"));
        f.act(&press("down"));
        assert_eq!(f.verdict(), Verdict::Delivered, "an old ACK is ignored");
        // Older than the largest window: dropped.
        let mut p = Packet::get();
        p.ack = ACK.wrapping_sub(WINDOW + 1);
        assert_eq!(Build::tcp_verdict(&p), Verdict::OldAck);
        p.ack = ACK.wrapping_sub(WINDOW);
        assert_eq!(Build::tcp_verdict(&p), Verdict::Delivered);
    }

    #[test]
    fn the_sequence_number_is_checked() {
        let mut f = Build::new(&fig("frame-build").set("field", "seq"));
        f.act(&press("down"));
        assert_eq!(f.verdict(), Verdict::Partial(1));
        assert!(
            told(&f).contains("drops the 1 byte it already has and delivers the other 4"),
            "{}",
            told(&f)
        );
        for _ in 0..3 {
            f.act(&press("down"));
        }
        assert_eq!(f.verdict(), Verdict::Partial(4));
        f.act(&press("down"));
        assert_eq!(f.verdict(), Verdict::Stale);
        let mut p = Packet::get();
        p.seq = SEQ.wrapping_add(WINDOW - 1);
        assert_eq!(Build::tcp_verdict(&p), Verdict::Held);
        p.seq = SEQ.wrapping_add(WINDOW);
        assert_eq!(Build::tcp_verdict(&p), Verdict::Outside);
        // The sequence check comes before the acknowledgement's.
        p.seq = SEQ.wrapping_sub(5);
        p.ack = ACK + 1;
        assert_eq!(Build::tcp_verdict(&p), Verdict::Stale);
    }

    #[test]
    fn other_protocols_and_long_verdicts() {
        let mut f = Build::new(&fig("frame-build").set("field", "proto"));
        f.act(&press("up"));
        assert_eq!(f.verdict(), Verdict::NotTcp(7));
        assert!(told(&f).contains("ICMP protocol unreachable"));
        let mut all = vec![
            Verdict::Stale,
            Verdict::Outside,
            Verdict::Unsent,
            Verdict::OldAck,
            Verdict::Partial(4),
            Verdict::Held,
            Verdict::NotMine,
            Verdict::NotIp,
        ];
        all.extend([1u8, 2, 17, 255].map(Verdict::NotTcp));
        for v in all {
            let lines = lines_of(&format!("The server: {}.", v.said(5)), 58);
            assert!(
                lines.len() <= 2 && lines.iter().all(|l| l.chars().count() <= 58),
                "{lines:?}"
            );
        }
    }

    #[test]
    fn a_silent_change_of_the_data() {
        let lesson = frames();
        let (mut f, wanted) = goal(&lesson, "silent");
        assert!(!f.reached(&wanted));
        f.act(&press("up"));
        assert!(!f.reached(&wanted));
        f.act(&hit("f:p2"));
        f.act(&press("down"));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("delivers 5 bytes"));
    }

    #[test]
    fn the_build_draws_its_fields() {
        let f = Build::new(&fig("frame-build"));
        let out = picture(&f);
        for want in [">c7<", ">38<", "FCS", "Destination port", "80 = 0x0050"] {
            assert!(out.contains(want), "{want}");
        }
        assert!(out.contains(r#"data-hit="f:ttl""#));
        assert_eq!(f.controls().len(), 4);
    }

    #[test]
    fn the_sum_reaches_all_ones() {
        let lesson = frames();
        let (mut f, wanted) = goal(&lesson, "ffff");
        assert!(!f.reached(&wanted));
        // Raise the checksum word's digits to 9a5a.
        for (digit, times) in [9, 10, 5, 10].into_iter().enumerate() {
            for _ in 0..times {
                f.act(&hit(&format!("d:5:{digit}")));
            }
        }
        assert!(!f.reached(&wanted), "not all words added yet");
        f.act(&press("all"));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        assert!(told(f.as_ref()).contains("check passes"));
        // Lowering wraps 0 to f.
        let mut g = Sum::new(&fig("frame-sum"));
        g.act(&choose("press", 1));
        g.act(&hit("d:5:0"));
        assert_eq!(g.words[5], 0xf000);
    }

    #[test]
    fn the_sum_folds_its_carries() {
        let mut f = Sum::new(&fig("frame-sum").set("start", "rfc1071"));
        let raws: Vec<u32> = f.running().iter().map(|r| r.0).collect();
        assert_eq!(raws, [0x0001, 0xf204, 0x1e6f9, 0x1ddf1]);
        assert_eq!(f.total(), 0xddf2);
        f.act(&press("next"));
        f.act(&press("next"));
        f.act(&press("next"));
        assert!(picture(&f).contains("0x1e6f9 → 0xe6fa"));
        assert!(picture(&f).contains("carry"));
        f.act(&press("next"));
        assert!(told(&f).contains("0xddf2"));
        assert!(told(&f).contains("0x220d"));
        f.act(&press("again"));
        assert_eq!(f.added, 0);
        let ip = Sum::new(&fig("frame-sum"));
        assert_eq!(ip.total(), 0x65a5);
        assert_eq!(!ip.total(), 0x9a5a);
    }

    #[test]
    fn wrapping_costs_what_the_rfcs_say() {
        let plain = Wrap::new(&fig("frame-wrap"));
        assert_eq!(plain.line(), 190);
        assert_eq!((plain.full_data(), plain.full_line()), (1448, 1538));
        let vx = Wrap::new(&fig("frame-wrap").set("vxlan", 1));
        assert_eq!(vx.line() - plain.line(), 50);
        assert_eq!(vx.full_data(), 1398);
        let lesson = frames();
        assert_eq!(asked(&lesson, "vxlan"), f64::from(vx.full_data()));
        let udp = Wrap::new(&fig("frame-wrap").set("udp", 1));
        assert_eq!(udp.full_data(), 1472);
        let six = Wrap::new(&fig("frame-wrap").set("v6", 1));
        assert_eq!(six.full_data(), 1428);
        let (mut f, wanted) = goal(&lesson, "worst");
        assert!(!f.reached(&wanted));
        f.act(&choose("l4", 1));
        f.act(&choose("net", 1));
        f.act(&press("vlan"));
        f.act(&press("vxlan"));
        assert!(!f.reached(&wanted), "UDP is smaller");
        f.act(&choose("l4", 0));
        assert!(f.reached(&wanted));
        assert_eq!(Wrap::worst(), 264);
        let out = told(f.as_ref());
        assert!(out.contains("264 bytes of line time, 37.9 % data"), "{out}");
        assert!(
            out.contains("1 378 bytes of data in 1 542 bytes, 89.4 %"),
            "{out}"
        );
        assert!(picture(f.as_ref()).contains("VXLAN header"));
        assert!(told(&plain).contains("190 bytes of line time, 52.6 % data"));
    }

    #[test]
    fn the_line_rates() {
        // The smallest frame at 10 Gb/s, and full frames at 200 Gb/s.
        assert_eq!(whole(frames_a_second(10, 84)), 14_880_952);
        assert_eq!(whole(frames_a_second(200, 1538)), 16_254_876);
        let f = Rate::new(&fig("frame-rate"));
        assert_eq!(f.line(), 1538);
        assert!((share(1448, 1538) - 94.148).abs() < 0.001);
        assert_eq!(f.time(), "1.230 µs");
        assert!(told(&f).contains("812 743 frames a second"), "{}", told(&f));
        // The smallest MTU, in steps of 4, under 1.5 million at 100 Gb/s.
        let smallest = (576..=9000)
            .step_by(4)
            .find(|mtu| frames_a_second(100, mtu + 38) < 1.5e6);
        assert_eq!(smallest, Some(8296));
        assert_eq!(whole(frames_a_second(100, 1538)), 8_127_438);
        assert_eq!(whole(frames_a_second(100, 9038)), 1_383_049);
        assert!((share(8948, 9038) - 99.0).abs() < 0.05);
        // With timestamps even a segment without data is 70 bytes, over
        // the 64-byte minimum, so nothing here is padded.
        let mut g = Rate::new(&fig("frame-rate").set("size", 3));
        assert_eq!((g.frame(), g.pad()), (70, 0));
        g.act(&choose("size", 2));
        assert_eq!(g.frame(), 134);
    }

    #[test]
    fn fewer_frames_at_100_gbps() {
        let lesson = frames();
        let (mut f, wanted) = goal(&lesson, "fewer");
        assert!(!f.reached(&wanted));
        f.act(&choose("rate", 3));
        assert!(!f.reached(&wanted));
        f.act(&set("mtu", 8292.0));
        assert!(!f.reached(&wanted));
        f.act(&set("mtu", 8296.0));
        assert!(f.reached(&wanted), "{}", told(f.as_ref()));
        f.act(&choose("size", 3));
        assert!(!f.reached(&wanted));
        assert!(picture(f.as_ref()).contains("1.5 M"));
    }

    #[test]
    fn the_running_example() {
        let lesson = frames();
        let bytes = 4_875_000_000u64;
        assert_eq!(bytes.div_ceil(1448), 3_366_713);
        assert_eq!(asked(&lesson, "perstep"), 3_366_713.0);
        assert_eq!(bytes.div_ceil(8948), 544_815);
        assert_eq!(bytes / 1500, 3_250_000);
        // 2 × 15 / 16 × 2.6 GB, and the times over 200 Gb/s.
        assert!((2.0 * 15.0 / 16.0 * 2.6 - 4.875_f64).abs() < 1e-9);
        let wire: f64 = 4.875e9 * 8.0 / 200e9;
        assert!((wire - 0.195).abs() < 1e-9);
        let framed = wire * 1538.0 / 1448.0;
        assert!((framed - 0.207).abs() < 0.0005, "{framed}");
        // 65 535 less IPv4, TCP and timestamps: loopback's advmss.
        assert_eq!(65_535 - 20 - 20 - 12, 65_483);
        assert_eq!(65_535 - 40, 65_495);
        // One 64-byte frame at 10 Gb/s every 67.2 ns.
        assert!((84.0 * 8.0 / 10.0 - 67.2_f64).abs() < 1e-9);
    }
}
