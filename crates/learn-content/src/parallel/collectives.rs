//! Lesson 5: collectives: broadcast, reduce, scatter, gather.
//!
//! Its figures: a broadcast among P ranks, linear or down a binomial tree,
//! stepped one round at a time; eight ranks reducing their values with an
//! operator, linearly or up a tree, with both results side by side; an
//! array scattered by `MPI_Scatterv` counts and displacements you edit;
//! and a model of a broadcast's time against P and the message size.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![collectives()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "coll-tree" => Box::new(Tree::new(spec)),
        "coll-reduce" => Box::new(Reduce::new(spec)),
        "coll-scatter" => Box::new(Scatter::new(spec)),
        "coll-time" => Box::new(Time::new(spec)),
        _ => return None,
    })
}

/// The program of the lesson (`tree.rs`: a binomial and a linear broadcast
/// and sum reduction among 8 threads joined by channels), built with
/// `rustc -O --edition 2024` (1.99.1) and run on the server.
const TREE_RUN: &str = "bcast binomial: rank 1 got 42 in round 1 from rank 0
bcast binomial: rank 2 got 42 in round 2 from rank 0
bcast binomial: rank 3 got 42 in round 2 from rank 1
bcast binomial: rank 4 got 42 in round 3 from rank 0
bcast binomial: rank 5 got 42 in round 3 from rank 1
bcast binomial: rank 6 got 42 in round 3 from rank 2
bcast binomial: rank 7 got 42 in round 3 from rank 3
bcast binomial: 3 rounds, 7 messages
bcast linear: rank 1 got 42 in round 1 from rank 0
bcast linear: rank 2 got 42 in round 2 from rank 0
bcast linear: rank 3 got 42 in round 3 from rank 0
bcast linear: rank 4 got 42 in round 4 from rank 0
bcast linear: rank 5 got 42 in round 5 from rank 0
bcast linear: rank 6 got 42 in round 6 from rank 0
bcast linear: rank 7 got 42 in round 7 from rank 0
bcast linear: 7 rounds, 7 messages
reduce binomial: rank 1 sent its partial 2 in round 1
reduce binomial: rank 2 sent its partial 7 in round 2
reduce binomial: rank 3 sent its partial 4 in round 1
reduce binomial: rank 4 sent its partial 26 in round 3
reduce binomial: rank 5 sent its partial 6 in round 1
reduce binomial: rank 6 sent its partial 15 in round 2
reduce binomial: rank 7 sent its partial 8 in round 1
reduce binomial: 3 rounds, 7 messages, sum of 1..8 = 36, sum of 0.1..0.8 = 3.6
reduce linear: rank 1 sent its partial 2 in round 1
reduce linear: rank 2 sent its partial 3 in round 2
reduce linear: rank 3 sent its partial 4 in round 3
reduce linear: rank 4 sent its partial 5 in round 4
reduce linear: rank 5 sent its partial 6 in round 5
reduce linear: rank 6 sent its partial 7 in round 6
reduce linear: rank 7 sent its partial 8 in round 7
reduce linear: 7 rounds, 7 messages, sum of 1..8 = 36, sum of 0.1..0.8 = 3.5999999999999996";

/// The rounds of a binomial broadcast or reduction over `p` ranks: ⌈log₂ p⌉.
pub fn binomial_rounds(p: u64) -> u32 {
    if p <= 1 {
        0
    } else {
        64 - (p - 1).leading_zeros()
    }
}

/// The round in which rank `r` receives a binomial broadcast from rank 0
/// (0 for the root itself): one more than the place of its highest bit.
pub fn binomial_round(r: u32) -> u32 {
    32 - r.leading_zeros()
}

/// The usual block split of `n` elements over `p` ranks: the first n mod p
/// ranks get one more. Counts and displacements, as `MPI_Scatterv` takes.
pub fn block(n: u32, p: u32) -> (Vec<u32>, Vec<u32>) {
    let p = p.max(1);
    let counts: Vec<u32> = (0..p).map(|r| n / p + u32::from(r < n % p)).collect();
    let displs = counts
        .iter()
        .scan(0, |at, c| {
            let d = *at;
            *at += c;
            Some(d)
        })
        .collect();
    (counts, displs)
}

/// The smallest P at which a binomial broadcast takes a tenth of the
/// rounds of a linear one, or fewer.
pub fn tenfold_p() -> u64 {
    (2..)
        .find(|&p| p > 10 * u64::from(binomial_rounds(p)))
        .unwrap_or(0)
}

/// A network in the model: a latency in µs and a bandwidth in GB/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Net {
    pub alpha: f64,
    pub gbps: f64,
}

impl Net {
    /// One message of `n` bytes: α + β·n, in µs.
    pub fn hop(self, n: f64) -> f64 {
        self.alpha + n / (self.gbps * 1000.0)
    }

    pub fn linear(self, p: u64, n: f64) -> f64 {
        (p.saturating_sub(1)) as f64 * self.hop(n)
    }

    pub fn binomial(self, p: u64, n: f64) -> f64 {
        f64::from(binomial_rounds(p)) * self.hop(n)
    }

    /// A chain 0 → 1 → … → P−1 that cuts the message into k segments and
    /// passes each on as soon as it has it: P − 2 + k steps of one segment
    /// each. The best whole k and its time.
    pub fn chain(self, p: u64, n: f64) -> (u64, f64) {
        if p < 2 {
            return (1, 0.0);
        }
        let time = |k: u64| (p + k - 2) as f64 * (self.alpha + n / k as f64 / (self.gbps * 1000.0));
        let best = ((p - 2) as f64 * n / (self.gbps * 1000.0) / self.alpha).sqrt();
        let most = (n as u64).max(1);
        let a = (best.floor() as u64).clamp(1, most);
        let b = (best.ceil() as u64).clamp(1, most);
        if time(a) <= time(b) {
            (a, time(a))
        } else {
            (b, time(b))
        }
    }
}

/// The network of the lesson's calculation: 2 µs and 10 GB/s.
const NET: Net = Net {
    alpha: 2.0,
    gbps: 10.0,
};

/// One mebibyte.
const MIB: f64 = 1_048_576.0;

