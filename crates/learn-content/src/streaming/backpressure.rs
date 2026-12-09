//! Lesson 8: backpressure.
//!
//! Its figures: a Flink job of a source and three operators with bounded
//! buffers between them, run in steps, each operator split into busy,
//! back-pressured and idle time as Flink's metrics split it; a sender and
//! a receiver on one channel, with or without credits; a Structured
//! Streaming query restarting on an hour's backlog, its batches started
//! by Spark's rule for a fixed interval and bounded or not by
//! `maxOffsetsPerTrigger`; and a single-server queue, its mean time in
//! the system against utilisation, with a simulation beside the formula.
//!
//! Flink's behaviour is from the documentation of Apache Flink 2.3
//! (monitoring back pressure, network memory tuning, the configuration
//! page) and, for credit-based flow control, from "A Deep-Dive into
//! Flink's Network Stack" on the Flink site (Nico Kruber, 2019). Kafka's
//! from the Apache Kafka 4.4 documentation (design: push and pull; the
//! producer configuration). Spark's from the Structured Streaming guide
//! and Kafka integration guide of Spark 4.3.0 and from its source at the
//! tag v4.3.0 (`ProgressReporter.scala`: how the two rates of a progress
//! report are computed; `TriggerExecutor.scala`: when the next batch
//! starts and the warning for a batch that falls behind). Delta's
//! `maxFilesPerTrigger` default from the Delta Lake documentation. All
//! read on 9 December 2026. The queue's formulas are the textbook M/M/1
//! and M/D/1 results.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![backpressure()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "bp-chain" => Box::new(Chain::new(spec)),
        "bp-credit" => Box::new(Credit::new(spec)),
        "bp-batch" => Box::new(Micro::new(spec)),
        "bp-queue" => Box::new(Queue::new(spec)),
        _ => return None,
    })
}

// The numbers of the questions.

/// The unbounded queue: arrivals and departures a second, bytes a record.
const MEM_ARRIVE: u64 = 9_000;
const MEM_TAKE: u64 = 8_000;
const MEM_BYTES: u64 = 400;

/// GB (10⁹ bytes) the queue holds after `secs` seconds.
fn queue_gb(secs: u64) -> f64 {
    ((MEM_ARRIVE - MEM_TAKE) * secs * MEM_BYTES) as f64 / 1e9
}

/// Minutes until the queue holds 1 GiB.
fn queue_gib_minutes() -> f64 {
    (1u64 << 30) as f64 / ((MEM_ARRIVE - MEM_TAKE) * MEM_BYTES) as f64 / 60.0
}

/// The outage: the arrival rate, how long the job was down, the deadline,
/// one consumer's rate and the topic's partitions.
const DL_RATE: u64 = 4_000;
const DL_DOWN_MIN: u64 = 30;
const DL_DEADLINE_MIN: u64 = 15;
const DL_EACH: u64 = 1_500;
const DL_PARTITIONS: u64 = 6;

/// The records waiting when the job restarts.
fn dl_backlog() -> u64 {
    DL_RATE * DL_DOWN_MIN * 60
}

/// The capacity, a second, that clears the backlog by the deadline.
fn dl_capacity() -> u64 {
    DL_RATE + dl_backlog() / (DL_DEADLINE_MIN * 60)
}

/// Minutes to clear the backlog with as many consumers as partitions.
fn dl_capped_minutes() -> f64 {
    let capacity = DL_PARTITIONS * DL_EACH;
    dl_backlog() as f64 / (capacity - DL_RATE) as f64 / 60.0
}

/// The sink of the waiting question: ms a write, arrivals a second.
const W_SERVICE_MS: f64 = 2.0;
const W_ARRIVE: f64 = 475.0;

/// Mean ms in an M/M/1 system with mean service `service_ms` and
/// `arrive` arrivals a second.
fn mm1_ms(service_ms: f64, arrive: f64) -> f64 {
    let mu = 1000.0 / service_ms;
    1000.0 / (mu - arrive)
}

