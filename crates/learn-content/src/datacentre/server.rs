//! Lesson 1: inside a server: board, CPUs, memory, drives, cards.
//!
//! Its figures: a two-socket board of 12 memory channels a socket, two
//! slots a channel, filled with 32 or 64 GB DIMMs, with the speed the
//! population allows, the bandwidth a socket, interleave sets and
//! Lenovo's balance rules; one PCIe link of a generation and width, and
//! the time it takes to move a tensor; threads on two sockets reading
//! memory placed by first touch, interleaving or binding, shared out
//! over the memory and the socket link by max-min fairness; and the
//! model node's lane budget, with its GPUs, NICs and drives wired to a
//! socket or through a PCIe switch.
//!
//! Sources, read on 9 and 10 December 2026: Lenovo Press LP1608
//! (ThinkSystem SR665 V3 product guide, updated 7 December 2026) and
//! LP2283 ("Balanced Memory Configurations with 5th Generation AMD EPYC
//! Processors", Peter Xu and Kai Yang, 21 August 2025); Supermicro's
//! H14SST-G board page; Intel's specification pages for the Xeon 6980P,
//! Core i7-10510U and Core i5-8265U; Lenovo Press LP1852 ("Configuring
//! AMD xGMI Links on the ThinkSystem SR665 V3", for 4th Gen EPYC);
//! Linux's `Documentation/admin-guide/sysctl/kernel.rst`; Kingston's "DDR5 Overview"
//! collateral; DMTF DSP0134 3.10.0 (SMBIOS); Linux at tag v7.0
//! (`drivers/pci/pci.h`, `include/uapi/linux/pci_regs.h`,
//! `Documentation/admin-guide/mm/numa_memory_policy.rst`); QEMU v7.2.0
//! (`hw/pci-bridge/gen_pcie_root_port.c`); the CXL Consortium's CXL 4.0
//! white paper (November 2025); ServeTheHome on PCIe 7.0 (15 June 2025).
//! AMD's EPYC 9005 datasheet and architecture overview did not load from
//! this machine and are not quoted. The runs in the text were made on
//! the ARM server the lesson was written on and, read-only, on the
//! learner's three laptops (laptop-runs.md, Run 10). Every rate, size and
//! rule inside a figure that is not named as a vendor's is the model's.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![server()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "srv-dimms" => Box::new(Dimms::new(spec)),
        "srv-numa" => Box::new(Numa::new(spec)),
        "srv-pcie" => Box::new(Pcie::new(spec)),
        "srv-lanes" => Box::new(Lanes::new(spec)),
        _ => return None,
    })
}

// The numbers of the text.

/// GB/s of one memory channel at `mts` MT/s: 8 bytes a transfer.
fn channel_gbs(mts: f64) -> f64 {
    mts * 8.0 / 1000.0
}

/// GB/s of `channels` channels at `mts` MT/s.
fn memory_gbs(channels: f64, mts: f64) -> f64 {
    channels * channel_gbs(mts)
}

/// Lanes the model node needs with everything wired straight to a
/// socket: four GPUs and four NICs at x16, four NVMe drives and a boot
/// drive at x4.
fn node_lanes() -> u32 {
    DEVICES.iter().map(|d| d.lanes).sum()
}