fn collectives() -> Lesson {
    let r13 = binomial_rounds(13);
    let r1000 = binomial_rounds(1000);
    let tenfold = tenfold_p();
    let bin64 = NET.binomial(64, MIB);
    let lin64 = NET.linear(64, MIB);
    let (k64, chain64) = NET.chain(64, MIB);
    let small_bin = NET.binomial(64, 8.0);
    let (_, small_chain) = NET.chain(64, 8.0);
    let (counts7, displs7) = block(1000, 7);
    let big = ReduceRun::new(Op::Sum, [10, 0, 0, 0, 0, 0, 0, 0]);
    let tenths = ReduceRun::new(Op::Sum, [7, 8, 9, 7, 8, 9, 7, 8]);
    Lesson::new("parallel", "collectives", "Collectives: broadcast, reduce, scatter, gather", 25)
    .summary("Use MPI's collective operations with their signatures from the standard, derive why a broadcast down a binomial tree takes log2 P rounds, say what the standard does and does not promise about a reduction's order, and work out counts, displacements and the time of a collective under a model.")
    .text(
        r#"
*Message passing: ranks, sends, receives* gave you ranks that share nothing, a send that must meet a receive, and the price of one message, t = α + β·n. With those alone you could write any parallel program. But some patterns come back in almost every one: rank 0 has a parameter everyone needs; every rank has a partial sum and somebody needs the total; one array must be cut into pieces, one for each rank, and later put back together.

MPI gives each of these a function of its own, a **collective operation**: a call that every rank of a communicator makes, each with its own part of the arguments, and that does the whole pattern between them. The last lesson read MPI 4.1; this one reads **MPI 5.0**, approved on 5 June 2025 and now the current version on mpi-forum.org, and its section numbers are those of the HTML version on mpi-forum.org, which counts the acknowledgements as chapter 1, so every chapter is one higher there than in the PDF: "Collective Communication" is chapter 7 in the HTML and chapter 6 in the PDF. In its words, collective communication "involves a group or groups of MPI processes", and the group is the communicator's: `MPI_COMM_WORLD` for all of them.

Two rules follow from "every rank calls it". A rank that skips the call leaves the others waiting for its part. And the calls must come in the same order everywhere: section 7.14 says "Collective operations must be executed in the same order at all members of the communication group."
"#,
    )
    .text(
        r#"
The operations, with who holds what before and after, for three ranks (A, B, C are blocks of data, a, b, c values):

```
             before                         after
Bcast        r0: A    r1: -    r2: -        r0: A      r1: A      r2: A
Scatter      r0: A B C                      r0: A      r1: B      r2: C
Gather       r0: A    r1: B    r2: C        r0: A B C
Allgather    r0: A    r1: B    r2: C        all: A B C
Reduce       r0: a    r1: b    r2: c        r0: a+b+c
Allreduce    r0: a    r1: b    r2: c        all: a+b+c
Alltoall     r0: A0 A1 A2   r1: B0 B1 B2    r0: A0 B0 C0   r1: A1 B1 C1
Barrier      nothing moves; no rank leaves until all have arrived
```

Their C bindings, as MPI 5.0 gives them (7.3 to 7.9):

```c
int MPI_Barrier(MPI_Comm comm);
int MPI_Bcast(void *buffer, int count, MPI_Datatype datatype, int root, MPI_Comm comm);
int MPI_Gather(const void *sendbuf, int sendcount, MPI_Datatype sendtype, void *recvbuf,
               int recvcount, MPI_Datatype recvtype, int root, MPI_Comm comm);
int MPI_Scatter(const void *sendbuf, int sendcount, MPI_Datatype sendtype, void *recvbuf,
                int recvcount, MPI_Datatype recvtype, int root, MPI_Comm comm);
int MPI_Allgather(const void *sendbuf, int sendcount, MPI_Datatype sendtype, void *recvbuf,
                  int recvcount, MPI_Datatype recvtype, MPI_Comm comm);
int MPI_Alltoall(const void *sendbuf, int sendcount, MPI_Datatype sendtype,
                 void *recvbuf, int recvcount, MPI_Datatype recvtype, MPI_Comm comm);
int MPI_Reduce(const void *sendbuf, void *recvbuf, int count, MPI_Datatype datatype,
               MPI_Op op, int root, MPI_Comm comm);
int MPI_Allreduce(const void *sendbuf, void *recvbuf, int count, MPI_Datatype datatype,
                  MPI_Op op, MPI_Comm comm);
```

Every one that takes a count also has a `_c` twin taking `MPI_Count` counts, for more than 2³¹ − 1 elements. `MPI_Bcast` has one buffer: the root's is read, everyone else's written. Gather's messages are "concatenated in rank order" at the root. `MPI_Alltoall` is the one to remember for later: "The j-th block sent from MPI process i is received by MPI process j and is placed in the i-th block of recvbuf." That is a shuffle.
"#,
    )
    .choice(
        "mixed",
        "A program broadcasts a parameter this way: rank 0 calls `MPI_Bcast(&n, 1, MPI_LONG, 0, MPI_COMM_WORLD)`, and every other rank calls `MPI_Recv(&n, 1, MPI_LONG, 0, MPI_ANY_TAG, MPI_COMM_WORLD, &st)`. A broadcast sends messages from the root, and the receives accept any tag from rank 0. What does the standard say happens?",
        &[
            "It works: the receives match the messages the broadcast sends, since the source and the communicator agree and any tag is accepted.",
            "It is wrong: every rank must call MPI_Bcast. The standard guarantees that messages sent for a collective are not confused with point-to-point ones, so the receives never match them and wait for ever.",
            "It works on one rank count and hangs on another, depending on whether the implementation uses a tree.",
            "It works, but slowly: the broadcast falls back to a linear loop of sends because the others are not in the collective.",
        ],
        1,
        "Section 7.1 of MPI 5.0: collective calls \"may use the same communicators as point-to-point communication\", and \"MPI guarantees that messages generated on behalf of collective communication calls will not be confused\" with point-to-point ones. Section 7.14 puts it on the implementer: \"It is the implementor's responsibility to ensure that point-to-point messages are not confused with collective messages.\"\n\nSo the receives can never be satisfied, and the program hangs on the other ranks. What rank 0 does is not even fixed: a broadcast \"may, or may not, have the effect of synchronizing\" (7.1), so it may return at once or wait. The first answer is the tempting one, because it reasons from the matching rules of the last lesson. Collectives do not take part in that matching at all; the non-overtaking order of point-to-point holds among sends and receives, and collectives are a separate stream in which order is kept by every rank calling them in the same order.",
    )
    .hint("Can a message that a collective sends ever be taken by a point-to-point receive? Look at what 7.1 guarantees.")
    .text(
        r#"
**Why a function and not a loop.** The broadcast you could write with the last lesson's sends is a loop on the root: send to rank 1, then to rank 2, and on, P − 1 sends one after another. Each costs α + β·n at the root's network port, so the last rank has the value after P − 1 message times, while the others sit idle once they have it.

The better shape puts the ranks that already have the value to work. In round 1 the root sends to rank 1: two ranks hold it. In round 2 both send, 0 to 2 and 1 to 3: four. In round 3 all four send, to 4, 5, 6 and 7: eight. **The holders double every round.** After k rounds 2ᵏ ranks hold the value, so all P hold it after the first k with 2ᵏ ≥ P:

rounds = ⌈log₂ P⌉

The pattern is a **binomial tree**: in round k, rank r < 2ᵏ⁻¹ sends to rank r + 2ᵏ⁻¹, so rank r receives in the round one more than the place of its highest set bit (rank 5 = 101₂ in round 3). A **reduction** runs the same tree upwards: in round 1 every odd rank sends its value to the even rank below it, which combines the two; in round 2 the ranks 2 mod 4 send to the multiples of 4; after ⌈log₂ P⌉ rounds rank 0 holds the combination of all.

Before you play the figure: how many rounds does the tree need for 13 ranks, and what happens in the last round?
"#,
    )
    .figure(
        fig("coll-tree"),
        "A broadcast from rank 0, in rounds: in one round each rank sends at most one message and receives at most one, so the linear root sends to one rank a round. Rows are ranks, columns rounds; a filled cell holds the value after that round, and the number in it is the rank it came from. Choose P and the algorithm, then press Next round.",
    )
    .goal(
        "thirteen",
        "Broadcast to 13 ranks in the fewest rounds there are, and step it until every rank holds the value.",
        fig("coll-tree"),
        "alg=binomial&p=13&done=1",
        &format!(
            "{r13} rounds, against 12 for the linear loop. After round 3 eight ranks hold the value; the fourth round needs only 5 of them, which send to ranks 8 to 12, and ranks 5, 6 and 7 have nothing to do. That is the ceiling in ⌈log₂ 13⌉ = {r13}: a last round that is not full still costs a whole round.\n\nNo shape can do better when a rank sends one message a round: the number of holders can at most double each round, so k rounds reach at most 2ᵏ ranks, and 2³ = 8 < 13."
        ),
    )
    .hint("Choose the binomial algorithm, set P to 13 and press Next round until the readout says everyone holds it.")
    .number(
        "rounds",
        "How many rounds does a binomial broadcast need to reach 1 000 ranks?",
        f64::from(r1000),
        "rounds",
        &format!(
            "{r1000}: 2⁹ = 512 < 1 000 ≤ 1 024 = 2¹⁰. The linear loop needs 999. Doubling the ranks adds one round to the tree and doubles the loop: at 2 000 ranks it is 11 against 1 999. In the hundreds of ranks, the tree is tens of times faster."
        ),
    )
    .hint("Find the first power of 2 that is at least 1 000.")
    .number(
        "messages",
        "And how many messages does that binomial broadcast to 1 000 ranks send in total, over all its rounds?",
        999.0,
        "messages",
        "999, exactly as many as the linear loop. Every rank except the root must receive the value once, and in a tree each rank receives exactly once: P − 1 messages, whatever the shape.\n\nSo the tree does not send less; it sends **at the same time**. The loop puts all 999 messages on the root's port one after the other; the tree spreads them over many senders, and its busiest rank, the root, sends only 10. That is the general lesson of collectives: the bytes on the wire are the same, and the time depends on how many links carry them at once. A shape can only win on the time, and the time model comes later in this lesson.",
    )
    .text(
        &format!(
            r#"
**Run here.** The two broadcasts and the matching reductions, with 8 threads in std Rust standing in for 8 ranks. Each pair of ranks has a channel of its own (`std::sync::mpsc`, as in *Threads, locks and channels*), so a rank receives from a named source, as `MPI_Recv` does, and every message carries its round:

```rust
/// Binomial broadcast from rank 0: in round k every rank r < 2^(k-1) that
/// holds the value sends it to r + 2^(k-1).
fn bcast_binomial(e: &Ends, value: f64) -> Seen {{
    let (round, source, value) = if e.rank == 0 {{
        (0, 0, value)
    }} else {{
        let high = 1 << (usize::BITS - 1 - e.rank.leading_zeros());
        let m = e.recv(e.rank - high);
        (m.round, e.rank - high, m.value)
    }};
    let mut sent = 0;
    let mut k = round;
    while e.rank + (1 << k) < P {{
        e.send(e.rank + (1 << k), k + 1, value);
        sent += 1;
        k += 1;
    }}
    Seen {{ round, source, value, sent }}
}}

/// Binomial reduction to rank 0: in round k a rank whose lowest set bit is
/// bit k-1 sends its partial sum to the rank 2^(k-1) below it, which adds
/// it on the right, so the operands stay in rank order.
fn reduce_binomial(e: &Ends, mine: f64) -> Seen {{
    let mut partial = mine;
    let mut k = 0;
    while (1 << k) < P {{
        let bit = 1 << k;
        if e.rank & bit != 0 {{
            e.send(e.rank - bit, k + 1, partial);
            return Seen {{ round: k + 1, source: e.rank, value: partial, sent: 1 }};
        }}
        if e.rank + bit < P {{
            let m = e.recv(e.rank + bit);
            partial += m.value;
        }}
        k += 1;
    }}
    Seen {{ round: k, source: 0, value: partial, sent: 0 }}
}}
```

The whole program (with the linear versions and the wiring of 64 channels) is 169 lines. Built with `rustc -O --edition 2024` (1.99.1) and run on the server, its output, which was the same on three runs:

```
{TREE_RUN}
```

The rounds are the logical rounds of the algorithm, carried in the messages, not times: on two shared cores eight threads do not run at once. What the output shows is the structure: the tree reaches everyone in 3 rounds with 7 messages, the loop in 7 rounds with the same 7 messages, and the reduction combines in rounds 1, 2 and 3. And look at the last numbers: the same eight doubles, 0.1 to 0.8, with their operands in the same rank order, give 3.6 grouped as a tree and 3.5999999999999996 added one after another. Both reductions are correct; they are different calculations.
"#
        ),
    )
    .text(
        r#"
**Reductions.** `MPI_Reduce` combines the `count` elements of every rank's `sendbuf` element by element with `op` and leaves the result at `root`; `MPI_Allreduce` leaves it at every rank. Among the predefined operators (7.9.2): `MPI_SUM`, `MPI_PROD`, `MPI_MAX`, `MPI_MIN`, the logical and bitwise ones, and `MPI_MINLOC` and `MPI_MAXLOC`, which work on pairs (a value and an index, with types such as `MPI_DOUBLE_INT`) and find the smallest value together with its index: "a lexicographic minimum", with ties "resolved according to the second component", so the smallest index wins. Your own operator is a function made into an `MPI_Op`:

```c
typedef void MPI_User_function(void *invec, void *inoutvec, int *len, MPI_Datatype *datatype);
int MPI_Op_create(MPI_User_function *user_fn, int commute, MPI_Op *op);
```

What the standard promises about the order, in 7.9.1: "The operation op is always assumed to be associative. All predefined operations are also assumed to be commutative." Your operator may be associative but not commutative, and you say which with `commute`; if it is not commutative, 7.9.5 fixes the operands "in ascending, process rank order, beginning with MPI process with rank 0". And 7.9.1 again: "The "canonical" evaluation order of a reduction is determined by the ranks of the MPI processes in the group. However, the implementation can take advantage of associativity, or associativity and commutativity in order to change the order of evaluation. This may change the result of the reduction for operations that are not strictly associative and commutative, such as floating point addition."

So the standard allows any grouping, and floating-point addition, as *Data parallelism with Rayon and OpenMP* showed, gives other bits for another grouping. All it adds is advice to implementers: "It is strongly recommended that MPI_REDUCE be implemented so that the same result be obtained whenever the function is applied on the same arguments, appearing in the same order. Note that this may prevent optimizations that take advantage of the physical location of ranks."
"#,
    )
    .figure(
        fig("coll-reduce"),
        "Eight ranks reduce their values to rank 0, linearly (rank 0 adds rank 1's value, then rank 2's, and on: the order of a loop) or up the binomial tree. Press a rank's value to change it; choose the operator; press Next round to see who holds which partial result. Below, the results of both shapes, in full, side by side.",
    )
    .goal(
        "differ",
        "Find values for which the linear sum and the tree sum are not the same number.",
        fig("coll-reduce"),
        "op=sum&differ=1",
        &format!(
            "One way: 1e16 on rank 0 and 1 on every other rank. The exact sum is 10 000 000 000 000 007. The doubles near 10¹⁶ are 2 apart, so 1e16 + 1 lies halfway between two of them and rounds to the even one, 1e16: the linear sum loses each 1 in turn and ends at {:?}. The tree first adds the 1s among themselves, (1 + 1) + (1 + 1) = 4, which are exact, and loses only the first: {:?}.\n\nWith small values both shapes are exact and agree, which is why the start does not differ. The maximum and MINLOC never differ: taking the larger of two doubles rounds nothing, so they are truly associative, and MINLOC's tie rule makes it give the same pair for any grouping. With tenths, which no double holds exactly, the shapes can disagree in the last bit: with 0.1, 0.2, 0.3, 0.1, 0.2, 0.3, 0.1, 0.2 the model gives {:?} linearly and {:?} by the tree.",
            big.linear.v, big.tree.v, tenths.linear.v, tenths.tree.v,
        ),
    )
    .hint("Large and small together: put 1e16 on one rank and small numbers on the others.")
    .multi(
        "promise",
        "Which of these does MPI 5.0 guarantee? Choose all that hold.",
        &[
            "`MPI_Allreduce` with `MPI_SUM` on doubles leaves the same bits on every rank of the call.",
            "`MPI_Reduce` with `MPI_SUM` on doubles gives the same bits on 64 ranks as on 128 ranks for the same data.",
            "Two runs of `MPI_Reduce` with the same data, ranks and placement give the same bits.",
            "A user operator created with `commute = 0` is applied to its operands in ascending rank order.",
        ],
        &[0, 3],
        "The first holds: 7.9.6 says \"MPI requires that all MPI processes from the same group participating in these operations receive identical results.\" An `MPI_Allreduce` cannot leave rank 3 with one rounding and rank 7 with another, which matters when each uses the result to decide whether to stop iterating.\n\nThe fourth holds: with `commute` false the order of the operands is fixed to ascending rank order. The grouping may still change, since associativity is assumed, which is what a tree uses.\n\nThe second is not promised: with another rank count the data is in other partial sums, and the implementation may choose another algorithm, so another grouping. The third is the tempting one. It is only the advice to implementers, \"strongly recommended\", not a requirement, and it is about the same arguments in the same order; a library that chooses its algorithm by measurements or by where the ranks sit need not keep to it. If you need the same bits, reduce in a fixed order you control, as *Data parallelism with Rayon and OpenMP* did for threads.",
    )
    .hint("Two of the four are written in the standard as requirements; one of the others is only advice.")
    .text(
        &format!(
            r#"
**Which algorithm the library picks.** The binomial tree is one shape among several, and none is best for everything:

- **linear** (the loop), **chain** (each rank passes it on to the next), **pipeline** (a chain that cuts the message into segments, so that every link is busy at once), **binary tree**, **binomial tree**, **k-nomial tree** (each holder sends to k − 1 others a round, so the holders multiply by k);
- for long messages, **scatter then allgather**: the root scatters P pieces and everyone gathers them, so no link carries the whole message more than about twice; the allgather can go round a **ring**;
- for an all-reduce, **recursive doubling** (pairs exchange and combine, at distance 1, 2, 4, …), the **ring** (each rank passes a piece to its neighbour P − 1 times to reduce, then P − 1 times more to share the results) and **Rabenseifner**'s (a reduce-scatter, then an allgather).

The course "Distributed training" comes back to the all-reduce over a ring against a tree, because that is how the gradients of data-parallel training are summed; here only the names.

The library chooses among them by the message size and the number of ranks. In **Open MPI 5.0.10**, on one machine, the component `coll/tuned` does it (across nodes `coll/han`, which has a higher priority in the source, first splits the call into steps inside and between nodes); the documentation of `coll/tuned` (section 11.10, "Tuning Collectives") says "Fixed decision is the default": a decision tree with "baked in comm and message size thresholds derived by measuring performance on existing clusters". It lists nine algorithms for a broadcast, from `basic_linear` and `chain` to `binomial`, `knomial` and `scatter_allgather_ring`. The tree itself is `ompi_coll_tuned_bcast_intra_dec_fixed` in `coll_tuned_decision_fixed.c`; for 8 to 15 ranks at the tag v5.0.10 it picks, by the message's bytes: under 8, knomial; under 64, binary tree; under 4 096, knomial; under 16 384, binary tree; under 32 768, binomial; from there on, `basic_linear`. That last choice is not what a model of one message at a time predicts, which is a reason to treat any model, including the next figure's, as a guide to measure against. You can force one algorithm, which the source's description of the parameter says is "Only relevant if coll_tuned_use_dynamic_rules is true":

```
mpirun --mca coll_tuned_use_dynamic_rules 1 --mca coll_tuned_bcast_algorithm 6 -n 8 ./sum
```

(6 is `binomial` in that list). MPICH chooses by rules of its own; read its documentation at your release before trusting either.

The figure prices three shapes with the last lesson's model. Linear: (P − 1)(α + β·n). Binomial: ⌈log₂ P⌉(α + β·n). A pipelined chain of k segments: the first segment needs P − 1 steps to reach the end, and the other k − 1 follow one step behind each other, so (P − 2 + k)(α + β·n/k), with the best k. At P = 64 and 8 bytes, with α = 2 µs, the tree takes {} µs and the best chain {} µs.
"#,
            tidy(small_bin, 1),
            tidy(small_chain, 1),
        ),
    )
    .figure(
        fig("coll-time"),
        "A model, not a measurement: the time of a broadcast against P (both scales logarithmic) for the latency α and bandwidth 1/β you set, with every rank sending one message at a time and able to send and receive at once. The marker is at the P of the slider; the readout gives the three times there.",
    )
    .goal(
        "tenfold",
        "Find the smallest number of ranks P at which the binomial tree is at least ten times faster than the linear loop, and set it.",
        fig("coll-time"),
        "tenfold=1",
        &format!(
            "P = {tenfold}. The ratio is (P − 1) ÷ ⌈log₂ P⌉, and α, β and the size cancel out of it, so moving the other sliders changes nothing. For 33 to 64 ranks the tree needs 6 rounds, so the loop needs 60 rounds or more, P − 1 ≥ 60. Up to 32 ranks the ratio is at most 31 ÷ 5 = 6.2.\n\nThe pipelined chain is the one that depends on the size: it is slow for small messages, where each of its P − 2 + k steps pays α, and fast for large ones, where it keeps every link busy."
        ),
    )
    .hint("The ratio is (P − 1) ÷ ⌈log₂ P⌉. Try P just above 32, and move up.")
    .about(
        "bcast",
        "With the model: α = 2 µs, a bandwidth of 10 GB/s (10⁹ bytes a second, so β = 0.1 ns a byte), a message of 1 MiB (1 048 576 bytes) and P = 64. How long does a binomial broadcast take, in µs?",
        bin64,
        1.0,
        "µs",
        &format!(
            "One message: 2 + 1 048 576 × 0.0001 = 2 + 104.86 = 106.86 µs. ⌈log₂ 64⌉ = 6 rounds: {} µs. The loop takes 63 rounds, {} µs.\n\nFor this size the pipelined chain beats the tree: with k = {k64} segments of about 18 KiB, {} steps of {} µs each give {} µs. The tree sends the whole MiB 6 times one after another; the chain moves it about once, plus the time for the pipe to fill. That is why libraries switch shape with size, and why a single formula for \"the cost of a broadcast\" does not exist.",
            tidy(bin64, 1),
            tidy(lin64, 1),
            64 + k64 - 2,
            tidy(NET.hop(MIB / k64 as f64), 2),
            tidy(chain64, 1),
        ),
    )
    .hint("Price one message, α + β·n, then multiply by the rounds.")
    .text(
        r#"
**Scatter and gather, and their `v` variants.** `MPI_Scatter` cuts the root's buffer into P equal pieces of `sendcount` elements and sends piece i to rank i ("the i-th segment is sent to the i-th MPI process in the group"); `MPI_Gather` is the reverse. When n does not divide by P, or the pieces should differ, the `v` variants take an array of counts and one of **displacements**, where each rank's piece starts, in elements from the start of the buffer:

```c
int MPI_Scatterv(const void *sendbuf, const int sendcounts[], const int displs[],
                 MPI_Datatype sendtype, void *recvbuf, int recvcount,
                 MPI_Datatype recvtype, int root, MPI_Comm comm);
int MPI_Gatherv(const void *sendbuf, int sendcount, MPI_Datatype sendtype, void *recvbuf,
                const int recvcounts[], const int displs[], MPI_Datatype recvtype,
                int root, MPI_Comm comm);
```

The arrays matter only at the root; each rank gives its own count as `recvcount` (or `sendcount`). The pieces need not tile the buffer: a gap is allowed and simply not sent. Overlaps are the other way round, and the two calls differ. For a scatter, 7.6 says "The specification of counts, types, and displacements should not cause any location on the root to be read more than once", and calls the rule "not needed", kept for symmetry. For a gather, 7.5 says it "should not cause any location on the root to be written more than once. Such a call is erroneous": two ranks would write the same place, in an order nobody fixed.

The usual way to cut n elements over P ranks: everyone gets ⌊n ÷ P⌋, and the first n mod P ranks get one more, so the counts never differ by more than 1. Each displacement is the sum of the counts before it.
"#,
    )
    .figure(
        fig("coll-scatter"),
        "The root's buffer of 10 elements and the piece of each of 4 ranks, from the counts and displacements you set: choose a rank, then move its count and displacement. A cell read by two ranks is marked twice, one read by none is marked as a gap. Switch to Gatherv to see the same arrays used for writing.",
    )
    .goal(
        "even",
        "Set the counts and displacements of the usual split of 10 elements over 4 ranks, every element sent exactly once.",
        fig("coll-scatter"),
        "counts=3,3,2,2&displs=0,3,6,8",
        "10 = 4 × 2 + 2, so every rank gets 2 and the first 2 ranks one more: counts 3, 3, 2, 2, and displacements 0, 3, 6, 8, each the sum of the counts before it.\n\nThe start had 2, 2, 2, 2 at 0, 2, 4, 6: legal, but elements 8 and 9 were never sent. Giving the extras to the last ranks (2, 2, 3, 3) would work too; the usual rule gives them to the first. When the ranks are not equally fast, cut in proportion to speed: with speeds 1, 1, 1, 2 the 10 elements become 2, 2, 2, 4, so that all finish at the same time, 2 units, instead of the slow ranks setting the pace.",
    )
    .hint("Two ranks get 3 and two get 2. A displacement is where the previous piece ended.")
    .text(
        r#"
**A whole program.** The usual shape: rank 0 reads the input, broadcasts the parameters, scatters the data; every rank computes on its piece; a reduction or a gather brings the results back. A sum of 1/i over 1 000 numbers, written from the bindings above; there is no MPI on the course's server, so it has not been run, only type-checked against those bindings:

```c
#include <mpi.h>
#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    MPI_Init(&argc, &argv);
    int rank, size;
    MPI_Comm_rank(MPI_COMM_WORLD, &rank);
    MPI_Comm_size(MPI_COMM_WORLD, &size);

    long n = 0;
    double *all = NULL;
    if (rank == 0) { /* rank 0 reads the input */
        n = 1000;
        all = malloc(n * sizeof(double));
        for (long i = 0; i < n; i++) all[i] = 1.0 / (i + 1);
    }
    MPI_Bcast(&n, 1, MPI_LONG, 0, MPI_COMM_WORLD); /* the parameters */

    int *counts = malloc(size * sizeof(int));
    int *displs = malloc(size * sizeof(int));
    for (int r = 0, at = 0; r < size; r++) {
        counts[r] = n / size + (r < n % size);
        displs[r] = at;
        at += counts[r];
    }
    double *mine = malloc(counts[rank] * sizeof(double));
    MPI_Scatterv(all, counts, displs, MPI_DOUBLE,
                 mine, counts[rank], MPI_DOUBLE, 0, MPI_COMM_WORLD);

    double part = 0.0; /* everyone computes */
    for (int i = 0; i < counts[rank]; i++) part += mine[i];

    double total = 0.0;
    MPI_Reduce(&part, &total, 1, MPI_DOUBLE, MPI_SUM, 0, MPI_COMM_WORLD);
    if (rank == 0) printf("sum of 1/i for i = 1..%ld: %.17g on %d ranks\n", n, total, size);

    free(mine);
    free(counts);
    free(displs);
    free(all);
    MPI_Finalize();
    return 0;
}
```

On your laptop, with Open MPI: on Debian or Ubuntu `sudo apt install openmpi-bin libopenmpi-dev`; on Fedora `sudo dnf install openmpi openmpi-devel`, then `module load mpi/openmpi-$(uname -m)`; on macOS `brew install open-mpi`. Then `mpicc -O2 sum.c -o sum` and `mpirun -n 4 ./sum`. Run it with `-n 4` and `-n 7` and compare the last digits.

Every rank computes its counts and displacements itself from n and P, so the arrays never travel. And note what rank 0 does: it holds all n numbers and sends them all. At 1 000 that is nothing; with a 200 GB input it is a rank that needs 200 GB of memory and the time to read and send them while P − 1 ranks wait: the serial fraction of *Amdahl, Gustafson and the algebra of scaling*, put there by the program's shape. Real codes let every rank read its own part of a file, with **MPI-IO** (the standard's chapter on I/O) or a library on top of it.
"#,
    )
    .number(
        "displ",
        "The program runs on 7 ranks with n = 1 000. Which displacement does rank 6, the last, get?",
        f64::from(displs7[6]),
        "elements",
        &format!(
            "1 000 = 7 × 142 + 6, so ranks 0 to 5 get 143 and rank 6 gets 142 (6 × 143 + 142 = 1 000). The displacement of rank 6 is the sum of the counts before it: 6 × 143 = {}.\n\nThe tempting answer is 6 × 142 = 852, the displacement if every piece had ⌊n ÷ P⌋; it would make the pieces overlap by six elements. A quick check for any split: the last displacement plus the last count must equal n, {} + {} = 1 000.",
            displs7[6], displs7[6], counts7[6],
        ),
    )
    .hint("First the counts: how many ranks get ⌊1 000 ÷ 7⌋ + 1?")
    .text(
        r#"
**More you will meet.** Every blocking collective has a **non-blocking** twin that starts it and returns a request, to be completed later with `MPI_Wait`, so that computing can overlap the communication (7.12):

```c
int MPI_Ibcast(void *buffer, int count, MPI_Datatype datatype, int root, MPI_Comm comm,
               MPI_Request *request);
```

They follow the same rule of order: all ranks start the same collectives in the same order. MPI 5.0 also has persistent ones (`MPI_Bcast_init`), set up once and started many times.

**The same shapes in what you know.** Scatter, compute on each piece, gather or reduce: that is map and reduce, the stage of *Partitions, tasks and stages* with its tasks and the driver collecting their results. Spark's `treeAggregate` is a reduction tree: in PySpark 4.3.0 `treeAggregate(zeroValue, seqOp, combOp, depth=2)` "Aggregates the elements of this RDD in a multi-level tree pattern", so that the driver does not receive one partial from every partition at once. And the shuffle of *The shuffle: where the network and the disk enter*, where every map task has a block for every reduce task, is `MPI_Alltoall` (with blocks of different sizes, `MPI_Alltoallv`).
"#,
    )
    .text(
        r#"
**What you can do now**

- Say who holds what before and after each collective, and write its call from the standard's C binding.
- Derive why a binomial broadcast or reduction takes ⌈log₂ P⌉ rounds and still sends P − 1 messages.
- Say what MPI guarantees about a reduction's order (associative always, commutative by declaration, identical results across an all-reduce) and what it only advises.
- Price a broadcast as rounds × (α + β·n), and say why the library changes shape with the message size.
- Compute the counts and displacements of `MPI_Scatterv` for n over P, and say what a gap and an overlap do.
- Recognise rank 0 reading everything as a serial fraction, and a shuffle as an all-to-all.

Next: Domain decomposition and halo exchange, cutting a grid into pieces that talk only at their edges.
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

/// `value` to at most `places` decimals, with no trailing zeros.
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

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Numbers joined by commas, as a goal names a list.
fn listed(values: &[u32]) -> String {
    values
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

// A broadcast in rounds.

/// The largest P of the first figure.
const TREE_MAX: u32 = 16;

/// A broadcast from rank 0 among P ranks, stepped one round at a time.
#[derive(Clone, Debug)]
pub struct Tree {
    p: u32,
    binomial: bool,
    round: u32,
}

impl Tree {
    /// `p` (2 to 16) and `alg` (`linear` or `binomial`).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            p: stop(spec.number("p", 8.0), 2, TREE_MAX),
            binomial: spec.text("alg", "linear") == "binomial",
            round: 0,
        }
    }

    /// The rounds the whole broadcast takes.
    fn rounds(&self) -> u32 {
        if self.binomial {
            binomial_rounds(u64::from(self.p))
        } else {
            self.p - 1
        }
    }

    /// The round in which `r` receives, and from whom.
    fn arrives(&self, r: u32) -> (u32, u32) {
        if r == 0 {
            (0, 0)
        } else if self.binomial {
            let round = binomial_round(r);
            (round, r - (1 << (round - 1)))
        } else {
            (r, 0)
        }
    }

    /// The ranks holding the value after the current round.
    fn holders(&self) -> u32 {
        (0..self.p)
            .filter(|&r| self.arrives(r).0 <= self.round)
            .count() as u32
    }

    /// The messages sent up to the current round.
    fn sent(&self) -> u32 {
        self.holders() - 1
    }

    /// The messages sent in round `k`.
    fn in_round(&self, k: u32) -> u32 {
        (1..self.p).filter(|&r| self.arrives(r).0 == k).count() as u32
    }

    fn done(&self) -> bool {
        self.round >= self.rounds()
    }

    fn name(&self) -> &'static str {
        if self.binomial { "binomial" } else { "linear" }
    }
}

