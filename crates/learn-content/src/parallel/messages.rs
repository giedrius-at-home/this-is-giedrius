//! Lesson 4: message passing: ranks, sends, receives.
//!
//! Its figures: a token passed round a ring of ranks, one call a rank a
//! tick; four messages waiting at a rank and the receives you post for
//! them, matched by the standard's rule; a send against its receive on a
//! time line, eager below a limit and rendezvous above it; and the cost of
//! moving a mebibyte in messages of one size, by t = α + β·n.

use std::f64::consts::PI;
use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![messages()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "rank-ring" => Box::new(Ring::new(spec)),
        "rank-match" => Box::new(Match::new(spec)),
        "rank-eager" => Box::new(Eager::new(spec)),
        "rank-cost" => Box::new(Cost::new(spec)),
        _ => return None,
    })
}

/// LUMI-C, from its page in the LUMI documentation (read 9 December 2026).
const LUMI_NODES: u64 = 2048;
const LUMI_CORES: u64 = 128;

/// `ring channels 4 2`: four threads joined by channels, two laps.
const CHAN_RUN: &str = "lap 1: token back at rank 0 from rank 3, value 4
lap 2: token back at rank 0 from rank 3, value 8
then rank 0 took tag 1 from rank 2: \"hello from rank 2\" (1 waiting unmatched before it)";

/// `ring tcp 8 3`: eight threads joined by TCP on 127.0.0.1, three laps.
const TCP_RUN: &str = "lap 1: token back at rank 0 from rank 7, value 8
lap 2: token back at rank 0 from rank 7, value 16
lap 3: token back at rank 0 from rank 7, value 24
then rank 0 took tag 1 from rank 2: \"hello from rank 2\" (1 waiting unmatched before it)";

/// `ring pingpong`, run twice: two ranks over TCP on 127.0.0.1.
const PING_RUN: &str = "8 bytes: 2000 round trips, 19.8 us one way
1048576 bytes: 50 round trips, 386.6 us one way
8 bytes: 2000 round trips, 16.4 us one way
1048576 bytes: 50 round trips, 473.1 us one way";
/// The one-way times of the two runs, small and large, in µs.
const PING: [(f64, f64); 2] = [(19.8, 386.6), (16.4, 473.1)];

/// The ring of the lesson's question: ranks, laps, bytes, α in µs and β in
/// ns a byte.
const Q_RING: (f64, f64, f64, f64, f64) = (16.0, 3.0, 8.0, 2.0, 1.0);

/// The payload of the frame question: 1 000 f64.
const Q_FRAME: usize = 8000;

/// The frame of one message: 4 bytes of length, then source, tag and the
/// payload.
pub fn frame_len(payload: usize) -> usize {
    4 + 4 + 4 + payload
}