#[allow(clippy::too_many_lines)]
fn server() -> Lesson {
    let ch6400 = channel_gbs(6400.0);
    let sock = memory_gbs(12.0, 6400.0);
    let board = 2.0 * sock;
    let mrdimm = memory_gbs(12.0, 8800.0);
    let gen4th = memory_gbs(12.0, 4800.0);
    let dpc2 = memory_gbs(12.0, 4400.0);
    let lap1 = memory_gbs(2.0, 3200.0);
    let lap2 = memory_gbs(2.0, 2400.0);
    let lap3 = memory_gbs(2.0, 2667.0);
    let lanes = node_lanes();
    let g4 = link_gbs(Gen::G4, 16);
    Lesson::new(
        "datacentre",
        "server",
        "Inside a server: board, CPUs, memory, drives, cards",
        40,
    )
    .summary("Open a two-socket server part by part, compute the memory bandwidth a DIMM population gives and the speed it allows, read a machine's sockets, memory, NUMA nodes and PCIe links from Linux and its firmware tables, size a link by generation and width, and fit a GPU node's devices into its sockets' lanes.")
    .text(
        r##"
This course is about the machines themselves: what is in a server, a rack and a hall, and working on them with your hands. It starts with one server, opened part by part.

Take the lid off a two-socket server and you see, from front to back: the **drive bays**, a wall of **fans**, the two **sockets** under their heat sinks with rows of **DIMM slots** on either side of each, the **PCIe slots**, often on **risers** (small boards that stand cards on edge so they fit the height), a slot for the network card, and at the back the **power supplies**. Somewhere on the board sits a small computer of its own, the **BMC**, which lets you manage the machine over the network when it is off; lesson 6 is about it.

One real example, from Lenovo's product guide for the ThinkSystem SR665 V3 (Lenovo Press LP1608, updated 7 December 2026): a "2U rack" server for two AMD EPYC processors, with "24 DIMM slots with two processors (12 DIMM slots per processor)", "Up to 20x 3.5-inch or 40x 2.5-inch hot-swap drive bays", a "dedicated industry-standard OCP 3.0 small form factor (SFF) slot, with a PCIe 5.0 x16 interface" for the network card, and "Up to two hot-swap redundant AC power supplies" of 750 W to 2 600 W. **U** is the rack unit of height that 1U, 2U and 4U servers are named by; lesson 5 measures one. Several small servers can also share one chassis as **sleds**, each its own node.

The course's running example is the training cluster of the networks and storage courses made physical: 16 GPU nodes of 4 GPUs, each the same **model server** (the course's, not a product): two sockets of 12 DDR5-6400 memory channels, four 700 W GPUs, four 400 Gb/s NICs, four NVMe drives, four 2.6 kW power supplies, two on each of two feeds so that either feed alone carries the node (N+N), and about 4 kW at the wall under load. This lesson finds out where that machine's memory bandwidth and its lanes run out.
"##
    )
    .text(&format!(
        r##"
**Memory: channels and DIMMs.** Each socket's processor has a number of **memory channels**, each an independent path to its own DIMMs. A channel moves 8 bytes a transfer, so

    bandwidth = channels × 8 bytes × transfers a second

DDR5-6400 is 6 400 million transfers a second (MT/s): {} GB/s a channel, and {} GB/s for 12 channels. That is a peak: a benchmark such as STREAM reaches only part of it. It is also the memory roof of *The roofline* in *Performance engineering*: a socket that must read every byte it computes on, at 614.4 GB/s, cannot do better than that, however many cores it has. Intel's page for the Xeon 6980P lists 12 channels and "DDR5(6400MT/s)MRDIMM(8800MT/s)": with **MRDIMMs**, a faster kind of server module, 8 800 MT/s give {} GB/s a socket.

Inside a DDR5 DIMM the 64 bits are split in two. Kingston's "DDR5 Overview": "DDR5 splits the memory module into two independent 32-bit addressable subchannels to increase efficiency and lower the latencies of data accesses for the memory controller. The data width of the DDR5 module is still 64-bit". The bandwidth formula does not change: two halves of 4 bytes make the channel's 8.

Two kinds of ECC are easy to confuse. **On-die ECC** is inside every DDR5 chip; in Kingston's words it "cannot correct errors outside of the chip or that occur on the bus between the module and memory controller". The ECC of a server is the other kind: "For server class memory (RDIMMs), 8-bits are added to each subchannel for ECC support for a total of 40-bits per subchannel", checked by the memory controller in the processor. Because the controller sees those errors, it can count and report them: lesson 8 reads those reports down to the slot.
"##,
        tidy(ch6400, 1),
        tidy(sock, 1),
        tidy(mrdimm, 1),
    ))
    .number(
        "chanbw",
        "Lenovo's SR665 V3 guide lists a 4800 MHz memory bus for 4th Gen EPYC processors (Lenovo writes MHz where the unit is MT/s, millions of transfers a second), with the same 12 channels a socket. What peak memory bandwidth does one such socket have, in GB/s?",
        gen4th,
        "GB/s",
        &format!(
            "{}. 12 channels × 8 bytes × 4 800 million transfers a second = {} GB/s, against {} at 6 400 MT/s: the same board gained a third of its bandwidth with the next processor generation and faster DIMMs.
\nThe tempting {} takes a channel's 64 as bytes; the 64 is in bits. One channel moves 8 bytes a transfer, whatever the DIMM's two subchannels do inside.",
            tidy(gen4th, 1),
            tidy(gen4th, 1),
            tidy(sock, 1),
            gbs(memory_gbs(12.0, 4800.0) * 8.0),
        ),
    )
    .hint("Bandwidth = channels × 8 bytes × transfers a second.")
    .text(&format!(
        r##"
**Reading a real machine's memory.** The firmware describes the machine in **SMBIOS** tables (the DMTF's DSP0134, version 3.10.0 of 30 July 2026), and `dmidecode` prints them. Lesson 8 decodes the bytes; here, what they say. On laptopthree, run read-only on 10 December 2026 (serial numbers and asset tags replaced by `(serial removed)`; lines cut where marked):

```
$ sudo dmidecode -t memory
# dmidecode 3.6
Getting SMBIOS data from sysfs.
SMBIOS 3.2.0 present.

Handle 0x0002, DMI type 16, 23 bytes
Physical Memory Array
	Location: System Board Or Motherboard
	Use: System Memory
	Error Correction Type: None
	Maximum Capacity: 32 GB
	Error Information Handle: Not Provided
	Number Of Devices: 2

Handle 0x0003, DMI type 17, 84 bytes
Memory Device
	Array Handle: 0x0002
	Error Information Handle: Not Provided
	Total Width: 64 bits
	Data Width: 64 bits
	Size: 16 GB
	Form Factor: SODIMM
	Set: None
	Locator: ChannelA-DIMM0
	Bank Locator: BANK 0
	Type: DDR4
	Type Detail: Synchronous
	Speed: 3200 MT/s
	Manufacturer: Samsung
	Serial Number: (serial removed)
	Asset Tag: (serial removed)
	Part Number: M471A2G44AM0-CWE    
	Rank: 1
	Configured Memory Speed: 2667 MT/s
...
	Locator: ChannelB-DIMM0
	Bank Locator: BANK 2
	Type: DDR4
	Type Detail: Synchronous
	Speed: 3200 MT/s
	Manufacturer: SK Hynix
	Serial Number: (serial removed)
...
	Configured Memory Speed: 2667 MT/s
```

Type 16 is the memory array, type 17 one module. `Locator` is the specification's **Device Locator**: "the physically-labeled socket or board position where the memory device is located", the name printed on the board beside the slot, which is how an error report becomes a slot to open. `Error Correction Type: None` and `Total Width: 64 bits`: no ECC bits at all, where a server's ECC module has 72 bits or, in most DDR5 RDIMMs, 80 (Kingston: "a total of 40-bits per subchannel"). DDR5's cheaper **9x4 RDIMMs** carry 72 by my arithmetic (2 subchannels × 9 chips × 4 bits), with weaker protection: the SR665 V3 guide lists SDDC, the correction of a whole failed chip, as "Not supported with 9x4 RDIMMs". Two modules, one a channel. Both are rated `Speed: 3200 MT/s` and run at `Configured Memory Speed: 2667 MT/s`.

The other two laptops, the same way: laptopone has two 8 GB DDR4 SO-DIMMs, `P0 CHANNEL A` and `P0 CHANNEL B`, rated and configured at 3200 MT/s; laptoptwo two 4 GB SO-DIMMs rated 2667 and configured at 2400. Their peaks: {} GB/s for laptopone, the same as one channel of the server, {} for laptoptwo and {} for laptopthree. And each differs from a server the same ways: one socket, not two; SO-DIMMs (small modules for laptops) with no ECC; no BMC, for the firmware lists no IPMI device (`dmidecode -t 38`, the IPMI device record, prints nothing; on a server, `/dev/ipmi0` appears only once the IPMI drivers are loaded, so its absence alone proves little); one power input; and no hot-swap bays.
"##,
        tidy(lap1, 1),
        tidy(lap2, 1),
        tidy(lap3, 1),
    ))
    .choice(
        "confspeed",
        "Why does laptopthree run its two DDR4-3200 modules at 2667 MT/s?",
        &[
            "The processor's memory controller goes no faster: Intel lists the i7-10510U for DDR4-2666, and memory runs at the lower of the module's speed and the controller's",
            "The two modules are from different makers, Samsung and SK Hynix, so the firmware slowed both to a speed they share",
            "Two modules on one channel lower the speed, as two DIMMs a channel do on a server",
            "The modules are running hot, and have slowed down to protect themselves",
        ],
        0,
        "The controller. Intel's specification page for the Core i7-10510U lists \"DDR4-2666\" among its memory types, and modules rated higher simply run at what the controller supports: SMBIOS reports both numbers, the module's rating as `Speed` and what the firmware set as `Configured Memory Speed`. Lenovo's server guide states the same rule for the SR665 V3: memory runs at the processor's memory bus speed or the DIMM's maximum, \"whichever is lower\".
\nThe mixed makers are the tempting answer, since they really are different; but laptoptwo has two identical SK Hynix modules rated 2667 and runs them at 2400, and Intel lists its i5-8265U for \"DDR4-2400\". The modules here sit one a channel (`ChannelA-DIMM0`, `ChannelB-DIMM0`), and a module's temperature does not change the configured speed, which is set at boot.",
    )
    .text(&format!(
        r##"
**Speed against slots, and balance.** On a server the choice is how to fill 24 slots a socket on boards that have two a channel, or 12 on boards that have one. A second DIMM on a channel adds capacity and an electrical load on the same wires, and boards then run their memory slower. Vendors state the speeds per population:

- Lenovo's SR665 V3, one DIMM a channel: "Memory speeds up to 6400 MHz with 5th Gen AMD EPYC processors", for specific DIMMs with the latest firmware; "For all other DIMMs, the memory bus operates at 6000 MHz" (Lenovo's MHz are MT/s). This is how 6 400 and the 6 000 you may see quoted for the same processors fit together.
- Supermicro's H14SST-G, a single-socket EPYC 9005 board with 16 DIMM slots: "Max Memory (1DPC): Up to 2TB 5200MT/s" and "Max Memory (2DPC): Up to 4TB 4400MT/s". (DPC is DIMMs per channel.) On this board one DIMM a channel already runs at 5 200, not 6 400: the board's wiring sets it, so read the guide of the board you have.

The model's arithmetic, not any one board's: 12 channels at 4 400 MT/s give {} GB/s, {}% less than one DIMM a channel at 6 400, for twice the slots.

Filling only some channels costs more. Lenovo's LP2283 ("Balanced Memory Configurations with 5th Generation AMD EPYC Processors", Peter Xu and Kai Yang, August 2025) gives four rules for a balanced population: "The number of populated memory channels per socket should be 1, 2, 4, 6, 8, 10, or 12"; the populated channels hold identical DIMMs; "All processor sockets on the same physical server should have the same DIMM configuration"; and, when a socket is split into two or four NUMA nodes (NPS2 or NPS4), "All NUMA domains in the same processor socket need to have identical memory configuration". The SR665 V3 guide's own advice is to "Populate all 12 memory channels with identical DIMMs". LP2283 measured with STREAM Triad, a benchmark of sustained bandwidth, as a share of "the maximum achievable memory bandwidth supported by the processor", which 12 DIMMs reach: 1 DIMM 9%, 2 DIMMs 18%, 4 35%, 6 52%, 8 69%, 10 85%. Those are measurements, not shares of the theoretical peak. Mixing capacities splits memory into **interleave sets**: the processor spreads consecutive addresses over all the channels of a set, so a set of 6 channels serves its share of memory at half the speed of a set of 12, and "memory bandwidth performance on memory configurations with multiple interleave sets can be inconsistent".
"##,
        tidy(dpc2, 1),
        tidy((1.0 - dpc2 / sock) * 100.0, 2),
    ))
    .figure(
        fig("srv-dimms"),
        "A two-socket board as a model: 12 channels a socket, each with a first and a second slot, labelled in the physical order LP2283 gives for 5th Gen EPYC: L to G on one side of the processor, A to F on the other, G and A the slots nearest it (the processor itself is not drawn). The controls fill both sockets alike: the number of channels, in the order of Lenovo's LP2283 tables, with 32 or 64 GB DIMMs, one or two a channel. Then press a slot to fill or empty it with the DIMM size picked; a second slot takes a DIMM only when its first slot has one. The model's speed rule: 6 400 MT/s while every channel of the socket has one DIMM, and 4 400 MT/s for the whole socket once any channel has two (the Lenovo and Supermicro numbers above). The model's board is a composite: Lenovo's SR665 V3, which has one slot a channel, gives its 6 400; a board with two slots a channel gives its 4 400. No board quoted here has both. Peak bandwidth is filled channels × 8 bytes × that speed. Memory is split into interleave sets by capacity, the model's reading of LP2283: each set runs at the bandwidth of the channels it spans, and the readout gives the slowest. Balance is checked by LP2283's rules of channel count, identical channels and matching sockets; LP2283 is written for Lenovo's servers, which take one DIMM a channel, so calling a two-a-channel layout balanced is the model's extension; where in the row the channels sit is not modelled.",
    )
    .goal(
        "full768",
        "Give the board exactly 768 GB with the full peak of both sockets, 1 228.8 GB/s.",
        fig("srv-dimms"),
        "capacity=768&full=1",
        &format!(
            "One 32 GB DIMM in each of the 24 channels: 12 channels a socket at 6 400 MT/s, {} GB/s each, {} for the board. It is the only way. Full bandwidth needs every channel of both sockets filled, and filled once, since a second DIMM drops the socket to 4 400 MT/s; 24 DIMMs of the smaller size make 768 GB, and any 64 GB DIMM among them makes more.
\nThe tempting answer is twelve 64 GB DIMMs on one socket: 768 GB too, but the board's peak is {} GB/s, the other socket has no memory of its own, and every byte its cores read crosses the link between the sockets. LP2283 asks that \"All processor sockets on the same physical server should have the same DIMM configuration\".",
            tidy(sock, 1),
            gbs(board),
            tidy(sock, 1),
        ),
    )
    .hint("Full bandwidth leaves no channel empty and none with a second DIMM. What size of DIMM gives 768 GB then?")
    .goal(
        "third",
        "Give the board 1 TB (1 024 GB), balanced, with every byte reachable at 800 GB/s or more over both sockets together.",
        fig("srv-dimms"),
        "capacity=1024&balanced=1&every_at_least=800",
        &format!(
            "8 channels a socket, one 64 GB DIMM in each: 512 GB a socket, {} GB/s a socket, {} for the board. A third of the bandwidth is gone, the price of 1 TB on this board in this size of DIMM; Lenovo measured 69% for 8 DIMMs where the model's peak gives 66.7%.
\nThe tempting answers keep 32 GB DIMMs. Sixteen of them a socket on 8 channels, two a channel, also make 1 TB and are balanced by the model's extension of LP2283's rules, but the second DIMMs drop the socket to 4 400 MT/s: {} GB/s for the board. Twelve channels plus four second DIMMs a socket make 1 TB with all 12 channels in use, but the four doubled channels form a second interleave set, and the last {} GB of each socket is served by 4 channels at 4 400 MT/s: {} GB/s, and LP2283's rules call it unbalanced. Only the 8 × 64 GB layout passes 800.",
            tidy(memory_gbs(8.0, 6400.0), 1),
            tidy(2.0 * memory_gbs(8.0, 6400.0), 1),
            tidy(2.0 * memory_gbs(8.0, 4400.0), 1),
            4 * 32,
            tidy(2.0 * memory_gbs(4.0, 4400.0), 1),
        ),
    )
    .hint("1 TB is 512 GB a socket. Which layouts of 32 or 64 GB DIMMs give exactly that, and which keep one DIMM a channel?")
    .text(
        r##"
**NUMA as Linux shows it.** On a two-socket server each socket's channels hold their own memory: a **NUMA node** (non-uniform memory access, as *Memory bandwidth and why more cores stop helping* introduced it), at the default of one NUMA node a socket; EPYC can be set to split a socket into 2 or 4. A core reaches its own node's memory directly and the other node's across the link between the sockets, at a lower bandwidth and a longer latency. Linux lists the nodes under `/sys/devices/system/node`, and `numactl -H` prints them with a table of distances, where 10 means local and a larger number further away.

This ARM server is a virtual machine with one node, and says so:

```
$ lscpu | grep -E 'Model name|Socket|NUMA'
Model name:                              Neoverse-N1
Socket(s):                               1
NUMA node(s):                            1
NUMA node0 CPU(s):                       0,1
$ head -3 /sys/devices/system/node/node0/meminfo
Node 0 MemTotal:       12210628 kB
Node 0 MemFree:         3794992 kB
Node 0 MemUsed:         8415636 kB
```

What the cloud's hardware has underneath, the VM cannot see. So do the laptops, each one socket and one node; laptopone, read-only:

```
$ numactl -H
available: 1 nodes (0)
node 0 cpus: 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15
node 0 size: 15313 MB
node 0 free: 10764 MB
node distances:
node     0 
   0:   10 
```

`lstopo-no-graphics` (hwloc 2.13.0) on the same laptop shows that even one socket has structure: `Package L#0` holds two `L3 L#0 (4096KB)` and `L3 L#1 (4096KB)`, each shared by 4 cores of 2 threads. A two-socket server prints two packages, two nodes, and a distance table with a second row.

Where a page lands is decided when it is first written. From Linux's `numa_memory_policy.rst` (v7.0): the system default policy is "local allocation", which "starts at the node containing the cpu where the allocation takes place", and and, in its section on locking, "Page allocation usage of task or vma policy occurs in the fault path": at the first touch, not at `malloc`. A page need not stay there: with automatic NUMA balancing on (`kernel.rst`, `numa_balancing`), "Memory is moved automatically to nodes that access it often." `numactl` changes the policy for a program without changing its code: `--interleave=all` spreads pages over the nodes, "on a page granularity"; `--membind=0` takes memory only from node 0; `--cpunodebind=0` keeps the threads on node 0's cores.
"##,
    )
    .figure(
        fig("srv-numa"),
        "Threads of one program on the model server's two sockets, each reading its own slice of a large array as fast as it can. The model's numbers: each socket's memory gives the 614.4 GB/s of 12 DDR5-6400 channels; the link between the sockets carries 192 GB/s each way (the theoretical rate of three xGMI links at 32 Gb/s a lane, 384 GB/s over both directions in Lenovo's LP1852, written for 4th Gen EPYC; three, as the node in the lanes figure needs; four would give 256); one thread can read at most 24 GB/s. Bandwidth is shared out by max-min fairness: every thread's rate rises together until the memory or the link it uses is full, and the threads that do not use it go on rising. Memory: first touch by each thread puts its slice on its own node; `--interleave=all` spreads every slice over both nodes; `--membind=0` puts all of it on node 0.",
    )
    .goal(
        "halved",
        "With 32 threads on each socket, find the memory setting that gives exactly half the bandwidth of the best one, with no change to the program.",
        fig("srv-numa"),
        "threads=64&halved=1",
        "`--membind=0`: 614.4 GB/s, against 1 228.8 with first touch. All the pages are on node 0, so node 0's channels serve all 64 threads and node 1's sit idle. Socket 1's threads are held by the link first, at 192 GB/s for 32 threads, 6 GB/s each; socket 0's then take what node 0 has left, 422.4 GB/s, 13.2 each. The same happens without `numactl` when one thread fills the whole array before the others start: by the fault-path rule every page lands on that thread's node. A NumPy array filled by the main thread and then read by a thread pool spread over both sockets is that case.
\n`--interleave=all` is the tempting answer, and in this model it costs less: half of every thread's reads cross the link, which limits each thread to 12 GB/s, 768 GB/s in all. And notice that 32 threads on socket 0 alone, with first touch, also give 614.4 GB/s: half the threads give the same as all 64 bound badly.",
    )
    .hint("Which setting leaves one node's memory channels with nothing to do?")
    .text(&format!(
        r##"
**PCIe: lanes, rates and encoding.** Every card and NVMe drive hangs off **PCI Express** links. A link is 1, 2, 4, 8 or 16 **lanes**, each a pair of wires in each direction; a generation fixes the rate a lane signals at, in **GT/s** (billions of transfers a second, one bit a lane each). Not every bit is data. Generations 3 to 5 send 130 bits for every 128 (**128b/130b encoding**). Generation 6 signals with **PAM4**, two bits a symbol, and packs data into fixed-size **flits** that carry their own error correction (FEC) and CRC. Linux v7.0's `drivers/pci/pci.h` holds the arithmetic:

```c
/* PCIe speed to Mb/s reduced by encoding overhead */
#define PCIE_SPEED2MBS_ENC(speed) \
	((speed) == PCIE_SPEED_64_0GT ? 64000*1/1 : \
	 (speed) == PCIE_SPEED_32_0GT ? 32000*128/130 : \
	 (speed) == PCIE_SPEED_16_0GT ? 16000*128/130 : \
	 (speed) == PCIE_SPEED_8_0GT  ?  8000*128/130 : \
```

so the kernel counts 64 GT/s at its full rate: a simplification, since part of each flit is CRC, FEC and link data. One x16 link, each way: Gen 3 at 8 GT/s gives {} GB/s, Gen 4 at 16 GT/s {}, Gen 5 at 32 GT/s {}, Gen 6 at 64 GT/s {}. PCIe 7.0, released by PCI-SIG in June 2025, doubles the rate again: "128.0 GT/s in raw bit rate" and "up to 512GB/s of bidirectional bandwidth via a PCIe Gen7 x16 slot" (ServeTheHome's report of the release, 15 June 2025), {} GB/s each way, and "PCIe 7.0 will also utilize PAM4 signaling and flit-based encoding". Linux v7.0's register definitions (`pci_regs.h`) stop at 64 GT/s.

You can read a link without root: `/sys/bus/pci/devices/<address>/current_link_speed`, `current_link_width` and `max_link_*`. `lspci -vv` shows the same in the device's capabilities, which an ordinary user may not read: here, and on laptopone and laptoptwo without `sudo` (laptopthree has no `lspci`), it prints `Capabilities: <access denied>`. On laptopone, with `sudo`:

```
$ sudo lspci -vv -s 01:00.0 | grep -E 'LnkCap:|LnkSta:'
		LnkCap:	Port #0, Speed 8GT/s, Width x16, ASPM L0s L1, Exit Latency L0s <1us, L1 <4us
		LnkSta:	Speed 8GT/s, Width x8 (downgraded)
$ sudo lspci -vv -s 02:00.0 | grep -E 'LnkCap:|LnkSta:'
		LnkCap:	Port #0, Speed 8GT/s, Width x4, ASPM L1, Exit Latency L1 <8us
		LnkSta:	Speed 8GT/s, Width x4
```

`01:00.0` is its GeForce RTX 3050 Ti. The same run read its sysfs files, printed as `current_link_speed: 8.0 GT/s PCIe`, `current_link_width: 8`, `max_link_speed: 16.0 GT/s PCIe` and `max_link_width: 16`. So sysfs reports a maximum of 16 GT/s x16; LnkCap reports 8GT/s x16; and the link runs at 8 GT/s x8, `(downgraded)`: {} GB/s each way rather than the {} of x16 at that rate. Why is not in the output. My reading: the width is the laptop's design, its processor giving the GPU only 8 lanes; and the two maximum speeds are read from different places, which the output alone cannot settle. `02:00.0` is its NVMe drive, Gen 3 x4: {} GB/s.

And this VM's virtual root ports:

```
$ cat /sys/bus/pci/devices/0000:00:03.0/{{current_link_speed,current_link_width}}
16.0 GT/s PCIe
32
```

Width 32 is no physical slot: no card in the SR665 V3's guide, or in any guide this course quotes, is wider than x16. QEMU's generic root port sets its own numbers; its v7.2.0 source gives the properties `x-speed` a default of `PCIE_LINK_SPEED_16` and `x-width` `PCIE_LINK_WIDTH_32`, which is what these ports claim. The width field the kernel reads has 6 bits (`PCI_EXP_LNKCAP_MLW 0x000003f0`), room for any of them.
"##,
        tidy(link_gbs(Gen::G3, 16), 2),
        tidy(link_gbs(Gen::G4, 16), 2),
        tidy(link_gbs(Gen::G5, 16), 2),
        tidy(link_gbs(Gen::G6, 16), 2),
        tidy(link_gbs(Gen::G7, 16), 2),
        tidy(link_gbs(Gen::G3, 8), 2),
        tidy(link_gbs(Gen::G3, 16), 2),
        tidy(link_gbs(Gen::G3, 4), 2),
    ))
    .about(
        "x16gen4",
        "How many GB/s does a PCIe Gen 4 x16 link carry each way, after encoding?",
        g4,
        0.1,
        "GB/s",
        &format!(
            "{} GB/s. 16 GT/s a lane × 16 lanes = 256 Gb/s on the wire; 128 of every 130 bits are data, 252.06 Gb/s; divided by 8 bits a byte, {} GB/s. Each way at once: a link carries as much in the other direction at the same time.
\nThe tempting 32 GB/s forgets the encoding; the tempting 256 forgets that the rate is in bits. A packet's headers take more on a real transfer, so what a program measures is lower again.",
            tidy(g4, 2),
            tidy(g4, 2),
        ),
    )
    .hint("GT/s × lanes × 128/130, then from bits to bytes.")
    .figure(
        fig("srv-pcie"),
        "One PCIe link between a root port and a device, as a model: pick the generation and the width, and the size of a tensor to move. Raw GB/s is GT/s × lanes ÷ 8; after encoding, Gen 3 to 5 keep 128 bits of every 130 and Gen 6 and 7 are counted at their full rate, as Linux counts Gen 6: a simplification, since part of each flit is CRC, FEC and link data. The time is the tensor's size over the rate after encoding, each way; a real transfer also pays for packet headers and setting up the copy, which the model leaves out. The bar is drawn against one second.",
    )
    .goal(
        "narrow",
        "Find the narrowest Gen 5 link that moves a 10 GB tensor in under a second.",
        fig("srv-pcie").set("gen", 3).set("width", 16),
        "gen=5&size=10&under=1&narrowest=1",
        &format!(
            "x4. Four Gen 5 lanes carry {} GB/s each way, so 10 GB take {} s; at x2, {} GB/s, they take {} s. An NVMe drive's x4 link at Gen 5 would do it; at Gen 3, laptopone's drive's link, 10 GB take {} s.
\nThe lesson of the figure is that width and generation trade one for one: each generation doubles the rate a lane, so a Gen 5 x4 link carries what a Gen 3 x16 did. That is how a server with a fixed number of lanes gets more out of them, and why the next figure counts lanes.",
            tidy(link_gbs(Gen::G5, 4), 2),
            tidy(10.0 / link_gbs(Gen::G5, 4), 3),
            tidy(link_gbs(Gen::G5, 2), 2),
            tidy(10.0 / link_gbs(Gen::G5, 2), 3),
            tidy(10.0 / link_gbs(Gen::G3, 4), 2),
        ),
    )
    .hint("Halve the width until the time passes one second; the width before that is the answer.")
    .text(&format!(
        r##"
**A socket's lanes.** A processor has a fixed number of PCIe lanes, and every slot, riser, drive bay and network card shares them. Intel's page for the Xeon 6980P: "Max # of PCI Express Lanes: 96". For AMD's EPYC, the SR665 V3 guide: each processor provides "128 PCIe 5.0 I/O lanes, 64 lanes available for PCIe and NVMe devices". The other 64 join the processors as **xGMI**, AMD's own link between sockets; the guide's list says "4x xGMI x16 interprocessor links, 1 of which can be used for an additional 16 PCIe 5.0 lanes". By default three xGMI links are used between the processors, "and the fourth xGMI connection is used to provide two PCIe x16 connections for additional PCIe and NVMe devices". So a two-socket EPYC board has 128 lanes for devices with four socket links, or 160 with three; my reading is that the freed link gives 16 lanes on each socket, 80 a socket.

What lanes go where is the board's design:

- **Slots and risers.** A x16 slot is 16 lanes from one socket. Many boards let the firmware split a x16 into two x8 or four x4 (**bifurcation**), which is how a riser or an adapter carries four NVMe drives from one slot.
- **The OCP slot.** Many servers, the SR665 V3 among them, take their network card in a slot of the Open Compute Project's NIC 3.0 form: x16 there.
- **Switches.** A **PCIe switch** turns one upstream link into several downstream ones: more devices than the socket has lanes, sharing the upstream link's bandwidth. Devices behind the same switch can also send to each other without going through the processor.
- **Retimers** regenerate the signal where a path across a board or along a cable is too long for the link's rate.

The model node's devices, each at its full width: four GPUs and four NICs at x16 (a 400 Gb/s NIC needs 50 GB/s, more than the {} GB/s of a Gen 5 x8), four NVMe drives at x4, and a boot drive at x4.
"##,
        tidy(link_gbs(Gen::G5, 8), 2),
    ))
    .number(
        "lanes",
        "How many lanes does the model node need with every device wired straight to a socket at its full width?",
        f64::from(lanes),
        "lanes",
        &format!(
            "{lanes}. Four GPUs and four NICs at 16 lanes are 128; four NVMe drives and the boot drive at 4 are 20. That is more than the 128 a two-socket EPYC board has with four socket links, and fits the 160 it has with three, if each socket's 80 are not overrun.
\nThe tempting 116 gives the NICs 8 lanes each, as a 200 Gb/s card would have; at 400 Gb/s a Gen 5 x8 link is too narrow. And 144 forgets the boot drive."
        ),
    )
    .hint("Count the x16 devices, then the x4 ones.")
    .figure(
        fig("srv-lanes"),
        "The model node's lane budget. Press a device to move it: to socket 0, to socket 1, or behind a PCIe switch once you add one. Pick four socket links (64 lanes a socket for devices) or three (80). A switch takes a x16 link from its socket and gives, in the model, 64 lanes downstream, shared over that one x16 uplink. GPU n is paired with NIC n, as a training job pairs them; the figure counts the pairs whose traffic crosses the link between the sockets. A socket or a switch asked for more lanes than it has is marked over: no such board can be built.",
    )
    .goal(
        "fit",
        "Wire every device straight to a socket, at its full width, with no switch, on a board that can be built.",
        fig("srv-lanes"),
        "fits=1&switches=0",
        &format!(
            "Pick three socket links, then spread the drives: socket 0 starts with the boot drive and all four NVMe drives beside two GPUs and two NICs, 84 lanes, over even its 80. Move two NVMe drives to socket 1: 76 and 72. With four socket links no layout fits without a switch: {lanes} lanes are more than 128, however they are split.
\nThe other way is PCIe switches, each with a GPU and a NIC behind it, so that the pair talks through the switch and the socket's lanes are left for drives. Try it with four links: a switch on each socket, two GPUs and two NICs behind each, and the drives direct."
        ),
    )
    .hint("Where do the extra lanes come from, and which socket has more than it can carry?")
    .goal(
        "crossed",
        "Now make the worst layout that still fits: every GPU's NIC on the other socket.",
        fig("srv-lanes"),
        "fits=1&crossed=4",
        "All four GPUs on one socket, all four NICs on the other, with three socket links: 64 lanes each, with the drives spread so that no socket passes 80 (the boot drive and two NVMe drives on one, two on the other). With four links it fits only with a switch; for example, the GPUs fill one socket's 64 lanes, and on the other a switch carries the four NICs while the drives take 20 of its socket's lanes directly. Every layout like this is a legal board, and the lane count cannot tell it from a good one.
\nWhat it costs: every byte a GPU sends to the network, a gradient in an all-reduce, crosses the socket link on its way from the GPU's socket to the NIC's, sharing the link with every remote memory read. Keeping each GPU's NIC on its socket or behind its switch is common practice, not a rule this lesson quotes a source for; `nvidia-smi topo -m` prints the path between each pair of devices so that you can check it (from memory, not run here), and the scheduler lesson placed tasks beside their GPUs for the same reason.",
    )
    .hint("Put the GPUs on one side and the NICs on the other, then mind the budget.")
    .text(
        r##"
**Drives, CXL and the parts table.** The drives come in shapes named by where they go. **M.2** is the small card of laptops, and of many servers' boot drives (Supermicro's H14SST-G lists "2 M.2 PCIe 5.0 x4 SATA slots (M-key 2280/22110)"). **U.2** is the 2.5-inch NVMe drive in a hot-swap bay. **E1.S** and **E3.S** belong to the EDSFF family (Enterprise and Datacenter Standard Form Factor), whose pins and signals SNIA's SFF-TA-1009 defines: drive shapes made for servers' bays, not taken over from laptops and desktops. On the laptops, `lsblk -d -o NAME,TRAN,MODEL,SIZE` shows NVMe drives on laptopone (`INTEL SSDPEKNU512GZ`) and laptopthree (`SAMSUNG MZVLB512HBJQ-000L7`), both at 8.0 GT/s x4 in sysfs, and a SATA drive on laptoptwo (`Micron_1100_MTFDDAV256TBN`).

**CXL** (Compute Express Link) runs its own protocols over PCIe's wires and connectors. Its best-known use in a server is the **memory expander**: a card or a drive-shaped module of DRAM that the processor uses as memory (Linux shows it as a NUMA node with no cores), adding capacity and bandwidth beyond the DIMM slots. The CXL Consortium's CXL 4.0 white paper (November 2025): "Building on the foundation of PCIe 7.0, CXL 4.0 ... doubles the data rate to 128 GT/s".

**The parts table.** Everything this lesson read from the laptops' firmware came from SMBIOS: type 4 for a processor (`Socket Designation: FP6`, `Core Count: 8` on laptopone), 16 for the memory array, 17 for each module and its slot. On this VM, `/sys/class/dmi/id/` gives the same tables' public fields to any user (`sys_vendor` `QEMU`, `product_name` `KVM Virtual Machine`, a BIOS by `<cloud>` dated `Sep-02-2026`), but `product_serial`, `product_uuid` and `chassis_serial` say `Permission denied`, and the raw tables in `/sys/firmware/dmi/tables/` are readable by root only. Lesson 8 decodes those bytes.
"##,
    )
    .text(
        "**What you can do now**

- Name the parts of a server and say what each is for: sockets, DIMM slots, PCIe slots and risers, the OCP slot, drive bays, fans, power supplies and the BMC; and where a laptop differs.
- Compute a socket's memory bandwidth from its channels and speed, say what a second DIMM a channel or an unbalanced population costs, and fill a board to a capacity at the bandwidth it needs.
- Read a machine's sockets, memory modules, slots and speeds from `lscpu`, `dmidecode`, `numactl -H` and `lstopo`, and its PCIe links from sysfs and `lspci`.
- Say where a page of memory lands, and how `numactl` can halve a program's bandwidth without a line of its code changing.
- Compute a PCIe link's bandwidth by generation and width, and fit a GPU node's devices into its sockets' lanes, with or without switches.

Next: the server built around GPUs.",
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
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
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

/// A rate in GB/s as read, with thousands apart: "1 228.8".
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn gbs(value: f64) -> String {
    let tenths = (value * 10.0).round().max(0.0) as u128;
    let (whole, part) = (tenths / 10, tenths % 10);
    if part == 0 {
        grouped(whole)
    } else {
        format!("{}.{part}", grouped(whole))
    }
}

// Memory population: srv-dimms.

/// MT/s with one DIMM in every filled channel of a socket (LP1608, SR665 V3).
const ONE_DPC_MTS: f64 = 6400.0;
/// MT/s for a socket once any channel has two DIMMs (Supermicro H14SST-G's
/// 2DPC speed; the model's board is a composite).
const TWO_DPC_MTS: f64 = 4400.0;
const CHANNELS: usize = 12;
/// The order channels are filled in (0-based), so that every count of
/// LP2283's Table 2 gives its pattern: 1 is channel A, 2 are G and A,
/// 4 add I and C, and so on to all twelve.
const FILL_ORDER: [usize; CHANNELS] = [6, 5, 3, 8, 4, 7, 1, 10, 2, 9, 0, 11];
/// Channel counts LP2283 calls balanced.
const BALANCED_COUNTS: [usize; 7] = [1, 2, 4, 6, 8, 10, 12];
/// Channel names in LP2283's physical order, left to right: L to G, then
/// A to F, G and A nearest the processor.
const LETTERS: [&str; CHANNELS] = ["L", "K", "J", "I", "H", "G", "A", "B", "C", "D", "E", "F"];

/// A board of two sockets, 12 channels each, two slots a channel; a
/// slot holds 0 (empty), 32 or 64 GB.
#[derive(Clone, Debug)]
pub struct Dimms {
    slots: [[[u32; 2]; CHANNELS]; 2],
    size: u32,
    fill: u32,
    two: bool,
    said: String,
}

impl Dimms {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            slots: [[[0; 2]; CHANNELS]; 2],
            size: if spec.whole("size", 32) == 64 { 64 } else { 32 },
            fill: u32::try_from(spec.whole("fill", 6).clamp(0, 12)).unwrap_or(6),
            two: spec.flag("two"),
            said: String::new(),
        };
        f.lay();
        f
    }

    /// Fills both sockets alike from the controls.
    fn lay(&mut self) {
        self.slots = [[[0; 2]; CHANNELS]; 2];
        for socket in 0..2 {
            for &c in FILL_ORDER.iter().take(self.fill as usize) {
                self.slots[socket][c] = [self.size, if self.two { self.size } else { 0 }];
            }
        }
        self.said = "Both sockets filled alike; press a slot to change one.".to_owned();
    }

    fn press(&mut self, socket: usize, channel: usize, slot: usize) {
        let ch = &mut self.slots[socket][channel];
        let name = format!("socket {socket}, channel {}", LETTERS[channel]);
        if slot == 0 {
            if ch[0] == 0 {
                ch[0] = self.size;
                self.said = format!("A {} GB DIMM in {name}, first slot.", self.size);
            } else if ch[1] != 0 {
                self.said = format!("Empty the second slot of {name} first.");
            } else {
                ch[0] = 0;
                self.said = format!("Emptied {name}.");
            }
        } else if ch[1] != 0 {
            ch[1] = 0;
            self.said = format!("Emptied the second slot of {name}.");
        } else if ch[0] == 0 {
            self.said = format!("The second slot of {name} takes a DIMM only after the first.");
        } else {
            ch[1] = self.size;
            self.said = format!("A {} GB DIMM in {name}, second slot.", self.size);
        }
    }

    fn channel_gb(&self, socket: usize, channel: usize) -> u32 {
        self.slots[socket][channel].iter().sum()
    }

    fn socket_gb(&self, socket: usize) -> u32 {
        (0..CHANNELS).map(|c| self.channel_gb(socket, c)).sum()
    }

    fn capacity(&self) -> u32 {
        self.socket_gb(0) + self.socket_gb(1)
    }

    fn filled(&self, socket: usize) -> usize {
        (0..CHANNELS)
            .filter(|&c| self.channel_gb(socket, c) > 0)
            .count()
    }

    /// MT/s of a socket's memory, or `None` when it has none.
    fn speed(&self, socket: usize) -> Option<f64> {
        if self.filled(socket) == 0 {
            None
        } else if self.slots[socket].iter().any(|ch| ch[1] > 0) {
            Some(TWO_DPC_MTS)
        } else {
            Some(ONE_DPC_MTS)
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn peak(&self, socket: usize) -> f64 {
        self.speed(socket)
            .map_or(0.0, |s| memory_gbs(self.filled(socket) as f64, s))
    }

    fn board_peak(&self) -> f64 {
        self.peak(0) + self.peak(1)
    }

    /// The interleave sets of a socket, slowest last: (GB, channels).
    fn sets(&self, socket: usize) -> Vec<(u32, usize)> {
        let mut levels: Vec<u32> = (0..CHANNELS)
            .map(|c| self.channel_gb(socket, c))
            .filter(|&g| g > 0)
            .collect();
        levels.sort_unstable();
        levels.dedup();
        let mut below = 0;
        let mut out = Vec::new();
        for level in levels {
            let n = (0..CHANNELS)
                .filter(|&c| self.channel_gb(socket, c) >= level)
                .count();
            let gb = (level - below) * u32::try_from(n).unwrap_or(0);
            out.push((gb, n));
            below = level;
        }
        out
    }

    /// The bandwidth of a socket's slowest interleave set.
    #[allow(clippy::cast_precision_loss)]
    fn every(&self, socket: usize) -> f64 {
        match (self.sets(socket).last(), self.speed(socket)) {
            (Some(&(_, n)), Some(s)) => memory_gbs(n as f64, s),
            _ => 0.0,
        }
    }

    fn board_every(&self) -> f64 {
        self.every(0) + self.every(1)
    }

    /// The first of LP2283's rules the board breaks, if any.
    fn unbalanced(&self) -> Option<String> {
        for socket in 0..2 {
            let n = self.filled(socket);
            if n == 0 {
                return Some(format!("socket {socket} has no memory"));
            }
            if !BALANCED_COUNTS.contains(&n) {
                return Some(format!(
                    "{} filled on socket {socket}; LP2283 wants 1, 2, 4, 6, 8, 10 or 12",
                    counted(n, "channel", "channels")
                ));
            }
            let first = self.slots[socket].iter().find(|ch| ch[0] > 0);
            if self.slots[socket]
                .iter()
                .any(|ch| ch[0] > 0 && Some(ch) != first)
            {
                return Some(format!("socket {socket}'s channels are not identical"));
            }
        }
        let shape = |s: usize| {
            let mut v: Vec<[u32; 2]> = self.slots[s].iter().copied().filter(|c| c[0] > 0).collect();
            v.sort_unstable();
            v
        };
        (shape(0) != shape(1)).then(|| "the two sockets are not filled alike".to_owned())
    }

    fn socket_line(&self, socket: usize) -> String {
        match self.speed(socket) {
            None => format!("Socket {socket}: no memory"),
            Some(s) => format!(
                "Socket {socket}: {} GB, {} at {} MT/s, {} GB/s",
                self.socket_gb(socket),
                counted(self.filled(socket), "channel", "channels"),
                grouped(s as u128),
                gbs(self.peak(socket))
            ),
        }
    }
}

impl Figure for Dimms {
    fn size(&self) -> (u32, u32) {
        (400, 334)
    }

    #[allow(clippy::cast_precision_loss, clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for socket in 0..2 {
            let y0 = 8.0 + socket as f64 * 104.0;
            let bad = self.speed(socket) == Some(TWO_DPC_MTS);
            svg.text(
                (8.0, y0 + 12.0),
                if bad {
                    "lf-small lf-bold lf-warn"
                } else {
                    "lf-small lf-bold"
                },
                &self.socket_line(socket),
            );
            svg.text((8.0, y0 + 36.0), "lf-tiny lf-muted", "1st");
            svg.text((8.0, y0 + 60.0), "lf-tiny lf-muted", "2nd");
            for c in 0..CHANNELS {
                let x = 34.0 + c as f64 * 30.0;
                for k in 0..2 {
                    let y = y0 + 22.0 + k as f64 * 24.0;
                    let gb = self.slots[socket][c][k];
                    let label = format!(
                        "Socket {socket}, channel {}, {} slot: {}",
                        LETTERS[c],
                        if k == 0 { "first" } else { "second" },
                        if gb == 0 {
                            "empty".to_owned()
                        } else {
                            format!("{gb} GB")
                        }
                    );
                    svg.hit(&format!("slot:{socket}:{c}:{k}"), &label, |s| {
                        let class = match gb {
                            0 => "lf-bit",
                            32 => "lf-c1",
                            _ => "lf-c2",
                        };
                        s.rect((x, y, 26.0, 20.0), 3.0, class);
                        if gb > 0 {
                            s.text((x + 13.0, y + 14.0), "lf-mid lf-small", &gb.to_string());
                        }
                    });
                }
                svg.text(
                    (34.0 + c as f64 * 30.0 + 13.0, y0 + 82.0),
                    "lf-mid lf-tiny lf-muted",
                    LETTERS[c],
                );
            }
        }
        let peak = self.board_peak();
        svg.text(
            (8.0, 232.0),
            "lf-small",
            &format!("Board: {} GB, peak {} GB/s", self.capacity(), gbs(peak)),
        );
        let every = self.board_every();
        svg.text(
            (8.0, 250.0),
            if every + 1e-9 < peak {
                "lf-small lf-warn"
            } else {
                "lf-small"
            },
            &format!("Every byte at {} GB/s or more", gbs(every)),
        );
        if let Some(why) = self.unbalanced() {
            // The rule LP2283 wants goes on a line of its own.
            let (head, rule) = match why.split_once("; ") {
                Some((head, rule)) => (format!("{head};"), Some(rule)),
                None => (why.clone(), None),
            };
            svg.text(
                (8.0, 268.0),
                "lf-small lf-bad",
                &format!("Unbalanced: {head}"),
            );
            if let Some(rule) = rule {
                svg.text((8.0, 284.0), "lf-small lf-bad", rule);
            }
        } else {
            svg.text(
                (8.0, 268.0),
                "lf-small lf-good",
                "Balanced by LP2283's rules",
            );
        }
        svg.text((8.0, 306.0), "lf-tiny lf-muted", &self.said);
        svg.text(
            (8.0, 324.0),
            "lf-tiny lf-muted",
            "One DIMM a channel: 6 400 MT/s; two in any channel: 4 400 MT/s",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "size",
                "DIMM",
                &["32 GB", "64 GB"],
                usize::from(self.size == 64),
            ),
            slider(
                "fill",
                "Channels filled on each socket",
                (0.0, 12.0, 1.0),
                f64::from(self.fill),
                self.fill.to_string(),
            ),
            toggle("two", "Two DIMMs in each filled channel", self.two),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("size") {
            self.size = if i == 1 { 64 } else { 32 };
            self.lay();
        }
        if let Some(v) = action.set("fill") {
            self.fill = stop(v, 0, 12);
            self.lay();
        }
        if action.pressed() == Some("two") {
            self.two = !self.two;
            self.lay();
        }
        if let Some(rest) = action.hit("slot:") {
            let parts: Vec<usize> = rest.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [s, c, k] = parts[..]
                && s < 2
                && c < CHANNELS
                && k < 2
            {
                self.press(s, c, k);
            }
        }
    }

    fn readout(&self) -> String {
        format!(
            "The board holds {} GB: {}; {}. Its peak is {} GB/s, and every byte is reachable at {} GB/s or more; {}.",
            self.capacity(),
            self.socket_line(0).to_lowercase(),
            self.socket_line(1).to_lowercase(),
            gbs(self.board_peak()),
            gbs(self.board_every()),
            self.unbalanced()
                .map_or("balanced by LP2283's rules".to_owned(), |w| format!(
                    "unbalanced, since {w}"
                ))
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "capacity" => is(want, f64::from(self.capacity())),
            "full" => flag(
                want,
                (self.board_peak() - 2.0 * memory_gbs(12.0, ONE_DPC_MTS)).abs() < 1e-6,
            ),
            "balanced" => flag(want, self.unbalanced().is_none()),
            "every_at_least" => want
                .parse::<f64>()
                .is_ok_and(|x| self.board_every() + 1e-9 >= x),
            _ => false,
        })
    }
}