impl Figure for Tree {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let rounds = self.rounds();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} broadcast, P = {}: round {} of {}",
                if self.binomial { "Binomial" } else { "Linear" },
                self.p,
                self.round,
                rounds
            ),
        );
        svg.text(
            (8.0, 30.0),
            "lf-small",
            &format!(
                "{} of {} hold the value; {} sent",
                self.holders(),
                self.p,
                counted(self.sent() as usize, "message", "messages")
            ),
        );
        let (left, top) = (56.0, 58.0);
        let col = ((392.0 - left) / f64::from(rounds.max(1))).min(48.0);
        let row = ((300.0 - top) / f64::from(self.p)).min(22.0);
        for k in 1..=rounds {
            let x = left + col * f64::from(k - 1);
            let class = if k == self.round {
                "lf-mid lf-small lf-bold"
            } else {
                "lf-mid lf-small lf-muted"
            };
            if col >= 20.0 || k % 2 == 1 {
                svg.text((x + col / 2.0, top - 6.0), class, &k.to_string());
            }
        }
        svg.text((8.0, top - 6.0), "lf-small lf-muted", "round");
        for r in 0..self.p {
            let y = top + row * f64::from(r);
            svg.text(
                (left - 6.0, y + row / 2.0 + 4.0),
                "lf-end lf-small",
                &format!("rank {r}"),
            );
            let (at, from) = self.arrives(r);
            for k in 1..=rounds {
                let x = left + col * f64::from(k - 1);
                let cell = (x + 1.0, y + 1.0, col - 2.0, row - 2.0);
                if k > self.round || k < at {
                    svg.rect(cell, 2.0, "lf-soft");
                } else if k == at {
                    svg.rect(cell, 2.0, "lf-fill-accent");
                    if row >= 12.0 {
                        svg.text(
                            (x + col / 2.0, y + row / 2.0 + 4.0),
                            "lf-mid lf-small",
                            &from.to_string(),
                        );
                    }
                } else {
                    svg.rect(cell, 2.0, "lf-on");
                }
            }
        }
        let note = if self.round == 0 {
            "Only rank 0 holds the value. Press Next round.".to_owned()
        } else if self.done() {
            format!(
                "Done: every rank holds it after {}.",
                counted(rounds as usize, "round", "rounds")
            )
        } else {
            format!(
                "Round {}: {} at once.",
                self.round,
                counted(self.in_round(self.round) as usize, "message", "messages")
            )
        };
        svg.text((8.0, 314.0), "lf-small", &note);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p",
                "Ranks P",
                (2.0, f64::from(TREE_MAX), 1.0),
                f64::from(self.p),
                self.p.to_string(),
            ),
            pick(
                "alg",
                "Algorithm",
                &["Linear", "Binomial"],
                usize::from(self.binomial),
            ),
            button("step", "Next round", !self.done()),
            button("reset", "Start again", self.round > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("p") {
            self.p = stop(v, 2, TREE_MAX);
            self.round = 0;
        }
        if let Some(o) = action.picked("alg") {
            self.binomial = o == 1;
            self.round = 0;
        }
        match action.pressed() {
            Some("step") if !self.done() => self.round += 1,
            Some("reset") => self.round = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "A {} broadcast to {} ranks after round {} of {}: {} of them hold the value and {} been sent.",
            self.name(),
            self.p,
            self.round,
            self.rounds(),
            self.holders(),
            if self.sent() == 1 {
                "1 message has".to_owned()
            } else {
                format!("{} messages have", self.sent())
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "alg" => want == self.name(),
            "p" => is(want, f64::from(self.p)),
            "done" => flag(want, self.done()),
            "round" => is(want, f64::from(self.round)),
            _ => false,
        })
    }
}