#[allow(clippy::too_many_lines)]
fn backpressure() -> Lesson {
    let gb = queue_gb(3600);
    let gib_min = queue_gib_minutes();
    let backlog = dl_backlog();
    let capacity = dl_capacity();
    let consumers = capacity.div_ceil(DL_EACH);
    let capped = dl_capped_minutes();
    let a = Pipe::run_setup(0, 100);
    let b = Pipe::run_setup(1, 100);
    let fewest = Link::fewest(3);
    let short = Link::run(true, fewest - 4, 3, K_RUN);
    let push = Link::run(false, 4, 3, K_RUN);
    let best = Micro::run(4, 2);
    let half = Micro::run(3, 2);
    let double = Micro::run(5, 2);
    let open = Micro::run(0, 2);
    let back = best.batches[5];
    let wait = mm1_ms(W_SERVICE_MS, W_ARRIVE);
    let tenfold_const = 18.0 / 19.0;
    Lesson::new("streaming", "backpressure", "Backpressure", 25)
    .summary("Say what a pipeline does with records it cannot process yet, find the slow operator from its indicators, size credits, batches and capacity for a backlog and a deadline, and predict how waiting grows as a stage nears full capacity.")
    .text(
        r#"
Every lesson of this course so far had its readers keeping up, or catching up later. This one is about the moment one cannot. At the morning peak 9 000 check-ins a second arrive, and the job that counts them handles 8 000. A thousand a second must go somewhere, and there are only three places for them:

- **Keep them** in a buffer. For a burst that is right. For a stream that stays faster than its reader, a buffer is memory until there is none.
- **Drop them.** Sometimes that is right too: a gauge sampled every second can lose a sample. For check-ins that become fares, it is not.
- **Slow the producer**: make the faster side wait until the slower side has room. That is **backpressure**: a full consumer pushes back along the pipe, against the direction the data flows.

A pipeline without backpressure has chosen one of the other two without saying so. An unbounded queue, Rust's `mpsc::channel()`, Python's `queue.Queue()` or `asyncio.Queue()` with no `maxsize`, has chosen to keep, until the process is killed for its memory and everything it kept is lost at once. A UDP socket whose receive buffer is full has chosen to drop: the kernel throws the datagram away. *Threads, locks and channels* showed the third choice in one program, with `sync_channel`. This lesson follows it through a log, a Flink job and a Structured Streaming query, and then into the arithmetic of a queue.
"#,
    )
    .about(
        "hourmem",
        &format!(
            "At the peak, {} check-ins a second arrive and a consumer thread handles {}. Between them is an unbounded queue in memory, and each queued check-in takes {MEM_BYTES} bytes (the model's figure for a small object of five fields). How many GB (10⁹ bytes) does the queue hold after an hour of this?",
            grouped(u128::from(MEM_ARRIVE)),
            grouped(u128::from(MEM_TAKE)),
        ),
        gb,
        0.01,
        "GB",
        &format!(
            "The queue grows by the difference, not by the arrivals: {} a second × 3 600 s = {} check-ins, × {MEM_BYTES} bytes = {} bytes, {} GB ({} GiB).
\nIt grows in a straight line for as long as the peak lasts, so no size is enough for a difference that lasts: in a container limited to 1 GiB (*What a container is made of*) the process is killed after about {} minutes, and the {} check-ins it held are gone with it. The choice to keep has become a choice to drop, made by the kernel. The tempting answer, {} GB, counts every arrival; the consumer takes most of them out.",
            grouped(u128::from(MEM_ARRIVE - MEM_TAKE)),
            grouped(u128::from((MEM_ARRIVE - MEM_TAKE) * 3600)),
            grouped(u128::from((MEM_ARRIVE - MEM_TAKE) * 3600 * MEM_BYTES)),
            tidy(gb, 2),
            tidy(gb * 1e9 / (1u64 << 30) as f64, 2),
            tidy(gib_min, 0),
            grouped(((1u64 << 30) / MEM_BYTES) as u128),
            tidy((MEM_ARRIVE * 3600 * MEM_BYTES) as f64 / 1e9, 2),
        ),
    )
    .hint("Only the difference between arrivals and departures stays in the queue.")
    .text(
        r#"
**The log changes the picture.** Kafka's design section explains why its consumers pull. In a push system "the consumer tends to be overwhelmed when its rate of consumption falls below the rate of production"; with pull, "the consumer simply falls behind and catches up when it can". A consumer asks for the next records when it is ready, at most `max.poll.records` at a time (*Partitions, offsets and consumer groups*), so a slow consumer slows only its own reading. The difference is kept, but on the brokers' disks, in the log, a buffer of a week (`log.retention.hours`, 168) rather than a few gigabytes of somebody's heap. Overload becomes **lag**, a number you can watch, and the producers do not notice the slow reader at all.

So the log turns *keep* from a crash into a choice with a bound, and the bound is retention. A consumer that stays behind for longer than that gets the second outcome after all: records deleted before they were read, reader C's fate in *The log*.

The log pushes back on its own writers when it is the slow side. A producer collects records in `buffer.memory`, 33 554 432 bytes (32 MiB) by default in Kafka 4.4. "If records are sent faster than they can be delivered to the server the producer will block for `max.block.ms` after which it will fail with an exception": 60 000 ms. That is backpressure with a time-out, and your producing code had better expect both halves.

*Partitions, offsets and consumer groups* worked out how long a lag takes to clear: a backlog B, arrivals λ and capacity μ give B ÷ (μ − λ), and never if μ is not above λ. Turned round, it gives the capacity a deadline T needs: μ = λ + B ÷ T.
"#,
    )
    .number(
        "deadline",
        &format!(
            "The counting job was down for {DL_DOWN_MIN} minutes while {} check-ins a second kept arriving, and they still do. It must be caught up {DL_DEADLINE_MIN} minutes after it restarts. What capacity does it need, in check-ins a second?",
            grouped(u128::from(DL_RATE)),
        ),
        capacity as f64,
        "a second",
        &format!(
            "The backlog is {} × {} s = {} check-ins. To clear it in {} s on top of the new arrivals: μ = λ + B ÷ T = {} + {} ÷ {} = {} + {} = {} a second.
\nThe tempting answer is {}, the backlog over the deadline alone. With that capacity the new arrivals eat {} of it every second, and the backlog shrinks by only {} a second: it would take {} minutes, not {DL_DEADLINE_MIN}.",
            grouped(u128::from(DL_RATE)),
            DL_DOWN_MIN * 60,
            grouped(u128::from(backlog)),
            DL_DEADLINE_MIN * 60,
            grouped(u128::from(DL_RATE)),
            grouped(u128::from(backlog)),
            DL_DEADLINE_MIN * 60,
            grouped(u128::from(DL_RATE)),
            grouped(u128::from(backlog / (DL_DEADLINE_MIN * 60))),
            grouped(u128::from(capacity)),
            grouped(u128::from(backlog / (DL_DEADLINE_MIN * 60))),
            grouped(u128::from(DL_RATE)),
            grouped(u128::from(backlog / (DL_DEADLINE_MIN * 60) - DL_RATE)),
            backlog / (backlog / (DL_DEADLINE_MIN * 60) - DL_RATE) / 60,
        ),
    )
    .hint("The capacity must carry the new arrivals and, on top of them, the backlog spread over the deadline.")
    .about(
        "partcap",
        &format!(
            "One consumer of that job handles {} check-ins a second, and `checkins` has {DL_PARTITIONS} partitions. You start as many consumers as the deadline needs. How many minutes after the restart is the job caught up?",
            grouped(u128::from(DL_EACH)),
        ),
        capped,
        0.1,
        "minutes",
        &format!(
            "The deadline needs {} ÷ {} = {consumers} consumers, but a group has at most one working member per partition: {DL_PARTITIONS} work and {} sit idle. The capacity is {DL_PARTITIONS} × {} = {} a second, the backlog shrinks by {} a second, and {} ÷ {} = {} s: {} minutes.
\nAdding partitions now does not help this backlog at all. The {} waiting records are already in the {DL_PARTITIONS} partitions, and only new records go to new ones (moving keys as they do, as that lesson showed). The partition count caps how far a reader of the log can scale out, and it is chosen before the outage. A Structured Streaming query can go a little further: `minPartitions` lets Spark cut one Kafka partition's range into several tasks.",
            grouped(u128::from(capacity)),
            grouped(u128::from(DL_EACH)),
            consumers - DL_PARTITIONS,
            grouped(u128::from(DL_EACH)),
            grouped(u128::from(DL_PARTITIONS * DL_EACH)),
            grouped(u128::from(DL_PARTITIONS * DL_EACH - DL_RATE)),
            grouped(u128::from(backlog)),
            grouped(u128::from(DL_PARTITIONS * DL_EACH - DL_RATE)),
            grouped(u128::from(backlog / (DL_PARTITIONS * DL_EACH - DL_RATE))),
            tidy(capped, 1),
            grouped(u128::from(backlog)),
        ),
    )
    .hint("How many consumers can work on 6 partitions? Then use B ÷ (μ − λ) with their capacity.")
    .text(
        r#"
**Inside a job.** A Flink job is a chain of operators, each run as parallel subtasks, and between one subtask and the next lie queues of network buffers. The Flink 2.3 documentation: "Each subtask has an input queue waiting to consume data and an output queue waiting to send data to the next subtask." Both are bounded. When the slow operator's input queue is full, the operator before it cannot hand over its output. Its output queue fills, and it stops processing, because it has nowhere to put the result. Then its own input queue fills, and so on, up to the source, which stops reading from Kafka. The difference ends up in the log as lag, where there is room for it. Nothing is dropped, and no queue grows past its bound.

The pressure travels upstream, so it shows up away from its cause: the operators before the slow one look blocked, and the slow one looks busy. Flink measures exactly that. Every subtask reports three metrics that add up to about 1 000 ms a second: `busyTimeMsPerSecond` ("busy doing some actual work"), `backPressuredTimeMsPerSecond` and `idleTimeMsPerSecond` ("waiting for something to process"). "If a task has no available output buffers, then that task is considered back pressured." The web UI colours the job graph by them, "Idling tasks are blue, fully back pressured tasks are black, and fully busy tasks are colored red", and its Back Pressure tab gives each subtask a status by the share of its time back pressured: **OK** up to 10%, **LOW** over 10% up to 50%, **HIGH** over 50%. A warning on a task is about the task *after* it: "If you see a warning for `Source`, this means that `Sink` is consuming data slower than `Source` is producing."
"#,
    )
    .figure(
        fig("bp-chain"),
        "A Flink job in the model: a source reading `checkins`, where 1 500 check-ins a second arrive, then parse, enrich and write, one subtask each, with buffers of 200 records between them. In each step of 0.1 s the last operator works first, then each one before it; an operator processes at most its rate, takes only what its input holds and sends only what its output buffer has room for. The bars are each operator's last 2 s, split as Flink splits them: busy (red), back pressured (black), idle (blue), with Flink's status. Before you press anything: if enrich drops to 1 200 a second, which operators will show HIGH? Then set it, press **Run 1 s** a few times, and watch the buffers fill from enrich upwards.",
    )
    .goal(
        "bottleneck",
        "Set-ups A and B hide the rates. Run each for at least 2 s, then press the operator that limits the job, judging by the indicators alone. Name it in both.",
        fig("bp-chain").set("setup", "a"),
        "named_a=1&named_b=1",
        &format!(
            "In A it is **enrich**: busy {} ms a second, while parse ({} ms back pressured) and the source ({}) are HIGH, and write is idle {} ms a second, waiting for enrich. In B it is **write**, busy {} ms a second. The trap in B is enrich: it is busy {} ms a second, more than anything above it, but back pressured for the other {} (LOW): it could work faster if write took its output. Parse and the source are HIGH, further from the cause than enrich.
\nThe rule: follow the back-pressured tasks downstream, and the first task that is not back pressured but busy is the bottleneck. Everything upstream of it waits on it; everything downstream of it waits for it. The lag in Kafka grows in both, at the arrivals minus the bottleneck's rate.",
            ms(a.shares(2)[0]),
            ms(a.shares(1)[1]),
            ms(a.shares(0)[1]),
            ms(a.shares(3)[2]),
            ms(b.shares(3)[0]),
            ms(b.shares(2)[0]),
            ms(b.shares(2)[1]),
        ),
    )
    .hint("A task that is back pressured is waiting for the task after it. Which task is waiting for nobody?")
    .text(
        r#"
**Credits.** Between Flink's TaskManagers the buffers travel over TCP, and many pairs of subtasks share one TCP connection. If a receiver simply stopped reading the socket when it was full, every channel on that connection would stop with it. So Flink controls each channel on its own, with **credit-based flow control** (described in "A Deep-Dive into Flink's Network Stack" on the Flink site). The receiver tells the sender how many buffers it has free for the channel, one **credit** each. The sender sends a buffer only against a credit, and spends the credit. With each buffer it reports its backlog, the buffers waiting behind it, so that the receiver can lend that channel buffers from a shared pool. When the receiver falls behind, the credits run out, and the sender stops that channel only.

In Flink 2.3 the buffers are `taskmanager.memory.segment-size`, 32 kb by default, and "Since Flink 2.0, the number of buffers is not configurable: Flink uses 2 exclusive buffers per channel and 8 floating buffers per gate". How many a channel needs depends on the round trip, because "Assigning credits and sending buffers takes some time (around two roundtrip messages between two nodes)". The documentation's formula, `number_of_buffers = expected_throughput * buffer_roundtrip / buffer_size`, and its example: 320 MB/s × 1 ms ÷ 32 KB = 10 buffers. Fewer, and the sender sits waiting for credits while the link is idle.

In-flight data has a price, which the lesson *State, checkpoints and recovery* collects: "The larger the amount of in-flight data, the longer the checkpoint barrier propagation time." Buffer debloating (`taskmanager.network.memory.buffer-debloat.enabled`, `false` by default) shrinks the buffers so that what is in flight is consumed within a target time, `taskmanager.network.memory.buffer-debloat.target`, 1 s.
"#,
    )
    .text(
        r#"
TCP does the same with bytes (*Addresses, routes and sockets*). Every segment carries the receiver's **window**: how many more bytes it has room for in its socket's receive buffer. The sender may not have more than that in flight unacknowledged; at a window of zero it stops, and only probes now and then. When the receiving program stops reading, its kernel's buffer fills and the window closes; the sending kernel keeps what it cannot send in its own send buffer; and when that is full too, `send()` blocks. The pressure has reached the writing program. This sends into a connection whose other end never reads:

```python
import socket, subprocess, time

server = socket.create_server(("127.0.0.1", 0))
port = server.getsockname()[1]
client = socket.create_connection(("127.0.0.1", port))
reader, _ = server.accept()          # accepted, and never read from

client.setblocking(False)
sent = 0
chunk = b"x" * 65536
while True:
    try:
        sent += client.send(chunk)
    except BlockingIOError:
        break
time.sleep(1)                        # let the last acknowledgement arrive
print(f"sent {sent} bytes before send() would block")
print(subprocess.run(["ss", "-tn", f"sport = :{port} or dport = :{port}"],
                     capture_output=True, text=True).stdout)
```

```
sent 2625024 bytes before send() would block
State Recv-Q Send-Q  Local Address:Port  Peer Address:Port
ESTAB 0      2496512     127.0.0.1:46876    127.0.0.1:33029
ESTAB 128512 0           127.0.0.1:33029    127.0.0.1:46876
```

The reader's kernel holds 128 512 bytes that nobody has read (its `Recv-Q`), and the writer's kernel holds 2 496 512 bytes not yet acknowledged (its `Send-Q`): together, the 2 625 024 that were sent. That is what an ARM Linux server with its kernel's default buffer settings printed; the sizes depend on those settings. A Mac has no `ss`: there `netstat -an -p tcp` shows the same two queues. The window is the credit, counted in bytes.
"#,
    )
    .figure(
        fig("bp-credit"),
        &format!(
            "One channel, in steps of 1 ms. The sender always has more to send; the link carries at most {K_LINK} buffers a ms, a buffer takes {K_DELAY} ms to reach the receiver and a credit {K_DELAY} ms to come back, the model's choices. The receiver has a bound of buffers and processes a fixed number a ms. Without flow control the sender sends all the link takes; with credits it starts with one credit per buffer of the receiver's bound and gets one back for each buffer processed. Pick the mode, set the bound and the rate, and press **Run 40 ms**.",
        ),
    )
    .goal(
        "credits",
        "Make the receiver process its full 3 buffers a ms, with nothing ever over its bound, and give it as few buffers as that allows.",
        fig("bp-credit"),
        &format!("credit=1&rate=3&full=1&over=0&bound_max={fewest}"),
        &format!(
            "Credits, and a bound of {fewest}. A credit goes round in 4 ms: a buffer spends 2 ms on the way, is processed the moment it arrives, and its credit spends 2 ms coming back. To keep 3 buffers a ms moving the sender needs 3 × 4 = {fewest} credits in circulation: the rate times the round trip, Flink's formula and TCP's window both. With {} the receiver gets {} a ms and the sender waits for credits part of every round trip.
\nWithout flow control nothing waits, and the receiver gets 4 buffers a ms for the 3 it processes: one more every ms, {} after 40 ms against a bound of 4. In a real stack that is either memory without limit, or a TCP connection that stops for every channel that shares it.",
            fewest - 4,
            tidy(short.throughput(), 2),
            push.queue,
        ),
    )
    .hint("Switch to credits first. Then count how long one credit takes to come back to the sender.")
    .text(
        r#"
**Structured Streaming**, in micro-batch mode, needs no flow control between its operators: a micro-batch takes a fixed range of offsets, chosen when it starts, works through it, and only then asks for more. It is Kafka's pull, a batch at a time. Overload shows as batches that take longer than their trigger. Spark 4.3.0's guide, for a fixed interval: "If the previous micro-batch takes longer than the interval to complete (i.e. if an interval boundary is missed), then the next micro-batch will start as soon as the previous one completes". The driver logs a warning from `TriggerExecutor.scala`: `Current batch is falling behind. The trigger interval is 10000 milliseconds, but spent 12000 milliseconds`.

What bounds a batch is a limit on its source, and there is none by default. For Kafka, `maxOffsetsPerTrigger`: "Rate limit on maximum number of offsets processed per trigger interval", "proportionally split across topicPartitions of different volume" (`minOffsetsPerTrigger`, with `maxTriggerDelay`, 15m, does the opposite). For files, `maxFilesPerTrigger` or `maxBytesPerTrigger`, "default: no max" for Spark's file source; a Delta table read as a stream has its own `maxFilesPerTrigger`, 1 000 files by default (Delta Lake documentation). With no limit, the first batch after a restart takes the whole backlog: an hour down, a batch of an hour, with its shuffle and its state sized for it. The batch becomes the buffer.

Every batch's progress report (`query.lastProgress`) carries two rates. Spark's source, `ProgressReporter.scala`, computes them as:

- `inputRowsPerSecond`: the batch's rows ÷ the time from the previous batch's start to this one's;
- `processedRowsPerSecond`: the batch's rows ÷ the time this batch took.
"#,
    )
    .figure(
        fig("bp-batch"),
        &format!(
            "A query on `checkins` restarts after an hour down: {} check-ins wait, and {} more arrive every second. In the model a batch costs {} s of fixed work plus 1 s for every {} rows, the model's choices. Batches start by Spark's rule for a fixed interval, or straight after each other when the trigger is unspecified. The model calls the query caught up at the first batch that starts with at most a minute of check-ins waiting. The upper plot is the lag at each batch's start, the lower one each batch's length, over the first hour.",
            grouped(B_BACKLOG as u128),
            grouped(u128::from(B_ARRIVE_MS * 1000)),
            B_FIXED_MS / 1000,
            grouped(u128::from(B_ROWS_MS * 1000)),
        ),
    )
    .goal(
        "cap",
        "Make the query catch up within 20 minutes of the restart, with no batch longer than 15 s.",
        fig("bp-batch"),
        "drained_max=1200&longest_max=15",
        &format!(
            "`maxOffsetsPerTrigger` of 100 000, with a trigger of 10 s or less. Each batch takes {} s, longer than a 10 s interval, so batches run back to back and the query is caught up after {} minutes. Its progress reports meanwhile say `inputRowsPerSecond` {} and `processedRowsPerSecond` {}: the same, because each batch starts the moment the last one ends.
\nThe neighbours fail on either side. At 200 000 the backlog goes a little faster, {} minutes, but each batch takes {} s. At 50 000 a batch takes {} s, less than the interval, so the query waits for each boundary and reads only 50 000 every 10 s: {} minutes. Small batches pay the fixed cost more often, and while behind, an interval longer than a batch throws time away. With no limit the first batch holds all {} rows and takes {} s, twelve minutes in which nothing is written and the next batch's backlog grows.",
            tidy(best.batches[0].took_ms as f64 / 1000.0, 0),
            tidy(best.drained_s().unwrap_or(0.0) / 60.0, 1),
            grouped(back.input_rate().round() as u128),
            grouped(back.processed_rate().round() as u128),
            tidy(double.drained_s().unwrap_or(0.0) / 60.0, 1),
            tidy(double.longest_s(), 0),
            tidy(half.batches[0].took_ms as f64 / 1000.0, 0),
            tidy(half.drained_s().unwrap_or(0.0) / 60.0, 1),
            grouped(B_BACKLOG as u128),
            tidy(open.longest_s(), 0),
        ),
    )
    .hint("Find the limit whose batches take at most 15 s, then check whether a batch is shorter than the interval and waits.")
    .choice(
        "rates",
        "A query has a trigger of 10 s. Batch after batch, its progress reports show `inputRowsPerSecond` about 9 800 and `processedRowsPerSecond` about 10 100. What do you conclude?",
        &[
            "It keeps up comfortably: it processes faster than rows arrive",
            "It has almost no headroom: each batch takes about as long as the time between batch starts, so a burst will put it behind",
            "It is falling behind, and the lag is growing",
            "The interval is too long: a 5 s trigger would let it process faster",
        ],
        1,
        "The two rates share a numerator, the batch's rows. Their ratio is the time between batch starts over the batch's own length: 10 100 ÷ 9 800 = 1.03, so a batch takes about 97% of the time from one start to the next. The batches run nearly back to back, at about 10 s each, using all but a sliver of the interval. That is a query at capacity, not one with room to spare: reading processed above input as headroom is the usual mistake, and it would take a ratio well above 1 to mean that.
\nIt is not falling behind yet: without a limit that shows as `processedRowsPerSecond` below `inputRowsPerSecond`, batches that take longer than the gap before them and so grow; with a limit the two can be equal while the lag grows. Whether the lag itself shrinks, neither number tells you; compare the source's `endOffset` with the topic's end. A shorter trigger does not add capacity; it only adds batches, each with its fixed cost.",
    )
    .text(
        r#"
**Why near full is slow, even without a backlog.** All the arithmetic so far was about averages. Arrivals at 950 a second into a sink that writes 1 000 a second build no backlog on average, and yet records wait: arrivals bunch, writes vary, a queue forms in every bunch, and it drains slowly because the spare capacity is small.

The simplest model that shows it is the **M/M/1 queue**: one server, first come first served, a queue without bound; records arrive at random moments, independently, at a rate λ (a Poisson process); service times are independent and exponential with mean S = 1 ÷ μ. Its **utilisation** is ρ = λ ÷ μ, which must be below 1, and in the long run a record spends on average

```
W  = 1 ÷ (μ − λ) = S ÷ (1 − ρ)      waiting and being served
Wq = ρ × S ÷ (1 − ρ)                waiting only
```

At ρ = 0.5 a record spends 2 service times in the system; at 0.8, 5; at 0.9, 10; at 0.99, 100. The last tenth of capacity costs more than all the rest. Service times that do not vary halve the waiting part (the M/D/1 queue, by the Pollaczek–Khinchine formula: Wq = ρ × S ÷ (2(1 − ρ))), but the climb near 1 stays. Real pipelines are not M/M/1: they batch, run several servers, and get burstier arrivals than Poisson. The lesson carries over: for latency, plan a utilisation well below 1. And the time to clear a backlog, B ÷ (μ − λ), has the same denominator: a stage that runs near full also takes for ever to catch up.
"#,
    )
    .figure(
        fig("bp-queue"),
        "One server that takes S = 1 ms a record on average, with records arriving at random at ρ × 1 000 a second. The curves are the model's mean time in the system, in service times, for service times that vary (exponential) and that do not (constant); the marker is the utilisation you set. **Simulate** pushes 100 000 records through the queue, with arrivals and service times drawn from a fixed generator, and marks the mean it measured.",
    )
    .goal(
        "tenfold",
        "With service times that vary, find the utilisation at which a record spends 10 service times in the system on average.",
        fig("bp-queue"),
        "model=exp&ratio=10",
        &format!(
            "ρ = 0.90: S ÷ (1 − 0.9) = 10 S, of which 9 are waiting and 1 is service. At 0.80 it is 5, at 0.95 it is 20: the last steps cost the most. With constant service times the same 10 S comes only at ρ = 18 ÷ 19 ≈ {}.
\nThe simulation lands near the formula at 0.5 and wanders further from it as ρ nears 1. A queue near full swings slowly between long and empty, and 100 000 records see only a few of those swings, so its mean is measured poorly too: near full, a pipeline's latency is not only high but unpredictable.",
            tidy(tenfold_const, 3),
        ),
    )
    .hint("Move the utilisation and read the time in the system off the readout. Where does S ÷ (1 − ρ) equal 10 S?")
    .number(
        "wait",
        &format!(
            "A sink writes one record in {} ms on average, with times that vary like the model's. {} records a second arrive. What is the mean time, in ms, a record spends waiting and being written?",
            tidy(W_SERVICE_MS, 0),
            W_ARRIVE,
        ),
        wait,
        "ms",
        &format!(
            "μ = 1 000 ÷ {} = {} a second, so ρ = {} ÷ {} = {}. W = 1 ÷ (μ − λ) = 1 ÷ {} s = {} ms: {} service times, {} ms of them waiting.
\nThe sink is 'only' 95% busy, and a record takes twenty times its write. Cutting the arrivals by 25 a second, to 450 (90%), halves it to {} ms. That is the case for headroom: the last few percent of utilisation are paid for in latency, not throughput.",
            tidy(W_SERVICE_MS, 0),
            tidy(1000.0 / W_SERVICE_MS, 0),
            W_ARRIVE,
            tidy(1000.0 / W_SERVICE_MS, 0),
            tidy(W_ARRIVE * W_SERVICE_MS / 1000.0, 2),
            tidy(1000.0 / W_SERVICE_MS - W_ARRIVE, 0),
            tidy(wait, 0),
            tidy(wait / W_SERVICE_MS, 0),
            tidy(wait - W_SERVICE_MS, 0),
            tidy(mm1_ms(W_SERVICE_MS, 450.0), 0),
        ),
    )
    .hint("First the service rate μ in records a second, then W = 1 ÷ (μ − λ).")
    .text(
        r#"
**What to do about it**, in the order to try:

1. **Find the slow operator.** In Flink, the busy task under the back-pressured ones. In Spark, the stage that takes the batch's time (*Reading the Spark UI like a profiler*).
2. **Remove its cause.** Three are common. A skewed key: one subtask busy and its siblings idle, the hot key of *Skew, and four ways to deal with it*. A Python UDF called once a row, every row crossing to a Python worker and back (*Python on the JVM: serialisation, UDFs and Arrow*). A sink called once a row: at 2 ms a call, one subtask writes 500 a second whatever its CPU; write in batches (`foreachBatch` in Spark), or, for a lookup called once a row, go through Flink's async I/O.
3. **Scale out** the slow operator, as far as it can go: a group's readers stop at the partition count, a keyed operator at its hottest key.
4. **Shed load deliberately** when the input is more than you are willing to pay for: sample, drop an event type you can live without, or degrade (count per station, skip the enrichment). Count what you drop, so that it shows on a dashboard rather than in a complaint.

Bigger buffers are not on the list. They absorb a burst; against a lasting difference they only delay the moment the pressure arrives, and in Flink they make checkpoints slower.
"#,
    )
    .text(
        r#"
**In your own code** the same three choices are one line each. `sync_channel(n)` blocks the sender when full, and tokio's `mpsc::channel(n)` makes `send(...).await` wait for room (*Async: futures and executors*): backpressure. `try_send` refuses instead, and lets you drop on purpose and count it:

```rust
use std::sync::mpsc::{TrySendError, sync_channel};
use std::thread;
use std::time::Duration;

fn main() {
    // Room for 100 check-ins between the gate reader and the writer.
    let (tx, rx) = sync_channel::<u32>(100);
    let writer = thread::spawn(move || {
        let mut written = 0;
        for _checkin in rx {
            thread::sleep(Duration::from_micros(200)); // a slow sink: 5 000 a second
            written += 1;
        }
        written
    });
    let (mut sent, mut shed) = (0, 0);
    for checkin in 0..20_000 {
        match tx.try_send(checkin) {
            Ok(()) => sent += 1,
            Err(TrySendError::Full(_)) => shed += 1, // drop it, and count it
            Err(TrySendError::Disconnected(_)) => break,
        }
        thread::sleep(Duration::from_micros(50)); // the gates: 20 000 a second
    }
    drop(tx);
    let written = writer.join().unwrap();
    println!("sent {sent}, shed {shed}, written {written}");
}
```

```
sent 8451, shed 11549, written 8451
```

The counts change from run to run (another run printed `sent 9371, shed 10629`), because a `sleep` of 50 µs lasts longer than asked (on Linux about twice as long, more on a busy machine). What does not change: everything sent was written, nothing waited in memory beyond 100 check-ins, and what was dropped was counted.
"#,
    )
    .multi(
        "fixes",
        "A Flink job's write subtask inserts each record into a database with its own call. It is busy about 1 000 ms a second, and every task before it is HIGH. Which of these raise the job's throughput?",
        &[
            "Raise the write operator's parallelism, if the database can take more connections",
            "Insert in batches of a few hundred records a call",
            "Raise the source's parallelism and add partitions to the topic",
            "Give the channels more buffers, or switch on buffer debloating",
            "Raise the parallelism of parse and enrich",
        ],
        &[0, 1],
        "The bottleneck is write: busy all the time, with everything above it waiting. Only what makes write faster helps: more subtasks of it, if the database scales with them, or fewer calls for the same records, which removes the per-call cost the busy time is made of.
\nThe source, parse and enrich are back pressured: they already wait most of their time, and more of them would wait more. Buffers decide how much waits between the operators, not how fast the slowest one works; debloating would make the job's checkpoints faster, not its writes.",
    )
    .text(
        r#"
**What you can do now**

- Say for any pipeline whether it keeps, drops or slows the producer when its consumer is slower, and what an unbounded buffer costs after an hour.
- Explain why a log turns overload into lag bounded by retention, and work out the capacity a backlog and a deadline need, and what the partitions allow.
- Find the bottleneck of a Flink job from its busy, back-pressured and idle time.
- Explain credit-based flow control and TCP's window, and size the credits a channel needs from its rate and round trip.
- Bound a Structured Streaming query's batches with `maxOffsetsPerTrigger`, and read `inputRowsPerSecond` against `processedRowsPerSecond`.
- Predict the mean wait of a stage from its utilisation, and say why near full is slow.

Next: a database as a stream.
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
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// A share of a second as whole milliseconds.
fn ms(share: f64) -> String {
    grouped((share * 1000.0).round() as u128)
}

// A job of four operators with bounded buffers between them.

/// The operators, in the order the data flows.
const C_NAMES: [&str; 4] = ["source", "parse", "enrich", "write"];
/// Records each buffer between two operators holds.
const C_BOUND: u32 = 200;
/// Steps a second (a step is 0.1 s).
const C_STEPS: u32 = 10;
/// Steps the indicators average over: 2 s.
const C_WINDOW: usize = 20;
/// Check-ins arriving a second, and the source's own rate.
const C_ARRIVE: u32 = 1_500;
const C_SOURCE: u32 = 5_000;
/// The hidden set-ups: the rates of parse, enrich and write.
const C_SETUPS: [[u32; 3]; 2] = [[3_000, 1_200, 2_000], [2_500, 2_000, 1_000]];
/// The bottleneck of each set-up.
const C_TRUTH: [usize; 2] = [2, 3];
/// The rates the open figure starts with.
const C_OPEN: [u32; 3] = [3_000, 2_000, 2_500];

/// Flink's status for a share of time back pressured.
fn status(pressed: f64) -> &'static str {
    if pressed <= 0.1 + 1e-9 {
        "OK"
    } else if pressed <= 0.5 + 1e-9 {
        "LOW"
    } else {
        "HIGH"
    }
}

/// The job, run in steps.
#[derive(Clone, Debug)]
struct Pipe {
    /// Records a second: source, parse, enrich, write.
    rates: [u32; 4],
    /// The buffers after source, parse and enrich.
    bufs: [u32; 3],
    /// Records in Kafka not yet read by the source.
    lag: u64,
    steps: u32,
    /// The last steps: each operator's busy, back-pressured and idle share.
    history: Vec<[[f64; 3]; 4]>,
}

/// An operator's step: it did `done` of its `quota`; the rest of its
/// time was back pressured if `pressed`, idle if not.
fn split(done: u32, quota: u32, pressed: bool) -> [f64; 3] {
    let busy = f64::from(done) / f64::from(quota.max(1));
    let rest = 1.0 - busy;
    if pressed {
        [busy, rest, 0.0]
    } else {
        [busy, 0.0, rest]
    }
}

impl Pipe {
    fn new(ops: [u32; 3]) -> Self {
        Self {
            rates: [C_SOURCE, ops[0], ops[1], ops[2]],
            bufs: [0; 3],
            lag: 0,
            steps: 0,
            history: Vec::new(),
        }
    }

    /// Set-up `k` run for `steps` steps.
    fn run_setup(k: usize, steps: u32) -> Self {
        let mut pipe = Self::new(C_SETUPS[k]);
        for _ in 0..steps {
            pipe.step();
        }
        pipe
    }

    /// One step of 0.1 s: arrivals, then the operators from the last.
    fn step(&mut self) {
        let quota = self.rates.map(|r| r / C_STEPS);
        self.lag += u64::from(C_ARRIVE / C_STEPS);
        let mut shares = [[0.0; 3]; 4];
        let done = quota[3].min(self.bufs[2]);
        self.bufs[2] -= done;
        shares[3] = split(done, quota[3], false);
        for k in (0..3).rev() {
            let input = if k == 0 {
                u32::try_from(self.lag).unwrap_or(u32::MAX)
            } else {
                self.bufs[k - 1]
            };
            let room = C_BOUND - self.bufs[k];
            let wanted = quota[k].min(input);
            let done = wanted.min(room);
            if k == 0 {
                self.lag -= u64::from(done);
            } else {
                self.bufs[k - 1] -= done;
            }
            self.bufs[k] += done;
            shares[k] = split(done, quota[k], room < wanted);
        }
        self.history.push(shares);
        if self.history.len() > C_WINDOW {
            self.history.remove(0);
        }
        self.steps += 1;
    }

    /// Operator `op`'s busy, back-pressured and idle shares over the
    /// window; idle before the first step.
    fn shares(&self, op: usize) -> [f64; 3] {
        if self.history.is_empty() {
            return [0.0, 0.0, 1.0];
        }
        let n = self.history.len() as f64;
        let mut sum = [0.0; 3];
        for h in &self.history {
            for (s, v) in sum.iter_mut().zip(h[op]) {
                *s += v;
            }
        }
        sum.map(|s| s / n)
    }

    fn secs(&self) -> f64 {
        f64::from(self.steps) / f64::from(C_STEPS)
    }
}

/// The job of four operators: rates set by the owner, or hidden in two
/// set-ups whose bottleneck he names.
#[derive(Clone, Debug)]
pub struct Chain {
    /// The hidden set-up shown, or `None` for the open figure.
    setup: Option<usize>,
    pipe: Pipe,
    /// The operator named for each set-up.
    named: [Option<usize>; 2],
    /// The longest run of each set-up, in steps.
    ran: [u32; 2],
    /// Steps left to play.
    left: u32,
}

impl Chain {
    /// `setup` (`a` or `b`, hiding the rates), or the rates `parse`,
    /// `enrich` and `write` (100 to 3 000 a second).
    pub fn new(spec: &FigureSpec) -> Self {
        let setup = match spec.text("setup", "") {
            "a" => Some(0),
            "b" => Some(1),
            _ => None,
        };
        let ops = match setup {
            Some(k) => C_SETUPS[k],
            None => {
                let rate = |name: &str, default: u32| {
                    stop(spec.number(name, f64::from(default)) / 100.0, 1, 30) * 100
                };
                [
                    rate("parse", C_OPEN[0]),
                    rate("enrich", C_OPEN[1]),
                    rate("write", C_OPEN[2]),
                ]
            }
        };
        Self {
            setup,
            pipe: Pipe::new(ops),
            named: [None; 2],
            ran: [0; 2],
            left: 0,
        }
    }

    fn step(&mut self) {
        self.pipe.step();
        if let Some(k) = self.setup {
            self.ran[k] = self.ran[k].max(self.pipe.steps);
        }
    }

    /// Whether set-up `k`'s bottleneck has been named, after a run of 2 s.
    fn found(&self, k: usize) -> bool {
        self.named[k] == Some(C_TRUTH[k]) && self.ran[k] >= C_WINDOW as u32
    }

    fn row_y(op: usize) -> f64 {
        30.0 + 70.0 * op as f64
    }
}

impl Figure for Chain {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let p = &self.pipe;
        let head = match self.setup {
            Some(k) => format!(
                "set-up {}, rates hidden: t = {} s, lag in Kafka {}",
                ["A", "B"][k],
                tidy(p.secs(), 1),
                grouped(u128::from(p.lag))
            ),
            None => format!(
                "t = {} s; 1 500 arrive a second; lag in Kafka {}",
                tidy(p.secs(), 1),
                grouped(u128::from(p.lag))
            ),
        };
        svg.text((8.0, 16.0), "lf-small", &head);
        for (op, name) in C_NAMES.iter().enumerate() {
            let y = Self::row_y(op);
            let shares = p.shares(op);
            let chosen = self.setup.is_some_and(|k| self.named[k] == Some(op));
            let label = format!("Name {name} as the bottleneck");
            svg.hit(&format!("op:{op}"), &label, |s| {
                let class = if chosen { "lf-bit lf-chosen" } else { "lf-bit" };
                s.rect((8.0, y, 80.0, 40.0), 4.0, class);
                s.text((48.0, y + 17.0), "lf-mid lf-small lf-bold", name);
                let second = if chosen {
                    "named".to_owned()
                } else if self.setup.is_some() {
                    "rate hidden".to_owned()
                } else {
                    format!("{}/s", grouped(u128::from(p.rates[op])))
                };
                s.text((48.0, y + 32.0), "lf-mid lf-small lf-muted", &second);
            });
            // The bar: busy, back pressured, idle.
            let (x0, w) = (96.0, 190.0);
            svg.rect((x0, y + 4.0, w, 16.0), 2.0, "lf-box");
            let mut x = x0;
            for (share, class) in shares
                .iter()
                .zip(["lf-fill-bad", "lf-on", "lf-fill-accent"])
            {
                let width = share * w;
                if width > 0.5 {
                    svg.rect((x, y + 4.0, width, 16.0), 0.0, class);
                }
                x += width;
            }
            let state = status(shares[1]);
            let class = if state == "HIGH" {
                "lf-small lf-bold lf-bad"
            } else {
                "lf-small lf-bold"
            };
            svg.text((296.0, y + 17.0), class, state);
            svg.text(
                (96.0, y + 35.0),
                "lf-small",
                &format!(
                    "busy {} · back pressured {} · idle {} ms/s",
                    ms(shares[0]),
                    ms(shares[1]),
                    ms(shares[2])
                ),
            );
            if op < 3 {
                svg.arrow((48.0, y + 41.0), (48.0, y + 69.0), "lf-line");
                let yb = y + 50.0;
                svg.rect((96.0, yb, w, 10.0), 2.0, "lf-box");
                let fill = f64::from(p.bufs[op]) / f64::from(C_BOUND) * w;
                if fill > 0.5 {
                    svg.rect((96.0, yb, fill, 10.0), 2.0, "lf-c2");
                }
                svg.text(
                    (296.0, yb + 9.0),
                    "lf-small lf-muted",
                    &format!("buffer {}/{C_BOUND}", p.bufs[op]),
                );
            }
        }
        for (k, (class, word)) in [
            ("lf-fill-bad", "busy"),
            ("lf-on", "back pressured"),
            ("lf-fill-accent", "idle"),
        ]
        .iter()
        .enumerate()
        {
            let x = 96.0 + 100.0 * k as f64;
            svg.rect((x, 302.0, 10.0, 10.0), 2.0, class);
            svg.text((x + 14.0, 311.0), "lf-small", word);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut out = Vec::new();
        match self.setup {
            Some(k) => out.push(pick("setup", "Set-up", &["A", "B"], k)),
            None => {
                for (i, (id, label)) in [
                    ("parse", "Parse, a second"),
                    ("enrich", "Enrich, a second"),
                    ("write", "Write, a second"),
                ]
                .into_iter()
                .enumerate()
                {
                    let rate = self.pipe.rates[i + 1];
                    out.push(slider(
                        id,
                        label,
                        (100.0, 3000.0, 100.0),
                        f64::from(rate),
                        grouped(u128::from(rate)),
                    ));
                }
            }
        }
        out.push(button("run", "Run 1 s", self.left == 0));
        out
    }

    fn act(&mut self, action: &Action) {
        if self.setup.is_none() {
            for (i, id) in ["parse", "enrich", "write"].into_iter().enumerate() {
                if let Some(v) = action.set(id) {
                    self.pipe.rates[i + 1] = stop(v / 100.0, 1, 30) * 100;
                }
            }
        }
        if let Some(k) = action.picked("setup")
            && self.setup.is_some()
            && k < 2
        {
            self.setup = Some(k);
            self.pipe = Pipe::new(C_SETUPS[k]);
            self.left = 0;
        }
        if action.pressed() == Some("run") && self.left == 0 {
            self.left = C_STEPS;
        }
        if let Some(op) = action.hit("op:").and_then(|o| o.parse::<usize>().ok())
            && op < 4
            && let Some(k) = self.setup
        {
            self.named[k] = Some(op);
        }
        if *action == Action::Tick && self.left > 0 {
            self.left -= 1;
            self.step();
        }
    }

    fn readout(&self) -> String {
        let p = &self.pipe;
        let ops: Vec<String> = (0..4)
            .map(|op| {
                let s = p.shares(op);
                format!(
                    "{} busy {}, back pressured {}, idle {} ({})",
                    C_NAMES[op],
                    ms(s[0]),
                    ms(s[1]),
                    ms(s[2]),
                    status(s[1])
                )
            })
            .collect();
        let mut out = format!(
            "After {} s the lag in Kafka is {} records and the buffers hold {}, {} and {} of {C_BOUND}; in ms a second over the last 2 s, {}",
            tidy(p.secs(), 1),
            grouped(u128::from(p.lag)),
            p.bufs[0],
            p.bufs[1],
            p.bufs[2],
            ops.join("; ")
        );
        if let Some(k) = self.setup {
            match self.named[k] {
                Some(op) => out.push_str(&format!(
                    "; you named {} for set-up {}",
                    C_NAMES[op],
                    ["A", "B"][k]
                )),
                None => out.push_str(&format!(
                    "; press an operator to name it as set-up {}'s bottleneck",
                    ["A", "B"][k]
                )),
            }
        }
        out.push('.');
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "named_a" => is(want, f64::from(u8::from(self.found(0)))),
            "named_b" => is(want, f64::from(u8::from(self.found(1)))),
            "secs_min" => at_least(want, self.pipe.secs()),
            "lag_min" => at_least(want, self.pipe.lag as f64),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.left > 0).then_some(150)
    }
}

