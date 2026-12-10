//! Lesson 4: all-reduce and the network under it.
//!
//! Its figures: P ranks in a ring, each with its vector cut in P chunks,
//! stepped through scatter-reduce and all-gather with every chunk's partial
//! sum shown; the same all-reduce by a binomial tree and through one rank,
//! round by round, with what the busiest rank sends; the three algorithms'
//! times under the cost model t = α + β·n, against P, as a model; and the
//! help desk's step with its all-reduce on links of several kinds, as a
//! model, with the share of the step the all-reduce takes.
//!
//! Sources, all read on 10 December 2026: Patarasuk and Yuan, "Bandwidth
//! optimal all-reduce algorithms for clusters of workstations" (J. Parallel
//! Distrib. Comput. 69, 2009; the authors' copy on cs.fsu.edu); Sergeev and
//! Del Balso, "Horovod: fast and easy distributed deep learning in
//! TensorFlow" (arXiv 1802.05799 v3, its abstract); NCCL 2.32.3's
//! documentation ("Overview of NCCL" and "Environment Variables"); Sylvain
//! Jeaugey, "Massively Scale Your Deep Learning Training with NCCL 2.4"
//! (NVIDIA's developer blog, 4 February 2019); RCCL 2.32.3's page of
//! environment variables; PyTorch 2.15.0: `torch.distributed`, "DDP
//! Communication Hooks" and `torchrun`; the LUMI documentation's pages
//! "GPU nodes - LUMI-G" and "Network"; the abstracts of Lin and others,
//! "Deep Gradient Compression" (ICLR 2018, arXiv 1712.01887), Alistarh and
//! others, "QSGD" (arXiv 1610.02132 v4), and Vogels, Karimireddy and Jaggi,
//! "PowerSGD" (NeurIPS 2019, arXiv 1905.13727). The cable's latency is the
//! one the course's lab "Race, steal, exchange, measure" measured between
//! laptopone and laptoptwo (`parallel/lab.rs`).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![allreduce()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ring-steps" => Box::new(RingSteps::new(spec)),
        "ring-tree" => Box::new(Shapes::new(spec)),
        "ring-cost" => Box::new(Cost::new(spec)),
        "ring-link" => Box::new(Link::new(spec)),
        _ => return None,
    })
}

/// The heart of `allreduce.rs`, built with rustc 1.99.1 `-O` and run on the
/// server.
const RING_CODE: &str = r#"/// Ring: P - 1 steps of reduce-scatter, P - 1 of all-gather, a chunk each.
fn ring(e: &mut Ends, v: &mut [f32]) {
    let (r, p) = (e.rank, e.p);
    let (next, prev) = ((r + 1) % p, (r + p - 1) % p);
    for s in 0..p - 1 {
        let c = (r + p - s) % p; // the chunk this rank sends
        e.send(next, v[lo(c, p)..lo(c + 1, p)].to_vec());
        let got = (prev + p - s) % p; // the chunk its left neighbour sent
        let m = e.recv(prev);
        for (x, y) in v[lo(got, p)..lo(got + 1, p)].iter_mut().zip(m) {
            *x = y + *x; // the partial that came, then this rank's own
        }
    }
    for s in 0..p - 1 {
        let c = (r + 1 + p - s) % p;
        e.send(next, v[lo(c, p)..lo(c + 1, p)].to_vec());
        let got = (prev + 1 + p - s) % p;
        let m = e.recv(prev);
        v[lo(got, p)..lo(got + 1, p)].copy_from_slice(&m);
    }
}"#;

/// What `./allreduce 7` printed.
const RUN: &str = "262144 f32 a rank (1048576 bytes)
seed 7
P=4 ring    :  6 rounds; messages a rank 6 6 6 6; busiest sent 1572864 B (formula 1572864); all sent 6291456 B; same bits everywhere: true
P=4 tree    :  4 rounds; messages a rank 2 2 1 1; busiest sent 2097152 B (formula 2097152); all sent 6291456 B; same bits everywhere: true
P=4 one rank:  6 rounds; messages a rank 3 1 1 1; busiest sent 3145728 B (formula 3145728); all sent 6291456 B; same bits everywhere: true
P=4 sums whose bits differ, of 262144: ring/one 71249, tree/one 70967, ring/tree 82450
P=8 ring    : 14 rounds; messages a rank 14 14 14 14 14 14 14 14; busiest sent 1835008 B (formula 1835008); all sent 14680064 B; same bits everywhere: true
P=8 tree    :  6 rounds; messages a rank 3 3 2 2 1 1 1 1; busiest sent 3145728 B (formula 3145728); all sent 14680064 B; same bits everywhere: true
P=8 one rank: 14 rounds; messages a rank 7 1 1 1 1 1 1 1; busiest sent 7340032 B (formula 7340032); all sent 14680064 B; same bits everywhere: true
P=8 sums whose bits differ, of 262144: ring/one 122881, tree/one 131762, ring/tree 138524";

/// The script for the laptops: PyTorch 2.15.0, NOT RUN.
const SCRIPT: &str = r#"import time
import torch
import torch.distributed as dist

dist.init_process_group("gloo")
rank, world = dist.get_rank(), dist.get_world_size()
n = 124_518_400  # the help desk's gradients: 475 MiB of float32
t = torch.ones(n, dtype=torch.float32)
for i in range(3):
    dist.barrier()
    start = time.perf_counter()
    dist.all_reduce(t)  # a sum, in place, on every rank
    took = time.perf_counter() - start
    if rank == 0:
        print(f"all_reduce of {n * 4 / 2**20:.0f} MiB on {world} ranks: {took:.2f} s")
dist.destroy_process_group()"#;

// The running example, from the last lesson.

const MIB: f64 = 1024.0 * 1024.0;
/// The help desk's gradients: 475 MiB of f32, 124 518 400 parameters.
const GRAD_MIB: f64 = 475.0;
/// Its step on one GPU, the last lesson's model: forward, backward,
/// optimiser, in ms.
const FORWARD_MS: f64 = 40.0;
const BACKWARD_MS: f64 = 87.0;
const OPTIMISER_MS: f64 = 5.0;
/// The cable between laptopone and laptoptwo: the lab measured a crossing
/// of about 50 to 90 µs; the middle, in µs.
const CABLE_ALPHA: f64 = 70.0;
/// The cable's line rate, gigabit Ethernet, in bytes a second (the port's
/// negotiated speed was read on laptopone; iperf3 received 941 Mbit/s).
const GIGABIT: f64 = 125e6;

fn compute_ms() -> f64 {
    FORWARD_MS + BACKWARD_MS + OPTIMISER_MS
}