// A reduction, linear or up the tree.

/// The values a rank can be given, in the order a press steps through.
const VALUES: [f64; 12] = [
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 9.0, 0.1, 0.2, 0.3, 1e16, -1e16,
];

/// Where each rank starts in `VALUES`: 3, 1, 4, 1, 5, 9, 2, 6.
const START: [usize; 8] = [2, 0, 3, 0, 4, 6, 1, 5];

/// The ranks of the reduction.
const RANKS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Sum,
    Max,
    Minloc,
}

impl Op {
    const ALL: [Op; 3] = [Op::Sum, Op::Max, Op::Minloc];

    fn key(self) -> &'static str {
        match self {
            Op::Sum => "sum",
            Op::Max => "max",
            Op::Minloc => "minloc",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Op::Sum => "MPI_SUM",
            Op::Max => "MPI_MAX",
            Op::Minloc => "MPI_MINLOC",
        }
    }
}

/// A partial result: a value, and for MINLOC the rank it came from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Val {
    v: f64,
    at: usize,
}

fn combine(op: Op, a: Val, b: Val) -> Val {
    match op {
        Op::Sum => Val {
            v: a.v + b.v,
            at: a.at,
        },
        Op::Max => {
            if b.v > a.v {
                b
            } else {
                a
            }
        }
        Op::Minloc => {
            if b.v < a.v || (b.v == a.v && b.at < a.at) {
                b
            } else {
                a
            }
        }
    }
}

