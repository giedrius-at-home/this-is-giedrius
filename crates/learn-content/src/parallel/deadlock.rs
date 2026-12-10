//! Lesson 7: deadlock and how to design it out.
//!
//! Its figures: three threads and three locks, stepped by hand, with the
//! graph of who holds and who waits drawn live and every order of their
//! lock calls checked; five philosophers at a table under three strategies
//! and two schedulers; a ring of ranks whose order of send and receive you
//! set, run against an eager limit; and two peers that write before they
//! read, through buffers of a stated size.

use std::f64::consts::PI;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![deadlock()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "dlock-graph" => Box::new(Graph::new(spec)),
        "dlock-philosophers" => Box::new(Table::new(spec)),
        "dlock-ranks" => Box::new(Ranks::new(spec)),
        "dlock-buffers" => Box::new(Buffers::new(spec)),
        _ => return None,
    })
}

/// `locks opposite`, `ordered`, `trylock` and `owner`: two threads, two
/// accounts, a million transfers each (rustc 1.99.1, `-O`, run here).
const LOCKS_RUN: &str = "opposite: no progress for 500 ms: thread 1 at 96450 and thread 2 at 60691 of 1000000 transfers; deadlock
opposite: no progress for 500 ms: thread 1 at 22110 and thread 2 at 96851 of 1000000 transfers; deadlock
ordered: both threads finished 1000000 transfers in 150 ms, 0 retries
trylock: both threads finished 1000000 transfers in 81 ms, 59214 retries
owner: both threads finished 1000000 transfers in 351 ms, 0 retries";

/// `philo naive` and `philo ordered`: five threads, five mutexes.
const PHILO_RUN: &str = "$ for i in 1 2 3 4 5 6; do timeout 20 ./philo naive; done
all 500000 meals eaten in 14 ms
no meal for 500 ms after 114741 meals: deadlock
no meal for 500 ms after 80292 meals: deadlock
no meal for 500 ms after 92323 meals: deadlock
no meal for 500 ms after 135923 meals: deadlock
all 500000 meals eaten in 15 ms
$ for i in 1 2 3 4 5 6; do timeout 20 ./philo ordered; done
all 500000 meals eaten in 15 ms
all 500000 meals eaten in 15 ms
all 500000 meals eaten in 14 ms
all 500000 meals eaten in 14 ms
all 500000 meals eaten in 16 ms
all 500000 meals eaten in 26 ms";

/// `peers write-first` and `peers reader-first` on 127.0.0.1.
const PEERS_RUN: &str = "$ timeout 20 ./peers write-first
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
16384 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
32768 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
65536 bytes: both peers finished in 12 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
131072 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
262144 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
524288 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
1048576 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
2097152 bytes: both peers finished in 10 ms
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
4194304 bytes: hung for 1 s; peer A had handed 2686976 bytes to the kernel, peer B 2686976
  at the hang: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on peer A's socket
$ timeout 20 ./peers reader-first
  at the start: SO_SNDBUF 2626560 and SO_RCVBUF 131072 on each socket
16777216 bytes: both peers finished in 20 ms";

/// What the server's `/proc/sys/net` said (read on 9 December 2026).
const PROC_NET: &str = "$ cat /proc/sys/net/ipv4/tcp_wmem /proc/sys/net/ipv4/tcp_rmem
4096	16384	4194304
4096	131072	33554432
$ cat /proc/sys/net/core/wmem_max /proc/sys/net/core/rmem_max
4194304
4194304";

/// The numbers of the peers run.
const SNDBUF_SEEN: u64 = 2_626_560;
const RCVBUF_SEEN: u64 = 131_072;
const HANDED: u64 = 2_686_976;