// One channel, with or without credits.

/// Ms a buffer or a credit spends on the way.
const K_DELAY: u32 = 2;
/// Buffers the link carries a ms.
const K_LINK: u32 = 4;
/// Ms a run lasts, and the last ms the throughput is measured over.
const K_RUN: u32 = 40;
const K_WINDOW: usize = 20;
/// The largest bound and rate on offer.
const K_BOUND: u32 = 16;
const K_RATE: u32 = 3;

/// The channel, run ms by ms.
#[derive(Clone, Debug)]
struct Link {
    credit: bool,
    bound: u32,
    rate: u32,
    t: u32,
    /// Credits the sender holds.
    credits: u32,
    /// Buffers waiting at the receiver.
    queue: u32,
    /// Buffers on the way: (the ms they arrive, how many).
    flying: Vec<(u32, u32)>,
    /// Credits on the way back.
    returning: Vec<(u32, u32)>,
    /// Buffers processed each ms.
    processed: Vec<u32>,
    /// The most the receiver held over its bound.
    over: u32,
    /// Ms the sender could not send all the link takes for want of credit.
    starved: u32,
}

impl Link {
    fn new(credit: bool, bound: u32, rate: u32) -> Self {
        Self {
            credit,
            bound,
            rate,
            t: 0,
            credits: bound,
            queue: 0,
            flying: Vec::new(),
            returning: Vec::new(),
            processed: Vec::new(),
            over: 0,
            starved: 0,
        }
    }