/// Who holds which partial after each round: `None` once a rank has sent.
type Held = Vec<[Option<Val>; RANKS]>;

/// The states of a reduction to rank 0, before round 1 and after each.
fn reduce_states(op: Op, values: &[f64; RANKS], tree: bool) -> Held {
    let mut now: [Option<Val>; RANKS] = [None; RANKS];
    for (r, v) in values.iter().enumerate() {
        now[r] = Some(Val { v: *v, at: r });
    }
    let mut states = vec![now];
    if tree {
        let mut bit = 1;
        while bit < RANKS {
            for r in (0..RANKS).filter(|r| r & bit != 0 && r % bit == 0) {
                if let (Some(a), Some(b)) = (now[r - bit], now[r]) {
                    now[r - bit] = Some(combine(op, a, b));
                    now[r] = None;
                }
            }
            states.push(now);
            bit <<= 1;
        }
    } else {
        for r in 1..RANKS {
            if let (Some(a), Some(b)) = (now[0], now[r]) {
                now[0] = Some(combine(op, a, b));
                now[r] = None;
            }
            states.push(now);
        }
    }
    states
}

/// Both shapes run to the end on the same values.
struct ReduceRun {
    linear: Val,
    tree: Val,
}

impl ReduceRun {
    fn new(op: Op, picks: [usize; RANKS]) -> Self {
        let values = picks.map(|i| VALUES[i % VALUES.len()]);
        let end = |tree| {
            reduce_states(op, &values, tree)
                .last()
                .and_then(|s| s[0])
                .unwrap_or(Val { v: 0.0, at: 0 })
        };
        Self {
            linear: end(false),
            tree: end(true),
        }
    }

    fn differ(&self) -> bool {
        self.linear.v.to_bits() != self.tree.v.to_bits() || self.linear.at != self.tree.at
    }
}

/// A value short enough for a cell.
fn short(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e5 || v.abs() < 1e-3) {
        format!("{v:.1e}").replace('-', "−")
    } else {
        tidy(v, 3)
    }
}

/// A value in full: the shortest decimal that reads back as the same double.
fn full(v: f64) -> String {
    format!("{v:?}").replace('-', "−")
}

/// Eight ranks reducing their values to rank 0.
#[derive(Clone, Debug)]
pub struct Reduce {
    picks: [usize; RANKS],
    op: Op,
    tree: bool,
    round: usize,
}

impl Reduce {
    /// `op` (`sum`, `max`, `minloc`) and `shape` (`linear`, `tree`).
    pub fn new(spec: &FigureSpec) -> Self {
        let op = match spec.text("op", "sum") {
            "max" => Op::Max,
            "minloc" => Op::Minloc,
            _ => Op::Sum,
        };
        Self {
            picks: START,
            op,
            tree: spec.text("shape", "linear") == "tree",
            round: 0,
        }
    }

    fn values(&self) -> [f64; RANKS] {
        self.picks.map(|i| VALUES[i % VALUES.len()])
    }

    fn states(&self) -> Held {
        reduce_states(self.op, &self.values(), self.tree)
    }

    fn rounds(&self) -> usize {
        self.states().len() - 1
    }

    fn run(&self) -> ReduceRun {
        ReduceRun::new(self.op, self.picks)
    }

    fn shape(&self) -> &'static str {
        if self.tree { "tree" } else { "linear" }
    }

    fn shown(&self, val: Val) -> String {
        match self.op {
            Op::Minloc => format!("{} at r{}", full(val.v), val.at),
            _ => full(val.v),
        }
    }
}