// Memory placement: srv-numa.

/// GB/s one node's memory gives: 12 channels of DDR5-6400.
const NODE_GBS: f64 = 614.4;
/// GB/s the socket link carries each way: three xGMI links (LP1852).
const LINK_GBS: f64 = 192.0;
/// GB/s one thread can read at most.
const THREAD_GBS: f64 = 24.0;

/// Where the program's memory is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Policy {
    FirstTouch,
    Interleave,
    Bind0,
}

impl Policy {
    const ALL: [Self; 3] = [Self::FirstTouch, Self::Interleave, Self::Bind0];

    fn label(self) -> &'static str {
        match self {
            Self::FirstTouch => "first touch",
            Self::Interleave => "--interleave=all",
            Self::Bind0 => "--membind=0",
        }
    }

    /// The share of a socket-`s` thread's reads that go to node `node`.
    fn share(self, s: usize, node: usize) -> f64 {
        match self {
            Self::FirstTouch => f64::from(u8::from(s == node)),
            Self::Interleave => 0.5,
            Self::Bind0 => f64::from(u8::from(node == 0)),
        }
    }
}

/// What the threads of each socket get: GB/s a thread.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flow {
    rate: [f64; 2],
}

/// Max-min fair rates for `threads` on each socket under `policy`.
/// Resources: node 0, node 1, the link carrying node 1's data to socket
/// 0, and the link carrying node 0's data to socket 1.
#[allow(clippy::needless_range_loop)]
fn share_out(threads: [u32; 2], policy: Policy) -> Flow {
    // How much of resource r one thread of socket s uses per GB/s.
    let uses = |s: usize, r: usize| -> f64 {
        match r {
            0 | 1 => policy.share(s, r),
            2 => f64::from(u8::from(s == 0)) * policy.share(0, 1),
            _ => f64::from(u8::from(s == 1)) * policy.share(1, 0),
        }
    };
    let caps = [NODE_GBS, NODE_GBS, LINK_GBS, LINK_GBS];
    let mut rate = [0.0_f64; 2];
    let mut active = [threads[0] > 0, threads[1] > 0];
    while active.iter().any(|a| *a) {
        let mut step = f64::INFINITY;
        let mut tight = None;
        for (r, cap) in caps.iter().enumerate() {
            let fixed: f64 = (0..2)
                .map(|s| f64::from(threads[s]) * rate[s] * uses(s, r))
                .sum();
            let grow: f64 = (0..2)
                .filter(|&s| active[s])
                .map(|s| f64::from(threads[s]) * uses(s, r))
                .sum();
            if grow > 1e-12 {
                let room = (cap - fixed) / grow;
                if room < step - 1e-12 {
                    step = room;
                    tight = Some(r);
                }
            }
        }
        let level = (0..2)
            .filter(|&s| active[s])
            .map(|s| rate[s])
            .fold(f64::NEG_INFINITY, f64::max);
        let to_cap = THREAD_GBS - level;
        if to_cap <= step + 1e-12 {
            for s in 0..2 {
                if active[s] {
                    rate[s] += to_cap;
                    active[s] = false;
                }
            }
            break;
        }
        for s in 0..2 {
            if active[s] {
                rate[s] += step;
            }
        }
        if let Some(r) = tight {
            for s in 0..2 {
                if active[s] && uses(s, r) > 0.0 {
                    active[s] = false;
                }
            }
        }
    }
    Flow { rate }
}