    fn run(credit: bool, bound: u32, rate: u32, ms: u32) -> Self {
        let mut link = Self::new(credit, bound, rate);
        for _ in 0..ms {
            link.step();
        }
        link
    }

    /// The fewest buffers with which credits keep `rate` a ms moving.
    fn fewest(rate: u32) -> u32 {
        (1..=K_BOUND)
            .find(|b| Self::run(true, *b, rate, K_RUN).full())
            .unwrap_or(K_BOUND)
    }

    fn due(list: &mut Vec<(u32, u32)>, t: u32) -> u32 {
        let n = list.iter().filter(|(at, _)| *at == t).map(|(_, n)| n).sum();
        list.retain(|(at, _)| *at != t);
        n
    }

    fn step(&mut self) {
        let t = self.t;
        self.queue += Self::due(&mut self.flying, t);
        self.over = self.over.max(self.queue.saturating_sub(self.bound));
        self.credits += Self::due(&mut self.returning, t);
        let n = self.rate.min(self.queue);
        self.queue -= n;
        self.processed.push(n);
        let sent = if self.credit {
            if n > 0 {
                self.returning.push((t + K_DELAY, n));
            }
            let sent = K_LINK.min(self.credits);
            self.credits -= sent;
            if sent < K_LINK {
                self.starved += 1;
            }
            sent
        } else {
            K_LINK
        };
        if sent > 0 {
            self.flying.push((t + K_DELAY, sent));
        }
        self.t += 1;
    }