impl Figure for Reduce {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let states = self.states();
        let rounds = states.len() - 1;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} to rank 0, {}: round {} of {}",
                self.op.label(),
                if self.tree { "binomial tree" } else { "linear" },
                self.round,
                rounds
            ),
        );
        let x = |r: usize| 8.0 + 48.0 * r as f64;
        let minloc = self.op == Op::Minloc;
        // The values, to be pressed.
        for (r, v) in self.values().iter().enumerate() {
            svg.text(
                (x(r) + 22.0, 34.0),
                "lf-mid lf-small lf-muted",
                &format!("rank {r}"),
            );
            let label = format!("Rank {r}: {}, press to change", full(*v));
            let text = short(*v);
            svg.hit(&format!("val:{r}"), &label, |s| {
                s.rect((x(r), 40.0, 44.0, 26.0), 4.0, "lf-bit");
                s.text(
                    (x(r) + 22.0, 57.0),
                    if text.chars().count() > 5 {
                        "lf-mid lf-tiny lf-mono"
                    } else {
                        "lf-mid lf-small lf-mono"
                    },
                    &text,
                );
            });
        }
        // The rounds so far.
        let row = 26.0;
        for k in 1..=self.round.min(rounds) {
            let y = 76.0 + row * (k - 1) as f64;
            for (r, (before, after)) in states[k - 1].iter().zip(&states[k]).enumerate() {
                match (*before, *after) {
                    (Some(_), None) => {
                        let to = if self.tree {
                            r - r.isolate_lowest_one()
                        } else {
                            0
                        };
                        svg.text(
                            (x(r) + 22.0, y + 16.0),
                            "lf-mid lf-tiny lf-muted",
                            &format!("to r{to}"),
                        );
                    }
                    (Some(b), Some(a)) => {
                        let changed = a != b;
                        let class = if changed { "lf-fill-accent" } else { "lf-box" };
                        svg.rect((x(r), y + 2.0, 44.0, row - 4.0), 3.0, class);
                        let text = if minloc {
                            format!("{} r{}", short(a.v), a.at)
                        } else {
                            short(a.v)
                        };
                        let class = if text.chars().count() > 5 {
                            "lf-mid lf-tiny lf-mono"
                        } else {
                            "lf-mid lf-small lf-mono"
                        };
                        svg.text((x(r) + 22.0, y + 17.0), class, &text);
                    }
                    _ => {}
                }
            }
        }
        let run = self.run();
        svg.line((8.0, 268.0), (392.0, 268.0), "lf-rule");
        svg.text(
            (8.0, 286.0),
            "lf-small",
            &format!("linear, ((v0 ∘ v1) ∘ v2) ∘ …: {}", self.shown(run.linear)),
        );
        svg.text(
            (8.0, 304.0),
            "lf-small",
            &format!("tree, (v0 ∘ v1) ∘ (v2 ∘ v3) …: {}", self.shown(run.tree)),
        );
        let (class, verdict) = if run.differ() {
            (
                "lf-small lf-bold lf-bad",
                "The two shapes give different results.",
            )
        } else {
            ("lf-small lf-good", "The two shapes give the same result.")
        };
        svg.text((8.0, 326.0), class, verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "op",
                "Operator",
                &["Sum", "Max", "Minloc"],
                Op::ALL.iter().position(|o| *o == self.op).unwrap_or(0),
            ),
            pick(
                "shape",
                "Shape",
                &["Linear", "Tree"],
                usize::from(self.tree),
            ),
            button("step", "Next round", self.round < self.rounds()),
            button("reset", "Start again", self.round > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("op") {
            self.op = Op::ALL[o.min(Op::ALL.len() - 1)];
            self.round = 0;
        }
        if let Some(o) = action.picked("shape") {
            self.tree = o == 1;
            self.round = 0;
        }
        if let Some(r) = action.hit("val:").and_then(|r| r.parse::<usize>().ok())
            && r < RANKS
        {
            self.picks[r] = (self.picks[r] + 1) % VALUES.len();
        }
        match action.pressed() {
            Some("step") if self.round < self.rounds() => self.round += 1,
            Some("reset") => self.round = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        format!(
            "Reducing {} with {}: the linear order gives {} and the binomial tree gives {}, {}; the {} is shown after round {} of {}.",
            self.values()
                .iter()
                .map(|v| full(*v))
                .collect::<Vec<_>>()
                .join(", "),
            self.op.label(),
            self.shown(run.linear),
            self.shown(run.tree),
            if run.differ() {
                "which differ"
            } else {
                "the same"
            },
            self.shape(),
            self.round,
            self.rounds()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "op" => want == self.op.key(),
            "shape" => want == self.shape(),
            "differ" => flag(want, self.run().differ()),
            "done" => flag(want, self.round == self.rounds()),
            _ => false,
        })
    }
}

// Scatterv counts and displacements.

/// An array of n elements cut by counts and displacements.
#[derive(Clone, Debug)]
pub struct Scatter {
    n: u32,
    counts: Vec<u32>,
    displs: Vec<u32>,
    chosen: usize,
    gather: bool,
}

/// What a set of counts and displacements does to the root's buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Cover {
    /// How many ranks each element goes to (or comes from).
    times: Vec<u32>,
    /// Ranks whose piece runs past the end.
    past: Vec<usize>,
}

impl Cover {
    fn gaps(&self) -> Vec<usize> {
        (0..self.times.len())
            .filter(|&i| self.times[i] == 0)
            .collect()
    }

    fn twice(&self) -> Vec<usize> {
        (0..self.times.len())
            .filter(|&i| self.times[i] > 1)
            .collect()
    }

    fn tiled(&self) -> bool {
        self.past.is_empty() && self.times.iter().all(|&t| t == 1)
    }
}

/// Elements as a reader says them: "8 and 9", "3, 4 and 5".
fn elements(list: &[usize]) -> String {
    let words: Vec<String> = list.iter().map(usize::to_string).collect();
    match words.len() {
        0 => String::new(),
        1 => words[0].clone(),
        k => format!("{} and {}", words[..k - 1].join(", "), words[k - 1]),
    }
}

impl Scatter {
    /// `n` (1 to 24) and `p` (2 to 6); the start gives every rank ⌊n ÷ p⌋
    /// elements one after another, which leaves the remainder unsent.
    pub fn new(spec: &FigureSpec) -> Self {
        let n = stop(spec.number("n", 10.0), 1, 24);
        let p = stop(spec.number("p", 4.0), 2, 6);
        let each = n / p;
        Self {
            n,
            counts: vec![each; p as usize],
            displs: (0..p).map(|r| r * each).collect(),
            chosen: 0,
            gather: false,
        }
    }

    fn cover(&self) -> Cover {
        let mut times = vec![0; self.n as usize];
        let mut past = Vec::new();
        for (r, (&c, &d)) in self.counts.iter().zip(&self.displs).enumerate() {
            if d + c > self.n {
                past.push(r);
            }
            for i in d..(d + c).min(self.n) {
                times[i as usize] += 1;
            }
        }
        Cover { times, past }
    }

    /// One sentence on what the arrays do.
    fn verdict(&self) -> (bool, String) {
        let cover = self.cover();
        let (verb, rule) = if self.gather {
            ("written", "erroneous (MPI 5.0, 7.5)")
        } else {
            ("read", "which the standard says should not happen (7.6)")
        };
        if let Some(&r) = cover.past.first() {
            return (
                false,
                format!(
                    "Rank {r}'s piece runs past the end of the {} elements.",
                    self.n
                ),
            );
        }
        let twice = cover.twice();
        if !twice.is_empty() {
            let one = twice.len() == 1;
            return (
                false,
                format!(
                    "Element{} {} {} {verb} twice: {rule}.",
                    if one { "" } else { "s" },
                    elements(&twice),
                    if one { "is" } else { "are" }
                ),
            );
        }
        let gaps = cover.gaps();
        if !gaps.is_empty() {
            let one = gaps.len() == 1;
            return (
                false,
                format!(
                    "Element{} {} {} by no rank: legal, but never {}.",
                    if one { "" } else { "s" },
                    elements(&gaps),
                    if one { "is used" } else { "are used" },
                    if self.gather { "written" } else { "sent" }
                ),
            );
        }
        (true, "Every element is used exactly once.".to_owned())
    }
}

impl Figure for Scatter {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = self.counts.len();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &if self.gather {
                format!(
                    "Gatherv: {} ranks write into rank 0's {} elements",
                    p, self.n
                )
            } else {
                format!("Scatterv: rank 0's {} elements cut for {} ranks", self.n, p)
            },
        );
        let (left, right) = (104.0, 392.0);
        let w = (right - left) / f64::from(self.n);
        let cx = |i: f64| left + w * i;
        let cover = self.cover();
        svg.text((8.0, 52.0), "lf-small", "rank 0's buffer");
        for i in 0..self.n {
            let t = cover.times[i as usize];
            let class = match t {
                0 => "lf-box",
                1 => "lf-soft",
                _ => "lf-fill-bad",
            };
            svg.rect((cx(f64::from(i)) + 1.0, 34.0, w - 2.0, 28.0), 2.0, class);
            if w >= 16.0 || i % 4 == 0 {
                svg.text(
                    (cx(f64::from(i)) + w / 2.0, 52.0),
                    "lf-mid lf-small",
                    &i.to_string(),
                );
            }
            let mark = match t {
                0 => "gap",
                1 => "",
                _ => "×2",
            };
            if !mark.is_empty() && w >= 22.0 {
                svg.text(
                    (cx(f64::from(i)) + w / 2.0, 76.0),
                    if t == 0 {
                        "lf-mid lf-tiny lf-muted"
                    } else {
                        "lf-mid lf-tiny lf-bad"
                    },
                    mark,
                );
            }
        }
        for r in 0..p {
            let y = 88.0 + 30.0 * r as f64;
            let (c, d) = (self.counts[r], self.displs[r]);
            svg.hit(&format!("rank:{r}"), &format!("Choose rank {r}"), |s| {
                s.rect(
                    (4.0, y, 96.0, 24.0),
                    4.0,
                    if r == self.chosen {
                        "lf-box lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                s.text(
                    (10.0, y + 16.0),
                    "lf-small",
                    &format!("rank {r}: {c} at {d}"),
                );
            });
            let end = (d + c).min(self.n);
            if end > d {
                svg.rect(
                    (
                        cx(f64::from(d)) + 1.0,
                        y + 3.0,
                        w * f64::from(end - d) - 2.0,
                        18.0,
                    ),
                    3.0,
                    &format!("lf-c{}", r + 1),
                );
            } else if c == 0 {
                svg.text((left, y + 16.0), "lf-small lf-muted", "nothing");
            }
            if d + c > self.n {
                svg.text((right, y + 16.0), "lf-end lf-small lf-bad", "past the end");
            }
        }
        let (good, verdict) = self.verdict();
        svg.text(
            (8.0, 290.0),
            if good {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &verdict,
        );
        svg.text(
            (8.0, 310.0),
            "lf-small lf-muted",
            &format!(
                "counts {}; displs {}",
                self.counts
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
                self.displs
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<String> = (0..self.counts.len())
            .map(|r| format!("Rank {r}"))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let r = self.chosen;
        vec![
            pick("rank", "Rank", &names, r),
            slider(
                "count",
                "Its count",
                (0.0, f64::from(self.n), 1.0),
                f64::from(self.counts[r]),
                self.counts[r].to_string(),
            ),
            slider(
                "displ",
                "Its displacement",
                (0.0, f64::from(self.n), 1.0),
                f64::from(self.displs[r]),
                self.displs[r].to_string(),
            ),
            toggle("gather", "Gatherv", self.gather),
        ]
    }

    fn act(&mut self, action: &Action) {
        let p = self.counts.len();
        if let Some(o) = action.picked("rank") {
            self.chosen = o.min(p - 1);
        }
        if let Some(r) = action.hit("rank:").and_then(|r| r.parse::<usize>().ok())
            && r < p
        {
            self.chosen = r;
        }
        if let Some(v) = action.set("count") {
            self.counts[self.chosen] = stop(v, 0, self.n);
        }
        if let Some(v) = action.set("displ") {
            self.displs[self.chosen] = stop(v, 0, self.n);
        }
        if action.pressed() == Some("gather") {
            self.gather = !self.gather;
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} of {} elements over {} ranks with counts {} and displacements {}: {}",
            if self.gather {
                "A gatherv"
            } else {
                "A scatterv"
            },
            self.n,
            self.counts.len(),
            self.counts
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            self.displs
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            self.verdict().1
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "counts" => want == listed(&self.counts),
            "displs" => want == listed(&self.displs),
            "tiled" => flag(want, self.cover().tiled()),
            "gather" => flag(want, self.gather),
            _ => false,
        })
    }
}