fn total(threads: [u32; 2], flow: Flow) -> f64 {
    (0..2).map(|s| f64::from(threads[s]) * flow.rate[s]).sum()
}

/// Threads on two sockets reading memory placed by a policy.
#[derive(Clone, Debug)]
pub struct Numa {
    threads: [u32; 2],
    policy: Policy,
}

impl Numa {
    pub fn new(spec: &FigureSpec) -> Self {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = |k: &str| (spec.whole(k, 32).clamp(0, 32) as u32) / 4 * 4;
        Self {
            threads: [n("s0"), n("s1")],
            policy: Policy::ALL[usize::try_from(spec.whole("policy", 0).clamp(0, 2)).unwrap_or(0)],
        }
    }

    fn flow(&self) -> Flow {
        share_out(self.threads, self.policy)
    }

    fn total(&self) -> f64 {
        total(self.threads, self.flow())
    }

    /// The best these threads do: each touching its own pages.
    fn best(&self) -> f64 {
        total(self.threads, share_out(self.threads, Policy::FirstTouch))
    }

    /// GB/s read from node `node`, and GB/s over the link.
    fn loads(&self) -> ([f64; 2], [f64; 2]) {
        let f = self.flow();
        let t = |s: usize| f64::from(self.threads[s]) * f.rate[s];
        let node = [0, 1].map(|n| (0..2).map(|s| t(s) * self.policy.share(s, n)).sum());
        let link = [
            t(0) * self.policy.share(0, 1),
            t(1) * self.policy.share(1, 0),
        ];
        (node, link)
    }