fn messages() -> Lesson {
    let lumi = LUMI_NODES * LUMI_CORES;
    let one_mib = total_us(1_048_576.0, 1.0, 0.1);
    let kib = total_us(1024.0, 1.0, 0.1);
    let ten_n = (1u32..=20).find(|e| under_ten(*e, 5.0, 0.1)).unwrap_or(20);
    let ten_bytes = 2f64.powi(ten_n as i32);
    let ten_share = latency_share(ten_bytes, 5.0, 0.1);
    let ten_below = latency_share(ten_bytes / 2.0, 5.0, 0.1);
    let (qp, ql, qn, qa, qb) = Q_RING;
    let ring_msgs = qp * ql;
    let ring_one = qa + qb * qn / 1000.0;
    let ring_time = ring_msgs * ring_one;
    let betas: Vec<f64> = PING
        .iter()
        .map(|(small, large)| (large - small) / 1_048_576.0 * 1000.0)
        .collect();
    let eager_64 = protocol(65_536.0, 65_536.0, 100.0);
    let rndv_128 = protocol(131_072.0, 65_536.0, 100.0);
    let rndv_1m = protocol(1_048_576.0, 65_536.0, 100.0);
    let eager_1k = protocol(1024.0, 65_536.0, 100.0);
    Lesson::new("parallel", "messages", "Message passing: ranks, sends, receives", 25)
    .summary("Write a program of ranks that share nothing and talk only in messages, with MPI's six calls and their arguments; predict which message a receive takes, when a send returns and what a message costs; and build the same in Rust over channels and TCP.")
    .text(
        &format!(
            r#"
*Work stealing* stayed inside one machine: every thread could read every byte, and the hard part was keeping them out of each other's way. A cluster is not one machine. LUMI's CPU partition, LUMI-C, has {} nodes, each with two 64-core AMD EPYC 7763 processors, {} cores a node, joined by a network, Slingshot-11, at 200 Gb/s a node (the LUMI documentation, read on 9 December 2026). That is {} cores, and no thread on one node can load a byte from another node's memory. Threads stop at the edge of the node.

So the model changes. A program is **P processes**, each with its own memory, numbered 0 to P − 1: the number is its **rank**. They co-operate only by **messages**: one rank sends bytes, another receives them into its own memory. Nothing is shared, so nothing can race in the sense of *Races, and why they are hard to see*; what can go wrong instead is that a rank waits for a message that never comes.

Such programs are written as **single program, multiple data** (SPMD): every rank runs the same executable and branches on its rank, as every Spark executor runs the same task code on a different partition. Rank 0 often reads the input and prints; each rank finds its neighbours by arithmetic on its own rank.
"#,
            whole(LUMI_NODES),
            LUMI_CORES,
            whole(lumi),
        ),
    )
    .text(
        r#"
**MPI**, the Message Passing Interface, is how nearly every such program is written. It is a **standard**, not a library: the MPI Forum writes it, and this lesson reads version 4.1 of 2 November 2023 (the section numbers below are those of the HTML version on mpi-forum.org, which counts the acknowledgements as chapter 1, so every chapter is one higher there than in the PDF). Libraries implement it; the two main free ones are **Open MPI** and **MPICH**. Six calls make a program, with these C bindings (12.2.1, 12.2.2, 8.4.1, 4.2.1 and 4.2.4):

```c
int MPI_Init(int *argc, char ***argv);
int MPI_Comm_size(MPI_Comm comm, int *size);
int MPI_Comm_rank(MPI_Comm comm, int *rank);
int MPI_Send(const void *buf, int count, MPI_Datatype datatype,
             int dest, int tag, MPI_Comm comm);
int MPI_Recv(void *buf, int count, MPI_Datatype datatype,
             int source, int tag, MPI_Comm comm, MPI_Status *status);
int MPI_Finalize(void);
```

A ring: rank 0 sends a token to rank 1, each rank adds one and passes it on, and rank P − 1 sends it back to rank 0.

```c
#include <mpi.h>
#include <stdio.h>

int main(int argc, char **argv)
{
    MPI_Init(&argc, &argv);
    int rank, size;
    MPI_Comm_size(MPI_COMM_WORLD, &size);
    MPI_Comm_rank(MPI_COMM_WORLD, &rank);
    int next = (rank + 1) % size, prev = (rank + size - 1) % size;
    long token = 0;
    for (int lap = 1; lap <= 2; lap++) {
        if (rank == 0) {
            token += 1;
            MPI_Send(&token, 1, MPI_LONG, next, 0, MPI_COMM_WORLD);
            MPI_Recv(&token, 1, MPI_LONG, prev, 0, MPI_COMM_WORLD, MPI_STATUS_IGNORE);
            printf("lap %d: token back at rank 0, value %ld\n", lap, token);
        } else {
            MPI_Recv(&token, 1, MPI_LONG, prev, 0, MPI_COMM_WORLD, MPI_STATUS_IGNORE);
            token += 1;
            MPI_Send(&token, 1, MPI_LONG, next, 0, MPI_COMM_WORLD);
        }
    }
    MPI_Finalize();
    return 0;
}
```

`MPI_COMM_WORLD` is the predefined **communicator** that holds every rank the launcher started. There is no MPI on the course's server, so this has not been run here. On your laptop: `sudo apt install openmpi-bin libopenmpi-dev` (Debian, Ubuntu), `sudo dnf install openmpi openmpi-devel` (Fedora, which then wants its MPI environment module loaded: `module load mpi/openmpi-$(uname -m)`) or `brew install open-mpi` (macOS); then `mpicc -O2 ring.c -o ring` and `mpirun -n 4 ./ring`. Rank 0's `if` is the whole of SPMD: one program, two roles.
"#,
    )
    .figure(
        fig("rank-ring"),
        "A model of the ring above, run in ticks: in each tick every rank makes at most one call, a send whenever it reaches one, a receive once the message it waits for is there. A box shows a rank's next call; amber means it waits in a receive. Sends here never wait, which is what the eager protocol, later in the lesson, gives small messages. Step it, or play it.",
    )
    .goal(
        "twolaps",
        "Set 5 ranks and 2 laps. Predict how many messages the token needs to come back to rank 0 twice, then step until it has.",
        fig("rank-ring"),
        "ranks=5&laps=2&back=1",
        "10 messages: a lap is one message from each of the 5 ranks, the last of them from rank 4 back to rank 0, so P × laps = 5 × 2 = 10, and the token comes back with the value 10, one added at each send.

The figure took 20 ticks, two for each message, because a rank receives in one tick and sends in the next. The ring is a chain in which each rank waits for the one before it, and at any moment only one rank works: one lap costs P messages, one after another, which comes back at the end of the lesson. Rank 0 is the only rank that sends first; if it also began with a receive, every rank would wait for its neighbour and none would ever send.",
    )
    .hint("Every rank sends the token once a lap. How many sends is that for 5 ranks and 2 laps?")
    .text(
        r#"
**The arguments of a send** are the message's data and its **envelope**. The data are `count` elements of `datatype` starting at `buf`: the length is in elements, not in bytes (4.2.2), and `MPI_INT`, `MPI_LONG` and `MPI_DOUBLE` stand for C's `signed int`, `signed long int` and `double`. The envelope is the source, the destination `dest`, the `tag` and the communicator (4.2.3). The source is the sender's rank, filled in by MPI. The tag is a number from 0 to an upper bound of at least 32 767, a label the program chooses: one for tokens, another for results.

**A receive** names what it will accept: a `source` and a `tag`, either of which may be a wildcard, `MPI_ANY_SOURCE` or `MPI_ANY_TAG`; the communicator may not be (4.2.4). `count` is the size of the buffer, and the message may be shorter: then only its part of the buffer is written. A longer one is an overflow error. What arrived is in `status`, a struct with the fields `MPI_SOURCE`, `MPI_TAG` and `MPI_ERROR`, and its length is asked for with (4.2.5)

```c
int MPI_Get_count(const MPI_Status *status, MPI_Datatype datatype, int *count);
```

which "returns the number of entries received", counted in the datatype you pass. When you do not need the status, pass `MPI_STATUS_IGNORE` (4.2.6), as the ring did.
"#,
    )
    .number(
        "getcount",
        "Rank 1 sends 1 000 values with `MPI_Send(buf, 1000, MPI_INT, 0, 5, MPI_COMM_WORLD)`, where an `int` is 4 bytes. Rank 0 posts `MPI_Recv(in, 4096, MPI_INT, MPI_ANY_SOURCE, MPI_ANY_TAG, MPI_COMM_WORLD, &st)`. What does `MPI_Get_count(&st, MPI_INT, &n)` put in `n`?",
        1000.0,
        "",
        "1 000: the number of entries of the datatype you name, not bytes and not the size of the buffer. The message was 1 000 ints, 4 000 bytes, and only the first 4 000 bytes of `in` were written; the other 3 096 ints of the buffer are as they were. A receive buffer is a ceiling, which is why the count is the only way to learn how much came, and why it is in the status and not in the call.

With the wildcards, `st.MPI_SOURCE` is 1 and `st.MPI_TAG` is 5: the status is also how a receive that accepted anything learns what it accepted. Had rank 1 sent 5 000 ints, the receive would have failed with an overflow error (the error class `MPI_ERR_TRUNCATE`), which by default ends the job; the standard promises nothing about the part that fitted.",
    )
    .hint("The count is in elements of the datatype. How many ints were sent?")
    .text(
        r#"
**Which message a receive takes.** A receive can take a message only if it is addressed to the receiving rank, has the receive's communicator, and matches its source and its tag, each unless the receive has a wildcard there (4.2.4). Several messages can fit, so the standard adds an order (4.5):

> Messages are nonovertaking: If a sender sends two messages in succession to the same destination, and both match the same receive, then this operation cannot receive the second message if the first one is still pending.

Read it slowly: it binds two messages *from one sender*, and only when *both match the same receive*, and only if that sender sends them one after the other: two sends from different threads of one rank are not ordered either. A receive that names a tag the first message does not have takes the second, legally. And two senders are not ordered at all: with `MPI_ANY_SOURCE`, which of them a receive gets depends on timing. The standard says what the rule buys: it "guarantees that message-passing code is deterministic, if MPI processes are single-threaded and the wildcard MPI_ANY_SOURCE is not used in receives."
"#,
    )
    .figure(
        fig("rank-match"),
        "Four messages have reached rank 0, in the order A, B, C, D, and their senders have finished. Choose a source and a tag, or a wildcard, and post a receive: it takes the earliest message that fits. Between two senders the standard fixes no order, so taking the earliest to arrive is this model's choice; within one sender it is the rule. The status of the last receive is at the foot.",
    )
    .goal(
        "overtake",
        "Receive a message from rank 1 before an earlier message from rank 1, legally.",
        fig("rank-match"),
        "overtaken=1",
        "Post source 1, tag 5 first: it takes C, although rank 1 sent A before it. A has tag 7 and does not match this receive, so the nonovertaking rule, which binds two messages that *both* match, says nothing. A tag is how a program asks for its messages in the order it needs, not the order they were sent.

What you cannot do is take C before A with a receive that both match: source 1 with any tag takes A, and so does any source with any tag, because A arrived first. Source any with tag 5 takes B, from rank 2, before C; between two senders that order is timing, not a rule.",
    )
    .hint("Find a receive that C matches and A does not.")
    .goal(
        "never",
        "Post a receive that can never be matched.",
        fig("rank-match"),
        "stuck=1",
        "Any receive that nothing left fits: tag 9, which no one used, or source 3, which sent nothing, or a fifth receive after all four messages are taken. In the figure rank 0 then waits forever, and MPI does the same: a blocking receive has no time-out, and no error tells you that no message will come. The program hangs, every rank that waits for rank 0 hangs behind it, and the job runs until the scheduler stops it at its time limit.

This is a common way for an MPI program to fail, and *Deadlock and how to design it out* is about making it impossible by construction.",
    )
    .hint("Choose a tag that no message has, or a rank that sent nothing.")
    .text(
        r#"
**What `MPI_Send` promises.** It returns when the send buffer may be used again, and no sooner. Whether that is before the matching receive has been posted is left to the library: in standard mode "MPI may buffer outgoing messages", and then "the send call may complete before a matching receive is invoked"; if it does not buffer, the send waits for the receiver (4.4). The standard calls such a call **non-local**: whether it returns can depend on another rank.

Libraries choose by size. A small message is sent **eagerly**: the sender writes all of it to the receiver at once, into a buffer the library keeps there, and returns. A large one goes by **rendezvous**: the sender sends a request, in Open MPI together with the first part of the data, waits for the answer that the receiver has posted a matching receive, and only then moves the rest, straight into the receiver's own buffer. In the source of Open MPI 5.0.8 the limit is a parameter of each transport (its documentation gives no default): `btl_tcp_eager_limit` is 64 KiB (`64 * 1024`) for TCP, and `btl_sm_eager_limit` is 4 KiB for shared memory within a node, raised to 32 KiB only where the single-copy mechanism can map the other process's memory (XPMEM; not CMA, the one an ordinary Linux kernel has). The limits include Open MPI's own header, and on InfiniBand Open MPI 5.0 uses another layer, UCX, with thresholds of its own. Its documentation describes the shared-memory transport above the limit: "a sender will only write the first part of a message, then wait for the receiver to acknowledge its readiness before continuing."

So the same program can run with messages of 1 KiB and hang with messages of 1 MiB.
"#,
    )
    .figure(
        fig("rank-eager").set("late", "100"),
        &format!(
            "A model of rank 0's `MPI_Send` against rank 1's `MPI_Recv`, which rank 1 posts late because it is computing. The model's choices: a latency α of {} µs and {} ns a byte; an eager send returns when its bytes are written; a rendezvous costs a request and an answer of α each before the data. Copies out of the library's buffer and the header are left out. Set the size, the eager limit and when the receive is posted.",
            tidy(ALPHA_E, 1),
            tidy(BETA_E * 1000.0, 2),
        ),
    )
    .goal(
        "before",
        "With TCP's limit of 64 KiB and the receive posted at 100 µs, find a size at which `MPI_Send` returns before the receive is posted.",
        fig("rank-eager").set("late", "100").set("size", "1048576"),
        "before=1&limit=65536&late=100",
        &format!(
            "Anything up to 64 KiB in the model, which leaves the header out; in Open MPI itself the 64 KiB includes its header, so a payload of exactly 64 KiB is already just above the limit. At 64 KiB the model's send is still eager and returns after {} µs, while rank 1 is still computing: the data wait in a buffer at rank 1 until the receive is posted. One step up, at 128 KiB, it is a rendezvous: the request arrives after {} µs and waits {} µs for the receive, and the send returns at {} µs. At 1 MiB it returns at {} µs.

Eager returned early by doing more work, a copy into a buffer at the receiver, which a library can afford for small messages and not for large ones. That is why the limit exists.",
            tidy(eager_64.send_back, 3),
            tidy(ALPHA_E, 0),
            tidy(rndv_128.wait, 0),
            tidy(rndv_128.send_back, 3),
            tidy(rndv_1m.send_back, 3),
        ),
    )
    .hint("Move the size down until the readout says eagerly.")
    .goal(
        "waits",
        "Keep the receive at 100 µs and the limit at 64 KiB. Find a size at which `MPI_Send` waits for rank 1.",
        fig("rank-eager").set("late", "100").set("size", "1024"),
        "waited=1&limit=65536&late=100",
        &format!(
            "Anything above 64 KiB, 128 KiB being the first. At 1 KiB the send returned after {} µs; at 128 KiB it waits {} µs, from the arrival of its request until rank 1 posts the receive, and nothing in rank 0's code says so: the line is the same `MPI_Send`.

Now the program that hangs. Two ranks each `MPI_Send` to the other, then `MPI_Recv`. With 1 KiB both sends are eager, return, and both receives find their data. With 1 MiB both sends wait for a receive, and neither rank reaches its receive: a deadlock that appears only above a size, with one library and over one transport. The standard calls such a program **unsafe**: it works only if the library buffers.",
            tidy(eager_1k.send_back, 3),
            tidy(rndv_128.wait, 0),
        ),
    )
    .hint("Make the message larger than the eager limit.")
    .text(
        r#"
The standard gives you the means to say what you need instead of relying on the limit. Three other modes of send take the same arguments as `MPI_Send` (4.4):

- `MPI_Ssend`, **synchronous**: completes only once the matching receive has started. It behaves at every size as a large message does, which makes it a good test: a program that still runs with every `MPI_Send` made an `MPI_Ssend` does not rely on buffering.
- `MPI_Bsend`, **buffered**: copies into a buffer you attached beforehand (4.6) and returns, whatever the receiver does; it is an error if the buffer is too small.
- `MPI_Rsend`, **ready**: may be started only if the matching receive is already posted; otherwise the program is erroneous.

**Non-blocking** calls start an operation and return at once with a **request**, a handle on the operation in flight (4.7.2). You may not touch the buffer until the request completes, which `MPI_Wait` waits for, for one request, and `MPI_Waitall` for an array of them (4.7.3, 4.7.5). Completing a send means the buffer may be reused; the standard adds that it "does not indicate that the message has been received". The exchange of two ranks, safe at any size:

```c
MPI_Request req[2];
MPI_Irecv(in, n, MPI_DOUBLE, other, 0, MPI_COMM_WORLD, &req[0]);
MPI_Isend(out, n, MPI_DOUBLE, other, 0, MPI_COMM_WORLD, &req[1]);
/* work that touches neither in nor out */
MPI_Waitall(2, req, MPI_STATUSES_IGNORE);
```

or in one call, `MPI_Sendrecv` (4.2.7), which the standard calls "very useful for executing a shift operation across a chain of MPI processes", the ring of this lesson:

```c
MPI_Sendrecv(out, n, MPI_DOUBLE, next, 0, in, n, MPI_DOUBLE, prev, 0,
             MPI_COMM_WORLD, MPI_STATUS_IGNORE);
```
"#,
    )
    .multi(
        "safe",
        "Two ranks each call `MPI_Send` to the other and then `MPI_Recv`. It runs with 1 KiB and hangs with 1 MiB. Which changes make it correct at every size? Tick every one.",
        &[
            "Replace each rank's pair of calls with one `MPI_Sendrecv`.",
            "Post `MPI_Irecv` first, then `MPI_Send`, then `MPI_Wait` on the receive's request.",
            "Use `MPI_Ssend` in place of `MPI_Send`.",
            "Raise Open MPI's eager limit above 1 MiB.",
            "Let rank 0 send and then receive, and rank 1 receive and then send.",
            "Use `MPI_Rsend` in place of `MPI_Send`.",
        ],
        &[0, 1, 4],
        "`MPI_Sendrecv` lets the library order the two halves. Posting the receive first means each send finds a receive waiting, so its rendezvous completes. Ordering by rank breaks the cycle: rank 1's receive is posted while rank 0 sends.

`MPI_Ssend` makes the program hang at every size, which is useful as a test and useless as a fix. Raising the eager limit moves the cliff to the next size, and to another machine whose library or network has another limit; the program stays unsafe. `MPI_Rsend` is erroneous here, because nothing guarantees that the other rank's receive is already posted.",
    )
    .hint("A fix must work even if the library buffers nothing at all.")
    .text(
        &format!(
            r#"
**What a message costs.** The usual model is

t = α + β·n

for a message of n bytes: a **latency** α that every message pays, whatever its size, and a time a byte β, the inverse of the bandwidth. By the model, moving a mebibyte as one message costs α + β·2²⁰, and as 1 024 messages of a kibibyte 1 024·α + β·2²⁰: the same bytes and 1 023 more latencies. With α = 1 µs and β = 0.1 ns a byte (10 GB/s), that is {} µs against {} µs, {} times as long.

The two numbers belong to a network and a library, and are measured, not assumed. Over TCP on the server's loopback, between two threads of the Rust program at the end of this lesson, a ping-pong (a message there and back, many times, halved) gave in two runs:

```
{PING_RUN}
```

About, on two shared cores: α of about 16 to 20 µs, and β of about {} to {} ns a byte from the difference of the two sizes. Each of those messages crossed the kernel twice and woke two threads, the stream's reader and then the rank; the high-speed transports MPI uses between nodes, InfiniBand or LUMI's Slingshot, leave the kernel out of the data path. The figure lets you choose α and β.
"#,
            tidy(one_mib, 2),
            tidy(kib, 2),
            tidy(kib / one_mib, 1),
            tidy(betas[0], 2),
            tidy(betas[1], 2),
        ),
    )
    .figure(
        fig("rank-cost"),
        "A model, not a measurement: 1 MiB moved as messages of one size, each costing α + β·n. Choose the size and the model's α and β. The curve is the share of the time that is latency, against the message size; the dashed line is 10%.",
    )
    .goal(
        "tenpct",
        "With α = 5 µs and β = 0.1 ns a byte, find the smallest message size, as a power of two, at which latency is under 10% of the time.",
        fig("rank-cost"),
        "alpha=5&beta=0.1&under10=1",
        &format!(
            "{}. Latency is under 10% when α < 0.1·(α + β·n), that is when β·n > 9·α, or n > 9 × 5 000 ns ÷ 0.1 ns a byte = 450 000 bytes. The first power of two above that is 2¹⁹ = 524 288 bytes, where latency is {} of the time; at 256 KiB it is still {}.

This is **grain**: how many bytes each message carries. The ratio α ÷ β, here 50 000 bytes, is the size at which a message spends as long on latency as on its bytes, and a program that sends messages much smaller than that measures the network's latency, not its bandwidth. The cure is to batch: send one message with all the boundary values of a step, not one a value, which is the design of the halo exchange two lessons from now.",
            bytes(ten_bytes),
            pct(ten_share),
            pct(ten_below),
        ),
    )
    .hint("Solve α ÷ (α + β·n) < 0.1 for n, then take the next power of two.")
    .about(
        "ringtime",
        &format!(
            "A ring of {qp} ranks passes an 8-byte token round {ql} times. Each message costs α + β·n with α = {qa} µs and β = {qb} ns a byte. How long does it take, in µs?"
        ),
        ring_time,
        0.5,
        "µs",
        &format!(
            "{ql} laps of {qp} ranks is {ring_msgs} messages, and they happen one after another, since each rank waits for the token before it sends. One message is {} µs + 8 × {} ns = {} µs, so the ring takes {ring_msgs} × {} = {} µs.

The bytes are 0.4% of it: a token is all latency. And more ranks make it slower, not faster, because the messages form a chain. That is right for a token and the wrong design for a sum over all ranks, which a tree does in about log₂ P steps; that is the next lesson.",
            tidy(qa, 0),
            tidy(qb, 0),
            tidy(ring_one, 3),
            tidy(ring_one, 3),
            tidy(ring_time, 3),
        ),
    )
    .hint("Count the messages first: every rank sends once a lap. Do any of them overlap in time?")
    .text(
        r#"
**Launching.** `mpirun -n 4 ./ring` starts four copies of the program. In Open MPI 5.0, whose documentation says that `mpirun` and `mpiexec` "are exactly equivalent", it is a thin layer over a runtime, PRRTE, that starts the processes on the machines it was given (`--hostfile`). Inside `MPI_Init` the processes then learn how to reach each other, the documentation's "rendezvous information during MPI_Init", sent over TCP even when the messages themselves later travel over shared memory or InfiniBand. The standard suggests `mpiexec -n <numprocs> <program>` and does not require it (12.5). On a cluster you do not run `mpirun` on the login node yourself: Slurm's `srun` starts the ranks on the nodes it allocated, for Open MPI as `srun --mpi=pmix`. The course *Schedulers: Slurm and Kubernetes* comes later.

**mpi4py** gives Python the same calls. Its tutorial for release 4.1.2 runs scripts with `mpiexec -n 4 python script.py`, and the calls are these (not run here):

```python
from mpi4py import MPI
comm = MPI.COMM_WORLD
comm.send({"lap": 1}, dest=1, tag=11)      # any object: pickled
comm.Send([buf, MPI.INT], dest=1, tag=77)  # a buffer of ints: no pickle
```

The all-lowercase methods pickle any Python object; the methods that start with a capital letter send a buffer, a NumPy array say, at near the speed of C.
"#,
    )
    .text(
        &format!(
            r#"
**The same in Rust.** What you write in the lab and the build is plain Rust, a few dozen lines of it. Each rank owns a `Comm`: a link to every other rank, an inbox, and a queue of messages that arrived before anyone asked for them.

```rust
struct Msg {{ source: usize, tag: u32, data: Vec<u8> }}

impl Comm {{
    /// The first message that fits; None is a wildcard.
    fn recv(&mut self, source: Option<usize>, tag: Option<u32>) -> Msg {{
        let fits = |m: &Msg| {{
            source.is_none_or(|s| s == m.source) && tag.is_none_or(|t| t == m.tag)
        }};
        if let Some(at) = self.unmatched.iter().position(fits) {{
            return self.unmatched.remove(at).unwrap();
        }}
        loop {{
            let m = self.inbox.recv().expect("every sender has gone");
            if fits(&m) {{
                return m;
            }}
            self.unmatched.push_back(m);
        }}
    }}
}}
```

The inbox is the `mpsc::Receiver` of *Threads, locks and channels*, and taking the first message in the queue that fits is the nonovertaking rule, kept because each sender's messages enter the inbox in order. Ranks as threads joined by channels, four of them, two laps, with rank 2 also sending rank 0 a message with tag 1 before the ring starts (rustc 1.99.1, `-O`, run on the server):

```
{CHAN_RUN}
```

Then over TCP. Each rank binds a `TcpListener` to `127.0.0.1:0`, so the system picks a free port; every rank connects to every other, and a thread for each incoming stream reads messages into the inbox, so `recv` does not change. *Addresses, routes and sockets* said that TCP is a stream, not a row of messages, so the program marks its own boundaries with a **length-prefixed frame**: the length of what follows as a `u32`, then the source, the tag and the bytes.

```rust
let mut frame = Vec::with_capacity(12 + data.len());
frame.extend_from_slice(&(8 + data.len() as u32).to_le_bytes()); // what follows
frame.extend_from_slice(&(self.rank as u32).to_le_bytes());
frame.extend_from_slice(&tag.to_le_bytes());
frame.extend_from_slice(data);
stream.write_all(&frame)?;
```

The reader does `read_exact` of 4 bytes, then of as many as they say. Every stream has `set_nodelay(true)`, which disables Nagle's algorithm, so a small frame is not held back. Eight ranks, three laps:

```
{TCP_RUN}
```

Over channels the hello always waits in the queue, because rank 2 put it into rank 0's single inbox before the token could pass. Over TCP it comes on another stream, read by another thread, so on another run the 1 can be a 0: two senders are not ordered.
"#
        ),
    )
    .number(
        "frame",
        "In this frame format, how many bytes does one message of 1 000 `f64` values take on the stream, everything included?",
        frame_len(Q_FRAME) as f64,
        "bytes",
        &format!(
            "The payload is 1 000 × 8 = {} bytes, and the frame adds 4 bytes of length, 4 of source and 4 of tag: {} bytes. The length field holds {}, what follows it, not {}, and both ends must agree on which, or the reader takes the next frame's first bytes for this one's tail and never finds a boundary again.

`to_le_bytes` fixes the byte order, little-endian, so that machines of either endianness read the same number (*Hex, bytes and what memory looks like*). The `f64` values inside the payload need the same care, and MPI's datatypes exist partly for this.",
            Q_FRAME,
            frame_len(Q_FRAME),
            frame_len(Q_FRAME) - 4,
            frame_len(Q_FRAME),
        ),
    )
    .hint("Add the three 4-byte fields to the payload.")
    .text(
        r#"
**What this lacks against MPI.** It is a correct ring, and the lab and the build stand on it, but an MPI library does four things it does not:

- **Datatypes.** `MPI_DOUBLE` tells the library what the bytes are, so that it can convert between machines that represent them differently (4.3), and a derived datatype can send a column of a matrix, every n-th element, without a copy you write.
- **Communicators.** "Messages are always received within the context they were sent" (4.2.3): a library you call can make a communicator of its own, and none of its messages can ever be taken by one of your receives, whatever tags both use. Here every message shares one inbox.
- **Transports.** Within a node Open MPI copies through shared memory, and across nodes it drives InfiniBand or another high-speed network from user space, with no kernel in the path.
- **The launcher.** `mpirun` and `srun` start processes on many machines and tell them how to find each other; here the ranks were threads of one process, which found each other through a `Vec` of addresses.
"#,
    )
    .text(
        r#"
**What you can do now**

- Write an SPMD program with `MPI_Init`, `MPI_Comm_size`, `MPI_Comm_rank`, `MPI_Send`, `MPI_Recv` and `MPI_Finalize`, and launch it with `mpirun` or `srun`.
- Say which message a receive takes, by source, tag, wildcards and the nonovertaking rule, and read its count from the status.
- Predict whether `MPI_Send` returns before the receive, from the size and the library's eager limit, and make an exchange safe at every size with `MPI_Sendrecv` or non-blocking calls.
- Price a message with α + β·n, and choose the grain at which latency stops mattering.
- Build ranks in Rust over channels or TCP, with length-prefixed frames and a queue of unmatched messages.

Next: Collectives: broadcast, reduce, scatter, gather, the operations on all ranks at once.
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

/// `value` to at most `places` decimals, with no trailing zeros, and a
/// true minus sign.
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

/// `value` to three significant digits: "4.17", "0.0694", "100".
fn sig(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return "0".to_owned();
    }
    let places = (2.0 - value.log10().floor()).clamp(0.0, 12.0) as usize;
    tidy(value, places)
}

/// A share as a percentage to one decimal: "8.7%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 1))
}