#[allow(clippy::too_many_lines)]
fn allreduce() -> Lesson {
    let n = GRAD_MIB * MIB;
    let ring8 = Alg::Ring.busiest(8) * GRAD_MIB;
    let cross = Cost::first_tree(65_536.0, 5.0, 0.1);
    let at =
        |p: u32, size: f64| [Alg::Ring, Alg::Tree, Alg::One].map(|a| a.time(p, size, 5.0, 0.1));
    let at4 = at(4, 65_536.0);
    let at8 = at(8, 65_536.0);
    let wins = Cost::ring_wins_from(64, 5.0, 0.1);
    let star = 57.0 / (6.0 - 63.0 / 64.0);
    let cable = Link::at(0, false, 2, false);
    let cable_s = cable.allreduce / 1000.0;
    let two = Link::at(0, false, 2, true);
    let lumi8 = Link::at(2, false, 8, false);
    let lumi8o = Link::at(2, false, 8, true);
    let goal_link = Link::first_under(true, 8, false);
    let bf_slow = Link::at(goal_link - 1, true, 8, false);
    let bf_goal = Link::at(goal_link, true, 8, false);
    let fp_goal = Link::first_under(false, 8, false);
    Lesson::new("training", "allreduce", "All-reduce and the network under it", 25)
    .summary("Derive the time of an all-reduce through one rank, down a binomial tree and round a ring under the cost model α + β·n, find where the ring and the tree cross, say what NCCL and MPI choose and what the links of a real GPU machine carry, and compute what an all-reduce of a model's gradients costs a step on a given network.")
    .text(&format!(
        r#"
*Data parallelism: averaging gradients* ended with DDP calling an all-reduce on each bucket of gradients as the backward pass produces it, and priced that all-reduce with a model's choice, 10 MiB a ms. This lesson replaces the choice with a derivation.

The operation is `MPI_Allreduce` of *Collectives: broadcast, reduce, scatter, gather*: P ranks each hold a vector of n bytes, and every rank must end with the element-by-element sum (divide by P and it is the mean DDP wants). What has changed since that lesson is n. There it was a few doubles; here it is the help desk's gradient, {} of 32-bit floats every step, and later models of billions of parameters with gradients of gigabytes. P is the number of ranks, the R replicas of the last lesson.

The price of one message is *Message passing: ranks, sends, receives*'s

t = α + β·n

a latency α that every message pays, and β, the time a byte, the inverse of the bandwidth. Every algorithm below is priced by counting its rounds (each costs at least α) and the bytes the busiest rank must push through its own link (each costs β). Two assumptions, the usual ones: a rank can send one message and receive one at the same time, and the time of the additions is left out.
"#,
        bytes(n),
    ))
    .text(
        r#"
**Three ways to all-reduce.**

**(a) Through one rank** (a parameter server, or a reduce followed by a broadcast, both linear): every other rank sends its whole vector to rank 0, which adds them, then rank 0 sends the sum back to each. 2(P − 1) messages of n bytes, all through rank 0's link, one after another:

t_one = 2(P − 1)·(α + β·n)

**(b) A binomial tree**: reduce up the tree of *Collectives* in ⌈log₂ P⌉ rounds, then broadcast down it in ⌈log₂ P⌉ more. Each round moves whole vectors of n bytes:

t_tree = 2⌈log₂ P⌉·(α + β·n)

**(c) The ring.** Cut every vector into P chunks of n/P. Rank r sends only to rank r + 1 and receives only from rank r − 1. In the first phase, the **scatter-reduce** (also called reduce-scatter), each rank sends one chunk a step, and the rank that receives it adds its own copy of that chunk and passes the partial sum on in the next step. After P − 1 steps each chunk has visited every rank, and each rank holds one chunk's complete sum. In the second phase, the **all-gather**, the complete chunks go round the ring P − 1 more steps, copied, not added, until every rank has all of them. 2(P − 1) steps, each of n/P bytes, every rank sending in every step:

t_ring = 2(P − 1)·(α + β·n/P)

So each rank sends 2(P − 1)·n/P bytes in all. Before you step through it: as P grows, what does that approach?
"#,
    )
    .figure(
        fig("ring-steps"),
        "P ranks in a ring, each holding its own vector of P chunks; a cell is one chunk, with its value (small whole numbers, the figure's choice, so that the sums can be checked by eye) and how many ranks' values are in it so far. Press Next step: in a scatter-reduce step every rank r sends one chunk to rank r + 1, which adds it to its own; in an all-gather step the complete chunks are copied on. The outlined cells are the ones that just arrived. Set P from 2 to 8.",
    )
    .goal(
        "allfour",
        "With 4 ranks, run the all-reduce to the end, so that every rank holds every chunk's complete sum.",
        fig("ring-steps").set("p", 4),
        "p=4&done=1",
        "6 steps: 3 of scatter-reduce, after which each rank holds one complete chunk (rank r has chunk r + 1), and 3 of all-gather. In every step every rank sends one chunk and receives one, so all four links of the ring are busy all the time, which is the whole trick: no rank is a bottleneck and no link idles.\n\nEach rank sent 6 chunks of n/4, so 1.5·n. Watch the counts in the cells during the first phase: a chunk's count grows by one a step, and the complete chunk (4/4) appears only on the last step of the phase, at a different rank for each chunk. The order in which each chunk's four values were added is different for every chunk, which matters for the bits, as the run below shows.",
    )
    .hint("Set P to 4 and press Next step until the readout says every rank holds the whole sum.")
    .about(
        "ringbytes",
        "Eight ranks all-reduce the help desk's 475 MiB of gradients with a ring. How many MiB does each rank send?",
        ring8,
        0.5,
        "MiB",
        &format!(
            "2(P − 1)·n/P = 2 × 7 × 475 ÷ 8 = {} MiB, and each rank receives as much.\n\nThe tempting answers: 475 MiB (only the scatter-reduce, or a rank sending its vector once) and 2 × 475 × 7 = 6 650 MiB (each step moving the whole vector, as in the tree). As P grows, 2(P − 1)/P goes to 2: at P = 2 a rank sends n, at P = 8 it sends 1.75·n, at P = 1 024 almost 2·n. The bytes a rank sends **barely depend on how many ranks there are**, which is why the ring is the shape for large gradients.",
            tidy(ring8, 2),
        ),
    )
    .with(fig("ring-steps").set("p", 8))
    .hint("Each of the 2(P − 1) steps sends one chunk of n/P.")
    .text(&format!(
        r#"
**Run here.** The three algorithms in plain Rust, with P threads standing in for P ranks and a `std::sync::mpsc` channel for every ordered pair of ranks, so that a rank receives from a named source as `MPI_Recv` does. Each rank holds 262 144 seeded `f32` values (1 MiB) of mixed sizes, as gradients have; every message is counted with its bytes. The ring:

```rust
{RING_CODE}
```

The tree is *Collectives*' binomial reduction and broadcast with vectors in place of numbers, and the one-rank version is a loop on rank 0 that adds the others' vectors in rank order. The whole program is 213 lines. Built with `rustc -O --edition 2024` (1.99.1) and run on the server:

```
{RUN}
```

Every count is the formula's: the ring's busiest rank sent 1.5 MiB at P = 4 and 1.75 MiB at P = 8; the tree's root sent ⌈log₂ P⌉ whole vectors, 2 and 3 MiB; the one-rank root sent P − 1 vectors, 3 and 7 MiB. And all three sent exactly the same bytes in all, 2(P − 1) × 1 MiB: no algorithm moves less, they differ in **how the bytes are spread over the links**. The rounds are the algorithms' logical rounds, not times: two shared cores say nothing about a network, and no time is printed.

The last lines are the bits. Each algorithm leaves the same bits on every rank, as MPI requires of an all-reduce (*Collectives* quoted 7.9.6). But across algorithms, 27% to 31% of the 262 144 sums differ in their last bits at P = 4, and about half at P = 8: each algorithm adds the same values in another order, and float addition is not associative (*Floating-point error and when it grows*). Seeds 11 and 2024 gave the same counts of messages and bytes, and differing sums within 1% of these.
"#
    ))
    .text(
        r#"
**The ring is the best there is, for bandwidth.** Patarasuk and Yuan, "Bandwidth optimal all-reduce algorithms for clusters of workstations" (Journal of Parallel and Distributed Computing, 2009), prove a lower bound. Their Lemma 4: assuming "(1) data are not compressed during the all-reduce operation; and (2) initial items are independent of one another", for X items of itsize bytes on N processes "there exists at least one process that must communicate a total of at least ⌈2 × (N−1)/N × X⌉ × itsize bytes". That is 2(P − 1)·n/P, the ring's figure exactly (when the X items divide evenly among the N processes). In their words, "the best of any all-reduce algorithm can do is to achieve roughly 2 times the time to send the msize-byte data", and since the ring reaches it, "no algorithms can have a better theoretical performance on any topology, assuming that each node has one network port".

They also say what it costs. "One limitation of the proposed algorithm is that it is only optimal in the bandwidth term, but not the latency term: the number of communication rounds is proportional to the number of processes." And of the bits: "the reduction results are computed with different "bracketing", which may cause problems in the presence of rounding errors", the run above. Sergeev and Del Balso's Horovod (2018), which brought the ring to TensorFlow, describes itself in its abstract as employing "efficient inter-GPU communication via ring reduction".

Note what the bound assumes: no compression. Halving the bytes of each value, or sending fewer values, is the way under it, and comes at the end of this lesson.
"#,
    )
    .multi(
        "bits",
        "Which of these did the run above show? Choose all that hold.",
        &[
            "Within each algorithm, every rank ended with the same bits.",
            "The ring, the tree and the one-rank sum gave the same bits as each other.",
            "The ring's busiest rank sent less than the tree's busiest rank.",
            "The ring sent fewer bytes in all than the tree.",
            "Going from 4 to 8 ranks doubled what each rank of the ring sent.",
        ],
        &[0, 2],
        "Every rank of one algorithm ends with the same bits: the tree and the one-rank version broadcast one rank's result, and the ring's all-gather copies each complete chunk from the one rank that summed it. And the ring's busiest rank sent 1.5 MiB against the tree's 2 at P = 4, 1.75 against 3 at P = 8.\n\nThe bits across algorithms differ in a quarter to a half of the sums: the same values, added in other orders. The totals are equal, 2(P − 1) × 1 MiB for all three: a rank that does not send a byte leaves it for another to send. And the ring's bytes a rank went from 1.5 to 1.75 MiB, not double: 2(P − 1)/P, which tends to 2.",
    )
    .hint("Compare the \"busiest sent\" and \"all sent\" columns, and read the last line of each P.")
    .figure(
        fig("ring-tree"),
        "The same all-reduce of a vector of n bytes by three algorithms, round by round. Ranks sit on a circle; the arrows are the messages of the current round, and each says how much it carries. Beside it, what each rank has sent so far, in units of n. A round of the tree or the one-rank version moves whole vectors; a ring step moves n/P from every rank at once. Choose P and the algorithm, then press Next round.",
    )
    .goal(
        "lightest",
        "Find the algorithm that puts the least load on the busiest link, at any of the three P, and run it to the end.",
        fig("ring-tree"),
        "lightest=1&done=1",
        "The ring: every rank sends 2(P − 1)/P·n, 1.5·n at P = 4, 1.75·n at 8, 1.875·n at 16. The tree's root sends ⌈log₂ P⌉·n (2, 3, 4) and the one-rank root (P − 1)·n (3, 7, 15).\n\nNotice the shapes of the load, too. The one-rank version leaves P − 1 links almost idle while rank 0's carries everything; the tree halves the busy ranks each round going up and doubles them coming down; the ring keeps every link busy every step. That is the bandwidth argument in a picture. The tree pays fewer rounds, 2⌈log₂ P⌉ against 2(P − 1): 8 against 30 at P = 16, which is what the next figure prices.",
    )
    .hint("Run each algorithm to its end and compare the busiest rank's total.")
    .text(&format!(
        r#"
**Where the tree beats the ring.** Put the two times side by side:

t_tree = 2⌈log₂ P⌉·α + 2⌈log₂ P⌉·β·n
t_ring = 2(P − 1)·α + 2(P − 1)/P·β·n

The ring's latency term grows with P, the tree's only with log₂ P; the ring's bandwidth term stays under 2·β·n, the tree's grows with log₂ P. So the ring wins for **large vectors and few ranks**, the tree for **small vectors or many ranks**. Setting them equal and solving for n gives the crossover size at a given P: the ring wins when

n > α/β × (P − 1 − ⌈log₂ P⌉) ÷ (⌈log₂ P⌉ − (P − 1)/P)

At P = 64 that is n > α/β × 57 ÷ 5.016 ≈ {} × α/β. For a vector of 64 KiB, α = 5 µs and β = 0.1 ns a byte (10 GB/s): at P = 4 the ring takes {} and the tree {}; at P = 8 the ring {} and the tree {}. The help desk's 475 MiB is far on the ring's side at any P you will meet; the tree's place is the small all-reduces (a loss, a count, a flag) and very large P.
"#,
        tidy(star, 2),
        dur(at4[0]),
        dur(at4[1]),
        dur(at8[0]),
        dur(at8[1]),
    ))
    .figure(
        fig("ring-cost"),
        "A model, not a measurement: the time of an all-reduce of n bytes against P (both on logarithmic scales, P in powers of two) through one rank, down a binomial tree and round a ring, by the formulas above, for the α and β you choose. α of 70 µs is about the cable between your laptops (the lab measured 50 to 90 µs); β of 8 ns a byte is 1 Gbit/s. The vertical line is the P of the slider; the readout gives the three times there.",
    )
    .about(
        "crossover",
        "A vector of 64 KiB (65 536 bytes), α = 5 µs and β = 0.1 ns a byte. P runs through powers of two. At which P does the binomial tree first take less time than the ring?",
        f64::from(cross),
        0.0,
        "ranks",
        &format!(
            "P = {cross}. β·n = 65 536 × 0.1 ns ≈ 6.55 µs. At P = 4: ring 2 × 3 × (5 + 6.55 ÷ 4) = {}, tree 2 × 2 × (5 + 6.55) = {}: the ring still wins. At P = 8: ring 2 × 7 × (5 + 6.55 ÷ 8) = {}, tree 2 × 3 × (5 + 6.55) = {}: the tree.\n\nFrom there the gap only grows, because the ring pays 2(P − 1)·α and the tree 2⌈log₂ P⌉·α. Move n up in the figure and the crossover moves to larger P; at 475 MiB it is beyond 1 024.",
            dur(at4[0]),
            dur(at4[1]),
            dur(at8[0]),
            dur(at8[1]),
        ),
    )
    .with(fig("ring-cost").set("n", 16))
    .hint("Price both at P = 4 and at P = 8: rounds × (α + bytes a round × β).")
    .goal(
        "ringwins",
        "At P = 64, α = 5 µs and β = 0.1 ns a byte, find the smallest vector size (a power of two) at which the ring is faster than the tree.",
        fig("ring-cost"),
        "p=64&alpha=5&beta=0.1&smallest=1",
        &format!(
            "{}. The ring wins when n > α/β × 57 ÷ 5.016 = 50 000 × 11.36 ≈ 568 000 bytes, and the first power of two above that is 2²⁰. At 512 KiB the tree is still faster by a little.\n\nAt α = 70 µs, the cable's, the crossover is fourteen times larger, 8 MiB at the same β: the slower the latency, the larger a vector must be before the ring's many steps pay. Keep α at 5 µs and make β 8 ns a byte (1 Gbit/s) and it falls, to 8 KiB, because then the bytes dominate sooner; with the cable's α and β together, 70 µs and 8 ns, it is 128 KiB. Every such number is the model's; real libraries measure.",
            bytes(wins),
        ),
    )
    .hint("Set P to 64, then move n up one power of two at a time and watch which line is lower.")
    .text(
        r#"
**What the libraries do.** NCCL, NVIDIA's library of collectives for its GPUs and the backend PyTorch uses on them, documents at release 2.32.3 that it implements AllReduce, Broadcast, Reduce, AllGather, ReduceScatter, AlltoAll, Gather and Scatter, and that "It supports a variety of interconnect technologies including PCIe, NVLINK, InfiniBand Verbs, and IP sockets". Its variable `NCCL_ALGO` "defines which algorithms NCCL will use": Ring and Tree (since 2.5), CollnetDirect and CollnetChain (2.14), NVLS and NVLSTree (2.17 and 2.18: "NVLS and NVLSTree enable NVLink SHARP offload"), and PAT (2.23). "The default is unset", and NCCL chooses. Since 2.24 you can name one per collective, as in its own example `NCCL_ALGO=allreduce:^tree` (every algorithm but the tree for all-reduce), and Ring is no longer a fallback: if it "is not specified as a valid algorithm then it will not implicitly fall back to `ring`". The documentation names no size threshold, and neither does this lesson.

NCCL's tree is not the binomial tree above. Sylvain Jeaugey's post on NCCL 2.4 (2019): rings have the downside that "latency scales linearly with the number of GPUs, preventing scaling above hundreds of GPUs"; 2.4 "adds double binary trees, which offer full bandwidth and a logarithmic latency". The idea: "half or less ranks in a binary tree are nodes and half (or more) ranks are leaves", so "we can build a second tree using leaves as nodes and vice-versa", and each tree carries half the data, so no rank's link idles. And "NCCL automatically switches back to rings when that pattern results in greater bandwidth".

MPI libraries choose too: *Collectives* showed Open MPI 5.0.10's `coll/tuned` picking a broadcast's algorithm by size from a fixed decision tree, and named the all-reduce's choices (recursive doubling, the ring, Rabenseifner's). PyTorch 2.15.0's `torch.distributed` "supports four built-in backends": "Use the NCCL backend for distributed training with CUDA GPU", "Use the Gloo backend for distributed training with CPU"; in its table `all_reduce` runs on CPU and GPU with Gloo and only on GPU with NCCL, and MPI "can only be included if you build PyTorch from source".

**Topology.** A ring is logical; the wires are what they are. Patarasuk and Yuan's ring is built so that it is "contention-free" on a tree of switches, and they describe the interconnect of a large cluster as "a fat-tree", a tree of switches. Number the ranks so that neighbours on the ring sit in the same node or under the same switch, and each link of the tree carries the ring at most once each way; number them at random and two ring steps can share one cable and halve each other. NCCL's other two-level shape, the 2D ring, is a ring inside each node and one between nodes. Inside a node NCCL moves data by its **P2P** transport (directly between GPUs, over NVLink or PCIe) or through shared memory (**SHM**); between nodes by its **IB** network (InfiniBand verbs, also RoCE, Ethernet with RDMA) or **Socket** (TCP), and `NCCL_NET_GDR_LEVEL` controls "when to use GPU Direct RDMA between a NIC and a GPU", the network card reading GPU memory without the CPU. A **GPU-aware MPI** is the MPI counterpart: an MPI library that takes GPU memory in `MPI_Allreduce` itself.
"#,
    )
    .text(&format!(
        r#"
**The network under it.** One European machine, LUMI, from its own pages read on 10 December 2026. LUMI-G "consists of 2978 nodes with 4 AMD MI250x GPUs"; each MI250x is two dies that Slurm counts as GPUs, so "the LUMI-G nodes can be considered as 8-GPU nodes". Inside a node, the two dies of one MI250x are joined by a link with "a theoretical peak bidirectional bandwidth of up to 400 GB/s", and dies on different MI250x by single or double links of "100 GB/s and 200 GB/s, respectively", both directions together. Between nodes: "Each MI250x module is directly connected to the slingshot-11 network providing up to 25+25 GB/s peak bandwidth", four ports a node, and "LUMI uses the dragonfly network topology". These are AMD GPUs, so the library is AMD's RCCL, a port of NCCL that keeps its variables: its documentation (RCCL 2.32.3) has `NCCL_ALGO`, which "Forces specific algorithm selection for collectives", but does not list the values it accepts.

So a ring of 8 nodes, one MI250x port each, all-reducing the help desk's 475 MiB in fp32 at 25 GB/s each way: each rank sends 1.75 × 475 MiB = 872 MB, so {} by the model (α = 3 µs, the model's choice), against a step of {} of compute. Overlapped with the backward pass, as DDP's buckets do, at best all of it hides: {} exposed.

**Your cable.** The lab "Race, steal, exchange, measure" measured it: a token ring between laptopone and laptoptwo over their Ethernet cable, with Open MPI 5.0.10, took 25 to 44 µs a hop in five runs, and with two of each lap's four hops on one laptop, each crossing of the cable cost about **50 to 90 µs**: that is your α, measured. The lab did not measure the cable's bandwidth. The speed the two ports agreed on was read afterwards, on 10 December 2026: `/sys/class/net/IFACE/speed` on laptopone printed 1000, so the link runs at gigabit Ethernet's line rate, 1 Gbit/s, 125 MB/s a direction, β = 8 ns a byte. Nothing goes through it faster. What TCP gets of it was measured the same day for the networks course's lab: `iperf3` (3.20) from laptopone to laptoptwo, one stream for 5 s, received 941 Mbit/s, and the same with four streams and in the other direction. At that rate the 475 MiB take about 4.2 s to cross once instead of the line rate's 4.0 s. What an all-reduce gets, with Gloo's own work on top, has not been measured. What follows is arithmetic on a measured α and the line rate, the best case, not a measured all-reduce.
"#,
        ms(lumi8.allreduce),
        ms(compute_ms()),
        ms(lumi8o.exposed),
    ))
    .about(
        "cable",
        "Two ranks, one on each laptop, all-reduce the help desk's 475 MiB of fp32 gradients round a ring over the cable: α = 70 µs (the middle of the lab's 50 to 90) and 1 Gbit/s. How many seconds does it take?",
        cable_s,
        0.02,
        "s",
        &format!(
            "With P = 2 the ring is 2 steps of n/2: t = 2 × (α + β·n/2) = 2α + β·n. β·n = 498 073 600 bytes × 8 ns = 3.985 s, and 2α = 0.14 ms: {} s. The latency is nothing here; it is all bandwidth.\n\nNo algorithm can do better: Patarasuk and Yuan's bound for P = 2 is 2 × (1/2) × n = n bytes through one rank's port, 475 MiB at 125 MB/s. The help desk's step computes for {} (the last lesson's model of its GPU), so the step becomes {} s, of which the all-reduce is {}. Two laptops make the step about thirty times longer.",
            tidy(cable_s, 2),
            ms(compute_ms()),
            tidy((compute_ms() + cable.allreduce) / 1000.0, 2),
            pct(cable.share),
        ),
    )
    .hint("At P = 2 the ring's 2(P − 1)·n/P is just n. Convert 475 MiB to bytes, then divide by 125 MB/s.")
    .figure(
        fig("ring-link"),
        "A model: the help desk's step on P ranks, compute as in the last lesson (forward 40 ms, backward 87 ms, optimiser 5 ms), with a ring all-reduce of its gradients, 475 MiB in fp32 or half that in bf16, on the link you choose. The links are the figure's choices: gigabit Ethernet at its line rate with the lab's α of 70 µs; 10 Gbit/s Ethernet with α = 20 µs; one LUMI-G Slingshot-11 port, 25 GB/s a direction, α = 3 µs; LUMI-G's Infinity Fabric between modules, 50 GB/s a direction (a single link), α = 2 µs; and the link inside one MI250x, 200 GB/s a direction, α = 1 µs. With overlap on, the all-reduce runs beside the whole backward pass, the best case the buckets could reach.",
    )
    .goal(
        "under10",
        "Send the gradients in bf16, with 8 ranks and no overlap, and find the slowest link at which the all-reduce is under 10% of the step.",
        fig("ring-link"),
        "precision=bf16&ranks=8&overlap=0&first10=1",
        &format!(
            "The answer is {}: {} for the all-reduce, {} of the step. One link slower, {} takes {}, {} of the step.\n\nIn fp32 the bytes double and it takes {} to get under 10%. Switch overlap on instead and the Slingshot port hides the whole fp32 all-reduce behind the 87 ms of backward pass. The three ways to the same end, a faster link, fewer bytes and overlap, are the three a real run combines: a faster link is bought, fewer bytes are a choice about precision, and overlap is DDP's buckets.",
            LINKS[goal_link].name,
            ms(bf_goal.allreduce),
            pct(bf_goal.share),
            LINKS[goal_link - 1].name,
            ms(bf_slow.allreduce),
            pct(bf_slow.share),
            LINKS[fp_goal].name,
        ),
    )
    .hint("Choose bf16, keep 8 ranks and overlap off, then go through the links from the slowest up.")
    .about(
        "speedup",
        "The two laptops train the help desk's model data-parallel over the cable, as in the cable question (each step 132 ms of compute, then 3.98 s of all-reduce, no overlap). Each processes its own batch, so two do twice the samples a step. What is their speed-up over one GPU alone?",
        cable.speedup,
        0.003,
        "",
        &format!(
            "Speed-up = 2 × 132 ÷ (132 + {}) = {}: the pair is about {} times *slower* than one GPU. Overlap would hide at most the 87 ms of backward pass: {}.\n\nThis is *Strong and weak scaling, measured honestly*'s bound with communication as the serial part: speed-up = P × t_compute ÷ (t_compute + t_exposed). It is below 1 whenever the exposed all-reduce is longer than (P − 1) × t_compute, here whenever it is longer than 132 ms. To make the laptops pay, the gradient would have to cross in under that: 475 MiB in 132 ms is about 30 Gbit/s, or a model whose step computes far longer than it sends.",
            tidy(cable.allreduce, 0),
            tidy(cable.speedup, 3),
            tidy(1.0 / cable.speedup, 0),
            tidy(two.speedup, 3),
        ),
    )
    .hint("Two steps' worth of samples take one compute plus one all-reduce.")
    .text(
        r#"
**Fewer bytes.** The bound assumes the bytes cannot be compressed; four ways step round it.

- **Half-precision gradients.** PyTorch 2.15.0's DDP communication hooks: `fp16_compress_hook`, in its page's words: "Compress by casting GradBucket to torch.float16 divided by process group size"; `bf16_compress_hook` likewise "casts GradBucket tensor to half-precision" (bfloat16); either is registered with `ddp_model.register_comm_hook(process_group, fp16_compress_hook)`. Half the bytes; the hook divides by the number of ranks first and then all-reduces the 16-bit tensor, so every partial sum is rounded to 16 bits (the page calls the bfloat16 hook experimental): what that loses is *Numbers with a point*'s and lesson 7's subject.
- **Compression.** Alistarh and others, QSGD (2016), send gradient updates in far fewer bits: "QSGD allows the user to trade off compression and convergence time", and report training ResNet-152 on ImageNet "1.8x faster to full accuracy" on 16 GPUs. Vogels, Karimireddy and Jaggi, PowerSGD (NeurIPS 2019), send a low-rank approximation, "a new low-rank gradient compressor based on power iteration" that can "efficiently aggregate the compressed gradients using all-reduce"; PyTorch ships it as a hook too, `PowerSGDState(process_group, matrix_approximation_rank=1, start_powerSGD_iter=1000, ...)`.
- **Sparsification.** Lin and others, Deep Gradient Compression (ICLR 2018), send only part of the gradient each step: "we find 99.9% of the gradient exchange in distributed SGD is redundant", and report "a gradient compression ratio from 270x to 600x without losing accuracy", with "momentum correction, local gradient clipping, momentum factor masking, and warm-up training" to keep the accuracy.
- **Reduce less often.** Accumulate the gradients of several micro-batches before one all-reduce: k micro-batches a step, one all-reduce, so its cost is shared by k times the compute. Lesson 7, *Mixed precision and gradient accumulation*, is about this.

And **overlap** does not shrink the bytes but hides them: the last lesson's buckets run their all-reduces while the backward pass still computes, so at best the step pays only what outlasts it.

**When a rank dies.** An all-reduce needs every rank: each step's scatter-reduce waits for its left neighbour, and the tree for its children. A rank that dies, by a crashed process, a lost GPU or a node taken away, stops every other rank in the collective: none of them can finish without it. If the dead rank's process exits, torchrun's agent sees it and stops all the others at once; if the whole node vanishes, the others wait in the collective until a timeout or the rendezvous notices. Either way the whole job stops. PyTorch 2.15.0's `torchrun`: "On failures or membership changes ALL surviving workers are killed immediately", and "if k<=n workers fail all workers are stopped and restarted up to max_restarts". Restarted, the workers have lost the weights in their memory, so the advice on the same page is "Make sure to checkpoint your progress": the run resumes from its last checkpoint, and every step since is done again, lesson 6's subject. Compare *Fault tolerance by lineage*: a Spark task that fails is run again on its own, from its inputs, and the job goes on. A synchronous all-reduce has no such unit: its state is in every rank at once.
"#,
    )
    .choice(
        "failure",
        "One of 64 ranks of a DDP run loses its GPU in step 41 000, in the middle of a bucket's all-reduce. What happens next?",
        &[
            "The other 63 finish the all-reduce without it and train on with 63 ranks.",
            "The others cannot finish the all-reduce; torchrun stops all workers (at once if it sees the process die, else after a timeout) and, if it may restart, restarts them all, and the run goes on from the last checkpoint, repeating the steps since.",
            "As in Spark, the lost rank's share of the batch is recomputed on another rank and the step completes.",
            "NCCL routes the ring round the dead rank and the step completes, a little slower.",
        ],
        1,
        "The ring cannot close without the dead rank: its neighbour waits for a chunk that never comes, and so does everyone after it. The collective has no notion of skipping a member, so nothing finishes: the job stops as a whole, at once when torchrun sees the dead process and otherwise at a timeout. torchrun's documented answer is to kill all survivors and restart all workers, so the run starts again from the last checkpoint; everything since is lost work, which is why checkpoint frequency is a cost question (lesson 6).\n\nThe Spark answer is the tempting one: lineage lets Spark re-run one task because the task's output depends only on its inputs. A rank's state in synchronous training is the weights and optimiser state it shares with all the others, rebuilt step by step, and the only copy outside the ranks is the checkpoint.",
    )
    .task(&format!(
        r#"
Measure your cable and the all-reduce over it. NOT RUN: written from the documentation of PyTorch 2.15.0, for the laptops.

1. On each laptop, find the cable's interface (the one with the 10.42.0.x address) with `ip -brief address`, then its speed in Mbit/s with `cat /sys/class/net/IFACE/speed`, with that interface for IFACE. laptopone's port read 1000 on 10 December 2026; check laptoptwo's the same way. If both say 1000, the β above holds; if 100, multiply every time by ten.
2. Install PyTorch 2.15.0's CPU wheel as in the earlier lessons (`python3 -m venv .venv`, then `pip3 install torch --index-url https://download.pytorch.org/whl/cpu`) on both, and save this as `allreduce.py` on both:

```python
{SCRIPT}
```

3. On both laptops, with the cable's interface for IFACE: `GLOO_SOCKET_IFNAME=IFACE torchrun --nnodes=2 --nproc-per-node=1 --rdzv-id=ar1 --rdzv-backend=c10d --rdzv-endpoint=10.42.0.2:29400 allreduce.py` (10.42.0.2 is laptopone on the cable).

Predict before you look: by the bound, with two ranks no algorithm moves less than n = 475 MiB through a port, so at 1 Gbit/s no line can say less than about 4 s (if the port is at 1 000 Mbit/s). The first all-reduce may be slower (connections are set up); compare the second and third with 3.98 s, and work out from them the bandwidth Gloo got. Then halve `n` and check that the time halves: if it does, the time is bandwidth, as the model says. Gloo chooses its own algorithm; which one is not part of this lesson.
"#
    ))
    .text(
        r#"
**What you can do now**

- Define the all-reduce, and derive the time of the one-rank, binomial-tree and ring algorithms under α + β·n: rounds, bytes a rank, and the busiest link.
- Compute the bytes each rank sends round a ring, 2(P − 1)·n/P, and say with Patarasuk and Yuan why no algorithm sends less.
- Find the P at which the tree overtakes the ring for a given size, and the size at which the ring wins for a given P.
- Say what NCCL's `NCCL_ALGO` controls, what its double binary trees are, and why a library's choice is measured rather than derived.
- Turn a model's gradient size and a link's rate into seconds a step, a share of the step and a speed-up bound, and explain why two laptops on gigabit Ethernet are slower than one.
- Name the ways to send fewer bytes (bf16 or fp16 gradients, QSGD, PowerSGD, Deep Gradient Compression, accumulation) and why a dead rank restarts the whole job.

Next: DDP, FSDP and DeepSpeed: what each splits.
"#,
    )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// A share as a percentage, to one decimal: "62.5%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A time in ms, to one decimal.