fn deadlock() -> Lesson {
    let (two_bad, two_all) = deadlocking_orders(&[[0, 1], [1, 0]]);
    let (ring_bad, ring_all) = deadlocking_orders(&NEEDS);
    let odd = completes(&parity(5), 1_048_576.0).1;
    let even = completes(&parity(4), 1_048_576.0).1;
    let q_large = largest(64 * 1024, 256 * 1024) / 1024;
    let mut try_random = Table::fresh(Strategy::TryBack, true);
    try_random.run();
    let mut ordered = Table::fresh(Strategy::Ordered, false);
    ordered.run();
    let mut left_random = Table::fresh(Strategy::LeftFirst, true);
    left_random.run();
    Lesson::new("parallel", "deadlock", "Deadlock and how to design it out", 25)
    .summary("Recognise a deadlock as a cycle of waiting and remove one of its four conditions by design: one lock order, an owner thread, an even-odd or non-blocking exchange, a buffer you sized; predict when a send-first exchange hangs over MPI or over sockets, and find a hang that has already happened.")
    .text(
        r#"
*Message passing: ranks, sends, receives* ended on a program that runs with messages of 1 KiB and hangs with messages of 1 MiB. This lesson is about that hang and its relatives. On a cluster a hung job is the worst kind of failure: no error, no core dump, no line in a log. Every rank sits in a call that will never return, the job holds its nodes until the scheduler's time limit ends it, and the allocation is spent.

A **deadlock** is a set of threads or processes in which each waits for something that only another member of the set can give. Drawn as arrows from each waiter to the one it waits for, it is a **cycle of waiting**. Coffman, Elphick and Shoshani (*System Deadlocks*, ACM Computing Surveys 3(2), June 1971) gave four conditions that must all hold for one to happen; in today's names:

1. **Mutual exclusion**: a resource, a lock or a buffer, is held by one at a time.
2. **Hold and wait**: a holder keeps what it has while it waits for more.
3. **No pre-emption**: nothing can be taken from a holder; it gives it up itself.
4. **Circular wait**: the waits close a cycle.

Take away any one and no deadlock can form. That is the lesson's method: not to hunt hangs, but to choose a design in which one of the four cannot hold.
"#,
    )
    .text(
        &format!(
            r#"
*Threads, locks and channels* showed two threads that move money in opposite directions, each locking the account it takes from and then the one it pays into. There you were the scheduler. Here the real one is, a million transfers in each thread, with a watchdog in `main` that ends the process when the counters stop moving:

```rust
let (from, to) = (t, 1 - t);
for _ in 0..N {{
    let mut g1 = accounts[from].lock().unwrap();
    let mut g2 = accounts[to].lock().unwrap();
    *g1 -= 1;
    *g2 += 1;
    done[t].fetch_add(1, Relaxed);
}}
```

On the server (rustc 1.99.1, `-O`, under `timeout 20`), twice:

```
{}
```

Tens of thousands of transfers go through, and then, at a different point each run, both threads stop for good. All four conditions hold: a `Mutex` lets in one thread (1); a thread keeps `g1` while it calls `lock` for the other account (2); nobody can take a `MutexGuard` from its thread (3); and each waits for the other (4). The tool for seeing the fourth is the **wait-for graph**: an arrow from each waiting thread to the lock it waits for, and from each lock to the thread that holds it. With locks that have one holder each, there is a deadlock exactly when the graph has a cycle.
"#,
            run_line(LOCKS_RUN, "opposite")
        ),
    )
    .figure(
        fig("dlock-graph"),
        "Three threads and three locks. Each thread locks its two locks, then unlocks both. Press a thread to run its next step; a thread whose lock is held waits. Swap a thread's order to change its program (and start again). Under the threads, the wait-for graph, drawn as it is now; the readout counts, for the current orders, the orders of the six lock calls that end in deadlock.",
    )
    .goal(
        "cycle",
        "Bring the three threads to a deadlock.",
        fig("dlock-graph"),
        "deadlock=1",
        &format!(
            "Let every thread take its first lock before any takes its second: thread 1 holds A and waits for B, thread 2 holds B and waits for C, thread 3 holds C and waits for A. The arrows go round the circle and close.

Look at any two of the threads alone: they share one lock, so they can never deadlock with each other, and a test that ran them in pairs would pass. The cycle needs all three. With these orders, {ring_bad} of the {ring_all} orders in which the six lock calls can be made end in deadlock."
        ),
    )
    .hint("Press each thread once, so that each holds one lock.")
    .number(
        "orders",
        &format!("Back to two threads: thread 1 locks `a` then `b`, thread 2 locks `b` then `a`, and each unlocks both after its second lock. The four lock calls can be made in {two_all} orders (each thread's two in its own order). In how many of them do the threads deadlock?"),
        two_bad as f64,
        "orders",
        &format!(
            "{two_bad} of {two_all}. Write thread 1's calls a₁ b₁ and thread 2's b₂ a₂. If the first two calls come from different threads, each now holds one lock and wants the other's: a₁ b₂ and b₂ a₁ start four of the six orders (each can be followed by the remaining two calls in two ways). Only a₁ b₁ b₂ a₂ and b₂ a₂ a₁ b₁, one thread taking both before the other starts, escape.

In a real program the gap between the two `lock` calls is a few nanoseconds, so a single transfer almost never deadlocks. But it is a race run a million times, and the run above lost it."
        ),
    )
    .hint("Deadlock needs each thread to hold one lock. When does that happen?")
    .goal(
        "order",
        "Make a deadlock impossible by swapping the order of one thread, then run all three threads to the end.",
        fig("dlock-graph"),
        "safe=1&done=1",
        "Any single swap works; the clearest is thread 3, which then locks A before C. Now all three take their locks in one order, A before B before C, and the readout says 0 of the 90 orders deadlock.

Why it holds for any program: give every lock a rank and let every thread take locks in increasing rank. A thread waits only for a lock ranked above every lock it holds, so along any chain of waiting the ranks rise, and a chain whose ranks rise can never come back to where it started. Before, the orders A before B, B before C and C before A formed a cycle of their own, and the threads' cycle could only follow it. The check is on the locks, not on the schedules: draw an arrow from each lock to every lock taken while holding it, and look for a cycle.

In real code the rank is a field (an account number) or, when there is none, the address of the lock: compare `std::ptr::from_ref(m) as usize` and lock the lower first.",
    )
    .hint("Make thread 3 take A first, then step every thread until all three have finished.")
    .text(
        &format!(
            r#"
**Four designs, each removing one condition**, and what each costs, run on the same two accounts:

- **One order for the whole program** (no circular wait): lock the lower-numbered account first, whichever way the money goes. Free at run time; the cost is a rule that every piece of code must keep, which a new contributor can break.
- **`try_lock` and back off** (no hold and wait): take the first lock, *try* the second, and if `try_lock` returns `Err(TryLockError::WouldBlock)`, drop the first and start again. Nothing can deadlock, but threads may retry for ever in step with each other: a **livelock**, which is busy where a deadlock is idle.
- **One lock at a time** (no hold and wait): lock `a`, take the money out, unlock; lock `b`, put it in, unlock. No deadlock, but for a moment the money is in neither account, and another thread can see it so.
- **One owner** (no mutual exclusion between threads): a single thread owns both balances, and the others send it requests on a channel. Nothing is shared, so nothing is locked; every transfer costs a message, and the owner is one thread doing all the work.

```rust
// one order: lock `first`, then `second`
let (first, second) = (from.min(to), from.max(to));

// try and back off, with the locks in the opposite orders that deadlocked
let mut g1 = accounts[from].lock().unwrap();
let mut g2 = match accounts[to].try_lock() {{
    Ok(g) => g,
    Err(TryLockError::WouldBlock) => {{ drop(g1); thread::yield_now(); continue; }}
    Err(e) => panic!("{{e}}"),
}};
```

Run here, the same million transfers a thread (times are about, on two shared cores):

```
{}
```

All three finish. `try_lock`, with the two threads locking in opposite orders, found the second account taken about 59 000 times in two million transfers, and each time let go and tried again (that line is from the run made when this lesson was checked, on the same server). The owner thread took two to four times as long as the two lock designs: every transfer became a message through a bounded channel, `sync_channel(1024)`, and one thread did all the arithmetic.
"#,
            others(LOCKS_RUN)
        ),
    )
    .text(
        &format!(
            r#"
**What Rust promises, and what it does not.** The Rustonomicon: "Safe Rust guarantees an absence of data races", and "Rust does not prevent general race conditions", so "it is considered “safe” for Rust to get deadlocked". The borrow checker sees who may touch data, not who waits for whom. A thread can even deadlock with itself: the documentation of `Mutex::lock` in 1.99.1 says that locking a mutex the same thread already holds "is left unspecified. However, this function will not return on the second call (it might panic or deadlock, for example)."

**Poisoning** is a different thing. A `Mutex` whose holder panicked is poisoned, and later `lock` calls return `Err` once they get the lock: the program is told, instead of left waiting. A deadlock tells you nothing.

The standard picture of all this is the **dining philosophers**: five at a round table, a fork between each two, and each needs both neighbouring forks to eat. In Rust it is five lines:

```rust
let forks: Vec<Mutex<()>> = (0..5).map(|_| Mutex::new(())).collect();
let forks = &forks;
thread::scope(|s| for i in 0..5 {{
    let (l, r) = (i, (i + 1) % 5);
    s.spawn(move || for _ in 0..100_000 {{ let _a = forks[l].lock(); let _b = forks[r].lock(); }});
}});
```

and ordering the forks, `let (l, r) = (l.min(r), l.max(r));`, changes one philosopher: number 4, whose forks are 4 and 0, now takes fork 0 first. Run here six times each, with a meal counter added and a watchdog that ends the process after 500 ms without a meal:

```
{PHILO_RUN}
```
"#
        ),
    )
    .figure(
        fig("dlock-philosophers"),
        "A model of the table. A step gives the processor to the philosophers: under *all together* every philosopher acts once, on the table as it was when the step began; under *one at random*, one philosopher chosen by a fixed generator acts. To act is to take a fork, eat and put both down, or, under try and put back, put the first fork back. Press a philosopher to step it alone.",
    )
    .goal(
        "livelock",
        "Choose *Try, put back* and the scheduler *All together*, and run to 1 000 steps. Predict first: will anyone eat?",
        fig("dlock-philosophers"),
        "strategy=try&sched=together&steps=1000&meals=0",
        &format!(
            "Nobody eats, and nothing deadlocks. In step 1 all five take their left fork; in step 2 each finds its right fork taken and puts the left one back; in step 3 they take them again. 1 000 steps, 2 500 forks put back, 0 meals: a **livelock**. Every thread is busy and the program makes no progress, which on a real machine shows as busy cores and no output, harder to read than a deadlock's silence.

Switch the scheduler to one at random and the symmetry breaks: {} in 1 000 steps. That is why back-off is done with a random wait, not a fixed one. Back-off removed hold and wait; it did not remove the need to break the tie.",
            counted(try_random.meals() as usize, "meal", "meals")
        ),
    )
    .hint("The strategy is the third option, the scheduler the first. Then press Run to 1 000 steps.")
    .goal(
        "renumber",
        "Without putting forks back, make the table run 1 000 steps with no deadlock.",
        fig("dlock-philosophers"),
        "strategy=ordered&steps=1000&deadlock=0",
        &format!(
            "Lower fork first. Under *left first* with all together, every philosopher holds his left fork after step 1 and the table is dead; at random it took {} to get there. With the forks taken in order, philosopher 4 reaches for fork 0, which philosopher 0 wants too: one of them waits with *no* fork in hand, so philosopher 3 can take fork 4 and eat. Under all together the table ate {} in 1 000 steps.

The lock-ranking proof again: a cycle of waiting would need ranks to rise all the way round. One renumbered fork is the whole fix, which is also how small the bug is that makes it.",
            counted(left_random.steps as usize, "step", "steps"),
            counted(ordered.meals() as usize, "meal", "meals"),
        ),
    )
    .hint("Choose Lower first and press Run to 1 000 steps.")
    .text(
        r#"
**With messages** the resource is not a lock but a buffer, or the other rank's attention. MPI 4.1, section 4.5, works through three exchanges between two ranks, and they are this lesson's three cases. (As in the last lesson, the section numbers are those of the HTML version on mpi-forum.org, one chapter higher than the PDF's.)

(a) **Both receive first.** Rank 0 calls `MPI_Recv` from 1 and then sends; rank 1 the same from 0. The standard: "The receive operation of the MPI process with rank = 0 must complete before its send, and can complete only if the matching send of the MPI process with rank = 1 is executed." Its verdict: "This program will always deadlock." At every size, with every library.

(b) **Both send first.** Its title for this one is "An unsafe exchange that relies on MPI to provide sufficient buffering": it "can succeed only if the communication system can buffer at least count words of data." Under the eager limit, Open MPI 5.0.8's 64 KiB for TCP from the last lesson, both sends return and it works; above it both sends wait for a receive that is never posted. And: "A portable program using standard mode send operations should not rely on message buffering for the program to complete without deadlock." The tests ran with a small grid; production ran with a large one.

(c) **A ring, everyone sends right then receives from the left**:

```c
MPI_Send(out, n, MPI_DOUBLE, (rank + 1) % size, 0, MPI_COMM_WORLD);
MPI_Recv(in, n, MPI_DOUBLE, (rank + size - 1) % size, 0, MPI_COMM_WORLD, MPI_STATUS_IGNORE);
```

Case (b) with P ranks: each send waits for the right neighbour, who is in its own send. The cycle is the ring itself.
"#,
    )
    .figure(
        fig("dlock-ranks"),
        "A model of a ring: each rank sends n bytes to its right and receives n from its left. Press a rank to change its order: receive first, send first, or one MPI_Sendrecv. A send at or under the eager limit (Open MPI 5.0.8's 64 KiB for TCP) completes at once and its message waits at the receiver; above it, a send completes only in a round in which its receiver is posting the matching receive. In a round, every call that can complete does. Dashed arrows: who waits for whom.",
    )
    .goal(
        "testpass",
        "With 4 ranks, find orders that complete at 1 KiB and hang at 1 MiB: the program that passes the test and fails in production.",
        fig("dlock-ranks"),
        "ranks=4&ok1k=1&ok1m=0",
        "Every rank sends first: case (c). At 1 KiB all four sends are eager and complete in round 1, and the four receives find their messages in round 2. At 1 MiB each send waits for its right neighbour to receive, and the neighbour is in a send too: four arrows round the ring.

The model shows the rule for a ring of sends and receives: it hangs at 1 MiB exactly when every rank does the same thing first. All receiving first hangs at every size, case (a); all sending first hangs above the limit. One rank that differs breaks the cycle. Which one, and how many, decides how long it takes.",
    )
    .hint("Press each rank once: from receive first to send first.")
    .goal(
        "parity",
        &format!("Without `MPI_Sendrecv`, make 4 ranks complete at every size, in {even} rounds."),
        fig("dlock-ranks"),
        "ranks=4&ok1m=1&sr=0&rounds=2",
        &format!(
            "Even ranks send first, odd ranks receive first. In round 1 every even rank's send meets its odd neighbour's receive; in round 2 the odd ranks send and the even ranks receive: {even} rounds at any size, because no call relies on a buffer.

Rank 0 alone sending first also completes, but as the token ring of the last lesson: each rank waits for the one before it, P rounds. Parity lets half the ranks work in each round."
        ),
    )
    .hint("Make ranks 0 and 2 send first, and leave 1 and 3 receiving first.")
    .number(
        "evenodd",
        "Now 5 ranks, even ranks sending first and odd ranks receiving first, at 1 MiB. How many rounds does the exchange take?",
        odd as f64,
        "rounds",
        &format!(
            "{odd}. Ranks 4 and 0 are both even and are neighbours: rank 4's send goes to rank 0, which is busy with its own send in round 1. Round 1: 0 → 1 and 2 → 3. Round 2: rank 0 receives from 4, and 1 → 2. Round 3: 3 → 4. It does not deadlock, because the ring is not all the same, but the odd rank count costs a third round. Try it in the figure with 5 ranks.

For the halo exchange of *Domain decomposition and halo exchange*, done on a periodic ring at every step, that third round is paid each time, which is one reason codes use `MPI_Sendrecv` or non-blocking calls instead."
        ),
    )
    .with(fig("dlock-ranks").set("ranks", 5).set("orders", "srsrs"))
    .hint("Find the two even ranks that are neighbours. What is each doing in round 1?")
    .text(
        r#"
**The cures, and what each costs.**

- **Even-odd order**: two rounds, three for an odd ring, and code that branches on the rank.
- **`MPI_Sendrecv`** (4.2.7): the library does both halves, one round in the figure; one call for each pair of neighbours.
- **Non-blocking**: post every receive first, then every send, then wait for all. Nothing is waited on until everything has been asked for, so no order of the ranks can close a cycle. It costs the requests and the rule that no buffer may be touched before the wait:

```c
MPI_Request req[4];
MPI_Irecv(in_l,  n, MPI_DOUBLE, left,  0, MPI_COMM_WORLD, &req[0]);
MPI_Irecv(in_r,  n, MPI_DOUBLE, right, 0, MPI_COMM_WORLD, &req[1]);
MPI_Isend(out_l, n, MPI_DOUBLE, left,  0, MPI_COMM_WORLD, &req[2]);
MPI_Isend(out_r, n, MPI_DOUBLE, right, 0, MPI_COMM_WORLD, &req[3]);
MPI_Waitall(4, req, MPI_STATUSES_IGNORE);
```

- **`MPI_Bsend` with a buffer you size** (4.6): case (b) made safe by buffering you pay for. `MPI_Buffer_attach(void *buffer, int size)` gives MPI the space; each pending message needs what `MPI_Pack_size` returns for its data plus `MPI_BSEND_OVERHEAD`, "an upper bound on the additional space consumed by the entry" (4.6.1). Too small is an error, not a hang, and every message is copied once more.

**Hangs that are not cycles.** A receive that nothing will ever match waits for ever with no cycle at all: a tag that no sender uses, or an `MPI_ANY_SOURCE` receive that took the message another receive was waiting for. And a collective that only some ranks call: *Collectives: broadcast, reduce, scatter, gather* quoted the rule that every rank of the communicator calls them, in the same order; a rank that skips a `MPI_Bcast` can leave the others in it for ever.
"#,
    )
    .choice(
        "nocycle",
        "A job of four ranks has hung. Stacks show: rank 0 in `MPI_Recv` from rank 1; rank 1 in `MPI_Send` of 1 MiB to rank 2 with tag 4; rank 2 in `MPI_Recv(…, MPI_ANY_SOURCE, 5, …)`; rank 3 has returned from `MPI_Finalize`. Rank 3 sent rank 2 one message, with tag 4. What is this?",
        &[
            "A deadlock: ranks 0, 1 and 2 wait for each other in a cycle.",
            "Not a cycle: rank 2 waits for a message with tag 5 that no rank will ever send, and ranks 1 and 0 wait behind it in a chain.",
            "Not a hang: rank 1's send is above the eager limit and will complete once the network drains.",
            "A deadlock between ranks 2 and 3, since rank 3 finalised while rank 2 waited for it.",
        ],
        1,
        "Draw the wait-for graph: 0 → 1 (0 receives from 1), 1 → 2 (1's send, above the eager limit, waits for a receive at rank 2 that takes tag 4), and from rank 2 no arrow at all. Rank 2 waits for tag 5 from anyone; ranks 0 and 1 are blocked, and rank 3 sent only tag 4 and has finished. Nobody will ever send tag 5. The arrows make a chain that ends in a receive nothing will match, not a cycle.

It hangs exactly like a deadlock, and a hunt for a cycle would not find it: the fix is in the tags. Rank 1's send will not complete by waiting: above the limit it completes only when a matching receive is posted.",
    )
    .hint("Draw an arrow from each blocked rank to the rank it waits for. Does any arrow leave rank 2?")
    .text(
        &format!(
            r#"
**Over sockets** in Rust the same thing happens with the kernel's buffers in the eager limit's place. *Addresses, routes and sockets* gave you TCP: a `write` returns once the kernel has taken the bytes into the socket's send buffer, and the kernel moves them into the receiver's receive buffer as space allows. Two peers that both `write_all` a message and only then read can each hand the kernel about its own send buffer plus the other side's receive buffer; after that both block in `write`, waiting for a reader that is the other peer, in its `write`.

What sets the sizes, on Linux 7.0 (the kernel's `ip-sysctl` documentation): `net.ipv4.tcp_wmem` and `tcp_rmem` give three numbers each, the least, the initial and the most for a TCP socket's send and receive buffer, and the kernel grows them within that range by itself unless the program fixes a size with `SO_SNDBUF` or `SO_RCVBUF`, which turns that off. On this machine:

```
{PROC_NET}
```

The experiment: two peers on 127.0.0.1 (port 0), each writing a message in pieces and counting what the kernel took, then reading; the size doubles until an exchange is still blocked after one second, which is then ended by shutting both sockets down. Then the repair: each peer starts a reader thread before it writes, the socket version of posting the receive first. On this machine, with these settings:

```
{PEERS_RUN}
```

Read it with care. By the time the connection was open the kernel had set the send buffer to {} bytes by itself, far above `tcp_wmem`'s initial 16 384, and left the receive buffer at `tcp_rmem`'s 131 072. Up to 2 MiB both peers finished. At 4 MiB each had got {} bytes into the kernel, close to the {} the two buffers add up to but not equal (the kernel counts its own bookkeeping in them), and stopped there. The repair moved 16 MiB each way in 20 ms. Those are this machine's numbers with these settings; your laptop or a cluster node has others, which is the point: the size at which it hangs is not one you chose.
"#,
            grouped(u128::from(SNDBUF_SEEN)),
            grouped(u128::from(HANDED)),
            grouped(u128::from(SNDBUF_SEEN + RCVBUF_SEEN)),
        ),
    )
    .figure(
        fig("dlock-buffers"),
        "A model of the two peers, symmetric, so one direction is drawn in full. Each tick the writer puts up to 16 KiB into its send buffer, the network moves up to 16 KiB into the other side's receive buffer, and a reader takes up to 16 KiB; the buffer sizes are fixed, unlike Linux's. Top: the buffers at the end. Below: bytes written by A and read by B, against time.",
    )
    .number(
        "largest",
        "In the model, with a send buffer of 64 KiB and a receive buffer of 256 KiB, writing first, what is the largest message, in KiB, that two peers can exchange?",
        q_large as f64,
        "KiB",
        &format!(
            "{q_large} KiB, the send buffer plus the receive buffer: 64 + 256. Each peer's bytes can sit in two places before anyone reads, its own send buffer and the other side's receive buffer; once both are full, `write` blocks, and both peers are in `write`. Set it in the figure and go one step up to see the hang.

The real kernel does not give a number this tidy: it sizes its buffers itself and counts bookkeeping in them, so on the server the hang came between 2 and 4 MiB, nowhere near what `tcp_wmem` and `tcp_rmem` would suggest. Do not design to the threshold. The reader thread made it complete at every size, as posting the receive first does for MPI."
        ),
    )
    .with(fig("dlock-buffers").set("snd", 64).set("rcv", 256))
    .hint("Where can a peer's bytes be while nobody reads?")
    .text(
        r#"
**Finding a hang that has happened.** It shows no error, so give every job a **time limit** (`sbatch --time=…` under Slurm), and when one runs out, look at where every rank is. A stack of every thread of a process: `gdb -p <pid> -batch -ex "thread apply all bt"` for C, C++ or Rust, `py-spy dump --pid <pid>` for Python, which its README says shows "the call stacks for each thread". On a cluster, a parallel debugger does this for all ranks at once. Read the stacks as the wait-for graph: who is in a receive from whom, who in a send to whom, and look for a cycle or a receive nothing will match.

Tools can watch for you. **MUST**, from RWTH Aachen (release 1.11.2, October 2025), wraps the MPI calls of your program; among the errors its page lists is "Deadlocks resulting from MPI calls". In Rust, `parking_lot` 0.12.5 has an experimental `deadlock_detection` feature: a thread you start calls `parking_lot::deadlock::check_deadlock()` every few seconds and gets the threads in each cycle with their backtraces, for `parking_lot`'s own locks. And for your own protocol, a **time-out on every receive in tests**: `Receiver::recv_timeout` on a channel, `TcpStream::set_read_timeout` on a socket, so that a test that would hang fails and says where.

**Designing it out** is the better tool. Before writing the code, make the communication a fixed schedule you can draw: for each round, who sends to whom and who receives from whom. Draw an arrow from each rank that can wait to the rank it waits for, under the assumption that nothing is buffered, as `MPI_Ssend` from the last lesson assumes. If the drawing has a cycle, change the schedule, not the buffer size.
"#,
    )
    .text(
        r#"
**What you can do now**

- Name the four conditions of a deadlock, and for a design say which one it removes.
- Draw a wait-for graph from code or from stacks, and tell a cycle from a receive that nothing will match.
- Make lock code deadlock-free with one global order, and say what `try_lock` and back-off, one lock at a time and an owner thread each cost.
- Say whether an MPI exchange relies on buffering, and repair it with an even-odd order, `MPI_Sendrecv`, non-blocking calls or a sized `MPI_Bsend` buffer.
- Predict when two peers that write before reading hang on a socket, and run such experiments inside a time limit.

Next: Strong and weak scaling, measured honestly.
"#,
    )
}

/// The line of a run that starts with `mode`.
fn run_line(run: &str, mode: &str) -> String {
    run.lines()
        .filter(|l| l.starts_with(&format!("{mode}:")))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The lines of the locks run other than the deadlock.
fn others(run: &str) -> String {
    run.lines()
        .filter(|l| !l.starts_with("opposite:"))
        .collect::<Vec<_>>()
        .join("\n")
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Names joined as people write them: "A", "A and B", "A, B and C".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A small fixed generator, so that a "random" schedule is the same every
/// time (xorshift64).
fn next_random(seed: &mut u64) -> u64 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *seed = x;
    x
}

// Threads, locks and the wait-for graph.

/// The locks' names.
const LOCK_NAMES: [&str; 3] = ["A", "B", "C"];
/// The two locks each thread needs, in the order that closes a ring:
/// thread 1 takes A then B, thread 2 B then C, thread 3 C then A.
const NEEDS: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];

/// A run of threads that each lock two locks and then unlock both, driven
/// by the order in which their lock calls are made. A call that finds its
/// lock held waits; the thread's later calls are made once it has the lock.
struct Run<'a> {
    programs: &'a [[usize; 2]],
    holder: Vec<Option<usize>>,
    next: Vec<usize>,
    waiting: Vec<Option<usize>>,
    backlog: Vec<usize>,
}

impl Run<'_> {
    fn issue(&mut self, t: usize) {
        if self.waiting[t].is_some() {
            self.backlog[t] += 1;
            return;
        }
        let l = self.programs[t][self.next[t]];
        if self.holder[l].is_none() {
            self.take(t, l);
        } else {
            self.waiting[t] = Some(l);
        }
    }

    fn take(&mut self, t: usize, l: usize) {
        self.holder[l] = Some(t);
        self.next[t] += 1;
        if self.next[t] == 2 {
            for &l in &self.programs[t] {
                self.holder[l] = None;
            }
            for l in self.programs[t] {
                let Some(w) = (0..self.programs.len()).find(|w| self.waiting[*w] == Some(l)) else {
                    continue;
                };
                if self.holder[l].is_some() {
                    continue;
                }
                self.waiting[w] = None;
                self.take(w, l);
                while self.backlog[w] > 0 && self.waiting[w].is_none() && self.next[w] < 2 {
                    self.backlog[w] -= 1;
                    self.issue(w);
                }
            }
        }
    }
}