// The time of a broadcast, in a model.

/// The largest P of the time figure, and the message sizes as powers of 2.
const TIME_MAX_P: u32 = 256;
const SIZE_MIN: u32 = 3;
const SIZE_MAX: u32 = 26;

/// The three shapes' times against P.
#[derive(Clone, Debug)]
pub struct Time {
    p: u32,
    /// The message is 2 to this many bytes.
    size: u32,
    net: Net,
}

impl Time {
    /// `p` (2 to 256), `size` (log₂ bytes, 3 to 26), `alpha` (µs, 0.5 to
    /// 20) and `gbps` (1 to 100).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            p: stop(spec.number("p", 8.0), 2, TIME_MAX_P),
            size: stop(spec.number("size", 20.0), SIZE_MIN, SIZE_MAX),
            net: Net {
                alpha: f64::from(stop(spec.number("alpha", 2.0) * 2.0, 1, 40)) / 2.0,
                gbps: f64::from(stop(spec.number("gbps", 10.0), 1, 100)),
            },
        }
    }

    fn n(&self) -> f64 {
        f64::from(1u32 << self.size)
    }

    /// Linear, binomial and the best chain at `p`.
    fn times(&self, p: u32) -> [f64; 3] {
        let p = u64::from(p);
        [
            self.net.linear(p, self.n()),
            self.net.binomial(p, self.n()),
            self.net.chain(p, self.n()).1,
        ]
    }

    fn fastest(&self) -> &'static str {
        let [l, b, c] = self.times(self.p);
        if b <= l && b <= c {
            "binomial"
        } else if c <= l {
            "chain"
        } else {
            "linear"
        }
    }

    fn ratio(&self) -> f64 {
        let [l, b, _] = self.times(self.p);
        l / b
    }
}

/// A time in µs as people say it.
fn micros(t: f64) -> String {
    if t >= 10_000.0 {
        format!("{} ms", tidy(t / 1000.0, 1))
    } else if t >= 100.0 {
        format!("{} µs", grouped(t.round() as u128))
    } else {
        format!("{} µs", tidy(t, 1))
    }
}