fn ms(value: f64) -> String {
    format!("{} ms", tidy(value, 1))
}

/// A time in µs, written in the unit that reads best.
fn dur(us: f64) -> String {
    if us < 1000.0 {
        format!("{} µs", tidy(us, 1))
    } else if us < 1e6 {
        format!("{} ms", tidy(us / 1000.0, 2))
    } else {
        format!("{} s", tidy(us / 1e6, 2))
    }
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// ⌈log₂ p⌉.
fn log2_ceil(p: u32) -> u32 {
    if p <= 1 {
        0
    } else {
        32 - (p - 1).leading_zeros()
    }
}

/// The three algorithms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alg {
    One,
    Tree,
    Ring,
}

impl Alg {
    const ALL: [Alg; 3] = [Alg::One, Alg::Tree, Alg::Ring];

    fn name(self) -> &'static str {
        match self {
            Alg::One => "one rank",
            Alg::Tree => "tree",
            Alg::Ring => "ring",
        }
    }

    /// Rounds (steps) of the whole all-reduce.
    pub fn rounds(self, p: u32) -> u32 {
        match self {
            Alg::One | Alg::Ring => 2 * p.saturating_sub(1),
            Alg::Tree => 2 * log2_ceil(p),
        }
    }

    /// What the busiest rank sends, in units of n.
    pub fn busiest(self, p: u32) -> f64 {
        let p = f64::from(p);
        match self {
            Alg::One => p - 1.0,
            Alg::Tree => f64::from(log2_ceil(p as u32)),
            Alg::Ring => 2.0 * (p - 1.0) / p,
        }
    }

    /// The model's time in µs for `n` bytes, α in µs, β in ns a byte.
    pub fn time(self, p: u32, n: f64, alpha: f64, beta: f64) -> f64 {
        let bn = beta * n / 1000.0;
        let r = f64::from(self.rounds(p));
        match self {
            Alg::One | Alg::Tree => r * (alpha + bn),
            Alg::Ring => r * (alpha + bn / f64::from(p)),
        }
    }
}