/// Whether making the lock calls of `programs` in the order `seq` (a
/// thread's number for each call) ends with threads that never finish.
pub fn ends_in_deadlock(programs: &[[usize; 2]], seq: &[usize]) -> bool {
    let locks = programs.iter().flatten().max().map_or(0, |m| m + 1);
    let n = programs.len();
    let mut run = Run {
        programs,
        holder: vec![None; locks],
        next: vec![0; n],
        waiting: vec![None; n],
        backlog: vec![0; n],
    };
    for &t in seq {
        run.issue(t);
    }
    run.next.iter().any(|&k| k < 2)
}

/// Every order of the lock calls (each thread's two in its own order).
fn orders(left: &mut Vec<usize>, seq: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if left.iter().all(|&k| k == 0) {
        out.push(seq.clone());
        return;
    }
    for t in 0..left.len() {
        if left[t] > 0 {
            left[t] -= 1;
            seq.push(t);
            orders(left, seq, out);
            seq.pop();
            left[t] += 1;
        }
    }
}

/// How many orders of the lock calls of `programs` end in deadlock, and
/// how many orders there are.
pub fn deadlocking_orders(programs: &[[usize; 2]]) -> (usize, usize) {
    let mut all = Vec::new();
    orders(&mut vec![2; programs.len()], &mut Vec::new(), &mut all);
    let bad = all
        .iter()
        .filter(|seq| ends_in_deadlock(programs, seq))
        .count();
    (bad, all.len())
}

/// Three threads, three locks, stepped by hand.
#[derive(Clone, Debug)]
pub struct Graph {
    /// Whether each thread takes its two locks the other way round.
    flipped: [bool; 3],
    /// Each thread's next step: 0 and 1 lock, 2 unlocks both, 3 is done.
    pc: [usize; 3],
    holder: [Option<usize>; 3],
}