impl Figure for Time {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "A model: {} messages, α = {} µs, {} GB/s",
                bytes(self.n()),
                tidy(self.net.alpha, 1),
                tidy(self.net.gbps, 0)
            ),
        );
        let (left, right, top, bottom) = (52.0, 388.0, 30.0, 226.0);
        let lx0 = 1.0_f64;
        let lx1 = f64::from(TIME_MAX_P).log2();
        let px = |p: f64| left + (right - left) * (p.log2() - lx0) / (lx1 - lx0);
        let all: Vec<[f64; 3]> = (2..=TIME_MAX_P).map(|p| self.times(p)).collect();
        let lo = all
            .iter()
            .flat_map(|t| t.iter().copied())
            .fold(f64::INFINITY, f64::min);
        let hi = all
            .iter()
            .flat_map(|t| t.iter().copied())
            .fold(0.0_f64, f64::max);
        let (ly0, ly1) = ((lo * 0.8).log10(), (hi * 1.25).log10());
        let py = |t: f64| bottom - (bottom - top) * (t.log10() - ly0) / (ly1 - ly0);
        svg.line((left, bottom), (right, bottom), "lf-rule");
        svg.line((left, top), (left, bottom), "lf-rule");
        let lines = ["lf-bad-line", "lf-accent-line", "lf-good-line lf-dash"];
        for (s, class) in lines.iter().enumerate() {
            let d = all
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    format!(
                        "{}{:.1} {:.1}",
                        if i == 0 { "M" } else { "L" },
                        px((i + 2) as f64),
                        py(t[s])
                    )
                })
                .collect::<Vec<_>>()
                .join(" ");
            svg.path(&d, &format!("lf-none {class}"));
        }
        let now = self.times(self.p);
        let x = px(f64::from(self.p));
        svg.line((x, top), (x, bottom), "lf-rule lf-dash");
        for t in now {
            svg.circle((x, py(t)), 3.5, "lf-dot");
        }
        for p in [2u32, 8, 32, 128, 256] {
            svg.text(
                (px(f64::from(p)), bottom + 14.0),
                "lf-mid lf-small lf-muted",
                &p.to_string(),
            );
        }
        svg.text(
            (right, bottom + 28.0),
            "lf-end lf-small lf-muted",
            "ranks P",
        );
        svg.text(
            (left - 4.0, top + 8.0),
            "lf-end lf-tiny lf-muted",
            &micros(hi * 1.25),
        );
        svg.text(
            (left - 4.0, bottom),
            "lf-end lf-tiny lf-muted",
            &micros(lo * 0.8),
        );
        let (k, _) = self.net.chain(u64::from(self.p), self.n());
        let rows = [
            format!("linear: {}", micros(now[0])),
            format!("binomial: {}", micros(now[1])),
            format!(
                "chain of {}: {}",
                counted(k as usize, "segment", "segments"),
                micros(now[2])
            ),
        ];
        let marks = ["lf-bad-line", "lf-accent-line", "lf-good-line lf-dash"];
        for (i, (text, mark)) in rows.iter().zip(marks).enumerate() {
            // A row lower than "ranks P" under the axis, clear of it.
            let y = 268.0 + 18.0 * i as f64;
            svg.line((8.0, y - 4.0), (28.0, y - 4.0), mark);
            svg.text((34.0, y), "lf-small", text);
        }
        svg.text(
            (392.0, 268.0),
            "lf-end lf-small lf-bold",
            &format!("P = {}", self.p),
        );
        svg.text(
            (392.0, 286.0),
            "lf-end lf-small",
            &format!("tree {}× linear", tidy(self.ratio(), 2)),
        );
        svg.text(
            (392.0, 304.0),
            "lf-end lf-small",
            &format!("fastest: {}", self.fastest()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p",
                "Ranks P",
                (2.0, f64::from(TIME_MAX_P), 1.0),
                f64::from(self.p),
                self.p.to_string(),
            ),
            slider(
                "size",
                "Message size (log₂ bytes)",
                (f64::from(SIZE_MIN), f64::from(SIZE_MAX), 1.0),
                f64::from(self.size),
                bytes(self.n()),
            ),
            slider(
                "alpha",
                "Latency α, µs",
                (0.5, 20.0, 0.5),
                self.net.alpha,
                tidy(self.net.alpha, 1),
            ),
            slider(
                "gbps",
                "Bandwidth, GB/s",
                (1.0, 100.0, 1.0),
                self.net.gbps,
                tidy(self.net.gbps, 0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("p") {
            self.p = stop(v, 2, TIME_MAX_P);
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, SIZE_MIN, SIZE_MAX);
        }
        if let Some(v) = action.set("alpha") {
            self.net.alpha = f64::from(stop(v * 2.0, 1, 40)) / 2.0;
        }
        if let Some(v) = action.set("gbps") {
            self.net.gbps = f64::from(stop(v, 1, 100));
        }
    }

    fn readout(&self) -> String {
        let [l, b, c] = self.times(self.p);
        let (k, _) = self.net.chain(u64::from(self.p), self.n());
        format!(
            "In the model, a broadcast of {} to {} ranks with α = {} µs and {} GB/s takes {} linearly, {} down the binomial tree and {} along a chain of {}, so the tree is {} times faster than the loop.",
            bytes(self.n()),
            self.p,
            tidy(self.net.alpha, 1),
            tidy(self.net.gbps, 0),
            micros(l),
            micros(b),
            micros(c),
            counted(k as usize, "segment", "segments"),
            tidy(self.ratio(), 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p" => is(want, f64::from(self.p)),
            "size" => is(want, self.n()),
            "fastest" => want == self.fastest(),
            "tenfold" => flag(want, u64::from(self.p) == tenfold_p()),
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

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = collectives();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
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
            if matches!(step, Step::Text { .. }) {
                texts += 1;
                assert!(texts <= 2, "three texts in a row at {i}");
            } else {
                texts = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(steps.get(i + 1), Some(Step::Question(_))), "{i}");
            }
        }
        let num = |key: &str| match questions
            .iter()
            .find(|q| q.id.ends_with(key))
            .map(|q| q.answer.clone())
        {
            Some(Answer::Number { value, .. }) => value,
            other => panic!("{key}: {other:?}"),
        };
        assert_eq!(num(".rounds"), 10.0);
        assert_eq!(num(".messages"), 999.0);
        assert!((num(".bcast") - 641.1456).abs() < 1e-9);
        assert_eq!(num(".displ"), 858.0);
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(binomial_rounds(1), 0);
        assert_eq!(binomial_rounds(2), 1);
        assert_eq!(binomial_rounds(8), 3);
        assert_eq!(binomial_rounds(13), 4);
        assert_eq!(binomial_rounds(1000), 10);
        assert_eq!(binomial_rounds(2000), 11);
        assert_eq!(binomial_round(5), 3);
        assert_eq!(binomial_round(1), 1);
        assert_eq!(binomial_round(0), 0);
        assert_eq!(tenfold_p(), 61);
        assert!(31.0 / f64::from(binomial_rounds(32)) <= 6.2 + 1e-9);
        let (counts, displs) = block(1000, 7);
        assert_eq!(counts, vec![143, 143, 143, 143, 143, 143, 142]);
        assert_eq!(displs[6], 858);
        assert_eq!(block(10, 4), (vec![3, 3, 2, 2], vec![0, 3, 6, 8]));
        // The time of the calculation and its neighbours.
        assert!((NET.hop(MIB) - 106.8576).abs() < 1e-9);
        assert!((NET.binomial(64, MIB) - 641.1456).abs() < 1e-9);
        assert!((NET.linear(64, MIB) - 6732.0288).abs() < 1e-6);
        let (k, chain) = NET.chain(64, MIB);
        assert_eq!(k, 57);
        assert!(chain < NET.binomial(64, MIB));
        assert!((chain - 119.0 * NET.hop(MIB / 57.0)).abs() < 1e-9);
        for k2 in [1u64, 10, 56, 58, 100, 1000] {
            let t = (64 + k2 - 2) as f64 * NET.hop(MIB / k2 as f64);
            assert!(t >= chain - 1e-9, "{k2}");
        }
        // Small messages: the tree wins.
        assert!((NET.binomial(64, 8.0) - 12.0048).abs() < 1e-9);
        assert_eq!(NET.chain(64, 8.0).0, 1);
        assert!((NET.chain(64, 8.0).1 - 63.0 * NET.hop(8.0)).abs() < 1e-9);
        // The rendered text says what the model gives.
        assert_eq!(tidy(NET.binomial(64, 8.0), 1), "12");
        assert_eq!(tidy(NET.chain(64, 8.0).1, 1), "126.1");
        assert_eq!(tidy(NET.hop(MIB / 57.0), 2), "3.84");
        assert_eq!(tidy(chain, 1), "456.9");
    }

    #[test]
    fn the_reductions_of_the_text() {
        let big = ReduceRun::new(Op::Sum, [10, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(big.linear.v, 1e16);
        assert_eq!(big.tree.v, 1e16 + 6.0);
        assert!(big.differ());
        let start = ReduceRun::new(Op::Sum, START);
        assert_eq!((start.linear.v, start.tree.v), (31.0, 31.0));
        let tenths = ReduceRun::new(Op::Sum, [7, 8, 9, 7, 8, 9, 7, 8]);
        assert!(tenths.differ(), "{:?} {:?}", tenths.linear, tenths.tree);
        // MAX and MINLOC agree for every value a rank can take on rank 0.
        for op in [Op::Max, Op::Minloc] {
            for i in 0..VALUES.len() {
                for j in 0..VALUES.len() {
                    let run = ReduceRun::new(op, [i, j, 3, 0, j, 6, i, 5]);
                    assert!(!run.differ(), "{op:?} {i} {j}");
                }
            }
        }
        // MINLOC breaks the tie between ranks 1 and 3 for rank 1.
        let m = ReduceRun::new(Op::Minloc, START);
        assert_eq!(m.linear, Val { v: 1.0, at: 1 });
        assert_eq!(m.tree, Val { v: 1.0, at: 1 });
    }

    #[test]
    fn the_quoted_run_says_what_the_text_says() {
        assert!(TREE_RUN.contains("bcast binomial: 3 rounds, 7 messages"));
        assert!(TREE_RUN.contains("bcast linear: 7 rounds, 7 messages"));
        assert!(TREE_RUN.contains("rank 5 got 42 in round 3 from rank 1"));
        assert!(TREE_RUN.contains("reduce binomial: 3 rounds, 7 messages, sum of 1..8 = 36"));
        assert!(TREE_RUN.contains("reduce linear: 7 rounds, 7 messages, sum of 1..8 = 36"));
        assert!(TREE_RUN.contains("sum of 0.1..0.8 = 3.6\n"));
        assert!(TREE_RUN.ends_with("sum of 0.1..0.8 = 3.5999999999999996"));
        // The same sums as the reduce figure's model computes them.
        let tenths = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        assert_eq!(
            format!("{:?}", tenths.iter().fold(0.0, |a, b| a + b)),
            "3.5999999999999996"
        );
        let tree = reduce_states(Op::Sum, &tenths, true);
        assert_eq!(
            format!("{:?}", tree[3][0].map(|v| v.v).unwrap_or(0.0)),
            "3.6"
        );
        for r in 1..8u32 {
            assert!(TREE_RUN.contains(&format!(
                "bcast binomial: rank {r} got 42 in round {} from rank {}",
                binomial_round(r),
                r - (1 << (binomial_round(r) - 1))
            )));
        }
    }

    #[test]
    fn the_tree_goal_is_reached_by_stepping() {
        let mut t = Tree::new(&fig("coll-tree"));
        let goal = "alg=binomial&p=13&done=1";
        assert!(!t.reached(goal));
        t.act(&set("p", 13.0));
        while !t.done() {
            t.act(&press("step"));
        }
        assert_eq!(t.round, 12);
        assert!(!t.reached(goal), "linear is not the fewest");
        t.act(&choose("alg", 1));
        assert_eq!(t.round, 0);
        for k in 1..=4 {
            assert!(!t.reached(goal));
            t.act(&press("step"));
            assert_eq!(t.round, k);
        }
        assert!(t.reached(goal));
        assert_eq!(t.holders(), 13);
        assert_eq!(t.sent(), 12);
        assert_eq!(t.in_round(4), 5);
        t.act(&press("step"));
        assert_eq!(t.round, 4, "it stops at the end");
        let shown = t.draw();
        assert!(
            shown.contains("Binomial broadcast, P = 13: round 4 of 4"),
            "{shown}"
        );
        assert!(shown.contains("rank 12"));
        assert!(shown.contains("Done: every rank holds it after 4 rounds."));
        assert!(
            t.readout()
                .contains("13 of them hold the value and 12 messages have been sent")
        );
        // Rank 12 = 1100₂ hears in round 4 from rank 4.
        assert_eq!(t.arrives(12), (4, 4));
        t.act(&press("reset"));
        assert!(
            t.readout()
                .contains("1 of them hold the value and 0 messages")
        );
    }

    #[test]
    fn the_reduce_goal_needs_large_and_small() {
        let mut r = Reduce::new(&fig("coll-reduce"));
        let goal = "op=sum&differ=1";
        assert!(!r.reached(goal));
        // Rank 0 to 1e16, every other rank to 1.
        while r.picks[0] != 10 {
            r.act(&hit("val:0"));
        }
        for k in 1..RANKS {
            while r.picks[k] != 0 {
                r.act(&hit(&format!("val:{k}")));
            }
        }
        assert!(r.reached(goal));
        assert!(r.draw().contains("The two shapes give different results."));
        assert!(r.readout().contains("which differ"));
        // Stepping the tree: three rounds, and rank 0 ends with it.
        r.act(&choose("shape", 1));
        for _ in 0..5 {
            r.act(&press("step"));
        }
        assert_eq!(r.round, 3);
        assert!(r.reached("shape=tree&done=1"));
        assert!(r.draw().contains("to r4"));
        r.act(&choose("op", 1));
        assert!(!r.reached("differ=1"));
        assert!(r.reached("op=max"));
        r.act(&choose("op", 2));
        assert!(r.draw().contains("MPI_MINLOC"));
        assert!(r.readout().contains("at r1"));
    }

    #[test]
    fn the_scatter_goal_and_what_overlaps_do() {
        let mut s = Scatter::new(&fig("coll-scatter"));
        let goal = "counts=3,3,2,2&displs=0,3,6,8";
        assert!(!s.reached(goal));
        assert!(s.draw().contains("Elements 8 and 9 are used by no rank"));
        s.act(&set("count", 3.0));
        s.act(&choose("rank", 1));
        s.act(&set("count", 3.0));
        assert!(
            s.readout().contains("Elements 2 and 4 are read twice"),
            "{}",
            s.readout()
        );
        s.act(&set("displ", 3.0));
        s.act(&choose("rank", 2));
        s.act(&set("displ", 6.0));
        s.act(&hit("rank:3"));
        s.act(&set("displ", 8.0));
        assert!(s.reached(goal));
        assert!(s.reached("tiled=1"));
        assert!(s.draw().contains("Every element is used exactly once."));
        // An overlap in a gather is erroneous.
        s.act(&set("displ", 7.0));
        s.act(&press("gather"));
        assert!(
            s.readout()
                .contains("Element 7 is written twice: erroneous")
        );
        s.act(&set("displ", 9.0));
        assert!(s.readout().contains("past the end"));
        // With 6 ranks the controls keep their kinds.
        let six = Scatter::new(&fig("coll-scatter").set("p", "6").set("n", "24"));
        assert_eq!(six.counts, vec![4; 6]);
        assert!(six.cover().tiled());
    }

    #[test]
    fn the_time_goal() {
        let mut t = Time::new(&fig("coll-time"));
        assert!(!t.reached("tenfold=1"));
        t.act(&set("p", 60.0));
        assert!(!t.reached("tenfold=1"));
        assert!(t.ratio() < 10.0);
        t.act(&set("p", 61.0));
        assert!(t.reached("tenfold=1"));
        assert!((t.ratio() - 10.0).abs() < 1e-9);
        // The ratio does not depend on the network or the size.
        t.act(&set("alpha", 20.0));
        t.act(&set("gbps", 1.0));
        t.act(&set("size", 3.0));
        assert!((t.ratio() - 10.0).abs() < 1e-9);
        assert!(t.reached("fastest=binomial"));
        t.act(&set("size", 26.0));
        assert!(t.reached("fastest=chain"));
        let shown = t.draw();
        assert!(
            shown.contains("P = 61") && shown.contains("tree 10× linear"),
            "{shown}"
        );
        assert!(t.readout().contains("so the tree is 10 times faster"));
        // The lesson's numbers on the figure.
        let mut l = Time::new(&fig("coll-time"));
        l.act(&set("p", 64.0));
        assert!(
            l.readout().contains("641 µs down the binomial tree"),
            "{}",
            l.readout()
        );
        assert!(l.readout().contains("chain of 57 segments"));
    }
}