/// A whole number with its thousands apart: "262 144".
fn whole(value: u64) -> String {
    grouped(u128::from(value))
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A time in µs as people say it.
fn span_us(us: f64) -> String {
    if us >= 1e6 {
        format!("{} s", sig(us / 1e6))
    } else if us >= 1e3 {
        format!("{} ms", sig(us / 1e3))
    } else {
        format!("{} µs", sig(us))
    }
}

/// A count of messages, its thousands apart: "1 024 messages".
fn msgs(k: u64) -> String {
    if k == 1 {
        "1 message".to_owned()
    } else {
        format!("{} messages", whole(k))
    }
}

// A token round a ring.

/// The fewest and most ranks, and the most laps.
const RING_MIN: usize = 2;
const RING_MAX: usize = 8;
const LAPS_MAX: usize = 3;
/// Where the ranks sit, and the circle the messages run on.
const RING_CX: f64 = 200.0;
const RING_CY: f64 = 180.0;
const RING_R: f64 = 122.0;
const ARC_R: f64 = 62.0;

/// One call of a rank's program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingOp {
    Send,
    Recv,
}

/// What rank `rank` calls in `laps` laps: rank 0 sends first, the others
/// receive first.
pub fn ring_ops(rank: usize, laps: usize) -> Vec<RingOp> {
    let pair = if rank == 0 {
        [RingOp::Send, RingOp::Recv]
    } else {
        [RingOp::Recv, RingOp::Send]
    };
    pair.iter().copied().cycle().take(2 * laps).collect()
}