/// Where the graph's six nodes sit: lock A, thread 1, lock B, thread 2,
/// lock C, thread 3, round a circle.
const G_CX: f64 = 200.0;
const G_CY: f64 = 240.0;
const G_R: f64 = 72.0;

impl Graph {
    /// `flip`: three characters, 1 where a thread takes its locks the other
    /// way round ("000", the ring, by default).
    pub fn new(spec: &FigureSpec) -> Self {
        let text = spec.text("flip", "000").as_bytes().to_vec();
        let mut flipped = [false; 3];
        for (t, f) in flipped.iter_mut().enumerate() {
            *f = text.get(t) == Some(&b'1');
        }
        Self::fresh(flipped)
    }

    fn fresh(flipped: [bool; 3]) -> Self {
        Self {
            flipped,
            pc: [0; 3],
            holder: [None; 3],
        }
    }

    /// Thread `t`'s two locks, in the order it takes them.
    pub fn program(&self, t: usize) -> [usize; 2] {
        let [a, b] = NEEDS[t];
        if self.flipped[t] { [b, a] } else { [a, b] }
    }

    fn programs(&self) -> [[usize; 2]; 3] {
        [self.program(0), self.program(1), self.program(2)]
    }

    fn next_lock(&self, t: usize) -> Option<usize> {
        (self.pc[t] < 2).then(|| self.program(t)[self.pc[t]])
    }

    /// The thread that holds what `t` waits for.
    fn waits_for(&self, t: usize) -> Option<usize> {
        let l = self.next_lock(t)?;
        self.holder[l].filter(|h| *h != t)
    }

    /// The threads on a cycle of waiting, in order round it.
    pub fn cycle(&self) -> Vec<usize> {
        for start in 0..3 {
            let mut at = start;
            let mut path = vec![start];
            for _ in 0..3 {
                match self.waits_for(at) {
                    Some(n) if n == start => return path,
                    Some(n) => {
                        at = n;
                        path.push(n);
                    }
                    None => break,
                }
            }
        }
        Vec::new()
    }

    pub fn done(&self) -> bool {
        self.pc.iter().all(|&p| p == 3)
    }

    /// Whether no order of the lock calls can deadlock.
    pub fn safe(&self) -> bool {
        deadlocking_orders(&self.programs()).0 == 0
    }

    /// Thread `t` takes one step, if it can.
    pub fn step(&mut self, t: usize) {
        if self.waits_for(t).is_some() {
            return;
        }
        match self.pc[t] {
            0 | 1 => {
                let l = self.program(t)[self.pc[t]];
                self.holder[l] = Some(t);
                self.pc[t] += 1;
            }
            2 => {
                for l in self.program(t) {
                    self.holder[l] = None;
                }
                self.pc[t] = 3;
            }
            _ => {}
        }
    }

    fn node(i: usize) -> (f64, f64) {
        let a = -PI / 2.0 + PI / 3.0 * i as f64;
        (G_CX + G_R * a.cos(), G_CY + G_R * a.sin())
    }

    /// The graph node of lock `l` and of thread `t`.
    fn lock_node(l: usize) -> (f64, f64) {
        Self::node(2 * l)
    }

    fn thread_node(t: usize) -> (f64, f64) {
        Self::node(2 * t + 1)
    }

    fn status(&self, t: usize) -> String {
        let held: Vec<&str> = (0..3)
            .filter(|l| self.holder[*l] == Some(t))
            .map(|l| LOCK_NAMES[l])
            .collect();
        if self.pc[t] == 3 {
            return "finished".to_owned();
        }
        let holds = if held.is_empty() {
            String::new()
        } else {
            format!("holds {}", held.join(", "))
        };
        match (self.waits_for(t), holds.is_empty()) {
            (Some(_), true) => format!("waits for {}", LOCK_NAMES[self.next_lock(t).unwrap_or(0)]),
            (Some(_), false) => format!(
                "{holds}, waits {}",
                LOCK_NAMES[self.next_lock(t).unwrap_or(0)]
            ),
            (None, true) => "ready".to_owned(),
            (None, false) => holds,
        }
    }

    fn sentence(&self, t: usize) -> String {
        let s = self.status(t);
        format!(
            "thread {} {}",
            t + 1,
            s.replace(", waits", " and waits for")
        )
    }
}

impl Figure for Graph {
    fn size(&self) -> (u32, u32) {
        (400, 344)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-muted",
            "Press a thread to run its next step.",
        );
        for t in 0..3 {
            let x = 8.0 + t as f64 * 131.0;
            let program = self.program(t);
            let blocked = self.waits_for(t).is_some();
            let class = if self.cycle().contains(&t) {
                "lf-fill-bad"
            } else if blocked {
                "lf-fill-warn"
            } else if self.pc[t] == 3 {
                "lf-fill-good"
            } else {
                "lf-bit"
            };
            let label = format!("Thread {}: {}", t + 1, self.status(t));
            svg.hit(&format!("step:{t}"), &label, |s| {
                s.rect((x, 24.0, 122.0, 94.0), 6.0, class);
                s.text(
                    (x + 10.0, 41.0),
                    "lf-small lf-bold",
                    &format!("thread {}", t + 1),
                );
                let lines = [
                    format!("lock {}", LOCK_NAMES[program[0]]),
                    format!("lock {}", LOCK_NAMES[program[1]]),
                    "unlock both".to_owned(),
                ];
                for (k, line) in lines.iter().enumerate() {
                    let y = 59.0 + 16.0 * k as f64;
                    let (mark, cls) = if k < self.pc[t] {
                        ("  ", "lf-small lf-mono lf-muted")
                    } else if k == self.pc[t] {
                        ("▸ ", "lf-small lf-mono lf-bold")
                    } else {
                        ("  ", "lf-small lf-mono")
                    };
                    s.text((x + 10.0, y), cls, &format!("{mark}{line}"));
                }
                s.text((x + 10.0, 110.0), "lf-small", &self.status(t));
            });
            svg.hit(
                &format!("flip:{t}"),
                &format!("Swap the order of thread {}'s locks", t + 1),
                |s| {
                    s.rect((x, 124.0, 122.0, 22.0), 5.0, "lf-box");
                    s.text((x + 61.0, 139.0), "lf-mid lf-small", "swap its order");
                },
            );
        }
        let cycle = self.cycle();
        // Held: lock to thread. Waits: thread to lock.
        for l in 0..3 {
            if let Some(h) = self.holder[l] {
                let (a, b) = (Self::lock_node(l), Self::thread_node(h));
                let (p, q) = shorten(a, b, 17.0, 24.0);
                svg.arrow(p, q, "lf-line");
            }
        }
        for t in 0..3 {
            if self.waits_for(t).is_some() {
                let l = self.next_lock(t).unwrap_or(0);
                let (a, b) = (Self::thread_node(t), Self::lock_node(l));
                let (p, q) = shorten(a, b, 24.0, 17.0);
                let class = if cycle.contains(&t) {
                    "lf-bad-line lf-dash"
                } else {
                    "lf-line lf-dash"
                };
                svg.arrow(p, q, class);
            }
        }
        for (l, name) in LOCK_NAMES.iter().enumerate() {
            let (x, y) = Self::lock_node(l);
            svg.circle((x, y), 15.0, "lf-c2");
            svg.text((x, y + 4.5), "lf-mid lf-small lf-bold", name);
        }
        for t in 0..3 {
            let (x, y) = Self::thread_node(t);
            let class = if cycle.contains(&t) {
                "lf-fill-bad"
            } else {
                "lf-c1"
            };
            svg.rect((x - 21.0, y - 12.0, 42.0, 24.0), 5.0, class);
            svg.text(
                (x, y + 4.5),
                "lf-mid lf-small lf-bold",
                &format!("T{}", t + 1),
            );
        }
        if !cycle.is_empty() {
            svg.text((G_CX, G_CY + 5.0), "lf-mid lf-bold lf-bad", "cycle");
        }
        svg.text(
            (8.0, 338.0),
            "lf-small lf-muted",
            "solid: lock → its holder; dashed: thread → lock it waits for",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button("reset", "Start again", true)]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("reset") {
            *self = Self::fresh(self.flipped);
        }
        if let Some(t) = action
            .hit("step:")
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|t| *t < 3)
        {
            self.step(t);
        }
        if let Some(t) = action
            .hit("flip:")
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|t| *t < 3)
        {
            let mut flipped = self.flipped;
            flipped[t] = !flipped[t];
            *self = Self::fresh(flipped);
        }
    }

    fn readout(&self) -> String {
        let (bad, all) = deadlocking_orders(&self.programs());
        let now: Vec<String> = (0..3).map(|t| self.sentence(t)).collect();
        let verdict = if self.cycle().is_empty() {
            String::new()
        } else {
            let names: Vec<String> = self
                .cycle()
                .iter()
                .map(|t| format!("thread {}", t + 1))
                .collect();
            format!(" {} wait in a cycle: deadlock.", listed(&names))
        };
        format!(
            "Now {}.{verdict} With these orders, {bad} of the {all} orders in which the six lock calls can be made end in deadlock.",
            listed(&now)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "deadlock" => flag(want, !self.cycle().is_empty()),
            "safe" => flag(want, self.safe()),
            "done" => flag(want, self.done()),
            _ => false,
        })
    }
}

/// The segment from `a` to `b`, cut back by `ra` at `a` and `rb` at `b`.
fn shorten(a: (f64, f64), b: (f64, f64), ra: f64, rb: f64) -> ((f64, f64), (f64, f64)) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx.hypot(dy).max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    (
        (a.0 + ux * ra, a.1 + uy * ra),
        (b.0 - ux * rb, b.1 - uy * rb),
    )
}

// Five philosophers.

/// How a philosopher takes the two forks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// Left fork, then right, waiting for each.
    LeftFirst,
    /// The lower-numbered fork first: only philosopher 4 differs.
    Ordered,
    /// Left fork, then try the right; if it is taken, put the left back.
    TryBack,
}

const STRATEGIES: [Strategy; 3] = [Strategy::LeftFirst, Strategy::Ordered, Strategy::TryBack];
const STEPS_MAX: u32 = 1000;
const SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// The table: five philosophers, five forks.
#[derive(Clone, Debug)]
pub struct Table {
    strategy: Strategy,
    /// The scheduler: false, all five move together in a step; true, one
    /// philosopher a step, chosen by a fixed generator.
    random: bool,
    /// 0 thinking, 1 holds the first fork, 2 eating.
    phase: [u8; 5],
    forks: [Option<usize>; 5],
    meals: [u32; 5],
    backs: u32,
    steps: u32,
    seed: u64,
}

impl Table {
    /// `strategy` (left, ordered, try) and `sched` (together, random).
    pub fn new(spec: &FigureSpec) -> Self {
        let strategy = match spec.text("strategy", "left") {
            "ordered" => Strategy::Ordered,
            "try" => Strategy::TryBack,
            _ => Strategy::LeftFirst,
        };
        Self::fresh(strategy, spec.text("sched", "together") == "random")
    }

    fn fresh(strategy: Strategy, random: bool) -> Self {
        Self {
            strategy,
            random,
            phase: [0; 5],
            forks: [None; 5],
            meals: [0; 5],
            backs: 0,
            steps: 0,
            seed: SEED,
        }
    }

