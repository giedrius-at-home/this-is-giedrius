# Assignments: "Networks and interconnects" (course id `networks`)

> **Machines:** read `learn/authoring/laptops.md` first. It gives the learner's three machines as they are (`laptopone`, `laptoptwo`, `laptopthree`; two small GPUs, not three) and overrides any older names or GPU assumptions below.

Seven lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source: check every fact,
header field, constant, default and formula yourself against a primary
source: the RFC and section this outline names
(https://www.rfc-editor.org/rfc/rfcNNNN.html); the Linux kernel's
source and documentation at the tag `v7.0` (git.kernel.org; the
newest docs.kernel.org may be later: say which you read); the man
pages of what Ubuntu 26.04 LTS ships, which his laptops will run:
iproute2 6.19.0 (`ip`, `ss`, `tc`, `rdma`), ethtool 6.19, tcpdump
4.99.6, iperf3 3.20, rdma-core 61.0 and perftest 25.01.0-0.80 (read
from the archive's index on 9 December 2026; its kernel is 7.0); the
papers of the reading list; and what LUMI's, JUPITER's and SURF's
operators publish. Where an outline and a source disagree, the source
wins; say so in your report. "Writer must verify" marks what could not
be confirmed when this outline was written.

This is the second course of the stage "Infrastructure". He has used
networks all his working life through HTTP clients, JDBC drivers and
storage SDKs, and has never looked at a packet. Lean by title on: *How
bits move* (bytes, endianness), *Fluent Linux* (its lesson "Addresses,
routes and sockets" already taught CIDR, routes, ports, `ss -tlnp`, the
handshake in a paragraph and the accept queue: start from them;
"System calls: asking the kernel"; "What a container is made of", with
network namespaces), *Performance engineering*, *Streaming and logs*
("The log" quoted Kafka on `sendfile`; "Backpressure" had credits), and
*Compute at scale*, being written beside you: "All-reduce and the
network under it" (*Distributed training*) and "More than one GPU in a
machine" (*GPUs*): name them, do not teach the all-reduce algorithms
again. After this course he can read a frame byte by byte, predict
TCP's window after a loss, say where the kernel spends time on a
packet and what RDMA removes, size a fat tree, read a cluster's network
description, and measure a link without fooling himself; and he has
written a reliable transport of his own.

This machine (Ubuntu 26.04.1, kernel 7.0, AArch64; check it yourself)
has no root: no raw sockets, no capture (no `tcpdump` either), no
`netem`, no kernel modules (`rdma_rxe` is on disk but `rdma link add`
needs root, so there is no RDMA device), no `ping`, no `strace`, and
`perf` is refused (`kernel.perf_event_paranoid` is 4). What runs: TCP
and UDP over loopback in Rust or Python 3.14's standard library; `ss
-ti` on your own connections (show what it really prints); `ip -s
link`; `ethtool -k` and `-c` read-only; `/proc/net/*`,
`/proc/interrupts`, `/proc/softirqs`, `/proc/sys/net`, `/sys/class/net`.
Loopback's MTU here is 65 536: say so wherever loopback numbers
appear. A real frame's bytes are either built in a figure's model
field by field from the RFCs with checksums computed (the default), or
written by a script as a pcap file to draft-ietf-opsawg-pcap-09
(September 2026, still an Internet-Draft, intended as Historic: say
so) and parsed back; each lesson says which. Anything needing root, a
second machine, a real NIC or an RDMA device is written from the
named release's documentation, NOT RUN in your report, its output
described in words, never invented.

Files are `crates/learn-content/src/networks/<file>.rs`; lesson ids
are `networks.<name>` (`Lesson::new("networks", "<name>", ...)`).

The running example is one step of a data-parallel training job: a
model of 1.3 billion parameters whose gradients, in bf16, are 2.6 GB a
step; 16 nodes of 4 GPUs each; after every step the gradients are
all-reduced, and a ring all-reduce sends 2(N − 1)/N times the data
from every node (the result of *Distributed training*; use it, do not
derive it). Over one 200 Gb/s link per node that is 4.875 GB, about
0.2 s of pure wire time a step; over 1 Gb/s Ethernet, about 39 s. The other example is his own two laptops on one switch, which
is where the lab is done. Use the step where it fits; use another
example where it does not. European machines are the examples of real
networks: LUMI (Kajaani, Finland), JUPITER (Jülich, Germany) and
Snellius (SURF, Amsterdam).

## 1. frames.rs · `networks.frames` · prefix `frame-` · "Frames, packets, segments: the layers with real bytes"

Cover: what "a layer" is, concretely: each layer puts its header in
front of what it was given, and the receiver peels them off in order;
the four headers that carry almost every byte he sends, with every
field and its offset: Ethernet II (destination and source MAC, the
EtherType 0x0800 or 0x86DD or 0x8100 for a VLAN tag; the frame check
sequence at the end; the 8 bytes of preamble and start delimiter and
the 12 bytes of gap that never reach software: IEEE 802.3 clause 3 and
4, writer must verify the clause numbers), IPv4 (RFC 791 section 3.1:
version, IHL, DSCP and ECN (RFC 2474, RFC 3168 section 5), total
length, identification, flags and fragment offset, TTL, protocol 6 or
17, header checksum, addresses), IPv6 (RFC 8200 section 3: a fixed
40 bytes, no checksum, extension headers), TCP (RFC 9293 section 3.1:
ports, sequence and acknowledgement numbers, data offset, the flags,
window, checksum, urgent pointer, options: MSS, window scale (RFC 7323
section 2), SACK-permitted (RFC 2018), timestamps (RFC 7323 section
3)) and UDP (RFC 768: four fields, 8 bytes); the Internet checksum
(RFC 1071: one's-complement sum of 16-bit words, folded, inverted;
work its example `00 01 f2 03 f4 f5 f6 f7`, whose sum is `ddf2`) and
the pseudo-header that TCP and UDP put under it, and what it does and
does not catch (the tie to the CRC of the *Streaming and logs* lab);
byte order: every field is big-endian ("network order", the tie to
*How bits move*); MTU and MSS: 1500 bytes of IP packet in a standard
frame, 1460 bytes of TCP payload without options and 1448 with
timestamps, jumbo frames of 9000; what the wire costs: a full frame
occupies 1538 bytes of line time, so TCP over IPv4 with timestamps
delivers at most 1448/1538 of the line rate, and the smallest frame
(64 bytes, 84 with preamble and gap) caps a 10 Gb/s port at
14.88 million frames a second; fragmentation in a paragraph and why
nobody wants it (path MTU discovery, RFC 1191 and RFC 8201 named);
encapsulation he has met without seeing it: a VLAN tag, a VXLAN tunnel
in a cloud or Kubernetes network (RFC 7348: 50 bytes more), and that
RoCEv2 (lesson 5) is InfiniBand's transport inside UDP; loopback never
builds an Ethernet header and its MTU is 65 536.
Figures, for example: `frame-build` (one TCP segment carrying "GET /"
from his laptop to a server: the frame as rows of 16 hex bytes, each
field a coloured run he presses to read its name, its value and its
RFC section; he edits a field (port, TTL, a payload byte, the window)
and every length and both checksums are recomputed; a toggle "keep
the old checksum" shows a receiver's verdict; goals: a frame the
receiver drops for a bad IP checksum while the TCP checksum is right;
the payload edit that leaves the TCP checksum unchanged (swap two
16-bit words: one's-complement addition is commutative)); `frame-wrap`
(the same 100 bytes of application data wrapped layer by layer, with
IPv4 or IPv6, TCP or UDP, a VLAN tag and VXLAN as picks: header bytes
against payload bytes at each layer, and the share of the line it
leaves; goal: the combination with the largest overhead under 100
bytes of payload); `frame-rate` (line rate, MTU and payload size
against frames a second, goodput and the time one frame takes on the
wire; goal: the MTU at which a 100 Gb/s port carries under 1.5 million
frames a second); `frame-sum` (the Internet checksum stepped word by
word with the carry folded in, over a header he can edit; goal: make
the sum come out `ffff` by changing one word).
Calculations: the offset of a field; a checksum of a short header by
hand; goodput at an MTU; frames a second at a line rate; overhead with
a VXLAN tunnel.
What is run for real: the figures compute every byte from the RFCs'
layouts, with unit tests that assert a frame built by the model
against bytes worked by hand. The lesson may show a frame of a real
loopback connection only in the form the lab produces (the lab cannot
capture here either, so it is not shown as captured).
Next: what TCP does with these segments.

## 2. tcp.rs · `networks.tcp` · prefix `tcp-` · "TCP: reliability and congestion control"

Cover: the promise of a byte stream over a network that loses,
reorders and duplicates; sequence numbers count bytes, an
acknowledgement names the next byte expected, so it is cumulative (RFC
9293 section 3.4); the handshake now in bytes: the initial sequence
number, MSS, window scale, SACK-permitted and timestamps agreed in the
SYNs (lean on "Addresses, routes and sockets" for the handshake
itself); the receive window as flow control: the receiver says how
much it can buffer, and the sender keeps unacknowledged bytes under
it (RFC 9293 section 3.8.6); the window field is 16 bits, so window
scaling (RFC 7323 section 2, shift at most 14); the bandwidth-delay
product: the bytes that must be in flight to fill a path, worked for
his laptops and for a 200 Gb/s cluster link; retransmission: the timer
from RTT estimation (RFC 6298 sections 2 to 5: SRTT, RTTVAR, alpha
1/8, beta 1/4, K 4, the minimum of 1 s, doubling on expiry, Karn's
rule) and Linux's own minimum of 200 ms (from `include/net/tcp.h` at
v7.0, `TCP_RTO_MIN`: writer must verify); duplicate ACKs and fast
retransmit after three, then fast recovery (RFC 5681 section 3.2,
its six steps); selective acknowledgement (RFC 2018: blocks in an
option, at most three or four of them by option space); congestion
control as a second window the sender keeps for the network: slow
start and congestion avoidance (RFC 5681 section 3.1, equations 2 to
4; initial window: RFC 5681's rule against RFC 6928's ten segments,
which Linux uses), the sawtooth and why AIMD shares a link fairly;
CUBIC (RFC 9438 section 4: W_cubic(t) = C(t − K)^3 + W_max, C = 0.4,
beta 0.7, the Reno-friendly region; it obsoletes RFC 8312; Linux's
default, as `/proc/sys/net/ipv4/tcp_congestion_control` shows here);
ECN (RFC 3168 sections 5 and 6.1: a router marks instead of dropping,
ECE and CWR) and DCTCP (RFC 8257 section 3: the marked share alpha
with g = 1/16, the window cut by alpha/2), the datacentre's answer to
deep queues; BBR in two sentences as the model-based alternative
(named, with Linux's module name; no detail you have not read); why a
training cluster does not want TCP at all for the gradient traffic
(the next three lessons), and why every control plane, every storage
gateway and his Kafka still run on it; the Mathis formula as a model
of loss against throughput (Mathis, Semke, Mahdavi, Ott, "The
macroscopic behavior of the TCP congestion avoidance algorithm", CCR
1997): rate ≈ (MSS/RTT) × 1.22/√p.
Figures, for example: `tcp-loss` (a sender and a receiver with a link
between them drawn as a row of segments in flight, stepped one RTT
or one event at a time; he presses a segment to drop it, or an ACK to
lose it; the receiver's ACKs, the duplicate count, SACK blocks when
switched on, the retransmission and the window are drawn; goals: a
fast retransmit; a loss that only the timer can repair (drop the last
segment of a burst), and say why); `tcp-cwnd` (congestion window over
time for Reno, CUBIC and DCTCP on one link with a loss rate or a
marking threshold he sets, from the RFCs' rules applied per RTT as a
stated model; goals: the loss rate at which CUBIC's average window is
twice Reno's; the marking threshold at which DCTCP keeps the queue
under a stated depth without a loss); `tcp-rto` (RTT samples he feeds
or a preset trace with a spike; SRTT, RTTVAR and RTO by RFC 6298,
with the 1 s floor and Linux's 200 ms as a pick; a retransmitted
sample is refused by Karn's rule; goal: a trace that makes the timer
fire spuriously); `tcp-bdp` (link rate, RTT and receive buffer against
the throughput one connection can reach; goal: the smallest buffer for
his laptops' link and for a 200 Gb/s link at 10 µs, and the window
scale shift each needs).
Calculations: the bandwidth-delay product; RTO after two samples
(worked: 100 ms then 120 ms gives SRTT 102.5 ms, RTTVAR 42.5 ms and a
computed RTO of 272.5 ms, raised to 1 s by section 2.4); ssthresh and
cwnd after a fast retransmit; CUBIC's K for a stated W_max (for
W_max = 100 segments, K = ∛75 ≈ 4.22 s); throughput from the Mathis
model; RTTs Reno needs to regain half its window.
What is run for real: a loopback transfer in Python's standard library
or Rust, with `ss -ti` read before, during and after (show the fields
it really prints and say that on loopback there is no loss, so the
window grows and stays); `/proc/net/snmp`'s `RetransSegs`; the
available and default congestion controls from `/proc/sys`.
Everything with loss or delay is the figures' model or the lab's part
two.
Next: where the kernel spends time on all this.

## 3. kernel.rs · `networks.kernel` · prefix `kern-` · "Where the kernel costs time: copies and interrupts"

Cover: the path of a received packet, step by step, with what each step
costs: the NIC writes the frame by DMA into a ring of buffers the
driver gave it; it raises an interrupt (or does not: interrupt
coalescing, `ethtool -C` `rx-usecs` and `rx-frames`, adaptive
moderation); the interrupt handler schedules NAPI, which polls the
ring in a softirq up to a budget with the interrupt masked
(docs.kernel.org/networking/napi.html); GRO merges consecutive
segments of a flow into one large one before the stack sees them; the
IP and TCP code runs once per (merged) packet; the data waits in the
socket's receive buffer; the application's `recv` copies it into user
memory (the system call and the copy: the tie to "System calls: asking
the kernel" and to memory bandwidth in *Performance engineering*); the
send path in reverse with TSO and GSO (one large write cut into frames
by the NIC or late in the stack) and checksum offload; spreading the
work over cores: RSS in the NIC, RPS, RFS and XPS in software
(docs.kernel.org/networking/scaling.html), and why a single flow still
lands on one core; the budget at speed: at 100 Gb/s and 1538-byte
frames, 8.13 million frames a second, about 123 ns each, which is a
few cache misses (the tie to the caches of *How bits move*): this is
why offloads exist and why jumbo frames matter; what can be switched
off or around, each with its documented interface: busy polling
(`SO_BUSY_POLL`, `net.core.busy_read`, `net.core.busy_poll`) trades a
core for latency; `MSG_ZEROCOPY` (docs.kernel.org/networking/
msg_zerocopy.html: completions on the error queue; "generally only
effective at writes over around 10 KB"; loopback always copies);
`sendfile` and `splice` (the tie to Kafka in "The log"); io_uring and
its zero-copy receive (writer must verify which kernel added it and
its document's name at v7.0); AF_XDP and DPDK in one paragraph each as
ways to take the NIC away from the kernel; the conclusion that leads to
the next lesson: even with every trick the kernel stays in the path of
every message, and the CPU touches every byte at least once.
Figures, for example: `kern-path` (a packet's journey drawn as stages:
NIC and DMA ring, interrupt, softirq with NAPI and GRO, TCP, socket
buffer, copy to user; per-stage costs in nanoseconds as the model's
stated choices; toggles for coalescing, GRO, TSO on send, busy polling
and zero-copy; a message size slider; the readout gives the CPU time a
message and the messages a second one core sustains; goals: one core
fills a 100 Gb/s link with 64 KiB messages; the configuration with the
lowest latency for 64-byte messages, and what it costs in cores);
`kern-irq` (packets arriving at a rate he sets against coalescing
settings: interrupts a second, the added latency of the first packet
of a batch, and CPU spent in handlers; goal: under 10 000 interrupts a
second with at most 50 µs added); `kern-rss` (flows hashed onto receive
queues and cores, from a Toeplitz-like hash given as the model's
stated function; he adds flows or makes one flow an elephant; goal: a
set of flows where one core is saturated and three idle, and say why
more queues do not help); `kern-copy` (bytes a second against the
copies a message makes from NIC to user, at a memory-copy rate he
sets: cores spent copying at line rate; goal: the line rate at which
copying alone needs two cores).
Calculations: frames a second and the time budget a frame at a line
rate and MTU; interrupts a second under coalescing; cores needed to
copy at line rate; latency added by coalescing.
What is run for real: a Rust or Python loopback sender with write
sizes 64 B, 4 KiB and 64 KiB, counting the calls it made and the
bytes moved (no timings trusted: the machine is shared); `ethtool -k
lo` and `ethtool -c` on the server's interface (read-only; the
interface name replaced by `eth0` in what is shown); `/proc/softirqs`
`NET_RX` and `/proc/net/softnet_stat` before and after a transfer,
with the meaning of its columns from the kernel source at v7.0
(`net/core/net-procfs.c`: writer must verify the columns). Settings
that change anything (`ethtool -C`, `-K`, sysctls) are the lab's part
two, NOT RUN here.
Next: taking the kernel out.

## 4. rdma.rs · `networks.rdma` · prefix `rdma-` · "RDMA: bypassing the kernel"

Cover: what remote direct memory access promises: one machine reads or
writes another's memory through the NICs, with no system call on the
data path, no copy and no CPU of the target involved; the objects, by
the names of libibverbs (rdma-core 61.0 man pages, and the kernel's
"Userspace verbs access" document under Documentation/infiniband):
the device context, the protection domain (`ibv_alloc_pd`), a memory
region registered with `ibv_reg_mr` that pins the pages and yields a
local key and a remote key, a completion queue (`ibv_create_cq`), a
queue pair (`ibv_create_qp`) with its send and receive queues and its
states RESET, INIT, RTR and RTS reached by `ibv_modify_qp`, work
requests posted with `ibv_post_send` and `ibv_post_recv`, completions
taken with `ibv_poll_cq`; the doorbell: the application writes to a
page of the NIC mapped into its address space, which is how the kernel
is bypassed (and why the setup calls still go through the kernel);
the operations: SEND and RECEIVE (two-sided: the receiver must have
posted a buffer, or the sender gets receiver-not-ready, RNR), RDMA
WRITE and RDMA READ (one-sided: the target's CPU never learns), WRITE
with immediate, atomics; transports: reliable connected (RC),
unreliable datagram (UD), and why RC is the default and what it costs
in state per peer (queue pairs grow as the square of processes in an
all-to-all; dynamically connected and SRD named in a sentence each as
vendors' answers, as their documentation names them); connection
set-up out of band, or with the RDMA connection manager (`rdma_cm`,
`rping`); what registration costs and why frameworks keep buffers
registered (pinning, the NIC's translation table); polling against
completion events, the same trade as busy polling in the last lesson;
GPUDirect RDMA in one paragraph: the NIC reads GPU memory directly,
which is how NCCL moves gradients between nodes (NVIDIA's
documentation by name; the tie to "More than one GPU in a machine");
what RDMA assumes of the network: RC retransmits by go-back-N on a
timeout, so it was designed for a fabric that almost never drops
(lesson 5).
Figures, for example: `rdma-write` (two hosts side by side, each with
memory, a NIC, a queue pair and a completion queue; he steps an RDMA
WRITE: register, exchange keys, post, doorbell, the NIC's DMA read, the
wire, the remote NIC's DMA write, the ACK, the completion; the same
transfer over sockets beside it with its system calls, copies and
interrupts counted from lesson 3's model; goals: a transfer in which
the target's CPU does nothing; one that fails because a key was wrong
or the region too small, and say which check refused it);
`rdma-send` (two-sided SEND against a receive queue he fills or
forgets to fill: completions, RNR retries, the error after the retry
count; goal: the smallest number of posted receives that lets a burst
of eight sends through); `rdma-reg` (message size and how often a
buffer is reused against the cost of registering each time or once,
with registration cost per page as the model's stated choice; goal:
the size above which registering per message is under 10% overhead);
`rdma-qp` (processes per node and nodes against queue pairs per node
for RC all-to-all, and the NIC's cache of QP state as a stated size;
goal: the job size at which the QP state no longer fits).
Calculations: the data path's system calls and copies per message
under sockets against RDMA; queue pairs for an all-to-all of N
processes; pinned memory for a set of buffers; the registration
break-even.
What is run for real: nothing that touches RDMA (there is no device
here); every verb, name and state comes from the rdma-core 61.0 man
pages and is NOT RUN; the figures compute their counts and tests
assert them. A short C or Rust listing of the verbs sequence may be
shown as text from the man pages, marked as not compiled here (the
`ibverbs` crate of the build would need the library and headers).
Next: the fabrics RDMA runs on.

## 5. fabrics.rs · `networks.fabrics` · prefix `fab-` · "InfiniBand and RoCE"

Cover: InfiniBand as a whole network designed for RDMA: its own link
layer and switches, local identifiers given out by a subnet manager
(OpenSM named; what it computes), credit-based flow control on every
link so that a switch never drops for want of buffer space (the
lossless fabric; the tie to the credits of *Streaming and logs*'
lesson "Backpressure"), virtual lanes; speeds by generation as the
IBTA names them (HDR, NDR, XDR) and the lane arithmetic (a 4x port;
HDR100 and NDR200 as two-lane ports): from the IBTA's public overview
of Volume 1 Release 1.8 (July 2024) and the specification itself if
you can obtain it (it is given to members, and to others on request:
writer must verify; if not, the rdma-core and kernel documentation and
NVIDIA's public product documentation, named as such); RoCE: the same
transport (the base transport header, BTH) over Ethernet; RoCEv1 with
its own EtherType, RoCEv2 inside UDP to port 4791 (IANA's registry,
and Annex A17 of the IBTA specification by name: writer must verify)
so that it is routable; the bytes of a RoCEv2 packet with lesson 1's
headers below and BTH, RETH and the invariant CRC above (sizes from
the specification or from the Linux `rdma_rxe` source at v7.0,
`drivers/infiniband/sw/rxe/rxe_hdr.h`, saying which); why RoCE needs a
lossless Ethernet: RC's go-back-N makes one drop cost a whole window;
priority flow control (IEEE 802.1Qbb: a PAUSE per priority of eight,
in quanta of 512 bit times) and ETS (802.1Qaz) to share the link
between classes; what PFC breaks: head-of-line blocking, pause storms
spreading upstream, and deadlock in a cycle of buffers (Guo et al.,
"RDMA over Commodity Ethernet at Scale", SIGCOMM 2016, named for the
operational lessons); the headroom a switch must keep per port and
priority (cable delay, the frame in flight, the response time: a
stated model); DCQCN (Zhu et al., "Congestion Control for Large-Scale
RDMA Deployments", SIGCOMM 2015): ECN marks at the switch, a
congestion notification packet from the receiver, a rate cut by
alpha/2 at the sender and recovery in stages (its parameters from the
paper's own tables: writer must verify them); iWARP in a sentence (RDMA
over TCP; Linux's software `siw` exists beside `rxe`); software RoCE
(`rdma_rxe`) as what his laptops can run, and what it is not (the CPU
does the NIC's work, so it shows the API and the protocol, not the
performance); Slingshot as a third way, Ethernet-compatible with its
own congestion control (HPE's public description, named as HPE's);
Ultra Ethernet as of December 2026, from the consortium's
specification page (https://ultraethernet.org/specification): 1.0 on
11 June 2025, point releases 1.0.1 to 1.0.3 (September 2025 to July
2026), and 1.1 on 12 October 2026, which the consortium lists as
current and which adds a scale-up profile, in-network collectives and
programmable congestion management (as reported; read the release
notes before stating any feature); say plainly what is published
specification and what is not yet in products he could buy, and
nothing more.
Figures, for example: `fab-pfc` (two senders, one switch with a
buffer per priority and one slow receiver; PFC on or off; the buffer
fills, PAUSE frames go upstream, a third flow to another receiver that
shares the paused link is blocked too; goals: a drop with PFC off; the
same load with PFC on and an innocent flow stalled, and say why);
`fab-dcqcn` (three flows into one port: the queue, ECN marks, CNPs and
each sender's rate from DCQCN's rules as stated in the paper, against
the same with PFC alone; goal: the marking threshold that keeps the
queue under a stated depth with no PAUSE); `fab-bytes` (a RoCEv2 RDMA
WRITE of a message he sizes, cut into packets at an RDMA path MTU of
1024, 2048 or 4096, each packet's headers drawn with their sizes;
overhead against payload; goal: the MTU and size at which the
headers are under 2% of the bytes); `fab-headroom` (cable length,
link speed and the response time against the buffer a port needs per
lossless priority; goal: the longest cable that fits a stated
buffer).
Calculations: lanes times lane rate for a port; the bytes of a RoCEv2
packet's headers; PAUSE quanta in microseconds at a speed; PFC
headroom for a cable; the rate after a DCQCN cut at a stated alpha.
What is run for real: nothing here (no device); the figures model the
rules from the named sources. The lab's part two creates a software
RoCE device on his laptops.
Next: how thousands of these links are arranged.

## 6. topologies.rs · `networks.topologies` · prefix `topo-` · "Topologies: fat tree, dragonfly, and why"

Cover: why the arrangement matters for training: an all-reduce across
all nodes, or the all-to-all of a mixture-of-experts layer, crosses
the middle of the network, so the measure is bisection bandwidth, not
the speed of one port (the tie to "All-reduce and the network under
it"); a switch has a radix (ports) and that is the budget; a single
switch, then a two-level leaf and spine (a non-blocking two-level
tree of radix-k switches connects k²/2 hosts); the fat tree of Al-Fares,
Loukissas and Vahdat ("A Scalable, Commodity Data Center Network
Architecture", SIGCOMM 2008): with k-port switches, k pods, k³/4 hosts,
5k²/4 switches, full bisection, and many equal paths between any two
hosts; ECMP and why hashing flows onto paths collides (the tie to RSS
in lesson 3); oversubscription (tapering) as the money saved by fewer
uplinks, and what it does to a job that spans racks; rail-optimised
designs for GPU clusters (each GPU's NIC to its own leaf, "rail"), as
NVIDIA's reference architectures describe them (named as NVIDIA's;
writer must verify the document); the dragonfly of Kim, Dally, Scott
and Abts ("Technology-Driven, Highly-Scalable Dragonfly Topology",
ISCA 2008): groups of routers fully connected inside, groups joined by
long global links, p terminals, a routers a group and h global links
a router, radix p + a + h − 1, the balanced choice a = 2p = 2h, at most
ah + 1 groups and N = ap(ah + 1) terminals; minimal routing against
Valiant routing through a random intermediate group and adaptive
routing between them; why: optical cables are dear and long, copper is
cheap and short, and a dragonfly needs few optical hops (at most one
global link on a minimal path); the European machines from their
operators' own pages: LUMI (https://docs.lumi-supercomputer.eu/hardware/network/:
HPE Slingshot-11 at 200 Gb/s per endpoint, dragonfly; LUMI-G has 24
electrical groups of 124 nodes, the last 126, 32 switches a group
and 4 endpoints a node; LUMI-C one endpoint a node), JUPITER
(https://www.fz-juelich.de/en/jsc/jupiter/tech: Booster of 5 884 nodes
with four GH200 each, four InfiniBand NDR adapters of 200 Gb/s a node,
25 Dragonfly+ groups for the Booster plus 2 for the rest, a full fat
tree inside each group, more than 11 000 global links of 400 Gb/s and
867 switches), Snellius (SURF's own hardware page needs a login from
this server; the TOP500 entries list InfiniBand HDR for the GPU
partitions and a SURF presentation describes non-blocking two-level
fat trees: writer must verify against SURF's documentation and state
only what a public SURF page says); what the job sees: placement
matters (nodes in one group or one leaf), which is why the scheduler
of the previous course has topology-aware placement (Slurm's
`topology.conf`, named).
Figures, for example: `topo-fattree` (he picks the switch radix k from
4 to 64 and the oversubscription at the leaves; the tree is drawn in
full for k = 4 and as a summary above; hosts, switches, cables,
bisection bandwidth and cost a host as a stated model; goals: the
smallest k that holds the running example's 64 nodes with 4 NICs each
at full bisection; a tapering that halves switches and what the
all-reduce then takes); `topo-dragonfly` (p, a and h sliders; one
group drawn router by router, the groups as a ring of boxes with their
global links; terminals, radix, groups, and the share of traffic a
uniform pattern sends over global links; goals: a balanced dragonfly of
radix at most 64 with the most terminals; the largest machine at a
radix of 16); `topo-route` (a small dragonfly with an adversarial
pattern where every node of group 0 sends to group 1: the load on the
one direct global link under minimal routing against Valiant routing;
goal: the pattern for which Valiant halves the job's time and one for
which it doubles it); `topo-place` (the running example's 16 nodes
placed by hand or by the scheduler on a two-level tree with
oversubscription: the ring all-reduce's slowest link and the step time;
goal: a placement that makes the step twice as slow without changing
the node count).
Calculations: hosts and switches of a k-ary fat tree (k = 48: 27 648
hosts, 2 880 switches); bisection bandwidth; dragonfly terminals for
p, a, h (p = h = 4, a = 8: radix 15, 33 groups, 1 056 terminals); the
global links a group has; the all-reduce step time over a tapered
link.
What is run for real: nothing; the formulas come from the two papers
and are asserted in tests; machine descriptions are quoted with their
pages and dates.
Next: measuring what a network does.

## 7. measuring.rs · `networks.measuring` · prefix `lat-` · "Measuring a network: latency, bandwidth, jitter"

Cover: three numbers and what each means: latency (one way, which
needs synchronised clocks, against round trip, which does not; at
what layer it is taken), bandwidth (line rate, what a tool reports,
goodput; for one stream and for many), jitter (the variation of
delay; RFC 3550 section 6.4.1's interarrival jitter, J += (|D| − J)/16,
and RFC 3393's IP delay variation as a second definition); latency is
a distribution, never one number: report percentiles and the maximum,
and know that the mean hides the tail; why the tail matters in a
cluster: a synchronous step waits for the slowest of its messages, so
with N independent messages the step sees roughly the (1 − 1/N)
quantile (work it for 1 000 messages); coordinated omission (Gil
Tene's account, and the documentation of wrk2 and HdrHistogram which
correct for it): a tester that waits for each answer before sending
the next stops measuring exactly when the system stalls, and how to
fix it (measure from the intended send time; open-loop load); warm-up,
clock sources and timer resolution (the tie to measuring in
*Performance engineering*); the tools and what each really measures,
from the named releases' documentation: `ping` (ICMP, often
deprioritised; not installed on the server), `iperf3` 3.20 (TCP or UDP,
`-P` parallel streams, `-R` reverse, `-u -b` a rate with loss and
jitter in the UDP report, `--json`), `sockperf` or `qperf` in a
sentence (writer must verify that either is packaged in Ubuntu 26.04),
perftest 25.01's `ib_write_lat`, `ib_write_bw`, `ib_send_bw` for RDMA,
and the OSU micro-benchmarks and `nccl-tests` as what a cluster team
actually runs (named, with their repositories); reading counters
instead of running traffic: `ip -s link`, `ethtool -S`, `nstat`, `ss
-ti`; the measurement plan: state the question, fix the path and the
settings, repeat, report a distribution and the conditions; Little's
law as the check that ties rate, latency and what is in flight.
Figures, for example: `lat-hist` (a latency distribution with a stall
he places and sizes, sampled by a closed-loop tester and by an
open-loop one; histograms, mean, p50, p99, p99.9 and max for both;
goal: a stall that leaves the closed-loop p99 unchanged while the
corrected p99 grows a hundredfold; worked example for the test: a
service at 1 ms that stalls 1 s every 10 s, probed every 10 ms);
`lat-tail` (per-message latency distribution and the number of
messages a synchronous step waits for: the expected step time from
the quantile; goal: the message count at which the step's expected
time is the p99 of one message); `lat-jitter` (a sequence of packet
send and arrival times with a delay pattern he draws; RFC 3550's
estimator against the range and the standard deviation; goal: a
pattern with a large range and a small RFC 3550 jitter, and say why);
`lat-iperf` (link rate, RTT, loss and streams against what an
`iperf3` TCP run would report under lesson 2's model; goal: the
number of streams that hides a loss rate one stream cannot overcome).
Calculations: percentiles from a short list; the quantile a step of N
messages sees; RFC 3550 jitter over five packets by hand; Little's
law for in-flight bytes; the corrected and uncorrected p99 of a stated
stall.
What is run for real: a small loopback round-trip measurement in
Rust or Python (send, echo, time with a monotonic clock, one thousand
samples, percentiles computed) whose numbers are shown as "on a shared
two-core server, about" and used only to show the shape of the
distribution and its tail, never as a benchmark; `ip -s link` and
`nstat` (writer must verify `nstat` is present) read before and after.
`iperf3`, `ib_*` and the cluster tools are NOT RUN.
Next: the lab, two laptops and a cable.

## Lab. lab.rs · `networks.lab` · "From a handshake to soft RoCE"

(Follow `brief-lab-data.md`.) Material: `learn/labs/networks/`.

Part one, with the lab's own programs, everything run here by you:
Python standard library scripts (or a small Rust crate with no
dependencies) of a minute's reading each: (1) `frame.py` builds the
bytes of the SYN his laptop would send to a server (Ethernet II, IPv4,
TCP with MSS, SACK-permitted, timestamps and window scale), computes
both checksums, prints them as `xxd` would, and he reads each field by
offset with lesson 1 beside him; (2) the same script writes those
frames as a pcap file following draft-ietf-opsawg-pcap-09 (magic
`a1b2c3d4`, version 2.4, link type 1 for Ethernet), and `readpcap.py`
parses it back and verifies the checksums; he predicts which check
fails after he flips one bit of a TTL, and one of a payload; (3) a
loopback transfer between two of his processes while `ss -ti` is read
every half second: he finds `cwnd`, `rtt`, `rto`, `bytes_acked` and
the congestion control, and predicts which of them change; (4)
`/proc/net/snmp` before and after: segments out, retransmissions (none
on loopback: the question asks why); (5) write sizes and system calls:
the same 64 MiB sent in writes of 64 B, 4 KiB and 1 MiB, the number of
calls counted by the program; (6) the loopback round-trip measurement
of lesson 7 with its percentiles, and the same run with a second
process loading the CPU, to see the tail move (questions ask for the
direction and the reason, not his numbers); (7) `ethtool -k lo` and
`ip -s link`, read and explained.

Part two, on his own laptops with root: nothing of it can be run here;
write it from the documentation and man pages of the releases named
above, show no output you did not see, and describe the expected
output in words. Name every package to install with `apt` on Ubuntu
26.04 (`tcpdump`, `iperf3`, `ethtool`, `rdma-core`, `ibverbs-utils`,
`rdmacm-utils`, `perftest`) and say where macOS differs (no `ss`, no
`tc`, no RDMA: the Mac is only a peer for `iperf3`). (8) capture a
handshake with `tcpdump -i <if> -w hs.pcap 'tcp port 5201'` while
`iperf3` connects, then read it with part one's parser and with
`tcpdump -r hs.pcap -X`, and compare with the frame he built; (9)
`iperf3 -s` on one laptop and `iperf3 -c` on the other: one stream,
then `-P 4`, then `-R`, then UDP at a rate with `-u -b`, reading the
loss and jitter; (10) `tc qdisc add dev <if> root netem delay 20ms
loss 1%` (iproute2 6.19's `tc-netem(8)`) and the `ss -ti` loop again:
the window now saws; switch `net.ipv4.tcp_congestion_control` between
`cubic` and `reno` and compare (questions ask which recovers faster
and why); remove the qdisc afterwards, with the command; (11)
`ethtool -K <if> gro off tso off` and `ethtool -C <if> rx-usecs ...`
where the NIC supports it (laptops' NICs often do not: say how to tell
from `ethtool -k` and `ethtool -c` and that "[fixed]" means it cannot
change), watching `/proc/interrupts`; restore the settings; (12)
software RoCE: `modprobe rdma_rxe`, `rdma link add rxe0 type rxe
netdev <if>` on both laptops, `rdma link` and `ibv_devices` and
`ibv_devinfo` to see it, `rping -s` and `rping -c -a <addr> -v -C 10`,
then `ib_send_bw -d rxe0` on one and `ib_send_bw -d rxe0 <addr>` on the
other, and `ib_write_lat` likewise (check each flag in perftest
25.01's README and the rdma-core 61.0 man pages); capture the RoCEv2
traffic with tcpdump on UDP port 4791 and find the BTH after the UDP
header; then `rdma link delete rxe0`. A text step says what software
RoCE cannot show (the speed of a real RDMA NIC, PFC, DCQCN) and that
lesson 5's figures are where those are tried.

The one-machine fallback for (8) to (12), for when only one laptop is
at hand (root needed): two network namespaces joined by a veth pair
(`ip netns add a`, `ip link add va type veth peer name vb`, moved
into the namespaces, addressed and brought up, and `ip netns exec`
for each command), with netem on a veth end and rxe on a veth
interface (writer must verify that `rdma_rxe` binds to a veth device
in kernel 7.0 and that perftest runs inside a namespace); say what it
cannot show: there is no NIC, so no offloads, no coalescing and no
interrupts of a real device; the link has no line rate of its own, so
`iperf3` measures the CPU and memory, not a network.
Next: the build.

## Build. build.rs · "A reliable transport over UDP, then RDMA"

(Follow `brief-build-data.md`.) Starter `learn/builds/reliable-udp/`,
reference `learn/builds/.reference/reliable-udp/`, build id `rudp`.
Standard library only; the transport crate forbids `unsafe`. A
transport library with a sender and a receiver as pure state machines:
they take bytes, packets and the current time and return packets to
send and timers to set, and never read a clock or a socket
themselves. That is what makes them testable: the starter GIVES,
complete, tested and marked as given (as `table-log` gave its JSON
module), a simulated link (a seeded pseudo-random generator, a virtual
clock, and a channel that drops, duplicates, reorders, delays and
limits the rate of datagrams by stated parameters) and a driver that
runs a sender and a receiver over it in virtual time, so every test is
deterministic and independent of threads and of the machine's speed. About 600 to 1 500 lines for him.
About eight milestones:
1. the wire format: a header of his design documented to the byte
   (connection id, sequence number, acknowledgement number, flags,
   window, SACK blocks, length, checksum), encode and decode, and the
   Internet checksum per RFC 1071 (the test gives its example: the
   sum of `00 01 f2 03 f4 f5 f6 f7` is `ddf2`, so the checksum is
   `220d`); every malformed datagram rejected with a typed error,
   never a panic;
2. reliable delivery with a sliding window and cumulative
   acknowledgements (go-back-N first): the received stream equals
   the sent one byte for byte over a link that loses, duplicates and
   reorders, for every seed in a list;
3. selective acknowledgement: the receiver keeps out-of-order data
   and reports up to three SACK blocks as RFC 2018 does; the sender
   retransmits only what is missing; a test counts retransmitted
   bytes against go-back-N on the same seeded link;
4. the retransmission timer per RFC 6298: SRTT, RTTVAR and RTO by
   sections 2.2 and 2.3 with exact values asserted, the minimum and
   the maximum as parameters, Karn's rule, doubling on expiry and the
   reset on a new acknowledgement; a delay spike in the link must not
   cause a spurious retransmission storm;
5. flow control: the receiver advertises the space its application
   has not read; the sender never exceeds it; a zero window and the
   probe that reopens it (RFC 9293 section 3.8.6.1);
6. congestion control per RFC 5681: slow start, congestion avoidance,
   fast retransmit on the third duplicate acknowledgement and fast
   recovery, the window after a timeout; tests assert the window
   after scripted events exactly, and that two flows sharing a
   bottleneck in the simulator converge to within a stated share;
7. CUBIC per RFC 9438 sections 4.1 to 4.7 behind the same trait: the
   cubic function, K, the Reno-friendly region and fast convergence,
   with the window at stated times after a loss asserted to a
   tolerance; a measure compares it with Reno on a long, lossy link;
8. the real thing: a small binary `rudp send <file> <addr>` and `rudp
   recv <addr>` over `std::net::UdpSocket` with the same state
   machines and the system clock, and a loss and delay injector in
   user space (because `netem` needs root); one integration test runs
   both ends on 127.0.0.1 and skips with one clear line if it cannot
   bind; the transferred file's digest must match.
Tests are deterministic apart from milestone 8's loopback test; the
whole reference suite runs in well under a minute on two shared cores.
Measures (he predicts first): goodput in the simulator against loss
rate for go-back-N, SACK with Reno and SACK with CUBIC, beside the
Mathis model's prediction; retransmitted bytes against loss for each;
goodput over loopback against the injected loss, beside `iperf3`'s on
the same machine (his laptop: `iperf3` is not on the server); the time
CUBIC and Reno take to regain the window after one loss at a stated
RTT.

Part two, RDMA (optional, on his Linux laptops with software RoCE
from the lab's step 12; NOT test-graded and NOT RUN by the writer):
the same file transfer over RC queue pairs: register a buffer, swap
the address, the remote key and the queue pair number over a TCP
socket of his own, then RDMA WRITE the file in chunks, the last as an
RDMA WRITE with immediate so that the target learns it is done,
polling the completion queue; compare the CPU time on the target with part one's receiver.
It is written as a separate crate beside the first, which states its
own rule on `unsafe`. Use the `ibverbs` crate (crates.io 0.9.2 of
8 March 2025, MIT or Apache-2.0, https://github.com/jonhoo/rust-ibverbs,
whose README names soft RoCE for testing and builds its bindings with
`bindgen`, so it needs `libclang` and the rdma-core development
package; its repository README, which may describe unreleased code,
asks for rdma-core 50 or newer and 63.1 for its own soft RoCE tests:
writer must verify that the published 0.9.2 builds and runs against
Ubuntu 26.04's 61.0) as
the choice; `sideway` (0.4.3, June 2026, MPL-2.0,
https://github.com/RDMA-Rust/sideway) as the alternative to name;
`async-rdma` (0.5.0, February 2023, licence not a standard SPDX
identifier on crates.io) is not maintained and is not used; a C
program with libibverbs is the fallback, given in full in the README
from the man pages. The milestone has a checklist and a measure, not
a test. Because the map's description ("then the same transfer with
RDMA verbs over software RoCE") promises more than tests can grade,
change it in `map.rs` to: "Your own sequencing, acknowledgement and
congestion window, tested against a simulated lossy link; then,
optionally on your own Linux laptops, the same transfer with RDMA
verbs over software RoCE." The title stays "A reliable transport over
UDP, then RDMA".