// The ring, step by step.

const STEPS_MAX_P: u32 = 8;

/// A rank's starting value for a chunk: small, varied, the figure's choice.
fn start_value(r: usize, c: usize) -> u32 {
    1 + ((3 * r + 5 * c + r * c) % 9) as u32
}

/// One cell: its value and how many ranks' values are in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub value: u32,
    pub count: usize,
}

/// P ranks in a ring, stepped through scatter-reduce and all-gather.
#[derive(Clone, Debug)]
pub struct RingSteps {
    p: usize,
    step: usize,
}

impl RingSteps {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            p: stop(spec.number("p", 4.0), 2, STEPS_MAX_P) as usize,
            step: 0,
        }
    }

    fn total(&self) -> usize {
        2 * (self.p - 1)
    }

    fn done(&self) -> bool {
        self.step == self.total()
    }

    /// The chunk rank `r` sends in step `s` (0-based).
    fn sends(&self, r: usize, s: usize) -> usize {
        let p = self.p;
        if s < p - 1 {
            (r + p - s) % p
        } else {
            (r + 1 + p - (s - (p - 1))) % p
        }
    }

    /// Every rank's cells after `steps` steps, and the cells that arrived
    /// in the last of them.
    pub fn after(&self, steps: usize) -> (Vec<Vec<Cell>>, Vec<(usize, usize)>) {
        let p = self.p;
        let mut cells: Vec<Vec<Cell>> = (0..p)
            .map(|r| {
                (0..p)
                    .map(|c| Cell {
                        value: start_value(r, c),
                        count: 1,
                    })
                    .collect()
            })
            .collect();
        let mut arrived = Vec::new();
        for s in 0..steps {
            let before = cells.clone();
            arrived.clear();
            for r in 0..p {
                let c = self.sends(r, s);
                let to = (r + 1) % p;
                let sent = before[r][c];
                cells[to][c] = if s < p - 1 {
                    Cell {
                        value: sent.value + before[to][c].value,
                        count: sent.count + before[to][c].count,
                    }
                } else {
                    sent
                };
                arrived.push((to, c));
            }
        }
        (cells, arrived)
    }

    /// How many ranks hold the complete sum of every chunk.
    fn complete_ranks(&self, cells: &[Vec<Cell>]) -> usize {
        cells
            .iter()
            .filter(|row| row.iter().all(|c| c.count == self.p))
            .count()
    }

    /// What each rank has sent so far, in units of n.
    fn sent(&self) -> f64 {
        self.step as f64 / self.p as f64
    }
}