    fn remote(&self) -> f64 {
        let (_, link) = self.loads();
        link[0] + link[1]
    }
}

impl Figure for Numa {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    #[allow(clippy::cast_precision_loss, clippy::needless_range_loop)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let f = self.flow();
        let (node, link) = self.loads();
        for s in 0..2 {
            let x0 = 8.0 + s as f64 * 228.0;
            svg.rect((x0, 8.0, 156.0, 96.0), 6.0, "lf-box");
            svg.text(
                (x0 + 8.0, 24.0),
                "lf-small lf-bold",
                &format!(
                    "Socket {s}: {}",
                    counted(self.threads[s] as usize, "thread", "threads")
                ),
            );
            for i in 0..32 {
                let (col, row) = (f64::from(i % 8), f64::from(i / 8));
                let on = i < self.threads[s];
                svg.circle(
                    (x0 + 18.0 + col * 17.0, 40.0 + row * 14.0),
                    5.0,
                    if on { "lf-on" } else { "lf-dot" },
                );
            }
            svg.text(
                (x0 + 8.0, 98.0),
                "lf-tiny lf-muted",
                &format!("{} GB/s a thread", tidy(f.rate[s], 1)),
            );
            // The node's memory and how full it is.
            svg.rect((x0, 152.0, 156.0, 40.0), 6.0, "lf-c2");
            svg.text(
                (x0 + 8.0, 168.0),
                "lf-small lf-bold",
                &format!("Node {s} memory"),
            );
            let used = node[s] / NODE_GBS;
            svg.rect((x0 + 8.0, 176.0, 140.0, 8.0), 2.0, "lf-box");
            if used > 0.0 {
                svg.rect(
                    (x0 + 8.0, 176.0, 140.0 * used.min(1.0), 8.0),
                    2.0,
                    if used > 0.999 {
                        "lf-fill-warn"
                    } else {
                        "lf-on"
                    },
                );
            }
            svg.text(
                (x0 + 78.0, 206.0),
                "lf-mid lf-tiny",
                &format!("{} of {} GB/s", gbs(node[s]), gbs(NODE_GBS)),
            );
            svg.line((x0 + 78.0, 104.0), (x0 + 78.0, 152.0), "lf-line");
        }
        // The socket link.
        svg.line((164.0, 56.0), (236.0, 56.0), "lf-line");
        svg.text((200.0, 50.0), "lf-mid lf-tiny lf-muted", "link");
        for (i, (from, to)) in [("node 1", "socket 0"), ("node 0", "socket 1")]
            .iter()
            .enumerate()
        {
            let full = link[i] > LINK_GBS - 1e-6;
            svg.text(
                (200.0, 124.0 + i as f64 * 16.0),
                if full {
                    "lf-mid lf-tiny lf-warn"
                } else {
                    "lf-mid lf-tiny"
                },
                &format!("{from} to {to}: {}", gbs(link[i])),
            );
        }
        svg.text(
            (8.0, 232.0),
            "lf-small",
            &format!("Memory: {}", self.policy.label()),
        );
        svg.text(
            (8.0, 252.0),
            "lf-small lf-bold",
            &format!(
                "Total {} GB/s: {} local, {} across the link",
                gbs(self.total()),
                gbs(self.total() - self.remote()),
                gbs(self.remote())
            ),
        );
        svg.text(
            (8.0, 272.0),
            "lf-small lf-muted",
            &format!(
                "The same threads with first touch: {} GB/s",
                gbs(self.best())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "s0",
                "Threads on socket 0",
                (0.0, 32.0, 4.0),
                f64::from(self.threads[0]),
                self.threads[0].to_string(),
            ),
            slider(
                "s1",
                "Threads on socket 1",
                (0.0, 32.0, 4.0),
                f64::from(self.threads[1]),
                self.threads[1].to_string(),
            ),
            pick(
                "policy",
                "Memory",
                &Policy::ALL.map(Policy::label),
                Policy::ALL
                    .iter()
                    .position(|p| *p == self.policy)
                    .unwrap_or(0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("s0") {
            self.threads[0] = stop(v / 4.0, 0, 8) * 4;
        }
        if let Some(v) = action.set("s1") {
            self.threads[1] = stop(v / 4.0, 0, 8) * 4;
        }
        if let Some(i) = action.picked("policy") {
            self.policy = Policy::ALL[i.min(2)];
        }
    }

    fn readout(&self) -> String {
        let f = self.flow();
        format!(
            "With {} on socket 0 and {} on socket 1 and memory by {}, the program reads {} GB/s in all, {} of it across the socket link; each thread on socket 0 gets {} GB/s and each on socket 1 {} GB/s. The same threads with first touch would read {} GB/s.",
            counted(self.threads[0] as usize, "thread", "threads"),
            counted(self.threads[1] as usize, "thread", "threads"),
            self.policy.label(),
            gbs(self.total()),
            gbs(self.remote()),
            tidy(f.rate[0], 1),
            tidy(f.rate[1], 1),
            gbs(self.best()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "threads" => is(want, f64::from(self.threads[0] + self.threads[1])),
            "halved" => flag(
                want,
                self.best() > 0.0 && (self.total() - self.best() / 2.0).abs() < 1e-6,
            ),
            "policy" => want == self.policy.label(),
            _ => false,
        })
    }
}

// One link: srv-pcie.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gen {
    G3,
    G4,
    G5,
    G6,
    G7,
}

impl Gen {
    const ALL: [Self; 5] = [Self::G3, Self::G4, Self::G5, Self::G6, Self::G7];