/// The ring, run one tick at a time.
#[derive(Clone, Debug)]
pub struct Ring {
    p: usize,
    laps: usize,
    /// The next call of each rank.
    pc: Vec<usize>,
    /// The token a rank has received and not yet passed on.
    held: Vec<Option<u64>>,
    /// Messages sent and not yet received: from, to, value.
    flight: Vec<(usize, usize, u64)>,
    tick: usize,
    sent: usize,
    playing: bool,
}

impl Ring {
    /// `ranks` (2 to 8) and `laps` (1 to 3).
    pub fn new(spec: &FigureSpec) -> Self {
        let p = spec
            .whole("ranks", 4)
            .clamp(RING_MIN as i64, RING_MAX as i64) as usize;
        let laps = spec.whole("laps", 1).clamp(1, LAPS_MAX as i64) as usize;
        Self::fresh(p, laps)
    }

    fn fresh(p: usize, laps: usize) -> Self {
        Self {
            p,
            laps,
            pc: vec![0; p],
            held: vec![None; p],
            flight: Vec::new(),
            tick: 0,
            sent: 0,
            playing: false,
        }
    }

    fn next_op(&self, rank: usize) -> Option<RingOp> {
        ring_ops(rank, self.laps).get(self.pc[rank]).copied()
    }

    fn prev(&self, rank: usize) -> usize {
        (rank + self.p - 1) % self.p
    }

    /// Whether every rank has made all its calls.
    pub fn done(&self) -> bool {
        (0..self.p).all(|r| self.next_op(r).is_none())
    }

    /// Whether `rank` waits in a receive with nothing to take.
    fn blocked(&self, rank: usize) -> bool {
        let prev = self.prev(rank);
        self.next_op(rank) == Some(RingOp::Recv)
            && !self
                .flight
                .iter()
                .any(|&(from, to, _)| from == prev && to == rank)
    }

    /// One tick: every rank makes at most one call, on what was in flight
    /// when the tick began.
    pub fn step(&mut self) {
        if self.done() {
            return;
        }
        let before = self.flight.clone();
        let mut taken = Vec::new();
        let mut new = Vec::new();
        for r in 0..self.p {
            match self.next_op(r) {
                Some(RingOp::Send) => {
                    let value = self.held[r].unwrap_or(0) + 1;
                    new.push((r, (r + 1) % self.p, value));
                    self.held[r] = None;
                    self.pc[r] += 1;
                    self.sent += 1;
                }
                Some(RingOp::Recv) => {
                    let prev = self.prev(r);
                    if let Some(i) = before
                        .iter()
                        .position(|&(from, to, _)| from == prev && to == r)
                    {
                        taken.push(i);
                        self.held[r] = Some(before[i].2);
                        self.pc[r] += 1;
                    }
                }
                None => {}
            }
        }
        self.flight = before
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !taken.contains(i))
            .map(|(_, m)| m)
            .chain(new)
            .collect();
        self.tick += 1;
    }

    /// The token's value back at rank 0, once the ring is done.
    fn back(&self) -> Option<u64> {
        if self.done() { self.held[0] } else { None }
    }

    fn angle(&self, rank: usize) -> f64 {
        -PI / 2.0 + 2.0 * PI * rank as f64 / self.p as f64
    }

    fn on(r: f64, a: f64) -> (f64, f64) {
        (RING_CX + r * a.cos(), RING_CY + r * a.sin())
    }

    fn code(&self, rank: usize) -> String {
        match self.next_op(rank) {
            Some(RingOp::Send) => format!("send → {}", (rank + 1) % self.p),
            Some(RingOp::Recv) => format!("recv ← {}", self.prev(rank)),
            None => "done".to_owned(),
        }
    }

    fn token_now(&self) -> String {
        if let Some(r) = (0..self.p).find(|r| self.held[*r].is_some()) {
            let v = self.held[r].unwrap_or(0);
            return format!("the token is at rank {r} with the value {v}");
        }
        if let Some(&(from, to, v)) = self.flight.first() {
            return format!(
                "the token is on its way from rank {from} to rank {to} with the value {v}"
            );
        }
        "rank 0 is about to send the token".to_owned()
    }
}