impl Figure for RingSteps {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let p = self.p;
        let (cells, arrived) = self.after(self.step);
        let mut svg = Svg::new();
        let (x0, x1, y0) = (44.0, 396.0, 34.0);
        let w = (x1 - x0) / p as f64;
        let h = (200.0 / p as f64).min(34.0);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "rows: ranks; columns: chunks of each rank's vector",
        );
        for c in 0..p {
            svg.text(
                (x0 + w * (c as f64 + 0.5), y0 - 6.0),
                "lf-mid lf-small lf-muted",
                &format!("c{c}"),
            );
        }
        for (r, row) in cells.iter().enumerate() {
            let y = y0 + h * r as f64;
            svg.text(
                (8.0, y + h / 2.0 + 4.0),
                "lf-small lf-bold",
                &format!("r{r}"),
            );
            for (c, cell) in row.iter().enumerate() {
                let x = x0 + w * c as f64;
                let class = if cell.count == p {
                    "lf-fill-good"
                } else if cell.count > 1 {
                    "lf-fill-warn"
                } else {
                    "lf-box"
                };
                svg.rect((x + 1.0, y + 1.0, w - 2.0, h - 2.0), 2.0, class);
                if arrived.contains(&(r, c)) {
                    svg.rect(
                        (x + 1.0, y + 1.0, w - 2.0, h - 2.0),
                        2.0,
                        "lf-none lf-flash",
                    );
                }
                let mid = x + w / 2.0;
                if h >= 30.0 {
                    svg.text(
                        (mid, y + h / 2.0),
                        "lf-mid lf-small",
                        &cell.value.to_string(),
                    );
                    svg.text(
                        (mid, y + h / 2.0 + 11.0),
                        "lf-mid lf-tiny lf-muted",
                        &format!("{}/{p}", cell.count),
                    );
                } else {
                    svg.text(
                        (mid, y + h / 2.0 + 4.0),
                        "lf-mid lf-small",
                        &format!("{}·{}", cell.value, cell.count),
                    );
                }
            }
        }
        let y = y0 + h * p as f64 + 22.0;
        let phase = if self.step == 0 {
            "not started".to_owned()
        } else if self.step < p {
            format!("scatter-reduce, step {} of {}", self.step, p - 1)
        } else {
            format!("all-gather, step {} of {}", self.step - (p - 1), p - 1)
        };
        svg.text(
            (8.0, y),
            "lf-small lf-bold",
            &format!("step {} of {}: {phase}", self.step, self.total()),
        );
        if h < 30.0 {
            svg.text((396.0, y), "lf-end lf-small lf-muted", "value·ranks in it");
        }
        let next = if self.done() {
            "every rank holds every chunk's whole sum".to_owned()
        } else if self.step < p - 1 {
            format!(
                "next: r sends chunk (r − {}) mod {p} to r + 1 to add",
                self.step
            )
        } else {
            format!(
                "next: r sends chunk (r + 1 − {}) mod {p} to r + 1 to keep",
                self.step - (p - 1)
            )
        };
        svg.text((8.0, y + 18.0), "lf-small", &next);
        svg.text(
            (8.0, y + 36.0),
            "lf-small",
            &format!(
                "sent by each rank: {} chunks of n/{p} = {} n",
                self.step,
                tidy(self.sent(), 3),
            ),
        );
        svg.text(
            (8.0, y + 54.0),
            "lf-small lf-muted",
            &format!(
                "that is {} when n is 475 MiB",
                bytes(self.sent() * GRAD_MIB * MIB)
            ),
        );
        svg.text(
            (8.0, y + 72.0),
            if self.done() {
                "lf-small lf-good"
            } else {
                "lf-small lf-muted"
            },
            &format!(
                "ranks holding the whole sum: {} of {p}",
                self.complete_ranks(&cells)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p",
                "Ranks",
                (2.0, f64::from(STEPS_MAX_P), 1.0),
                self.p as f64,
                format!("P = {}", self.p),
            ),
            button("next", "Next step", !self.done()),
            button("reset", "Start again", self.step > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("p") {
            self.p = stop(v, 2, STEPS_MAX_P) as usize;
            self.step = 0;
        }
        match action.pressed() {
            Some("next") if !self.done() => self.step += 1,
            Some("reset") => self.step = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (cells, _) = self.after(self.step);
        format!(
            "Ring of {} ranks, step {} of {}: each rank has sent {} n, and {} of {} ranks hold the whole sum of every chunk.",
            self.p,
            self.step,
            self.total(),
            tidy(self.sent(), 3),
            self.complete_ranks(&cells),
            self.p,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "p" => is(value, self.p as f64),
            "done" => flag(value, self.done()),
            "step" => is(value, self.step as f64),
            _ => false,
        })
    }
}

// The three shapes, round by round.

const SHAPE_PS: [u32; 3] = [4, 8, 16];

/// The same all-reduce by one rank, a binomial tree or a ring.
#[derive(Clone, Debug)]
pub struct Shapes {
    p: usize,
    alg: usize,
    round: u32,
}

impl Shapes {
    pub fn new(spec: &FigureSpec) -> Self {
        let p = spec.whole("p", 8);
        Self {
            p: SHAPE_PS
                .iter()
                .position(|&x| i64::from(x) == p)
                .unwrap_or(1),
            alg: stop(spec.number("alg", 0.0), 0, 2) as usize,
            round: 0,
        }
    }

    fn ranks(&self) -> u32 {
        SHAPE_PS[self.p]
    }

    fn alg(&self) -> Alg {
        Alg::ALL[self.alg]
    }

    fn total(&self) -> u32 {
        self.alg().rounds(self.ranks())
    }

    fn done(&self) -> bool {
        self.round == self.total()
    }

    /// The messages of round `k` (1-based): from, to, size in units of n.
    pub fn messages(alg: Alg, p: u32, k: u32) -> Vec<(u32, u32, f64)> {
        let mut out = Vec::new();
        match alg {
            Alg::One => {
                if k < p {
                    out.push((k, 0, 1.0));
                } else {
                    out.push((0, k - (p - 1), 1.0));
                }
            }
            Alg::Tree => {
                let log = log2_ceil(p);
                if k <= log {
                    let bit = 1 << (k - 1);
                    for r in 0..p {
                        if r % (2 * bit) == bit {
                            out.push((r, r - bit, 1.0));
                        }
                    }
                } else {
                    let bit = 1 << (k - log - 1);
                    for r in 0..bit.min(p) {
                        if r + bit < p {
                            out.push((r, r + bit, 1.0));
                        }
                    }
                }
            }
            Alg::Ring => {
                for r in 0..p {
                    out.push((r, (r + 1) % p, 1.0 / f64::from(p)));
                }
            }
        }
        out
    }

    /// What each rank has sent after `rounds` rounds, in units of n.
    pub fn sent(alg: Alg, p: u32, rounds: u32) -> Vec<f64> {
        let mut sent = vec![0.0; p as usize];
        for k in 1..=rounds {
            for (from, _, size) in Self::messages(alg, p, k) {
                sent[from as usize] += size;
            }
        }
        sent
    }