    fn number(self) -> u32 {
        match self {
            Self::G3 => 3,
            Self::G4 => 4,
            Self::G5 => 5,
            Self::G6 => 6,
            Self::G7 => 7,
        }
    }

    fn gts(self) -> f64 {
        match self {
            Self::G3 => 8.0,
            Self::G4 => 16.0,
            Self::G5 => 32.0,
            Self::G6 => 64.0,
            Self::G7 => 128.0,
        }
    }

    /// The share of bits that are data, as Linux counts it (Gen 6) and
    /// the model carries on (Gen 7).
    fn kept(self) -> f64 {
        match self {
            Self::G3 | Self::G4 | Self::G5 => 128.0 / 130.0,
            Self::G6 | Self::G7 => 1.0,
        }
    }

    fn coding(self) -> &'static str {
        match self {
            Self::G3 | Self::G4 | Self::G5 => "128b/130b",
            Self::G6 | Self::G7 => "PAM4, flits",
        }
    }

    fn from_number(n: i64) -> Self {
        Self::ALL
            .into_iter()
            .find(|g| i64::from(g.number()) == n)
            .unwrap_or(Self::G5)
    }
}

/// GB/s a link carries each way, raw.
fn raw_gbs(generation: Gen, width: u32) -> f64 {
    generation.gts() * f64::from(width) / 8.0
}

/// GB/s a link carries each way after encoding.
fn link_gbs(generation: Gen, width: u32) -> f64 {
    raw_gbs(generation, width) * generation.kept()
}

const WIDTHS: [u32; 5] = [1, 2, 4, 8, 16];

/// One PCIe link and a tensor to move over it.
#[derive(Clone, Debug)]
pub struct Pcie {
    generation: Gen,
    width: usize,
    /// GB.
    size: u32,
}

impl Pcie {
    pub fn new(spec: &FigureSpec) -> Self {
        let w = u32::try_from(spec.whole("width", 16)).unwrap_or(16);
        Self {
            generation: Gen::from_number(spec.whole("gen", 5)),
            width: WIDTHS.iter().position(|x| *x >= w).unwrap_or(4),
            size: u32::try_from(spec.whole("size", 10).clamp(1, 100)).unwrap_or(10),
        }
    }

    fn lanes(&self) -> u32 {
        WIDTHS[self.width]
    }

    fn seconds_at(&self, width: usize) -> f64 {
        f64::from(self.size) / link_gbs(self.generation, WIDTHS[width])
    }

    fn seconds(&self) -> f64 {
        self.seconds_at(self.width)
    }

    /// Under a second here, and not at half the width.
    fn narrowest(&self) -> bool {
        self.seconds() < 1.0 && (self.width == 0 || self.seconds_at(self.width - 1) >= 1.0)
    }
}

impl Figure for Pcie {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let lanes = self.lanes();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "PCIe Gen {} x{lanes}: {} GT/s a lane, {}",
                self.generation.number(),
                tidy(self.generation.gts(), 0),
                self.generation.coding()
            ),
        );
        svg.rect((8.0, 30.0, 92.0, 110.0), 6.0, "lf-c1");
        svg.text((54.0, 82.0), "lf-mid lf-small lf-bold", "root port");
        svg.text((54.0, 98.0), "lf-mid lf-tiny", "in the CPU");
        svg.rect((300.0, 30.0, 92.0, 110.0), 6.0, "lf-c3");
        svg.text((346.0, 82.0), "lf-mid lf-small lf-bold", "device");
        svg.text((346.0, 98.0), "lf-mid lf-tiny", "GPU, NIC, drive");
        let gap = 100.0 / 16.0;
        for i in 0..16 {
            let y = 36.0 + f64::from(i) * gap;
            let used = i < lanes;
            svg.line(
                (100.0, y),
                (300.0, y),
                if used {
                    "lf-live"
                } else {
                    "lf-wire lf-dash lf-thin"
                },
            );
        }
        svg.text(
            (200.0, 152.0),
            "lf-mid lf-tiny lf-muted",
            &format!(
                "{} used of 16 drawn",
                counted(lanes as usize, "lane", "lanes")
            ),
        );
        let raw = raw_gbs(self.generation, lanes);
        let net = link_gbs(self.generation, lanes);
        svg.text(
            (8.0, 176.0),
            "lf-small",
            &format!(
                "Raw {} GB/s each way; after encoding {} GB/s",
                tidy(raw, 2),
                tidy(net, 2)
            ),
        );
        let t = self.seconds();
        svg.text(
            (8.0, 198.0),
            if t < 1.0 {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!("{} GB take {} s", self.size, tidy(t, 3)),
        );
        // The time against one second, the bar's scale two seconds.
        svg.rect((8.0, 208.0, 384.0, 14.0), 3.0, "lf-box");
        svg.rect(
            (8.0, 208.0, (384.0 * t.min(2.0) / 2.0).max(1.5), 14.0),
            3.0,
            if t < 1.0 {
                "lf-fill-good"
            } else {
                "lf-fill-bad"
            },
        );
        svg.line((200.0, 204.0), (200.0, 226.0), "lf-accent-line");
        svg.text((200.0, 240.0), "lf-mid lf-tiny", "1 s");
        svg.text((8.0, 240.0), "lf-tiny lf-muted", "0");
        svg.text((392.0, 240.0), "lf-end lf-tiny lf-muted", "2 s or more");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "gen",
                "Generation",
                &["Gen 3", "Gen 4", "Gen 5", "Gen 6", "Gen 7"],
                Gen::ALL
                    .iter()
                    .position(|g| *g == self.generation)
                    .unwrap_or(2),
            ),
            slider(
                "width",
                "Width",
                (0.0, 4.0, 1.0),
                self.width as f64,
                format!("x{}", self.lanes()),
            ),
            slider(
                "size",
                "Tensor",
                (1.0, 100.0, 1.0),
                f64::from(self.size),
                format!("{} GB", self.size),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("gen") {
            self.generation = Gen::ALL[i.min(4)];
        }
        if let Some(v) = action.set("width") {
            self.width = stop(v, 0, 4) as usize;
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 1, 100);
        }
    }

    fn readout(&self) -> String {
        format!(
            "A PCIe Gen {} x{} link at {} GT/s a lane carries {} GB/s each way raw and {} GB/s after encoding, so a {} GB tensor takes {} s.",
            self.generation.number(),
            self.lanes(),
            tidy(self.generation.gts(), 0),
            tidy(raw_gbs(self.generation, self.lanes()), 2),
            tidy(link_gbs(self.generation, self.lanes()), 2),
            self.size,
            tidy(self.seconds(), 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gen" => is(want, f64::from(self.generation.number())),
            "width" => is(want, f64::from(self.lanes())),
            "size" => is(want, f64::from(self.size)),
            "under" => want
                .parse::<f64>()
                .is_ok_and(|limit| self.seconds() < limit),
            "narrowest" => flag(want, self.narrowest()),
            _ => false,
        })
    }
}

// The node's lanes: srv-lanes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Gpu,
    Nic,
    Drive,
}

#[derive(Clone, Copy, Debug)]
struct Device {
    name: &'static str,
    lanes: u32,
    kind: Kind,
}

const fn dev(name: &'static str, lanes: u32, kind: Kind) -> Device {
    Device { name, lanes, kind }
}

const DEVICES: [Device; 13] = [
    dev("GPU 0", 16, Kind::Gpu),
    dev("GPU 1", 16, Kind::Gpu),
    dev("GPU 2", 16, Kind::Gpu),
    dev("GPU 3", 16, Kind::Gpu),
    dev("NIC 0", 16, Kind::Nic),
    dev("NIC 1", 16, Kind::Nic),
    dev("NIC 2", 16, Kind::Nic),
    dev("NIC 3", 16, Kind::Nic),
    dev("NVMe 0", 4, Kind::Drive),
    dev("NVMe 1", 4, Kind::Drive),
    dev("NVMe 2", 4, Kind::Drive),
    dev("NVMe 3", 4, Kind::Drive),
    dev("Boot", 4, Kind::Drive),
];

/// Lanes a switch takes from its socket, and gives downstream.
const SWITCH_UP: u32 = 16;
const SWITCH_DOWN: u32 = 64;

/// Where a device is wired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Socket(usize),
    Switch(usize),
}

impl Place {
    fn socket(self) -> usize {
        match self {
            Self::Socket(s) | Self::Switch(s) => s,
        }
    }
}

/// The start: GPU and NIC pairs 0 and 1 on socket 0, 2 and 3 on socket
/// 1, and every drive on socket 0.
const START: [Place; 13] = [
    Place::Socket(0),
    Place::Socket(0),
    Place::Socket(1),
    Place::Socket(1),
    Place::Socket(0),
    Place::Socket(0),
    Place::Socket(1),
    Place::Socket(1),
    Place::Socket(0),
    Place::Socket(0),
    Place::Socket(0),
    Place::Socket(0),
    Place::Socket(0),
];

/// The node's devices wired to two sockets.
#[derive(Clone, Debug)]
pub struct Lanes {
    three: bool,
    switch: [bool; 2],
    place: [Place; 13],
}