impl Figure for Ring {
    fn size(&self) -> (u32, u32) {
        (400, 334)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "{} ranks, {}: rank 0 sends first, the rest receive first",
                self.p,
                counted(self.laps, "lap", "laps")
            ),
        );
        let step = 2.0 * PI / self.p as f64;
        let d = 0.14;
        for k in 0..self.p {
            let (a1, a2) = (self.angle(k) + d, self.angle(k) + step - d);
            let (x1, y1) = Self::on(ARC_R, a1);
            let (x2, y2) = Self::on(ARC_R, a2);
            svg.path(
                &format!("M{x1:.1} {y1:.1} A{ARC_R} {ARC_R} 0 0 1 {x2:.1} {y2:.1}"),
                "lf-none lf-line",
            );
            svg.arrow(Self::on(ARC_R, a2 - 0.06), (x2, y2), "lf-line");
        }
        for &(from, _, v) in &self.flight {
            let at = Self::on(ARC_R, self.angle(from) + step / 2.0);
            svg.circle(at, 11.0, "lf-on");
            svg.text(
                (at.0, at.1 + 4.0),
                "lf-mid lf-small lf-on-ink",
                &v.to_string(),
            );
        }
        for r in 0..self.p {
            let (x, y) = Self::on(RING_R, self.angle(r));
            let blocked = self.blocked(r);
            let class = if self.held[r].is_some() {
                "lf-c2 lf-chosen"
            } else if blocked {
                "lf-fill-warn"
            } else {
                "lf-box"
            };
            svg.rect((x - 40.0, y - 25.0, 80.0, 50.0), 6.0, class);
            svg.text(
                (x, y - 9.0),
                "lf-mid lf-small lf-bold",
                &format!("rank {r}"),
            );
            svg.text((x, y + 5.0), "lf-mid lf-small lf-mono", &self.code(r));
            let note = match self.held[r] {
                Some(v) => format!("token {v}"),
                None if blocked => "waiting".to_owned(),
                None => String::new(),
            };
            if !note.is_empty() {
                svg.text((x, y + 19.0), "lf-mid lf-small", &note);
            }
        }
        svg.text(
            (RING_CX, RING_CY - 3.0),
            "lf-mid lf-small",
            &format!("tick {}", self.tick),
        );
        svg.text(
            (RING_CX, RING_CY + 13.0),
            "lf-mid lf-small",
            &counted(self.sent, "message", "messages"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "ranks",
                "Ranks",
                (RING_MIN as f64, RING_MAX as f64, 1.0),
                self.p as f64,
                self.p.to_string(),
            ),
            slider(
                "laps",
                "Laps",
                (1.0, LAPS_MAX as f64, 1.0),
                self.laps as f64,
                self.laps.to_string(),
            ),
            button(
                "step",
                if self.done() { "Start again" } else { "Step" },
                true,
            ),
            toggle("play", "Play", self.playing),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("ranks") {
            *self = Self::fresh(
                stop(v, RING_MIN as u32, RING_MAX as u32) as usize,
                self.laps,
            );
        }
        if let Some(v) = action.set("laps") {
            *self = Self::fresh(self.p, stop(v, 1, LAPS_MAX as u32) as usize);
        }
        match action.pressed() {
            Some("step") => {
                if self.done() {
                    *self = Self::fresh(self.p, self.laps);
                } else {
                    self.step();
                }
            }
            Some("play") => {
                if self.done() {
                    *self = Self::fresh(self.p, self.laps);
                    self.playing = true;
                } else {
                    self.playing = !self.playing;
                }
            }
            _ => {}
        }
        if *action == Action::Tick && self.playing {
            self.step();
            if self.done() {
                self.playing = false;
            }
        }
    }

    fn readout(&self) -> String {
        if let Some(v) = self.back() {
            return format!(
                "After tick {} the token is back at rank 0 with the value {v}: {} of {} ranks took {}.",
                self.tick,
                counted(self.laps, "lap", "laps"),
                self.p,
                counted(self.sent, "message", "messages"),
            );
        }
        let waiting = (0..self.p).filter(|r| self.blocked(*r)).count();
        format!(
            "After tick {}, {} sent; {}, and {} in a receive.",
            self.tick,
            if self.sent == 1 {
                "1 message has been".to_owned()
            } else {
                format!("{} messages have been", self.sent)
            },
            self.token_now(),
            if waiting == 1 {
                "1 rank waits".to_owned()
            } else {
                format!("{waiting} ranks wait")
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "ranks" => is(want, self.p as f64),
            "laps" => is(want, self.laps as f64),
            "back" => flag(want, self.back().is_some()),
            "messages" => is(want, self.sent as f64),
            "value" => self.back().is_some_and(|v| is(want, v as f64)),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.playing && !self.done()).then_some(450)
    }
}

// Which message a receive takes.

/// A message waiting at rank 0.
#[derive(Clone, Copy, Debug)]
pub struct Sent {
    pub name: char,
    pub source: usize,
    pub tag: u32,
    pub ints: u32,
}

/// The four messages, in the order they reached rank 0.
pub const SENT: [Sent; 4] = [
    Sent {
        name: 'A',
        source: 1,
        tag: 7,
        ints: 3,
    },
    Sent {
        name: 'B',
        source: 2,
        tag: 5,
        ints: 1,
    },
    Sent {
        name: 'C',
        source: 1,
        tag: 5,
        ints: 2,
    },
    Sent {
        name: 'D',
        source: 2,
        tag: 7,
        ints: 4,
    },
];
const SOURCES: [Option<usize>; 4] = [None, Some(1), Some(2), Some(3)];
const TAGS: [Option<u32>; 4] = [None, Some(5), Some(7), Some(9)];

/// Whether `m` fits a receive of `source` and `tag` (None: a wildcard).
pub fn fits(source: Option<usize>, tag: Option<u32>, m: &Sent) -> bool {
    source.is_none_or(|s| s == m.source) && tag.is_none_or(|t| t == m.tag)
}

fn wild<T: ToString>(v: Option<T>) -> String {
    v.map_or_else(|| "any".to_owned(), |v| v.to_string())
}

/// Rank 0's receives against the four messages.
#[derive(Clone, Debug)]
pub struct Match {
    source: usize,
    tag: usize,
    /// Each receive posted: its source, its tag and the message it took.
    posted: Vec<(Option<usize>, Option<u32>, Option<usize>)>,
}

impl Match {
    pub fn new(_spec: &FigureSpec) -> Self {
        Self {
            source: 0,
            tag: 0,
            posted: Vec::new(),
        }
    }

    /// Whether the last receive took nothing: it waits forever.
    pub fn stuck(&self) -> bool {
        self.posted.last().is_some_and(|p| p.2.is_none())
    }

    fn taken_by(&self, m: usize) -> Option<usize> {
        self.posted.iter().position(|p| p.2 == Some(m))
    }

    /// Post a receive of `source` and `tag`: it takes the earliest message
    /// left that fits.
    pub fn post(&mut self, source: Option<usize>, tag: Option<u32>) {
        if self.stuck() {
            return;
        }
        let m =
            (0..SENT.len()).find(|m| self.taken_by(*m).is_none() && fits(source, tag, &SENT[*m]));
        self.posted.push((source, tag, m));
    }

    /// Whether a message was taken before an earlier one from its sender.
    pub fn overtaken(&self) -> bool {
        (0..SENT.len()).any(|j| {
            (0..j).any(|i| {
                SENT[i].source == SENT[j].source
                    && self
                        .taken_by(j)
                        .is_some_and(|rj| self.taken_by(i).is_none_or(|ri| ri > rj))
            })
        })
    }

    fn taken(&self) -> usize {
        self.posted.iter().filter(|p| p.2.is_some()).count()
    }
}