    fn lightest(&self) -> bool {
        let p = self.ranks();
        let mine = self.alg().busiest(p);
        Alg::ALL.iter().all(|a| mine <= a.busiest(p) + 1e-12)
    }
}

impl Figure for Shapes {
    fn size(&self) -> (u32, u32) {
        (400, 310)
    }

    fn draw(&self) -> String {
        let p = self.ranks();
        let alg = self.alg();
        let mut svg = Svg::new();
        let (cx, cy, rad) = (122.0, 160.0, 98.0);
        let pos = |r: u32| {
            let a =
                -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * f64::from(r) / f64::from(p);
            (cx + rad * a.cos(), cy + rad * a.sin())
        };
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{}, P = {p}: round {} of {}",
                alg.name(),
                self.round,
                self.total()
            ),
        );
        let node_r = if p > 8 { 10.0 } else { 13.0 };
        if self.round > 0 {
            let msgs = Self::messages(alg, p, self.round);
            for &(from, to, _) in &msgs {
                let (a, b) = (pos(from), pos(to));
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = dx.hypot(dy).max(1.0);
                let (ux, uy) = (dx / len, dy / len);
                svg.arrow(
                    (a.0 + ux * node_r, a.1 + uy * node_r),
                    (b.0 - ux * (node_r + 2.0), b.1 - uy * (node_r + 2.0)),
                    "lf-accent-line",
                );
            }
            let size = msgs.first().map_or(0.0, |m| m.2);
            let words = if (size - 1.0).abs() < 1e-12 {
                "n".to_owned()
            } else {
                format!("n/{p}")
            };
            svg.text(
                (8.0, 296.0),
                "lf-small",
                &format!(
                    "this round: {} of {words}",
                    counted(msgs.len(), "message", "messages")
                ),
            );
        }
        for r in 0..p {
            let (x, y) = pos(r);
            svg.circle((x, y), node_r, "lf-c1");
            svg.text(
                (x, y + 4.0),
                if p > 8 {
                    "lf-mid lf-tiny"
                } else {
                    "lf-mid lf-small"
                },
                &r.to_string(),
            );
        }
        // What each rank has sent, as bars.
        let sent = Self::sent(alg, p, self.round);
        let end = Self::sent(alg, p, self.total());
        let most = end.iter().copied().fold(0.0, f64::max).max(1e-9);
        let (bx, bw) = (262.0, 100.0);
        let row = (220.0 / f64::from(p)).min(18.0);
        svg.text((bx - 30.0, 40.0), "lf-small lf-muted", "sent so far, in n");
        for (r, s) in sent.iter().enumerate() {
            let y = 50.0 + row * r as f64;
            svg.text(
                (bx - 6.0, y + row * 0.7),
                "lf-end lf-tiny",
                &format!("r{r}"),
            );
            svg.rect((bx, y + 1.0, bw, row - 2.0), 1.5, "lf-soft");
            if *s > 0.0 {
                svg.rect((bx, y + 1.0, bw * s / most, row - 2.0), 1.5, "lf-c2");
            }
            svg.text((bx + bw + 4.0, y + row * 0.7), "lf-tiny", &tidy(*s, 3));
        }
        let busiest = sent.iter().copied().fold(0.0, f64::max);
        svg.text(
            (232.0, 282.0),
            "lf-small",
            &format!("busiest so far: {} n", tidy(busiest, 3)),
        );
        svg.text(
            (232.0, 298.0),
            if self.lightest() {
                "lf-small lf-good"
            } else {
                "lf-small"
            },
            &format!("at the end: {} n", tidy(alg.busiest(p), 3)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("p", "Ranks", &["4", "8", "16"], self.p),
            pick("alg", "Algorithm", &["one rank", "tree", "ring"], self.alg),
            button("next", "Next round", !self.done()),
            button("reset", "Start again", self.round > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("p") {
            self.p = i.min(SHAPE_PS.len() - 1);
            self.round = 0;
        }
        if let Some(i) = action.picked("alg") {
            self.alg = i.min(2);
            self.round = 0;
        }
        match action.pressed() {
            Some("next") if !self.done() => self.round += 1,
            Some("reset") => self.round = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let p = self.ranks();
        let sent = Self::sent(self.alg(), p, self.round);
        format!(
            "The {} all-reduce on {p} ranks, round {} of {}: the busiest rank has sent {} n so far and will have sent {} n at the end.",
            self.alg().name(),
            self.round,
            self.total(),
            tidy(sent.iter().copied().fold(0.0, f64::max), 3),
            tidy(self.alg().busiest(p), 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "lightest" => flag(value, self.lightest()),
            "done" => flag(value, self.done()),
            "alg" => value == self.alg().name(),
            "p" => is(value, f64::from(self.ranks())),
            _ => false,
        })
    }
}

// The three times under the cost model.

const COST_ALPHAS: [f64; 3] = [1.0, 5.0, 70.0];
const COST_BETAS: [f64; 3] = [0.1, 1.0, 8.0];
const P_EXP: (u32, u32) = (1, 10);
const N_EXP: (u32, u32) = (3, 30);

/// The model's three times against P.
#[derive(Clone, Debug)]
pub struct Cost {
    pe: u32,
    ne: u32,
    alpha: usize,
    beta: usize,
}

impl Cost {
    pub fn new(spec: &FigureSpec) -> Self {
        let alpha = spec.number("alpha", 5.0);
        let beta = spec.number("beta", 0.1);
        Self {
            pe: stop(spec.number("p", 2.0), P_EXP.0, P_EXP.1),
            ne: stop(spec.number("n", 16.0), N_EXP.0, N_EXP.1),
            alpha: COST_ALPHAS
                .iter()
                .position(|&a| (a - alpha).abs() < 1e-9)
                .unwrap_or(1),
            beta: COST_BETAS
                .iter()
                .position(|&b| (b - beta).abs() < 1e-9)
                .unwrap_or(0),
        }
    }

    fn p(&self) -> u32 {
        1 << self.pe
    }

    fn n(&self) -> f64 {
        2f64.powi(self.ne as i32)
    }

    fn times(&self, p: u32) -> [f64; 3] {
        let (a, b) = (COST_ALPHAS[self.alpha], COST_BETAS[self.beta]);
        Alg::ALL.map(|alg| alg.time(p, self.n(), a, b))
    }

    /// The first power of two P at which the tree beats the ring.
    pub fn first_tree(n: f64, alpha: f64, beta: f64) -> u32 {
        (P_EXP.0..=P_EXP.1)
            .map(|e| 1 << e)
            .find(|&p| Alg::Tree.time(p, n, alpha, beta) < Alg::Ring.time(p, n, alpha, beta))
            .unwrap_or(0)
    }

    /// The smallest power-of-two size at which the ring beats the tree.
    pub fn ring_wins_from(p: u32, alpha: f64, beta: f64) -> f64 {
        (N_EXP.0..=N_EXP.1)
            .map(|e| 2f64.powi(e as i32))
            .find(|&n| Alg::Ring.time(p, n, alpha, beta) < Alg::Tree.time(p, n, alpha, beta))
            .unwrap_or(0.0)
    }

    fn ring_wins(&self) -> bool {
        let t = self.times(self.p());
        t[2] < t[1]
    }

    fn smallest(&self) -> bool {
        let (a, b) = (COST_ALPHAS[self.alpha], COST_BETAS[self.beta]);
        (Self::ring_wins_from(self.p(), a, b) - self.n()).abs() < 0.5
    }

    fn size_name(n: f64) -> String {
        bytes(n)
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1, y0, y1) = (52.0, 388.0, 44.0, 250.0);
        let curves: Vec<[f64; 3]> = (P_EXP.0..=P_EXP.1).map(|e| self.times(1 << e)).collect();
        let all = curves.iter().flatten().copied();
        let lo = all.clone().fold(f64::INFINITY, f64::min).log10().floor();
        let hi = all.fold(0.0, f64::max).log10().ceil().max(lo + 1.0);
        let tx = |e: u32| x0 + f64::from(e - P_EXP.0) / f64::from(P_EXP.1 - P_EXP.0) * (x1 - x0);
        let ty = |t: f64| y1 - (t.log10() - lo) / (hi - lo) * (y1 - y0);
        svg.line((x0, y1), (x1, y1), "lf-line");
        svg.line((x0, y0), (x0, y1), "lf-line");
        for e in P_EXP.0..=P_EXP.1 {
            let x = tx(e);
            svg.line((x, y1), (x, y1 + 3.0), "lf-line");
            if e % 2 == 1 || e == P_EXP.1 {
                svg.text(
                    (x, y1 + 15.0),
                    "lf-mid lf-tiny lf-muted",
                    &(1u32 << e).to_string(),
                );
            }
        }
        svg.text((x1, y1 + 30.0), "lf-end lf-small lf-muted", "ranks P");
        let decades = (hi - lo) as i32;
        let step = if decades > 6 { 2 } else { 1 };
        for d in (0..=decades).step_by(step) {
            let t = 10f64.powi(lo as i32 + d);
            let y = ty(t);
            svg.line((x0 - 3.0, y), (x0, y), "lf-line");
            svg.line((x0, y), (x1, y), "lf-rule");
            svg.text((x0 - 5.0, y + 3.0), "lf-end lf-tiny lf-muted", &dur(t));
        }
        let styles = ["lf-line lf-dash", "lf-accent-line", "lf-good-line"];
        for (i, style) in styles.iter().enumerate() {
            let d: String = curves
                .iter()
                .enumerate()
                .map(|(k, t)| {
                    let cmd = if k == 0 { "M" } else { "L" };
                    format!("{cmd}{:.1} {:.1} ", tx(P_EXP.0 + k as u32), ty(t[i]))
                })
                .collect();
            svg.path(d.trim_end(), &format!("lf-none {style}"));
        }
        // The legend, with a sample of each line.
        for (i, alg) in Alg::ALL.iter().enumerate() {
            let x = 60.0 + 112.0 * i as f64;
            svg.line((x, 30.0), (x + 22.0, 30.0), styles[i]);
            svg.text((x + 26.0, 34.0), "lf-small", alg.name());
        }
        let x = tx(self.pe);
        svg.line((x, y0), (x, y1), "lf-line lf-thin lf-dash");
        let t = self.times(self.p());
        for v in t {
            svg.circle((x, ty(v)), 3.0, "lf-dot");
        }
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "n = {}, α = {} µs, β = {} ns a byte",
                Self::size_name(self.n()),
                tidy(COST_ALPHAS[self.alpha], 1),
                tidy(COST_BETAS[self.beta], 1)
            ),
        );
        let best = Alg::ALL[(0..3).min_by(|&a, &b| t[a].total_cmp(&t[b])).unwrap_or(2)];
        svg.text(
            (8.0, 296.0),
            "lf-small lf-bold",
            &format!("at P = {}: {} is fastest", self.p(), best.name()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p",
                "Ranks",
                (f64::from(P_EXP.0), f64::from(P_EXP.1), 1.0),
                f64::from(self.pe),
                format!("P = {}", self.p()),
            ),
            slider(
                "n",
                "Vector",
                (f64::from(N_EXP.0), f64::from(N_EXP.1), 1.0),
                f64::from(self.ne),
                Self::size_name(self.n()),
            ),
            pick("alpha", "α", &["1 µs", "5 µs", "70 µs"], self.alpha),
            pick("beta", "β", &["0.1 ns/B", "1 ns/B", "8 ns/B"], self.beta),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("p") {
            self.pe = stop(v, P_EXP.0, P_EXP.1);
        }
        if let Some(v) = action.set("n") {
            self.ne = stop(v, N_EXP.0, N_EXP.1);
        }
        if let Some(i) = action.picked("alpha") {
            self.alpha = i.min(COST_ALPHAS.len() - 1);
        }
        if let Some(i) = action.picked("beta") {
            self.beta = i.min(COST_BETAS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let t = self.times(self.p());
        format!(
            "At P = {} and n = {}, with α = {} µs and β = {} ns a byte, the model gives the ring {}, the tree {} and one rank {}.",
            self.p(),
            Self::size_name(self.n()),
            tidy(COST_ALPHAS[self.alpha], 1),
            tidy(COST_BETAS[self.beta], 1),
            dur(t[2]),
            dur(t[1]),
            dur(t[0]),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "p" => is(value, f64::from(self.p())),
            "n" => is(value, self.n()),
            "alpha" => is(value, COST_ALPHAS[self.alpha]),
            "beta" => is(value, COST_BETAS[self.beta]),
            "ringwins" => flag(value, self.ring_wins()),
            "smallest" => flag(value, self.smallest()),
            _ => false,
        })
    }
}

// The step on a link.

/// A kind of link: its name, its rate a direction in bytes a second, and
/// the model's latency in µs.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    pub name: &'static str,
    pub short: &'static str,
    pub rate: f64,
    pub alpha: f64,
}