impl Lanes {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            three: spec.whole("links", 4) == 3,
            switch: [false; 2],
            place: START,
        }
    }

    fn budget(&self) -> u32 {
        if self.three { 80 } else { 64 }
    }

    fn used(&self, socket: usize) -> u32 {
        let direct: u32 = DEVICES
            .iter()
            .zip(self.place)
            .filter(|(_, p)| *p == Place::Socket(socket))
            .map(|(d, _)| d.lanes)
            .sum();
        direct + if self.switch[socket] { SWITCH_UP } else { 0 }
    }

    fn down(&self, socket: usize) -> u32 {
        DEVICES
            .iter()
            .zip(self.place)
            .filter(|(_, p)| *p == Place::Switch(socket))
            .map(|(d, _)| d.lanes)
            .sum()
    }

    fn fits(&self) -> bool {
        (0..2).all(|s| self.used(s) <= self.budget() && self.down(s) <= SWITCH_DOWN)
    }

    fn switches(&self) -> usize {
        self.switch.iter().filter(|s| **s).count()
    }

    /// The pairs whose GPU and NIC sit on different sockets.
    fn crossing(&self) -> Vec<usize> {
        (0..4)
            .filter(|&i| self.place[i].socket() != self.place[4 + i].socket())
            .collect()
    }

    fn cycle(&mut self, i: usize) {
        let mut order = vec![Place::Socket(0), Place::Socket(1)];
        for s in 0..2 {
            if self.switch[s] {
                order.push(Place::Switch(s));
            }
        }
        let at = order.iter().position(|p| *p == self.place[i]).unwrap_or(0);
        self.place[i] = order[(at + 1) % order.len()];
    }

    fn set_switch(&mut self, s: usize) {
        self.switch[s] = !self.switch[s];
        if !self.switch[s] {
            for p in &mut self.place {
                if *p == Place::Switch(s) {
                    *p = Place::Socket(s);
                }
            }
        }
    }

    fn socket_text(&self, s: usize) -> String {
        format!("{} of {} lanes", self.used(s), self.budget())
    }
}