    /// Philosopher `i`'s forks: the one taken first and the other.
    pub fn forks_of(&self, i: usize) -> (usize, usize) {
        let (left, right) = (i, (i + 1) % 5);
        if self.strategy == Strategy::Ordered {
            (left.min(right), left.max(right))
        } else {
            (left, right)
        }
    }

    fn can_move(&self, i: usize) -> bool {
        let (first, second) = self.forks_of(i);
        match self.phase[i] {
            0 => self.forks[first].is_none(),
            1 => self.forks[second].is_none() || self.strategy == Strategy::TryBack,
            _ => true,
        }
    }

    /// Whether no philosopher can ever move again.
    pub fn deadlocked(&self) -> bool {
        (0..5).all(|i| !self.can_move(i))
    }

    pub fn meals(&self) -> u32 {
        self.meals.iter().sum()
    }

    /// Philosopher `i` acts, judging the second fork by `before`.
    fn act_one(&mut self, i: usize, before: &[Option<usize>; 5]) {
        let (first, second) = self.forks_of(i);
        match self.phase[i] {
            0 => {
                if self.forks[first].is_none() {
                    self.forks[first] = Some(i);
                    self.phase[i] = 1;
                }
            }
            1 => {
                if before[second].is_none() && self.forks[second].is_none() {
                    self.forks[second] = Some(i);
                    self.phase[i] = 2;
                } else if self.strategy == Strategy::TryBack {
                    self.forks[first] = None;
                    self.phase[i] = 0;
                    self.backs += 1;
                }
            }
            _ => {
                self.forks[first] = None;
                self.forks[second] = None;
                self.phase[i] = 0;
                self.meals[i] += 1;
            }
        }
    }

    /// One step of the scheduler.
    pub fn step(&mut self) {
        if self.deadlocked() || self.steps >= STEPS_MAX {
            return;
        }
        let before = self.forks;
        if self.random {
            let i = (next_random(&mut self.seed) % 5) as usize;
            self.act_one(i, &before);
        } else {
            for i in 0..5 {
                self.act_one(i, &before);
            }
        }
        self.steps += 1;
    }

    /// One step by hand: philosopher `i` alone.
    pub fn step_one(&mut self, i: usize) {
        if self.steps >= STEPS_MAX || !self.can_move(i) {
            return;
        }
        let before = self.forks;
        self.act_one(i, &before);
        self.steps += 1;
    }

    pub fn run(&mut self) {
        while self.steps < STEPS_MAX && !self.deadlocked() {
            self.step();
        }
    }

    fn state(&self, i: usize) -> String {
        let (first, _) = self.forks_of(i);
        match self.phase[i] {
            0 if !self.can_move(i) => format!("waits for F{first}"),
            0 => "thinking".to_owned(),
            1 if !self.can_move(i) => format!("has F{first}, waits"),
            1 => format!("has F{first}"),
            _ => "eating".to_owned(),
        }
    }

    fn strategy_name(&self) -> &'static str {
        match self.strategy {
            Strategy::LeftFirst => "each takes the left fork, then the right",
            Strategy::Ordered => "each takes the lower-numbered fork first",
            Strategy::TryBack => "left fork, then try the right, else put back",
        }
    }
}

const T_CX: f64 = 200.0;
const T_CY: f64 = 182.0;

impl Figure for Table {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 15.0), "lf-small", self.strategy_name());
        let at = |r: f64, deg: f64| {
            let a = deg.to_radians();
            (T_CX + r * a.cos(), T_CY + r * a.sin())
        };
        for f in 0..5 {
            let (x, y) = at(62.0, -90.0 + 72.0 * f as f64 + 36.0);
            if let Some(h) = self.forks[f] {
                let (px, py) = at(112.0, -90.0 + 72.0 * h as f64);
                let (p, q) = shorten((x, y), (px, py), 12.0, 24.0);
                svg.line(p, q, "lf-accent-line");
            }
            let class = if self.forks[f].is_some() {
                "lf-on"
            } else {
                "lf-c2"
            };
            svg.rect((x - 15.0, y - 10.0, 30.0, 20.0), 4.0, class);
            let ink = if self.forks[f].is_some() {
                "lf-mid lf-small lf-on-ink"
            } else {
                "lf-mid lf-small"
            };
            svg.text((x, y + 4.0), ink, &format!("F{f}"));
        }
        let stuck = self.deadlocked();
        for i in 0..5 {
            let (x, y) = at(118.0, -90.0 + 72.0 * i as f64);
            let class = if stuck {
                "lf-fill-bad"
            } else if self.phase[i] == 2 {
                "lf-fill-good"
            } else if !self.can_move(i) {
                "lf-fill-warn"
            } else {
                "lf-bit"
            };
            let label = format!("Philosopher {i}: {}", self.state(i));
            svg.hit(&format!("phil:{i}"), &label, |s| {
                s.rect((x - 46.0, y - 24.0, 92.0, 48.0), 6.0, class);
                s.text((x, y - 9.0), "lf-mid lf-small lf-bold", &format!("P{i}"));
                s.text((x, y + 5.0), "lf-mid lf-small", &self.state(i));
                s.text(
                    (x, y + 18.0),
                    "lf-mid lf-small lf-muted",
                    &counted(self.meals[i] as usize, "meal", "meals"),
                );
            });
        }
        if stuck {
            svg.text((T_CX, T_CY + 5.0), "lf-mid lf-bold lf-bad", "deadlock");
        } else {
            svg.text(
                (T_CX, T_CY + 5.0),
                "lf-mid lf-small",
                &format!("step {}", grouped(u128::from(self.steps))),
            );
        }
        svg.text(
            (8.0, 334.0),
            "lf-small lf-muted",
            &format!(
                "{} in all; forks put back {}",
                counted(self.meals() as usize, "meal", "meals"),
                counted(self.backs as usize, "time", "times")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chosen = STRATEGIES
            .iter()
            .position(|s| *s == self.strategy)
            .unwrap_or(0);
        vec![
            pick(
                "strategy",
                "Forks",
                &["Left first", "Lower first", "Try, put back"],
                chosen,
            ),
            pick(
                "sched",
                "Scheduler",
                &["All together", "One at random"],
                usize::from(self.random),
            ),
            button(
                "run",
                "Run to 1 000 steps",
                self.steps < STEPS_MAX && !self.deadlocked(),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("strategy") {
            *self = Self::fresh(STRATEGIES[k.min(2)], self.random);
        }
        if let Some(k) = action.picked("sched") {
            *self = Self::fresh(self.strategy, k == 1);
        }
        match action.pressed() {
            Some("run") => self.run(),
            Some("reset") => *self = Self::fresh(self.strategy, self.random),
            _ => {}
        }
        if let Some(i) = action
            .hit("phil:")
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|i| *i < 5)
        {
            self.step_one(i);
        }
    }

    fn readout(&self) -> String {
        let steps = counted(self.steps as usize, "step", "steps");
        let meals = counted(self.meals() as usize, "meal", "meals");
        if self.deadlocked() {
            return format!(
                "After {steps}, every philosopher holds one fork and waits for the next: deadlock, with {meals} eaten."
            );
        }
        format!(
            "After {steps}, {meals} eaten and forks put back {}; {}.",
            counted(self.backs as usize, "time", "times"),
            if self.steps >= STEPS_MAX {
                "no deadlock in 1 000 steps"
            } else {
                "no deadlock so far"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "deadlock" => flag(want, self.deadlocked()),
            "strategy" => {
                want == match self.strategy {
                    Strategy::LeftFirst => "left",
                    Strategy::Ordered => "ordered",
                    Strategy::TryBack => "try",
                }
            }
            "sched" => want == if self.random { "random" } else { "together" },
            "steps" => is(want, f64::from(self.steps)),
            "meals" => is(want, f64::from(self.meals())),
            _ => false,
        })
    }
}

// A ring of ranks.

/// What a rank does first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// `MPI_Send` to the right, then `MPI_Recv` from the left.
    SendFirst,
    /// `MPI_Recv` from the left, then `MPI_Send` to the right.
    RecvFirst,
    /// One `MPI_Sendrecv`.
    Both,
}

/// Open MPI 5.0.8's eager limit for TCP, `btl_tcp_eager_limit`.
pub const EAGER: f64 = 65_536.0;
const SIZES: [f64; 2] = [1024.0, 1_048_576.0];
const P_MIN: usize = 2;
const P_MAX: usize = 6;

/// One run of the ring, in rounds.
#[derive(Clone, Debug, PartialEq)]
pub struct RingRun {
    orders: Vec<Order>,
    eager: bool,
    /// Each rank's next call: 0, 1, then 2 when done (a `Both` is done at 1).
    pc: Vec<usize>,
    /// For a `Both`: whether its send and its receive halves are done.
    sent: Vec<bool>,
    got: Vec<bool>,
    /// Messages that arrived eagerly and wait at their receiver, by sender.
    landed: Vec<bool>,
    pub rounds: usize,
    pub stuck: bool,
}

/// One call: a send to the right, a receive from the left, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Call {
    Send,
    Recv,
    Both,
}

impl RingRun {
    pub fn new(orders: &[Order], size: f64) -> Self {
        let p = orders.len();
        Self {
            orders: orders.to_vec(),
            eager: size <= EAGER,
            pc: vec![0; p],
            sent: vec![false; p],
            got: vec![false; p],
            landed: vec![false; p],
            rounds: 0,
            stuck: false,
        }
    }

    fn p(&self) -> usize {
        self.orders.len()
    }

    fn call(&self, r: usize) -> Option<Call> {
        match (self.orders[r], self.pc[r]) {
            (Order::SendFirst, 0) | (Order::RecvFirst, 1) => Some(Call::Send),
            (Order::SendFirst, 1) | (Order::RecvFirst, 0) => Some(Call::Recv),
            (Order::Both, 0) => Some(Call::Both),
            _ => None,
        }
    }

    pub fn done(&self) -> bool {
        (0..self.p()).all(|r| self.call(r).is_none())
    }

    /// Whether `r` is posting a send (alone or in a `Both`) not yet done.
    fn sending(&self, r: usize) -> bool {
        match self.call(r) {
            Some(Call::Send) => true,
            Some(Call::Both) => !self.sent[r],
            _ => false,
        }
    }

    /// Whether `r` is posting a receive not yet done.
    fn receiving(&self, r: usize) -> bool {
        match self.call(r) {
            Some(Call::Recv) => true,
            Some(Call::Both) => !self.got[r],
            _ => false,
        }
    }

    fn right(&self, r: usize) -> usize {
        (r + 1) % self.p()
    }

    fn left(&self, r: usize) -> usize {
        (r + self.p() - 1) % self.p()
    }

    /// Whether `r`'s send can complete in this round.
    fn send_goes(&self, r: usize) -> bool {
        self.sending(r) && (self.eager || self.receiving(self.right(r)))
    }

    /// Whether `r`'s receive can complete in this round.
    fn recv_goes(&self, r: usize) -> bool {
        let l = self.left(r);
        self.receiving(r) && (self.landed[l] || (!self.eager && self.sending(l)))
    }

