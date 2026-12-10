//! The lab: from a handshake to soft RoCE.
//!
//! Its material is under `learn/labs/networks`: six Python programs, the
//! standard library only, that build a SYN and a data segment field by field
//! and write them as a pcap file (`frame.py`), read pcap files back and check
//! their checksums and RoCEv2 headers (`readpcap.py`), run a TCP transfer
//! while reading `ss` (`transfer.py`), count system calls by write size
//! (`writes.py`), time round trips (`rtt.py`, lesson 7's script) and load a
//! core (`load.py`). Part one was run on a 2-core ARM server with Python
//! 3.14.4 and once more on laptopthree (x86-64); part two on the learner's
//! laptops laptopone and laptoptwo over their cable, on 10 December 2026
//! (Run 21 of the laptop runs). What could not be run is marked so. The
//! tests rebuild the quoted bytes, check their checksums and offsets, and
//! compute every answer.

use learn_types::{FigureSpec, Lesson};

use crate::kit::Figure;

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![lab()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(_spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    None
}

#[allow(clippy::too_many_lines)]
fn lab() -> Lesson {
    Lesson::new("networks", "lab", "From a handshake to soft RoCE", 90)
        .lab()
        .summary("Build a SYN byte by byte and write it as a pcap file, break its checksums on purpose, watch TCP's window and counters during a transfer, count system calls by write size, see a busy core move the tail of a round trip, then on two laptops capture a real handshake, fill the cable with iperf3, add delay and loss with netem, switch offloads and coalescing, and send RDMA over soft RoCE and read its headers.")
        .text(
            r#"This lab is the course at a terminal, in two parts.

**Part one** needs one Linux machine and no root: your server, or any Linux laptop. Six short Python programs, standard library only, build a frame byte by byte as *Frames, packets, segments* described it, write it into a capture file and read it back, and then look at real connections over loopback with the kernel's own counters. Every output quoted in part one came from a 2-core ARM server (aarch64, kernel 7.0, Python 3.14.4); where an x86 laptop printed something different, that is quoted too, from laptopthree (Ubuntu 26.04, kernel 7.0.0-48). Where a program also runs on your Mac, the step says so.

**Part two** needs two Linux machines joined by a cable, and root on both: your laptopone and laptoptwo, wired as 10.42.0.2 and 10.42.0.1. It captures a real handshake, measures the cable, adds delay and loss, changes offloads and interrupt coalescing, and sends RDMA over soft RoCE. Those steps were run on those two laptops on 10 December 2026, and their output is quoted with the laptop's name; what was not run, or did not work, is marked **not run** with the reason. Part two changes settings on the laptops' wired interfaces. Each such step first records the setting, and ends by restoring it and showing that it is restored."#,
        )
        .number(
            "syn",
            "Predict before you build it. A Linux laptop's SYN carries, after a 20-byte IPv4 header without options, a TCP header with these options in this order: MSS, SACK permitted, timestamps, one no-operation, window scale. How many bytes long is the whole Ethernet frame, as a capture holds it (no FCS)?",
            74.0,
            "bytes",
            "74. The options: MSS 4 bytes (kind, length, two bytes of value), SACK permitted 2 (kind and length only), timestamps 10 (kind, length, two 4-byte clocks), the no-op 1, window scale 3 (kind, length, the shift): 20 bytes, so the TCP header is 20 + 20 = 40 bytes, and its data offset says 10 words. Ethernet 14 + IPv4 20 + TCP 40 = 74.\n\nThe no-op is there to make the window scale end on a 4-byte boundary: 4 + 2 + 10 + 1 + 3 = 20. A capture holds no FCS (the card adds and strips it), so the 4 bytes of *Frames, packets, segments* are not in the 74; on the wire the frame is 78, padding is not needed (Ethernet's minimum is 60 without the FCS), and its line time is 98 bytes with preamble and gap.",
        )
        .hint("Add up each option's bytes: kind, length (except for the no-op) and value.")
        .task(
            r##"**Get the lab, and build a SYN.** From the root of the repository, on the machine you use for part one:

```bash
cp -r learn/labs/networks ~/networks-lab
```

```bash
cd ~/networks-lab
```

Read `README.md`, then `frame.py`: `checksum` is lesson 1's, `tcp` and `ipv4` pack each header with `struct` and fill in its checksum, and `frames` builds the SYN and the first data segment after the handshake (iperf3 sends a 37-byte cookie first; the frame carries one of the script's own). The addresses are the documentation ranges of RFC 9542 and RFC 5737, the port is iperf3's 5201, and the option values are what Linux sends: MSS 1460, and window scale 10, since `tcp_rmem`'s largest buffer here is 32 MiB, 2²⁵ (*TCP: reliability and congestion control*). Run it:

```bash
python3 -I frame.py
```

```
frame 1: SYN, 74 bytes; IPv4 checksum 0x9a57, TCP checksum 0x65d7
00000000: 0000 5e00 5302 0000 5e00 5301 0800 4500  ..^.S...^.S...E.
00000010: 003c 1c46 4000 4006 9a57 c000 020a c000  .<.F@.@..W......
00000020: 0214 c738 1451 6b8b 4567 0000 0000 a002  ...8.Qk.Eg......
00000030: faf0 65d7 0000 0204 05b4 0402 080a 0012  ..e.............
00000040: d687 0000 0000 0103 030a                 ..........
frame 2: data, 103 bytes; IPv4 checksum 0x9a39, TCP checksum 0xcaa6
00000000: 0000 5e00 5302 0000 5e00 5301 0800 4500  ..^.S...^.S...E.
00000010: 0059 1c47 4000 4006 9a39 c000 020a c000  .Y.G@.@..9......
00000020: 0214 c738 1451 6b8b 4568 327b 23c7 8018  ...8.Qk.Eh2{#...
00000030: 01f6 caa6 0000 0101 080a 0012 d688 0009  ................
00000040: fbf1 6c65 6172 6e6e 6574 776f 726b 736c  ..learnnetworksl
00000050: 6162 636f 6f6b 6965 6162 6364 6566 6768  abcookieabcdefgh
00000060: 696a 6b6c 6d6e 00                        ijklmn.
```

laptopthree, an x86 laptop, printed the same bytes: `struct` packs `!` formats in network byte order on every machine, so a Mac should too (not tried). With *Frames, packets, segments* beside you, read the SYN by offset:

- 0 to 13, Ethernet: destination `00:00:5e:00:53:02`, source `…:53:01`, type `08 00`, IPv4.
- 14, IPv4: `45` (version 4, 5 words), `00`, total length `00 3c` = 60 (20 + 40), identification `1c 46`, `40 00` (DF set), TTL `40` = 64, protocol `06`, checksum `9a 57`, then 192.0.2.10 and 192.0.2.20.
- 34, TCP: ports `c7 38` = 51 000 and `14 51` = 5 201; sequence number `6b 8b 45 67`; acknowledgement number 0 (no ACK flag yet); `a0`: a data offset of 10 words, 40 bytes; flags `02`, SYN alone; window `fa f0` = 64 240; checksum `65 d7`; urgent pointer 0.
- 54, the options: `02 04 05 b4` MSS 1 460; `04 02` SACK permitted; `08 0a` and two clocks, the sender's and a zero echo; `01` a no-op; `03 03 0a` window scale 10.

The window in a SYN is never scaled (RFC 7323), so 64 240 is the real window: 44 segments of 1 460, the largest such multiple under 65 535. In frame 2, after the handshake, `01 f6` = 502 is scaled: 502 × 2¹⁰ bytes. Its options are two no-ops and the timestamps, 12 bytes, as on every later segment."##,
        )
        .choice(
            "flip",
            "Predict before the next task. `frame.py --flip ttl` raises the SYN's TTL from 64 to 65 after both checksums were computed; `--flip data` changes one bit of the data segment's first data byte. A receiver checks both checksums of both frames. What fails?",
            &[
                "The TTL flip fails only the SYN's IPv4 checksum; the data flip fails only the data segment's TCP checksum",
                "The TTL flip fails both checksums of the SYN, since the TCP checksum covers the IP header",
                "The data flip fails the IPv4 and the TCP checksum of the data segment",
                "Neither fails: one bit is too little for a 16-bit sum to notice",
            ],
            0,
            "The IPv4 checksum covers the IPv4 header only; the TCP checksum covers the TCP header, the data and the pseudo-header, which holds the addresses, the protocol and the length but not the TTL. So the TTL is under the first sum only, and the data under the second only. One flipped bit always changes a ones'-complement sum: here the TTL is the high byte of its 16-bit word, so the sum moves by 0x100 and comes to `0100` instead of `ffff`; the data byte is also a high byte, so the same.\n\nThe tempting second answer forgets why routers may lower the TTL: if the TCP checksum covered it, every router would have to fix the TCP checksum too, not just IPv4's, as *Frames, packets, segments* showed with its own TTL.",
        )
        .hint("Which header's sum covers the TTL? Is the TTL in TCP's pseudo-header?")
        .task(
            r##"**A capture file, read back.** Write the two frames as a pcap file, the format `tcpdump -w` writes:

```bash
python3 -I frame.py --pcap lab.pcap
```

It ends with `wrote lab.pcap: 24 + 2 x 16 bytes of headers + 177 bytes of frames`. Look at the first 40 bytes:

```bash
xxd -l 40 lab.pcap
```

```
00000000: d4c3 b2a1 0200 0400 0000 0000 0000 0000  ................
00000010: 0000 0400 0100 0000 106a 1a6b 0000 0000  .........j.k....
00000020: 4a00 0000 4a00 0000                      J...J...
```

The layout is draft-ietf-opsawg-pcap-09 (September 2026), still an Internet-Draft, intended as Historic: it writes down the format libpcap has used for decades. The file header is 24 bytes: the magic number `a1b2c3d4`, here as `d4 c3 b2 a1`, since every field is in the writer's byte order and this machine is little-endian (a reader sees which order from the magic); version 2 and 4; two reserved words of zero; the snapshot length, `00 00 04 00` read backwards, 262 144; the link type, 1, Ethernet. Then each frame's 16-byte record: seconds `6b1a6a10` (2026-12-10 09:00 UTC), microseconds 0, captured length `4a` = 74 and original length 74. Then the 74 bytes, unpadded. Now read it with `readpcap.py` (read it first: `records` is the format, `frame` the headers):

```bash
python3 -I readpcap.py lab.pcap
```

```
lab.pcap: pcap 2.4, little-endian, link type 1, snaplen 262144, timestamps in us
frame 1: 74 bytes (of 74), at 1796893200.000000
  Ethernet 00:00:5e:00:53:01 > 00:00:5e:00:53:02, type 0x0800 IPv4
  IPv4 192.0.2.10 > 192.0.2.20, header 20, total 60, ttl 64, protocol 6, checksum 0x9a57: ok
  TCP  51000 > 5201, header 40 bytes, flags SYN
       seq 1804289383, ack 0, window 64240, 0 bytes of data
       options MSS=1460 SACK_PERM TS=1234567,0 NOP WS=10
       checksum 0x65d7: ok
frame 2: 103 bytes (of 103), at 1796893200.001000
  Ethernet 00:00:5e:00:53:01 > 00:00:5e:00:53:02, type 0x0800 IPv4
  IPv4 192.0.2.10 > 192.0.2.20, header 20, total 89, ttl 64, protocol 6, checksum 0x9a39: ok
  TCP  51000 > 5201, header 32 bytes, flags PSH|ACK
       seq 1804289384, ack 846930887, window 502, 37 bytes of data
       options NOP NOP TS=1234568,654321
       checksum 0xcaa6: ok
```

"ok" means the sum over the header (for TCP, with the pseudo-header) is `ffff`. Now the damage you predicted:

```bash
python3 -I frame.py --pcap bad.pcap --flip ttl
```

```bash
python3 -I readpcap.py bad.pcap --brief
```

```
bad.pcap: pcap 2.4, little-endian, link type 1, snaplen 262144, timestamps in us
   1 192.0.2.10 > 192.0.2.20 ip BAD (sums to 0100) TCP 51000 > 5201 [SYN] seq 1804289383 len 0 csum ok
   2 192.0.2.10 > 192.0.2.20 ip ok TCP 51000 > 5201 [PSH|ACK] seq 1804289384 len 37 csum ok
```

```bash
python3 -I frame.py --pcap bad.pcap --flip data
```

```bash
python3 -I readpcap.py bad.pcap --brief
```

```
bad.pcap: pcap 2.4, little-endian, link type 1, snaplen 262144, timestamps in us
   1 192.0.2.10 > 192.0.2.20 ip ok TCP 51000 > 5201 [SYN] seq 1804289383 len 0 csum ok
   2 192.0.2.10 > 192.0.2.20 ip ok TCP 51000 > 5201 [PSH|ACK] seq 1804289384 len 37 csum BAD (sums to 0100)
```

Linux would drop the first SYN in IP, counting it in `InHdrErrors`, and the second segment in TCP, counting it in `InCsumErrors` of the `Tcp:` line of `/proc/net/snmp`. Nothing so far needs Linux: these two programs should run on a Mac as they are (not tried there)."##,
        )
        .multi(
            "ssfields",
            "Predict before the next task. `transfer.py loop` sends 64 KiB writes over loopback for 3 s and prints the sending socket's state from `ss` every half second, starting right after the connection opens. Which of these will change during the run?",
            &[
                "cwnd, from its initial 10",
                "bytes_acked",
                "rto, which falls towards the tiny loopback round trip",
                "the congestion control, from cubic to something else",
                "ssthresh, which gets a value although nothing is lost",
            ],
            &[0, 1, 4],
            "`cwnd` starts at Linux's 10 segments and grows in slow start; `bytes_acked` grows with every ACK. `ssthresh` gets a value with no loss at all: CUBIC's hybrid slow start ends slow start when the ACKs show the path is full and sets ssthresh = cwnd, as *TCP: reliability and congestion control* explained for its `ssthresh:29`.\n\nThe RTO stays near 200 ms: Linux's floor is on the variance term, so with an SRTT of some 30 µs the RTO is that plus 200 ms, about 200.03 ms. The kernel keeps the RTO in jiffies, rounding up (`usecs_to_jiffies` in `__tcp_set_rto`, include/net/tcp.h), and a jiffy is 1 ms on this server (`CONFIG_HZ=1000`): 201 jiffies, printed `201`. The congestion control is fixed per socket when it is created (the sysctl's default, or `TCP_CONGESTION`), and nothing in a transfer changes it.",
        )
        .hint("Which of these does Linux keep at a floor, and which is set once per socket?")
        .task(
            r##"**A transfer, as the kernel sees it.** Read `transfer.py`: `send` writes for the given seconds and asks `ss -tniH` about its own connection each half second; `snmp` reads the `Tcp:` lines of `/proc/net/snmp` before and after. This needs Linux: a Mac has no `ss` and no `/proc`. First the raw counters, two lines of names and values:

```bash
grep '^Tcp:' /proc/net/snmp
```

```
Tcp: RtoAlgorithm RtoMin RtoMax MaxConn ActiveOpens PassiveOpens AttemptFails EstabResets CurrEstab InSegs OutSegs RetransSegs InErrs OutRsts InCsumErrors
Tcp: 1 200 120000 -1 387934 365532 2085 2232 48 9596204 10795242 918 5 9409 0
```

Machine-wide, since the machine started: 918 segments were retransmitted, over all interfaces. Now the transfer:

```bash
python3 -I transfer.py loop
```

```
   t  cc             rto          rtt         cwnd     ssthresh  bytes_acked      retrans
 0.0  cubic          201  0.097/0.084           10            -        65537            -
 0.5  cubic          201  0.029/0.002           53           53   1466826753            -
 1.0  cubic          201  0.028/0.004           53           53   2835152897            -
 1.5  cubic          201  0.029/0.002           53           53   4182638593            -
 2.0  cubic          201   0.03/0.001           53           53   5560008705            -
 2.5  cubic          201  0.028/0.004           53           53   6959005697            -
sent 8392605696 bytes in 3.0 s, 22380 Mb/s
whole machine, /proc/net/snmp: OutSegs +347721, InSegs +347665, RetransSegs +0
```

`rtt` is SRTT/RTTVAR in milliseconds: about 30 µs. `cwnd` left 10 within half a second and stopped where hybrid slow start set `ssthresh`; earlier runs on the same server stopped at 29 and then grew to 69 in congestion avoidance, and laptopthree's stayed at 20: where it stops depends on how fast the ACKs come back, so yours will differ. `bytes_acked` starts at 65 537: one 64 KiB write and the SYN's sequence number. The rate is a loopback rate (an MTU of 65 536, no wire): about 22 Gb/s here and 44 Gb/s on laptopthree, a number about memory and cores, not about any network. `retrans` printed `-` throughout: `ss` shows the field only once there has been a retransmission. And loopback carried the segments: look at its counters before and after a shorter run,

```bash
ip -s link show lo
```

```bash
python3 -I transfer.py loop --seconds 1
```

```bash
ip -s link show lo
```

The RX packets line went from 4 946 989 to 5 027 833 here, 80 844 packets, while the run's `/proc/net/snmp` line said `OutSegs +80892, InSegs +80892`: the 48 more are TCP segments the rest of the machine sent on its other interfaces meanwhile (my reading: the counters are machine-wide). TX equals RX on `lo`, since everything it sends it receives. Last, what loopback offloads:

```bash
ethtool -k lo
```

The lines that matter:

```
rx-checksumming: on [fixed]
tx-checksumming: on
tcp-segmentation-offload: on
generic-segmentation-offload: on
generic-receive-offload: on
loopback: on [fixed]
```

`[fixed]` marks a feature the driver does not let you change. Receive checksumming is on and fixed: loopback's driver marks every packet as already checked, so no checksum is computed or verified on `lo` at all (*Frames, packets, segments*). With an MTU of 65 536 a loopback segment already holds up to 65 483 bytes (*Frames, packets, segments*), so segmentation offload has little to cut there."##,
        )
        .choice(
            "noretrans",
            "`RetransSegs` grew by 0 during the loopback transfer, as it usually does. Why does loopback usually retransmit nothing?",
            &[
                "Nothing is lost: the packet is handed from the sending socket to the receiving side of the same kernel, with no wire and no switch queue to overflow, and TCP retransmits only after a loss, or after a timer or probe that suspects one",
                "Checksums are not computed on loopback, so damaged segments are never detected and never resent",
                "With an MTU of 65 536 there are too few segments for one to be lost",
                "Retransmission is done by the network card, and loopback has none",
            ],
            0,
            "A retransmission needs a reason: three duplicate ACKs or a SACK hole (something was lost), the RTO firing, or a tail loss probe when no ACK came for about two round trips. On loopback `loopback_xmit` hands each packet to the receive path of the same kernel. It can be dropped only on the receiving side: in that backlog, if it overflows `net.core.netdev_max_backlog` (the second column of `/proc/net/softnet_stat`, *Where the kernel costs time*), or at a receiving socket out of memory (`TCPBacklogDrop` and `TCPRcvQDrop` in `/proc/net/netstat`, counted in tcp_ipv4.c and tcp_input.c).\n\n\"Usually\": *TCP: reliability and congestion control* once saw `bytes_retrans:53` on loopback, a piece sent twice when no ACK came for a couple of milliseconds, most likely a tail loss probe on a shared, busy machine. Nothing was lost; the receiver said so with a duplicate SACK. The checksum option is a true fact used wrongly: no checksum is checked on loopback, but no damage happens there either, and TCP's retransmission does not depend on it. The MTU option confuses how many segments there are with whether one is lost: a 3 s run still sent 347 721 of them. And retransmission is TCP's work, in the kernel, on every interface: a network card never resends a TCP segment.",
        )
        .hint("What makes TCP resend a segment? Which of those can happen inside one kernel?")
        .task(
            r##"**Write sizes and system calls.** Read `writes.py`: it sends 64 MiB over loopback with `send` in a loop, counting every call (each is one system call), while a thread receives with `recv` and counts too. 64 MiB in writes of 64 bytes is 67 108 864 / 64 = 1 048 576 writes; in writes of 1 MiB, 64. Run it three times:

```bash
python3 -I writes.py 64
```

```bash
python3 -I writes.py 4096
```

```bash
python3 -I writes.py 1048576
```

On the ARM server:

```
     64 B writes:  1048576 send calls,  47859 recv calls,  48144 data segments, 3.42 s, 0.02 GB/s
   4096 B writes:    16384 send calls,    345 recv calls,   1285 data segments, 0.07 s, 1.00 GB/s
1048576 B writes:       64 send calls,     78 recv calls,   1084 data segments, 0.03 s, 2.50 GB/s
```

On laptopthree:

```
     64 B writes:  1048576 send calls, 488827 recv calls, 488853 data segments, 7.92 s, 0.01 GB/s
   4096 B writes:    16384 send calls,   1984 recv calls,   2366 data segments, 0.07 s, 0.92 GB/s
1048576 B writes:       64 send calls,     92 recv calls,   1055 data segments, 0.01 s, 4.81 GB/s
```

The same bytes, and send calls exactly as computed: a blocking `send` of 1 MiB returned only when all of it was in the socket buffer, so one call each. The time follows the calls, not the bytes: 1 048 576 system calls, each a trip into the kernel with Python's own work around it, about 3.3 µs a call on the server (3.42 s / 1 048 576), make the 64-byte run a hundred times slower or more. TCP did not send a segment per write: the kernel joined writes (`tcp_autocorking` and Nagle's algorithm, *Where the kernel costs time*). How many it joined depends on how fast the receiver's ACKs came back: on the server about 1 400 bytes a segment, on laptopthree, whose receiving thread kept up, only about 140, with almost as many `recv` calls. Your counts will differ from both, and from run to run. The 1 MiB writer's 1 084 segments carry about 62 KB each (67 108 864 / 1 084), near loopback's largest segment, not the write size. On a Mac, `writes.py` should run and print `-` for the segments, since it asks `ss` (not tried)."##,
        )
        .choice(
            "tail",
            "Predict before the next task. `rtt.py` times 1 000 round trips between two threads of one process over loopback. You pin it to core 0 with `taskset -c 0`, and pin `load.py`, which spins without pause, to the same core. Compared with the same pinned run without the load, what moves?",
            &[
                "The tail (p99.9 and the maximum) rises a long way while the median hardly moves",
                "The median doubles and the tail stays where it was",
                "Every percentile doubles, since the core is shared by two programs",
                "Nothing: a round trip waits for the network, not for the CPU",
            ],
            0,
            "Most wake-ups still find the core at once: the thread that was waiting for its data has slept, and the scheduler lets a newly woken thread run soon over one that has been running all along. Now and then it does not, and the round trip waits until the spinning process's turn is over, milliseconds instead of microseconds. A few such waits among 1 000 samples sit exactly in the p99.9 and the maximum. (That is our reading of the runs below, not a claim about the scheduler's code.)\n\nThe tempting answer, everything doubles, would be right for a fair share of a CPU-bound job: two programs that both always want the core each get half of it. A round trip is not CPU-bound: its threads sleep almost all the time, and what the load costs it is the occasional wait for the core. The median-doubles answer has it the wrong way round: the typical wake-up still finds the core free, so the median barely moves, and the rare wait is what changes. And a round trip over loopback never leaves the machine: every step of it is code that needs a core, so a busy core does matter. It is lesson 7's lesson again from the other side: a busy core is invisible in the median and decides the tail.",
        )
        .hint("The round-trip threads mostly sleep. How often will a wake-up find the core taken?")
        .task(
            r##"**A round trip, and a busy core.** `rtt.py` is lesson 7's script, unchanged (read it again: 100 warm-up round trips, then 1 000 timed with `time.monotonic_ns`). Twice, as it is:

```bash
python3 -I rtt.py loop
```

On the server, twice (loopback, MTU 65 536, two shared cores):

```
1000 round trips of 64 bytes, in µs:
min 18.6  p50 21.7  p90 24.9  p99 133.0  p99.9 2430.7  max 2454.5  mean 38.8
1000 round trips of 64 bytes, in µs:
min 17.5  p50 20.4  p90 23.7  p99 65.0  p99.9 2023.9  max 2260.7  mean 31.4
```

and on laptopthree, idle, as the run record keeps them (its second lines only): `min 12.0 p50 13.5 p90 13.9 p99 17.9 p99.9 23.0 max 78.7 mean 13.5` and `min 12.0 p50 13.3 p90 13.6 p99 19.1 p99.9 74.1 max 80.5 mean 13.5`.

The server is shared with other work, so its tail is long even without your load. Now pin to core 0, without load:

```bash
taskset -c 0 python3 -I rtt.py loop
```

Then start the load on the same core in the background; it stops by itself after 5 s:

```bash
taskset -c 0 python3 -I load.py 5 &
```

and at once, while it spins:

```bash
taskset -c 0 python3 -I rtt.py loop
```

On the server, pinned without load and then with it:

```
1000 round trips of 64 bytes, in µs:
min 16.3  p50 18.8  p90 20.0  p99 38.8  p99.9 46.0  max 47.4  mean 19.3
1000 round trips of 64 bytes, in µs:
min 17.6  p50 21.0  p90 22.3  p99 670.5  p99.9 2263.5  max 2399.2  mean 40.5
```

On laptopthree, from the run record: pinned alone `min 10.7 p50 11.5 p90 12.0 p99 14.0 p99.9 15.4 max 15.5 mean 11.6`, and with the load `min 11.4 p50 12.9 p90 13.5 p99 16.0 p99.9 3090.2 max 3199.6 mean 22.4`.

The median moved by a microsecond or two; the p99.9 went from 15 µs to 3 ms on laptopthree, from 46 µs to 2.3 ms on the server, and on the server the p99 too. A second loaded run on each gave the same shape (p99.9 2 249.7 and 3 164.6 µs). The mean doubled because of a handful of samples, describing no round trip that happened. A Mac has no `taskset`: run `load.py` beside `rtt.py` unpinned, and with several cores free the effect should be small or absent (not tried), which is the point of pinning here."##,
        )
        .text(
            r#"**Part two: two laptops and a cable.** From here on you need root on two Linux machines joined by a cable. On laptopone and laptoptwo the wired interfaces are `enp3s0` and `enp2s0f1`, addressed 10.42.0.2 and 10.42.0.1; on other machines find yours with `ip -br addr` and never guess, since every `tc`, `ethtool` and `tcpdump` command below names the interface. Copy `~/networks-lab` to both laptops (with `scp -r` or a clone of the repository).

Install the tools on both from Ubuntu's archive: `sudo apt install tcpdump iperf3 ethtool rdma-core ibverbs-utils rdmacm-utils perftest`. On 10 December all but `tcpdump` (4.99.6-1) and `rdmacm-utils` (61.0-2ubuntu3) were already there: ethtool 6.19, iperf3 3.20, rdma-core 61.0, perftest 25.01.0. The flags used below were checked in the man pages these packages install (the laptops have no `man` program; `zcat /usr/share/man/man8/tcpdump.8.gz` shows a page's source). A Mac can be only an `iperf3` peer (`brew install iperf3`; not tried): it has no `ss`, no `tc` and no RDMA.