const LINKS: [Kind; 5] = [
    Kind {
        name: "gigabit Ethernet",
        short: "1 Gbit/s",
        rate: GIGABIT,
        alpha: CABLE_ALPHA,
    },
    Kind {
        name: "10 Gbit/s Ethernet",
        short: "10 Gbit/s",
        rate: 1.25e9,
        alpha: 20.0,
    },
    Kind {
        name: "a Slingshot-11 port (25 GB/s)",
        short: "25 GB/s",
        rate: 25e9,
        alpha: 3.0,
    },
    Kind {
        name: "an Infinity Fabric link (50 GB/s)",
        short: "50 GB/s",
        rate: 50e9,
        alpha: 2.0,
    },
    Kind {
        name: "the link inside an MI250x (200 GB/s)",
        short: "200 GB/s",
        rate: 200e9,
        alpha: 1.0,
    },
];
const LINK_MAX_P: u32 = 64;

/// What one setting of the link figure gives, times in ms.
#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    pub allreduce: f64,
    pub exposed: f64,
    pub step: f64,
    pub share: f64,
    pub speedup: f64,
}

/// The help desk's step with its all-reduce on a chosen link.
#[derive(Clone, Debug)]
pub struct Link {
    link: usize,
    bf16: bool,
    p: u32,
    overlap: bool,
}

impl Link {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            link: stop(spec.number("link", 0.0), 0, (LINKS.len() - 1) as u32) as usize,
            bf16: spec.flag("bf16"),
            p: stop(spec.number("ranks", 8.0), 2, LINK_MAX_P),
            overlap: spec.flag("overlap"),
        }
    }

    /// The gradient's bytes.
    fn grad(bf16: bool) -> f64 {
        GRAD_MIB * MIB / if bf16 { 2.0 } else { 1.0 }
    }

    /// The model for a link, precision, P and overlap.
    pub fn at(link: usize, bf16: bool, p: u32, overlap: bool) -> Outcome {
        let k = LINKS[link];
        let steps = 2.0 * f64::from(p - 1);
        let allreduce =
            steps * (k.alpha / 1000.0 + Self::grad(bf16) / f64::from(p) / k.rate * 1000.0);
        let exposed = if overlap {
            (allreduce - BACKWARD_MS).max(0.0)
        } else {
            allreduce
        };
        let step = compute_ms() + exposed;
        Outcome {
            allreduce,
            exposed,
            step,
            share: exposed / step,
            speedup: f64::from(p) * compute_ms() / step,
        }
    }

    /// The slowest link at which the all-reduce is under a tenth of the step.
    pub fn first_under(bf16: bool, p: u32, overlap: bool) -> usize {
        (0..LINKS.len())
            .find(|&l| Self::at(l, bf16, p, overlap).share < 0.1)
            .unwrap_or(LINKS.len() - 1)
    }

    fn now(&self) -> Outcome {
        Self::at(self.link, self.bf16, self.p, self.overlap)
    }
}

impl Figure for Link {
    fn size(&self) -> (u32, u32) {
        (400, 236)
    }