impl Figure for Match {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            "Rank 1 sent A, then C. Rank 2 sent B, then D. Rank 3 sent nothing.",
        );
        svg.text(
            (8.0, 38.0),
            "lf-small lf-bold",
            "Arrived at rank 0, in order",
        );
        svg.text((206.0, 38.0), "lf-small lf-bold", "Receives rank 0 posted");
        for (i, m) in SENT.iter().enumerate() {
            let y = 46.0 + i as f64 * 54.0;
            let by = self.taken_by(i);
            svg.rect(
                (8.0, y, 188.0, 46.0),
                6.0,
                if by.is_some() { "lf-box" } else { "lf-c1" },
            );
            let head = format!("{}: from rank {}, tag {}", m.name, m.source, m.tag);
            let muted = if by.is_some() { " lf-muted" } else { "" };
            svg.text((16.0, y + 19.0), &format!("lf-small lf-bold{muted}"), &head);
            let line = match by {
                Some(k) => format!("taken by receive {}", k + 1),
                None => format!("{} ints, {} bytes", m.ints, m.ints * 4),
            };
            svg.text((16.0, y + 36.0), &format!("lf-small{muted}"), &line);
        }
        for (k, (s, t, m)) in self.posted.iter().enumerate() {
            let y = 46.0 + k as f64 * 44.0;
            svg.rect(
                (206.0, y, 186.0, 36.0),
                6.0,
                if m.is_some() { "lf-c2" } else { "lf-fill-bad" },
            );
            svg.text(
                (214.0, y + 15.0),
                "lf-small lf-mono",
                &format!("{}. source {}, tag {}", k + 1, wild(*s), wild(*t)),
            );
            let line = match m {
                Some(i) => format!("took {}", SENT[*i].name),
                None => "nothing fits: waits forever".to_owned(),
            };
            svg.text(
                (214.0, y + 30.0),
                if m.is_some() {
                    "lf-small"
                } else {
                    "lf-small lf-bold"
                },
                &line,
            );
        }
        if self.posted.is_empty() {
            svg.text(
                (214.0, 64.0),
                "lf-small lf-muted",
                "none yet: choose and post",
            );
        }
        match self.posted.last() {
            Some((_, _, Some(i))) => {
                let m = SENT[*i];
                svg.text(
                    (8.0, 286.0),
                    "lf-small",
                    &format!(
                        "Status of receive {}: MPI_SOURCE {}, MPI_TAG {}",
                        self.posted.len(),
                        m.source,
                        m.tag
                    ),
                );
                svg.text(
                    (8.0, 304.0),
                    "lf-small",
                    &format!("MPI_Get_count with MPI_INT gives {}", m.ints),
                );
            }
            Some((_, _, None)) => {
                svg.text(
                    (8.0, 286.0),
                    "lf-small lf-bad",
                    "The receive blocks: no status, ever.",
                );
            }
            None => {}
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("source", "Source", &["any", "1", "2", "3"], self.source),
            pick("tag", "Tag", &["any", "5", "7", "9"], self.tag),
            button("post", "Post the receive", !self.stuck()),
            button("again", "Start again", !self.posted.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("source") {
            self.source = i.min(SOURCES.len() - 1);
        }
        if let Some(i) = action.picked("tag") {
            self.tag = i.min(TAGS.len() - 1);
        }
        match action.pressed() {
            Some("post") => self.post(SOURCES[self.source], TAGS[self.tag]),
            Some("again") => self.posted.clear(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        if self.posted.is_empty() {
            return "Four messages wait at rank 0 in the order A, B, C, D, and no receive has been posted yet.".to_owned();
        }
        let took: Vec<String> = self
            .posted
            .iter()
            .filter_map(|p| p.2.map(|i| SENT[i].name.to_string()))
            .collect();
        let left: Vec<String> = (0..SENT.len())
            .filter(|m| self.taken_by(*m).is_none())
            .map(|m| SENT[m].name.to_string())
            .collect();
        let mut out = format!(
            "Rank 0 posted {} and took {}; {} still waiting.",
            counted(self.posted.len(), "receive", "receives"),
            if took.is_empty() {
                "nothing".to_owned()
            } else {
                took.join(", ")
            },
            if left.is_empty() {
                "no message is".to_owned()
            } else {
                format!(
                    "{} {}",
                    left.join(", "),
                    if left.len() == 1 { "is" } else { "are" }
                )
            },
        );
        if let Some((s, t, None)) = self.posted.last() {
            let _ = write!(
                out,
                " Its last receive, source {} and tag {}, matches nothing left and no rank will send again: it waits forever.",
                wild(*s),
                wild(*t)
            );
        }
        if self.overtaken() {
            out.push_str(
                " A message was taken before an earlier one from the same sender, which the tags allow.",
            );
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "overtaken" => flag(want, self.overtaken()),
            "stuck" => flag(want, self.stuck()),
            "taken" => is(want, self.taken() as f64),
            _ => false,
        })
    }
}

// Eager against rendezvous.

/// The model's latency, in µs, and time a byte, in µs.
const ALPHA_E: f64 = 2.0;
const BETA_E: f64 = 0.000_25;
/// The eager limits on offer: Open MPI 5.0.8's shared memory, with single
/// copy, and TCP.
const LIMITS: [f64; 3] = [4096.0, 32_768.0, 65_536.0];
const LATE_MAX: u32 = 200;

/// When things happen to one send and its receive, in µs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times {
    pub eager: bool,
    /// When `MPI_Send` returns.
    pub send_back: f64,
    /// When `MPI_Recv` returns.
    pub recv_done: f64,
    /// How long the send waited for the receive to be posted.
    pub wait: f64,
    /// When the receiver answered a rendezvous (0 for eager).
    pub ready: f64,
    /// When the data began to move.
    pub start: f64,
}

/// A message of `n` bytes, an eager limit, and a receive posted at `late`.
pub fn protocol(n: f64, limit: f64, late: f64) -> Times {
    if n <= limit {
        let arrive = ALPHA_E + BETA_E * n;
        Times {
            eager: true,
            send_back: BETA_E * n,
            recv_done: late.max(arrive),
            wait: 0.0,
            ready: 0.0,
            start: 0.0,
        }
    } else {
        let ready = late.max(ALPHA_E);
        let start = ready + ALPHA_E;
        let send_back = start + BETA_E * n;
        Times {
            eager: false,
            send_back,
            recv_done: send_back + ALPHA_E,
            wait: (late - ALPHA_E).max(0.0),
            ready,
            start,
        }
    }
}

/// A send against its receive.
#[derive(Clone, Debug)]
pub struct Eager {
    exp: u32,
    limit: usize,
    late: u32,
}

impl Eager {
    /// `size` in bytes (to the power of two below it), `limit` in bytes
    /// and `late` in µs.
    pub fn new(spec: &FigureSpec) -> Self {
        let size = spec.number("size", 1024.0).max(1.0);
        let limit = spec.number("limit", 65_536.0);
        Self {
            exp: stop(size.log2().floor(), 0, 20),
            limit: LIMITS
                .iter()
                .position(|l| (*l - limit).abs() < 0.5)
                .unwrap_or(2),
            late: stop(spec.number("late", 0.0) / 10.0, 0, LATE_MAX / 10) * 10,
        }
    }

    fn n(&self) -> f64 {
        2f64.powi(self.exp as i32)
    }

    fn times(&self) -> Times {
        protocol(self.n(), LIMITS[self.limit], f64::from(self.late))
    }

    fn scale(&self) -> f64 {
        let t = self.times();
        let top = t.recv_done.max(f64::from(self.late)) * 1.05;
        [5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0]
            .into_iter()
            .find(|s| *s >= top)
            .unwrap_or(1000.0)
    }
}