Work from a session that does not cross the cable: the netem step delays and drops packets on the wired interface, and a session over the cable would be delayed with them. Never run a command of part two against the interface your session comes in on, and leave the Wi-Fi interface alone: every command names the wired interface, the one `ip route get 10.42.0.1` prints. (On 10 December the sessions came in over the tailnet, `dev tailscale0`.) Before any change, record what you will change, on each laptop (laptopone shown):

- `tc qdisc show dev enp3s0`: on both, `qdisc fq_codel 0: root refcnt 2 limit 10240p flows 1024 quantum 1514 target 5ms interval 100ms memory_limit 32Mb ecn drop_batch 64`;
- `ethtool -k enp3s0 > ~/networks-lab/k-before.txt` and `ethtool -c enp3s0 > ~/networks-lab/c-before.txt`;
- `sysctl net.ipv4.tcp_congestion_control`: `cubic` on both.

Nothing below changes that sysctl: the congestion control is chosen per socket."#,
        )
        .task(
            r##"**Capture a handshake, then fill the cable.** On laptoptwo, a server that takes one client and exits:

```bash
iperf3 -s -1
```

On laptopone, in a second terminal, in `~/networks-lab`: a capture of at most 8 packets to or from port 5201 on the wired interface. `-Z $USER` makes tcpdump drop root and write the file as you, so that you can read and delete it:

```bash
sudo timeout 30 tcpdump -i enp3s0 -Z $USER -w hs.pcap -c 8 'tcp port 5201'
```

and in the first terminal on laptopone:

```bash
iperf3 -c 10.42.0.1 -t 1
```

tcpdump stops after 8 packets (`8 packets captured`, `53 packets received by filter`, `0 packets dropped by kernel`). Read the file with your parser (the MAC addresses are replaced here):

```bash
python3 -I readpcap.py hs.pcap
```

The run record keeps frames 1 and 2 as printed, without the file line and without frame 2's Ethernet line:

```
frame 1: 74 bytes (of 74), at 1796870867.452249
  Ethernet xx:xx:xx:xx:xx:xx > xx:xx:xx:xx:xx:xx, type 0x0800 IPv4
  IPv4 10.42.0.2 > 10.42.0.1, header 20, total 60, ttl 64, protocol 6, checksum 0xe65a: ok
  TCP  41078 > 5201, header 40 bytes, flags SYN
       seq 3744985459, ack 0, window 64240, 0 bytes of data
       options MSS=1460 SACK_PERM TS=1268607253,0 NOP WS=10
       checksum 0x1485: BAD (sums to 15f5)
frame 2: 74 bytes (of 74), at 1796870867.452970
  IPv4 10.42.0.1 > 10.42.0.2, header 20, total 60, ttl 64, protocol 6, checksum 0x2666: ok
  TCP  5201 > 41078, header 40 bytes, flags SYN|ACK
       seq 3438619663, ack 3744985460, window 65160, 0 bytes of data
       options MSS=1460 SACK_PERM TS=3444928547,1268607253 NOP WS=10
       checksum 0xc468: ok
```

and the rest only in short: frame 3, the ACK, `TCP 41078 > 5201, header 32 bytes, flags ACK, seq 3744985460, ack 3438619664, window 63, options NOP NOP TS=1268607254,3444928547, checksum 0x147d: BAD (sums to 22fc)`; frame 4, 103 bytes, `flags PSH|ACK, window 63, 37 bytes of data, checksum 0x14a2: BAD (sums to 6422)`; frame 5, laptoptwo's ACK, `checksum 0xf159: ok`. Frames 6 to 8 are cut. Your own run prints every frame in the full form that `lab.pcap` showed in part one.

Lay frame 1 beside the SYN you built: 74 bytes, the same options in the same order, MSS 1460, window 64 240, window scale 10. What differs is what a script cannot know: the port the kernel picked, the sequence number and timestamp it drew, the IP identification, the addresses, and so the checksums. Frame 2 is laptoptwo's SYN-ACK: its own sequence number, and an acknowledgement number of laptopone's plus one, 3 744 985 460, the next byte it expects; frame 3 the ACK, window 63 scaled by 2¹⁰; frame 4 the 37-byte cookie, as in your frame 2. Now tcpdump's own reading, with the bytes from the IP header on (`-X` leaves out the link-level header, `-n` prints numbers, not names):

```bash
tcpdump -r hs.pcap -X -n -c 4
```

The record keeps the hex of the first packet and the last three hex lines of the fourth; the rest of the hex is cut:

```
03:47:47.452249 IP 10.42.0.2.41078 > 10.42.0.1.5201: Flags [S], seq 3744985459, win 64240, options [mss 1460,sackOK,TS val 1268607253 ecr 0,nop,wscale 10], length 0
	0x0000:  4500 003c 400b 4000 4006 e65a 0a2a 0002  E..<@.@.@..Z.*..
	0x0010:  0a2a 0001 a076 1451 df37 f173 0000 0000  .*...v.Q.7.s....
	0x0020:  a002 faf0 1485 0000 0204 05b4 0402 080a  ................
	0x0030:  4b9d 6915 0000 0000 0103 030a            K.i.........
03:47:47.452970 IP 10.42.0.1.5201 > 10.42.0.2.41078: Flags [S.], seq 3438619663, ack 3744985460, win 65160, options [mss 1460,sackOK,TS val 3444928547 ecr 1268607253,nop,wscale 10], length 0
03:47:47.453044 IP 10.42.0.2.41078 > 10.42.0.1.5201: Flags [.], ack 1, win 63, options [nop,nop,TS val 1268607254 ecr 3444928547], length 0
03:47:47.453079 IP 10.42.0.2.41078 > 10.42.0.1.5201: Flags [P.], seq 1:38, ack 1, win 63, options [nop,nop,TS val 1268607254 ecr 3444928547], length 37
	0x0030:  cd55 7023 746d 7235 7666 706f 3276 786e  .Up#tmr5vfpo2vxn
	0x0040:  7032 6c6b 7163 6b6b 6b34 706f 3561 3273  p2lkqckkk4po5a2s
	0x0050:  6662 7963 7269 7962 00                   fbycriyb.
```

36 characters and a zero byte, 37, as `frame.py` assumed. The same bytes as your parser read, from offset 14. Now the cable. On laptoptwo, a server that stays:

```bash
iperf3 -s
```

On laptopone, one stream, four, the reverse direction, and UDP at 500 Mb/s, 5 s each:

```bash
iperf3 -c 10.42.0.1 -t 5
```

```bash
iperf3 -c 10.42.0.1 -t 5 -P 4
```

```bash
iperf3 -c 10.42.0.1 -t 5 -R
```

```bash
iperf3 -c 10.42.0.1 -u -b 500M -t 5
```

On laptopone, as the run record keeps them: the first run's first interval and its summary, the `-P 4` and `-R` summaries condensed to one line each, and the UDP summary:

```
[  5]   0.00-1.00   sec   114 MBytes   953 Mbits/sec    0    375 KBytes
...
[  5]   0.00-5.00   sec   563 MBytes   944 Mbits/sec    0            sender
[  5]   0.00-5.00   sec   562 MBytes   941 Mbits/sec                  receiver
-P 4:  [SUM]   0.00-5.00   sec   565 MBytes   948 Mbits/sec    0   sender / 561 MBytes 941 Mbits/sec receiver
-R:    563 MBytes 944 Mbits/sec 0 sender / 561 MBytes 941 Mbits/sec receiver
-u -b 500M:
[  5]   0.00-5.00   sec   298 MBytes   500 Mbits/sec  0.000 ms  0/215860 (0%)  sender
[  5]   0.00-5.00   sec   298 MBytes   500 Mbits/sec  0.016 ms  0/215860 (0%)  receiver
```

941 Mb/s at the receiver every time, the cable's goodput of *Measuring a network* (1 000 × 1 448 / 1 538), with no retransmission (`0` in the `Retr` column); one stream fills it, four share it, and the reverse direction is the same. The UDP run lost none of 215 860 datagrams with a jitter of 16 µs. Lesson 7's run at 1 200 Mb/s stalled the sender's card for five seconds: stay well under the line rate with `-b` on these laptops. Leave the server running."##,
        )
        .choice(
            "outbad",
            "In the capture, `readpcap.py` found every TCP checksum of the frames laptopone **sent** BAD and every one of the frames it **received** ok, while every IPv4 checksum was ok. The SYN's TCP checksum field held `0x1485`, and its pseudo-header (10.42.0.2, 10.42.0.1, protocol 6, length 40) sums to `0x0a2a + 0x0002 + 0x0a2a + 0x0001 + 0x0006 + 0x0028`. What happened?",
            &[
                "Checksum offload: the capture saw the outgoing frames before the network card filled in the TCP checksum, and the kernel had left only the pseudo-header's sum in the field for the card to finish",
                "laptopone's kernel computes TCP checksums wrongly, and laptoptwo fixes them on arrival",
                "tcpdump damages the frames it captures on the way out",
                "The cable flipped bits in one direction only",
            ],
            0,
            "That sum is `0x1454 + 0x0031` = `0x1485`, exactly what the field held. With checksum offload the stack does not compute the checksum: it writes the pseudo-header's sum into the field and tells the card where the sum starts, and the card adds the header and the data and writes the result as the frame leaves (`tx-checksumming: on` in `ethtool -k`). A capture on the sending host copies the frame on its way to the driver, before the card has done that, so every outgoing TCP checksum looks wrong. Frames 3 and 4 hold `0x147d` and `0x14a2`: the same sum with lengths 32 and 69. The IPv4 checksum is computed by the kernel, so it is right.\n\nThe frames received from laptoptwo were captured after its card finished them and the cable carried them, so they check. Had the cable damaged bits, the Ethernet FCS would have failed first and the card would have dropped the frame; tcpdump would not even have seen it. A kernel that computed checksums wrongly would be caught by its own IPv4 sums and by every receiver, and nothing on the way fixes a TCP checksum: laptoptwo would have dropped these segments, yet the handshake completed. And tcpdump copies frames, it does not change them: what looks like damage is exactly the pseudo-header's sum, not noise.",
        )
        .hint("Compute the pseudo-header's sum yourself and compare it with the field. Who fills in the rest?")
        .choice(
            "reno",
            "Predict before the next task, by RFC 5681 and RFC 9438. A Reno flow and a CUBIC flow both have cwnd 20 segments when duplicate ACKs reveal a loss, at an RTT of 20 ms, where CUBIC runs in its Reno-friendly region (its estimate W_est grows by α_cubic ≈ 0.53 segments a round trip until it is back at W_max). Which is back at 20 segments first?",
            &[
                "Reno, after 10 round trips, against about 11.3 for CUBIC; and on average over many losses they come out about the same",
                "CUBIC, at once, because it is cut to 14 rather than 10",
                "CUBIC, because its window grows with time, not with round trips",
                "Reno, and it carries clearly more data on average because it grows faster",
            ],
            0,
            "Reno halves to 10 and adds one a round trip: 10 round trips. CUBIC cuts by β = 0.7, to 14, and in the Reno-friendly region grows at α_cubic = 3 × (1 − 0.7)/(1 + 0.7) ≈ 0.529 a round trip: 6 / 0.529 ≈ 11.3 round trips. RFC 9438 chose α_cubic exactly so that this smaller cut and slower growth give Reno's average rate: a gentler cut paid for by slower growth.\n\nCUBIC's cubic curve does not help here: K = ∛((20 − 14) / 0.4) ≈ 2.5 s, some 120 round trips at 20 ms, so W_cubic stays below W_est and W_est decides. \"At once\" mistakes the smaller cut for recovery. In the run that follows, the two came out within 10% of each other (18.0 and 16.5 MB in 15 s, one run each), which at this loss rate is no difference at all: two single runs of the same algorithm differed by 45% in lesson 7.",
        )
        .hint("Count round trips from the window after each cut, at each one's growth per round trip.")
        .task(
            r##"**Delay and loss with netem.** On laptoptwo, stop the iperf3 server (Ctrl-C) and start the lab's receiver:

```bash
python3 -I transfer.py serve 10.42.0.1 5202
```

On laptopone, add 20 ms of delay and 1% random loss to everything laptopone sends on the cable (`tc-netem(8)` of iproute2 6.19: `delay TIME`, `loss random PERCENT`, which the examples write as `loss 0.1%`), as one detached line that removes it again 90 s later by itself, so that a lost session cannot leave it behind:

```bash
nohup sudo sh -c 'tc qdisc add dev enp3s0 root netem delay 20ms loss 1% && sleep 90; tc qdisc del dev enp3s0 root' > netem.log 2>&1 &
```

(Run `sudo true` first if sudo asks for a password.) Check it:

```bash
tc qdisc show dev enp3s0
```

```
qdisc netem 8006: root refcnt 2 limit 1000 delay 20ms loss 1% seed …
```

(the seed, a long random number, is cut in the run record).

```bash
ping -c 5 -q 10.42.0.1
```

`rtt min/avg/max/mdev = 20.644/20.909/21.010/0.135 ms`: the delay applies one way, the round trip carries it once. Now 15 s with CUBIC, then 15 s with Reno, chosen for this socket alone:

```bash
python3 -I transfer.py send 10.42.0.1 5202 --seconds 15
```

```bash
python3 -I transfer.py send 10.42.0.1 5202 --seconds 15 --cc reno
```

Selected rows of each, as the run record keeps them:

```
   t  cc             rto          rtt         cwnd     ssthresh  bytes_acked      retrans
 0.0  cubic          221 20.797/10.398           10            -            1            -
 0.5  cubic          222 21.846/1.334           49           46      1992449          0/8
 1.0  cubic          223 22.776/4.056           22           21      3117545         0/16
 2.0  cubic          222  21.67/1.111           16            9      4598849         0/24
 4.0  cubic          230 29.522/10.914           16            8      7014113         0/37
 4.5  cubic          223 22.203/2.379            7            7      7270409         0/43
14.5  cubic          222  21.103/0.36           12           11     18033393        0/118
sent 19136512 bytes in 15.0 s, 10 Mb/s
whole machine, /proc/net/snmp: OutSegs +15879, InSegs +7657, RetransSegs +124
```

```
 0.0  reno           221 20.774/10.387           10            -            1            -
 0.5  reno           224 23.358/4.769           24           11      1298857         0/25
 1.5  reno           222 21.334/0.162           20            5      2406577         0/34
 5.5  reno           222  21.109/0.18           39           17      7945177         0/58
 8.5  reno           222 21.923/1.512           14            2     11242273         0/89
14.5  reno           223  22.293/2.42            9            7     16462313        0/147
sent 17891328 bytes in 15.0 s, 10 Mb/s
whole machine, /proc/net/snmp: OutSegs +15009, InSegs +7556, RetransSegs +158
```

The window saws: up, cut, up, between about 7 and 49 segments, never near the 941 Mb/s the cable carries. The RTO is the SRTT plus Linux's 200 ms floor. `retrans` reads `0/118`: none outstanding now, 118 so far. "sent" counts what went into the socket, including what was still in flight at the end; `bytes_acked` is what arrived, 18.0 MB for CUBIC and 16.5 MB for Reno, about 9.9 and 9.1 Mb/s over the 14.5 s. The Mathis model of *TCP: reliability and congestion control* gives 1 448 × 8 / 0.0209 s × 1.22 / √0.01 ≈ 6.8 Mb/s for one loss in a hundred packets. The netem counters say how many it really dropped:

```bash
tc -s qdisc show dev enp3s0
```

The run record keeps its counters line only (the qdisc line and the `backlog` line are cut):

```
 Sent 38716428 bytes 25582 pkt (dropped 140, overlimits 0 requeues 0)
```

140 drops against 25 582 packets sent: 0.54% if they are the same units, not 1%, as in lesson 7, where netem also seemed to drop fewer than it was set to. A possible reason, read from the source at Linux 7.0 and not tested here: TCP hands the qdisc GSO packets, several segments in one (`sk_setup_caps` in net/core/sock.c gives every TCP socket `NETIF_F_GSO`); `netem_enqueue` (net/sched/sch_netem.c) draws one loss event per packet it is given and counts each in `dropped`, before the packet is queued; and `Sent … pkt` is counted at dequeue in segments (`qdisc_bstats_update`, which adds the packet's `pkt_segs`). 38 716 428 bytes / 25 582 is 1 513 bytes a packet, one wire segment each. So 140 / 25 722 would mix units, and each drop lost several segments: the two runs' `RetransSegs` add up to 282, about two for each drop. With p = 0.0054, as if it were per segment, the model gives about 9.2 Mb/s, close to what both got. Wait until the 90 s are over, and check that the qdisc is the one you recorded:

```bash
tc qdisc show dev enp3s0
```

`qdisc fq_codel 0: root refcnt 2 limit 10240p flows 1024 quantum 1514 target 5ms interval 100ms memory_limit 32Mb ecn drop_batch 64`, as before. To remove netem at once instead: `sudo tc qdisc del dev enp3s0 root`. Stop the receiver on laptoptwo with Ctrl-C, and start `iperf3 -s` there again for the next task."##,
        )
        .task(
            r##"**Offloads and interrupt coalescing.** On laptopone, which will receive (`-R`), read what the card offers. In `ethtool -k`, `[fixed]` beside a feature means the driver will not change it, and in `ethtool -c`, `n/a` means the driver has no such setting:

```bash
ethtool -k enp3s0 | grep -E '^(tcp-segmentation-offload|generic-receive-offload):'
```

On laptopone the run record has `tcp-segmentation-offload: on` and `generic-receive-offload: on`; on laptoptwo TSO was off.

```bash
ethtool -c enp3s0
```

The record has it in short, the same on both laptops: rx-usecs 0, rx-frames 1, tx-usecs 0, tx-frames 1, adaptive coalescing n/a. The Realtek `r8169` driver offers a timer and a frame count, nothing adaptive, and is set to an interrupt per frame. Its one interrupt line in `/proc/interrupts` ends in `enp3s0`: `57: … IR-PCI-MSIX-0000:03:00.0 0-edge enp3s0` in the record, every count of it on CPU10. This sums its counts over laptopone's 16 CPUs (fields 2 to 17; use 1 + `nproc` on yours):

```bash
awk '/enp3s0/ {s=0; for (i=2; i<=17; i++) s+=$i; print s}' /proc/interrupts
```

Read it, and the frames the driver received, `cat /sys/class/net/enp3s0/statistics/rx_packets`, before and after each of three 5 s runs of `iperf3 -c 10.42.0.1 -t 5 -R`: as found, then after

```bash
sudo ethtool -K enp3s0 gro off tso off
```

and then also after

```bash
sudo ethtool -C enp3s0 rx-usecs 50
```

which the driver took. The run record, with the commands as headings:

```
## as found (tso on, gro on)       941 Mbits/sec receiver   interrupts +22, rx_packets +406688
## sudo ethtool -K enp3s0 gro off tso off
                                  941 Mbits/sec receiver   interrupts +14, rx_packets +406716
## sudo ethtool -C enp3s0 rx-usecs 50   (exit 0; ethtool -c then: rx-usecs 50, rx-frames 0, tx-usecs 0, tx-frames 1)
                                  941 Mbits/sec receiver   interrupts +15, rx_packets +406731
```

406 688 frames and 22 interrupts: not one interrupt per frame, as `rx-usecs 0` would make you expect, but one per some 18 000 frames. The card's setting is not the whole story. NAPI keeps the interrupt masked while it polls, and on these laptops `/sys/class/net/enp3s0/napi_defer_hard_irqs` is 1 and `gro_flush_timeout` 20000 ns, the software coalescing of *Where the kernel costs time*: after a poll the kernel keeps the interrupt off and polls again from a timer 20 µs later, and at 941 Mb/s, a frame every 12.3 µs, there is always something waiting, so the interrupt is hardly ever needed. Those two values are not this laptop's tuning: `r8169` calls `netdev_sw_irq_coalesce_default_on` (drivers/net/ethernet/realtek/r8169_main.c), which sets `gro_flush_timeout` to 20000 and `napi_defer_hard_irqs` to 1 unless the kernel is built for real time (net/core/dev.c, Linux 7.0). That this is why there were so few interrupts is our reading of the counts, not measured. A hardware timer has nothing left to save, and the 941 Mb/s did not move: a 1 Gb/s link does not tax this processor. On a 100 Gb/s card the same experiment would be a different story, as lesson 3 counted. GRO off made no difference to the rate here either; what it costs is CPU, which these runs did not measure.

Now restore exactly what you recorded. The commands below are laptopone's values; set each back to what `k-before.txt` and `c-before.txt` say on your machine (laptoptwo, for one, had TSO off):

```bash
sudo ethtool -C enp3s0 rx-usecs 0 rx-frames 1
```

```bash
sudo ethtool -K enp3s0 gro on tso on
```

That prints `Actual changes:`, and among them `tx-tcp-mangleid-segmentation: on`: turning TSO on also turned on a sub-feature that was off. Set it back:

```bash
sudo ethtool -K enp3s0 tx-tcp-mangleid-segmentation off
```

```bash
ethtool -k enp3s0 > ~/networks-lab/k-after.txt
```

```bash
diff ~/networks-lab/k-before.txt ~/networks-lab/k-after.txt
```

```bash
ethtool -c enp3s0 > ~/networks-lab/c-after.txt
```

```bash
diff ~/networks-lab/c-before.txt ~/networks-lab/c-after.txt
```

Both `diff`s print nothing: the same features and the same coalescing as before (the record: `both same`). `ethtool -K` and `-C` last until the next reboot or the next change; nothing here is saved."##,
        )
        .number(
            "bth",
            "Predict before the next task. A RoCEv2 packet over IPv4 with no VLAN tag carries, after the UDP header, InfiniBand's 12-byte Base Transport Header: opcode (1 byte), flags (1), partition key (2), a byte of ECN bits and reserved bits, the destination queue pair number (3 bytes), then the PSN word (4). At which byte of the Ethernet frame, counting from 0, does the destination QP number begin?",
            47.0,
            "",
            "Ethernet 14 + IPv4 20 + UDP 8 = 42: the BTH starts at byte 42. Inside it, opcode 0, flags 1, partition key 2 and 3, reserved 4, and the QP number 5 to 7: 42 + 5 = 47. tcpdump's `-X` starts at the IP header, so there it is at 20 + 8 + 5 = 33, `0x21`.\n\nThe tempting 46 takes the QP number as the whole 4-byte word starting after the partition key; its first byte holds the FECN and BECN congestion bits and six reserved bits (`BTH_FECN_MASK`, `BTH_BECN_MASK`, `BTH_RESV6A_MASK` in rxe_hdr.h), and the number is the 24 bits after it. This is the arithmetic of *Frames, packets, segments*: each header in front tells you where the next one begins.",
        )
        .hint("Where does the BTH start, after Ethernet, IPv4 and UDP? Then count inside it.")
        .task(
            r##"**Soft RoCE.** Both laptops need the `rdma_rxe` module and an RDMA link on the wired interface, as root (laptoptwo has Secure Boot on, and Ubuntu's `rdma_rxe` was loaded there all the same):

```bash
sudo modprobe rdma_rxe
```

```bash
sudo rdma link add rxe0 type rxe netdev enp3s0
```

(`enp2s0f1` on laptoptwo; the form `rdma link add NAME type TYPE netdev NETDEV` is `rdma-link(8)`'s.) On 10 December `rxe0` already existed on both laptops from an earlier run, so these two were not run again; on 9 December they made it (Run 3 of the laptop runs). Look at it:

```bash
rdma link show
```

```
link rxe0/1 state ACTIVE physical_state LINK_UP netdev enp3s0
```

```bash
ibv_devinfo -d rxe0
```

prints `transport: InfiniBand (0)`, `fw_ver: 0.0.0`, `vendor_id: 0xffffff`, `state: PORT_ACTIVE (4)`, `max_mtu: 4096 (5)`, `active_mtu: 1024 (3)` and `link_layer: Ethernet`. `ibv_devinfo -d rxe0 -v` also shows the GID table: entry 1 is `::ffff:10.42.0.2, RoCE v2`, the IPv4 address in IPv6 form, which is why the commands below say `-x 1`. First the connection manager's ping, `rping` from `rdmacm-utils`: the server binds to its address with `-a`, `-v` prints the data, `-C 10` stops after ten messages. On laptoptwo:

```bash
rping -s -a 10.42.0.1 -v -C 10
```

On laptopone:

```bash
rping -c -a 10.42.0.1 -v -C 10
```

It printed ten lines. The run record keeps the first, and the last from its counter on (the eight between are cut):

```
ping data: rdma-ping-0: ABCDEFGHIJKLMNOPQRSTUVWXYZ[\]^_`abcdefghijklmnopqr
rdma-ping-9: JKLMNOPQRSTUVWXYZ[\]^_`abcdefghijklmnopqrstuvwxyzA
```

and exit status 0; the server printed `server ping data: …` for each, and `server DISCONNECT EVENT...`. Now bandwidth with SEND, and its packets. perftest's README says "The SAME OPTIONS must be passed to both server and client"; the server is the one without an address. On laptoptwo:

```bash
ib_send_bw -d rxe0 -x 1
```

On laptopone, in a second terminal, a capture of 12 RoCEv2 packets:

```bash
sudo timeout 30 tcpdump -i enp3s0 -Z $USER -w roce.pcap -c 12 'udp port 4791'
```

and in the first:

```bash
ib_send_bw -d rxe0 -x 1 10.42.0.1
```

The lines the run record keeps (the rest of perftest's header is cut):

```
 Connection type : RC		Using SRQ      : OFF
 TX depth        : 128
 Mtu             : 1024[B]
 Link type       : Ethernet
 GID index       : 1
 local address: LID 0000 QPN 0x001c PSN 0xe0481f
 GID: 00:00:00:00:00:00:00:00:00:00:255:255:10:42:00:02
 remote address: LID 0000 QPN 0x001c PSN 0x902385
 #bytes     #iterations    BW peak[MiB/sec]    BW average[MiB/sec]   MsgRate[Mpps]
 65536      1000             110.16             110.16 		     0.001763
Conflicting CPU frequency values detected: 4340.488000 != 1114.905000. CPU Frequency is not max.
```

The last line is the warning of lesson 7. The size and count are the defaults: 65 536 bytes and 1 000 messages by `ib_send_bw(1)` (the README's list of common options says otherwise, 1 byte, and 1 000 iterations with at least 100; the man page agrees with what the run printed). 110.16 MiB/s is 924 Mb/s, at the RoCE limit of this cable that lesson 7 computed, 926. Now the packets:

```bash
python3 -I readpcap.py roce.pcap --brief
```

The record keeps two lines (the file line is cut):

```
   1 10.42.0.2 > 10.42.0.1 ip ok UDP  49936 > 4791, length 1048, checksum 0x0000; BTH SEND_FIRST dest QP 0x00001c PSN 14698527
   2 10.42.0.2 > 10.42.0.1 ip ok UDP  49936 > 4791, length 1048, checksum 0x0000; BTH SEND_MIDDLE dest QP 0x00001c PSN 14698528
```

and notes that frames 3 to 12 were `SEND_MIDDLE`, the PSN one higher each. 14 698 527 is `0xe0481f`, the local PSN perftest printed, and `0x1c` the remote QP. A 64 KiB SEND is cut at the path MTU of 1 024: UDP length 1 048 = 8 + 12 (BTH) + 1 024 + 4 (ICRC), and the full view says `1024 bytes after the BTH, then 4 of ICRC`. rxe leaves the UDP checksum at 0; the ICRC protects the packet instead, and `readpcap.py` does not check it. The source port, 49 936 = `0xc310`, is `0xc000` with a flow label made from the two QP numbers, 0x1c × 0x1c = 0x310: rxe takes it from `rdma_get_udp_sport` when the QP is connected (`rxe_modify_qp` in rxe_verbs.c, and include/rdma/ib_verbs.h, Linux 7.0). The write test below, whose QPs were 0x1d on both sides, gets 0xc000 + 0x349 = 49 993, the same port both ways. Last, a write, the same way with a capture of 8 packets named `wlat.pcap`: on laptoptwo `ib_write_lat -d rxe0 -x 1`, and on laptopone

```bash
ib_write_lat -d rxe0 -x 1 10.42.0.1
```

```
 #bytes #iterations    t_min[usec]    t_max[usec]  t_typical[usec]    t_avg[usec]    t_stdev[usec]   99% percentile[usec]   99.9% percentile[usec]
 2       1000          28.77          133.51       38.14    	       39.83       	6.15   		77.99   		133.51
```

```bash
python3 -I readpcap.py wlat.pcap --brief
```

```bash
python3 -I readpcap.py wlat.pcap
```

The record keeps the first four brief lines (the file line and frames 5 to 8 cut), and of frame 1 in full only its RoCE lines:

```
   1 10.42.0.1 > 10.42.0.2 ip ok UDP  49993 > 4791, length 44, checksum 0x0000; BTH RDMA_WRITE_ONLY dest QP 0x00001d PSN 12102994
   2 10.42.0.2 > 10.42.0.1 ip ok UDP  49993 > 4791, length 28, checksum 0x0000; BTH ACKNOWLEDGE dest QP 0x00001d PSN 12102994
   3 10.42.0.2 > 10.42.0.1 ip ok UDP  49993 > 4791, length 44, checksum 0x0000; BTH RDMA_WRITE_ONLY dest QP 0x00001d PSN 582266
   4 10.42.0.1 > 10.42.0.2 ip ok UDP  49993 > 4791, length 28, checksum 0x0000; BTH ACKNOWLEDGE dest QP 0x00001d PSN 582266
frame 1 in full:
       BTH RDMA_WRITE_ONLY dest QP 0x00001d PSN 12102994
       RETH va 0x5d1df1b7c000 rkey 0x11ed length 2
       ackreq 1, pkey 0xffff, 20 bytes after the BTH, then 4 of ICRC
```

The first packet of a write carries the RETH, the remote address, the rkey and the length: everything the target's side needs to check and place the bytes, as *RDMA: bypassing the kernel* said. The 20 bytes after the BTH are the RETH's 16 and the 2 bytes of data padded to 4. Frame 2 is the other way, the acknowledgement, asked for by `ackreq 1`; frames 3 and 4 are the same exchange started from the other side. And as tcpdump shows the first two, from the IP header:

```bash
tcpdump -r wlat.pcap -X -n -c 2
```

```
03:51:04.236909 IP 10.42.0.1.49993 > 10.42.0.2.4791: UDP, length 36
	0x0000:  4500 0040 222c 4000 4011 042b 0a2a 0001  E..@",@.@..+.*..
	0x0010:  0a2a 0002 c349 12b7 002c 0000 0a20 ffff  .*...I...,......
	0x0020:  0000 001d 80b8 ad52 0000 5d1d f1b7 c000  .......R..].....
	0x0030:  0000 11ed 0000 0002 0001 0000 5635 f0ed  ............V5..
03:51:04.237022 IP 10.42.0.2.49993 > 10.42.0.1.4791: UDP, length 20
	0x0000:  4500 0030 ce2a 4000 4011 583c 0a2a 0002  E..0.*@.@.X<.*..
	0x0010:  0a2a 0001 c349 12b7 001c 0000 1100 ffff  .*...I..........
	0x0020:  0000 001d 00b8 ad52 1f00 0001 7762 79d9  .......R....wby.
```

tcpdump 4.99.6 names them only `UDP`; the bytes are yours to read. In the first: `12b7` = 4791, opcode `0a`, the flags `20` (a pad count of 2), partition key `ffff`, then `00` and the QP `00001d` at `0x21`, the PSN word `80b8ad52` (the top bit is the ACK request), the RETH, the data `0001` and its padding, and the ICRC `5635f0ed`. In the second: opcode `11`, the same PSN without the request bit, `00b8ad52`, then 4 bytes of acknowledgement header, `1f00 0001`, and the ICRC: 20 + 8 + 12 + 4 + 4 = 48 bytes, `0x0030`. When you are done: stop `iperf3 -s` on laptoptwo, delete the captures (`rm hs.pcap roce.pcap wlat.pcap`), and remove the link with `sudo rdma link delete rxe0` on each laptop. That last command was **not run** on 10 December: the link existed before the lab, and the laptops' rules keep it. The link goes away at the next reboot in any case."##,
        )
        .task(
            r##"**One laptop: two namespaces.** With only one machine, two network namespaces joined by a veth pair stand in for two hosts (root needed; run on laptopthree, which has no cable):

```bash
sudo ip netns add lab-a
```

```bash
sudo ip netns add lab-b
```

```bash
sudo ip link add va type veth peer name vb
```

```bash
sudo ip link set va netns lab-a
```

```bash
sudo ip link set vb netns lab-b
```

```bash
sudo ip -n lab-a addr add 10.99.0.1/24 dev va
```

```bash
sudo ip -n lab-b addr add 10.99.0.2/24 dev vb
```

Then `sudo ip -n lab-a link set va up`, the same for `vb` in lab-b, and `lo` up in each. Each command after that runs inside a namespace with `sudo ip netns exec`:

```bash
sudo ip netns exec lab-a ping -c 3 -q 10.99.0.2
```

`rtt min/avg/max/mdev = 0.034/0.042/0.048/0.006 ms`. A server in lab-b, in a second terminal:

```bash
sudo ip netns exec lab-b iperf3 -s -1
```

and the client in lab-a:

```bash
sudo ip netns exec lab-a iperf3 -c 10.99.0.2 -t 3
```

```
  [  5]   0.00-3.00   sec  21.8 GBytes  62.4 Gbits/sec    0            sender
  [  5]   0.00-3.00   sec  21.8 GBytes  62.4 Gbits/sec                  receiver
```

62.4 Gb/s through a "link": a veth has no line rate, so `iperf3` measures the CPU and memory. There is no card either: `ethtool -c va` says `netlink error: Operation not supported`, so no coalescing and no device interrupts, and its offloads are software. So ping and iperf3 work here (a capture inside a namespace was not tried). Soft RoCE on the veth ends did not:

```bash
sudo ip netns exec lab-a rdma link add rxe-a type rxe netdev va
```

and `rxe-b` on `vb` in lab-b were accepted (the kernel log: `infiniband rxe-a: added va`; `ibv_devinfo -d rxe-a -v` showed `GID[  1]: ::ffff:10.99.0.1, RoCE v2`), and `ib_send_bw -d rxe-b -x 1` in lab-b with `ib_send_bw -d rxe-a -x 1 10.99.0.2` in lab-a exchanged their details over TCP. Then the server reported `Completion with error at client`, `Failed status 5: wr_id 0 syndrom 0x0`, the client printed no result, and both devices' `hw_counters` said `sent_pkts:0`: not one RoCE packet left either device, on kernel 7.0.0-48. `ib_write_lat`, run the same way, hung and was stopped. Why was not found. A likely reason, not verified: rxe in Linux 7.0 looks up routes in the initial namespace only (`ip_route_output_key(&init_net, …)` in `rxe_find_route4`, rxe_net.c) and opens its UDP port 4791 sockets there too (`rxe_setup_udp_tunnel(&init_net, …)`), so a device inside another namespace finds no route to 10.99.0.2. Status 5 is `IBV_WC_WR_FLUSH_ERR` (the sixth value of `enum ibv_wc_status` in rdma-core 61.0's verbs.h): the work request was flushed because the queue pair had already failed. So in this fallback the soft RoCE task is **not run** as a working experiment, and netem on a veth end was **not run** either. Clean up, in this order:

```bash
sudo rdma link delete rxe-a
```

```bash
sudo rdma link delete rxe-b
```

```bash
sudo ip netns del lab-a
```

```bash
sudo ip netns del lab-b
```

Deleting a namespace deletes the veth end inside it, and with it its peer. When you are done with the whole lab, on each machine:

```bash
rm -rf ~/networks-lab
```"##,
        )
        .text(
            r#"**What soft RoCE cannot show.** Everything in the soft RoCE task was RoCEv2 as *InfiniBand and RoCE* laid it out: the BTH and RETH you read, queue pairs, PSNs, acknowledgements, rkeys. Its speed was not RDMA's. On both laptops the kernel did the work a RoCE card does in hardware, on the target's CPU too, and every post was a system call (*RDMA: bypassing the kernel*): 924 Mb/s and some 38 µs for half a round trip were the processor's numbers, about those of the kernel's own TCP over the same cable. A real RDMA card runs the same verbs without a system call or a copy, at the line rates of a cluster's links. Nor could this cable show what makes RoCE work at scale: priority flow control (PFC), which pauses a sender instead of dropping, and DCQCN, which marks and slows it. Nothing on the laptops sets either up, and a cable between two hosts has no switch queue to protect. *InfiniBand and RoCE*'s figures are where those are tried."#,
        )
        .text(
            "**What you can do now**

- Build an Ethernet, IPv4 and TCP frame byte by byte, compute both checksums, and say which one a damaged byte breaks.
- Write and read a pcap file by its layout, and read a capture of a real handshake with your own parser and with tcpdump.
- Read a sending socket's state from `ss` during a transfer, and the kernel's counters around it.
- Count the system calls of a transfer by its write size, and say why the time follows them.
- Show that a busy core moves a round trip's tail and not its median.
- Measure a link with iperf3, add delay and loss with netem and remove it safely, and compare two congestion controls on one socket each.
- Change offloads and interrupt coalescing, count interrupts, and restore and prove the settings.
- Run RDMA over soft RoCE, and find the BTH, the RETH and the queue pair in its packets.

Next: the course's build, a reliable transport of your own.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Given, LessonKind, Step};

    use super::*;

    const FRAME_PY: &str = include_str!("../../../../learn/labs/networks/frame.py");
    const READPCAP_PY: &str = include_str!("../../../../learn/labs/networks/readpcap.py");
    const RTT_PY: &str = include_str!("../../../../learn/labs/networks/rtt.py");
    const MEASURING: &str = include_str!("measuring.rs");
    const MATERIAL: [&str; 7] = [
        FRAME_PY,
        READPCAP_PY,
        RTT_PY,
        include_str!("../../../../learn/labs/networks/README.md"),
        include_str!("../../../../learn/labs/networks/transfer.py"),
        include_str!("../../../../learn/labs/networks/writes.py"),
        include_str!("../../../../learn/labs/networks/load.py"),
    ];

    /// Every MAC-shaped token of `text`: six two-character groups joined by
    /// colons, not part of a longer chain (a GID has more groups).
    fn macs(text: &str) -> Vec<&str> {
        text.split(|c: char| !(c.is_ascii_hexdigit() || c == ':' || c == 'x'))
            .map(|t| t.trim_matches(':'))
            .filter(|t| {
                let parts: Vec<&str> = t.split(':').collect();
                parts.len() == 6 && parts.iter().all(|p| p.len() == 2)
            })
            .collect()
    }

    fn tasks() -> String {
        lab()
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Do { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn answer(key: &str) -> Answer {
        let id = format!("networks.lab.{key}");
        lab()
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {id}"))
            .answer
            .clone()
    }

    fn right(key: &str, typed: &str) -> bool {
        answer(key).check(&Given::Text(typed.to_owned())) == Ok(true)
    }

    /// `value` within `tol` of `want`.
    fn near(value: f64, want: f64, tol: f64) {
        assert!((value - want).abs() <= tol, "{value} is not {want}");
    }

    /// RFC 1071's sum, folded, not inverted.
    fn ones_sum(data: &[u8]) -> u16 {
        let mut s: u32 = data
            .chunks(2)
            .map(|w| (u32::from(w[0]) << 8) | u32::from(*w.get(1).unwrap_or(&0)))
            .sum();
        while s >> 16 != 0 {
            s = (s & 0xffff) + (s >> 16);
        }
        s as u16
    }

    /// The bytes of a dump whose lines start with `start` (xxd's offset or
    /// tcpdump's tab and `0x`), from the first line with offset 0.
    fn dump(text: &str, first: &str, lines: usize) -> Vec<u8> {
        let at = text.find(first).unwrap_or_else(|| panic!("no {first}"));
        let mut bytes = Vec::new();
        for line in text[at..].lines().take(lines) {
            let line = line.trim_start();
            let hex = &line[line.find(':').unwrap() + 1..];
            let hex = hex.trim_start();
            let groups = &hex[..hex.find("  ").unwrap_or(hex.len())];
            for g in groups.split(' ') {
                for i in (0..g.len()).step_by(2) {
                    bytes.push(u8::from_str_radix(&g[i..i + 2], 16).unwrap());
                }
            }
        }
        bytes
    }

    /// The TCP sum over the pseudo-header and the segment of an IPv4 packet.
    fn tcp_sum(ip: &[u8]) -> u16 {
        let ihl = usize::from(ip[0] & 0x0f) * 4;
        let total = usize::from(u16::from_be_bytes([ip[2], ip[3]]));
        let seg = &ip[ihl..total];
        let mut pseudo = ip[12..20].to_vec();
        pseudo.extend([0, 6]);
        pseudo.extend((seg.len() as u16).to_be_bytes());
        pseudo.extend(seg);
        ones_sum(&pseudo)
    }

    #[test]
    fn the_lab_is_tasks_and_questions() {
        let lab = lab();
        assert_eq!(lab.id, "networks.lab");
        assert_eq!(lab.kind, LessonKind::Lab);
        assert!((60..=90).contains(&lab.minutes));
        assert!((14..=22).contains(&lab.steps.len()));
        assert!((6..=9).contains(&lab.questions().count()));
        assert!(matches!(lab.steps.last(), Some(Step::Text { .. })));
        let mut count = 0;
        for step in &lab.steps {
            match step {
                Step::Do { body } => {
                    count += 1;
                    assert!(body.starts_with("**"), "a task without its name");
                    assert!(body.contains("```bash\n"), "a task with nothing to run");
                    assert_eq!(body.matches("```").count() % 2, 0, "an open fence");
                }
                Step::Figure { .. } => panic!("the lab has no figures"),
                Step::Text { body } => assert!(!body.contains("```")),
                Step::Question(q) => assert!(q.figure.is_none()),
            }
        }
        assert!((8..=12).contains(&count));
        let all = tasks();
        // Every program of the material is run by some task, with -I.
        for run in [
            "python3 -I frame.py",
            "python3 -I readpcap.py",
            "python3 -I transfer.py loop",
            "python3 -I transfer.py serve",
            "python3 -I transfer.py send",
            "python3 -I writes.py",
            "python3 -I rtt.py loop",
            "python3 -I load.py",
        ] {
            assert!(all.contains(run), "{run} is never run");
        }
        // One command in each bash block, none in /tmp; every tc, ethtool
        // change and capture names the interface.
        for block in all.split("```bash\n").skip(1) {
            let block = block.split("```").next().unwrap();
            assert_eq!(block.trim_end().lines().count(), 1, "{block}");
            assert!(!block.contains("/tmp"));
            for tool in ["tc qdisc", "ethtool -K", "ethtool -C", "tcpdump -i"] {
                if block.contains(tool) {
                    assert!(block.contains(" dev ") || block.contains("enp3s0"));
                }
            }
        }
        // netem removes itself in the same command line.
        assert!(all.contains("netem delay 20ms loss 1% && sleep 90; tc qdisc del dev enp3s0 root"));
        // The last command removes what the lab wrote.
        let last = all.rsplit("```bash\n").next().unwrap();
        assert!(last.starts_with("rm -rf ~/networks-lab\n"));
        // What was not run says so, and MACs are never shown.
        assert!(all.matches("**not run**").count() >= 2);
        assert!(all.contains("xx:xx:xx:xx:xx:xx"));
        assert!(!all.contains('\u{2014}'));
    }

    #[test]
    fn the_built_frames_check() {
        let all = tasks();
        let syn = dump(&all, "00000000: 0000 5e00 5302", 5);
        assert_eq!(syn.len(), 74);
        assert!(right("syn", &syn.len().to_string()));
        let ip = &syn[14..];
        assert_eq!(ones_sum(&ip[..20]), 0xffff);
        assert_eq!(tcp_sum(ip), 0xffff);
        assert_eq!(&ip[10..12], [0x9a, 0x57]);
        assert_eq!(&syn[50..52], [0x65, 0xd7]);
        // Options: MSS 1460, SACK permitted, timestamps, NOP, window scale 10.
        assert_eq!(
            &syn[54..58],
            [2, 4, 0x05, 0xb4],
            "MSS 1460 = 0x05b4, {:?}",
            &syn[54..]
        );
        assert_eq!(&syn[58..60], [4, 2]);
        assert_eq!(&syn[60..62], [8, 10]);
        assert_eq!(&syn[70..74], [1, 3, 3, 10]);
        assert_eq!(u16::from_be_bytes([syn[48], syn[49]]), 64_240);
        assert_eq!(64_240, 1460 * (65_535 / 1460));
        assert!(FRAME_PY.contains(r#"b"\x01" + b"\x03\x03\x0a""#));
        assert!(FRAME_PY.contains("0x02, 64240, syn_opts"));
        // The data segment: 37 bytes of cookie, both checksums good.
        let data = dump(
            &all,
            "00000000: 0000 5e00 5302 0000 5e00 5301 0800 4500  ..^.S...^.S...E.\n00000010: 0059",
            7,
        );
        assert_eq!(data.len(), 103);
        assert_eq!(ones_sum(&data[14..34]), 0xffff);
        assert_eq!(tcp_sum(&data[14..]), 0xffff);
        // One bit of the TTL, or of the first data byte, moves the sum by
        // 0x100: ffff becomes 0100 after the carry is folded.
        let mut bad = syn.clone();
        bad[22] ^= 1;
        assert_eq!(ones_sum(&bad[14..34]), 0x0100);
        assert_eq!(tcp_sum(&bad[14..]), 0xffff);
        let mut bad = data.clone();
        bad[66] ^= 1;
        assert_eq!(tcp_sum(&bad[14..]), 0x0100);
        assert_eq!(ones_sum(&bad[14..34]), 0xffff);
        assert!(all.contains("ip BAD (sums to 0100) TCP 51000 > 5201 [SYN]"));
        assert!(all.contains("len 37 csum BAD (sums to 0100)"));
        assert_eq!(answer("flip").check(&Given::Choice(0)), Ok(true));
    }

    #[test]
    fn the_pcap_header_is_the_draft_s() {
        let all = tasks();
        let head = dump(&all, "00000000: d4c3 b2a1", 3);
        assert_eq!(head.len(), 40);
        let le = |i: usize| u32::from_le_bytes(head[i..i + 4].try_into().unwrap());
        assert_eq!(le(0), 0xa1b2_c3d4);
        assert_eq!(u16::from_le_bytes([head[4], head[5]]), 2);
        assert_eq!(u16::from_le_bytes([head[6], head[7]]), 4);
        assert_eq!((le(8), le(12)), (0, 0));
        assert_eq!(le(16), 262_144);
        assert_eq!(le(20), 1);
        // 2026-12-10 09:00 UTC: 20 797 days and 9 hours after 1970.
        assert_eq!(le(24), 20_797 * 86_400 + 9 * 3_600);
        assert_eq!((le(28), le(32), le(36)), (0, 74, 74));
        assert!(READPCAP_PY.contains("0xA1B2C3D4, 0xA1B23C4D"));
        // 24 + 2 x 16 + 74 + 103.
        assert!(all.contains("24 + 2 x 16 bytes of headers + 177 bytes of frames"));
    }

    #[test]
    fn the_capture_holds_partial_checksums() {
        let all = tasks();
        let syn = dump(&all, "\t0x0000:  4500 003c 400b", 4);
        assert_eq!(syn.len(), 60);
        assert_eq!(ones_sum(&syn[..20]), 0xffff);
        // The TCP field holds the pseudo-header's sum, for the card to finish.
        let pseudo = |len: u16| {
            let mut p = syn[12..20].to_vec();
            p.extend([0, 6]);
            p.extend(len.to_be_bytes());
            ones_sum(&p)
        };
        assert_eq!(u16::from_be_bytes([syn[36], syn[37]]), pseudo(40));
        assert_eq!(pseudo(40), 0x1485);
        assert_eq!(0x0a2a + 0x0002 + 0x0a2a + 0x0001 + 0x0006 + 0x0028, 0x1485);
        assert_eq!(pseudo(32), 0x147d);
        assert_eq!(pseudo(32 + 37), 0x14a2);
        for (field, sum) in [("0x1485", "15f5"), ("0x147d", "22fc"), ("0x14a2", "6422")] {
            assert!(all.contains(&format!("checksum {field}: BAD (sums to {sum})")));
        }
        assert_eq!(answer("outbad").check(&Given::Choice(0)), Ok(true));
        // The same options as the built SYN.
        assert!(all.contains("options MSS=1460 SACK_PERM TS=1268607253,0 NOP WS=10"));
        assert!(all.contains("options MSS=1460 SACK_PERM TS=1234567,0 NOP WS=10"));
        assert_eq!(0x0012_d687, 1_234_567);
        // The cable's goodput, as lesson 7 computed it.
        assert_eq!((1000.0_f64 * 1448.0 / 1538.0).round(), 941.0);
    }

    #[test]
    fn the_roce_packets_read_right() {
        let all = tasks();
        let p = dump(&all, "\t0x0000:  4500 0040 222c", 4);
        assert_eq!(p.len(), 64);
        assert_eq!(ones_sum(&p[..20]), 0xffff);
        assert_eq!(p[9], 17);
        assert_eq!(u16::from_be_bytes([p[22], p[23]]), 4791);
        // The BTH after IPv4 and UDP; in the frame, 14 bytes later.
        let bth = &p[28..40];
        assert_eq!(bth[0], 0x0a, "RDMA_WRITE_ONLY");
        assert_eq!(u16::from_be_bytes([bth[2], bth[3]]), 0xffff);
        assert_eq!(u32::from_be_bytes([0, bth[5], bth[6], bth[7]]), 0x1d);
        let psn = u32::from_be_bytes([bth[8], bth[9], bth[10], bth[11]]);
        assert_eq!((psn >> 31, psn & 0xff_ffff), (1, 12_102_994));
        let qpn_in_frame = 14 + 20 + 8 + 5;
        assert_eq!(qpn_in_frame, 47);
        assert_eq!(20 + 8 + 5, 0x21);
        assert!(right("bth", &qpn_in_frame.to_string()));
        // The RETH: address, rkey, length.
        let reth = &p[40..56];
        assert_eq!(
            u64::from_be_bytes(reth[..8].try_into().unwrap()),
            0x5d1d_f1b7_c000
        );
        assert_eq!(u32::from_be_bytes(reth[8..12].try_into().unwrap()), 0x11ed);
        assert_eq!(u32::from_be_bytes(reth[12..16].try_into().unwrap()), 2);
        // The pad count in the flags: 2 bytes of data padded to 4.
        assert_eq!((bth[1] >> 4) & 3, 2);
        // A SEND at a path MTU of 1 024: UDP 8 + BTH 12 + 1 024 + ICRC 4.
        assert_eq!(8 + 12 + 1024 + 4, 1048);
        assert_eq!(0x00e0_481f, 14_698_527);
        // rdma_get_udp_sport with no flow label: lqpn × rqpn folded to 20
        // bits, its high 6 bits folded into the low 14, OR 0xc000.
        let sport = |l: u64, r: u64| {
            let mut v = l * r;
            v ^= v >> 20;
            v ^= v >> 40;
            let fl = v & 0xf_ffff;
            ((fl & 0x3fff) ^ ((fl & 0xf_c000) >> 14)) | 0xc000
        };
        assert_eq!((0x1c * 0x1c, sport(0x1c, 0x1c)), (0x310, 49_936));
        assert_eq!((0x1d * 0x1d, sport(0x1d, 0x1d)), (0x349, 49_993));
        assert_eq!(u16::from_be_bytes([p[20], p[21]]), 49_993);
        assert!(all.contains("0x1c × 0x1c = 0x310") && all.contains("0xc000 + 0x349 = 49 993"));
        // The ACK after it: 20 + 8 + BTH 12 + AETH 4 + ICRC 4.
        let ack = dump(&all, "\t0x0000:  4500 0030 ce2a", 3);
        assert_eq!(ack.len(), 48);
        assert_eq!(ones_sum(&ack[..20]), 0xffff);
        assert_eq!(
            (ack[28], &ack[36..40]),
            (0x11, &[0x00, 0xb8, 0xad, 0x52][..])
        );
        // The RETH follows the BTH for a write's first or only packet and a
        // read request, and readpcap.py reads all four.
        assert!(READPCAP_PY.contains("RETH = (0x06, 0x0A, 0x0B, 0x0C)"));
        assert!(READPCAP_PY.contains("if length < 2:"));
        // 110.16 MiB/s in Mb/s, against lesson 7's 926 for RoCE.
        near(110.16 * 1_048_576.0 * 8.0 / 1e6, 924.1, 0.1);
        assert_eq!((1000.0_f64 * 1024.0 / 1106.0).round(), 926.0);
        assert!(READPCAP_PY.contains("0x0A: \"RDMA_WRITE_ONLY\""));
        assert!(READPCAP_PY.contains("0x11: \"ACKNOWLEDGE\""));
    }

    #[test]
    fn the_other_answers_follow() {
        let all = tasks();
        // 64 MiB in writes of 64 bytes and of 1 MiB.
        assert_eq!((64_u32 << 20) / 64, 1_048_576);
        assert_eq!((64_u32 << 20) >> 20, 64);
        assert!(all.contains("1048576 send calls"));
        assert!(all.contains("      64 send calls"));
        // Reno back at 20 after 10 round trips; CUBIC in the Reno-friendly
        // region at 3(1 − β)/(1 + β) a round trip from 14.
        let alpha = 3.0 * (1.0 - 0.7) / (1.0 + 0.7);
        near((20.0 - 20.0 * 0.7) / alpha, 11.33, 0.01);
        assert_eq!(20 - 20 / 2, 10);
        let k = ((20.0 - 14.0) / 0.4_f64).cbrt();
        near(k, 2.47, 0.01);
        near(k / 0.020, 123.3, 0.1);
        assert_eq!(answer("reno").check(&Given::Choice(0)), Ok(true));
        // bytes_acked at 14.5 s: 18.0 and 16.5 MB, within 10%.
        near(18_033_393.0 / 16_462_313.0, 1.095, 0.001);
        near(18_033_393.0 * 8.0 / 14.5 / 1e6, 9.9, 0.06);
        near(16_462_313.0 * 8.0 / 14.5 / 1e6, 9.1, 0.06);
        // netem's drops; Mathis at the set and at the real loss.
        let p = 140.0 / (25_582.0 + 140.0);
        near(p * 100.0, 0.54, 0.01);
        // Sent counts segments: about one wire frame a packet; and the two
        // runs retransmitted about two segments for each drop.
        assert_eq!(38_716_428 / 25_582, 1_513);
        assert_eq!(124 + 158, 282);
        near(282.0 / 140.0, 2.0, 0.02);
        // The RTO: 200 ms plus some 30 µs, rounded up to whole 1 ms jiffies.
        assert_eq!(200_030_u32.div_ceil(1_000), 201);
        let mathis = |loss: f64| 1448.0 * 8.0 / 0.0209 * 1.5_f64.sqrt() / loss.sqrt() / 1e6;
        near(mathis(0.01), 6.8, 0.05);
        near(mathis(p), 9.2, 0.05);
        // 64-byte writes: seconds a call on the server.
        near(3.42e6 / 1_048_576.0, 3.3, 0.05);
        // Frames per interrupt in the -R run.
        assert_eq!(406_688 / 22, 18_485);
        assert_eq!(
            answer("ssfields").check(&Given::Multi(vec![0, 1, 4])),
            Ok(true)
        );
        assert_eq!(answer("noretrans").check(&Given::Choice(0)), Ok(true));
        assert_eq!(answer("tail").check(&Given::Choice(0)), Ok(true));
        // rtt.py is lesson 7's script, unchanged.
        assert!(MEASURING.contains(RTT_PY.trim_end()));
    }

    #[test]
    fn no_real_mac_address_is_shown() {
        let lab = lab();
        let mut texts: Vec<String> = lab
            .steps
            .iter()
            .map(|s| match s {
                Step::Do { body } | Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{q:?}"),
                Step::Figure { .. } => String::new(),
            })
            .collect();
        texts.extend(MATERIAL.iter().map(|m| (*m).to_owned()));
        let mut seen = 0;
        for text in &texts {
            for mac in macs(text) {
                seen += 1;
                assert!(
                    mac == "xx:xx:xx:xx:xx:xx"
                        || mac == "ff:ff:ff:ff:ff:ff"
                        || mac.starts_with("00:00:5e:00:53:"),
                    "{mac} may be a real address"
                );
            }
        }
        assert!(seen >= 4, "{seen}");
        // The matcher finds what it should, and skips a GID's chain.
        assert_eq!(
            macs("a 00:00:5e:00:53:01 > xx:xx:xx:xx:xx:xx."),
            ["00:00:5e:00:53:01", "xx:xx:xx:xx:xx:xx"]
        );
        assert!(macs("GID: 00:00:00:00:00:00:00:00:00:00:255:255:10:42:00:02").is_empty());
        assert_eq!(macs("12:34:56:78:9a:bc"), ["12:34:56:78:9a:bc"]);
    }
}
