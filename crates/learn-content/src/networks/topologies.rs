//! Lesson 6: topologies: fat tree, dragonfly, and why.
//!
//! Its figures: a fat tree of identical k-port switches, at two or three
//! levels and with its leaves tapered, counted from the rules of Al-Fares,
//! Loukissas and Vahdat; a dragonfly sized by p, a and h, counted from the
//! rules of Kim, Dally, Scott and Abts; a small dragonfly with the load on
//! every channel under minimal, Valiant and adaptive routing, for three
//! traffic patterns; and the running example's ring all-reduce placed on a
//! tapered two-level tree, with its slowest link.
//!
//! The fat tree is from "A Scalable, Commodity Data Center Network
//! Architecture" (SIGCOMM 2008) and the dragonfly from "Technology-Driven,
//! Highly-Scalable Dragonfly Topology" (ISCA 2008), both read in their
//! authors' PDFs on 9 December 2026. The machines are quoted from their
//! operators' pages as read that day: LUMI's
//! `docs.lumi-supercomputer.eu/hardware/network/` (undated), JUPITER's
//! `fz-juelich.de/en/jsc/jupiter/tech` (last updated 26 June 2026), and
//! NVIDIA's DGX SuperPOD reference architecture for DGX H200 (its pages
//! last updated 2 September 2026). Slurm is quoted from its 26.11
//! documentation (`topology.html`, `topology.conf.html`, `sbatch.html`).
//! Nothing was run: there is no fabric here. Every rate, time and price
//! in the figures is the model's choice; every count is computed.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![topologies()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "topo-fattree" => Box::new(FatTree::new(spec)),
        "topo-dragonfly" => Box::new(Fly::new(spec)),
        "topo-route" => Box::new(Route::new(spec)),
        "topo-place" => Box::new(Place::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// A node's link in the running example, Gb/s.
const LINK_GBPS: f64 = 200.0;

/// Bytes each node sends in a ring all-reduce of 2.6 GB over `nodes`
/// nodes: 2(N − 1)/N of the data (*Distributed training*).
#[allow(clippy::cast_precision_loss)]
fn ring_bytes(nodes: usize) -> f64 {
    if nodes < 2 {
        return 0.0;
    }
    let n = nodes as f64;
    2.0 * (n - 1.0) / n * 2.6e9
}

/// Seconds of wire time for the running example's all-reduce, 16 nodes,
/// over one 200 Gb/s link a node.
fn step_s() -> f64 {
    ring_bytes(16) * 8.0 / (LINK_GBPS * 1e9)
}

/// Endpoints the fat-tree question asks for: 64 nodes of 4 NICs.
const NEED: u64 = 256;

/// Expected paths left without a flow when `flows` flows are hashed
/// independently onto `paths` equal paths.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_wrap)]
fn idle_paths(flows: u32, paths: u32) -> f64 {
    let p = f64::from(paths);
    p * (1.0 - 1.0 / p).powi(flows as i32)
}

/// The chance that `flows` flows hashed onto `paths` paths all land on
/// different ones.
fn no_collision(flows: u32, paths: u32) -> f64 {
    (0..flows).fold(1.0, |acc, i| acc * f64::from(paths - i) / f64::from(paths))
}

#[allow(clippy::too_many_lines)]
fn topologies() -> Lesson {
    let step = step_s();
    let two64 = Tree::new(64, false, 1);
    let k4 = Tree::new(4, true, 1);
    let k48 = Tree::new(48, true, 1);
    let k12 = Tree::new(12, true, 1);
    let k10 = Tree::new(10, true, 1);
    let k24 = Tree::new(24, false, 1);
    let k22 = Tree::new(22, false, 1);
    let k16 = Tree::new(16, true, 1);
    let k16t = Tree::new(16, true, 2);
    let idle = idle_paths(8, 8);
    let fly_paper = Dragonfly { p: 2, a: 4, h: 2 };
    let fly4 = Dragonfly { p: 4, a: 8, h: 4 };
    let fly64 = Dragonfly {
        p: 16,
        a: 32,
        h: 16,
    };
    let fly16 = largest(16, false);
    let any64 = largest(64, false);
    let lumi_g = 23 * 124 + 126;
    let jupiter_hcas: u64 = 5884 * 4;
    let shift = Loads::of(Pattern::Shift);
    let one = Loads::of(Pattern::One);
    let uniform = Loads::of(Pattern::Uniform);
    Lesson::new("networks", "topologies", "Topologies: fat tree, dragonfly, and why", 30)
        .summary("Size a fat tree and a dragonfly from the radix of one switch, say what bisection bandwidth, tapering, ECMP and rail-optimised designs mean for a training job, compare minimal and Valiant routing on a dragonfly, read LUMI's and JUPITER's network descriptions, and say why the scheduler places a job by topology.")
        .text(&format!(
            r#"
*InfiniBand and RoCE* ended with one link and one switch. A cluster has thousands of each, and how they are joined decides what a training job gets.

Take the running example's all-reduce. Each of the 16 nodes sends 2(N − 1)/N of 2.6 GB, {} GB, to its neighbour in the ring (*All-reduce and the network under it*), {} s of wire time at 200 Gb/s. That holds only if every node gets its full 200 Gb/s *while all of them send at once*. Split the cluster into two halves, and the ring crosses between them; a mixture-of-experts layer's all-to-all sends about half of everything across. So the number that matters is not the speed of one port but what the middle can carry.

That number is the **bisection bandwidth**: cut the hosts into two equal halves, add up the capacity of the links the cut crosses, and take the smallest total over all such cuts. A network of N hosts with links of rate B has **full bisection** when that is N/2 × B: any half can talk to the other half at full rate. Al-Fares, Loukissas and Vahdat (SIGCOMM 2008) describe what goes wrong without it: "two nodes connected to the same physical switch may be able to communicate at full bandwidth (e.g., 1Gbps) but moving between switches, potentially across multiple levels in a hierarchy, may limit available bandwidth severely."
"#,
            tidy(ring_bytes(16) / 1e9, 3),
            tidy(step, 3),
        ))
        .text(
            r#"
**A switch's radix is the budget.** A switch has a fixed number of ports, its **radix** k, all at the same rate. One switch of radix 64 joins 64 hosts at full rate, and that is all it can do. For more, switches must be joined to switches, and every port used to join switches is a port not used for a host.

The first step up is the **leaf and spine**, a two-level tree. Each **leaf** switch gives half its ports to hosts and half to uplinks, one to each **spine**: k/2 hosts and k/2 spines. Each spine has k ports, one to each leaf, so there are k leaves. That is k × k/2 = k²/2 hosts, k + k/2 switches, and full bisection: every leaf can send as much up as its hosts send in. Any two hosts on different leaves have k/2 paths between them, one through each spine.

Count the ports bought: (k + k/2) × k ports for k²/2 hosts, 3 switch ports a host, whatever k is. One port faces the host, and the leaf's uplink and the spine's port behind it are the price of reaching every other leaf.
"#,
        )
        .number(
            "twolevel",
            "How many hosts does a non-blocking two-level leaf and spine of 64-port switches connect?",
            two64.hosts() as f64,
            "hosts",
            &format!(
                "{}: 64 leaves with 32 hosts each. Each leaf gives 32 ports to hosts and 32 to the 32 spines, and each spine's 64 ports reach 64 leaves: k²/2 = 64 × 64 / 2 = {}, with {} switches.
\nThe tempting 64 × 64 = 4 096 counts every leaf port as a host port. Half of them must go up, or the hosts of one leaf could send to other leaves at only a fraction of their rate.",
                whole(two64.hosts() as f64),
                whole(two64.hosts() as f64),
                two64.switches(),
            ),
        )
        .hint("A leaf gives half its ports to hosts. How many leaves can one spine reach?")
        .text(&format!(
            r#"
**The fat tree** of Al-Fares and his co-authors adds a third level, still from one kind of switch: "We organize a k-ary fat-tree as shown in Figure 3. There are k pods, each containing two layers of k/2 switches. Each k-port switch in the lower layer is directly connected to k/2 hosts. Each of the remaining k/2 ports is connected to k/2 of the k ports in the aggregation layer of the hierarchy. There are (k/2)² k-port core switches. Each core switch has one port connected to each of k pods."

So a pod is a two-level tree of its own: k/2 **edge** switches with k/2 hosts each, (k/2)² hosts a pod, and k/2 **aggregation** switches whose other k/2 ports go up to the **core**. The counts follow:

- hosts: k pods × (k/2)² = k³/4 ("a fat-tree built with k-port switches supports k³/4 hosts");
- switches: k pods × k + (k/2)² core = 5k²/4;
- paths: between hosts in different pods, one through each core switch, (k/2)².

For k = 4 that is {} hosts and {} switches. The paper's own example, 48-port switches: "The network supports 27,648 hosts, made up of 1,152 subnets with 24 hosts each. There are 576 equal-cost paths between any given pair of hosts in different pods." The ports bought are 5k²/4 × k for k³/4 hosts: 5 a host, against 3 for two levels. A third level buys reach, and pays two ports a host for it. The paper's other point is that "all switching elements are identical", so the whole tree is built from one cheap part, and that a fat tree is "rearrangeably non-blocking": for any pattern there is some set of paths that carries it at full rate.
"#,
            k4.hosts(),
            k4.switches(),
        ))
        .figure(
            fig("topo-fattree"),
            "A tree of identical k-port switches, at two levels (leaf and spine) or three (edge, aggregation and core, in k pods). It is drawn switch by switch for k = 4 and as levels with their counts above. Each leaf or edge switch has k/2 hosts; tapering leaves some of its k/2 uplinks unused, and the switches above them out. Below: the hosts, the switches, the bisection bandwidth with 200 Gb/s links, the switch ports bought a host (the model's measure of cost), and the running example's all-reduce if every byte must leave its leaf. Slide k; pick the levels and the taper.",
        )
        .goal(
            "fit256",
            "A cluster of 64 nodes, each with 4 NICs as LUMI-G's and JUPITER's nodes have, needs 256 endpoints. Find the smallest radix k that connects them at full bisection.",
            fig("topo-fattree"),
            "ratio=1&fits=1&k=12",
            &format!(
                "k = 12 at three levels: {} hosts with {} switches. At k = 10 the fat tree holds {}, six short. At two levels the smallest is k = 24, {} hosts (k = 22 gives {}).
\nThe smallest radix is not the best buy. The three-level tree of 12-port switches needs {} switches and 5 ports a host; the two-level tree of 24-port switches needs {} switches and 3 ports a host. NVIDIA's DGX SuperPOD below joins one scalable unit, 31 nodes' 248 NICs plus the fabric manager's links, with 12 switches at two levels, each with up to 64 ports in use. Radix is the budget: the more ports a switch has, the fewer levels, cables and switches a cluster needs.",
                k12.hosts(),
                k12.switches(),
                k10.hosts(),
                k24.hosts(),
                k22.hosts(),
                k12.switches(),
                k24.switches(),
            ),
        )
        .hint("Three levels give k³/4 hosts, two give k²/2. Try k = 10 and k = 12 with three levels.")
        .number(
            "k48",
            "How many switches does a three-level fat tree of 48-port switches have?",
            k48.switches() as f64,
            "switches",
            &format!(
                "{}: 48 pods of 24 edge and 24 aggregation switches, {} in all, and (48/2)² = {} core switches: 5k²/4 = 5 × 2 304 / 4. They connect k³/4 = {} hosts, the paper's 27,648.
\nThe slip to avoid is counting the core as k/2 switches: each core switch has one port per pod, so it can serve only one uplink from each pod's aggregation switches, and there are (k/2)² such uplinks a pod.",
                whole(k48.switches() as f64),
                whole((k48.leaves() + k48.middle()) as f64),
                whole(k48.top() as f64),
                whole(k48.hosts() as f64),
            ),
        )
        .hint("Each pod has k switches; the core has (k/2)².")
        .text(&format!(
            r#"
**Tapering.** Full bisection is dear, and not every job needs it, so networks are often built with fewer uplinks than host ports. The paper defines the ratio: "We define the term oversubscription to be the ratio of the worst-case achievable aggregate bandwidth among the end hosts to the total bisection bandwidth of a particular communication topology. An oversubscription of 1:1 indicates that all hosts may potentially communicate with arbitrary other hosts at the full bandwidth of their network interface", and "An oversubscription value of 5:1 means that only 20% of available host bandwidth is available for some communication patterns." In 2008 "Typical designs are oversubscribed by a factor of 2.5:1 (400 Mbps) to 8:1 (125 Mbps)".

A leaf with 32 hosts and 16 uplinks is tapered 2:1. What is saved is above it: half the uplinks, and the switches they would have reached. In a three-level tree of 16-port switches, 2:1 at the edge takes the aggregation and core from {} switches to {} and the total from {} to {}, while the hosts stay {}. What a job loses depends on where its bytes go. Bytes that stay under one leaf are untouched. A job whose every byte leaves its leaf at once, an all-to-all, or a ring laid out badly, gets 1/2 of its links' rate, and the running example's all-reduce takes {} s instead of {} s.
"#,
            k16.upper(),
            k16t.upper(),
            k16.switches(),
            k16t.switches(),
            k16t.hosts(),
            tidy(step * k16t.ratio(), 2),
            tidy(step, 3),
        ))
        .goal(
            "taper",
            "In a three-level fat tree, taper the edge so that the switches above the edge are exactly half those of the full tree.",
            fig("topo-fattree").set("k", 16),
            "levels=3&upper_half=1",
            &format!(
                "2:1, with k a multiple of 4: each edge switch uses half its k/2 uplinks, each pod needs half the aggregation switches, and the core, one switch for each aggregation switch's k/2 uplinks, halves with them. At k = 16: {} switches above the edge instead of {}, {} in all instead of {}, and {} switch ports a host instead of 5. The hosts stay {}.
\nThe bisection halves too, to {} Tb/s, and a job that must send every byte out of its leaf runs at half rate: the all-reduce in the worst case takes {} s. With k = 18 the edge has 9 uplinks, and 2:1 cannot be had exactly: 5 uplinks is 1.8:1, which saves less than half. And 4:1 saves more than half for any k above 4, three quarters above the edge when k is a multiple of 8, for a job that may run up to four times slower; at k = 4 an edge switch has only 2 uplinks, so 4:1 is built as 2:1, and the figure says so.",
                k16t.upper(),
                k16.upper(),
                k16t.switches(),
                k16.switches(),
                tidy(k16t.ports_per_host(), 2),
                k16t.hosts(),
                tidy(k16t.bisection_tbps(), 1),
                tidy(step * 2.0, 2),
            ),
        )
        .hint("The switches above the edge follow the uplinks each edge switch uses.")
        .text(
            r#"
**Many paths, one hash.** A fat tree's (k/2)² paths are only worth having if traffic is spread over them. The usual way in IP and Ethernet networks is **ECMP**, equal-cost multipath: of the equal next hops, a switch picks one per flow by a hash, so that a flow's packets keep one path and arrive in order. The paper lists hashing as one of three stateless techniques, "A hashing technique that splits flows among a set of output ports based on the source and destination addresses", and sets them aside for routing tables of its own. It names the flaw: ECMP "performs static load splitting among flows. This does not account for flow bandwidth in making allocation decisions, which can lead to oversubscription even for simple communication patterns."

That is the IP and Ethernet mechanism. An InfiniBand fabric routes by destination, from tables its subnet manager computes for every switch: in OpenSM's default algorithm "each switch is visited and for each target LID a decision is made as to what port should be used to get to that LID" (`opensm(8)`, version 3.3.23 as Debian 13 ships it). The page of JUPITER, the machine described below, credits its fabric's "adaptive routing" on top of that.

This is RSS of *Where the kernel costs time* again, one level up: a hash puts a flow on one queue there, on one path here, and two large flows that hash alike share a path while another stands idle. A training job is the worst case for it: a few very large flows that all start together. Hence the remedies: more flows per connection (NCCL's several sockets per connection, from that lesson), and routing that looks at the load, of which the dragonfly below has more to say.
"#,
        )
        .about(
            "ecmp",
            "Eight elephant flows leave a leaf over 8 equal uplinks, each placed by an independent, uniform hash. On average, how many of the 8 uplinks carry no flow at all?",
            idle,
            0.05,
            "uplinks",
            &format!(
                "About {}. One uplink is missed by one flow with chance 7/8, by all eight with (7/8)⁸ = {}; over 8 uplinks that is 8 × {} = {} idle on average. So some 5.25 uplinks carry the 8 flows, and the flows that share one get half or a third of it each, while capacity sits unused.
\nThe chance that all eight land on different uplinks is 8!/8⁸ = {}%: a perfect spread almost never happens by hashing. The answer 0 assumes the hash spreads flows evenly; it spreads them at random.",
                tidy(idle, 2),
                tidy((7.0_f64 / 8.0).powi(8), 4),
                tidy((7.0_f64 / 8.0).powi(8), 4),
                tidy(idle, 2),
                tidy(no_collision(8, 8) * 100.0, 2),
            ),
        )
        .hint("Work out the chance that one given uplink is missed by all 8 flows.")
        .text(
            r#"
**Rail-optimised.** A GPU server has several NICs, and a design for GPU clusters joins them by **rail**: NIC 0 of every server to one leaf, NIC 1 to another, and so on. NVIDIA's DGX SuperPOD reference architecture for DGX H200 (its pages as updated 2 September 2026) describes its compute fabric as "Rail-optimized, non-blocking, full fat-tree network with eight NDR400 connections per system", and its scalable unit, the SU, so: "Each group of 32 nodes is rail-aligned. Traffic per rail of the DGX H200 systems is always one hop away from the other 31 nodes in a SU. Traffic between nodes, or between rails, traverses the spine layer."

Its table gives one SU as 8 leaf switches, 4 spine switches and 256 spine-leaf cables. Reading the table (the page does not say it in so many words): 256 / 8 = 32 uplinks a leaf beside the 32 nodes it serves, so 64 ports in use on each leaf, non-blocking, and 256 / 4 = 64 on each spine; and 8 leaves for eight connections a system makes one leaf a rail. (In the first SU one node gives way to the fabric's management: 31 nodes, 248 GPUs, eight a node.) Why rails: a collective that pairs GPU 3 of one node with GPU 3 of the others stays on one leaf, one hop, never touching the spines; what must change rails can do so inside a node, over its own GPU-to-GPU links (*More than one GPU in a machine*).
"#,
        )
        .text(&format!(
            r#"
**The dragonfly.** A fat tree's cables are its cost, and at scale many of them are long: the aggregation-to-core third crosses the machine room. Kim, Dally, Scott and Abts (ISCA 2008) start from that: optical cables "have a higher fixed cost (y-intercept) but a lower cost per unit distance (slope) than electrical cables", with the crossover "at 10m". So use few long cables and make them count.

Their dragonfly has three levels, router, group and system. Each router has p terminals, a − 1 local channels to the other routers of its group, and h global channels to routers in other groups: "Hence the radix (or degree) of each router is k = p + a + h − 1." A group of a routers, joined all-to-all by short copper, acts as one **virtual router** with a(p + h) ports, and "Up to g = ah + 1 groups (N = ap(ah + 1) terminals) can be connected with a global diameter of one": every pair of groups shares a global link, and a minimal path crosses at most one. To balance the load, "the network should have a = 2p = 2h", since each packet crosses up to two local channels, one at each end, for one global channel. The paper's example, p = h = 2 and a = 4, has radix {}, {} groups and {} terminals; with p = h = 4 and a = 8, radix {}, {} groups and {} terminals. And "with radix-64 routers, the topology scales to over 256k nodes with a network diameter of only three hops."
"#,
            fly_paper.radix(),
            fly_paper.groups(),
            fly_paper.terminals(),
            fly4.radix(),
            fly4.groups(),
            whole(fly4.terminals() as f64),
        ))
        .figure(
            fig("topo-dragonfly"),
            "A dragonfly of the largest size its routers allow, g = ah + 1 groups, each pair of groups joined by one global link. Left: one group, router by router, joined all-to-all by local links (drawn up to 16 routers). Right: the groups, joined all-to-all by global links (drawn up to 17 groups). Below: the radix, the terminals, the cables, and what uniform traffic sends over the global links under minimal routing, as a share of each link's rate when every terminal sends at full rate. Slide p, a and h.",
        )
        .goal(
            "df64",
            "Build the balanced dragonfly (a = 2p = 2h) with the most terminals whose routers have a radix of at most 64.",
            fig("topo-dragonfly"),
            "balanced=1&radix_at_most=64&terminals=262656",
            &format!(
                "p = h = 16, a = 32: radix {}, {} groups, {} terminals, the paper's \"over 256k\". A balanced dragonfly has radix 4p − 1, so p = 16 is the largest that fits in 64; p = 17 needs 67 ports. Each group has ah = {} global links, and the machine has {} global cables in all, one between each pair of groups.
\nBalance is a choice, not the maximum. With radix 64 and no balance asked, p = h = 16 and a = 33 give {} terminals; and at radix 16 the most is {} terminals from p = h = 4 and a = 9, against {} for the balanced p = h = 4, a = 8 at radix 15. An unbalanced machine leaves some channels busier than others: in that radix-64 machine with a = 33, uniform traffic under minimal routing loads the global links to about p/h = 1 of their rate, {}, and the local ones a little less, {}.",
                fly64.radix(),
                fly64.groups(),
                whole(fly64.terminals() as f64),
                fly64.a * fly64.h,
                whole(fly64.cables() as f64),
                whole(any64.terminals() as f64),
                whole(fly16.terminals() as f64),
                whole(fly4.terminals() as f64),
                tidy(any64.global_load(), 3),
                tidy(any64.local_load(), 3),
            ),
        )
        .hint("With a = 2p = 2h the radix is p + 2p + p − 1. How large can p be?")
        .text(&format!(
            r#"
**LUMI**, as its operator describes it at `docs.lumi-supercomputer.eu/hardware/network/`: "All LUMI compute nodes use the HPE Cray Slingshot-11 200 Gbps network interconnect (NIC)", and "LUMI uses the dragonfly network topology." "Rank 1: multiple compute nodes connected to a switch / Rank 2: multiple switches all-to-all connected with copper cables forming an electrical group / Rank 3: multiple electrical groups all-to-all connected with optical cables." Hence "a maximum of 3 switch hops: one hop inside the source group, one hop between the group and one hop inside the destination group."

The GPU partition: "LUMI-G, the GPU partition, has 24 electrical groups of 124 nodes, except the last group which contains 126 nodes. The groups are composed of 32 switches connected in all-to-all. There are 16 endpoints connected to each of the switches. The LUMI-G compute nodes have 4 endpoints per nodes, each endpoint connected to different switches." That is 23 × 124 + 126 = {} nodes and {} endpoints; a group has 32 × 16 = 512 endpoint connections against 124 × 4 = 496 node endpoints (504 in the last group); the page does not say what the difference is. LUMI-C, the CPU partition, "has 8 electrical groups of 256 nodes" of 16 switches with 16 nodes each, one endpoint a node. The page gives no count of global links.

**JUPITER**, in Jülich (its page updated 26 June 2026): an "InfiniBand NDR fabric implementing a DragonFly+ topology": "At the core of the system, the InfiniBand NDR network connects 25 DragonFly+ groups in the Booster module, as well as 2 extra groups in total for the Cluster module, storage, and administrative infrastructure." In a **Dragonfly+** each group is a fat tree instead of an all-to-all: "Inside each group, connectivity is maximized, with a full fat-tree topology. The network is fully connected, with more than 11000 400 Gb/s global links connecting all groups with each other." The Booster has 5 884 nodes with four GH200 each and "Four latest-generation InfiniBand NDR HCAs ... each with 200 Gbit/s bandwidth": {} adapters, {} Pb/s they can inject, beside more than 4.4 Pb/s of global links (11 000 × 400 Gb/s). In all "about 50000 links and 102000 logical ports, with 25000 end points and 867 high radix switches". **Snellius**, at SURF in Amsterdam, is the Dutch national machine; SURF's public page says only that it has a "fast internal network", and its hardware page needs a login, so its topology is not described here.
"#,
            whole(f64::from(lumi_g)),
            whole(f64::from(lumi_g * 4)),
            whole(jupiter_hcas as f64),
            tidy(jupiter_hcas as f64 * 200.0 / 1e6, 2),
        ))
        .number(
            "lumilocal",
            "A LUMI-G electrical group is 32 switches \"connected in all-to-all\". How many pairs of switches does that join with copper?",
            f64::from(32 * 31 / 2),
            "pairs",
            "496: each of 32 switches joins the other 31, and each pair is counted from both ends, so 32 × 31 / 2. That is a(a − 1)/2 with a = 32, the dragonfly's local channels of one group; a switch spends at least 31 ports on its group and 16 on endpoints, and what is left of its ports can go to global links (the page gives no count of those).
\nThat 496 is also the number of endpoints in a group, 124 × 4, which is a coincidence. 32 × 32 = 1 024 counts every switch as joined to itself and every pair twice.",
        )
        .hint("Each switch joins every other one once. Count the pairs.")
        .text(
            r#"
**Routing on a dragonfly.** Minimal routing takes the one global link between the source group and the destination group: at most a local hop, a global hop and a local hop. The paper: it "works well for load-balanced traffic, but results in very poor performance on adversarial traffic patterns." Its worst case: "each node in group Gi sends traffic to a randomly selected node in group Gi+1. With minimal routing, this pattern will cause all nodes in each group Gi to send all of their traffic across the single global channel to group Gi+1."

**Valiant routing** sends each packet first to a randomly chosen intermediate group, then on to its destination: "Applying Valiant's algorithm to groups suffices to balance load on both the global and local channels", at the cost of crossing "at most two global channels". On benign traffic that cost shows: "VAL achieves approximately half of the network capacity because its load-balancing doubles the load on the global channels." **Adaptive routing**, the paper's UGAL, "chooses between MIN and VAL on a packet-by-packet basis to load-balance the network", by queue lengths and hop counts.
"#,
        )
        .figure(
            fig("topo-route"),
            "The paper's small dragonfly, p = h = 2 and a = 4: 9 groups of 4 routers, 72 nodes, one global link between each pair of groups. Every sending node sends 1 GB at its link's 200 Gb/s, 40 ms if nothing is shared; the job takes as long as its busiest channel needs. Valiant picks the intermediate group uniformly among the seven that are neither source nor destination, counted as an average, not drawn at random; traffic inside a group goes minimally; the adaptive choice is idealised, splitting each flow between the minimal and Valiant paths in the proportion that leaves the busiest channel least loaded, worked out exactly from every channel's load, like the paper's UGAL-G, which knows the loads of the global channels. The global links are drawn plain, overloaded, or unused (dashed). Pick the pattern and the routing.",
        )
        .goal(
            "valhalf",
            "Find a traffic pattern for which Valiant routing at least halves the job's time against minimal routing.",
            fig("topo-route"),
            "routing=valiant&halves=1",
            &format!(
                "Either adversarial pattern. Group i to group i + 1: minimal routing puts all 8 nodes of a group on one global link, 8 times its rate, so the job takes {} ms; Valiant spreads them over seven intermediate groups, and the busiest global link carries 16/7 ≈ {} of a link's rate, {} ms, {} times faster. Group 0 to group 1 alone: {} ms against {} ms, 7 times faster, since the other groups' links are free to carry the detour.
\nIn this small machine the adaptive split does better still on both, {} ms and {} ms, by sending a share of each flow minimally: {} and {} of it go Valiant's way. In the paper's larger network UGAL-G only matches Valiant on this pattern: it \"achieves similar throughput as VAL\".",
                tidy(shift.time_ms(Routing::Minimal), 1),
                tidy(16.0 / 7.0, 2),
                tidy(shift.time_ms(Routing::Valiant), 1),
                tidy(shift.time_ms(Routing::Minimal) / shift.time_ms(Routing::Valiant), 1),
                tidy(one.time_ms(Routing::Minimal), 1),
                tidy(one.time_ms(Routing::Valiant), 1),
                tidy(shift.time_ms(Routing::Adaptive), 1),
                tidy(one.time_ms(Routing::Adaptive), 1),
                percent(shift.adaptive().1),
                percent(one.adaptive().1),
            ),
        )
        .hint("Valiant pays off when minimal routing piles traffic onto one link. Which pattern does that?")
        .choice(
            "uniform",
            "Now pick uniform traffic, every node to every other. What does Valiant routing do to the job's time?",
            &[
                "It makes the job nearly twice as slow",
                "Nothing: the load is spread already",
                "It halves the time, as on the adversarial patterns",
                "It makes it about 7 times slower",
            ],
            0,
            &format!(
                "Nearly twice as slow: {} ms against {} ms. Under uniform traffic minimal routing loads each global link to 64/71 = {} of its rate, below the nodes' own links, so the job runs at full rate. Valiant sends every packet over two global links instead of one, which doubles that to 128/71 = {}, and the global links become the limit.
\n\"Nothing\" would hold for a routing that took the detour only when it helped; the adaptive choice does that, and here sends nothing Valiant's way, {} ms. That is why adaptive routing exists, and why no fixed choice is right for every job.",
                tidy(uniform.time_ms(Routing::Valiant), 1),
                tidy(uniform.time_ms(Routing::Minimal), 1),
                tidy(64.0 / 71.0, 3),
                tidy(128.0 / 71.0, 3),
                tidy(uniform.time_ms(Routing::Adaptive), 1),
            ),
        )
        .with(fig("topo-route").set("routing", "valiant"))
        .text(
            r#"
**What the job sees.** The network decides what a job *can* get; where the job's nodes are decides what it *does* get. Nodes under one leaf, or in one dragonfly group, talk without touching the tapered or global links at all. So a scheduler places jobs by topology, and Slurm (26.11) is told the topology in `topology.conf`, which "describes the cluster's network topology for optimized job resource allocation". Its own example, with `TopologyPlugin=topology/tree` in `slurm.conf`:

```
SwitchName=s0 Nodes=dev[0-5]
SwitchName=s1 Nodes=dev[6-11]
SwitchName=s2 Nodes=dev[12-17]
SwitchName=s3 Switches=s[0-2]
```

Three leaves of six nodes under one switch above them. Placing a job, "The basic algorithm is to identify the lowest level switch in the hierarchy that can satisfy a job's request" and "allocate resources on its underlying leaf switches using a best-fit algorithm." A job can ask for few leaves, and wait for them:

```
#SBATCH --nodes=16
#SBATCH --switches=1
```

`--switches=count[@time]` sets "the maximum number of leaf switches to be used for their job"; the job stays pending until it gets that or the time runs out (`max_switch_wait` in `SchedulerParameters` caps the wait). "For systems with a dragonfly network, configure Slurm with TopologyPlugin=topology/tree plus TopologyParam=dragonfly." On a dragonfly Slurm does not pack a job into one group: "If a single job can not be entirely placed within a single network leaf switch, the job will be spread across as many leaf switches as possible in order to optimize the job's network bandwidth." And there `--switches` accepts only 1: "On a dragonfly network the only switch count supported is 1 since communication performance will be highest when a job is allocate resources on one leaf switch or more than 2 leaf switches." These are the 26.11 pages, not run here.
"#,
        )
        .figure(
            fig("topo-place"),
            "Four leaves of 8 nodes under a spine layer, some nodes busy with another job, and a job of 16 nodes doing the running example's ring all-reduce over one 200 Gb/s link a node. The ring visits the nodes in rank order, here the order you pick them (the model's assumption; the scheduler's placement numbers them by name). A leaf has 8, 4 or 2 uplinks of 200 Gb/s for its 8 nodes; the spine layer is non-blocking; ring flows that leave or enter a leaf share its uplinks, and are assumed spread evenly over them, which hashing does not guarantee. Press free nodes to add them to the job, or a job's node to take it out; place by the scheduler, which fills the leaves with the most free nodes first; pick the taper.",
        )
        .goal(
            "slow2",
            "Keep 16 nodes and the 4:1 taper, and place them so that the all-reduce takes twice as long as the scheduler's placement.",
            fig("topo-place"),
            "nodes=16&taper=4&slower=2",
            &format!(
                "Any placement whose busiest leaf has 4 ring flows leaving or entering it: 4 flows on 2 uplinks get half a link each, so the step takes {} s instead of {} s. One way: pick nodes alternately on leaf 0 and leaf 1 for the first eight ranks, then the rest of leaf 1, then four on leaf 3. Leaf 0 then sends 4 flows up and takes in 4.
\nThe scheduler's placement uses three leaves, but in rank order each leaf has one flow out and one in, so even 2 uplinks are plenty: the node count and the leaves were never the problem, the order was. Put each of leaf 1's eight nodes between two nodes of other leaves and 8 flows share its 2 uplinks: four times as slow. With 1:1 no placement slows the ring at all, which is what full bisection buys.",
                tidy(step * 2.0, 2),
                tidy(step, 3),
            ),
        )
        .hint("A ring's step crosses between leaves each time two neighbouring ranks sit on different leaves. How many such crossings out of one leaf do 2 uplinks take at half rate?")
        .text(
            "**What you can do now**

- Define bisection bandwidth and say why an all-reduce or an all-to-all depends on it, not on one port's speed.
- Size a leaf and spine (k²/2 hosts) and a k-ary fat tree (k³/4 hosts, 5k²/4 switches, (k/2)² paths), and count the switch ports a host each costs.
- Say what a taper saves and what it costs a job whose bytes leave their leaf.
- Explain why ECMP's hashing collides, and what rail-optimised designs do for GPU clusters.
- Size a dragonfly from p, a and h, say when it is balanced, and compare minimal, Valiant and adaptive routing on benign and adversarial traffic.
- Read LUMI's and JUPITER's network descriptions, and say why a scheduler places a job by leaf or group.

Next: measuring what a network does.",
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

/// A share as a whole percentage.
fn percent(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

// The fat tree: topo-fattree.

/// The tapers offered: hosts per uplink asked for at the leaves.
const TAPERS: [u32; 3] = [1, 2, 4];

/// A tree of identical k-port switches, the largest the radix allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tree {
    k: u32,
    /// Three levels (edge, aggregation, core) or two (leaf, spine).
    three: bool,
    /// The taper asked for.
    taper: u32,
}

impl Tree {
    fn new(k: u32, three: bool, taper: u32) -> Self {
        Self { k, three, taper }
    }

    /// Hosts on each leaf or edge switch, and uplinks it could have.
    fn half(self) -> u64 {
        u64::from(self.k / 2)
    }

    /// Uplinks each leaf or edge switch uses.
    fn up(self) -> u64 {
        self.half().div_ceil(u64::from(self.taper)).max(1)
    }

    /// Hosts per uplink, as built.
    #[allow(clippy::cast_precision_loss)]
    fn ratio(self) -> f64 {
        self.half() as f64 / self.up() as f64
    }

    fn hosts(self) -> u64 {
        if self.three {
            u64::from(self.k) * self.half() * self.half()
        } else {
            u64::from(self.k) * self.half()
        }
    }

    /// Leaf or edge switches.
    fn leaves(self) -> u64 {
        if self.three {
            u64::from(self.k) * self.half()
        } else {
            u64::from(self.k)
        }
    }

    /// Aggregation switches (none at two levels).
    fn middle(self) -> u64 {
        if self.three {
            u64::from(self.k) * self.up()
        } else {
            0
        }
    }

    /// Core switches, or spines.
    fn top(self) -> u64 {
        if self.three {
            self.up() * self.half()
        } else {
            self.up()
        }
    }

    /// The switches above the leaves.
    fn upper(self) -> u64 {
        self.middle() + self.top()
    }

    fn switches(self) -> u64 {
        self.leaves() + self.upper()
    }

    /// Cables between switches.
    fn cables(self) -> u64 {
        self.leaves() * self.up() + self.middle() * self.half()
    }

    /// Equal paths between hosts on different leaves (in different pods).
    fn paths(self) -> u64 {
        if self.three {
            self.up() * self.half()
        } else {
            self.up()
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn ports_per_host(self) -> f64 {
        (self.switches() * u64::from(self.k)) as f64 / self.hosts() as f64
    }

    #[allow(clippy::cast_precision_loss)]
    fn bisection_tbps(self) -> f64 {
        self.hosts() as f64 / 2.0 * LINK_GBPS / self.ratio() / 1000.0
    }

    /// The same tree without a taper.
    fn full(self) -> Self {
        Self { taper: 1, ..self }
    }
}

/// The fat tree figure.
#[derive(Clone, Debug)]
pub struct FatTree {
    tree: Tree,
}

impl FatTree {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        let k = stop(spec.number("k", 4.0) / 2.0, 2, 32) * 2;
        let three = spec.whole("levels", 3) != 2;
        let want = spec.whole("taper", 1).max(1) as u32;
        let taper = TAPERS.iter().copied().find(|&t| t >= want).unwrap_or(4);
        Self {
            tree: Tree::new(k, three, taper),
        }
    }

    fn fits(&self) -> bool {
        self.tree.hosts() >= NEED
    }

    /// The taper as built, which a small k can make less than asked.
    fn ratio_label(&self) -> String {
        format!("{}:1", tidy(self.tree.ratio(), 2))
    }

    /// The readout's note when the taper built is not the one asked for.
    fn asked(&self) -> String {
        if (self.tree.ratio() - f64::from(self.tree.taper)).abs() < 1e-9 {
            String::new()
        } else {
            format!(" ({}:1 asked)", self.tree.taper)
        }
    }

    fn draw_small(&self, svg: &mut Svg) {
        let t = self.tree;
        let half = t.half() as usize;
        let up = t.up() as usize;
        if t.three {
            let tops = up * half;
            let core_x = |i: usize| 4.0 + 392.0 * (i as f64 + 0.5) / tops as f64;
            for pod in 0..4usize {
                let x0 = 4.0 + 98.0 * pod as f64;
                let edge_x = |e: usize| x0 + 23.5 + 47.0 * e as f64;
                let agg_x = |a: usize| {
                    if up == 1 { x0 + 47.0 } else { edge_x(a) }
                };
                for e in 0..half {
                    for h in 0..2usize {
                        let hx = edge_x(e) - 10.0 + 20.0 * h as f64;
                        svg.line((hx, 216.0), (edge_x(e), 194.0), "lf-line lf-thin");
                        svg.circle((hx, 222.0), 6.0, "lf-dot");
                    }
                    for a in 0..up {
                        svg.line((edge_x(e), 176.0), (agg_x(a), 136.0), "lf-line");
                    }
                }
                for a in 0..up {
                    for c in a * half..(a + 1) * half {
                        svg.line((agg_x(a), 118.0), (core_x(c), 66.0), "lf-line lf-thin");
                    }
                    svg.rect((agg_x(a) - 19.0, 118.0, 38.0, 18.0), 3.0, "lf-c2");
                    svg.text((agg_x(a), 131.0), "lf-mid lf-tiny", "agg");
                }
                for e in 0..half {
                    svg.rect((edge_x(e) - 19.0, 176.0, 38.0, 18.0), 3.0, "lf-c1");
                    svg.text((edge_x(e), 189.0), "lf-mid lf-tiny", "edge");
                }
                svg.text(
                    (x0 + 47.0, 246.0),
                    "lf-mid lf-tiny lf-muted",
                    &format!("pod {pod}: 4 hosts"),
                );
            }
            for c in 0..tops {
                svg.rect((core_x(c) - 19.0, 48.0, 38.0, 18.0), 3.0, "lf-c3");
                svg.text((core_x(c), 61.0), "lf-mid lf-tiny", "core");
            }
        } else {
            let spine_x = |s: usize| 4.0 + 392.0 * (s as f64 + 0.5) / up as f64;
            for leaf in 0..4usize {
                let x = 4.0 + 98.0 * leaf as f64 + 47.0;
                for h in 0..2usize {
                    let hx = x - 12.0 + 24.0 * h as f64;
                    svg.line((hx, 196.0), (x, 168.0), "lf-line lf-thin");
                    svg.circle((hx, 202.0), 6.0, "lf-dot");
                }
                for s in 0..up {
                    svg.line((x, 150.0), (spine_x(s), 88.0), "lf-line");
                }
                svg.rect((x - 19.0, 150.0, 38.0, 18.0), 3.0, "lf-c1");
                svg.text((x, 163.0), "lf-mid lf-tiny", "leaf");
                svg.text((x, 228.0), "lf-mid lf-tiny lf-muted", "2 hosts");
            }
            for s in 0..up {
                svg.rect((spine_x(s) - 19.0, 70.0, 38.0, 18.0), 3.0, "lf-c3");
                svg.text((spine_x(s), 83.0), "lf-mid lf-tiny", "spine");
            }
        }
    }

    fn draw_levels(&self, svg: &mut Svg) {
        let t = self.tree;
        let rows: Vec<(String, &str)> = if t.three {
            vec![
                (format!("core: {} switches", whole(t.top() as f64)), "lf-c3"),
                (
                    format!(
                        "aggregation: {} switches, {} in each of {} pods",
                        whole(t.middle() as f64),
                        t.up(),
                        t.k
                    ),
                    "lf-c2",
                ),
                (
                    format!(
                        "edge: {} switches, {} hosts each",
                        whole(t.leaves() as f64),
                        t.half()
                    ),
                    "lf-c1",
                ),
                (format!("{} hosts", whole(t.hosts() as f64)), "lf-box"),
            ]
        } else {
            vec![
                (
                    format!("spine: {} switches", whole(t.top() as f64)),
                    "lf-c3",
                ),
                (
                    format!(
                        "leaf: {} switches, {} hosts each",
                        whole(t.leaves() as f64),
                        t.half()
                    ),
                    "lf-c1",
                ),
                (format!("{} hosts", whole(t.hosts() as f64)), "lf-box"),
            ]
        };
        let links: Vec<u64> = if t.three {
            vec![t.middle() * t.half(), t.leaves() * t.up(), t.hosts()]
        } else {
            vec![t.leaves() * t.up(), t.hosts()]
        };
        let gap = if t.three { 56.0 } else { 70.0 };
        for (i, (label, class)) in rows.iter().enumerate() {
            let y = 36.0 + gap * i as f64;
            svg.rect((8.0, y, 384.0, 28.0), 4.0, class);
            svg.text((200.0, y + 18.0), "lf-mid lf-small", label);
            if let Some(n) = links.get(i) {
                svg.line((200.0, y + 28.0), (200.0, y + gap), "lf-line");
                svg.text(
                    (208.0, y + 28.0 + (gap - 28.0) / 2.0 + 4.0),
                    "lf-tiny lf-muted",
                    &format!("{} cables", whole(*n as f64)),
                );
            }
        }
    }
}

impl Figure for FatTree {
    fn size(&self) -> (u32, u32) {
        (400, 334)
    }

    fn draw(&self) -> String {
        let t = self.tree;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!(
                "k = {}, {} levels, taper {}: {} hosts, {} switches",
                t.k,
                if t.three { 3 } else { 2 },
                self.ratio_label(),
                whole(t.hosts() as f64),
                whole(t.switches() as f64)
            ),
        );
        if t.k == 4 {
            self.draw_small(&mut svg);
        } else {
            self.draw_levels(&mut svg);
        }
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "bisection {} Tb/s at 200 Gb/s a host; {} equal paths",
                tidy(t.bisection_tbps(), 1),
                whole(t.paths() as f64)
            ),
        );
        svg.text(
            (8.0, 290.0),
            "lf-small",
            &format!(
                "{} switch ports a host; {} cables between switches",
                tidy(t.ports_per_host(), 2),
                whole(t.cables() as f64)
            ),
        );
        svg.text(
            (8.0, 308.0),
            if self.fits() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "256 endpoints: {}",
                if self.fits() {
                    "they fit"
                } else {
                    "they do not fit"
                }
            ),
        );
        svg.text(
            (8.0, 326.0),
            "lf-small",
            &format!(
                "all-reduce, every byte leaving its leaf: {} s",
                tidy(step_s() * t.ratio(), 3)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let t = self.tree;
        vec![
            slider(
                "k",
                "Switch radix k",
                (4.0, 64.0, 2.0),
                f64::from(t.k),
                format!("{} ports", t.k),
            ),
            pick(
                "levels",
                "Levels",
                &["2 levels", "3 levels"],
                usize::from(t.three),
            ),
            pick(
                "taper",
                "Taper at the leaves",
                &["1:1", "2:1", "4:1"],
                TAPERS.iter().position(|&x| x == t.taper).unwrap_or(0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("k") {
            self.tree.k = stop(v / 2.0, 2, 32) * 2;
        }
        if let Some(i) = action.picked("levels") {
            self.tree.three = i >= 1;
        }
        if let Some(i) = action.picked("taper") {
            self.tree.taper = TAPERS[i.min(2)];
        }
    }

    fn readout(&self) -> String {
        let t = self.tree;
        format!(
            "A {}-level tree of {}-port switches tapered {}{} connects {} hosts with {} switches ({} ports a host), has {} Tb/s of bisection, and {} the 256 endpoints; an all-reduce whose bytes all leave their leaf takes {} s.",
            if t.three { "three" } else { "two" },
            t.k,
            self.ratio_label(),
            self.asked(),
            whole(t.hosts() as f64),
            whole(t.switches() as f64),
            tidy(t.ports_per_host(), 2),
            tidy(t.bisection_tbps(), 1),
            if self.fits() { "fits" } else { "does not fit" },
            tidy(step_s() * t.ratio(), 3),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let t = self.tree;
        all_wanted(goal, |key, want| match key {
            "k" => is(want, f64::from(t.k)),
            "levels" => is(want, if t.three { 3.0 } else { 2.0 }),
            "taper" => is(want, f64::from(t.taper)),
            "ratio" => is(want, t.ratio()),
            "fits" => flag(want, self.fits()),
            "hosts" => is(want, t.hosts() as f64),
            "upper_half" => flag(want, 2 * t.upper() == t.full().upper()),
            _ => false,
        })
    }
}

// The dragonfly: topo-dragonfly.

/// A dragonfly of the largest size: g = ah + 1 groups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dragonfly {
    /// Terminals a router.
    p: u64,
    /// Routers a group.
    a: u64,
    /// Global channels a router.
    h: u64,
}

impl Dragonfly {
    fn radix(self) -> u64 {
        self.p + self.a + self.h - 1
    }

    fn groups(self) -> u64 {
        self.a * self.h + 1
    }

    fn terminals(self) -> u64 {
        self.a * self.p * self.groups()
    }

    fn balanced(self) -> bool {
        self.a == 2 * self.p && self.a == 2 * self.h
    }

    /// Global cables in the machine: each group's ah ends, two to a cable.
    fn cables(self) -> u64 {
        self.groups() * self.a * self.h / 2
    }

    /// Local links in one group, all-to-all.
    fn local(self) -> u64 {
        self.a * (self.a - 1) / 2
    }

    /// The share of uniform traffic that leaves its group.
    #[allow(clippy::cast_precision_loss)]
    fn leaving(self) -> f64 {
        let n = self.terminals() as f64;
        if n <= 1.0 {
            return 0.0;
        }
        (n - (self.a * self.p) as f64) / (n - 1.0)
    }

    /// The load on each global channel, as a share of its rate, when
    /// every terminal sends uniformly at full rate under minimal routing:
    /// one group's ap terminals send ap/(N − 1) of their traffic to each
    /// other group, over the one channel between them.
    #[allow(clippy::cast_precision_loss)]
    fn global_load(self) -> f64 {
        let n = self.terminals() as f64;
        if n <= 1.0 {
            return 0.0;
        }
        let ap = (self.a * self.p) as f64;
        ap * ap / (n - 1.0)
    }

    /// The load on each local channel, router r to router s of a group,
    /// under the same traffic: r's terminals to the h groups whose links
    /// s holds, traffic landing on r for s's terminals from the h groups
    /// whose links r holds, and r's terminals to s's.
    #[allow(clippy::cast_precision_loss)]
    fn local_load(self) -> f64 {
        let n = self.terminals() as f64;
        if n <= 1.0 || self.a < 2 {
            return 0.0;
        }
        let (p, a, h) = (self.p as f64, self.a as f64, self.h as f64);
        (2.0 * h * a * p * p + p * p) / (n - 1.0)
    }
}

/// The dragonfly with the most terminals whose radix is at most `radix`,
/// among the balanced ones if `balanced`.
fn largest(radix: u64, balanced: bool) -> Dragonfly {
    let mut best = Dragonfly { p: 1, a: 1, h: 1 };
    for p in 1..=radix {
        for a in 1..=radix {
            for h in 1..=radix {
                let d = Dragonfly { p, a, h };
                if d.radix() <= radix
                    && (!balanced || d.balanced())
                    && d.terminals() > best.terminals()
                {
                    best = d;
                }
            }
        }
    }
    best
}

/// The dragonfly figure.
#[derive(Clone, Debug)]
pub struct Fly {
    fly: Dragonfly,
}

const MOST_P: u32 = 24;
const MOST_A: u32 = 48;
const MOST_H: u32 = 24;

impl Fly {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            fly: Dragonfly {
                p: u64::from(stop(spec.number("p", 2.0), 1, MOST_P)),
                a: u64::from(stop(spec.number("a", 4.0), 1, MOST_A)),
                h: u64::from(stop(spec.number("h", 2.0), 1, MOST_H)),
            },
        }
    }

    fn balance_label(&self) -> String {
        let d = self.fly;
        if d.balanced() {
            "balanced: a = 2p = 2h".to_owned()
        } else {
            format!(
                "not balanced: a = {}, 2p = {}, 2h = {}",
                d.a,
                2 * d.p,
                2 * d.h
            )
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_group(&self, svg: &mut Svg) {
        let d = self.fly;
        let (cx, cy, r) = (96.0, 130.0, 70.0);
        svg.text(
            (96.0, 34.0),
            "lf-mid lf-small",
            &format!("one group: {}", counted(d.a as usize, "router", "routers")),
        );
        if d.a > 16 {
            svg.circle((cx, cy), r, "lf-box");
            svg.text(
                (cx, cy - 4.0),
                "lf-mid lf-small",
                &format!("{} routers", d.a),
            );
            svg.text(
                (cx, cy + 14.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{} local links", whole(d.local() as f64)),
            );
            return;
        }
        let n = d.a as usize;
        let at = |i: usize| {
            let angle = std::f64::consts::TAU * i as f64 / n as f64 - std::f64::consts::FRAC_PI_2;
            (cx + r * angle.cos(), cy + r * angle.sin())
        };
        for i in 0..n {
            for j in i + 1..n {
                svg.line(at(i), at(j), "lf-rule");
            }
        }
        for i in 0..n {
            let (x, y) = at(i);
            svg.rect((x - 12.0, y - 8.0, 24.0, 16.0), 3.0, "lf-c1");
            svg.text((x, y + 4.0), "lf-mid lf-tiny", &format!("R{i}"));
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_groups(&self, svg: &mut Svg) {
        let d = self.fly;
        let (cx, cy, r) = (300.0, 130.0, 72.0);
        let g = d.groups();
        svg.text(
            (300.0, 34.0),
            "lf-mid lf-small",
            &format!("{} groups", whole(g as f64)),
        );
        let n = g.min(17) as usize;
        let at = |i: usize| {
            let angle = std::f64::consts::TAU * i as f64 / n as f64 - std::f64::consts::FRAC_PI_2;
            (cx + r * angle.cos(), cy + r * angle.sin())
        };
        if g <= 17 {
            for i in 0..n {
                for j in i + 1..n {
                    svg.line(at(i), at(j), "lf-rule");
                }
            }
        } else {
            svg.circle((cx, cy), r, "lf-rule lf-dash lf-none");
            svg.text((cx, cy - 4.0), "lf-mid lf-tiny", "every pair joined");
            svg.text((cx, cy + 9.0), "lf-mid lf-tiny", "by one global link");
        }
        for i in 0..n {
            let (x, y) = at(i);
            svg.circle((x, y), 7.0, "lf-c2");
        }
        if g <= 17 {
            svg.text((cx, cy + 4.0), "lf-mid lf-tiny lf-muted", "all-to-all");
            for i in 0..n {
                let angle =
                    std::f64::consts::TAU * i as f64 / n as f64 - std::f64::consts::FRAC_PI_2;
                svg.text(
                    (
                        cx + (r + 16.0) * angle.cos(),
                        cy + (r + 16.0) * angle.sin() + 3.5,
                    ),
                    "lf-mid lf-tiny",
                    &format!("G{i}"),
                );
            }
        }
    }
}

impl Figure for Fly {
    fn size(&self) -> (u32, u32) {
        (400, 322)
    }

    fn draw(&self) -> String {
        let d = self.fly;
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!(
                "p = {}, a = {}, h = {}: radix {}, {} terminals",
                d.p,
                d.a,
                d.h,
                d.radix(),
                whole(d.terminals() as f64)
            ),
        );
        self.draw_group(&mut svg);
        self.draw_groups(&mut svg);
        svg.text(
            (8.0, 236.0),
            "lf-small",
            &format!(
                "radix p + a + h \u{2212} 1 = {}; groups ah + 1 = {}",
                d.radix(),
                whole(d.groups() as f64)
            ),
        );
        svg.text(
            (8.0, 254.0),
            if d.balanced() {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &self.balance_label(),
        );
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "{} global cables, {} a group; {} local links a group",
                whole(d.cables() as f64),
                d.a * d.h,
                whole(d.local() as f64)
            ),
        );
        svg.text(
            (8.0, 290.0),
            "lf-small",
            &format!(
                "uniform traffic: {} of it crosses a global link,",
                percent(d.leaving())
            ),
        );
        svg.text(
            (8.0, 308.0),
            if d.global_load() > 1.0 + 1e-9 {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &format!(
                "each global link loaded to {} of its rate",
                tidy(d.global_load(), 2)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let d = self.fly;
        vec![
            slider(
                "p",
                "Terminals a router, p",
                (1.0, f64::from(MOST_P), 1.0),
                d.p as f64,
                d.p.to_string(),
            ),
            slider(
                "a",
                "Routers a group, a",
                (1.0, f64::from(MOST_A), 1.0),
                d.a as f64,
                d.a.to_string(),
            ),
            slider(
                "h",
                "Global links a router, h",
                (1.0, f64::from(MOST_H), 1.0),
                d.h as f64,
                d.h.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("p") {
            self.fly.p = u64::from(stop(v, 1, MOST_P));
        }
        if let Some(v) = action.set("a") {
            self.fly.a = u64::from(stop(v, 1, MOST_A));
        }
        if let Some(v) = action.set("h") {
            self.fly.h = u64::from(stop(v, 1, MOST_H));
        }
    }

    fn readout(&self) -> String {
        let d = self.fly;
        format!(
            "With p = {}, a = {} and h = {}, routers of radix {} make {} groups and {} terminals, {}; uniform traffic loads each global link to {} of its rate.",
            d.p,
            d.a,
            d.h,
            d.radix(),
            whole(d.groups() as f64),
            whole(d.terminals() as f64),
            self.balance_label(),
            tidy(d.global_load(), 2),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        let d = self.fly;
        all_wanted(goal, |key, want| match key {
            "p" => is(want, d.p as f64),
            "a" => is(want, d.a as f64),
            "h" => is(want, d.h as f64),
            "balanced" => flag(want, d.balanced()),
            "radix_at_most" => want
                .parse::<f64>()
                .is_ok_and(|w| d.radix() as f64 <= w + 1e-9),
            "terminals" => is(want, d.terminals() as f64),
            _ => false,
        })
    }
}

// Routing on a small dragonfly: topo-route.

const RP: usize = 2;
const RA: usize = 4;
const RH: usize = 2;
const RG: usize = RA * RH + 1;
const RN: usize = RA * RP * RG;
const CHANNELS: usize = 2 * RN + RG * RA * RA + RG * RA * RH;
/// Milliseconds a sending node needs for its 1 GB at 200 Gb/s alone.
const ALONE_MS: f64 = 40.0;

/// A channel's index: a node's own link in, its link out, a local link
/// from one router to another of its group, a global link out of a
/// group's port.
fn inject(t: usize) -> usize {
    t
}

fn eject(t: usize) -> usize {
    RN + t
}

fn local(g: usize, from: usize, to: usize) -> usize {
    2 * RN + (g * RA + from) * RA + to
}

fn global(g: usize, port: usize) -> usize {
    2 * RN + RG * RA * RA + g * RA * RH + port
}

/// The port of group `g` whose global link goes to group `to`: port j
/// leads to group g + j + 1.
fn port_to(g: usize, to: usize) -> usize {
    (to + RG - g - 1) % RG
}

/// Where the global link out of group `g`'s port `j` lands: the group,
/// and the router there that holds its other end (port ah − 1 − j).
fn landing(g: usize, j: usize) -> (usize, usize) {
    ((g + j + 1) % RG, (RA * RH - 1 - j) / RH)
}

/// A node by its group and router.
fn node(t: usize) -> (usize, usize) {
    (t / (RA * RP), (t / RP) % RA)
}

fn hop(loads: &mut [f64], g: usize, from: usize, to: usize, w: f64) {
    if from != to {
        loads[local(g, from, to)] += w;
    }
}

/// The minimal path from group `gs`, router `rs` to group `gd`, router
/// `rd`, in different groups: to the router with the global link, over
/// it, and on to the destination's router.
fn minimal(loads: &mut [f64], (gs, rs): (usize, usize), (gd, rd): (usize, usize), w: f64) {
    let j = port_to(gs, gd);
    hop(loads, gs, rs, j / RH, w);
    loads[global(gs, j)] += w;
    let (_, rb) = landing(gs, j);
    hop(loads, gd, rb, rd, w);
}

/// Valiant's path, averaged over the intermediate groups that are neither
/// source nor destination.
#[allow(clippy::cast_precision_loss)]
fn valiant(loads: &mut [f64], (gs, rs): (usize, usize), (gd, rd): (usize, usize), w: f64) {
    let share = w / (RG - 2) as f64;
    for gi in (0..RG).filter(|&g| g != gs && g != gd) {
        let j = port_to(gs, gi);
        hop(loads, gs, rs, j / RH, share);
        loads[global(gs, j)] += share;
        let (_, rx) = landing(gs, j);
        minimal(loads, (gi, rx), (gd, rd), share);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pattern {
    Uniform,
    Shift,
    One,
}

impl Pattern {
    const ALL: [Self; 3] = [Self::Uniform, Self::Shift, Self::One];

    fn key(self) -> &'static str {
        match self {
            Self::Uniform => "uniform",
            Self::Shift => "shift",
            Self::One => "one",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Uniform => "every node to every other",
            Self::Shift => "every group i to group i + 1",
            Self::One => "group 0 to group 1 alone",
        }
    }

    /// Each sending node's destinations, with the share of its traffic.
    #[allow(clippy::cast_precision_loss)]
    fn flows(self) -> Vec<(usize, usize, f64)> {
        let mut out = Vec::new();
        let per_group = RA * RP;
        for s in 0..RN {
            let g = s / per_group;
            match self {
                Self::Uniform => {
                    for d in (0..RN).filter(|&d| d != s) {
                        out.push((s, d, 1.0 / (RN - 1) as f64));
                    }
                }
                Self::Shift | Self::One => {
                    if self == Self::One && g != 0 {
                        continue;
                    }
                    let to = (g + 1) % RG;
                    for d in to * per_group..(to + 1) * per_group {
                        out.push((s, d, 1.0 / per_group as f64));
                    }
                }
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Routing {
    Minimal,
    Valiant,
    Adaptive,
}

impl Routing {
    const ALL: [Self; 3] = [Self::Minimal, Self::Valiant, Self::Adaptive];

    fn key(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Valiant => "valiant",
            Self::Adaptive => "adaptive",
        }
    }
}

/// The load on every channel, as a share of its rate, for one pattern:
/// what does not depend on the routing (the nodes' own links, traffic
/// inside a group), and the traffic between groups routed each way.
#[derive(Clone, Debug)]
struct Loads {
    fixed: Vec<f64>,
    min: Vec<f64>,
    val: Vec<f64>,
}

impl Loads {
    fn of(pattern: Pattern) -> Self {
        let mut fixed = vec![0.0; CHANNELS];
        let mut min = vec![0.0; CHANNELS];
        let mut val = vec![0.0; CHANNELS];
        for (s, d, w) in pattern.flows() {
            fixed[inject(s)] += w;
            fixed[eject(d)] += w;
            let (from, to) = (node(s), node(d));
            if from.0 == to.0 {
                hop(&mut fixed, from.0, from.1, to.1, w);
            } else {
                minimal(&mut min, from, to, w);
                valiant(&mut val, from, to, w);
            }
        }
        Self { fixed, min, val }
    }

    /// The loads when a share `f` of the traffic between groups goes
    /// Valiant's way.
    fn mixed(&self, f: f64) -> Vec<f64> {
        (0..CHANNELS)
            .map(|c| self.fixed[c] + (1.0 - f) * self.min[c] + f * self.val[c])
            .collect()
    }

    fn busiest(loads: &[f64]) -> (usize, f64) {
        loads
            .iter()
            .copied()
            .enumerate()
            .fold(
                (0, 0.0),
                |best, (c, l)| if l > best.1 + 1e-12 { (c, l) } else { best },
            )
    }

    /// The idealised adaptive split: the busiest channel's load and the
    /// smallest share sent Valiant's way that makes it least, found
    /// exactly. Each channel's load is a line in the share, so the
    /// busiest is their upper envelope, lowest at 0, at 1 or where two
    /// lines cross: every such point is tried.
    fn adaptive(&self) -> (f64, f64) {
        let mut lines: Vec<(f64, f64)> = Vec::new();
        for c in 0..CHANNELS {
            let line = (self.fixed[c] + self.min[c], self.val[c] - self.min[c]);
            if !lines
                .iter()
                .any(|l| (l.0 - line.0).abs() < 1e-12 && (l.1 - line.1).abs() < 1e-12)
            {
                lines.push(line);
            }
        }
        let mut shares = vec![0.0, 1.0];
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                if (a.1 - b.1).abs() > 1e-12 {
                    let f = (b.0 - a.0) / (a.1 - b.1);
                    if f > 0.0 && f < 1.0 {
                        shares.push(f);
                    }
                }
            }
        }
        let peak = |f: f64| lines.iter().map(|l| l.0 + l.1 * f).fold(0.0_f64, f64::max);
        let least = shares
            .iter()
            .map(|&f| peak(f))
            .fold(f64::INFINITY, f64::min);
        let share = shares
            .iter()
            .copied()
            .filter(|&f| peak(f) <= least + 1e-9)
            .fold(f64::INFINITY, f64::min);
        (least, share)
    }

    fn share(&self, routing: Routing) -> f64 {
        match routing {
            Routing::Minimal => 0.0,
            Routing::Valiant => 1.0,
            Routing::Adaptive => self.adaptive().1,
        }
    }

    fn loads(&self, routing: Routing) -> Vec<f64> {
        self.mixed(self.share(routing))
    }

    fn time_ms(&self, routing: Routing) -> f64 {
        ALONE_MS * Self::busiest(&self.loads(routing)).1
    }
}

/// What a channel is, in words.
fn channel_name(c: usize) -> String {
    if c < RN {
        let (g, r) = node(c);
        format!("a node's link into R{r} of G{g}")
    } else if c < 2 * RN {
        let (g, r) = node(c - RN);
        format!("a node's link out of R{r} of G{g}")
    } else if c < 2 * RN + RG * RA * RA {
        let i = c - 2 * RN;
        let g = i / (RA * RA);
        format!("a local link in G{g}")
    } else {
        let i = c - 2 * RN - RG * RA * RA;
        let (g, j) = (i / (RA * RH), i % (RA * RH));
        format!("the global link G{g} to G{}", landing(g, j).0)
    }
}

/// The routing figure.
#[derive(Clone, Debug)]
pub struct Route {
    pattern: Pattern,
    routing: Routing,
    loads: Loads,
}

impl Route {
    pub fn new(spec: &FigureSpec) -> Self {
        let pattern = Pattern::ALL
            .into_iter()
            .find(|p| p.key() == spec.text("pattern", "uniform"))
            .unwrap_or(Pattern::Uniform);
        let routing = Routing::ALL
            .into_iter()
            .find(|r| r.key() == spec.text("routing", "minimal"))
            .unwrap_or(Routing::Minimal);
        Self {
            pattern,
            routing,
            loads: Loads::of(pattern),
        }
    }

    fn time(&self, routing: Routing) -> f64 {
        self.loads.time_ms(routing)
    }

    fn halves(&self) -> bool {
        self.time(self.routing) <= self.time(Routing::Minimal) / 2.0 + 1e-9
    }
}

impl Figure for Route {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 18.0),
            "lf-small lf-bold",
            &format!("{}: {} routing", self.pattern.says(), self.routing.key()),
        );
        let loads = self.loads.loads(self.routing);
        let (cx, cy, r) = (200.0, 128.0, 94.0);
        let at = |g: usize| {
            let angle = std::f64::consts::TAU * g as f64 / RG as f64 - std::f64::consts::FRAC_PI_2;
            (cx + r * angle.cos(), cy + r * angle.sin())
        };
        for g in 0..RG {
            for j in 0..RA * RH {
                let (to, _) = landing(g, j);
                if to < g {
                    continue;
                }
                let back = port_to(to, g);
                let load = loads[global(g, j)].max(loads[global(to, back)]);
                let class = if load > 1.0 + 1e-9 {
                    "lf-bad-line"
                } else if load > 1e-9 {
                    "lf-line lf-thin"
                } else {
                    "lf-rule lf-dash"
                };
                svg.line(at(g), at(to), class);
            }
        }
        for g in 0..RG {
            let (x, y) = at(g);
            svg.rect((x - 17.0, y - 9.0, 34.0, 18.0), 3.0, "lf-c2");
            svg.text((x, y + 4.0), "lf-mid lf-tiny", &format!("G{g}"));
        }
        let (busy, peak) = Loads::busiest(&loads);
        svg.text(
            (8.0, 250.0),
            "lf-small",
            &format!(
                "busiest: {}, at {} of its rate",
                channel_name(busy),
                tidy(peak, 2)
            ),
        );
        for (i, routing) in Routing::ALL.into_iter().enumerate() {
            let chosen = routing == self.routing;
            let mut line = format!("{}: {} ms", routing.key(), tidy(self.time(routing), 1));
            if routing == Routing::Adaptive {
                line.push_str(&format!(
                    ", {} of it by Valiant",
                    percent(self.loads.adaptive().1)
                ));
            }
            svg.text(
                (8.0, 270.0 + 18.0 * i as f64),
                if chosen {
                    "lf-small lf-bold"
                } else {
                    "lf-small lf-muted"
                },
                &line,
            );
        }
        svg.text(
            (392.0, 324.0),
            "lf-end lf-tiny lf-muted",
            "dashed: an unused global link",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "pattern",
                "Pattern",
                &["uniform", "i to i + 1", "0 to 1"],
                Pattern::ALL
                    .iter()
                    .position(|&p| p == self.pattern)
                    .unwrap_or(0),
            ),
            pick(
                "routing",
                "Routing",
                &["minimal", "Valiant", "adaptive"],
                Routing::ALL
                    .iter()
                    .position(|&r| r == self.routing)
                    .unwrap_or(0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("pattern") {
            self.pattern = Pattern::ALL[i.min(2)];
            self.loads = Loads::of(self.pattern);
        }
        if let Some(i) = action.picked("routing") {
            self.routing = Routing::ALL[i.min(2)];
        }
    }

    fn readout(&self) -> String {
        let loads = self.loads.loads(self.routing);
        let (busy, peak) = Loads::busiest(&loads);
        format!(
            "With {} and {} routing the busiest channel is {}, at {} of its rate, so the job takes {} ms against {} ms with minimal routing.",
            self.pattern.says(),
            self.routing.key(),
            channel_name(busy),
            tidy(peak, 2),
            tidy(self.time(self.routing), 1),
            tidy(self.time(Routing::Minimal), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pattern" => want == self.pattern.key(),
            "routing" => want == self.routing.key(),
            "halves" => flag(want, self.halves()),
            _ => false,
        })
    }
}

// Placing the job: topo-place.

const LEAVES: usize = 4;
const SLOTS: usize = 8;
const JOB: usize = 16;
/// Nodes busy with another job, by leaf and slot.
const BUSY: [usize; 10] = [1, 4, 6, 16, 18, 19, 21, 23, 26, 30];
/// Uplinks a leaf has, for each taper offered.
const UPLINKS: [(u32, usize); 3] = [(1, 8), (2, 4), (4, 2)];

/// The placement figure.
#[derive(Clone, Debug)]
pub struct Place {
    /// The job's nodes, in rank order.
    order: Vec<usize>,
    /// Index into [`UPLINKS`].
    taper: usize,
}

impl Place {
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.whole("taper", 4);
        let taper = UPLINKS
            .iter()
            .position(|&(t, _)| i64::from(t) == want)
            .unwrap_or(2);
        let mut place = Self {
            order: Vec::new(),
            taper,
        };
        place.pack();
        place
    }

    fn free(slot: usize) -> bool {
        !BUSY.contains(&slot)
    }

    /// The model's scheduler: leaves with the most free nodes first, as
    /// few leaves as will hold the job, ranks in node-name order.
    fn pack(&mut self) {
        let mut leaves: Vec<usize> = (0..LEAVES).collect();
        let free_on = |l: usize| {
            (l * SLOTS..(l + 1) * SLOTS)
                .filter(|&s| Self::free(s))
                .count()
        };
        leaves.sort_by_key(|&l| (std::cmp::Reverse(free_on(l)), l));
        let mut chosen = Vec::new();
        for l in leaves {
            for s in (l * SLOTS..(l + 1) * SLOTS).filter(|&s| Self::free(s)) {
                if chosen.len() < JOB {
                    chosen.push(s);
                }
            }
        }
        chosen.sort_unstable();
        self.order = chosen;
    }

    fn uplinks(&self) -> usize {
        UPLINKS[self.taper].1
    }

    /// Ring flows leaving and entering each leaf.
    fn crossings(&self) -> Vec<(usize, usize)> {
        let mut out = vec![(0, 0); LEAVES];
        let n = self.order.len();
        if n < 2 {
            return out;
        }
        for i in 0..n {
            let (a, b) = (self.order[i] / SLOTS, self.order[(i + 1) % n] / SLOTS);
            if a != b {
                out[a].0 += 1;
                out[b].1 += 1;
            }
        }
        out
    }

    /// How many times slower than full rate the ring runs.
    #[allow(clippy::cast_precision_loss)]
    fn slower(&self) -> f64 {
        let worst = self
            .crossings()
            .iter()
            .map(|&(o, i)| o.max(i))
            .max()
            .unwrap_or(0);
        (worst as f64 / self.uplinks() as f64).max(1.0)
    }

    fn step(&self) -> f64 {
        ring_bytes(self.order.len()) * 8.0 / (LINK_GBPS * 1e9) * self.slower()
    }

    fn leaves_used(&self) -> usize {
        (0..LEAVES)
            .filter(|&l| self.order.iter().any(|&s| s / SLOTS == l))
            .count()
    }
}

impl Figure for Place {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{} on {}, taper {}:1",
                counted(self.order.len(), "node", "nodes"),
                counted(self.leaves_used(), "leaf", "leaves"),
                UPLINKS[self.taper].0
            ),
        );
        svg.rect((8.0, 26.0, 384.0, 26.0), 4.0, "lf-c3");
        svg.text(
            (200.0, 43.0),
            "lf-mid lf-small",
            "spine layer, non-blocking",
        );
        let cross = self.crossings();
        for (l, &(o, i)) in cross.iter().enumerate() {
            let x0 = 4.0 + 99.0 * l as f64;
            let busy = o.max(i) > self.uplinks();
            svg.line(
                (x0 + 12.0, 52.0),
                (x0 + 12.0, 96.0),
                if busy { "lf-bad-line" } else { "lf-line" },
            );
            svg.text(
                (x0 + 20.0, 69.0),
                if busy { "lf-tiny lf-bad" } else { "lf-tiny" },
                &format!("{} uplinks", self.uplinks()),
            );
            svg.text(
                (x0 + 20.0, 87.0),
                "lf-tiny lf-muted",
                &format!("out {o}, in {i}"),
            );
            svg.rect((x0, 96.0, 93.0, 108.0), 4.0, "lf-c1");
            svg.text((x0 + 46.5, 112.0), "lf-mid lf-small", &format!("leaf {l}"));
            for k in 0..SLOTS {
                let slot = l * SLOTS + k;
                let (x, y) = (
                    x0 + 4.5 + 22.0 * (k % 4) as f64,
                    122.0 + 40.0 * (k / 4) as f64,
                );
                let rank = self.order.iter().position(|&s| s == slot);
                if !Self::free(slot) {
                    svg.rect((x, y, 20.0, 32.0), 3.0, "lf-soft");
                    svg.text((x + 10.0, y + 20.0), "lf-mid lf-tiny lf-muted", "job");
                    continue;
                }
                let label = match rank {
                    Some(r) => format!("Node {slot}, rank {}: press to take it out", r + 1),
                    None => format!("Node {slot}, free: press to add it"),
                };
                svg.hit(&format!("slot:{slot}"), &label, |s| {
                    s.rect(
                        (x, y, 20.0, 32.0),
                        3.0,
                        if rank.is_some() { "lf-on" } else { "lf-bit" },
                    );
                });
                if let Some(r) = rank {
                    svg.text(
                        (x + 10.0, y + 20.0),
                        "lf-mid lf-tiny lf-on-ink",
                        &(r + 1).to_string(),
                    );
                }
            }
        }
        svg.text(
            (8.0, 224.0),
            "lf-tiny lf-muted",
            "numbers: rank order in the ring; job: a node of another job",
        );
        svg.text(
            (8.0, 248.0),
            "lf-small",
            &format!(
                "busiest leaf: {} on {} uplinks",
                counted(
                    cross.iter().map(|&(o, i)| o.max(i)).max().unwrap_or(0),
                    "ring flow",
                    "ring flows"
                ),
                self.uplinks()
            ),
        );
        svg.text(
            (8.0, 268.0),
            if self.slower() > 1.0 + 1e-9 {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            &format!(
                "ring at {} of full rate: {} times slower",
                percent(1.0 / self.slower()),
                tidy(self.slower(), 2)
            ),
        );
        svg.text(
            (8.0, 288.0),
            "lf-small",
            &format!("all-reduce step: {} s", tidy(self.step(), 3)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("pack", "Place by the scheduler", true),
            button("clear", "Clear", !self.order.is_empty()),
            pick("taper", "Taper", &["1:1", "2:1", "4:1"], self.taper),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("pack") => self.pack(),
            Some("clear") => self.order.clear(),
            _ => {}
        }
        if let Some(i) = action.picked("taper") {
            self.taper = i.min(2);
        }
        if let Some(slot) = action
            .hit("slot:")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&s| s < LEAVES * SLOTS && Self::free(s))
        {
            if let Some(at) = self.order.iter().position(|&s| s == slot) {
                self.order.remove(at);
            } else if self.order.len() < JOB {
                self.order.push(slot);
            }
        }
    }

    fn readout(&self) -> String {
        let worst = self
            .crossings()
            .iter()
            .map(|&(o, i)| o.max(i))
            .max()
            .unwrap_or(0);
        format!(
            "{} on {} at a {}:1 taper: the busiest leaf has {} on its {} uplinks, so the ring runs {} times slower than full rate and the all-reduce step takes {} s.",
            counted(self.order.len(), "node", "nodes"),
            counted(self.leaves_used(), "leaf", "leaves"),
            UPLINKS[self.taper].0,
            counted(worst, "ring flow", "ring flows"),
            self.uplinks(),
            tidy(self.slower(), 2),
            tidy(self.step(), 3),
        )
    }

    #[allow(clippy::cast_precision_loss)]
    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "nodes" => is(want, self.order.len() as f64),
            "taper" => is(want, f64::from(UPLINKS[self.taper].0)),
            "slower" => is(want, self.slower()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::Step;

    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert!(near(ring_bytes(16), 4.875e9));
        assert!(near(step_s(), 0.195));
        // Two levels: k²/2 hosts, 3k/2 switches, 3 ports a host.
        let two = Tree::new(64, false, 1);
        assert_eq!((two.hosts(), two.switches()), (2048, 96));
        assert!(near(two.ports_per_host(), 3.0));
        assert_eq!(two.paths(), 32);
        // The paper's fat trees.
        let k4 = Tree::new(4, true, 1);
        assert_eq!((k4.hosts(), k4.switches()), (16, 20));
        let k48 = Tree::new(48, true, 1);
        assert_eq!(k48.hosts(), 27_648);
        assert_eq!(k48.switches(), 2880);
        assert_eq!((k48.leaves(), k48.middle(), k48.top()), (1152, 1152, 576));
        assert_eq!(k48.paths(), 576);
        assert_eq!(k48.leaves(), 1152, "the paper's 1,152 subnets");
        assert!(near(k48.ports_per_host(), 5.0));
        for k in (4..=64).step_by(2) {
            let t = Tree::new(k, true, 1);
            assert_eq!(t.hosts(), u64::from(k).pow(3) / 4);
            assert_eq!(4 * t.switches(), 5 * u64::from(k).pow(2));
            assert!(near(t.ports_per_host(), 5.0));
            assert!(near(t.bisection_tbps(), t.hosts() as f64 / 2.0 * 0.2));
        }
        // 256 endpoints.
        assert_eq!(Tree::new(10, true, 1).hosts(), 250);
        assert_eq!(Tree::new(12, true, 1).hosts(), 432);
        assert_eq!(Tree::new(12, true, 1).switches(), 180);
        assert_eq!(Tree::new(22, false, 1).hosts(), 242);
        assert_eq!(Tree::new(24, false, 1).hosts(), 288);
        assert_eq!(Tree::new(24, false, 1).switches(), 36);
        // Tapering k = 16 at 2:1.
        let full = Tree::new(16, true, 1);
        let half = Tree::new(16, true, 2);
        assert_eq!((full.upper(), half.upper()), (192, 96));
        assert_eq!((full.switches(), half.switches()), (320, 224));
        assert_eq!(half.hosts(), full.hosts());
        assert_eq!(half.hosts(), 1024);
        assert!(near(half.ports_per_host(), 3.5));
        assert!(near(half.bisection_tbps(), 51.2));
        assert!(near(step_s() * half.ratio(), 0.39));
        // k = 18: 9 uplinks, 2:1 gives 5, 1.8:1, not half.
        let k18 = Tree::new(18, true, 2);
        assert_eq!(k18.up(), 5);
        assert!(near(k18.ratio(), 1.8));
        assert!(2 * k18.upper() > k18.full().upper());
        // 4:1 saves three quarters above the edge.
        // 4:1 saves more than half above the edge for every k above 4;
        // at k = 4 it is built as 2:1 and saves exactly half.
        for k in (6..=64).step_by(2) {
            let t = Tree::new(k, true, 4);
            assert!(2 * t.upper() < t.full().upper(), "k = {k}");
        }
        let k4q = Tree::new(4, true, 4);
        assert!(near(k4q.ratio(), 2.0) && 2 * k4q.upper() == k4q.full().upper());
        let quarter = Tree::new(16, true, 4);
        assert_eq!(4 * quarter.upper(), full.upper());
        // ECMP.
        assert_eq!(tidy(idle_paths(8, 8), 2), "2.75");
        assert_eq!(tidy((7.0_f64 / 8.0).powi(8), 4), "0.3436");
        assert_eq!(tidy(no_collision(8, 8) * 100.0, 2), "0.24");
        // The SuperPOD's scalable unit: 256 spine-leaf cables, 8 leaves.
        assert_eq!(256 / 8, 32);
        assert_eq!(31 * 8, 248);
        // The dragonfly.
        let paper = Dragonfly { p: 2, a: 4, h: 2 };
        assert_eq!(
            (paper.radix(), paper.groups(), paper.terminals()),
            (7, 9, 72)
        );
        assert_eq!(paper.cables(), 36);
        let d4 = Dragonfly { p: 4, a: 8, h: 4 };
        assert_eq!((d4.radix(), d4.groups(), d4.terminals()), (15, 33, 1056));
        assert_eq!(d4.a * d4.h, 32);
        assert_eq!(d4.cables(), 528);
        let d64 = Dragonfly {
            p: 16,
            a: 32,
            h: 16,
        };
        assert_eq!(
            (d64.radix(), d64.groups(), d64.terminals()),
            (63, 513, 262_656)
        );
        assert!(d64.terminals() > 256 * 1024, "over 256k");
        assert_eq!(d64.cables(), 131_328);
        assert_eq!(largest(64, true), d64);
        assert_eq!(largest(16, true), d4);
        let any16 = largest(16, false);
        assert_eq!(any16.terminals(), 1332);
        assert_eq!((any16.p, any16.a, any16.h), (4, 9, 4));
        assert_eq!(largest(64, false).terminals(), 279_312);
        assert_eq!(
            largest(64, false),
            Dragonfly {
                p: 16,
                a: 33,
                h: 16
            }
        );
        // Uniform traffic under minimal routing on the paper's example.
        assert!(near(paper.global_load(), 64.0 / 71.0));
        assert!(near(paper.leaving(), 64.0 / 71.0));
        // The unbalanced radix-64 machine under uniform traffic.
        let wide = Dragonfly {
            p: 16,
            a: 33,
            h: 16,
        };
        assert!(near(wide.global_load(), 278_784.0 / 279_311.0));
        assert!(near(wide.local_load(), 270_592.0 / 279_311.0));
        assert_eq!(tidy(wide.global_load(), 3), "0.998");
        assert_eq!(tidy(wide.local_load(), 3), "0.969");
        // LUMI.
        assert_eq!(23 * 124 + 126, 2978);
        assert_eq!(2978 * 4, 11_912);
        assert_eq!((32 * 16, 124 * 4, 126 * 4), (512, 496, 504));
        assert_eq!(32 * 31 / 2, 496);
        assert_eq!(Dragonfly { p: 1, a: 32, h: 1 }.local(), 496);
        assert_eq!((8 * 256, 16 * 16), (2048, 256));
        // JUPITER.
        assert_eq!(5884 * 4, 23_536);
        assert_eq!(tidy(23_536.0 * 200.0 / 1e6, 2), "4.71");
        assert!(near(11_000.0 * 400.0 / 1e6, 4.4));
    }

    #[test]
    fn the_fat_tree_counts_and_its_goals() {
        let mut f = FatTree::new(&fig("topo-fattree"));
        let goal = "ratio=1&fits=1&k=12";
        assert!(!f.reached(goal));
        let draw = f.draw();
        assert!(draw.contains("core") && draw.contains("edge") && draw.contains("pod 3"));
        assert!(f.readout().contains("16 hosts with 20 switches"));
        f.act(&set("k", 10.0));
        assert!(!f.reached("fits=1"), "250 hosts are six short");
        f.act(&set("k", 12.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("they fit"));
        // Two levels need k = 24.
        f.act(&choose("levels", 0));
        assert!(!f.reached(goal));
        f.act(&set("k", 22.0));
        assert!(!f.reached("fits=1"));
        f.act(&set("k", 24.0));
        assert!(f.reached("fits=1&levels=2&k=24"));
        assert!(f.draw().contains("spine: 12 switches"));
        // An odd value snaps to an even radix.
        f.act(&set("k", 23.0));
        assert_eq!(f.tree.k, 24);
        // The taper goal.
        let mut f = FatTree::new(&fig("topo-fattree").set("k", 16));
        let goal = "levels=3&upper_half=1";
        assert!(!f.reached(goal));
        f.act(&choose("taper", 1));
        assert!(f.reached(goal));
        assert!(f.readout().contains("tapered 2:1"));
        assert!(f.readout().contains("0.39 s"));
        f.act(&choose("taper", 2));
        assert!(!f.reached(goal), "4:1 saves more than half");
        f.act(&choose("taper", 1));
        f.act(&set("k", 18.0));
        assert!(!f.reached(goal), "1.8:1 saves less");
        assert!(f.draw().contains("1.8:1"));
        f.act(&set("k", 4.0));
        assert!(f.reached(goal));
        let small = f.draw();
        assert!(small.contains("agg") && small.contains("core"));
        assert!(!f.readout().contains("asked"));
        f.act(&choose("taper", 2));
        assert!(f.readout().contains("tapered 2:1 (4:1 asked)"));
        assert!(f.draw().contains("taper 2:1"));
        f.act(&choose("taper", 1));
        f.act(&choose("levels", 0));
        assert!(f.draw().contains("spine") && f.draw().contains("leaf"));
        f.act(&set("k", 64.0));
        assert!(f.draw().contains("cables"));
    }

    #[test]
    fn the_dragonfly_counts_and_its_goal() {
        let mut f = Fly::new(&fig("topo-dragonfly"));
        let goal = "balanced=1&radix_at_most=64&terminals=262656";
        assert!(!f.reached(goal));
        assert!(f.reached("balanced=1&terminals=72&radix_at_most=7"));
        let draw = f.draw();
        assert!(draw.contains("R3") && draw.contains("9 groups"));
        assert!(draw.contains("36 global cables"));
        f.act(&set("p", 16.0));
        f.act(&set("h", 16.0));
        f.act(&set("a", 33.0));
        assert!(!f.reached(goal), "not balanced");
        assert!(f.reached("radix_at_most=64&terminals=279312"));
        f.act(&set("a", 32.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("every pair joined"));
        assert!(f.draw().contains("32 routers"));
        assert!(f.readout().contains("262\u{202f}656 terminals"));
        // p = 17 needs a radix of 67.
        f.act(&set("p", 17.0));
        f.act(&set("h", 17.0));
        f.act(&set("a", 34.0));
        assert!(!f.reached(goal));
        assert_eq!(f.fly.radix(), 67);
        // A dragonfly with more terminals than global links overloads them.
        f.act(&set("p", 8.0));
        f.act(&set("a", 16.0));
        f.act(&set("h", 2.0));
        assert!(f.fly.global_load() > 1.0);
        assert!(f.draw().contains("not balanced"));
        f.act(&set("a", 1.0));
        f.act(&set("h", 1.0));
        f.act(&set("p", 1.0));
        assert_eq!(f.fly.terminals(), 2);
        assert!(!f.draw().is_empty());
    }

    #[test]
    fn the_global_links_pair_up() {
        for g in 0..RG {
            for j in 0..RA * RH {
                let (to, router) = landing(g, j);
                assert_ne!(to, g);
                let back = port_to(to, g);
                assert_eq!(landing(to, back).0, g);
                assert_eq!(
                    back / RH,
                    router,
                    "the link lands on the router holding its port"
                );
            }
            // One link to every other group.
            let mut seen: Vec<usize> = (0..RA * RH).map(|j| landing(g, j).0).collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), RG - 1);
        }
    }

    #[test]
    fn routing_loads_match_the_paper() {
        let shift = Loads::of(Pattern::Shift);
        // Minimal: a group's 8 nodes on one global link.
        assert!(near(shift.time_ms(Routing::Minimal), 320.0));
        assert!(near(shift.time_ms(Routing::Valiant), 40.0 * 16.0 / 7.0));
        let (load, f) = shift.adaptive();
        assert!(near(load, 16.0 / 9.0) && near(f, 7.0 / 9.0), "{load} {f}");
        assert_eq!(tidy(shift.time_ms(Routing::Valiant), 1), "91.4");
        assert_eq!(tidy(shift.time_ms(Routing::Adaptive), 1), "71.1");
        assert_eq!(percent(f), "77.8%");
        // No share does better: a fine search agrees with the exact one.
        for step in 0..=1000 {
            let g = f64::from(step) / 1000.0;
            assert!(Loads::busiest(&shift.mixed(g)).1 >= load - 1e-9);
        }
        let one = Loads::of(Pattern::One);
        assert!(near(one.time_ms(Routing::Minimal), 320.0));
        assert!(near(one.time_ms(Routing::Valiant), 40.0 * 8.0 / 7.0));
        let (load, f) = one.adaptive();
        assert!(near(load, 1.0) && near(f, 7.0 / 8.0), "{load} {f}");
        assert_eq!(tidy(one.time_ms(Routing::Valiant), 1), "45.7");
        assert_eq!(tidy(one.time_ms(Routing::Adaptive), 1), "40");
        assert_eq!(percent(f), "87.5%");
        // Any smaller share leaves a link over its rate.
        assert!(Loads::busiest(&one.mixed(0.87)).1 > 1.0 + 1e-9);
        let uniform = Loads::of(Pattern::Uniform);
        assert!(near(uniform.time_ms(Routing::Minimal), 40.0));
        assert!(near(uniform.time_ms(Routing::Valiant), 40.0 * 128.0 / 71.0));
        assert_eq!(tidy(uniform.time_ms(Routing::Valiant), 1), "72.1");
        assert!(near(uniform.adaptive().1, 0.0));
        // Uniform minimal: each global link carries 64/71 of its rate.
        let loads = uniform.loads(Routing::Minimal);
        for g in 0..RG {
            for j in 0..RA * RH {
                assert!(near(loads[global(g, j)], 64.0 / 71.0));
            }
        }
        // Every sender's own link carries exactly its traffic.
        assert!(near(loads[inject(5)], 1.0));
        // Each local link carries 68/71, as the dragonfly figure's formula says.
        let paper = Dragonfly { p: 2, a: 4, h: 2 };
        assert!(near(paper.local_load(), 68.0 / 71.0));
        for g in 0..RG {
            for r in 0..RA {
                for s in (0..RA).filter(|&s| s != r) {
                    assert!(near(loads[local(g, r, s)], paper.local_load()));
                }
            }
        }
    }

    #[test]
    fn valiant_halves_the_adversarial_job() {
        let mut f = Route::new(&fig("topo-route"));
        let goal = "routing=valiant&halves=1";
        assert!(!f.reached(goal));
        assert!(f.readout().contains("40 ms"));
        f.act(&choose("routing", 1));
        assert!(!f.reached(goal), "uniform traffic: Valiant is slower");
        assert!(f.readout().contains("72.1 ms"));
        f.act(&choose("pattern", 1));
        assert!(f.reached(goal));
        assert!(f.readout().contains("91.4 ms against 320 ms"));
        f.act(&choose("pattern", 2));
        assert!(f.reached(goal));
        let draw = f.draw();
        assert!(draw.contains("G8") && draw.contains("lf-rule lf-dash"));
        f.act(&choose("routing", 0));
        assert!(f.draw().contains("the global link G0 to G1"));
        assert!(f.draw().contains("lf-bad-line"));
        f.act(&choose("routing", 2));
        assert!(f.draw().contains("87.5% of it by Valiant"));
        assert!(f.readout().contains("40 ms against 320 ms"));
        assert!(!f.reached(goal), "adaptive is not Valiant");
        let started = Route::new(&fig("topo-route").set("routing", "valiant"));
        assert!(started.reached("routing=valiant&pattern=uniform"));
    }

    #[test]
    fn placement_slows_the_ring() {
        let mut f = Place::new(&fig("topo-place"));
        let goal = "nodes=16&taper=4&slower=2";
        assert!(!f.reached(goal));
        // The scheduler: 2 on leaf 0, 8 on leaf 1, 6 on leaf 3.
        assert_eq!(f.order.len(), 16);
        assert_eq!(f.leaves_used(), 3);
        assert_eq!(f.crossings(), vec![(1, 1), (1, 1), (0, 0), (1, 1)]);
        assert!(near(f.step(), 0.195));
        assert!(f.readout().contains("0.195 s"));
        // By hand: alternate leaves 0 and 1, then the rest of leaf 1,
        // then four on leaf 3.
        f.act(&press("clear"));
        let leaf0 = [0, 2, 3, 5];
        let leaf1 = [8, 9, 10, 11, 12, 13, 14, 15];
        for (a, b) in leaf0.iter().zip(&leaf1) {
            f.act(&Action::Hit(format!("slot:{a}")));
            f.act(&Action::Hit(format!("slot:{b}")));
        }
        for s in &leaf1[4..] {
            f.act(&Action::Hit(format!("slot:{s}")));
        }
        for s in [24, 25, 27, 28] {
            f.act(&Action::Hit(format!("slot:{s}")));
        }
        assert_eq!(f.order.len(), 16);
        assert_eq!(f.crossings()[0], (4, 4));
        assert!(f.reached(goal));
        assert!(near(f.step(), 0.39));
        // With 1:1 the same placement runs at full rate.
        f.act(&choose("taper", 0));
        assert!(near(f.slower(), 1.0));
        f.act(&choose("taper", 2));
        // A busy node cannot be taken; a 17th node is refused.
        f.act(&Action::Hit("slot:1".into()));
        f.act(&Action::Hit("slot:29".into()));
        assert_eq!(f.order.len(), 16);
        // Taking a node out.
        f.act(&Action::Hit("slot:0".into()));
        assert_eq!(f.order.len(), 15);
        assert!(!f.reached(goal));
        // Each of leaf 1's eight nodes between two nodes of other leaves
        // (leaf 3's six free nodes and two of leaf 0): four times as slow.
        // No two leaves have 8 free nodes each to alternate fully.
        assert_eq!(
            (0..LEAVES)
                .map(|l| (l * SLOTS..(l + 1) * SLOTS)
                    .filter(|&s| Place::free(s))
                    .count())
                .collect::<Vec<_>>(),
            vec![5, 8, 3, 6]
        );
        f.act(&press("clear"));
        for (i, other) in [24, 25, 27, 28, 29, 31, 0, 2].into_iter().enumerate() {
            f.act(&Action::Hit(format!("slot:{}", 8 + i)));
            f.act(&Action::Hit(format!("slot:{other}")));
        }
        assert!(near(f.slower(), 4.0));
        assert_eq!(f.crossings()[1], (8, 8));
        assert!(f.reached("nodes=16&taper=4&slower=4"));
        assert!(f.draw().contains("4 times slower"));
        f.act(&press("pack"));
        assert!(near(f.slower(), 1.0));
        assert!(f.draw().contains("job") && f.draw().contains("leaf 3"));
        f.act(&press("clear"));
        assert!(f.draw().contains("0 nodes"));
        assert!(f.controls().iter().any(|c| matches!(
            c,
            Control::Button {
                id: "clear",
                enabled: false,
                ..
            }
        )));
    }

    #[test]
    fn the_lesson_holds_together() {
        let lesson = topologies();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let mut texts = 0;
        let mut after_figure = false;
        for step in &lesson.steps {
            if after_figure {
                assert!(
                    matches!(step, Step::Question(_)),
                    "a figure not followed by a question"
                );
            }
            after_figure = matches!(step, Step::Figure { .. });
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three text steps in a row");
            } else {
                texts = 0;
            }
            let text = match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            };
            assert!(!text.contains('\u{2014}'), "an em dash: {text}");
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: measuring what a network does."));
        assert!(
            lesson
                .steps
                .iter()
                .filter(|s| matches!(s, Step::Figure { .. }))
                .count()
                == 4
        );
    }
}