impl Figure for Lanes {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small",
            &format!(
                "{} socket links: {} lanes a socket, {} in all",
                if self.three { "3" } else { "4" },
                self.budget(),
                2 * self.budget()
            ),
        );
        for s in 0..2 {
            let x0 = 8.0 + s as f64 * 196.0;
            let over = self.used(s) > self.budget();
            svg.rect(
                (x0, 22.0, 188.0, 36.0),
                6.0,
                if over { "lf-box lf-fill-bad" } else { "lf-box" },
            );
            svg.text((x0 + 8.0, 38.0), "lf-small lf-bold", &format!("Socket {s}"));
            svg.text(
                (x0 + 8.0, 52.0),
                if over { "lf-small lf-bad" } else { "lf-small" },
                &format!(
                    "{}{}",
                    self.socket_text(s),
                    if over { ": over" } else { "" }
                ),
            );
            let mut top = 66.0;
            if self.switch[s] {
                let down_over = self.down(s) > SWITCH_DOWN;
                svg.rect(
                    (x0, top, 188.0, 18.0),
                    4.0,
                    if down_over {
                        "lf-c5 lf-fill-bad"
                    } else {
                        "lf-c5"
                    },
                );
                svg.text(
                    (x0 + 94.0, top + 13.0),
                    "lf-mid lf-tiny",
                    &format!("switch: x16 up, {} of {} down", self.down(s), SWITCH_DOWN),
                );
                top += 24.0;
            }
            let mine: Vec<usize> = (0..DEVICES.len())
                .filter(|&i| self.place[i].socket() == s)
                .collect();
            for (j, &i) in mine.iter().enumerate() {
                let d = DEVICES[i];
                let x = x0 + (j % 2) as f64 * 95.0;
                let y = top + (j / 2) as f64 * 22.0;
                let behind = matches!(self.place[i], Place::Switch(_));
                let class = match d.kind {
                    Kind::Gpu => "lf-c1",
                    Kind::Nic => "lf-c2",
                    Kind::Drive => "lf-c4",
                };
                let text = format!("{} x{}{}", d.name, d.lanes, if behind { " sw" } else { "" });
                let label = format!(
                    "{}, x{}, on socket {s}{}",
                    d.name,
                    d.lanes,
                    if behind { " behind the switch" } else { "" }
                );
                svg.hit(&format!("dev:{i}"), &label, |g| {
                    g.rect((x, y, 91.0, 18.0), 3.0, class);
                    g.text((x + 45.5, y + 13.0), "lf-mid lf-small", &text);
                });
            }
        }
        let cross = self.crossing();
        svg.text(
            (8.0, 286.0),
            if cross.is_empty() {
                "lf-small"
            } else {
                "lf-small lf-warn"
            },
            &if cross.is_empty() {
                "No GPU and NIC pair crosses the socket link".to_owned()
            } else {
                format!(
                    "Pairs across the socket link: {} of 4 ({})",
                    cross.len(),
                    cross
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
        );
        svg.text(
            (8.0, 306.0),
            if self.fits() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            if self.fits() {
                "Every device has its lanes: this board can be built"
            } else {
                "Too many lanes asked for: no such board"
            },
        );
        svg.text(
            (8.0, 324.0),
            "lf-tiny lf-muted",
            "sw: behind the switch. Press a device to move it.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "links",
                "Socket links",
                &["4 links", "3 links"],
                usize::from(self.three),
            ),
            toggle("sw0", "Switch on socket 0", self.switch[0]),
            toggle("sw1", "Switch on socket 1", self.switch[1]),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("links") {
            self.three = i == 1;
        }
        match action.pressed() {
            Some("sw0") => self.set_switch(0),
            Some("sw1") => self.set_switch(1),
            Some("reset") => {
                self.switch = [false; 2];
                self.place = START;
            }
            _ => {}
        }
        if let Some(i) = action.hit("dev:").and_then(|i| i.parse::<usize>().ok())
            && i < DEVICES.len()
        {
            self.cycle(i);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} socket links, socket 0 uses {} and socket 1 uses {}; {}; {} of the 4 GPU and NIC pairs cross the socket link, and {}.",
            if self.three { "3" } else { "4" },
            self.socket_text(0),
            self.socket_text(1),
            match self.switches() {
                0 => "there is no PCIe switch".to_owned(),
                n => format!(
                    "{} ({} and {} lanes downstream)",
                    counted(n, "switch", "switches"),
                    self.down(0),
                    self.down(1)
                ),
            },
            self.crossing().len(),
            if self.fits() {
                "every device has its lanes"
            } else {
                "too many lanes are asked for"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fits" => flag(want, self.fits()),
            "switches" => is(want, self.switches() as f64),
            "crossed" => is(want, self.crossing().len() as f64),
            "links" => is(want, if self.three { 3.0 } else { 4.0 }),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(tidy(channel_gbs(6400.0), 1), "51.2");
        assert_eq!(tidy(memory_gbs(12.0, 6400.0), 1), "614.4");
        assert_eq!(tidy(memory_gbs(24.0, 6400.0), 1), "1228.8");
        assert_eq!(tidy(memory_gbs(12.0, 8800.0), 1), "844.8");
        assert_eq!(tidy(memory_gbs(12.0, 4800.0), 1), "460.8");
        assert_eq!(tidy(memory_gbs(12.0, 4800.0) * 8.0, 1), "3686.4");
        assert_eq!(tidy(memory_gbs(12.0, 4400.0), 1), "422.4");
        assert_eq!(
            tidy(
                (1.0 - memory_gbs(12.0, 4400.0) / memory_gbs(12.0, 6400.0)) * 100.0,
                2
            ),
            "31.25"
        );
        // The laptops' memory, two channels each at the configured speed.
        assert_eq!(tidy(memory_gbs(2.0, 3200.0), 1), "51.2");
        assert_eq!(tidy(memory_gbs(2.0, 2400.0), 1), "38.4");
        assert_eq!(tidy(memory_gbs(2.0, 2667.0), 1), "42.7");
        // The DIMM goals' numbers.
        assert_eq!(tidy(memory_gbs(8.0, 6400.0), 1), "409.6");
        assert_eq!(tidy(2.0 * memory_gbs(8.0, 6400.0), 1), "819.2");
        assert_eq!(tidy(2.0 * memory_gbs(8.0, 4400.0), 1), "563.2");
        assert_eq!(tidy(memory_gbs(4.0, 4400.0), 1), "140.8");
        assert_eq!(tidy(2.0 * memory_gbs(4.0, 4400.0), 1), "281.6");
        assert_eq!(
            tidy(
                memory_gbs(8.0, 6400.0) / memory_gbs(12.0, 6400.0) * 100.0,
                1
            ),
            "66.7"
        );
        // PCIe.
        assert_eq!(tidy(link_gbs(Gen::G3, 16), 2), "15.75");
        assert_eq!(tidy(link_gbs(Gen::G4, 16), 2), "31.51");
        assert_eq!(tidy(link_gbs(Gen::G5, 16), 2), "63.02");
        assert_eq!(tidy(link_gbs(Gen::G6, 16), 2), "128");
        assert_eq!(tidy(link_gbs(Gen::G7, 16), 2), "256");
        assert!((2.0 * raw_gbs(Gen::G7, 16) - 512.0).abs() < 1e-9);
        assert_eq!(tidy(link_gbs(Gen::G3, 8), 2), "7.88");
        assert_eq!(tidy(link_gbs(Gen::G3, 4), 2), "3.94");
        assert_eq!(tidy(link_gbs(Gen::G5, 8), 2), "31.51");
        assert!(link_gbs(Gen::G5, 8) < 50.0 && link_gbs(Gen::G5, 16) > 50.0);
        assert_eq!(tidy(16.0 * 16.0 * 128.0 / 130.0, 2), "252.06");
        assert_eq!(tidy(link_gbs(Gen::G5, 4), 2), "15.75");
        assert_eq!(tidy(10.0 / link_gbs(Gen::G5, 4), 3), "0.635");
        assert_eq!(tidy(link_gbs(Gen::G5, 2), 2), "7.88");
        assert_eq!(tidy(10.0 / link_gbs(Gen::G5, 2), 3), "1.27");
        assert_eq!(tidy(10.0 / link_gbs(Gen::G3, 4), 2), "2.54");
        // Lanes.
        assert_eq!(node_lanes(), 148);
        assert_eq!(4 * 16 + 4 * 8 + 4 * 4 + 4, 116);
        assert_eq!(node_lanes() - 4, 144);
        assert_eq!(2 * 64 + 2 * 16, 160);
        assert_eq!(gbs(1228.8), "1\u{202f}228.8");
        assert_eq!(gbs(614.4), "614.4");
        assert_eq!(gbs(1024.0), "1\u{202f}024");
    }

    /// Every layout the controls make, both sockets alike.
    fn uniform() -> Vec<Dimms> {
        let mut out = Vec::new();
        for size in [32, 64] {
            for fill in 0..=12 {
                for two in [false, true] {
                    out.push(Dimms::new(
                        &fig("srv-dimms")
                            .set("size", size)
                            .set("fill", fill)
                            .set("two", u8::from(two)),
                    ));
                }
            }
        }
        out
    }

    #[test]
    fn the_board_starts_at_six_channels() {
        let f = Dimms::new(&fig("srv-dimms"));
        assert_eq!(f.capacity(), 384);
        assert_eq!(tidy(f.board_peak(), 1), "614.4");
        assert!(f.unbalanced().is_none());
        assert!(f.draw().contains("Socket 0: 192 GB"));
        assert!(f.readout().contains("The board holds 384 GB"));
        // The fill order gives LP2283's patterns.
        let mut order = FILL_ORDER.to_vec();
        order.sort_unstable();
        assert_eq!(order, (0..12).collect::<Vec<_>>());
        let pat = |n: usize| {
            let mut v: Vec<usize> = FILL_ORDER.iter().take(n).map(|c| c + 1).collect();
            v.sort_unstable();
            v
        };
        assert_eq!(pat(1), vec![7]);
        assert_eq!(pat(2), vec![6, 7]);
        assert_eq!(pat(4), vec![4, 6, 7, 9]);
        assert_eq!(pat(6), vec![4, 5, 6, 7, 8, 9]);
        assert_eq!(pat(8), vec![2, 4, 5, 6, 7, 8, 9, 11]);
        assert_eq!(pat(10), vec![2, 3, 4, 5, 6, 7, 8, 9, 10, 11]);
        // In LP2283's letters: A; G and A; then I and C, H and B, K and E,
        // J and D.
        let named: String = FILL_ORDER.iter().map(|c| LETTERS[*c]).collect();
        assert_eq!(named, "AGICHBKEJDLF");
    }

    #[test]
    fn full_768_is_one_32_gb_dimm_a_channel() {
        let goal = "capacity=768&full=1";
        let mut f = Dimms::new(&fig("srv-dimms"));
        assert!(!f.reached(goal));
        f.act(&set("fill", 12.0));
        assert!(f.reached(goal));
        // The only layout of the controls that does it.
        let hits: Vec<_> = uniform().into_iter().filter(|d| d.reached(goal)).collect();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].size, hits[0].fill, hits[0].two), (32, 12, false));
        // Twelve 64 GB DIMMs on one socket: 768 GB at half the peak.
        let mut one = Dimms::new(&fig("srv-dimms").set("fill", 0).set("size", 64));
        for c in 0..12 {
            one.act(&hit(&format!("slot:0:{c}:0")));
        }
        assert_eq!(one.capacity(), 768);
        assert_eq!(tidy(one.board_peak(), 1), "614.4");
        assert!(!one.reached(goal));
        assert!(
            one.unbalanced()
                .is_some_and(|w| w.contains("socket 1 has no memory"))
        );
        // A second DIMM drops the socket to 4 400 MT/s.
        f.act(&hit("slot:1:0:1"));
        assert_eq!(f.speed(1), Some(4400.0));
        assert_eq!(f.speed(0), Some(6400.0));
        assert!(!f.reached(goal));
        assert!(f.draw().contains("4\u{202f}400 MT/s"));
    }

    #[test]
    fn a_terabyte_balanced_loses_a_third() {
        let goal = "capacity=1024&balanced=1&every_at_least=800";
        let mut f = Dimms::new(&fig("srv-dimms"));
        assert!(!f.reached(goal));
        f.act(&choose("size", 1));
        f.act(&set("fill", 8.0));
        assert!(f.reached(goal));
        assert_eq!(tidy(f.board_every(), 1), "819.2");
        assert_eq!(tidy(f.board_peak(), 1), "819.2");
        let hits: Vec<_> = uniform().into_iter().filter(|d| d.reached(goal)).collect();
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].size, hits[0].fill, hits[0].two), (64, 8, false));
        // 16 × 32 GB a socket on 8 channels, two a channel.
        let two = Dimms::new(
            &fig("srv-dimms")
                .set("size", 32)
                .set("fill", 8)
                .set("two", 1),
        );
        assert_eq!(two.capacity(), 1024);
        assert!(two.unbalanced().is_none());
        assert_eq!(tidy(two.board_every(), 1), "563.2");
        assert!(!two.reached(goal));
        // 12 channels plus four second DIMMs a socket.
        let mut mixed = Dimms::new(&fig("srv-dimms").set("size", 32).set("fill", 12));
        for s in 0..2 {
            for c in 0..4 {
                mixed.act(&hit(&format!("slot:{s}:{c}:1")));
            }
        }
        assert_eq!(mixed.capacity(), 1024);
        assert_eq!(mixed.sets(0), vec![(384, 12), (128, 4)]);
        assert_eq!(tidy(mixed.board_peak(), 1), "844.8");
        assert_eq!(tidy(mixed.every(0), 1), "140.8");
        assert_eq!(tidy(mixed.board_every(), 1), "281.6");
        assert!(
            mixed
                .unbalanced()
                .is_some_and(|w| w.contains("not identical"))
        );
        assert!(!mixed.reached(goal));
        assert!(mixed.draw().contains("Unbalanced"));
    }

    #[test]
    fn slots_fill_in_order() {
        let mut f = Dimms::new(&fig("srv-dimms").set("fill", 0));
        f.act(&hit("slot:0:3:1"));
        assert_eq!(f.capacity(), 0);
        assert!(f.said.contains("only after the first"));
        f.act(&hit("slot:0:3:0"));
        f.act(&hit("slot:0:3:1"));
        assert_eq!(f.channel_gb(0, 3), 64);
        f.act(&hit("slot:0:3:0"));
        assert!(f.said.contains("Empty the second slot"));
        assert_eq!(f.channel_gb(0, 3), 64);
        f.act(&hit("slot:0:3:1"));
        f.act(&hit("slot:0:3:0"));
        assert_eq!(f.capacity(), 0);
        f.act(&hit("slot:9:3:0"));
        assert_eq!(f.capacity(), 0);
    }

    #[test]
    fn numa_shares_by_max_min() {
        let both = [32, 32];
        let ft = share_out(both, Policy::FirstTouch);
        assert_eq!(tidy(total(both, ft), 1), "1228.8");
        assert_eq!(tidy(ft.rate[0], 1), "19.2");
        let il = share_out(both, Policy::Interleave);
        assert_eq!(tidy(total(both, il), 1), "768");
        assert_eq!(tidy(il.rate[0], 1), "12");
        let b0 = share_out(both, Policy::Bind0);
        assert_eq!(tidy(b0.rate[1], 1), "6");
        assert_eq!(tidy(b0.rate[0], 1), "13.2");
        assert_eq!(tidy(total(both, b0), 1), "614.4");
        assert_eq!(tidy(32.0 * b0.rate[0], 1), "422.4");
        // Few threads are limited by themselves.
        let few = share_out([16, 16], Policy::FirstTouch);
        assert_eq!(tidy(total([16, 16], few), 1), "768");
        // One socket alone with first touch: half the 64-thread best.
        let one = share_out([32, 0], Policy::FirstTouch);
        assert_eq!(tidy(total([32, 0], one), 1), "614.4");
        assert_eq!(total([0, 0], share_out([0, 0], Policy::Bind0)), 0.0);
    }

    #[test]
    fn membind_halves_and_nothing_else_does() {
        let goal = "threads=64&halved=1";
        let mut f = Numa::new(&fig("srv-numa"));
        assert!(!f.reached(goal));
        f.act(&choose("policy", 1));
        assert!(!f.reached(goal));
        f.act(&choose("policy", 2));
        assert!(f.reached(goal));
        let draw = f.draw();
        assert!(draw.contains("Total 614.4 GB/s: 422.4 local, 192 across the link"));
        assert!(f.readout().contains("each on socket 1 6 GB/s"));
        // Search every state: only --membind=0 with 64 threads.
        let mut hits = Vec::new();
        for a in 0..=8 {
            for b in 0..=8 {
                for p in 0..3 {
                    let mut g = Numa::new(&fig("srv-numa"));
                    g.act(&set("s0", f64::from(a * 4)));
                    g.act(&set("s1", f64::from(b * 4)));
                    g.act(&choose("policy", p));
                    if g.reached(goal) {
                        hits.push((a * 4, b * 4, p));
                    }
                }
            }
        }
        assert_eq!(hits, vec![(32, 32, 2)]);
    }

    #[test]
    fn the_narrowest_gen5_link_for_10_gb_is_x4() {
        let goal = "gen=5&size=10&under=1&narrowest=1";
        let mut f = Pcie::new(&fig("srv-pcie").set("gen", 3).set("width", 16));
        assert_eq!(f.generation, Gen::G3);
        assert!(!f.reached(goal));
        f.act(&choose("gen", 2));
        assert!(!f.reached(goal));
        let mut hits = Vec::new();
        for w in 0..5 {
            f.act(&set("width", f64::from(w)));
            if f.reached(goal) {
                hits.push(f.lanes());
            }
        }
        assert_eq!(hits, vec![4]);
        f.act(&set("width", 2.0));
        assert!(f.draw().contains("10 GB take 0.635 s"));
        assert!(f.readout().contains("15.75 GB/s after encoding"));
        f.act(&set("width", 1.0));
        assert!(f.draw().contains("10 GB take 1.27 s"));
        f.act(&choose("gen", 4));
        assert!(f.draw().contains("PAM4"));
    }

    #[test]
    fn the_start_does_not_fit() {
        let f = Lanes::new(&fig("srv-lanes"));
        assert_eq!(f.used(0), 84);
        assert_eq!(f.used(1), 64);
        assert!(!f.fits());
        assert!(f.crossing().is_empty());
        assert!(f.draw().contains("84 of 64 lanes: over"));
    }

    /// Every way of wiring the devices straight to the sockets.
    fn direct(three: bool) -> impl Iterator<Item = Lanes> {
        (0..1u32 << 13).map(move |mask| {
            let mut f = Lanes::new(&fig("srv-lanes"));
            f.three = three;
            for i in 0..13 {
                f.place[i] = Place::Socket(((mask >> i) & 1) as usize);
            }
            f
        })
    }

    #[test]
    fn no_switch_fits_only_with_three_links() {
        let goal = "fits=1&switches=0";
        assert!(direct(false).all(|f| !f.reached(goal)));
        assert!(direct(true).any(|f| f.reached(goal)));
        // By the presses the explanation gives.
        let mut f = Lanes::new(&fig("srv-lanes"));
        assert!(!f.reached(goal));
        f.act(&choose("links", 1));
        assert!(!f.reached(goal));
        assert_eq!(f.used(0), 84);
        f.act(&hit("dev:10"));
        f.act(&hit("dev:11"));
        assert_eq!((f.used(0), f.used(1)), (76, 72));
        assert!(f.reached(goal));
        // Four links with a switch a socket, a GPU and NIC pair behind each.
        let mut g = Lanes::new(&fig("srv-lanes"));
        g.act(&press("sw0"));
        g.act(&press("sw1"));
        for i in [0, 1, 4, 5] {
            g.act(&hit(&format!("dev:{i}")));
            g.act(&hit(&format!("dev:{i}")));
        }
        for i in [2, 3, 6, 7] {
            g.act(&hit(&format!("dev:{i}")));
            g.act(&hit(&format!("dev:{i}")));
        }
        assert_eq!(g.place[0], Place::Switch(0));
        assert_eq!(g.place[2], Place::Switch(1));
        assert_eq!((g.used(0), g.used(1)), (36, 16));
        assert!(g.fits());
        assert!(g.crossing().is_empty());
        assert!(g.draw().contains("switch: x16 up, 64 of 64 down"));
        // A switch switched off sends its devices to its socket.
        g.act(&press("sw0"));
        assert_eq!(g.place[0], Place::Socket(0));
    }

    #[test]
    fn every_pair_can_be_crossed() {
        let goal = "fits=1&crossed=4";
        let mut f = Lanes::new(&fig("srv-lanes"));
        assert!(!f.reached(goal));
        f.act(&choose("links", 1));
        // GPUs 2 and 3 to socket 0, NICs 0 and 1 to socket 1, and two NVMe drives over.
        for i in [2, 3] {
            f.act(&hit(&format!("dev:{i}")));
        }
        for i in [4, 5, 10, 11] {
            f.act(&hit(&format!("dev:{i}")));
        }
        assert_eq!((f.used(0), f.used(1)), (76, 72));
        assert!(f.reached(goal));
        assert!(
            f.draw()
                .contains("Pairs across the socket link: 4 of 4 (0, 1, 2, 3)")
        );
        // With four links it takes a switch.
        assert!(direct(false).all(|f| !f.reached(goal)));
        let mut g = f.clone();
        g.act(&choose("links", 0));
        assert!(!g.reached(goal));
        g.act(&press("sw1"));
        // The NICs from socket 1 behind its switch; every drive to socket 1.
        for i in [4, 5, 6, 7, 8, 9, 12] {
            g.act(&hit(&format!("dev:{i}")));
        }
        assert!(g.place[4..8].iter().all(|p| *p == Place::Switch(1)));
        assert!(g.place[8..13].iter().all(|p| *p == Place::Socket(1)));
        assert_eq!((g.used(0), g.used(1), g.down(1)), (64, 36, 64));
        assert!(g.reached(goal));
        assert!(g.readout().contains("4 of the 4 GPU and NIC pairs cross"));
        // The reset puts everything back.
        g.act(&press("reset"));
        assert_eq!(g.used(0), 84);
        assert_eq!(g.switches(), 0);
    }
}