    /// One round: every call that can complete on the state at its start
    /// completes. Returns whether anything did.
    pub fn round(&mut self) -> bool {
        if self.done() || self.stuck {
            return false;
        }
        let p = self.p();
        let sends: Vec<bool> = (0..p).map(|r| self.send_goes(r)).collect();
        let recvs: Vec<bool> = (0..p).map(|r| self.recv_goes(r)).collect();
        if !sends.iter().any(|s| *s) && !recvs.iter().any(|s| *s) {
            self.stuck = true;
            return false;
        }
        for (r, &go) in recvs.iter().enumerate() {
            if go {
                let l = self.left(r);
                self.landed[l] = false;
                if self.call(r) == Some(Call::Both) {
                    self.got[r] = true;
                } else {
                    self.pc[r] += 1;
                }
            }
        }
        for (r, &go) in sends.iter().enumerate() {
            if go {
                // An eager message lands now unless its receive took it
                // directly in this round (only a rendezvous does that).
                if self.eager {
                    self.landed[r] = true;
                }
                if self.orders[r] == Order::Both {
                    self.sent[r] = true;
                } else {
                    self.pc[r] += 1;
                }
            }
        }
        for r in 0..p {
            if self.orders[r] == Order::Both && self.pc[r] == 0 && self.sent[r] && self.got[r] {
                self.pc[r] = 1;
            }
        }
        self.rounds += 1;
        true
    }

    /// Runs it out: whether it completed.
    pub fn finish(&mut self) -> bool {
        while self.round() {}
        self.done()
    }

    /// The rank `r` waits for, if it is blocked.
    pub fn waits_for(&self, r: usize) -> Option<usize> {
        if self.call(r).is_none() || self.send_goes(r) || self.recv_goes(r) {
            return None;
        }
        if self.receiving(r) {
            Some(self.left(r))
        } else if self.sending(r) {
            Some(self.right(r))
        } else {
            None
        }
    }
}

/// Whether the ring of `orders` completes with messages of `size` bytes,
/// and in how many rounds.
pub fn completes(orders: &[Order], size: f64) -> (bool, usize) {
    let mut run = RingRun::new(orders, size);
    let ok = run.finish();
    (ok, run.rounds)
}

/// The even-odd order: even ranks send first, odd ranks receive first.
pub fn parity(p: usize) -> Vec<Order> {
    (0..p)
        .map(|r| {
            if r % 2 == 0 {
                Order::SendFirst
            } else {
                Order::RecvFirst
            }
        })
        .collect()
}

/// The ring, its orders edited by pressing a rank.
#[derive(Clone, Debug)]
pub struct Ranks {
    orders: Vec<Order>,
    large: bool,
    run: RingRun,
}

const R_CX: f64 = 200.0;
const R_CY: f64 = 180.0;
const R_R: f64 = 118.0;

impl Ranks {
    /// `ranks` (2 to 6), `size` (1k or 1m) and `orders`, a letter a rank
    /// (s, r or b; all r by default).
    pub fn new(spec: &FigureSpec) -> Self {
        let p = spec.whole("ranks", 4).clamp(P_MIN as i64, P_MAX as i64) as usize;
        let letters = spec.text("orders", "").as_bytes().to_vec();
        let orders = (0..p)
            .map(|r| match letters.get(r) {
                Some(b's') => Order::SendFirst,
                Some(b'b') => Order::Both,
                _ => Order::RecvFirst,
            })
            .collect::<Vec<_>>();
        Self::fresh(orders, spec.text("size", "1m") != "1k")
    }

    fn fresh(orders: Vec<Order>, large: bool) -> Self {
        let size = SIZES[usize::from(large)];
        Self {
            run: RingRun::new(&orders, size),
            orders,
            large,
        }
    }

    fn p(&self) -> usize {
        self.orders.len()
    }

    fn at(&self, r: usize) -> (f64, f64) {
        let a = -PI / 2.0 + 2.0 * PI * r as f64 / self.p() as f64;
        (R_CX + R_R * a.cos(), R_CY + R_R * a.sin())
    }

    fn lines(&self, r: usize) -> Vec<String> {
        let (right, left) = ((r + 1) % self.p(), (r + self.p() - 1) % self.p());
        match self.orders[r] {
            Order::SendFirst => vec![format!("send → {right}"), format!("recv ← {left}")],
            Order::RecvFirst => vec![format!("recv ← {left}"), format!("send → {right}")],
            Order::Both => vec![format!("sendrecv {right}, {left}")],
        }
    }

    fn rank_state(&self, r: usize) -> String {
        if self.run.call(r).is_none() {
            return "done".to_owned();
        }
        match self.run.waits_for(r) {
            Some(w) => format!("waits for {w}"),
            None => "can go".to_owned(),
        }
    }

    /// The ranks on a cycle of waiting.
    fn cycle(&self) -> Vec<usize> {
        if !self.run.stuck {
            return Vec::new();
        }
        let p = self.p();
        (0..p)
            .filter(|&start| {
                let mut at = start;
                for _ in 0..p {
                    match self.run.waits_for(at) {
                        Some(n) => at = n,
                        None => return false,
                    }
                    if at == start {
                        return true;
                    }
                }
                false
            })
            .collect()
    }

    fn verdicts(&self) -> (bool, bool, usize) {
        let (small, _) = completes(&self.orders, SIZES[0]);
        let (large, rounds) = completes(&self.orders, SIZES[1]);
        (small, large, rounds)
    }

    fn pairs(&self) -> usize {
        self.orders.iter().filter(|o| **o == Order::Both).count()
    }
}