impl Figure for Eager {
    fn size(&self) -> (u32, u32) {
        (400, 286)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let t = self.times();
        let late = f64::from(self.late);
        let tmax = self.scale();
        let x = |time: f64| 64.0 + time / tmax * 320.0;
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "A message of {}, eager limit {}: {}",
                bytes(self.n()),
                bytes(LIMITS[self.limit]),
                if t.eager { "eager" } else { "rendezvous" }
            ),
        );
        svg.text(
            (8.0, 33.0),
            "lf-small lf-bold",
            &format!(
                "MPI_Send returns at {} µs; the receive is posted at {} µs",
                sig(t.send_back),
                self.late
            ),
        );
        svg.text((8.0, 88.0), "lf-small lf-bold", "rank 0");
        svg.text((8.0, 178.0), "lf-small lf-bold", "rank 1");
        svg.text((64.0, 66.0), "lf-small lf-muted", "MPI_Send");
        let w0 = (x(t.send_back) - x(0.0)).max(3.0);
        svg.rect((x(0.0), 72.0, w0, 24.0), 3.0, "lf-c1");
        if t.wait > 0.0 && w0 >= 150.0 {
            svg.text(
                (x(0.0) + 6.0, 88.0),
                "lf-small",
                &format!("waits {} µs for rank 1", sig(t.wait)),
            );
        } else if x(t.send_back) < 230.0 {
            svg.text(
                (x(t.send_back) + 6.0, 88.0),
                "lf-small",
                "returned: buffer free",
            );
        }
        if self.late > 0 {
            let w = x(late) - x(0.0);
            svg.rect((x(0.0), 162.0, w, 24.0), 3.0, "lf-soft");
            if w >= 80.0 {
                svg.text((x(0.0) + 6.0, 178.0), "lf-small", "computing");
            }
        }
        svg.text((x(late), 202.0), "lf-small lf-muted", "MPI_Recv");
        svg.rect(
            (x(late), 162.0, (x(t.recv_done) - x(late)).max(3.0), 24.0),
            3.0,
            "lf-c2",
        );
        if t.eager {
            let arrive = ALPHA_E + BETA_E * self.n();
            svg.arrow((x(0.0), 96.0), (x(arrive), 160.0), "lf-accent-line");
        } else {
            svg.arrow((x(0.0), 96.0), (x(ALPHA_E), 160.0), "lf-line lf-thin");
            svg.arrow(
                (x(t.ready), 160.0),
                (x(t.ready + ALPHA_E), 98.0),
                "lf-line lf-thin",
            );
            svg.arrow(
                (x(t.start), 96.0),
                (x(t.recv_done), 160.0),
                "lf-accent-line",
            );
        }
        svg.line((x(0.0), 222.0), (x(tmax), 222.0), "lf-rule");
        for (time, class) in [(0.0, "lf-mid"), (tmax / 2.0, "lf-mid"), (tmax, "lf-end")] {
            svg.line((x(time), 218.0), (x(time), 226.0), "lf-line");
            svg.text(
                (x(time), 240.0),
                &format!("{class} lf-small lf-muted"),
                &format!("{} µs", tidy(time, 1)),
            );
        }
        svg.text(
            (8.0, 260.0),
            "lf-small lf-muted",
            if t.eager {
                "Thick arrow: the data, written into rank 1's buffer."
            } else {
                "Thin arrows: the request and the answer. Thick: the data."
            },
        );
        svg.text(
            (8.0, 278.0),
            "lf-small",
            &if t.wait > 0.0 {
                format!("MPI_Send waited {} µs for the receive.", sig(t.wait))
            } else {
                "MPI_Send did not wait for rank 1.".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Message",
                (0.0, 20.0, 1.0),
                f64::from(self.exp),
                bytes(self.n()),
            ),
            pick(
                "limit",
                "Eager limit",
                &["4 KiB", "32 KiB", "64 KiB"],
                self.limit,
            ),
            slider(
                "late",
                "Receive posted at",
                (0.0, f64::from(LATE_MAX), 10.0),
                f64::from(self.late),
                format!("{} µs", self.late),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.exp = stop(v, 0, 20);
        }
        if let Some(i) = action.picked("limit") {
            self.limit = i.min(LIMITS.len() - 1);
        }
        if let Some(v) = action.set("late") {
            self.late = stop(v / 10.0, 0, LATE_MAX / 10) * 10;
        }
    }

    fn readout(&self) -> String {
        let t = self.times();
        format!(
            "A message of {} under an eager limit of {} goes {}: MPI_Send returns at {} µs, {} rank 1 posts its receive at {} µs, and the receive completes at {} µs{}.",
            bytes(self.n()),
            bytes(LIMITS[self.limit]),
            if t.eager { "eagerly" } else { "by rendezvous" },
            sig(t.send_back),
            if t.send_back < f64::from(self.late) {
                "before"
            } else {
                "after"
            },
            self.late,
            sig(t.recv_done),
            if t.wait > 0.0 {
                format!(", after the send waited {} µs", sig(t.wait))
            } else {
                String::new()
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let t = self.times();
        all_wanted(goal, |key, want| match key {
            "before" => flag(want, t.send_back < f64::from(self.late)),
            "waited" => flag(want, t.wait > 0.0),
            "eager" => flag(want, t.eager),
            "limit" => is(want, LIMITS[self.limit]),
            "late" => is(want, f64::from(self.late)),
            "size" => is(want, self.n()),
            _ => false,
        })
    }
}

// The cost of a mebibyte.

/// The bytes moved: 1 MiB.
const TOTAL: f64 = 1_048_576.0;
/// The latencies on offer, in µs, and the times a byte, in ns.
const ALPHAS: [f64; 3] = [1.0, 5.0, 50.0];
const BETAS: [f64; 2] = [0.1, 1.0];

/// The time, in µs, to move 1 MiB in messages of `n` bytes.
pub fn total_us(n: f64, alpha: f64, beta: f64) -> f64 {
    (TOTAL / n) * (alpha + beta * n / 1000.0)
}

/// The share of one message's time that is latency.
pub fn latency_share(n: f64, alpha: f64, beta: f64) -> f64 {
    alpha / (alpha + beta * n / 1000.0)
}

/// Whether 2^`exp` is the smallest power of two with latency under 10%.
pub fn under_ten(exp: u32, alpha: f64, beta: f64) -> bool {
    let n = 2f64.powi(exp as i32);
    latency_share(n, alpha, beta) < 0.1 && (exp == 0 || latency_share(n / 2.0, alpha, beta) >= 0.1)
}

/// 1 MiB in messages of one size.
#[derive(Clone, Debug)]
pub struct Cost {
    exp: u32,
    alpha: usize,
    beta: usize,
}

impl Cost {
    /// `size` in bytes (to the power of two below it), `alpha` in µs and
    /// `beta` in ns a byte.
    pub fn new(spec: &FigureSpec) -> Self {
        let size = spec.number("size", 1024.0).max(1.0);
        let alpha = spec.number("alpha", 1.0);
        let beta = spec.number("beta", 0.1);
        Self {
            exp: stop(size.log2().floor(), 0, 20),
            alpha: ALPHAS
                .iter()
                .position(|a| (*a - alpha).abs() < 1e-9)
                .unwrap_or(0),
            beta: BETAS
                .iter()
                .position(|b| (*b - beta).abs() < 1e-9)
                .unwrap_or(0),
        }
    }

    fn n(&self) -> f64 {
        2f64.powi(self.exp as i32)
    }

    fn ab(&self) -> (f64, f64) {
        (ALPHAS[self.alpha], BETAS[self.beta])
    }

    fn x(exp: f64) -> f64 {
        52.0 + exp / 20.0 * 320.0
    }

    fn y(share: f64) -> f64 {
        240.0 - share * 170.0
    }
}

impl Figure for Cost {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (a, b) = self.ab();
        let n = self.n();
        let k = (TOTAL / n) as u64;
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "1 MiB as {} of {}; α {} µs, β {} ns a byte",
                msgs(k),
                bytes(n),
                tidy(a, 0),
                tidy(b, 1)
            ),
        );
        svg.text(
            (8.0, 33.0),
            "lf-small lf-bold",
            &format!(
                "total {}: latency {}, bytes {}",
                span_us(total_us(n, a, b)),
                span_us(k as f64 * a),
                span_us(TOTAL * b / 1000.0),
            ),
        );
        svg.text(
            (8.0, 50.0),
            "lf-small",
            &format!("latency is {} of the time", pct(latency_share(n, a, b))),
        );
        for (s, word) in [(0.0, "0%"), (0.5, "50%"), (1.0, "100%")] {
            svg.line((52.0, Self::y(s)), (372.0, Self::y(s)), "lf-rule");
            svg.text((46.0, Self::y(s) + 4.0), "lf-end lf-small lf-muted", word);
        }
        svg.line(
            (52.0, Self::y(0.1)),
            (372.0, Self::y(0.1)),
            "lf-accent-line lf-dash",
        );
        svg.text(
            (46.0, Self::y(0.1) + 4.0),
            "lf-end lf-small lf-accent",
            "10%",
        );
        let mut d = String::new();
        for step in 0..=80 {
            let e = f64::from(step) * 0.25;
            let s = latency_share(2f64.powf(e), a, b);
            let cmd = if d.is_empty() { 'M' } else { 'L' };
            let _ = write!(d, "{cmd}{:.1} {:.1} ", Self::x(e), Self::y(s));
        }
        svg.path(d.trim_end(), "lf-none lf-good-line");
        svg.circle(
            (
                Self::x(f64::from(self.exp)),
                Self::y(latency_share(n, a, b)),
            ),
            5.0,
            "lf-dot",
        );
        for (e, word) in [
            (0.0, "1 B"),
            (5.0, "32 B"),
            (10.0, "1 KiB"),
            (15.0, "32 KiB"),
            (20.0, "1 MiB"),
        ] {
            svg.text((Self::x(e), 258.0), "lf-mid lf-small lf-muted", word);
        }
        svg.text(
            (220.0, 280.0),
            "lf-mid lf-small lf-muted",
            "message size; the share of the time that is latency",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Message",
                (0.0, 20.0, 1.0),
                f64::from(self.exp),
                bytes(self.n()),
            ),
            pick("alpha", "α", &["1 µs", "5 µs", "50 µs"], self.alpha),
            pick("beta", "β", &["0.1 ns/B", "1 ns/B"], self.beta),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.exp = stop(v, 0, 20);
        }
        if let Some(i) = action.picked("alpha") {
            self.alpha = i.min(ALPHAS.len() - 1);
        }
        if let Some(i) = action.picked("beta") {
            self.beta = i.min(BETAS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let (a, b) = self.ab();
        let n = self.n();
        let k = (TOTAL / n) as u64;
        format!(
            "Moving 1 MiB as {} of {} with α = {} µs and β = {} ns a byte takes {}, of which latency is {}.",
            msgs(k),
            bytes(n),
            tidy(a, 0),
            tidy(b, 1),
            span_us(total_us(n, a, b)),
            pct(latency_share(n, a, b)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (a, b) = self.ab();
        all_wanted(goal, |key, want| match key {
            "alpha" => is(want, a),
            "beta" => is(want, b),
            "under10" => flag(want, under_ten(self.exp, a, b)),
            "size" => is(want, self.n()),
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

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = messages();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert!((9..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 3);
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
        let answer = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .map(|q| q.answer.clone())
        };
        assert!(
            matches!(answer(".getcount"), Some(Answer::Number { value, .. }) if value == 1000.0)
        );
        assert!(matches!(answer(".frame"), Some(Answer::Number { value, .. }) if value == 8012.0));
        assert!(
            matches!(answer(".ringtime"), Some(Answer::Number { value, .. }) if (value - 96.384).abs() < 1e-9)
        );
        // The quoted runs say what the text says of them.
        assert_eq!(LUMI_NODES * LUMI_CORES, 262_144);
        assert!(CHAN_RUN.contains("lap 2: token back at rank 0 from rank 3, value 8"));
        assert!(TCP_RUN.contains("lap 3: token back at rank 0 from rank 7, value 24"));
        assert!(CHAN_RUN.ends_with("(1 waiting unmatched before it)"));
        for (small, large) in PING {
            assert!(PING_RUN.contains(&format!("8 bytes: 2000 round trips, {small} us one way")));
            assert!(PING_RUN.contains(&format!(
                "1048576 bytes: 50 round trips, {large} us one way"
            )));
        }
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(frame_len(8000), 8012);
        let one = total_us(1_048_576.0, 1.0, 0.1);
        let many = total_us(1024.0, 1.0, 0.1);
        assert!((one - 105.8576).abs() < 1e-9, "{one}");
        assert!((many - 1128.8576).abs() < 1e-9, "{many}");
        assert_eq!(tidy(many / one, 1), "10.7");
        // Latency under 10% from 2^19 with α = 5 µs, β = 0.1 ns.
        let first: Vec<u32> = (0..=20).filter(|e| under_ten(*e, 5.0, 0.1)).collect();
        assert_eq!(first, vec![19]);
        assert_eq!(pct(latency_share(524_288.0, 5.0, 0.1)), "8.7%");
        assert_eq!(pct(latency_share(262_144.0, 5.0, 0.1)), "16%");
        // The ring question.
        let (p, l, n, a, b) = Q_RING;
        assert!((p * l * (a + b * n / 1000.0) - 96.384).abs() < 1e-9);
        // The ping-pong's β, in ns a byte.
        let betas: Vec<String> = PING
            .iter()
            .map(|(s, l)| tidy((l - s) / 1_048_576.0 * 1000.0, 2))
            .collect();
        assert_eq!(betas, ["0.35", "0.44"]);
        // The eager figure's numbers quoted in the explanations.
        let e = protocol(65_536.0, 65_536.0, 100.0);
        assert!(e.eager && (e.send_back - 16.384).abs() < 1e-9);
        let r = protocol(131_072.0, 65_536.0, 100.0);
        assert!(!r.eager);
        assert!((r.wait - 98.0).abs() < 1e-9);
        assert!((r.send_back - 134.768).abs() < 1e-9);
        let r = protocol(1_048_576.0, 65_536.0, 100.0);
        assert!((r.send_back - 364.144).abs() < 1e-9);
        let e = protocol(1024.0, 65_536.0, 100.0);
        assert!((e.send_back - 0.256).abs() < 1e-9);
    }

    #[test]
    fn the_ring_takes_p_times_laps_messages() {
        for p in RING_MIN..=RING_MAX {
            for laps in 1..=LAPS_MAX {
                let mut r = Ring::fresh(p, laps);
                let mut ticks = 0;
                while !r.done() {
                    r.step();
                    ticks += 1;
                    assert!(ticks <= 100);
                }
                assert_eq!(ticks, 2 * p * laps);
                assert_eq!(r.sent, p * laps);
                assert_eq!(r.back(), Some((p * laps) as u64));
                assert!(r.flight.is_empty());
            }
        }
        assert_eq!(
            ring_ops(0, 2),
            [RingOp::Send, RingOp::Recv, RingOp::Send, RingOp::Recv]
        );
        assert_eq!(ring_ops(3, 1), [RingOp::Recv, RingOp::Send]);
    }

    #[test]
    fn the_ring_goal_is_two_laps_of_five() {
        let mut r = Ring::new(&fig("rank-ring"));
        let goal = "ranks=5&laps=2&back=1";
        assert!(!r.reached(goal));
        assert!(r.readout().contains("rank 0 is about to send the token"));
        assert!(r.readout().contains("3 ranks wait"));
        r.act(&set("ranks", 5.0));
        r.act(&set("laps", 2.0));
        r.act(&press("step"));
        // After one tick the token is between rank 0 and rank 1.
        let shown = r.draw();
        assert!(shown.contains("recv ← 0") && shown.contains("recv ← 4"));
        assert!(
            r.readout()
                .contains("1 message has been sent; the token is on its way from rank 0 to rank 1 with the value 1, and 4 ranks wait")
        );
        for _ in 1..20 {
            assert!(!r.reached(goal));
            r.act(&press("step"));
        }
        assert!(r.reached(goal));
        assert!(r.reached("messages=10&value=10"));
        assert!(r.readout().contains(
            "After tick 20 the token is back at rank 0 with the value 10: 2 laps of 5 ranks took 10 messages."
        ));
        let shown = r.draw();
        assert!(shown.contains("tick 20") && shown.contains("10 messages"));
        assert!(shown.contains("token 10"));
        // Pressing again starts over.
        r.act(&press("step"));
        assert!(!r.reached(goal) && r.tick == 0);
        // Playing ticks by itself and stops at the end.
        r.act(&press("play"));
        assert_eq!(r.ticking(), Some(450));
        for _ in 0..20 {
            r.act(&Action::Tick);
        }
        assert!(r.reached(goal));
        assert_eq!(r.ticking(), None);
    }

    #[test]
    fn a_receive_takes_the_earliest_that_fits() {
        let mut m = Match::new(&fig("rank-match"));
        m.post(None, None);
        m.post(Some(1), None);
        assert_eq!(m.posted[0].2, Some(0));
        assert_eq!(m.posted[1].2, Some(2));
        assert!(!m.overtaken());
        // Any source, tag 5 takes B, from rank 2, before C.
        let mut m = Match::new(&fig("rank-match"));
        m.post(None, Some(5));
        assert_eq!(m.posted[0].2, Some(1));
        assert!(!m.overtaken());
        m.post(None, Some(5));
        assert_eq!(m.posted[1].2, Some(2));
        assert!(m.overtaken(), "C taken while A waits");
        // Receives in arrival order never overtake.
        let mut m = Match::new(&fig("rank-match"));
        for _ in 0..4 {
            m.post(None, None);
        }
        assert!(!m.overtaken() && !m.stuck());
        m.post(None, None);
        assert!(m.stuck());
        m.post(None, None);
        assert_eq!(m.posted.len(), 5, "a stuck rank posts nothing more");
    }

    #[test]
    fn the_match_goals_are_reached_by_posting() {
        let mut m = Match::new(&fig("rank-match"));
        assert!(!m.reached("overtaken=1") && !m.reached("stuck=1"));
        m.act(&choose("source", 1));
        m.act(&choose("tag", 1));
        m.act(&press("post"));
        assert!(m.reached("overtaken=1"));
        let shown = m.draw();
        assert!(shown.contains("1. source 1, tag 5"), "{shown}");
        assert!(shown.contains("took C") && shown.contains("taken by receive 1"));
        assert!(shown.contains("MPI_SOURCE 1, MPI_TAG 5"));
        assert!(shown.contains("MPI_Get_count with MPI_INT gives 2"));
        assert!(m.readout().contains("took C; A, B, D are still waiting"));
        m.act(&press("again"));
        assert!(!m.reached("overtaken=1"));
        m.act(&choose("source", 0));
        m.act(&choose("tag", 3));
        m.act(&press("post"));
        assert!(m.reached("stuck=1"));
        assert!(m.draw().contains("nothing fits: waits forever"));
        assert!(
            m.readout()
                .contains("source any and tag 9, matches nothing left")
        );
        assert!(matches!(
            m.controls()[2],
            Control::Button { enabled: false, .. }
        ));
        // Source 3 sent nothing either.
        m.act(&press("again"));
        m.act(&choose("source", 3));
        m.act(&choose("tag", 0));
        m.act(&press("post"));
        assert!(m.reached("stuck=1&taken=0"));
    }

    #[test]
    fn eager_returns_early_and_rendezvous_waits() {
        // Eager: the send returns when written, whatever the receiver does.
        let e = protocol(1024.0, 65_536.0, 150.0);
        assert!(e.eager && e.wait == 0.0);
        assert!((e.recv_done - 150.0).abs() < 1e-9);
        // Rendezvous with the receive posted at once still pays two
        // latencies before the data.
        let r = protocol(1_048_576.0, 65_536.0, 0.0);
        assert!(!r.eager && r.wait == 0.0);
        assert!((r.send_back - (4.0 + 262.144)).abs() < 1e-9);
        assert!((r.recv_done - r.send_back - ALPHA_E).abs() < 1e-9);
        // The limit decides: 8 KiB is eager over TCP and not in shared memory.
        assert!(protocol(8192.0, 65_536.0, 0.0).eager);
        assert!(!protocol(8192.0, 4096.0, 0.0).eager);
    }

    #[test]
    fn the_eager_goals_need_the_right_side_of_the_limit() {
        let before = "before=1&limit=65536&late=100";
        let waits = "waited=1&limit=65536&late=100";
        let mut e = Eager::new(&fig("rank-eager").set("late", "100").set("size", "1048576"));
        assert!(!e.reached(before));
        assert!(e.reached(waits));
        e.act(&set("size", 17.0));
        assert!(!e.reached(before));
        e.act(&set("size", 16.0));
        assert!(e.reached(before) && e.reached("eager=1&size=65536"));
        assert!(
            e.readout()
                .contains("returns at 16.4 µs, before rank 1 posts")
        );
        let mut e = Eager::new(&fig("rank-eager").set("late", "100").set("size", "1024"));
        assert!(!e.reached(waits));
        assert!(e.reached(before));
        e.act(&set("size", 17.0));
        assert!(e.reached(waits));
        let shown = e.draw();
        assert!(shown.contains("rendezvous") && shown.contains("waits 98 µs for rank 1"));
        assert!(shown.contains("MPI_Send waited 98 µs for the receive."));
        // A receive posted at once: nothing to wait for.
        e.act(&set("late", 0.0));
        assert!(!e.reached("waited=1"));
        // The shared-memory limit makes 8 KiB a rendezvous.
        e.act(&set("late", 100.0));
        e.act(&set("size", 13.0));
        assert!(!e.reached("waited=1"));
        e.act(&choose("limit", 0));
        assert!(e.reached("waited=1&limit=4096"));
    }

    #[test]
    fn the_cost_goal_is_half_a_mebibyte() {
        let mut c = Cost::new(&fig("rank-cost"));
        let goal = "alpha=5&beta=0.1&under10=1";
        assert!(!c.reached(goal));
        assert!(
            c.readout().replace('\u{202f}', " ").contains(
                "1 024 messages of 1 KiB with α = 1 µs and β = 0.1 ns a byte takes 1.13 ms"
            )
        );
        c.act(&choose("alpha", 1));
        let mut hits = Vec::new();
        for e in 0..=20 {
            c.act(&set("size", f64::from(e)));
            if c.reached(goal) {
                hits.push(e);
            }
        }
        assert_eq!(hits, vec![19]);
        c.act(&set("size", 19.0));
        let shown = c.draw();
        assert!(shown.contains("latency is 8.7% of the time"), "{shown}");
        assert!(shown.contains("1 MiB as 2 messages of 512 KiB"));
        // One message of 1 MiB at the defaults.
        let mut c = Cost::new(&fig("rank-cost"));
        c.act(&set("size", 20.0));
        assert!(c.draw().contains("1 MiB as 1 message of 1 MiB"));
        assert!(c.readout().contains("takes 106 µs"));
    }
}