    /// Buffers processed a ms over the last ms measured.
    fn throughput(&self) -> f64 {
        let n = self.processed.len().min(K_WINDOW);
        if n == 0 {
            return 0.0;
        }
        let sum: u32 = self.processed[self.processed.len() - n..].iter().sum();
        f64::from(sum) / n as f64
    }

    /// Whether a whole run kept the receiver at its rate at the end.
    fn full(&self) -> bool {
        self.t >= K_RUN && self.throughput() >= f64::from(self.rate) - 1e-9
    }

    /// Buffers on the way that arrive in `ahead` ms.
    fn in_flight(list: &[(u32, u32)], now: u32, ahead: u32) -> u32 {
        list.iter()
            .filter(|(at, _)| *at == now + ahead - 1)
            .map(|(_, n)| n)
            .sum()
    }
}

/// A sender and a receiver on one channel.
#[derive(Clone, Debug)]
pub struct Credit {
    link: Link,
    /// Ms left to play.
    left: u32,
}

impl Credit {
    /// `credit` (0 or 1), `bound` (1 to 16) and `rate` (1 to 3).
    pub fn new(spec: &FigureSpec) -> Self {
        let credit = spec.flag("credit");
        let bound = stop(spec.number("bound", 4.0), 1, K_BOUND);
        let rate = stop(spec.number("rate", 3.0), 1, K_RATE);
        Self {
            link: Link::new(credit, bound, rate),
            left: 0,
        }
    }

    fn reset(&mut self, credit: bool, bound: u32, rate: u32) {
        self.link = Link::new(credit, bound, rate);
        self.left = 0;
    }

    /// Small squares for `n` buffers, in a row from `x`.
    fn squares(svg: &mut Svg, (x, y): (f64, f64), n: u32, class: &str) {
        for i in 0..n.min(4) {
            svg.rect((x + 11.0 * f64::from(i), y, 9.0, 9.0), 1.5, class);
        }
    }
}