impl Figure for Ranks {
    fn size(&self) -> (u32, u32) {
        (400, 342)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let size = SIZES[usize::from(self.large)];
        svg.text(
            (8.0, 15.0),
            "lf-small",
            &format!(
                "{} messages, eager limit {}: {}",
                bytes(size),
                bytes(EAGER),
                if self.run.eager {
                    "every send is eager"
                } else {
                    "every send is a rendezvous"
                }
            ),
        );
        let cycle = self.cycle();
        for r in 0..self.p() {
            if let Some(w) = self.run.waits_for(r) {
                let (p, q) = shorten(self.at(r), self.at(w), 34.0, 34.0);
                let class = if cycle.contains(&r) {
                    "lf-bad-line lf-dash"
                } else {
                    "lf-line lf-dash"
                };
                svg.arrow(p, q, class);
            }
        }
        for r in 0..self.p() {
            let (x, y) = self.at(r);
            let class = if cycle.contains(&r) {
                "lf-fill-bad"
            } else if self.run.call(r).is_none() {
                "lf-fill-good"
            } else if self.run.waits_for(r).is_some() {
                "lf-fill-warn"
            } else {
                "lf-bit"
            };
            let label = format!(
                "Rank {r}: {}; press to change its order",
                self.lines(r).join(", then ")
            );
            let lines = self.lines(r);
            let pc = self.run.pc[r];
            let state = self.rank_state(r);
            svg.hit(&format!("rank:{r}"), &label, |s| {
                s.rect((x - 48.0, y - 29.0, 96.0, 58.0), 6.0, class);
                s.text(
                    (x, y - 13.0),
                    "lf-mid lf-small lf-bold",
                    &format!("rank {r}"),
                );
                for (k, line) in lines.iter().enumerate() {
                    let cls = if k < pc {
                        "lf-mid lf-small lf-mono lf-muted"
                    } else {
                        "lf-mid lf-small lf-mono"
                    };
                    s.text((x, y + 1.0 + 12.0 * k as f64), cls, line);
                }
                s.text((x, y + 25.0), "lf-mid lf-small lf-muted", &state);
            });
        }
        let middle = if !cycle.is_empty() {
            ("deadlock".to_owned(), "lf-mid lf-bold lf-bad")
        } else if self.run.done() {
            ("completed".to_owned(), "lf-mid lf-bold lf-good")
        } else {
            (format!("round {}", self.run.rounds), "lf-mid lf-small")
        };
        svg.text((R_CX, R_CY + 5.0), middle.1, &middle.0);
        let (small, large, _) = self.verdicts();
        let word = |ok: bool| if ok { "completes" } else { "hangs" };
        svg.text(
            (8.0, 337.0),
            "lf-small lf-muted",
            &format!(
                "This program {} at 1 KiB and {} at 1 MiB.",
                word(small),
                word(large)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "ranks",
                "Ranks",
                (P_MIN as f64, P_MAX as f64, 1.0),
                self.p() as f64,
                self.p().to_string(),
            ),
            pick(
                "size",
                "Message",
                &["1 KiB", "1 MiB"],
                usize::from(self.large),
            ),
            button(
                "step",
                if self.run.done() || self.run.stuck {
                    "Start again"
                } else {
                    "Next round"
                },
                true,
            ),
            button(
                "run",
                "Run to the end",
                !(self.run.done() || self.run.stuck),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("ranks") {
            let p = stop(v, P_MIN as u32, P_MAX as u32) as usize;
            let mut orders = self.orders.clone();
            orders.resize(p, Order::RecvFirst);
            *self = Self::fresh(orders, self.large);
        }
        if let Some(k) = action.picked("size") {
            *self = Self::fresh(self.orders.clone(), k == 1);
        }
        match action.pressed() {
            Some("step") => {
                if self.run.done() || self.run.stuck {
                    *self = Self::fresh(self.orders.clone(), self.large);
                } else {
                    self.run.round();
                    // A round that finds nothing to do marks the hang; show it.
                    if !self.run.done() && !self.run.stuck {
                        let mut probe = self.run.clone();
                        if !probe.round() && probe.stuck {
                            self.run = probe;
                        }
                    }
                }
            }
            Some("run") => {
                self.run.finish();
            }
            _ => {}
        }
        if let Some(r) = action
            .hit("rank:")
            .and_then(|t| t.parse::<usize>().ok())
            .filter(|r| *r < self.p())
        {
            let mut orders = self.orders.clone();
            orders[r] = match orders[r] {
                Order::RecvFirst => Order::SendFirst,
                Order::SendFirst => Order::Both,
                Order::Both => Order::RecvFirst,
            };
            *self = Self::fresh(orders, self.large);
        }
    }

    fn readout(&self) -> String {
        let (small, large, rounds) = self.verdicts();
        let word = |ok: bool| if ok { "completes" } else { "hangs" };
        let now = if !self.cycle().is_empty() {
            format!(
                "After {}, every rank waits for its neighbour in a cycle: deadlock",
                counted(self.run.rounds, "round", "rounds")
            )
        } else if self.run.done() {
            format!(
                "Every rank finished in {}",
                counted(self.run.rounds, "round", "rounds")
            )
        } else {
            let waiting = (0..self.p())
                .filter(|r| self.run.waits_for(*r).is_some())
                .count();
            format!(
                "After {}, {} blocked",
                counted(self.run.rounds, "round", "rounds"),
                if waiting == 1 {
                    "1 rank is".to_owned()
                } else {
                    format!("{waiting} ranks are")
                }
            )
        };
        let tail = if large {
            format!(" (in {} at 1 MiB)", counted(rounds, "round", "rounds"))
        } else {
            String::new()
        };
        format!(
            "{now}. With {} ranks this program {} at 1 KiB and {} at 1 MiB{tail}.",
            self.p(),
            word(small),
            word(large)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let (small, large, rounds) = self.verdicts();
        all_wanted(goal, |key, want| match key {
            "ranks" => is(want, self.p() as f64),
            "ok1k" => flag(want, small),
            "ok1m" => flag(want, large),
            "rounds" => large && is(want, rounds as f64),
            "sr" => is(want, self.pairs() as f64),
            "deadlock" => flag(want, !self.cycle().is_empty()),
            _ => false,
        })
    }
}

// Two peers that write before they read.

/// What the wire moves, and a reader takes, in one tick: the model's choice.
const RATE: u64 = 16 * 1024;
const SND_KIB: [u64; 3] = [16, 64, 256];
const RCV_KIB: [u64; 3] = [64, 128, 256];
const SIZE_MAX_KIB: u64 = 1024;

/// One direction of the exchange, tick by tick (the other is its mirror).
#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    /// Bytes the writer had handed to its kernel, and bytes the reader had
    /// read, after each tick.
    pub written: Vec<u64>,
    pub read: Vec<u64>,
    pub done: bool,
}

/// Each peer writes `size` bytes and then reads `size` (or, with
/// `reader_first`, reads in a thread of its own from the start), through
/// a send buffer `snd` and the other side's receive buffer `rcv`.
pub fn flow(size: u64, snd: u64, rcv: u64, reader_first: bool) -> Flow {
    let (mut written, mut in_snd, mut in_rcv, mut read) = (0u64, 0u64, 0u64, 0u64);
    let mut out = Flow {
        written: vec![0],
        read: vec![0],
        done: false,
    };
    loop {
        let before = (written, in_snd, in_rcv, read);
        if reader_first || written == size {
            let k = in_rcv.min(RATE);
            in_rcv -= k;
            read += k;
        }
        let k = in_snd.min(RATE).min(rcv - in_rcv);
        in_snd -= k;
        in_rcv += k;
        let k = (size - written).min(RATE).min(snd - in_snd);
        written += k;
        in_snd += k;
        if (written, in_snd, in_rcv, read) == before {
            break;
        }
        out.written.push(written);
        out.read.push(read);
        if read == size {
            out.done = true;
            break;
        }
    }
    out
}

/// The largest size, in steps of 16 KiB, at which writing first completes.
pub fn largest(snd: u64, rcv: u64) -> u64 {
    (1..=SIZE_MAX_KIB / 16)
        .map(|k| k * 16 * 1024)
        .filter(|&n| flow(n, snd, rcv, false).done)
        .max()
        .unwrap_or(0)
}

#[derive(Clone, Debug)]
pub struct Buffers {
    size_kib: u64,
    snd: usize,
    rcv: usize,
    reader: bool,
}

impl Buffers {
    /// `size` in KiB, `snd` and `rcv` in KiB (from the figure's choices),
    /// `reader` for the repair.
    pub fn new(spec: &FigureSpec) -> Self {
        let size = spec.whole("size", 64).clamp(16, SIZE_MAX_KIB as i64) as u64;
        let snd = spec.whole("snd", 16) as u64;
        let rcv = spec.whole("rcv", 128) as u64;
        Self {
            size_kib: size / 16 * 16,
            snd: SND_KIB.iter().position(|k| *k == snd).unwrap_or(0),
            rcv: RCV_KIB.iter().position(|k| *k == rcv).unwrap_or(1),
            reader: spec.flag("reader"),
        }
    }

    fn snd_bytes(&self) -> u64 {
        SND_KIB[self.snd] * 1024
    }

    fn rcv_bytes(&self) -> u64 {
        RCV_KIB[self.rcv] * 1024
    }

    fn flow(&self) -> Flow {
        flow(
            self.size_kib * 1024,
            self.snd_bytes(),
            self.rcv_bytes(),
            self.reader,
        )
    }

    /// Whether this size completes and the next one up does not.
    fn edge(&self) -> bool {
        let next = (self.size_kib + 16) * 1024;
        self.flow().done && !flow(next, self.snd_bytes(), self.rcv_bytes(), self.reader).done
    }
}

impl Figure for Buffers {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let f = self.flow();
        let size = self.size_kib * 1024;
        let (snd, rcv) = (self.snd_bytes(), self.rcv_bytes());
        let last_w = *f.written.last().unwrap_or(&0);
        let last_r = *f.read.last().unwrap_or(&0);
        // The pipes, at the end of the run: A to B above, B to A below.
        let in_kernel = last_w - last_r;
        let in_rcv = in_kernel.min(rcv);
        let in_snd = in_kernel - in_rcv;
        svg.text(
            (124.0, 25.0),
            "lf-mid lf-small lf-muted",
            "sender's send buffer",
        );
        svg.text(
            (276.0, 25.0),
            "lf-mid lf-small lf-muted",
            "receiver's receive buffer",
        );
        for (k, (from, to)) in [("A", "B"), ("B", "A")].iter().enumerate() {
            let y = 32.0 + 40.0 * k as f64;
            svg.text(
                (8.0, y + 15.0),
                "lf-small lf-bold",
                &format!("{from} → {to}"),
            );
            svg.rect((54.0, y, 140.0, 24.0), 4.0, "lf-box");
            svg.rect((206.0, y, 140.0, 24.0), 4.0, "lf-box");
            let ws = 140.0 * in_snd as f64 / snd as f64;
            let wr = 140.0 * in_rcv as f64 / rcv as f64;
            if ws > 0.0 {
                svg.rect((54.0, y, ws, 24.0), 4.0, "lf-c1");
            }
            if wr > 0.0 {
                svg.rect((206.0, y, wr, 24.0), 4.0, "lf-c3");
            }
            svg.text(
                (124.0, y + 16.0),
                "lf-mid lf-small",
                &format!("{} / {}", kib(in_snd), kib(snd)),
            );
            svg.text(
                (276.0, y + 16.0),
                "lf-mid lf-small",
                &format!("{} / {}", kib(in_rcv), kib(rcv)),
            );
            svg.arrow((196.0, y + 12.0), (204.0, y + 12.0), "lf-line");
        }
        // The time line.
        let (x0, y0, w, h) = (54.0, 120.0, 330.0, 170.0);
        svg.line((x0, y0 + h), (x0 + w, y0 + h), "lf-rule");
        svg.line((x0, y0), (x0, y0 + h), "lf-rule");
        let ticks = (f.written.len() - 1).max(1) as f64;
        let y_of = |b: u64| y0 + h - h * b as f64 / size as f64;
        let x_of = |i: usize| x0 + w * i as f64 / ticks;
        let path = |series: &[u64]| {
            let mut d = String::new();
            for (i, b) in series.iter().enumerate() {
                let cmd = if i == 0 { 'M' } else { 'L' };
                d.push_str(&format!("{cmd}{:.1} {:.1} ", x_of(i), y_of(*b)));
            }
            d
        };
        if !self.reader && snd + rcv < size {
            let y = y_of(snd + rcv);
            svg.line((x0, y), (x0 + w, y), "lf-bad-line lf-dash lf-thin");
            svg.text(
                (x0 + 4.0, y - 4.0),
                "lf-small lf-bad",
                &format!("send + recv buffers: {}", kib(snd + rcv)),
            );
        }
        svg.path(&path(&f.written), "lf-none lf-accent-line");
        svg.path(&path(&f.read), "lf-none lf-good-line");
        svg.text((x0 - 4.0, y0 + 4.0), "lf-end lf-small", &kib(size));
        svg.text((x0 - 4.0, y0 + h), "lf-end lf-small", "0");
        svg.text(
            (x0 + w, y0 + h + 15.0),
            "lf-end lf-small lf-muted",
            &format!("{} →", counted(f.written.len() - 1, "tick", "ticks")),
        );
        svg.text((x0, y0 + h + 15.0), "lf-small lf-accent", "written by A");
        svg.text((x0 + 100.0, y0 + h + 15.0), "lf-small lf-good", "read by B");
        let end = if f.done {
            ("both peers finished", "lf-small lf-bold lf-good")
        } else {
            (
                "both peers blocked in write: hang",
                "lf-small lf-bold lf-bad",
            )
        };
        svg.text((x0 + 6.0, y0 + 14.0), end.1, end.0);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Message",
                (16.0, SIZE_MAX_KIB as f64, 16.0),
                self.size_kib as f64,
                format!("{} KiB", self.size_kib),
            ),
            pick(
                "snd",
                "Send buffer",
                &["16 KiB", "64 KiB", "256 KiB"],
                self.snd,
            ),
            pick(
                "rcv",
                "Receive buffer",
                &["64 KiB", "128 KiB", "256 KiB"],
                self.rcv,
            ),
            toggle("reader", "Reader thread first", self.reader),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.size_kib = u64::from(stop(v / 16.0, 1, (SIZE_MAX_KIB / 16) as u32)) * 16;
        }
        if let Some(k) = action.picked("snd") {
            self.snd = k.min(2);
        }
        if let Some(k) = action.picked("rcv") {
            self.rcv = k.min(2);
        }
        if action.pressed() == Some("reader") {
            self.reader = !self.reader;
        }
    }

    fn readout(&self) -> String {
        let f = self.flow();
        let size = self.size_kib * 1024;
        let (snd, rcv) = (self.snd_bytes(), self.rcv_bytes());
        if f.done {
            format!(
                "Each peer sends {} through a send buffer of {} and a receive buffer of {}{}: both finish after {}.",
                kib(size),
                kib(snd),
                kib(rcv),
                if self.reader {
                    ", with a reader running from the start"
                } else {
                    ", writing first"
                },
                counted(f.written.len() - 1, "tick", "ticks")
            )
        } else {
            format!(
                "Each peer sends {} through a send buffer of {} and a receive buffer of {}, writing first: each has handed {} to its kernel when both buffers are full, and both block in write for ever.",
                kib(size),
                kib(snd),
                kib(rcv),
                kib(*f.written.last().unwrap_or(&0)),
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "edge" => flag(want, self.edge()),
            "done" => flag(want, self.flow().done),
            "snd" => is(want, SND_KIB[self.snd] as f64),
            "rcv" => is(want, RCV_KIB[self.rcv] as f64),
            "reader" => flag(want, self.reader),
            "size" => is(want, self.size_kib as f64),
            _ => false,
        })
    }
}