    fn draw(&self) -> String {
        let o = self.now();
        let k = LINKS[self.link];
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "475 MiB of gradient; sent in {}: {}",
                if self.bf16 { "bf16" } else { "fp32" },
                bytes(Self::grad(self.bf16))
            ),
        );
        svg.text(
            (8.0, 31.0),
            "lf-small",
            &format!("{}, α {} µs; P = {}", k.name, tidy(k.alpha, 0), self.p),
        );
        // The timeline of one step.
        let (x0, x1) = (78.0, 392.0);
        let ar_start = if self.overlap {
            FORWARD_MS
        } else {
            FORWARD_MS + BACKWARD_MS
        };
        let opt_start = (FORWARD_MS + BACKWARD_MS).max(ar_start + o.allreduce);
        let end = opt_start + OPTIMISER_MS;
        let tx = |t: f64| x0 + t / end * (x1 - x0);
        svg.text((8.0, 58.0), "lf-small", "compute");
        svg.rect(
            (tx(0.0), 45.0, (tx(FORWARD_MS) - tx(0.0)).max(1.0), 18.0),
            1.5,
            "lf-c1",
        );
        svg.rect(
            (
                tx(FORWARD_MS),
                45.0,
                (tx(FORWARD_MS + BACKWARD_MS) - tx(FORWARD_MS)).max(1.0),
                18.0,
            ),
            1.5,
            "lf-c4",
        );
        svg.rect(
            (
                tx(opt_start),
                45.0,
                (tx(end) - tx(opt_start)).max(1.0),
                18.0,
            ),
            1.5,
            "lf-c1",
        );
        svg.text((8.0, 86.0), "lf-small", "all-reduce");
        svg.rect(
            (
                tx(ar_start),
                73.0,
                (tx(ar_start + o.allreduce) - tx(ar_start)).max(1.0),
                18.0,
            ),
            1.5,
            "lf-c2",
        );
        svg.line((x0, 100.0), (x1, 100.0), "lf-rule");
        svg.text((x0, 112.0), "lf-tiny lf-muted", "0");
        svg.text((x1, 112.0), "lf-end lf-tiny lf-muted", &ms(end));
        svg.text(
            (8.0, 134.0),
            "lf-small",
            &format!(
                "each rank sends 2(P − 1)/P × n = {}",
                bytes(Alg::Ring.busiest(self.p) * Self::grad(self.bf16))
            ),
        );
        svg.text(
            (8.0, 154.0),
            "lf-small",
            &format!(
                "all-reduce {}, of which exposed {}",
                dur(o.allreduce * 1000.0),
                dur(o.exposed * 1000.0)
            ),
        );
        svg.text(
            (8.0, 174.0),
            if o.share < 0.1 {
                "lf-small lf-bold lf-good"
            } else {
                "lf-small lf-bold"
            },
            &format!(
                "step {}: all-reduce {} of it",
                dur(o.step * 1000.0),
                pct(o.share)
            ),
        );
        svg.text(
            (8.0, 194.0),
            "lf-small",
            &format!(
                "speed-up over one GPU: {} with {} ranks",
                tidy(o.speedup, 3),
                self.p
            ),
        );
        svg.text(
            (8.0, 222.0),
            "lf-small lf-muted",
            &format!(
                "compute {} a step on each rank (the model's)",
                ms(compute_ms())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let shorts: Vec<&str> = LINKS.iter().map(|k| k.short).collect();
        vec![
            pick("link", "Link", &shorts, self.link),
            pick(
                "precision",
                "Gradients",
                &["fp32", "bf16"],
                usize::from(self.bf16),
            ),
            slider(
                "ranks",
                "Ranks",
                (2.0, f64::from(LINK_MAX_P), 1.0),
                f64::from(self.p),
                format!("P = {}", self.p),
            ),
            toggle("overlap", "Overlap with backward", self.overlap),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("link") {
            self.link = i.min(LINKS.len() - 1);
        }
        if let Some(i) = action.picked("precision") {
            self.bf16 = i == 1;
        }
        if let Some(v) = action.set("ranks") {
            self.p = stop(v, 2, LINK_MAX_P);
        }
        if action.pressed() == Some("overlap") {
            self.overlap = !self.overlap;
        }
    }

    fn readout(&self) -> String {
        let o = self.now();
        format!(
            "On {} with {} ranks and {} gradients, the all-reduce takes {}, {} of a {} step, and the speed-up over one GPU is {}.",
            LINKS[self.link].name,
            self.p,
            if self.bf16 { "bf16" } else { "fp32" },
            dur(o.allreduce * 1000.0),
            pct(o.share),
            dur(o.step * 1000.0),
            tidy(o.speedup, 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, value| match key {
            "precision" => value == if self.bf16 { "bf16" } else { "fp32" },
            "ranks" => is(value, f64::from(self.p)),
            "overlap" => flag(value, self.overlap),
            "link" => is(value, self.link as f64),
            "under10" => flag(value, self.now().share < 0.1),
            "first10" => flag(
                value,
                self.link == Self::first_under(self.bf16, self.p, self.overlap)
                    && self.now().share < 0.1,
            ),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = allreduce();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 24);
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let figures = steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut texts = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. } | Step::Do { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let number = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .and_then(|q| match q.answer {
                    Answer::Number { value, .. } => Some(value),
                    _ => None,
                })
        };
        assert!((number(".ringbytes").unwrap() - 831.25).abs() < 1e-9);
        assert_eq!(number(".crossover"), Some(8.0));
        assert!((number(".cable").unwrap() - 3.98478).abs() < 1e-4);
        assert!((number(".speedup").unwrap() - 0.0641).abs() < 1e-3);
        let all: String = steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
                Step::Figure { caption, .. } => caption.clone(),
            })
            .collect();
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(all.contains("Next: DDP, FSDP and DeepSpeed: what each splits."));
        assert!(!all.contains("thinkpad") && !all.contains("acer5") && !all.contains("acer7"));
        assert!(!all.contains("NaN") && !all.contains("inf "));
    }

    #[test]
    fn the_numbers_in_the_text_hold() {
        // 475 MiB is 498 073 600 bytes.
        assert_eq!(GRAD_MIB * MIB, 498_073_600.0);
        // Ring bytes a rank: 2(P - 1)/P of n.
        assert!((Alg::Ring.busiest(8) - 1.75).abs() < 1e-12);
        assert!((Alg::Ring.busiest(4) - 1.5).abs() < 1e-12);
        assert_eq!(Alg::Tree.busiest(8), 3.0);
        assert_eq!(Alg::One.busiest(8), 7.0);
        assert_eq!(Alg::Ring.rounds(16), 30);
        assert_eq!(Alg::Tree.rounds(16), 8);
        // The crossover at 64 KiB, α 5 µs, β 0.1 ns: 8, and the tree stays
        // ahead from there.
        assert_eq!(Cost::first_tree(65_536.0, 5.0, 0.1), 8);
        for e in 3..=10 {
            let p = 1 << e;
            assert!(
                Alg::Tree.time(p, 65_536.0, 5.0, 0.1) < Alg::Ring.time(p, 65_536.0, 5.0, 0.1),
                "{p}"
            );
        }
        assert!((Alg::Ring.time(4, 65_536.0, 5.0, 0.1) - 39.8304).abs() < 1e-3);
        assert!((Alg::Tree.time(4, 65_536.0, 5.0, 0.1) - 46.2144).abs() < 1e-3);
        assert!((Alg::Ring.time(8, 65_536.0, 5.0, 0.1) - 81.4688).abs() < 1e-3);
        assert!((Alg::Tree.time(8, 65_536.0, 5.0, 0.1) - 69.3216).abs() < 1e-3);
        assert_eq!(dur(Alg::Tree.time(8, 65_536.0, 5.0, 0.1)), "69.3 µs");
        // The ring wins from 1 MiB at P = 64; 8 MiB at 70 µs; 128 KiB at 8 ns.
        assert_eq!(Cost::ring_wins_from(64, 5.0, 0.1), MIB);
        assert_eq!(Cost::ring_wins_from(64, 70.0, 0.1), 8.0 * MIB);
        assert_eq!(Cost::ring_wins_from(64, 5.0, 8.0), 8192.0);
        assert!((57.0_f64 / (6.0 - 63.0 / 64.0) - 11.364).abs() < 1e-3);
        // At 475 MiB the ring wins at every P up to 1 024.
        for e in 1..=10 {
            let p = 1 << e;
            let n = GRAD_MIB * MIB;
            assert!(Alg::Ring.time(p, n, 70.0, 0.1) < Alg::Tree.time(p, n, 70.0, 0.1));
        }
        // The cable: 3.98 s, 96.8% of the step, speed-up 0.064.
        let c = Link::at(0, false, 2, false);
        assert!((c.allreduce - 3984.7288).abs() < 1e-3, "{}", c.allreduce);
        assert_eq!(pct(c.share), "96.8%");
        assert_eq!(tidy(c.speedup, 3), "0.064");
        assert_eq!(tidy(1.0 / c.speedup, 0), "16");
        assert_eq!(tidy(Link::at(0, false, 2, true).speedup, 3), "0.066");
        // LUMI: 8 ranks on Slingshot in fp32: 34.9 ms, hidden by overlap.
        let l = Link::at(2, false, 8, false);
        assert_eq!(ms(l.allreduce), "34.9 ms");
        assert_eq!(Link::at(2, false, 8, true).exposed, 0.0);
        // The goal: bf16, 8 ranks, no overlap: 50 GB/s; fp32 needs 200 GB/s.
        assert_eq!(Link::first_under(true, 8, false), 3);
        assert_eq!(Link::first_under(false, 8, false), 4);
        assert_eq!(pct(Link::at(3, true, 8, false).share), "6.2%");
        assert_eq!(pct(Link::at(2, true, 8, false).share), "11.7%");
        // 30 Gbit/s: 475 MiB in 132 ms.
        assert!((GRAD_MIB * MIB * 8.0 / 0.132 / 1e9 - 30.2).abs() < 0.1);
        // The run's counts against the formulas, for 1 MiB a rank.
        for (p, ring, tree, one) in [
            (4, 1_572_864.0, 2_097_152.0, 3_145_728.0),
            (8, 1_835_008.0, 3_145_728.0, 7_340_032.0),
        ] {
            assert_eq!(Alg::Ring.busiest(p) * MIB, ring);
            assert_eq!(Alg::Tree.busiest(p) * MIB, tree);
            assert_eq!(Alg::One.busiest(p) * MIB, one);
        }
        assert!((71_249.0_f64 / 262_144.0 - 0.27).abs() < 0.01);
        assert!((122_881.0_f64 / 262_144.0 - 0.47).abs() < 0.01);
    }

    #[test]
    fn the_ring_sums_every_chunk() {
        for p in 2..=STEPS_MAX_P as usize {
            let f = RingSteps::new(&fig("ring-steps").set("p", p));
            let (cells, _) = f.after(2 * (p - 1));
            for c in 0..p {
                let sum: u32 = (0..p).map(|r| start_value(r, c)).sum();
                for row in &cells {
                    assert_eq!(
                        row[c],
                        Cell {
                            value: sum,
                            count: p
                        },
                        "p {p} chunk {c}"
                    );
                }
            }
            // After the scatter-reduce, rank r holds chunk r + 1 complete.
            let (half, _) = f.after(p - 1);
            for (r, row) in half.iter().enumerate() {
                assert_eq!(row[(r + 1) % p].count, p);
            }
        }
        let mut f = RingSteps::new(&fig("ring-steps"));
        assert!(!f.reached("p=4&done=1"));
        for _ in 0..6 {
            f.act(&press("next"));
        }
        assert!(f.reached("p=4&done=1"));
        f.act(&press("next"));
        assert_eq!(f.step, 6);
        assert!(f.readout().contains("4 of 4 ranks"));
        assert!(f.draw().contains("whole sum"));
        f.act(&set("p", 8.0));
        assert_eq!(f.step, 0);
        for _ in 0..14 {
            f.act(&press("next"));
        }
        assert!(f.readout().contains("1.75 n"));
        assert!(f.draw().contains("831."));
    }

    #[test]
    fn the_shapes_send_what_the_formulas_say() {
        for p in SHAPE_PS {
            for alg in Alg::ALL {
                let sent = Shapes::sent(alg, p, alg.rounds(p));
                let most = sent.iter().copied().fold(0.0, f64::max);
                assert!((most - alg.busiest(p)).abs() < 1e-9, "{alg:?} {p}");
                let total: f64 = sent.iter().sum();
                assert!((total - 2.0 * f64::from(p - 1)).abs() < 1e-9, "{alg:?} {p}");
            }
        }
        let mut f = Shapes::new(&fig("ring-tree"));
        assert!(!f.reached("lightest=1&done=1"));
        f.act(&choose("alg", 2));
        assert!(f.reached("lightest=1&done=0"));
        for _ in 0..14 {
            f.act(&press("next"));
        }
        assert!(f.reached("lightest=1&done=1&alg=ring&p=8"));
        f.act(&choose("alg", 1));
        for _ in 0..6 {
            f.act(&press("next"));
        }
        assert!(f.reached("done=1&lightest=0"));
        assert!(f.draw().contains("busiest so far: 3 n"));
        f.act(&choose("p", 2));
        assert!(f.readout().contains("16 ranks"));
    }

    #[test]
    fn the_cost_goal_is_reachable() {
        let mut f = Cost::new(&fig("ring-cost"));
        let goal = "p=64&alpha=5&beta=0.1&smallest=1";
        assert!(!f.reached(goal));
        f.act(&set("p", 6.0));
        f.act(&set("n", 19.0));
        assert!(!f.reached(goal) && !f.reached("ringwins=1"));
        f.act(&set("n", 20.0));
        assert!(f.reached(goal) && f.reached("ringwins=1"));
        assert!(f.readout().contains("1 MiB"));
        assert!(f.draw().contains("ring is fastest"));
        f.act(&choose("alpha", 2));
        assert!(!f.reached("smallest=1"));
    }

    #[test]
    fn the_link_goal_is_reachable() {
        let mut f = Link::new(&fig("ring-link"));
        let goal = "precision=bf16&ranks=8&overlap=0&first10=1";
        assert!(!f.reached(goal));
        f.act(&choose("precision", 1));
        f.act(&choose("link", 2));
        assert!(!f.reached(goal));
        f.act(&choose("link", 3));
        assert!(f.reached(goal));
        f.act(&choose("link", 4));
        assert!(!f.reached(goal) && f.reached("under10=1"));
        f.act(&press("overlap"));
        assert!(f.reached("overlap=1"));
        assert!(f.draw().contains("speed-up over one GPU"));
        assert!(f.readout().contains("bf16"));
    }
}