impl Figure for Credit {
    fn size(&self) -> (u32, u32) {
        (400, 274)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let l = &self.link;
        // The two ends.
        svg.rect((8.0, 34.0, 88.0, 76.0), 4.0, "lf-c1");
        svg.text((52.0, 52.0), "lf-mid lf-small lf-bold", "sender");
        svg.text((52.0, 68.0), "lf-mid lf-small", "always has more");
        if l.credit {
            svg.text(
                (52.0, 86.0),
                "lf-mid lf-small",
                &counted(l.credits as usize, "credit", "credits"),
            );
            let starved = l.t > 0 && l.credits == 0;
            svg.text(
                (52.0, 102.0),
                if starved {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small lf-muted"
                },
                if starved { "waiting" } else { "sending" },
            );
        } else {
            svg.text((52.0, 86.0), "lf-mid lf-small", "no credits:");
            svg.text((52.0, 102.0), "lf-mid lf-small", &format!("{K_LINK} a ms"));
        }
        svg.rect((304.0, 34.0, 88.0, 76.0), 4.0, "lf-c3");
        svg.text((348.0, 52.0), "lf-mid lf-small lf-bold", "receiver");
        svg.text(
            (348.0, 68.0),
            "lf-mid lf-small",
            &format!("takes {} a ms", l.rate),
        );
        svg.text(
            (348.0, 86.0),
            "lf-mid lf-small",
            &format!("bound {}", l.bound),
        );
        svg.text(
            (348.0, 102.0),
            "lf-mid lf-small",
            &format!("holds {}", l.queue),
        );
        // The link: buffers going right, credits coming back.
        svg.arrow((100.0, 60.0), (300.0, 60.0), "lf-line");
        svg.text(
            (200.0, 30.0),
            "lf-mid lf-small lf-muted",
            "buffers on the way",
        );
        svg.arrow((300.0, 96.0), (100.0, 96.0), "lf-line lf-dash");
        svg.text(
            (200.0, 124.0),
            "lf-mid lf-small lf-muted",
            "credits coming back",
        );
        for ahead in 1..=K_DELAY {
            // A buffer arriving in 1 ms is nearer the receiver.
            let x = if ahead == 1 { 230.0 } else { 130.0 };
            let n = Link::in_flight(&l.flying, l.t, ahead);
            if n > 0 {
                Self::squares(&mut svg, (x, 43.0), n, "lf-c2");
            }
            let back = Link::in_flight(&l.returning, l.t, ahead);
            // A credit arriving in 1 ms is nearer the sender.
            let xb = if ahead == 1 { 130.0 } else { 230.0 };
            if back > 0 {
                Self::squares(&mut svg, (xb, 79.0), back, "lf-fill-good");
            }
        }
        // The receiver's buffers.
        svg.text(
            (8.0, 146.0),
            "lf-small",
            "the receiver's buffers (outlined: within its bound)",
        );
        let shown = l.queue.max(l.bound);
        for i in 0..shown.min(32) {
            let (row, col) = (i / 16, i % 16);
            let x = 8.0 + 24.0 * f64::from(col);
            let y = 154.0 + 24.0 * f64::from(row);
            let class = if i >= l.bound {
                "lf-fill-bad"
            } else if i < l.queue {
                "lf-c2"
            } else {
                "lf-box"
            };
            svg.rect((x, y, 20.0, 18.0), 2.0, class);
        }
        if shown > 32 {
            svg.text(
                (392.0, 211.0),
                "lf-end lf-small lf-bad",
                &format!("and {} more", shown - 32),
            );
        }
        let over = if l.over == 0 {
            "never over its bound".to_owned()
        } else {
            format!("over its bound by up to {}", l.over)
        };
        svg.text(
            (8.0, 228.0),
            "lf-small",
            &format!(
                "t = {} ms; processed {} a ms lately, of the {} it could",
                l.t,
                tidy(l.throughput(), 2),
                l.rate
            ),
        );
        let wait = if l.credit {
            format!("sender short of credit in {} of {} ms", l.starved, l.t)
        } else {
            format!("sender pushing {K_LINK} a ms whatever the receiver does")
        };
        svg.text(
            (8.0, 246.0),
            if l.over > 0 {
                "lf-small lf-bad"
            } else {
                "lf-small"
            },
            &format!("receiver {over}"),
        );
        svg.text((8.0, 264.0), "lf-small", &wait);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let l = &self.link;
        vec![
            pick(
                "mode",
                "Flow control",
                &["none", "credits"],
                usize::from(l.credit),
            ),
            slider(
                "bound",
                "Receiver's buffers",
                (1.0, f64::from(K_BOUND), 1.0),
                f64::from(l.bound),
                l.bound.to_string(),
            ),
            slider(
                "rate",
                "Receiver takes a ms",
                (1.0, f64::from(K_RATE), 1.0),
                f64::from(l.rate),
                l.rate.to_string(),
            ),
            button("run", "Run 40 ms", self.left == 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        let (credit, bound, rate) = (self.link.credit, self.link.bound, self.link.rate);
        if let Some(m) = action.picked("mode") {
            self.reset(m == 1, bound, rate);
        }
        if let Some(v) = action.set("bound") {
            self.reset(credit, stop(v, 1, K_BOUND), rate);
        }
        if let Some(v) = action.set("rate") {
            self.reset(credit, bound, stop(v, 1, K_RATE));
        }
        if action.pressed() == Some("run") && self.left == 0 {
            if self.link.t >= K_RUN {
                self.reset(credit, bound, rate);
            }
            self.left = K_RUN - self.link.t;
        }
        if *action == Action::Tick && self.left > 0 {
            self.left -= 1;
            self.link.step();
        }
    }

    fn readout(&self) -> String {
        let l = &self.link;
        let mode = if l.credit {
            format!(
                "With credits, the sender holds {} and was short of credit in {} of {} ms",
                l.credits, l.starved, l.t
            )
        } else {
            format!(
                "Without flow control, the sender has sent {} a ms for {} ms",
                K_LINK, l.t
            )
        };
        format!(
            "{mode}; the receiver, with a bound of {} and a rate of {} a ms, holds {}, has been over its bound by up to {}, and processed {} a ms over the last ms measured.",
            l.bound,
            l.rate,
            l.queue,
            l.over,
            tidy(l.throughput(), 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let l = &self.link;
        all_wanted(goal, |key, want| match key {
            "credit" => is(want, f64::from(u8::from(l.credit))),
            "rate" => is(want, f64::from(l.rate)),
            "bound" => is(want, f64::from(l.bound)),
            "bound_max" => at_most(want, f64::from(l.bound)),
            "full" => is(want, f64::from(u8::from(l.full()))),
            "over" => l.t >= K_RUN && is(want, f64::from(l.over)),
            "over_min" => at_least(want, f64::from(l.over)),
            _ => false,
        })
    }

    fn ticking(&self) -> Option<u32> {
        (self.left > 0).then_some(120)
    }
}

// A Structured Streaming query restarting on a backlog.

/// Rows waiting at the restart: an hour of arrivals.
const B_BACKLOG: u64 = 7_200_000;
/// Rows arriving a ms, and processed a ms; a batch's fixed cost in ms.
const B_ARRIVE_MS: u64 = 2;
const B_ROWS_MS: u64 = 10;
const B_FIXED_MS: u64 = 2_000;
/// The time the model runs, in ms: an hour.
const B_HORIZON: u64 = 3_600_000;
/// The query counts as caught up when at most this many rows wait at a
/// batch's start: a minute of arrivals.
const B_CAUGHT: u64 = 120_000;
/// `maxOffsetsPerTrigger` on offer; 0 is none.
const B_CAPS: [u64; 8] = [
    0, 10_000, 20_000, 50_000, 100_000, 200_000, 500_000, 1_000_000,
];
/// Trigger intervals on offer, in s; 0 is unspecified.
const B_TRIGGERS: [u64; 6] = [0, 5, 10, 15, 30, 60];

/// One micro-batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MBatch {
    start_ms: u64,
    rows: u64,
    took_ms: u64,
    /// Rows waiting when it started.
    waiting: u64,
    /// Ms since the previous batch's start; 0 for the first.
    gap_ms: u64,
}

impl MBatch {
    /// The progress report's `inputRowsPerSecond`.
    fn input_rate(&self) -> f64 {
        if self.gap_ms == 0 {
            return f64::INFINITY;
        }
        self.rows as f64 * 1000.0 / self.gap_ms as f64
    }

    /// The progress report's `processedRowsPerSecond`.
    fn processed_rate(&self) -> f64 {
        self.rows as f64 * 1000.0 / self.took_ms.max(1) as f64
    }
}

/// The query's hour.
#[derive(Clone, Debug)]
struct MRun {
    batches: Vec<MBatch>,
}

impl MRun {
    /// When the query caught up, in s.
    fn drained_s(&self) -> Option<f64> {
        self.batches
            .iter()
            .find(|b| b.waiting <= B_CAUGHT)
            .map(|b| b.start_ms as f64 / 1000.0)
    }

    fn longest_s(&self) -> f64 {
        self.batches.iter().map(|b| b.took_ms).max().unwrap_or(0) as f64 / 1000.0
    }

    /// The batch running at `t_ms`, or the last before it.
    fn at(&self, t_ms: u64) -> Option<&MBatch> {
        self.batches.iter().rev().find(|b| b.start_ms <= t_ms)
    }
}

/// Runs the hour with `cap` rows a batch at most (0: none) and an
/// interval of `interval_ms` (0: unspecified), by Spark's rule: the next
/// batch starts at the next interval boundary after this one's start, or
/// at once if this one ended later than that.
fn micro_run(cap: u64, interval_ms: u64) -> MRun {
    let mut batches = Vec::new();
    let (mut t, mut done, mut last) = (0u64, 0u64, None::<u64>);
    while t < B_HORIZON {
        let waiting = B_BACKLOG + B_ARRIVE_MS * t - done;
        let rows = if cap == 0 { waiting } else { waiting.min(cap) };
        let took_ms = B_FIXED_MS + rows / B_ROWS_MS;
        let end = t + took_ms;
        let next = t
            .checked_div(interval_ms)
            .map_or(end, |k| end.max((k + 1) * interval_ms));
        batches.push(MBatch {
            start_ms: t,
            rows,
            took_ms,
            waiting,
            gap_ms: last.map_or(0, |s| t - s),
        });
        last = Some(t);
        done += rows;
        t = next;
    }
    MRun { batches }
}

/// The query, with its limit and its trigger.
#[derive(Clone, Debug)]
pub struct Micro {
    cap: usize,
    trigger: usize,
    run: MRun,
}

impl Micro {
    /// `cap` (rows, 0 for none) and `trigger` (s, 0 for unspecified), each
    /// snapped to the nearest on offer.
    pub fn new(spec: &FigureSpec) -> Self {
        let near = |list: &[u64], v: f64| {
            (0..list.len())
                .min_by(|a, b| {
                    let da = (list[*a] as f64 - v).abs();
                    let db = (list[*b] as f64 - v).abs();
                    da.total_cmp(&db)
                })
                .unwrap_or(0)
        };
        let cap = near(&B_CAPS, spec.number("cap", 0.0));
        let trigger = near(&B_TRIGGERS, spec.number("trigger", 10.0));
        Self {
            cap,
            trigger,
            run: micro_run(B_CAPS[cap], B_TRIGGERS[trigger] * 1000),
        }
    }

    /// The hour for the options `cap` and `trigger` (indices).
    fn run(cap: usize, trigger: usize) -> MRun {
        micro_run(B_CAPS[cap], B_TRIGGERS[trigger] * 1000)
    }

    fn cap_word(&self) -> String {
        match B_CAPS[self.cap] {
            0 => "none".to_owned(),
            c => grouped(u128::from(c)),
        }
    }

    fn trigger_word(&self) -> String {
        match B_TRIGGERS[self.trigger] {
            0 => "unspecified".to_owned(),
            s => format!("{s} s"),
        }
    }

    fn x(t_ms: u64) -> f64 {
        52.0 + 340.0 * t_ms as f64 / B_HORIZON as f64
    }

    /// One batch's report in words.
    fn report(b: &MBatch) -> String {
        format!(
            "{} rows, {} s; input {}/s, processed {}/s",
            grouped(u128::from(b.rows)),
            tidy(b.took_ms as f64 / 1000.0, 1),
            if b.gap_ms == 0 {
                "-".to_owned()
            } else {
                grouped(b.input_rate().round() as u128)
            },
            grouped(b.processed_rate().round() as u128),
        )
    }
}

impl Figure for Micro {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = &self.run;
        // The lag.
        let (top, bottom) = (24.0, 104.0);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "rows waiting at each batch's start",
        );
        svg.line((52.0, bottom), (392.0, bottom), "lf-rule");
        svg.line((52.0, top), (392.0, top), "lf-rule");
        svg.text((48.0, top + 4.0), "lf-end lf-small lf-muted", "7.2 M");
        svg.text((48.0, bottom + 4.0), "lf-end lf-small lf-muted", "0");
        let y_of = |rows: u64| bottom - (bottom - top) * rows as f64 / B_BACKLOG as f64;
        let mut d = String::new();
        for (i, b) in run.batches.iter().enumerate() {
            let cmd = if i == 0 { 'M' } else { 'L' };
            d.push_str(&format!(
                "{cmd}{:.1} {:.1} ",
                Self::x(b.start_ms),
                y_of(b.waiting.min(B_BACKLOG))
            ));
        }
        svg.path(d.trim_end(), "lf-none lf-accent-line");
        if let Some(s) = run.drained_s() {
            let x = Self::x((s * 1000.0) as u64);
            svg.line((x, top), (x, 104.0), "lf-good-line lf-dash");
            svg.line((x, 124.0), (x, 196.0), "lf-good-line lf-dash");
            let anchor = if x > 300.0 { "lf-end" } else { "" };
            let tx = if x > 300.0 { x - 4.0 } else { x + 4.0 };
            svg.text(
                (tx, top + 14.0),
                &format!("{anchor} lf-small lf-good"),
                &format!("caught up at {} min", tidy(s / 60.0, 1)),
            );
        }
        // The batches' lengths.
        let (top2, bottom2) = (124.0, 196.0);
        let longest = run.longest_s();
        let head = if longest > 60.0 {
            format!(
                "batch lengths to 60 s; the longest, {} s, is off it",
                tidy(longest, 0)
            )
        } else {
            "each batch's length, on a scale to 60 s".to_owned()
        };
        let class = if longest > 60.0 {
            "lf-small lf-bad"
        } else {
            "lf-small lf-muted"
        };
        svg.text((8.0, 118.0), class, &head);
        svg.line((52.0, bottom2), (392.0, bottom2), "lf-rule");
        svg.line((52.0, top2), (392.0, top2), "lf-rule lf-dash");
        svg.text((48.0, top2 + 4.0), "lf-end lf-small lf-muted", "60 s");
        svg.text((48.0, bottom2 + 4.0), "lf-end lf-small lf-muted", "0");
        if B_TRIGGERS[self.trigger] > 0 {
            let y = bottom2 - (bottom2 - top2) * B_TRIGGERS[self.trigger] as f64 / 60.0;
            svg.line((52.0, y), (392.0, y), "lf-accent-line lf-dash");
        }
        for b in &run.batches {
            let x = Self::x(b.start_ms);
            let h = (bottom2 - top2) * (b.took_ms as f64 / 60_000.0).min(1.0);
            svg.line((x, bottom2), (x, bottom2 - h), "lf-line lf-thin");
        }
        for m in [0, 15, 30, 45, 60] {
            svg.text(
                (Self::x(m * 60_000), 210.0),
                "lf-mid lf-small",
                &format!("{m}"),
            );
        }
        svg.text(
            (392.0, 222.0),
            "lf-end lf-small lf-muted",
            "minutes after the restart",
        );
        // Two progress reports.
        let early = run.at(300_000);
        let late = run.batches.last();
        if let Some(b) = early {
            svg.text(
                (8.0, 244.0),
                "lf-small",
                &format!("5 min: {}", Self::report(b)),
            );
        }
        if let Some(b) = late {
            svg.text(
                (8.0, 262.0),
                "lf-small",
                &format!("60 min: {}", Self::report(b)),
            );
        }
        let caught = run.drained_s().map_or_else(
            || "not caught up within the hour".to_owned(),
            |s| format!("caught up at {} min", tidy(s / 60.0, 1)),
        );
        svg.text(
            (8.0, 284.0),
            "lf-small lf-bold",
            &format!("{}; longest batch {} s", caught, tidy(longest, 1)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "cap",
                "maxOffsetsPerTrigger",
                (0.0, (B_CAPS.len() - 1) as f64, 1.0),
                self.cap as f64,
                self.cap_word(),
            ),
            slider(
                "trigger",
                "Trigger interval",
                (0.0, (B_TRIGGERS.len() - 1) as f64, 1.0),
                self.trigger as f64,
                self.trigger_word(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("cap") {
            self.cap = stop(v, 0, (B_CAPS.len() - 1) as u32) as usize;
        }
        if let Some(v) = action.set("trigger") {
            self.trigger = stop(v, 0, (B_TRIGGERS.len() - 1) as u32) as usize;
        }
        self.run = Self::run(self.cap, self.trigger);
    }

    fn readout(&self) -> String {
        let run = &self.run;
        let caught = run.drained_s().map_or_else(
            || "it has not caught up within the hour".to_owned(),
            |s| {
                format!(
                    "it catches up {} minutes after the restart",
                    tidy(s / 60.0, 1)
                )
            },
        );
        format!(
            "With maxOffsetsPerTrigger {} and a trigger {}, the query runs {} in the hour, the longest {} s, and {caught}.",
            self.cap_word(),
            self.trigger_word(),
            counted(run.batches.len(), "batch", "batches"),
            tidy(run.longest_s(), 1),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = &self.run;
        all_wanted(goal, |key, want| match key {
            "cap" => is(want, B_CAPS[self.cap] as f64),
            "trigger" => is(want, B_TRIGGERS[self.trigger] as f64),
            "drained_max" => run.drained_s().is_some_and(|s| at_most(want, s)),
            "longest_max" => at_most(want, run.longest_s()),
            _ => false,
        })
    }
}

// A single-server queue.

/// Records the simulation pushes through.
const Q_RECORDS: u32 = 100_000;
/// The largest time in the system the plot shows, in service times.
const Q_TOP: f64 = 30.0;

/// Mean time in the system, in service times, at utilisation `rho`:
/// exponential service (M/M/1) or constant (M/D/1).
fn in_system(rho: f64, constant: bool) -> f64 {
    if constant {
        1.0 + rho / (2.0 * (1.0 - rho))
    } else {
        1.0 / (1.0 - rho)
    }
}

/// The mean time in the system, in service times, of `n` records through
/// one server at utilisation `rho`, drawn from the fixed generator
/// (Lindley's recursion: a record waits for what the one before left).
fn simulate(rho: f64, constant: bool, n: u32) -> f64 {
    let mut k = 0u64;
    let mut draw = || {
        k += 1;
        let u = (mix(k ^ 0x5155_4555) >> 11) as f64 / (1u64 << 53) as f64;
        -(1.0 - u).ln()
    };
    let mut wait = 0.0;
    let mut total = 0.0;
    let mut service = if constant { 1.0 } else { draw() };
    for _ in 0..n {
        total += wait + service;
        let gap = draw() / rho;
        wait = (wait + service - gap).max(0.0);
        service = if constant { 1.0 } else { draw() };
    }
    total / f64::from(n)
}

/// The queue: a utilisation, a kind of service, and a simulation.
#[derive(Clone, Debug)]
pub struct Queue {
    /// Utilisation, in hundredths: 5 to 99.
    rho: u32,
    constant: bool,
    /// The last simulation: its utilisation, its kind and its mean.
    sim: Option<(u32, bool, f64)>,
}

impl Queue {
    /// `rho` (0.05 to 0.99) and `service` (`exp` or `const`).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            rho: stop(spec.number("rho", 0.5) * 100.0, 5, 99),
            constant: spec.text("service", "exp") == "const",
            sim: None,
        }
    }

    fn rho(&self) -> f64 {
        f64::from(self.rho) / 100.0
    }

    fn ratio(&self) -> f64 {
        in_system(self.rho(), self.constant)
    }

    fn x(rho: f64) -> f64 {
        48.0 + 340.0 * rho
    }

    fn y(ratio: f64) -> f64 {
        230.0 - 200.0 * ratio.min(Q_TOP) / Q_TOP
    }

    fn curve(constant: bool) -> String {
        let mut d = String::new();
        for i in 0..=198 {
            let rho = f64::from(i) / 200.0;
            let v = in_system(rho, constant);
            let cmd = if i == 0 { 'M' } else { 'L' };
            d.push_str(&format!("{cmd}{:.1} {:.1} ", Self::x(rho), Self::y(v)));
            if v > Q_TOP {
                break;
            }
        }
        d.trim_end().to_owned()
    }
}

impl Figure for Queue {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            "mean time in the system, in service times",
        );
        for v in [1.0, 10.0, 20.0, 30.0] {
            let y = Self::y(v);
            svg.line((48.0, y), (388.0, y), "lf-rule");
            svg.text((44.0, y + 4.0), "lf-end lf-small lf-muted", &tidy(v, 0));
        }
        svg.line((48.0, 230.0), (388.0, 230.0), "lf-rule");
        for r in [0.0, 0.25, 0.5, 0.75, 1.0] {
            svg.text((Self::x(r), 246.0), "lf-mid lf-small", &tidy(r, 2));
        }
        svg.text(
            (388.0, 262.0),
            "lf-end lf-small lf-muted",
            "utilisation ρ = λ ÷ μ",
        );
        let (exp_class, const_class) = if self.constant {
            ("lf-none lf-line lf-thin lf-dash", "lf-none lf-accent-line")
        } else {
            ("lf-none lf-accent-line", "lf-none lf-line lf-thin lf-dash")
        };
        svg.path(&Self::curve(false), exp_class);
        svg.path(&Self::curve(true), const_class);
        // The utilisation set.
        let x = Self::x(self.rho());
        svg.line((x, 30.0), (x, 230.0), "lf-line lf-thin lf-dash");
        let v = self.ratio();
        svg.circle((x, Self::y(v)), 5.0, "lf-on");
        if let Some((rho, constant, mean)) = self.sim
            && rho == self.rho
            && constant == self.constant
        {
            svg.rect(
                (x - 4.0, Self::y(mean) - 4.0, 8.0, 8.0),
                1.0,
                "lf-fill-good",
            );
        }
        let label = if v > Q_TOP {
            format!("{} S, off the scale", tidy(v, 1))
        } else {
            format!("{} S", tidy(v, 2))
        };
        let (tx, anchor) = if x > 280.0 {
            (x - 8.0, "lf-end lf-small lf-bold")
        } else {
            (x + 8.0, "lf-small lf-bold")
        };
        svg.text((tx, 44.0), anchor, &label);
        // The key.
        svg.line((8.0, 280.0), (28.0, 280.0), exp_class);
        svg.text((32.0, 284.0), "lf-small", "exponential service");
        svg.line((168.0, 280.0), (188.0, 280.0), const_class);
        svg.text((192.0, 284.0), "lf-small", "constant service");
        svg.rect((300.0, 276.0, 8.0, 8.0), 1.0, "lf-fill-good");
        svg.text((312.0, 284.0), "lf-small", "simulated");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rho",
                "Utilisation",
                (0.05, 0.99, 0.01),
                self.rho(),
                tidy(self.rho(), 2),
            ),
            pick(
                "service",
                "Service times",
                &["vary", "constant"],
                usize::from(self.constant),
            ),
            button("sim", "Simulate 100 000 records", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rho") {
            self.rho = stop(v * 100.0, 5, 99);
        }
        if let Some(k) = action.picked("service") {
            self.constant = k == 1;
        }
        if action.pressed() == Some("sim") {
            let mean = simulate(self.rho(), self.constant, Q_RECORDS);
            self.sim = Some((self.rho, self.constant, mean));
        }
    }