/// A byte count in KiB: "144 KiB".
fn kib(n: u64) -> String {
    if n.is_multiple_of(1024) {
        format!("{} KiB", grouped(u128::from(n / 1024)))
    } else {
        bytes(n as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counts the figures' tests pin down.
    const RING_ORDERS: (usize, usize) = (48, 90);
    const LEFT_RANDOM: (u32, u32) = (60, 3);
    const TRY_RANDOM_MEALS: u32 = 138;
    const ORDERED_RANDOM_MEALS: u32 = 96;
    const ORDERED_TOGETHER_MEALS: u32 = 996;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    #[test]
    fn the_lesson_holds_together() {
        use learn_types::{Answer, Step};
        let lesson = deadlock();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{}", steps.len());
        let questions: Vec<_> = lesson.questions().collect();
        assert_eq!(questions.len(), 10);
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
        assert!(
            matches!(steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let answer = |key: &str| {
            questions
                .iter()
                .find(|q| q.id.ends_with(key))
                .map(|q| q.answer.clone())
        };
        assert!(matches!(answer(".orders"), Some(Answer::Number { value, .. }) if value == 4.0));
        assert!(matches!(answer(".evenodd"), Some(Answer::Number { value, .. }) if value == 3.0));
        assert!(matches!(answer(".largest"), Some(Answer::Number { value, .. }) if value == 320.0));
        // Every goal is reachable from its own figure (tested one by one
        // below) and is not reached at the start (the crate's test).
        for q in &questions {
            if let (Answer::Goal { goal }, Some(spec)) = (&q.answer, &q.figure) {
                let f = figure(spec).unwrap();
                assert!(!f.reached(goal), "{}", q.id);
            }
        }
    }

    #[test]
    fn two_threads_in_opposite_orders_deadlock_in_four_of_six() {
        assert_eq!(deadlocking_orders(&[[0, 1], [1, 0]]), (4, 6));
        assert_eq!(deadlocking_orders(&[[0, 1], [0, 1]]), (0, 6));
        // The two orders that escape: one thread takes both first.
        assert!(!ends_in_deadlock(&[[0, 1], [1, 0]], &[0, 0, 1, 1]));
        assert!(!ends_in_deadlock(&[[0, 1], [1, 0]], &[1, 1, 0, 0]));
        assert!(ends_in_deadlock(&[[0, 1], [1, 0]], &[0, 1, 0, 1]));
    }

    #[test]
    fn three_threads_deadlock_only_round_the_ring() {
        let ring = deadlocking_orders(&NEEDS);
        assert_eq!(ring.1, 90);
        assert_eq!(ring, RING_ORDERS);
        let mut unsafe_ones = 0;
        for bits in 0..8u8 {
            let flip: String = (0..3)
                .map(|t| if (bits >> t) & 1 == 1 { '1' } else { '0' })
                .collect();
            let g = Graph::new(&fig("dlock-graph").set("flip", &flip));
            if !g.safe() {
                unsafe_ones += 1;
                assert!(flip == "000" || flip == "111", "{flip}");
            }
        }
        assert_eq!(unsafe_ones, 2);
    }

    #[test]
    fn the_graph_reaches_its_cycle_and_its_safe_order() {
        let mut g = Graph::new(&fig("dlock-graph"));
        assert!(!g.reached("deadlock=1") && !g.reached("safe=1&done=1"));
        for t in 0..3 {
            g.act(&hit(&format!("step:{t}")));
        }
        assert!(g.reached("deadlock=1"));
        assert_eq!(g.cycle().len(), 3);
        // A thread in the cycle cannot move.
        let before = g.pc;
        g.act(&hit("step:0"));
        assert_eq!(g.pc, before);
        let drawn = g.draw();
        assert!(drawn.contains("cycle") && drawn.contains("lf-bad-line"));
        assert!(g.readout().contains("deadlock"));
        // Swap thread 3: A then C. Run every thread out.
        g.act(&hit("flip:2"));
        assert_eq!(g.program(2), [0, 2]);
        assert!(g.safe());
        for _ in 0..10 {
            for t in 0..3 {
                g.act(&hit(&format!("step:{t}")));
            }
        }
        assert!(g.reached("safe=1&done=1&deadlock=0"));
        assert!(g.readout().contains("0 of the 90"));
        g.act(&press("reset"));
        assert!(!g.done() && g.safe());
    }

    #[test]
    fn philosophers_deadlock_livelock_and_eat() {
        // Left first, all together: every one takes a fork in step 1.
        let mut t = Table::new(&fig("dlock-philosophers"));
        assert!(!t.reached("deadlock=1"));
        t.act(&press("run"));
        assert!(t.reached("deadlock=1") && t.steps == 1 && t.meals() == 0);
        assert!(t.draw().contains("deadlock"));
        // One at random: deadlock too, later.
        let mut t = Table::fresh(Strategy::LeftFirst, true);
        t.run();
        assert!(t.deadlocked());
        assert_eq!((t.steps, t.meals()), LEFT_RANDOM);
        // Try and put back, all together: a livelock.
        let mut t = Table::new(&fig("dlock-philosophers"));
        t.act(&choose("strategy", 2));
        t.act(&press("run"));
        assert!(t.reached("strategy=try&sched=together&steps=1000&meals=0"));
        assert!(!t.deadlocked());
        assert_eq!(t.backs, 2500);
        // The same at random eats.
        let mut t = Table::fresh(Strategy::TryBack, true);
        t.run();
        assert_eq!(t.meals(), TRY_RANDOM_MEALS);
        // Lower fork first: no deadlock under either scheduler.
        for random in [false, true] {
            let mut t = Table::fresh(Strategy::Ordered, random);
            t.run();
            assert!(t.reached("strategy=ordered&steps=1000&deadlock=0"));
            let want = if random {
                ORDERED_RANDOM_MEALS
            } else {
                ORDERED_TOGETHER_MEALS
            };
            assert_eq!(t.meals(), want);
        }
        // By hand: philosopher 4 under the order takes F0 first.
        let mut t = Table::fresh(Strategy::Ordered, false);
        assert_eq!(t.forks_of(4), (0, 4));
        t.act(&hit("phil:4"));
        assert_eq!(t.forks[0], Some(4));
        t.act(&hit("phil:0"));
        assert_eq!(t.steps, 1, "philosopher 0 waits for F0");
    }

    #[test]
    fn a_ring_hangs_only_when_every_rank_does_the_same_first() {
        for p in P_MIN..=P_MAX {
            for code in 0..2usize.pow(p as u32) {
                let orders: Vec<Order> = (0..p)
                    .map(|r| {
                        if (code >> r) & 1 == 1 {
                            Order::SendFirst
                        } else {
                            Order::RecvFirst
                        }
                    })
                    .collect();
                let same = orders.iter().all(|o| *o == orders[0]);
                let (large, _) = completes(&orders, 1_048_576.0);
                assert_eq!(large, !same, "{orders:?}");
                let all_recv = orders.iter().all(|o| *o == Order::RecvFirst);
                let (small, _) = completes(&orders, 1024.0);
                assert_eq!(small, !all_recv, "{orders:?}");
            }
            // Sendrecv everywhere: one round at any size.
            assert_eq!(completes(&vec![Order::Both; p], 1_048_576.0), (true, 1));
            // All send first: two rounds when eager.
            assert_eq!(completes(&vec![Order::SendFirst; p], 1024.0), (true, 2));
        }
    }

    #[test]
    fn even_odd_takes_two_rounds_or_three() {
        for p in 2..=P_MAX {
            let (ok, rounds) = completes(&parity(p), 1_048_576.0);
            assert!(ok);
            assert_eq!(rounds, if p % 2 == 0 { 2 } else { 3 }, "{p}");
        }
        // One rank sending first and the rest receiving: P rounds.
        let mut token = vec![Order::RecvFirst; 5];
        token[0] = Order::SendFirst;
        assert_eq!(completes(&token, 1_048_576.0), (true, 5));
    }

    #[test]
    fn the_ranks_figure_reaches_its_goals() {
        let mut f = Ranks::new(&fig("dlock-ranks"));
        assert!(!f.reached("ranks=4&ok1k=1&ok1m=0"));
        f.act(&press("run"));
        assert!(f.reached("deadlock=1"));
        assert!(f.readout().contains("deadlock"));
        // All send first.
        for r in 0..4 {
            f.act(&hit(&format!("rank:{r}")));
        }
        assert!(f.reached("ranks=4&ok1k=1&ok1m=0"));
        f.act(&press("run"));
        assert!(f.reached("deadlock=1"));
        assert!(f.draw().contains("lf-bad-line"));
        // At 1 KiB it completes.
        f.act(&choose("size", 0));
        f.act(&press("run"));
        assert!(f.run.done() && f.run.rounds == 2);
        // Even-odd: ranks 1 and 3 back to receiving first (two more presses).
        for r in [1, 3] {
            f.act(&hit(&format!("rank:{r}")));
            f.act(&hit(&format!("rank:{r}")));
        }
        assert_eq!(f.orders, parity(4));
        assert!(f.reached("ranks=4&ok1m=1&sr=0&rounds=2"));
        // Five ranks: the new rank receives first, and even-odd needs 3.
        f.act(&set("ranks", 5.0));
        assert_eq!(f.orders[4], Order::RecvFirst);
        f.act(&hit("rank:4"));
        assert_eq!(f.orders, parity(5));
        assert!(f.reached("ranks=5&ok1m=1&sr=0&rounds=3"));
        // Stepping shows the rounds one by one.
        f.act(&choose("size", 1));
        for _ in 0..3 {
            f.act(&press("step"));
        }
        assert!(f.run.done());
        assert!(f.readout().contains("Every rank finished in 3 rounds"));
    }

    #[test]
    fn peers_complete_up_to_both_buffers() {
        for snd in SND_KIB {
            for rcv in RCV_KIB {
                let (s, r) = (snd * 1024, rcv * 1024);
                assert_eq!(largest(s, r), (s + r).min(SIZE_MAX_KIB * 1024));
                // The repair completes at the largest size.
                assert!(flow(SIZE_MAX_KIB * 1024, s, r, true).done);
            }
        }
        let hung = flow(160 * 1024, 16 * 1024, 128 * 1024, false);
        assert!(!hung.done);
        assert_eq!(*hung.written.last().unwrap(), 144 * 1024);
        let mut f = Buffers::new(&fig("dlock-buffers"));
        let goal = "edge=1&snd=16&rcv=128&reader=0";
        assert!(!f.reached(goal));
        f.act(&set("size", 144.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("both peers finished"));
        f.act(&set("size", 160.0));
        assert!(f.reached("done=0"));
        assert!(f.draw().contains("hang") && f.readout().contains("144 KiB"));
        f.act(&press("reader"));
        assert!(f.reached("done=1&reader=1"));
        // The question: 64 KiB and 256 KiB.
        f.act(&press("reader"));
        f.act(&choose("snd", 1));
        f.act(&choose("rcv", 2));
        f.act(&set("size", 320.0));
        assert!(f.reached("edge=1&snd=64&rcv=256"));
    }

    #[test]
    fn the_quoted_runs_say_what_the_text_says() {
        assert!(LOCKS_RUN.contains("deadlock"));
        assert!(PEERS_RUN.contains("hung for 1 s"));
        assert!(PHILO_RUN.contains("all 500000 meals eaten"));
        assert_eq!(PHILO_RUN.matches(": deadlock").count(), 4);
        assert!(PEERS_RUN.contains(&format!(
            "SO_SNDBUF {SNDBUF_SEEN} and SO_RCVBUF {RCVBUF_SEEN}"
        )));
        assert!(PEERS_RUN.contains(&format!("handed {HANDED} bytes")));
        assert!(PEERS_RUN.contains("2097152 bytes: both peers finished"));
        assert!(PEERS_RUN.contains("16777216 bytes: both peers finished in 20 ms"));
        assert!(PROC_NET.contains("4096\t16384\t4194304"));
        assert!(PROC_NET.contains("4096\t131072\t33554432"));
    }
}