    fn readout(&self) -> String {
        let v = self.ratio();
        let kind = if self.constant {
            "constant service times"
        } else {
            "service times that vary as an exponential"
        };
        let mut out = format!(
            "At utilisation {}, {} records a second into a server that takes 1 ms each on average, with {kind}, a record spends {} ms in the system on average, {} ms of it waiting",
            tidy(self.rho(), 2),
            grouped(u128::from(self.rho * 10)),
            tidy(v, 2),
            tidy(v - 1.0, 2),
        );
        if let Some((rho, constant, mean)) = self.sim
            && rho == self.rho
            && constant == self.constant
        {
            out.push_str(&format!(
                "; the simulation of 100 000 records measured {} ms",
                tidy(mean, 2)
            ));
        }
        out.push('.');
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "model" => match want {
                "exp" => !self.constant,
                "const" => self.constant,
                _ => false,
            },
            "ratio" => want
                .parse::<f64>()
                .is_ok_and(|w| (w - self.ratio()).abs() < 0.005),
            "rho" => is(want, self.rho()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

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

    /// Plays a figure until it stops ticking.
    fn play(f: &mut dyn Figure) {
        let mut n = 0;
        while f.ticking().is_some() && n < 1000 {
            f.act(&Action::Tick);
            n += 1;
        }
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("streaming.backpressure.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                }
            }
            all.push('\n');
        }
        all.replace('\u{202f}', " ")
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = backpressure();
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        for run in lesson.steps.windows(3) {
            assert!(
                !run.iter().all(|s| matches!(s, Step::Text { .. })),
                "three text steps in a row"
            );
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(
                    matches!(pair[1], Step::Question(_)),
                    "a figure with nothing after it"
                );
            }
        }
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let all = words(&lesson);
        assert!(!all.contains('—'), "an em dash");
        assert!(all.contains("Next: a database as a stream."));
    }

    #[test]
    fn the_numbers_of_the_questions() {
        let lesson = backpressure();
        assert!((asked(&lesson, "hourmem") - 1.44).abs() < 1e-9);
        assert!((queue_gib_minutes() - 44.7).abs() < 0.05);
        assert_eq!(dl_backlog(), 7_200_000);
        assert!((asked(&lesson, "deadline") - 12_000.0).abs() < 1e-9);
        assert_eq!(dl_capacity().div_ceil(DL_EACH), 8);
        assert!((asked(&lesson, "partcap") - 24.0).abs() < 1e-9);
        assert!((asked(&lesson, "wait") - 40.0).abs() < 1e-9);
        assert!((mm1_ms(2.0, 450.0) - 20.0).abs() < 1e-9);
        let all = words(&lesson);
        assert!(
            all.contains("1 440 000 000 bytes, 1.44 GB (1.34 GiB)"),
            "{all}"
        );
        assert!(all.contains("after about 45 minutes"));
        assert!(all.contains("= 4 000 + 8 000 = 12 000 a second"));
        assert!(all.contains("it would take 30 minutes"));
        assert!(all.contains("1 440 s: 24 minutes"));
        assert!(all.contains("W = 1 ÷ (μ − λ) = 1 ÷ 25 s = 40 ms: 20 service times, 38 ms"));
    }

    #[test]
    fn a_slow_operator_presses_on_everything_before_it() {
        let a = Pipe::run_setup(0, 100);
        let near = |x: f64, y: f64| (x - y).abs() < 1e-9;
        // Enrich is busy all the time; parse and the source are blocked.
        assert!(near(a.shares(2)[0], 1.0));
        assert!(near(a.shares(1)[0], 0.4) && near(a.shares(1)[1], 0.6));
        assert!(near(a.shares(0)[0], 0.24) && near(a.shares(0)[1], 0.76));
        assert!(near(a.shares(3)[0], 0.6) && near(a.shares(3)[2], 0.4));
        assert_eq!(a.bufs[0], C_BOUND);
        assert_eq!(a.bufs[1], C_BOUND);
        // The lag grows by 1 500 − 1 200 a second, once the buffers are full.
        let later = Pipe::run_setup(0, 110);
        assert_eq!(later.lag - a.lag, 300);
        // B: write is the bottleneck; enrich is only LOW.
        let b = Pipe::run_setup(1, 100);
        assert!(near(b.shares(3)[0], 1.0));
        assert!(near(b.shares(2)[0], 0.5) && near(b.shares(2)[1], 0.5));
        assert_eq!(status(b.shares(2)[1]), "LOW");
        assert_eq!(status(b.shares(1)[1]), "HIGH");
        assert_eq!(status(b.shares(3)[1]), "OK");
        // The shares always add up to a second.
        for p in [&a, &b] {
            for op in 0..4 {
                let s = p.shares(op);
                assert!(near(s.iter().sum::<f64>(), 1.0));
            }
        }
    }

    #[test]
    fn the_chain_figure_runs_and_shows() {
        let mut f = Chain::new(&fig("bp-chain"));
        assert!(told(&f).starts_with("After 0 s the lag in Kafka is 0 records"));
        f.act(&set("enrich", 1200.0));
        f.act(&press("run"));
        assert_eq!(f.ticking(), Some(150));
        play(&mut f);
        assert!(f.ticking().is_none());
        assert!((f.pipe.secs() - 1.0).abs() < 1e-9);
        for _ in 0..9 {
            f.act(&press("run"));
            play(&mut f);
        }
        let shown = told(&f);
        assert!(
            shown.contains("enrich busy 1 000, back pressured 0, idle 0 (OK)"),
            "{shown}"
        );
        assert!(
            shown.contains("parse busy 400, back pressured 600, idle 0 (HIGH)"),
            "{shown}"
        );
        let drawn = picture(&f);
        assert!(drawn.contains("HIGH") && drawn.contains("buffer 200/200"));
        assert!(drawn.contains("1 200/s") && drawn.contains(r#"data-hit="op:2""#));
        assert!(drawn.contains("back pressured"));
    }

    #[test]
    fn the_bottleneck_goal_needs_both_set_ups_and_a_run() {
        let lesson = backpressure();
        let (mut f, want) = goal(&lesson, "bottleneck");
        assert!(!f.reached(&want));
        // Naming without a run does not count.
        f.act(&hit("op:2"));
        assert!(!f.reached("named_a=1"));
        for _ in 0..2 {
            f.act(&press("run"));
            play(f.as_mut());
        }
        assert!(f.reached("named_a=1"));
        f.act(&choose("setup", 1));
        f.act(&hit("op:2"));
        for _ in 0..3 {
            f.act(&press("run"));
            play(f.as_mut());
        }
        assert!(!f.reached(&want), "enrich is not B's bottleneck");
        f.act(&hit("op:3"));
        assert!(f.reached(&want));
        assert!(told(f.as_ref()).contains("you named write for set-up B"));
        assert!(picture(f.as_ref()).contains("rate hidden"));
        let all = words(&lesson);
        assert!(all.contains(
            "busy 1 000 ms a second, while parse (600 ms back pressured) and the source (760)"
        ));
        assert!(all.contains("idle 400 ms a second"));
        assert!(all.contains("busy 500 ms a second, more than anything above it, but back pressured for the other 500"));
    }

    #[test]
    fn credits_cover_the_round_trip() {
        // Credits keep the receiver within its bound, always.
        for bound in 1..=K_BOUND {
            for rate in 1..=K_RATE {
                let l = Link::run(true, bound, rate, 60);
                assert_eq!(l.over, 0);
                let flying: u32 = l.flying.iter().map(|(_, n)| n).sum();
                let back: u32 = l.returning.iter().map(|(_, n)| n).sum();
                assert_eq!(l.queue + flying + back + l.credits, bound);
            }
        }
        // The rate times the round trip of 4 ms.
        assert_eq!(Link::fewest(3), 12);
        assert_eq!(Link::fewest(2), 8);
        assert_eq!(Link::fewest(1), 4);
        assert!((Link::run(true, 8, 3, K_RUN).throughput() - 2.0).abs() < 1e-9);
        // Without credits the receiver overflows by a buffer a ms.
        let push = Link::run(false, 12, 3, K_RUN);
        assert_eq!((push.queue, push.over), (38, 29));
        assert!((push.throughput() - 3.0).abs() < 1e-9);
    }

    #[test]
    fn the_credit_figure_reaches_its_goal() {
        let lesson = backpressure();
        let (mut f, want) = goal(&lesson, "credits");
        assert!(!f.reached(&want));
        f.act(&press("run"));
        play(f.as_mut());
        assert!(f.reached("over_min=30"));
        assert!(
            told(f.as_ref())
                .starts_with("Without flow control, the sender has sent 4 a ms for 40 ms")
        );
        assert!(picture(f.as_ref()).contains("more"));
        f.act(&choose("mode", 1));
        f.act(&set("bound", 11.0));
        f.act(&press("run"));
        play(f.as_mut());
        assert!(!f.reached(&want), "11 is too few");
        f.act(&set("bound", 12.0));
        f.act(&press("run"));
        play(f.as_mut());
        assert!(f.reached(&want));
        assert!(f.reached("bound=12"));
        assert!(picture(f.as_ref()).contains("never over its bound"));
        // A second run starts again from the beginning.
        f.act(&press("run"));
        play(f.as_mut());
        assert!(f.reached(&want));
        let all = words(&lesson);
        assert!(all.contains("With 8 the receiver gets 2 a ms"));
        assert!(all.contains("one more every ms, 38 after 40 ms"));
    }

    #[test]
    fn batches_start_by_sparks_rule() {
        // No limit: the first batch takes the whole backlog.
        let open = Micro::run(0, 2);
        assert_eq!(open.batches[0].rows, B_BACKLOG);
        assert!((open.longest_s() - 722.0).abs() < 1e-9);
        // A batch that ends before its boundary waits for it.
        let half = Micro::run(3, 2);
        assert_eq!(half.batches[1].start_ms, 10_000);
        assert_eq!(half.batches[0].took_ms, 7_000);
        // One that ends after it starts the next at once.
        let best = Micro::run(4, 2);
        assert_eq!(best.batches[1].start_ms, 12_000);
        assert!((best.batches[5].input_rate() - best.batches[5].processed_rate()).abs() < 1e-9);
        assert_eq!(best.batches[5].input_rate().round() as u64, 8_333);
        // The goal's only answers: 100 000 with a trigger of at most 10 s.
        let mut ok = Vec::new();
        for (c, cap) in B_CAPS.iter().enumerate() {
            for (t, trigger) in B_TRIGGERS.iter().enumerate() {
                let run = Micro::run(c, t);
                if run.drained_s().is_some_and(|s| s <= 1200.0) && run.longest_s() <= 15.0 {
                    ok.push((*cap, *trigger));
                }
            }
        }
        assert_eq!(ok, vec![(100_000, 0), (100_000, 5), (100_000, 10)]);
        assert!((best.drained_s().unwrap_or(0.0) / 60.0 - 18.8).abs() < 0.05);
        // Shrinking batches show processed above input; growing ones the
        // reverse.
        assert!(open.batches[1].processed_rate() > open.batches[1].input_rate());
        let grow = MBatch {
            start_ms: 10_000,
            rows: 120_000,
            took_ms: 14_000,
            waiting: 120_000,
            gap_ms: 10_000,
        };
        assert!(grow.processed_rate() < grow.input_rate());
    }

    #[test]
    fn the_batch_figure_reaches_its_goal() {
        let lesson = backpressure();
        let (mut f, want) = goal(&lesson, "cap");
        assert!(!f.reached(&want));
        assert!(picture(f.as_ref()).contains("the longest, 722 s, is off it"));
        f.act(&set("cap", 4.0));
        assert!(f.reached(&want));
        assert!(told(f.as_ref()).contains("maxOffsetsPerTrigger 100 000 and a trigger 10 s"));
        let drawn = picture(f.as_ref());
        assert!(drawn.contains("caught up at 18.8 min"), "{drawn}");
        assert!(
            drawn.contains("input 8 333/s, processed 8 333/s"),
            "{drawn}"
        );
        f.act(&set("trigger", 3.0));
        assert!(!f.reached(&want));
        let all = words(&lesson);
        assert!(all.contains("Each batch takes 12 s"));
        assert!(all.contains("`inputRowsPerSecond` 8 333 and `processedRowsPerSecond` 8 333"));
        assert!(all.contains(
            "At 200 000 the backlog goes a little faster, 16.8 minutes, but each batch takes 22 s"
        ));
        assert!(all.contains("At 50 000 a batch takes 7 s"));
        assert!(all.contains("10 s: 39.3 minutes"));
        assert!(all.contains("takes 722 s"));
    }

    #[test]
    fn the_queue_follows_its_formulas() {
        assert!((in_system(0.5, false) - 2.0).abs() < 1e-9);
        assert!((in_system(0.9, false) - 10.0).abs() < 1e-9);
        assert!((in_system(0.99, false) - 100.0).abs() < 1e-6);
        assert!((in_system(18.0 / 19.0, true) - 10.0).abs() < 1e-9);
        // The simulation agrees at light load, and roughly near full.
        let half = simulate(0.5, false, Q_RECORDS);
        assert!((half - 2.0).abs() < 0.06, "{half}");
        let flat = simulate(0.5, true, Q_RECORDS);
        assert!((flat - 1.5).abs() < 0.05, "{flat}");
        let busy = simulate(0.9, false, Q_RECORDS);
        assert!((busy - 10.0).abs() < 2.0, "{busy}");
    }

    #[test]
    fn the_queue_figure_reaches_its_goal() {
        let lesson = backpressure();
        let (mut f, want) = goal(&lesson, "tenfold");
        assert!(!f.reached(&want));
        assert!(
            told(f.as_ref())
                .contains("a record spends 2 ms in the system on average, 1 ms of it waiting")
        );
        f.act(&set("rho", 0.9));
        assert!(f.reached(&want));
        f.act(&choose("service", 1));
        assert!(!f.reached(&want));
        f.act(&choose("service", 0));
        f.act(&set("rho", 0.9));
        f.act(&press("sim"));
        assert!(told(f.as_ref()).contains("the simulation of 100 000 records measured"));
        let drawn = picture(f.as_ref());
        assert!(
            drawn.contains("10 S") && drawn.contains("simulated") && drawn.contains("lf-fill-good")
        );
        f.act(&set("rho", 0.99));
        assert!(picture(f.as_ref()).contains("100 S, off the scale"));
        assert!(words(&lesson).contains("ρ = 18 ÷ 19 ≈ 0.947"));
    }
}
