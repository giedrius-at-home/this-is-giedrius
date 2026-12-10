//! Lesson 3: replication and what an acknowledged write means.
//!
//! Its figures: a partition's three replicas side by side, with a
//! producer whose `acks` is a pick, followers that fetch when pressed and
//! brokers that go down; a table of replication settings against brokers
//! down, saying what can still be written and read and whether an
//! acknowledged record can be lost; the wait for an acknowledgement under
//! each `acks` while a follower is slow or stalls, and the moment it
//! leaves the ISR; and a producer whose reply or request is lost, retried
//! with idempotence off or on.
//!
//! Kafka's settings and defaults were read from the documentation of
//! Apache Kafka 4.4 (the broker, topic and producer configuration pages,
//! the design section, the message format, the operations pages on
//! KRaft, on eligible leader replicas and on basic operations) on
//! 9 December 2026, and the rules of the high watermark, of the ISR and
//! of a diverging epoch from the source at the tag 4.4.0
//! (`Partition.scala`, `ReplicaManager.scala`, `TransactionManager`,
//! `LeaderEpochFileCache`); the text says which is which. The Kafka sink
//! of Structured Streaming is from the Spark 4.3.0 documentation.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![replication()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "rep-isr" => Box::new(Isr::new(spec)),
        "rep-table" => Box::new(Table::new(spec)),
        "rep-wait" => Box::new(Wait::new(spec)),
        "rep-retry" => Box::new(Retry::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// The high watermark question: the three log end offsets, the third
/// replica's out of the ISR.
const HW_LEADER: u32 = 1_042;
const HW_B2: u32 = 1_039;
const HW_B3: u32 = 1_017;
/// The failures question: replication factor and minimum.
const SURVIVE_RF: u32 = 5;
const SURVIVE_MIN: u32 = 2;
/// The stall question: how long B3 stalls and when the write is sent.
const STALL_S: u32 = 45;
const STALL_WRITE_AT: f64 = 12.0;
/// The quorum question: failures to survive.
const QUORUM_F: u32 = 2;

/// The high watermark: the smallest log end offset in the ISR.
fn high_watermark(ends_in_isr: &[u32]) -> u32 {
    ends_in_isr.iter().copied().min().unwrap_or(0)
}

fn replication() -> Lesson {
    let hw = high_watermark(&[HW_LEADER, HW_B2]);
    let survive = Table::with(SURVIVE_RF, SURVIVE_MIN, true, false);
    let stall = Wait::with(Acks::All, 10, STALL_S, 30);
    let stall_wait = stall.latency_ms(STALL_WRITE_AT) / 1000.0;
    let short_lag = Wait::with(Acks::All, 10, STALL_S, 5);
    let quorum = 2 * QUORUM_F + 1;
    Lesson::new(
        "streaming",
        "replication",
        "Replication and what an acknowledged write means",
        25,
    )
    .summary("Say what an acknowledged write has promised under each acks setting, find a partition's high watermark, work out which failures lose data and which stop writes for a replication factor and a minimum, and predict the waits and the duplicates that replication and retries bring.")
    .text(
        r#"
*The log* kept a partition on one broker, and *Partitions, offsets and consumer groups* spread a topic's partitions over many brokers. Either way, each partition so far was one directory on one machine. Lose the machine and the partition is gone: its unread check-ins, and every reader's place in it.

So Kafka keeps each partition on several brokers. The **replication factor** says how many: with 3, every partition has three **replicas** on three brokers. One of them is the **leader**, which takes every write; in Kafka 4.4's design section, "All writes go to the leader of the partition, and reads can go to the leader or the followers of the partition." The others are **followers**, and they copy the leader the way a reader of *The log* reads it: "Followers consume messages from the leader just as a normal Kafka consumer would and apply them to their own log." A follower asks for the offsets after its own end, and the leader sends what it has. "Having the followers pull from the leader has the nice property of allowing the follower to naturally batch together log entries", as the producer's batches did in *The log*.

The operations section's command, with this course's topic:

```
$ bin/kafka-topics.sh --bootstrap-server localhost:9092 --create --topic checkins \
    --partitions 12 --replication-factor 3 --config min.insync.replicas=2
```

`default.replication.factor` is 1, so a topic created without the flag has one copy. This lesson is about what the other two copies buy, and when: what it means that a write was **acknowledged**.
"#,
    )
    .text(
        r#"
**In sync.** The leader keeps the list of replicas that are keeping up, the **in-sync replicas** or **ISR**; the leader is one of them. A follower falls out by the rule of `replica.lag.time.max.ms`, 30 000 ms by default: "If a follower hasn't sent any fetch requests or hasn't consumed up to the leader's log end offset for at least this time, the leader will remove the follower from ISR." A follower that is slow but reaches the end now and then stays in; one that has not been at the end for 30 s goes. In the source at the tag 4.4.0 (`Partition.isFollowerInSync`) it is let back in once its end has reached the high watermark again.

**The high watermark.** A record is **committed** when every replica in the ISR has it, and "Only committed messages are ever given out to the consumer." The boundary is the **high watermark** (HW), in the source (`Partition.maybeIncrementLeaderHW`) "the smallest log end offset among all replicas that are in sync". A log end offset is the offset the next record will get, so the HW is the first offset *not* committed: consumers read below it and nothing at or above it, even though the leader holds those records. The same function has a second rule, which this lesson comes back to: "The HW can only advance if the ISR size is equal or large than the min ISR(min.insync.replicas)."

**acks.** The producer says how much of this it waits for, with `acks`, `all` by default in Kafka 4.4:

- `acks=0`: "the producer will not wait for any acknowledgment from the server at all. The record will be immediately added to the socket buffer and considered sent."
- `acks=1`: "the leader will write the record to its local log but will respond without awaiting full acknowledgement from all followers."
- `acks=all`: "the leader will wait for the full set of in-sync replicas to acknowledge the record." In the source the reply goes out once the HW has passed the record: once it is committed.
"#,
    )
    .number(
        "hw",
        &format!(
            "A partition's three replicas have these log end offsets: the leader B1 {}, B2 {}, B3 {}. B3 stopped fetching a minute ago, and `replica.lag.time.max.ms` is at its default. What is the high watermark?",
            grouped(u128::from(HW_LEADER)),
            grouped(u128::from(HW_B2)),
            grouped(u128::from(HW_B3)),
        ),
        f64::from(hw),
        "",
        &format!(
            "B3 has not been at the leader's end for a minute, longer than the 45 s that 30 s and the half-interval check allow, so it is out of the ISR, which is B1 and B2. The HW is the smallest log end offset among them: the smaller of {} and {}, {}. Consumers read up to offset {}; the {} records from {} on are on the leader alone, so they are not committed yet.
\nThe tempting {} counts B3. Had it still been in the ISR, the HW would be stuck there, and every consumer with it, which is exactly why a follower that stopped is removed. And {} is the leader's own end, which is the HW only when everyone in the ISR has caught up.",
            grouped(u128::from(HW_LEADER)),
            grouped(u128::from(HW_B2)),
            grouped(u128::from(hw)),
            grouped(u128::from(hw - 1)),
            HW_LEADER - hw,
            grouped(u128::from(hw)),
            grouped(u128::from(HW_B3)),
            grouped(u128::from(HW_LEADER)),
        ),
    )
    .hint("Which of the three are in the ISR? Then take the smallest end among those.")
    .figure(
        fig("rep-isr"),
        "Partition `checkins-0` with replication factor 3 and `min.insync.replicas` 2. Each row is a broker's log, and the dashed line is the high watermark: records left of it are committed. The top row is what the producer was told about each record it sent. **Produce** sends a check-in with the chosen `acks`; press **fetch** on a follower to let it copy the leader; press a broker's name to take it down or bring it back. **30 s pass** removes from the ISR every follower that is behind the leader, as `replica.lag.time.max.ms` would, and writes still waiting then time out. The model's choices: a broker that goes down keeps its log, as after a process crash; the controller notices at once (Kafka's waits `broker.session.timeout.ms`, 9 000 ms, without a heartbeat); and it elects a leader only from the ISR, as with unclean election off.",
    )
    .goal(
        "lose",
        "Lose an acknowledged record: make a write acknowledged with `acks=1` vanish from the partition.",
        fig("rep-isr"),
        "lost_one_min=1",
        "Pick acks 1, produce, and take B1 down before either follower fetches. B1 acknowledged r1 the moment it was in its own log. B2 and B3 are still in the ISR, since 30 s have not passed, so the controller makes B2 the leader in epoch 2, and B2 never had r1. The producer was told r1 was written, and no broker that serves the partition has it. Bring B1 back and press its fetch: it cuts r1 off its own log to match the new leader (the leader epochs at the end of this lesson say how it knows where).
\nThis is the case the producer's documentation spells out for `acks=1`: \"should the leader fail immediately after acknowledging the record but before the followers have replicated it then the record will be lost.\" Do the same with `acks=all` and r1 is never acknowledged: B1 waits for the followers, goes down, and the producer gets an error and can send again.",
    )
    .hint("acks 1, one produce, then take the leader down before anyone fetches.")
    .goal(
        "refuse",
        "Now with `acks=all`, bring the partition to a state in which it refuses writes, and produce one to see it.",
        fig("rep-isr"),
        "acks=all&refused=1",
        "Two ways. Take both followers down; or produce and press **30 s pass** before they fetch, so that both leave the ISR. Either way the ISR is B1 alone, 1 replica against a minimum of 2, and the leader turns an `acks=all` write away before appending it: the producer gets `NotEnoughReplicas`. In the source at 4.4.0 the check is in `Partition.appendRecordsToLeader`, and it applies only when `acks` is all.
\nThe partition is still readable: consumers get everything below the high watermark. Only writing stops, on purpose, because a write acknowledged now would exist on one broker. Switch to acks 1 and produce: it is accepted. Then look at the high watermark.",
    )
    .hint("The ISR must fall below `min.insync.replicas`, 2 here. What takes a follower out of the ISR?")
    .text(
        r#"
**What each setting has promised when the send succeeds.** In the Java client `send` returns at once with a future, and your callback, or `get()`, hears the answer; in Python's `confluent-kafka` it is the delivery callback, run from `poll()` or `flush()`. When the answer is success:

- `acks=0`: nothing. The record left through a socket; "the retries configuration will not take effect", and "The offset given back for each record will always be set to -1."
- `acks=1`: one broker, the leader, has the record in its log. In its page cache, that is, as the next part of this lesson shows: not necessarily on a disk.
- `acks=all`: every replica in the ISR has it. That is not every replica: with three replicas and the ISR shrunk to the leader alone, `acks=all` waits for the leader alone, and the design section warns that acknowledgement by all replicas does not mean the full set of assigned replicas.

That gap is what **`min.insync.replicas`** closes, 1 by default, set per topic or for the whole cluster (with eligible leader replicas on, as on a new 4.4 cluster, a value on one broker is not allowed). Its documentation gives the recipe: "A typical scenario would be to create a topic with a replication factor of 3, set `min.insync.replicas` to 2, and produce with `acks` of "all". This ensures that a majority of replicas must persist a write before it's considered successful by the producer and it's visible to consumers." With fewer replicas in the ISR than the minimum, an `acks=all` write fails with `NotEnoughReplicas`, or `NotEnoughReplicasAfterAppend` if the ISR shrank after the leader appended it (the documentation's name; at 4.4.0 the high watermark cannot pass the record under the minimum, so the producer usually sees a timeout instead). A minimum above the replication factor is not an error: the source (`effectiveMinIsr`) uses the smaller of the two.
"#,
    )
    .choice(
        "invisible",
        "`checkins` has replication factor 3 and `min.insync.replicas` 2. Both followers of partition 0 are down, so its ISR is the leader alone. A producer with `acks=1` sends a check-in to it. What happens?",
        &[
            "It is appended and acknowledged, but no consumer sees it until a follower is back in the ISR and has it",
            "It is refused with NotEnoughReplicas, because the ISR is under the minimum",
            "It is appended, acknowledged and read by consumers at once, as an acks=1 write always is",
            "The producer waits until a follower is back, then gets the acknowledgement",
        ],
        0,
        "The minimum guards `acks=all` writes only, so the leader appends this one and answers at once: acknowledged. But the high watermark does not move while the ISR is under the minimum (`maybeIncrementLeaderHW` returns before computing it), and the documentation says it of every write: \"Regardless of the `acks` setting, the messages will not be visible to the consumers until they are replicated to all in-sync replicas and the `min.insync.replicas` condition is met.\" The record sits on the leader, acknowledged and unread, until a follower is back in the ISR and has fetched it. If the leader dies first, it is gone, and no consumer ever saw it.
\nRefusal is what `acks=all` would get. And nothing makes an `acks=1` producer wait for followers: it hears back as soon as the leader has the record.",
    )
    .text(
        r#"
**When is an acknowledged record lost?** The design section's promise: "a committed message will not be lost, as long as there is at least one in sync replica alive, at all times." Take the usual setting, three replicas, a minimum of 2, `acks=all`, and go through the failures:

- **The leader dies before the followers fetched.** With `acks=all` the record was not acknowledged yet; the producer hears an error and sends again. With `acks=1` it was, and it is lost, as you made happen.
- **The leader and one follower die together.** Every acknowledged record was on at least two replicas, but which two? If all three were in sync, the third has everything and leads; its ISR of 1 is under the minimum, so reads go on and `acks=all` writes stop until a broker returns. If the third had already fallen out of the ISR, no in-sync replica is left.
- **No in-sync replica is left, and an out-of-sync one is.** The design section's two choices: "Wait for a replica in the ISR to come back to life and choose this replica as the leader", or "Choose the first replica (not necessarily in the ISR) that comes back to life as the leader." The second is **unclean leader election**, `unclean.leader.election.enable`, `false` by default: "By default from version 0.11.0.0, Kafka chooses the first strategy". Switched on, the partition is back at once, without every record the new leader never had, acknowledged or not. Left off, the partition is offline until an in-sync replica returns, and if that broker's disk is gone, so is the data. Switched on at run time in KRaft mode, it takes effect when the unclean election thread next runs ("default is 5 minutes"), or at once with `kafka-leader-election.sh`.

Kafka 4.4 softens the last case with **eligible leader replicas** (ELR), "enabled by default on new clusters starting 4.1". While the ISR is under the minimum the high watermark does not move, so a replica that leaves the ISR then still holds every committed record. The controller keeps such replicas in a list of their own, and when the ISR is empty it elects "one that is not fenced" from that list, and failing that the last known leader if it is unfenced, before it waits.
"#,
    )
    .figure(
        fig("rep-table"),
        "A partition's settings, and what happens when brokers that hold it go down at once. The writes and reads columns assume the replicas were all in sync before. The last column takes the worst an acknowledged record may have met: it reached only as many replicas as `acks` and the minimum demanded (the ISR may have shrunk to that before the write), and those are among the brokers down. Safe: a broker still up has it. Lost: unclean election makes a broker without it the leader. Offline: the partition waits for a broker that has it to return. The row of one broker down is outlined.",
    )
    .goal(
        "cheapest",
        "Find the cheapest setting, in copies stored, that survives any one broker going down with nothing acknowledged lost and writes still accepted.",
        fig("rep-table"),
        "survives=1&rf_max=3",
        "Replication factor 3, `min.insync.replicas` 2, `acks=all`: the usual setting, now derived. With one replica, one failure ends it. With two, a minimum of 2 stops writes when one goes; a minimum of 1 keeps writing, but then a record may be acknowledged by one broker alone, and that broker going down leaves nobody with it. Three replicas with a minimum of 2 have both: every acknowledged record is on 2 brokers, and with one down, 2 are left to take writes. A minimum of 3 keeps every write on three and stops writes at the first failure.
\n`acks=1` never passes, whatever the replication factor: its records start out on one broker. The bill for one failure tolerated is three copies of the topic on disk, and every byte sent over the network to two followers.",
    )
    .hint("Two things must hold in the outlined row. Raise the replication factor one step at a time and try each minimum.")
    .number(
        "survive",
        &format!(
            "A topic has replication factor {SURVIVE_RF}, `min.insync.replicas` {SURVIVE_MIN} and `acks=all`, with unclean election off. Whichever brokers they are, how many can go down at once with every acknowledged record still on a broker that is up?"
        ),
        f64::from(survive.data_survives()),
        "brokers",
        &format!(
            "An acknowledged record is promised on {SURVIVE_MIN} replicas, the minimum, not on {SURVIVE_RF}: when followers lag, the ISR can shrink to {SURVIVE_MIN} and writes go on. Take those {SURVIVE_MIN} down together and the record is on no live broker, so the answer is {SURVIVE_MIN} − 1 = {}.
\nThe tempting {} is about writing: with all {SURVIVE_RF} in sync, {} can go down and the {SURVIVE_MIN} left still meet the minimum. The two numbers measure different things, and the replication factor sets only the second. To survive f brokers lost at once with nothing acknowledged gone, the minimum must be f + 1.",
            survive.data_survives(),
            survive.writes_survive(),
            survive.writes_survive(),
        ),
    )
    .hint("What is the fewest replicas an acknowledged record may be on?")
    .text(
        r#"
**Acknowledged is not on disk.** None of this involved a disk. The design section: "All data is immediately written to a persistent log on the filesystem without necessarily flushing to disk. In effect this just means that it is transferred into the kernel's pagecache." The settings that would force a flush, `log.flush.interval.messages` and `log.flush.interval.ms` on the broker (`flush.messages` and `flush.ms` per topic), are off by default (9223372036854775807 messages, and no interval), and the topic configuration says why: "In general we recommend you not set this and use replication for durability and allow the operating system's background flush capabilities as it is more efficient." The design section: "we do not want to require the use of fsync on every write", and "Kafka does not require that crashed nodes recover with all their data intact"; a broker that comes back "must fully re-sync again even if it lost unflushed data in its crash" before it rejoins the ISR.

So an acknowledged write is in the memory of at least `min.insync.replicas` machines, and the kernel of each writes it to disk within about half a minute: Linux writes dirty pages back once they are `vm.dirty_expire_centisecs` old, 3000 hundredths of a second on this server (the lesson on virtual memory and the page cache). A killed process loses nothing, since the page cache is the kernel's. A machine that loses power loses its own unwritten pages, and the other replicas still have them. What this does not survive is a **correlated failure**: the replicas going down together, before the write-back. Three brokers in one rack that loses power can lose the last seconds of acknowledged writes on all three at once. The defence is placement, not flushing: with `broker.rack` set, "The rack awareness feature spreads replicas of the same partition across different racks", and in a cloud the racks are availability zones.
"#,
    )
    .multi(
        "fsync",
        "Replication factor 3, `min.insync.replicas` 2, `acks=all`, no flush settings, and all three replicas in sync unless an option says otherwise. Which of these can lose a record the producer was told is written?",
        &[
            "The leader's process is killed right after it acknowledged the record",
            "The leader's machine loses power right after the acknowledgement, before its kernel wrote the record to disk",
            "All three brokers stand in one rack, and the rack loses power a second after the acknowledgement",
            "Unclean election is on; the two replicas that had the record die, and the third, out of sync, is elected",
            "Two of the three brokers die at once",
        ],
        &[2, 3],
        "A killed process leaves its writes in the page cache, which belongs to the kernel: nothing is lost, not even on that broker. A machine that loses power loses its own unwritten pages, but the record was acknowledged only once both followers had it in theirs; the leader comes back short, re-syncs from the new leader, and the record lives on. Two of three dying at once leaves the third with every acknowledged record.
\nThe rack is the correlated failure: three page caches go in the same second, before the write-back, and after the restart no broker has the record. Flushing every write would have saved it, at a cost on every write; placing the replicas in three racks saves it for free. And unclean election gives the guarantee up by design: the new leader never had the record, and the others cut it off to match when they return.",
    )
    .text(
        r#"
**What `acks=all` costs in time.** The leader answers when the high watermark passes the record, and the HW is the smallest end in the ISR, so an `acks=all` write waits for the *slowest* in-sync follower. A majority quorum, the other common way to replicate, waits for the fastest: the design section grants that there "the latency is dependent on only the fastest servers", and that "The ability to commit without the slowest servers is an advantage of the majority vote approach." Kafka's way out is to stop waiting for a slow follower: after `replica.lag.time.max.ms` away from the end it leaves the ISR, and writes go on without it. The leader checks on a schedule of half that interval, and the source says what follows (`ReplicaManager` at 4.4.0): "A follower can lag behind leader for up to config.replicaLagTimeMaxMs x 1.5 before it is removed from ISR". With the default, a stuck follower can hold writes for up to 45 s.

The producer must outwait that, or it gives up on writes that would have succeeded. `request.timeout.ms`, 30 000 ms, "should be larger than replica.lag.time.max.ms (a broker configuration) to reduce the possibility of message duplication due to unnecessary producer retries"; at their defaults the two are equal. `delivery.timeout.ms`, 120 000 ms, bounds the whole send with its retries.
"#,
    )
    .figure(
        fig("rep-wait"),
        "A write every half second for 70 s to a partition with replication factor 3 and `min.insync.replicas` 2, and how long each waits for its acknowledgement, on a logarithmic scale. B2 has each write after the delay you set; B3 after 20 ms, except that it stalls at 10 s for as long as you set (a long garbage-collection pause, say), then catches up. The model's choices: the leader's own append takes 1 ms; a follower leaves the ISR exactly `replica.lag.time.max.ms` after it was last at the end, without Kafka's half-interval check; and it is back in the ISR the moment it has caught up.",
    )
    .about(
        "stall",
        &format!(
            "In the figure's model, B3 stalls at 10 s for {STALL_S} s, with `acks=all` and `replica.lag.time.max.ms` at its default. A write is sent at {} s. How many seconds later is it acknowledged?",
            tidy(STALL_WRITE_AT, 1)
        ),
        stall_wait,
        0.1,
        "s",
        &format!(
            "B3 was last at the leader's end at 10 s, so it leaves the ISR at 10 + 30 = 40 s, and from then on the ISR is B1 and B2, which still meets the minimum. The write of {} s is on B2 within milliseconds, but it is committed only when B3 has it or is out of the ISR: at 40 s, {} s after it was sent. Every write sent between 10 s and 40 s is acknowledged at 40 s, so the first of them waits {}, the longest in the figure; in Kafka, with its check every 15 s, up to 45 s.
\nMove the lag slider down to 5 s and the longest wait is {}. A shorter interval cuts what a stuck follower can cost, and puts followers out of the ISR at every short pause, each time leaving new acknowledged writes on fewer brokers. A stall shorter than the interval never takes B3 out: every write during it waits for its end.",
            tidy(STALL_WRITE_AT, 1),
            tidy(stall_wait, 1),
            duration(stall.longest_ms()),
            duration(short_lag.longest_ms()),
        ),
    )
    .with(fig("rep-wait").set("stall", STALL_S))
    .hint("When does B3 leave the ISR? Until then, the write waits for B3.")
    .text(
        r#"
**When the acknowledgement is lost.** The producer retries a send that failed with a transient error: `retries` is 2147483647 by default, bounded in time by `delivery.timeout.ms`. But a timeout does not say whether the write happened. If the request was lost, the record is not in the log; if the reply was lost, it is, and the retry writes it again. With `enable.idempotence` false, the documentation says, "producer retries due to broker failures, etc., may write duplicates of the retried message in the stream."

The **idempotent producer** removes that duplicate: "the broker assigns each producer an ID and deduplicates messages using a sequence number that is sent by the producer along with every message." The numbers run per partition: the client's `TransactionManager` keeps the next sequence number for each `TopicPartition`, and every batch header carries `producerId`, `producerEpoch` and `baseSequence` (implementation section). The broker keeps the last batches of each producer, "at most 5 batches for each producer", which is why idempotence needs `max.in.flight.requests.per.connection` at 5 or less (5 is its default). In Kafka 4.4 `enable.idempotence` is `true` by default; it needs `acks=all` and `retries` above 0, and "If conflicting configurations are set and idempotence is not explicitly enabled, idempotence is disabled." A producer set to `acks=1` is quietly not idempotent. These are the Java client's defaults: Python's `confluent-kafka` (librdkafka) has `enable.idempotence` false and 1 000 000 requests in flight unless you set them.
"#,
    )
    .figure(
        fig("rep-retry"),
        "One producer sends 6 check-ins to one partition, one batch each, with sequence numbers 0 to 5 and producer id 1000 (the model's). Choose what goes wrong and to which batch: its reply is lost on the way back, or its request on the way there. Up to `max.in.flight.requests.per.connection` batches are out before the producer learns of the trouble; then it sends the hit batch again. The bottom row is the partition's log, with records written twice and records out of order marked.",
    )
    .goal(
        "reorder",
        "With idempotence off, make a single lost message leave the check-ins in the log out of order, with none of them written twice.",
        fig("rep-retry"),
        "idem=0&late_min=1&dup=0",
        "Lose the request of a batch with more than one in flight: c2's request, with 5 in flight. c3 to c6 arrive and are written; the producer times out on c2 and sends it again, and it lands after c6. The documentation warns of exactly this: with more than 1 in flight and idempotence off, \"there is a risk of message reordering after a failed send due to retries\". With 1 in flight nothing overtakes the lost batch, so the order holds, at the price of a round trip per batch.
\nNow switch idempotence on. The broker expects sequence 1 and receives 2: it refuses c3 to c6 as out of order, the producer sends c2 again and the rest after it, and the log is in order. The lost reply you started with becomes a repeat the broker recognises and does not write. Idempotence covers one producer's retries and nothing more: a Spark task that runs again sends its records again as new records, with new sequence numbers, and the Spark 4.3.0 guide says of its Kafka sink that \"some records may be duplicated\" (its own example is a retried send) and tells you to give records a key to remove repeats by when you read.",
    )
    .hint("A lost reply means the record was written. Which loss leaves a hole that later batches can pass?")
    .text(
        r#"
**Leader epochs.** Each new leader of a partition starts a new **leader epoch**, one higher than the last, and every batch it writes carries it (`partitionLeaderEpoch` in the batch header). Each replica keeps, in the source's words, "a cache of (LeaderEpoch => Offset) mappings": where each epoch began. A follower's fetch carries the epoch of the last batch it holds; if the leader's log took another path after that point, the leader answers with a *diverging epoch*, the epoch and the offset at which it ends on the leader (`Partition.scala` at 4.4.0), and the follower cuts its log back to that offset before fetching on. That is how B1 knew what to cut in the first figure. A returning old leader loses exactly the records it had and nobody else got: never committed, so never promised under `acks=all`, and promised under `acks=1`.

**The controller.** Who leads and who is in the ISR is decided by the **controller**: in Kafka 4 a quorum of KRaft controllers, which keep the cluster's metadata in a log of their own, `__cluster_metadata`, replicated by Raft, a majority-vote protocol. "For KRaft clusters, an active session is maintained by sending periodic heartbeats to the controller", and a broker silent for `broker.session.timeout.ms`, 9 000 ms, is fenced. The controllers cannot use the ISR's trick, since they are what decides the ISR. They vote: "A majority of the controllers must be alive in order to maintain availability", so f failures take 2f + 1 controllers: "With 3 controllers, the cluster can tolerate 1 controller failure; with 5 controllers, the cluster can tolerate 2 controller failures." A partition, with the controller as referee, gets by with f + 1: "With this ISR model and f+1 replicas, a Kafka topic can tolerate f failures without losing committed messages."
"#,
    )
    .number(
        "quorum",
        &format!(
            "The cluster's metadata must stay available through any {QUORUM_F} controllers failing at once. How many controllers does the KRaft quorum need?"
        ),
        f64::from(quorum),
        "controllers",
        &format!(
            "A majority must be alive. With {quorum}, {} are left after {QUORUM_F} failures, a majority of {quorum}. With 4, the 2 left are not a majority of 4, so 4 controllers survive only 1 failure, no more than 3 do: a quorum is sized in odd numbers.
\nA partition's data survives {QUORUM_F} failures with {} replicas, f + 1, as long as one in-sync replica lives (and, to keep taking writes then, a minimum of 1). It can afford the smaller number because the controller, outside the partition, decides who is in sync and who leads; the controllers have nobody above them, so they pay for their own majority.",
            quorum - QUORUM_F,
            QUORUM_F + 1,
        ),
    )
    .hint("2f + 1, with f the failures to survive.")
    .text(
        r#"
**What you can do now**

- Say what a write acknowledged with `acks=0`, `1` or `all` has promised, and what `min.insync.replicas` adds to `all`.
- Find the high watermark from the replicas' log ends and the ISR, and say what consumers can read.
- For a replication factor, a minimum and an `acks`, say how many brokers can go down before writes stop and before an acknowledged record can be lost, and what unclean election trades.
- Say why Kafka does not flush every write, what it relies on instead, and which correlated failure that does not survive.
- Predict the wait for an acknowledgement from the followers' delays, and what a stuck follower costs before it leaves the ISR.
- Say when a retry writes a record twice or out of order, and how the idempotent producer prevents it.
- Count the machines a majority quorum and an ISR need to survive f failures.

Next: event time and processing time, and the watermarks that say how late a check-in may still arrive.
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
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A wait in milliseconds as people say it: "20 ms", "1.5 s".
fn duration(ms: f64) -> String {
    if ms < 1000.0 {
        format!("{} ms", tidy(ms, 1))
    } else {
        format!("{} s", tidy(ms / 1000.0, 1))
    }
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether `have` is at least `want`.
fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

/// Names in a sentence: "B1", "B1 and B2", "B1, B2 and B3".
fn listed(names: &[String]) -> String {
    match names {
        [] => "nobody".to_owned(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// The producer's `acks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Acks {
    Zero,
    One,
    All,
}

impl Acks {
    const NAMES: [&'static str; 3] = ["0", "1", "all"];

    fn index(self) -> usize {
        match self {
            Self::Zero => 0,
            Self::One => 1,
            Self::All => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::Zero,
            1 => Self::One,
            _ => Self::All,
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "0" => Self::Zero,
            "1" => Self::One,
            _ => Self::All,
        }
    }

    fn name(self) -> &'static str {
        Self::NAMES[self.index()]
    }
}

// Three replicas of a partition.

/// Brokers holding the partition.
const BROKERS: usize = 3;
/// The most records the producer sends before it must start again.
const MOST_RECORDS: usize = 10;
/// Left edge of the log cells, and the width of one.
const CELL_X: f64 = 76.0;
const CELL_W: f64 = 26.0;

/// A record in a replica's log: the check-in it is, and the leader epoch
/// it was written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    id: u32,
    epoch: u32,
}

/// What the producer was told about a record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Sent with `acks=0`: nothing told.
    Sent,
    Acked,
    /// Waiting for the ISR (`acks=all`).
    Waiting,
    /// Turned away: the ISR is under the minimum.
    Refused,
    /// Not sent: there was no leader.
    NoLeader,
    /// An error after it was appended: timed out, or the leader went.
    Failed,
}

#[derive(Clone, Copy, Debug)]
struct Produced {
    id: u32,
    acks: Acks,
    fate: Fate,
}

fn broker(b: usize) -> String {
    format!("B{}", b + 1)
}

/// A partition with three replicas, a producer and a controller.
#[derive(Clone, Debug)]
pub struct Isr {
    acks: Acks,
    min_isr: usize,
    logs: [Vec<Entry>; BROKERS],
    up: [bool; BROKERS],
    /// In-sync replicas, by broker, in order.
    isr: Vec<usize>,
    leader: Option<usize>,
    epoch: u32,
    hw: usize,
    produced: Vec<Produced>,
    /// Whether the last produce was refused for the minimum.
    refused: bool,
    last: String,
}

impl Isr {
    /// `acks` (0, 1 or all) and `min` (the minimum in sync).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            acks: Acks::parse(spec.text("acks", "all")),
            min_isr: stop(spec.number("min", 2.0), 1, BROKERS as u32) as usize,
            logs: Default::default(),
            up: [true; BROKERS],
            isr: Vec::new(),
            leader: None,
            epoch: 0,
            hw: 0,
            produced: Vec::new(),
            refused: false,
            last: String::new(),
        };
        f.reset();
        f
    }

    fn reset(&mut self) {
        self.logs = Default::default();
        self.up = [true; BROKERS];
        self.isr = (0..BROKERS).collect();
        self.leader = Some(0);
        self.epoch = 1;
        self.hw = 0;
        self.produced.clear();
        self.refused = false;
        "all three replicas in sync; nothing produced yet".clone_into(&mut self.last);
    }

    fn acked(&self) -> usize {
        self.produced
            .iter()
            .filter(|p| p.fate == Fate::Acked)
            .count()
    }

    /// Records the producer was told are written (with `acks` if given)
    /// that the leader no longer has.
    fn lost(&self, acks: Option<Acks>) -> usize {
        let Some(l) = self.leader else {
            return 0;
        };
        self.produced
            .iter()
            .filter(|p| {
                p.fate == Fate::Acked
                    && acks.is_none_or(|a| p.acks == a)
                    && !self.logs[l].iter().any(|e| e.id == p.id)
            })
            .count()
    }

    /// Whether the leader has record `id`.
    fn held(&self, id: u32) -> bool {
        self.leader
            .is_some_and(|l| self.logs[l].iter().any(|e| e.id == id))
    }

    /// Move the high watermark and acknowledge what it passed.
    fn advance(&mut self) -> usize {
        let Some(l) = self.leader else {
            return 0;
        };
        if self.isr.len() >= self.min_isr {
            let low = self
                .isr
                .iter()
                .map(|b| self.logs[*b].len())
                .min()
                .unwrap_or(0);
            self.hw = self.hw.max(low);
        }
        let committed: Vec<u32> = self.logs[l][..self.hw].iter().map(|e| e.id).collect();
        let mut newly = 0;
        for p in &mut self.produced {
            if p.fate == Fate::Waiting && committed.contains(&p.id) {
                p.fate = Fate::Acked;
                newly += 1;
            }
        }
        newly
    }

    /// Writes still waiting get an error.
    fn fail_waiting(&mut self) -> usize {
        let mut n = 0;
        for p in &mut self.produced {
            if p.fate == Fate::Waiting {
                p.fate = Fate::Failed;
                n += 1;
            }
        }
        n
    }

    fn produce(&mut self) {
        if self.produced.len() >= MOST_RECORDS {
            return;
        }
        let id = self.produced.len() as u32 + 1;
        let acks = self.acks;
        self.refused = false;
        let fate = match self.leader {
            None => {
                self.last = format!("r{id} not sent: the partition has no leader");
                Fate::NoLeader
            }
            Some(_) if acks == Acks::All && self.isr.len() < self.min_isr => {
                self.refused = true;
                self.last = format!(
                    "r{id} refused: NotEnoughReplicas, ISR {} of {} needed",
                    self.isr.len(),
                    self.min_isr
                );
                Fate::Refused
            }
            Some(l) => {
                self.logs[l].push(Entry {
                    id,
                    epoch: self.epoch,
                });
                let (fate, words) = match acks {
                    Acks::Zero => (Fate::Sent, "sent, and acks=0 hears nothing back"),
                    Acks::One => (Fate::Acked, "acknowledged by the leader alone"),
                    Acks::All => (Fate::Waiting, "waits for every replica in the ISR"),
                };
                self.last = format!("r{id} {words}");
                fate
            }
        };
        self.produced.push(Produced { id, acks, fate });
        if self.advance() > 0 {
            self.last = format!("r{id} acknowledged at once: the leader is the whole ISR");
        }
    }

    fn fetch(&mut self, f: usize) {
        let Some(l) = self.leader else {
            return;
        };
        if f == l || !self.up[f] {
            return;
        }
        let leader_log = self.logs[l].clone();
        let mine = &mut self.logs[f];
        let same = mine
            .iter()
            .zip(&leader_log)
            .take_while(|(a, b)| a == b)
            .count();
        let cut = mine.len() - same;
        mine.truncate(same);
        mine.extend_from_slice(&leader_log[same..]);
        let copied = leader_log.len() - same;
        let mut words = if cut > 0 {
            format!(
                "{} cut {}, copied {copied}",
                broker(f),
                counted(cut, "record", "records")
            )
        } else {
            format!(
                "{} fetched {}",
                broker(f),
                counted(copied, "record", "records")
            )
        };
        if !self.isr.contains(&f) && self.logs[f].len() >= self.hw {
            self.isr.push(f);
            self.isr.sort_unstable();
            words.push_str(" and rejoined the ISR");
        }
        let newly = self.advance();
        if newly > 0 {
            words.push_str(&format!("; {newly} acked"));
        }
        self.last = words;
    }

    fn pass_time(&mut self) {
        let mut words = "30 s".to_owned();
        if let Some(l) = self.leader {
            let end = self.logs[l].len();
            let out: Vec<usize> = self
                .isr
                .iter()
                .copied()
                .filter(|b| *b != l && self.logs[*b].len() < end)
                .collect();
            self.isr.retain(|b| !out.contains(b));
            if out.is_empty() {
                words.push_str(": every follower in the ISR is at the end");
            } else {
                let names: Vec<String> = out.iter().map(|b| broker(*b)).collect();
                words.push_str(&format!(": {} left the ISR", listed(&names)));
            }
            let newly = self.advance();
            if newly > 0 {
                words.push_str(&format!("; {newly} acked"));
            }
        } else {
            words.push_str("; the partition is still offline");
        }
        let failed = self.fail_waiting();
        if failed > 0 {
            words.push_str(&format!("; {failed} timed out"));
        }
        self.last = words;
    }

    /// Take broker `b` down, or bring it back.
    fn toggle_broker(&mut self, b: usize) {
        if self.up[b] {
            self.down(b);
        } else {
            self.back(b);
        }
    }

    fn down(&mut self, b: usize) {
        self.up[b] = false;
        if self.isr.len() > 1 {
            self.isr.retain(|x| *x != b);
        }
        let mut words = format!("{} went down", broker(b));
        if self.leader == Some(b) {
            self.leader = None;
            let failed = self.fail_waiting();
            if failed > 0 {
                words.push_str(&format!(" ({} failed)", counted(failed, "write", "writes")));
            }
            match self.isr.iter().copied().find(|c| self.up[*c]) {
                Some(c) => {
                    self.leader = Some(c);
                    self.epoch += 1;
                    self.hw = self.hw.min(self.logs[c].len());
                    words.push_str(&format!("; {} leads in epoch {}", broker(c), self.epoch));
                }
                None => words.push_str("; no in-sync replica is up: offline"),
            }
        }
        self.advance();
        self.last = words;
    }

    fn back(&mut self, b: usize) {
        self.up[b] = true;
        let mut words = format!("{} is back", broker(b));
        if self.leader.is_none() {
            if self.isr.contains(&b) {
                self.leader = Some(b);
                self.epoch += 1;
                self.hw = self.hw.min(self.logs[b].len());
                words.push_str(&format!(" and leads in epoch {}", self.epoch));
            } else {
                words.push_str(", out of sync: the partition stays offline");
            }
        } else {
            words.push_str(", out of the ISR until it catches up");
        }
        self.advance();
        self.last = words;
    }

    fn isr_names(&self) -> String {
        let names: Vec<String> = self.isr.iter().map(|b| broker(*b)).collect();
        listed(&names)
    }

    /// Whether offset `k` of broker `b`'s log is committed.
    fn committed(&self, b: usize, k: usize) -> bool {
        self.leader
            .is_some_and(|l| k < self.hw && self.logs[l].get(k) == self.logs[b].get(k))
    }

    fn word(&self, p: &Produced) -> (&'static str, &'static str) {
        match p.fate {
            Fate::Acked if self.leader.is_some() && !self.held(p.id) => ("lost", "lf-fill-bad"),
            Fate::Acked => ("ack", "lf-c2"),
            Fate::Waiting => ("wait", "lf-fill-warn"),
            Fate::Sent => ("sent", "lf-soft"),
            Fate::Refused | Fate::NoLeader => ("no", "lf-box"),
            Fate::Failed => ("fail", "lf-box"),
        }
    }
}

impl Figure for Isr {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "checkins-0: 3 replicas, min.insync.replicas {}, acks={}",
                self.min_isr,
                self.acks.name()
            ),
        );
        svg.text((10.0, 39.0), "lf-small lf-muted", "producer");
        for (i, p) in self.produced.iter().enumerate() {
            let x = CELL_X + i as f64 * CELL_W;
            let (word, class) = self.word(p);
            svg.rect((x, 26.0, CELL_W - 2.0, 18.0), 2.0, class);
            svg.text(
                (x + (CELL_W - 2.0) / 2.0, 39.0),
                "lf-mid lf-small",
                &format!("r{}", p.id),
            );
            let tone = if word == "lost" {
                "lf-mid lf-tiny lf-bad lf-bold"
            } else {
                "lf-mid lf-tiny"
            };
            svg.text((x + (CELL_W - 2.0) / 2.0, 55.0), tone, word);
        }
        for b in 0..BROKERS {
            let y = 66.0 + b as f64 * 52.0;
            let role = if !self.up[b] {
                "down"
            } else if self.leader == Some(b) {
                "leader"
            } else {
                "follower"
            };
            let label = if self.up[b] {
                format!("Take {} down", broker(b))
            } else {
                format!("Bring {} back", broker(b))
            };
            let class = if self.up[b] {
                "lf-bit"
            } else {
                "lf-bit lf-fill-bad"
            };
            svg.hit(&format!("broker:{b}"), &label, |s| {
                s.rect((10.0, y, 58.0, 40.0), 4.0, class);
                s.text((39.0, y + 17.0), "lf-mid lf-bold", &broker(b));
                s.text((39.0, y + 33.0), "lf-mid lf-small", role);
            });
            for (k, e) in self.logs[b].iter().enumerate() {
                let x = CELL_X + k as f64 * CELL_W;
                let class = if self.committed(b, k) {
                    "lf-c2"
                } else {
                    "lf-c1"
                };
                svg.rect((x, y + 4.0, CELL_W - 2.0, 20.0), 2.0, class);
                svg.text(
                    (x + (CELL_W - 2.0) / 2.0, y + 18.0),
                    "lf-mid lf-small",
                    &format!("r{}", e.id),
                );
            }
            let state = if !self.up[b] {
                "down"
            } else if self.isr.contains(&b) {
                "in the ISR"
            } else {
                "out of the ISR"
            };
            svg.text(
                (CELL_X, y + 38.0),
                "lf-small lf-muted",
                &format!("end {}, {state}", self.logs[b].len()),
            );
            if self.up[b] && self.leader.is_some() && self.leader != Some(b) {
                svg.hit(
                    &format!("fetch:{b}"),
                    &format!("{} fetches from the leader", broker(b)),
                    |s| {
                        s.rect((342.0, y + 4.0, 50.0, 22.0), 4.0, "lf-bit");
                        s.text((367.0, y + 19.0), "lf-mid lf-small", "fetch");
                    },
                );
            }
        }
        let x = CELL_X + self.hw as f64 * CELL_W - 1.0;
        for b in 0..BROKERS {
            let y = 66.0 + b as f64 * 52.0;
            svg.line((x, y), (x, y + 28.0), "lf-accent-line lf-dash");
        }
        svg.text(
            (x, 228.0),
            "lf-mid lf-small lf-accent",
            &format!("HW {}", self.hw),
        );
        let lead = match self.leader {
            Some(l) => format!("leader {} in epoch {}", broker(l), self.epoch),
            None => "no leader: offline".to_owned(),
        };
        svg.text(
            (10.0, 252.0),
            "lf-small",
            &format!("{lead}; ISR {}", self.isr_names()),
        );
        svg.text((10.0, 270.0), "lf-small", &self.last);
        svg.text(
            (10.0, 288.0),
            "lf-small lf-bold",
            &format!(
                "acknowledged {}, of them lost {}",
                self.acked(),
                self.lost(None)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("produce", "Produce", self.produced.len() < MOST_RECORDS),
            pick("acks", "acks", &Acks::NAMES, self.acks.index()),
            button("time", "30 s pass", true),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("acks") {
            self.acks = Acks::from_index(i);
        }
        if let Some(b) = action
            .hit("broker:")
            .and_then(|b| b.parse::<usize>().ok())
            .filter(|b| *b < BROKERS)
        {
            self.toggle_broker(b);
        }
        if let Some(b) = action
            .hit("fetch:")
            .and_then(|b| b.parse::<usize>().ok())
            .filter(|b| *b < BROKERS)
        {
            self.fetch(b);
        }
        match action.pressed() {
            Some("produce") => self.produce(),
            Some("time") => self.pass_time(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let lead = match self.leader {
            Some(l) => format!("Leader {} in epoch {}", broker(l), self.epoch),
            None => "No leader, so the partition is offline".to_owned(),
        };
        let visible = if self.leader.is_none() {
            "nothing".to_owned()
        } else if self.hw == 0 {
            "nothing yet".to_owned()
        } else {
            format!("offsets 0 to {}", self.hw - 1)
        };
        format!(
            "{lead}, ISR {}, high watermark {}: {} acknowledged, {} of them lost, and consumers can read {visible}.",
            self.isr_names(),
            self.hw,
            counted(self.acked(), "record", "records"),
            self.lost(None)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "acks" => want == self.acks.name(),
            "lost" => is(want, self.lost(None) as f64),
            "lost_one_min" => at_least(want, self.lost(Some(Acks::One)) as f64),
            "refused" => is(want, f64::from(u8::from(self.refused))),
            "hw" => is(want, self.hw as f64),
            "isr" => is(want, self.isr.len() as f64),
            "offline" => is(want, f64::from(u8::from(self.leader.is_none()))),
            _ => false,
        })
    }
}

// The table of failures.

/// What becomes of an acknowledged record, at worst.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    Safe,
    Offline,
    Lost,
}

/// One row: brokers down, and what still works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    write: bool,
    read: bool,
    kept: Kept,
}

/// Replication settings against brokers down.
#[derive(Clone, Debug)]
pub struct Table {
    rf: u32,
    min: u32,
    acks_all: bool,
    unclean: bool,
}

impl Table {
    /// `rf`, `min`, `acks` (1 or all) and `unclean` (a flag).
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            stop(spec.number("rf", 3.0), 1, 5),
            stop(spec.number("min", 1.0), 1, 5),
            spec.text("acks", "all") != "1",
            spec.flag("unclean"),
        )
    }

    fn with(rf: u32, min: u32, acks_all: bool, unclean: bool) -> Self {
        Self {
            rf,
            min,
            acks_all,
            unclean,
        }
    }

    /// The minimum in effect: no more than the replicas (`effectiveMinIsr`).
    fn effective_min(&self) -> u32 {
        self.min.min(self.rf)
    }

    /// The fewest replicas an acknowledged record may be on.
    fn copies(&self) -> u32 {
        if self.acks_all {
            self.effective_min()
        } else {
            1
        }
    }

    fn row(&self, down: u32) -> Row {
        let alive = self.rf - down;
        let need = if self.acks_all {
            self.effective_min()
        } else {
            1
        };
        let kept = if down < self.copies() {
            Kept::Safe
        } else if alive > 0 && self.unclean {
            Kept::Lost
        } else {
            Kept::Offline
        };
        Row {
            write: alive >= need.max(1),
            read: alive >= 1,
            kept,
        }
    }

    /// Brokers that can be down at once with writes still taken.
    fn writes_survive(&self) -> u32 {
        (0..=self.rf)
            .take_while(|k| self.row(*k).write)
            .last()
            .unwrap_or(0)
    }

    /// Brokers that can be down at once with nothing acknowledged lost.
    fn data_survives(&self) -> u32 {
        self.copies() - 1
    }

    /// Whether one broker down leaves it writable with nothing lost.
    fn survives_one(&self) -> bool {
        self.rf >= 2 && {
            let r = self.row(1);
            r.write && r.kept == Kept::Safe
        }
    }

    fn acks_name(&self) -> &'static str {
        if self.acks_all { "all" } else { "1" }
    }

    fn min_words(&self) -> String {
        if self.min > self.rf {
            format!("{} ({} in effect)", self.min, self.rf)
        } else {
            self.min.to_string()
        }
    }
}

impl Figure for Table {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 14.0),
            "lf-small",
            &format!(
                "replication factor {}, min.insync.replicas {}",
                self.rf,
                self.min_words()
            ),
        );
        svg.text(
            (10.0, 32.0),
            "lf-small",
            &format!(
                "acks={}, unclean election {}",
                self.acks_name(),
                if self.unclean { "on" } else { "off" }
            ),
        );
        let head = 58.0;
        svg.text((12.0, head), "lf-small lf-muted", "brokers down");
        svg.text((150.0, head), "lf-mid lf-small lf-muted", "writes");
        svg.text((226.0, head), "lf-mid lf-small lf-muted", "reads");
        svg.text((330.0, head), "lf-mid lf-small lf-muted", "acked, at worst");
        for k in 0..=self.rf {
            let r = self.row(k);
            let y = 68.0 + f64::from(k) * 30.0;
            if k == 1 {
                svg.rect((6.0, y, 388.0, 26.0), 4.0, "lf-box lf-chosen");
            }
            svg.text((40.0, y + 17.0), "lf-mid lf-bold", &k.to_string());
            for (x, ok) in [(150.0, r.write), (226.0, r.read)] {
                svg.rect(
                    (x - 28.0, y + 3.0, 56.0, 20.0),
                    3.0,
                    if ok { "lf-fill-good" } else { "lf-fill-bad" },
                );
                svg.text(
                    (x, y + 17.0),
                    "lf-mid lf-small",
                    if ok { "yes" } else { "no" },
                );
            }
            let (word, class) = match r.kept {
                Kept::Safe => ("safe", "lf-fill-good"),
                Kept::Offline => ("offline", "lf-fill-warn"),
                Kept::Lost => ("lost", "lf-fill-bad"),
            };
            svg.rect((285.0, y + 3.0, 90.0, 20.0), 3.0, class);
            svg.text((330.0, y + 17.0), "lf-mid lf-small", word);
        }
        svg.text(
            (10.0, 268.0),
            "lf-small",
            &format!(
                "an acknowledged record is on at least {} of {} replicas",
                self.copies(),
                self.rf
            ),
        );
        let verdict = if self.survives_one() {
            "one broker down: writable, nothing acknowledged lost".to_owned()
        } else if self.rf < 2 {
            "one broker down: the partition is gone with it".to_owned()
        } else {
            let r = self.row(1);
            match (r.write, r.kept == Kept::Safe) {
                (false, true) => "one broker down: nothing lost, but writes stop".to_owned(),
                (true, false) => "one broker down: writable, but acked data at risk".to_owned(),
                _ => "one broker down: writes stop and acked data at risk".to_owned(),
            }
        };
        svg.text((10.0, 288.0), "lf-small lf-bold", &verdict);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rf",
                "Replication factor",
                (1.0, 5.0, 1.0),
                f64::from(self.rf),
                self.rf.to_string(),
            ),
            slider(
                "min",
                "min.insync.replicas",
                (1.0, 5.0, 1.0),
                f64::from(self.min),
                self.min.to_string(),
            ),
            pick("acks", "acks", &["1", "all"], usize::from(self.acks_all)),
            toggle("unclean", "Unclean election", self.unclean),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rf") {
            self.rf = stop(v, 1, 5);
        }
        if let Some(v) = action.set("min") {
            self.min = stop(v, 1, 5);
        }
        if let Some(i) = action.picked("acks") {
            self.acks_all = i == 1;
        }
        if action.pressed() == Some("unclean") {
            self.unclean = !self.unclean;
        }
    }

    fn readout(&self) -> String {
        let one = if self.survives_one() {
            "so it survives one broker down, writable and with nothing lost"
        } else {
            "so one broker down either stops writes or puts acknowledged data at risk"
        };
        format!(
            "With replication factor {}, min.insync.replicas {} and acks={}, writes go on with up to {} down, and every acknowledged record is on at least {}, so {} at once lose nothing; {one}.",
            self.rf,
            self.min_words(),
            self.acks_name(),
            counted(self.writes_survive() as usize, "broker", "brokers"),
            counted(self.copies() as usize, "replica", "replicas"),
            counted(self.data_survives() as usize, "failure", "failures"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "rf" => is(want, f64::from(self.rf)),
            "rf_max" => at_most(want, f64::from(self.rf)),
            "min" => is(want, f64::from(self.min)),
            "acks" => want == self.acks_name(),
            "unclean" => is(want, f64::from(u8::from(self.unclean))),
            "survives" => is(want, f64::from(u8::from(self.survives_one()))),
            _ => false,
        })
    }
}

// The wait for an acknowledgement.

/// When B3 stalls, in seconds.
const STALL_AT: f64 = 10.0;
/// B3's fetch delay while it is not stalled, in ms.
const B3_MS: f64 = 20.0;
/// The leader's own append, in ms.
const LEADER_MS: f64 = 1.0;
/// The time the figure covers, and the gap between writes, in seconds.
const WAIT_END: f64 = 70.0;
const WAIT_EVERY: f64 = 0.5;

/// Writes to a partition whose follower B3 stalls.
#[derive(Clone, Debug)]
pub struct Wait {
    acks: Acks,
    /// B2's fetch delay, ms.
    b2_ms: u32,
    /// How long B3 stalls, s.
    stall_s: u32,
    /// `replica.lag.time.max.ms`, in s.
    lag_s: u32,
}

impl Wait {
    /// `acks`, `b2` (ms), `stall` (s) and `lag` (s).
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            Acks::parse(spec.text("acks", "all")),
            stop(spec.number("b2", 10.0), 1, 100),
            stop(spec.number("stall", 0.0), 0, 60),
            stop(spec.number("lag", 30.0), 1, 30),
        )
    }

    fn with(acks: Acks, b2_ms: u32, stall_s: u32, lag_s: u32) -> Self {
        Self {
            acks,
            b2_ms,
            stall_s,
            lag_s,
        }
    }

    /// When B3 has caught up after its stall.
    fn back_at(&self) -> f64 {
        STALL_AT + f64::from(self.stall_s) + B3_MS / 1000.0
    }

    /// When B3 leaves the ISR, if it does.
    fn out_at(&self) -> Option<f64> {
        let limit = STALL_AT + f64::from(self.lag_s);
        (self.stall_s > 0 && self.back_at() > limit).then_some(limit)
    }

    /// When B3 has a write sent at `t`.
    fn b3_has(&self, t: f64) -> f64 {
        if self.stall_s > 0 && t >= STALL_AT && t < STALL_AT + f64::from(self.stall_s) {
            self.back_at()
        } else {
            t + B3_MS / 1000.0
        }
    }

    /// How long a write sent at `t` waits for its acknowledgement, ms.
    fn latency_ms(&self, t: f64) -> f64 {
        match self.acks {
            Acks::Zero => 0.0,
            Acks::One => LEADER_MS,
            Acks::All => {
                let b2 = t + f64::from(self.b2_ms) / 1000.0;
                let out = match self.out_at() {
                    Some(o) if t < self.back_at() => o.max(t),
                    _ => f64::INFINITY,
                };
                let done = b2.max(self.b3_has(t).min(out));
                ((done - t) * 1000.0).max(LEADER_MS)
            }
        }
    }

    fn times() -> impl Iterator<Item = f64> {
        (0..=(WAIT_END / WAIT_EVERY) as u32).map(|i| f64::from(i) * WAIT_EVERY)
    }

    fn longest_ms(&self) -> f64 {
        Self::times()
            .map(|t| self.latency_ms(t))
            .fold(0.0, f64::max)
    }

    /// The wait of a write long before the stall.
    fn usual_ms(&self) -> f64 {
        self.latency_ms(0.0)
    }

    /// The height of a wait on the plot's logarithmic scale.
    fn y_of(ms: f64) -> f64 {
        let (lo, hi) = (0.5_f64.log10(), 100_000_f64.log10());
        let v = ms.max(0.5).log10();
        190.0 - (v - lo) / (hi - lo) * 150.0
    }

    fn x_of(t: f64) -> f64 {
        50.0 + t / WAIT_END * 336.0
    }

    fn isr_words(&self) -> String {
        match self.out_at() {
            Some(o) => format!(
                "B3 leaves the ISR at {} s and is back at {} s",
                tidy(o, 1),
                tidy(self.back_at(), 1)
            ),
            None if self.stall_s > 0 => "B3 stays in the ISR through its stall".to_owned(),
            None => "B3 stays in the ISR".to_owned(),
        }
    }
}

impl Figure for Wait {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "acks={}, replica.lag.time.max.ms {}",
                self.acks.name(),
                grouped(u128::from(self.lag_s) * 1000)
            ),
        );
        if self.stall_s > 0 {
            let x0 = Self::x_of(STALL_AT);
            let x1 = Self::x_of((STALL_AT + f64::from(self.stall_s)).min(WAIT_END));
            svg.rect((x0, 40.0, x1 - x0, 150.0), 0.0, "lf-soft");
            svg.text((x0 + 3.0, 34.0), "lf-small", "B3 stalled");
        }
        for (ms, label) in [
            (1.0, "1 ms"),
            (10.0, "10 ms"),
            (100.0, "100 ms"),
            (1000.0, "1 s"),
            (10_000.0, "10 s"),
            (100_000.0, "100 s"),
        ] {
            let y = Self::y_of(ms);
            svg.line((50.0, y), (386.0, y), "lf-rule");
            svg.text((46.0, y + 4.0), "lf-end lf-small lf-muted", label);
        }
        for s in (0..=70).step_by(10) {
            let x = Self::x_of(f64::from(s));
            svg.text((x, 204.0), "lf-mid lf-small lf-muted", &format!("{s}"));
        }
        svg.text((386.0, 218.0), "lf-end lf-small lf-muted", "sent at (s)");
        if self.acks == Acks::Zero {
            svg.text(
                (218.0, 120.0),
                "lf-mid lf-small",
                "acks=0: the producer waits for no reply",
            );
        } else {
            let mut d = String::new();
            for (i, t) in Self::times().enumerate() {
                let (x, y) = (Self::x_of(t), Self::y_of(self.latency_ms(t)));
                d.push_str(&format!("{}{x:.1} {y:.1} ", if i == 0 { "M" } else { "L" }));
            }
            svg.path(d.trim_end(), "lf-none lf-accent-line");
        }
        // B3's place in the ISR over time.
        let y = 236.0;
        svg.text((10.0, y + 4.0), "lf-small", "B3");
        match self.out_at() {
            Some(o) => {
                let back = self.back_at().min(WAIT_END);
                svg.line((Self::x_of(0.0), y), (Self::x_of(o), y), "lf-good-line");
                svg.line(
                    (Self::x_of(o), y),
                    (Self::x_of(back), y),
                    "lf-bad-line lf-dash",
                );
                svg.line(
                    (Self::x_of(back), y),
                    (Self::x_of(WAIT_END), y),
                    "lf-good-line",
                );
                svg.text(
                    ((Self::x_of(o) + Self::x_of(back)) / 2.0, y - 5.0),
                    "lf-mid lf-small lf-bad",
                    "out of ISR",
                );
            }
            None => {
                svg.line(
                    (Self::x_of(0.0), y),
                    (Self::x_of(WAIT_END), y),
                    "lf-good-line",
                );
            }
        }
        svg.text(
            (10.0, 262.0),
            "lf-small",
            &format!(
                "usual wait {}, longest {}",
                duration(self.usual_ms()),
                duration(self.longest_ms())
            ),
        );
        svg.text((10.0, 282.0), "lf-small lf-bold", &self.isr_words());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("acks", "acks", &Acks::NAMES, self.acks.index()),
            slider(
                "b2",
                "B2 fetch delay",
                (1.0, 100.0, 1.0),
                f64::from(self.b2_ms),
                format!("{} ms", self.b2_ms),
            ),
            slider(
                "stall",
                "B3 stall",
                (0.0, 60.0, 1.0),
                f64::from(self.stall_s),
                format!("{} s", self.stall_s),
            ),
            slider(
                "lag",
                "replica.lag.time.max.ms",
                (1.0, 30.0, 1.0),
                f64::from(self.lag_s),
                format!("{} s", self.lag_s),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("acks") {
            self.acks = Acks::from_index(i);
        }
        if let Some(v) = action.set("b2") {
            self.b2_ms = stop(v, 1, 100);
        }
        if let Some(v) = action.set("stall") {
            self.stall_s = stop(v, 0, 60);
        }
        if let Some(v) = action.set("lag") {
            self.lag_s = stop(v, 1, 30);
        }
    }

    fn readout(&self) -> String {
        match self.acks {
            Acks::Zero => format!(
                "With acks=0 the producer waits for nothing, whatever the followers do; {}.",
                self.isr_words()
            ),
            Acks::One => format!(
                "With acks=1 every write waits {}, for the leader alone, whatever the followers do; {}.",
                duration(LEADER_MS),
                self.isr_words()
            ),
            Acks::All => {
                let stall = if self.stall_s > 0 {
                    format!(
                        "B3's {} s stall holds writes for up to {}",
                        self.stall_s,
                        duration(self.longest_ms())
                    )
                } else {
                    "nothing stalls".to_owned()
                };
                format!(
                    "With acks=all a write usually waits {}, for the slower follower in the ISR; {stall}, and {}.",
                    duration(self.usual_ms()),
                    self.isr_words().replacen("B3", "it", 1)
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "acks" => want == self.acks.name(),
            "stall_min" => at_least(want, f64::from(self.stall_s)),
            "lag" => is(want, f64::from(self.lag_s)),
            "longest_max" => at_most(want, self.longest_ms() / 1000.0),
            "out" => is(want, f64::from(u8::from(self.out_at().is_some()))),
            _ => false,
        })
    }
}

// A producer's retries.

/// Check-ins the producer sends, one batch each.
const BATCHES: usize = 6;
/// The model's producer id.
const PRODUCER_ID: u32 = 1000;

/// What goes wrong with one batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    Nothing,
    ReplyLost,
    RequestLost,
}

impl Fault {
    const NAMES: [&'static str; 3] = ["Nothing", "Reply lost", "Request lost"];

    fn index(self) -> usize {
        match self {
            Self::Nothing => 0,
            Self::ReplyLost => 1,
            Self::RequestLost => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::Nothing,
            1 => Self::ReplyLost,
            _ => Self::RequestLost,
        }
    }
}

/// A record the broker wrote: the batch's sequence number, whether it
/// was written before, and whether a later batch came before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    seq: usize,
    again: bool,
    late: bool,
}

/// What the broker wrote, and what happened on the way.
#[derive(Clone, Debug, Default)]
struct Run {
    log: Vec<Slot>,
    events: Vec<String>,
}

impl Run {
    fn write(&mut self, seq: usize) {
        let again = self.log.iter().any(|s| s.seq == seq);
        let late = !again && self.log.iter().any(|s| s.seq > seq);
        self.log.push(Slot { seq, again, late });
    }

    fn twice(&self) -> usize {
        self.log.iter().filter(|s| s.again).count()
    }

    fn late(&self) -> usize {
        self.log.iter().filter(|s| s.late).count()
    }
}

fn checkin(seq: usize) -> String {
    format!("c{}", seq + 1)
}

/// "c3 to c6", "c3", or nothing.
fn run_of(from: usize, to: usize) -> String {
    match to - from {
        0 => String::new(),
        1 => checkin(from),
        _ => format!("{} to {}", checkin(from), checkin(to - 1)),
    }
}

/// One producer sending six batches, one of which meets a fault.
#[derive(Clone, Debug)]
pub struct Retry {
    idempotent: bool,
    fault: Fault,
    /// The batch hit, from 0.
    at: usize,
    in_flight: usize,
}

impl Retry {
    /// `idem` (a flag), `fault` (none, reply or request), `at` (1 to 6)
    /// and `inflight` (1 to 5).
    pub fn new(spec: &FigureSpec) -> Self {
        let fault = match spec.text("fault", "reply") {
            "none" => Fault::Nothing,
            "request" => Fault::RequestLost,
            _ => Fault::ReplyLost,
        };
        Self {
            idempotent: spec.flag("idem"),
            fault,
            at: stop(spec.number("at", 2.0), 1, BATCHES as u32) as usize - 1,
            in_flight: stop(spec.number("inflight", 5.0), 1, 5) as usize,
        }
    }

    fn run(&self) -> Run {
        let mut r = Run::default();
        let f = self.at;
        let window = (f + self.in_flight).min(BATCHES);
        for s in 0..f {
            r.write(s);
        }
        let hit = checkin(f);
        match self.fault {
            Fault::Nothing => {
                for s in f..BATCHES {
                    r.write(s);
                }
                r.events
                    .push("every batch arrives and is written once".to_owned());
            }
            Fault::ReplyLost => {
                for s in f..window {
                    r.write(s);
                }
                r.events
                    .push(format!("{hit} is written at offset {f}; its reply is lost"));
                r.events
                    .push(format!("the producer times out and sends {hit} again"));
                if self.idempotent {
                    r.events.push(format!(
                        "seq {f} from producer {PRODUCER_ID} is a repeat: not written"
                    ));
                } else {
                    r.events.push(format!(
                        "the broker writes {hit} again, at offset {}",
                        r.log.len()
                    ));
                    r.write(f);
                }
                for s in window..BATCHES {
                    r.write(s);
                }
            }
            Fault::RequestLost => {
                r.events
                    .push(format!("{hit}'s request never reaches the broker"));
                let between = run_of(f + 1, window);
                if self.idempotent {
                    if !between.is_empty() {
                        r.events.push(format!(
                            "{between} refused: OutOfOrderSequence, seq {f} expected"
                        ));
                    }
                    r.events.push(format!(
                        "the producer sends {hit} again, then the rest in order"
                    ));
                    for s in f..BATCHES {
                        r.write(s);
                    }
                } else {
                    for s in f + 1..window {
                        r.write(s);
                    }
                    if between.is_empty() {
                        r.events
                            .push(format!("nothing else was in flight; {hit} is sent again"));
                    } else {
                        r.events
                            .push(format!("{between} written; {hit} sent again comes after"));
                    }
                    r.write(f);
                    for s in window..BATCHES {
                        r.write(s);
                    }
                }
            }
        }
        r
    }
}

impl Figure for Retry {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.run();
        svg.text(
            (10.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "producer id {PRODUCER_ID}, max.in.flight {}, idempotence {}",
                self.in_flight,
                if self.idempotent { "on" } else { "off" }
            ),
        );
        svg.text((10.0, 34.0), "lf-small", "the producer sends");
        for s in 0..BATCHES {
            let x = 14.0 + s as f64 * 54.0;
            let hit = s == self.at && self.fault != Fault::Nothing;
            svg.rect(
                (x, 42.0, 50.0, 34.0),
                3.0,
                if hit { "lf-fill-warn" } else { "lf-c1" },
            );
            svg.text((x + 25.0, 57.0), "lf-mid lf-small lf-bold", &checkin(s));
            svg.text((x + 25.0, 71.0), "lf-mid lf-tiny", &format!("seq {s}"));
            if hit {
                let word = if self.fault == Fault::ReplyLost {
                    "reply lost"
                } else {
                    "request lost"
                };
                svg.text((x + 25.0, 90.0), "lf-mid lf-tiny lf-warn", word);
            }
        }
        svg.text(
            (10.0, 112.0),
            "lf-small",
            "the broker's log, offset by offset",
        );
        for (k, slot) in run.log.iter().enumerate() {
            let x = 14.0 + k as f64 * 54.0;
            let class = if slot.again {
                "lf-fill-bad"
            } else if slot.late {
                "lf-fill-warn"
            } else {
                "lf-c2"
            };
            svg.text((x + 25.0, 128.0), "lf-mid lf-tiny lf-muted", &k.to_string());
            svg.rect((x, 132.0, 50.0, 34.0), 3.0, class);
            svg.text(
                (x + 25.0, 147.0),
                "lf-mid lf-small lf-bold",
                &checkin(slot.seq),
            );
            svg.text(
                (x + 25.0, 161.0),
                "lf-mid lf-tiny",
                &format!("seq {}", slot.seq),
            );
            let mark = if slot.again {
                Some(("again", "lf-mid lf-small lf-bad"))
            } else if slot.late {
                Some(("late", "lf-mid lf-small lf-warn"))
            } else {
                None
            };
            if let Some((word, class)) = mark {
                svg.text((x + 25.0, 182.0), class, word);
            }
        }
        for (i, e) in run.events.iter().enumerate() {
            svg.text((10.0, 204.0 + i as f64 * 18.0), "lf-small", e);
        }
        svg.text(
            (10.0, 282.0),
            "lf-small lf-bold",
            &format!(
                "{} check-ins, {}: {} twice, {} out of order",
                BATCHES,
                counted(run.log.len(), "record", "records"),
                run.twice(),
                run.late()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("idem", "Idempotence", self.idempotent),
            pick(
                "fault",
                "What goes wrong",
                &Fault::NAMES,
                self.fault.index(),
            ),
            slider(
                "at",
                "Batch hit",
                (1.0, BATCHES as f64, 1.0),
                (self.at + 1) as f64,
                checkin(self.at),
            ),
            slider(
                "inflight",
                "max.in.flight",
                (1.0, 5.0, 1.0),
                self.in_flight as f64,
                self.in_flight.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if action.pressed() == Some("idem") {
            self.idempotent = !self.idempotent;
        }
        if let Some(i) = action.picked("fault") {
            self.fault = Fault::from_index(i);
        }
        if let Some(v) = action.set("at") {
            self.at = stop(v, 1, BATCHES as u32) as usize - 1;
        }
        if let Some(v) = action.set("inflight") {
            self.in_flight = stop(v, 1, 5) as usize;
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        let what = match self.fault {
            Fault::Nothing => "nothing goes wrong".to_owned(),
            Fault::ReplyLost => format!("the reply to {} is lost", checkin(self.at)),
            Fault::RequestLost => format!("the request of {} is lost", checkin(self.at)),
        };
        format!(
            "With idempotence {} and {} in flight, {what}: the log holds {} for {BATCHES} check-ins, {} written twice and {} out of order.",
            if self.idempotent { "on" } else { "off" },
            self.in_flight,
            counted(run.log.len(), "record", "records"),
            run.twice(),
            run.late()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "idem" => is(want, f64::from(u8::from(self.idempotent))),
            "dup" => is(want, run.twice() as f64),
            "dup_min" => at_least(want, run.twice() as f64),
            "late_min" => at_least(want, run.late() as f64),
            "inflight" => is(want, self.in_flight as f64),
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("streaming.replication.{key}");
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

    /// A small fixed scramble, for sequences of presses.
    fn mix(seed: u64) -> u64 {
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = replication();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let mut run = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2, "three texts in a row at step {i}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
        }
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        let text = words(&lesson);
        assert!(!text.contains('\u{2014}'), "an em dash");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!(numbers, 4);
    }

    #[test]
    fn the_high_watermark_is_the_smallest_end_in_the_isr() {
        let lesson = replication();
        assert_eq!(asked(&lesson, "hw"), 1039.0);
        assert_eq!(high_watermark(&[1042, 1039, 1017]), 1017);
        let text = words(&lesson);
        assert!(text.contains("the smaller of 1 042 and 1 039, 1 039"));
        assert!(text.contains("Consumers read up to offset 1 038; the 3 records from 1 039 on"));
        assert!(text.contains("The tempting 1 017"));
    }

    #[test]
    fn acks_one_loses_a_record() {
        let (mut f, want) = goal(&replication(), "lose");
        assert!(!f.reached(&want));
        // With acks=all the same moves lose nothing.
        f.act(&press("produce"));
        f.act(&hit("broker:0"));
        assert!(!f.reached(&want));
        assert!(f.reached("lost=0"));
        f.act(&press("reset"));
        f.act(&choose("acks", 1));
        f.act(&press("produce"));
        assert!(f.readout().contains("1 record acknowledged"));
        f.act(&hit("broker:0"));
        assert!(f.reached(&want));
        assert!(
            f.readout()
                .starts_with("Leader B2 in epoch 2, ISR B2 and B3")
        );
        assert!(f.draw().contains(">lost<"));
        // B1 comes back and cuts r1 off to match B2.
        f.act(&press("produce"));
        f.act(&hit("broker:0"));
        f.act(&hit("fetch:0"));
        let d = f.draw();
        assert!(d.contains("B1 cut 1 record, copied 1"), "{d}");
        assert!(f.reached("lost=1"));
    }

    #[test]
    fn acks_all_refuses_under_the_minimum() {
        let (mut f, want) = goal(&replication(), "refuse");
        assert!(!f.reached(&want));
        f.act(&hit("broker:1"));
        f.act(&press("produce"));
        assert!(!f.reached(&want), "ISR of 2 still takes writes");
        f.act(&hit("broker:2"));
        f.act(&press("produce"));
        assert!(f.reached(&want));
        assert!(
            f.draw()
                .contains("r2 refused: NotEnoughReplicas, ISR 1 of 2 needed")
        );
        // The other way: time passes before the followers fetch.
        let (mut g, _) = goal(&replication(), "refuse");
        g.act(&press("produce"));
        g.act(&press("time"));
        assert!(g.draw().contains("B2 and B3 left the ISR"));
        assert!(
            g.draw()
                .contains("30 s: B2 and B3 left the ISR; 1 timed out")
        );
        g.act(&press("produce"));
        assert!(g.reached(&want));
    }

    #[test]
    fn acks_one_under_the_minimum_is_acknowledged_and_unseen() {
        let mut f = Isr::new(&fig("rep-isr").set("acks", "1"));
        f.act(&hit("broker:1"));
        f.act(&hit("broker:2"));
        f.act(&press("produce"));
        assert!(f.reached("hw=0&isr=1"));
        assert_eq!(f.acked(), 1);
        assert!(f.readout().contains("consumers can read nothing yet"));
        f.act(&hit("broker:1"));
        assert!(f.reached("hw=0"));
        f.act(&hit("fetch:1"));
        assert!(f.reached("hw=1&isr=2"));
        assert!(
            f.draw()
                .contains("B2 fetched 1 record and rejoined the ISR")
        );
    }

    #[test]
    fn offline_until_the_last_in_sync_replica_returns() {
        let mut f = Isr::new(&fig("rep-isr"));
        f.act(&hit("broker:2"));
        f.act(&hit("broker:1"));
        f.act(&hit("broker:0"));
        assert!(f.reached("offline=1"));
        f.act(&hit("broker:1"));
        assert!(f.reached("offline=1"), "B2 is out of sync");
        f.act(&press("produce"));
        assert!(
            f.draw()
                .contains("r1 not sent: the partition has no leader")
        );
        f.act(&hit("broker:0"));
        assert!(f.reached("offline=0"));
        assert!(f.readout().starts_with("Leader B1 in epoch 2"));
    }

    #[test]
    fn acks_all_never_loses_what_it_acknowledged() {
        for min in 1..=3_u64 {
            let mut f = Isr::new(&fig("rep-isr").set("min", min));
            for i in 0..4000_u64 {
                let r = mix(i ^ (min << 40));
                let action = match r % 9 {
                    0 | 1 => press("produce"),
                    2 => press("time"),
                    3 | 4 => hit(&format!("fetch:{}", (r >> 8) % 3)),
                    5 => hit(&format!("broker:{}", (r >> 8) % 3)),
                    6 if (r >> 16).is_multiple_of(20) => press("reset"),
                    _ => hit(&format!("fetch:{}", (r >> 12) % 3)),
                };
                f.act(&action);
                assert_eq!(f.lost(Some(Acks::All)), 0, "min {min}, step {i}");
                if let Some(l) = f.leader {
                    assert!(f.isr.contains(&l));
                    assert!(f.hw <= f.logs[l].len());
                    for b in &f.isr {
                        assert!(f.logs[*b].len() >= f.hw);
                    }
                }
                assert!(f.logs.iter().all(|log| log.len() <= MOST_RECORDS));
            }
        }
        // acks=1 does lose, under the same kind of presses.
        let mut lost_any = false;
        let mut f = Isr::new(&fig("rep-isr").set("acks", "1"));
        for i in 0..2000_u64 {
            let r = mix(i);
            let action = match r % 6 {
                0 | 1 => press("produce"),
                2 => hit(&format!("broker:{}", (r >> 8) % 3)),
                3 if (r >> 16).is_multiple_of(30) => press("reset"),
                _ => hit(&format!("fetch:{}", (r >> 12) % 3)),
            };
            f.act(&action);
            lost_any |= f.lost(Some(Acks::One)) > 0;
        }
        assert!(lost_any);
    }

    #[test]
    fn the_table_follows_the_rules() {
        let usual = Table::with(3, 2, true, false);
        assert!(usual.survives_one());
        assert_eq!((usual.writes_survive(), usual.data_survives()), (1, 1));
        assert_eq!(usual.row(2).kept, Kept::Offline);
        assert_eq!(Table::with(3, 2, true, true).row(2).kept, Kept::Lost);
        assert!(!usual.row(2).write);
        assert!(usual.row(2).read);
        // acks=1 keeps writing and promises one copy.
        let one = Table::with(3, 2, false, false);
        assert_eq!((one.writes_survive(), one.data_survives()), (2, 0));
        assert!(!one.survives_one());
        // A minimum above the replicas counts as the replicas.
        let over = Table::with(2, 4, true, false);
        assert_eq!(over.copies(), 2);
        assert!(over.draw().contains("min.insync.replicas 4 (2 in effect)"));
        // The fewest replicas that survive one failure.
        let cheapest = (1..=5)
            .flat_map(|rf| (1..=5).map(move |m| (rf, m)))
            .find(|(rf, m)| Table::with(*rf, *m, true, false).survives_one());
        assert_eq!(cheapest, Some((3, 2)));
        let s = Table::with(SURVIVE_RF, SURVIVE_MIN, true, false);
        assert_eq!((s.writes_survive(), s.data_survives()), (3, 1));
        let lesson = replication();
        assert_eq!(asked(&lesson, "survive"), 1.0);
        let text = words(&lesson);
        assert!(text.contains("the answer is 2 − 1 = 1"));
        assert!(
            text.contains("The tempting 3 is about writing: with all 5 in sync, 3 can go down")
        );
    }

    #[test]
    fn the_cheapest_goal() {
        let (mut f, want) = goal(&replication(), "cheapest");
        assert!(!f.reached(&want));
        f.act(&set("rf", 2.0));
        assert!(!f.reached(&want));
        f.act(&set("min", 2.0));
        assert!(!f.reached(&want), "two replicas, minimum two: writes stop");
        assert!(
            f.draw()
                .contains("one broker down: nothing lost, but writes stop")
        );
        f.act(&set("rf", 3.0));
        assert!(f.reached(&want));
        assert!(
            f.draw()
                .contains("one broker down: writable, nothing acknowledged lost")
        );
        assert!(f.readout().contains("so 1 failure at once lose nothing"));
        f.act(&choose("acks", 0));
        assert!(!f.reached(&want));
        f.act(&choose("acks", 1));
        f.act(&set("rf", 4.0));
        assert!(!f.reached(&want), "not the cheapest");
    }

    #[test]
    fn the_wait_follows_the_slowest_follower() {
        let calm = Wait::with(Acks::All, 10, 0, 30);
        assert!((calm.usual_ms() - 20.0).abs() < 1e-6);
        let slow_b2 = Wait::with(Acks::All, 80, 0, 30);
        assert!((slow_b2.usual_ms() - 80.0).abs() < 1e-6);
        assert!((Wait::with(Acks::One, 80, 45, 30).longest_ms() - 1.0).abs() < 1e-9);
        assert!(Wait::with(Acks::Zero, 80, 45, 30).longest_ms().abs() < 1e-9);
        // The lesson's stall: out at 40 s, back at 55.02 s.
        let stall = Wait::with(Acks::All, 10, STALL_S, 30);
        assert_eq!(stall.out_at(), Some(40.0));
        assert!((stall.back_at() - 55.02).abs() < 1e-9);
        assert!((stall.latency_ms(12.0) - 28_000.0).abs() < 1e-6);
        assert!((stall.latency_ms(10.0) - 30_000.0).abs() < 1e-6);
        assert!((stall.longest_ms() - 30_000.0).abs() < 1e-6);
        // Out of the ISR: only B2 counts.
        assert!((stall.latency_ms(45.0) - 10.0).abs() < 1e-6);
        // A stall under the interval: B3 stays, writes wait for its end.
        let short = Wait::with(Acks::All, 10, 20, 30);
        assert_eq!(short.out_at(), None);
        assert!((short.longest_ms() - 20_020.0).abs() < 1e-6);
        // A shorter interval.
        let quick = Wait::with(Acks::All, 10, STALL_S, 5);
        assert!((quick.longest_ms() - 5_000.0).abs() < 1e-6);
        let lesson = replication();
        assert!((asked(&lesson, "stall") - 28.0).abs() < 1e-9);
        let text = words(&lesson);
        assert!(text.contains("at 40 s, 28 s after it was sent"));
        assert!(text.contains("the first of them waits 30 s"));
        assert!(text.contains("the longest wait is 5 s"));
        let f = Wait::new(&fig("rep-wait").set("stall", STALL_S));
        assert!(f.reached("out=1&stall_min=45&longest_max=30"));
        assert!(f.readout().contains(
            "B3's 45 s stall holds writes for up to 30 s, and it leaves the ISR at 40 s and is back at 55 s"
        ));
        assert!(f.draw().contains("out of ISR"));
        let mut g = Wait::new(&fig("rep-wait"));
        assert!(g.readout().contains("usually waits 20 ms"));
        g.act(&set("lag", 5.0));
        g.act(&set("stall", 45.0));
        assert!(g.reached("longest_max=5&lag=5"));
    }

    #[test]
    fn retries_duplicate_and_reorder() {
        let seqs = |r: &Run| r.log.iter().map(|s| s.seq).collect::<Vec<_>>();
        let base = Retry::new(&fig("rep-retry"));
        let r = base.run();
        assert_eq!((r.log.len(), r.twice(), r.late()), (7, 1, 0));
        assert_eq!(seqs(&r), vec![0, 1, 2, 3, 4, 5, 1]);
        let on = Retry::new(&fig("rep-retry").set("idem", 1));
        let r = on.run();
        assert_eq!((r.log.len(), r.twice(), r.late()), (6, 0, 0));
        assert!(
            on.draw()
                .contains("seq 1 from producer 1000 is a repeat: not written")
        );
        // One in flight: the repeat comes straight after.
        let r = Retry::new(&fig("rep-retry").set("inflight", 1)).run();
        assert_eq!(seqs(&r), vec![0, 1, 1, 2, 3, 4, 5]);
        // A lost request reorders, unless one is in flight or idempotence is on.
        let lost = Retry::new(&fig("rep-retry").set("fault", "request"));
        assert_eq!(seqs(&lost.run()), vec![0, 2, 3, 4, 5, 1]);
        assert_eq!(lost.run().late(), 1);
        assert!(
            lost.draw()
                .contains("c3 to c6 written; c2 sent again comes after")
        );
        let single = Retry::new(&fig("rep-retry").set("fault", "request").set("inflight", 1));
        assert_eq!(single.run().late(), 0);
        let fixed = Retry::new(&fig("rep-retry").set("fault", "request").set("idem", 1));
        assert_eq!((fixed.run().late(), fixed.run().twice()), (0, 0));
        assert!(
            fixed
                .draw()
                .contains("c3 to c6 refused: OutOfOrderSequence, seq 1 expected")
        );
        // Every check-in is in the log, whatever happens.
        for idem in [0, 1] {
            for fault in ["none", "reply", "request"] {
                for at in 1..=6 {
                    for inflight in 1..=5 {
                        let f = Retry::new(
                            &fig("rep-retry")
                                .set("idem", idem)
                                .set("fault", fault)
                                .set("at", at)
                                .set("inflight", inflight),
                        );
                        let run = f.run();
                        let mut all = seqs(&run);
                        all.sort_unstable();
                        all.dedup();
                        assert_eq!(all, (0..BATCHES).collect::<Vec<_>>());
                        if idem == 1 {
                            assert_eq!((run.twice(), run.late()), (0, 0));
                        }
                        assert!(run.events.len() <= 3);
                    }
                }
            }
        }
    }

    #[test]
    fn the_reorder_goal() {
        let (mut f, want) = goal(&replication(), "reorder");
        assert!(!f.reached(&want));
        f.act(&choose("fault", 2));
        assert!(f.reached(&want));
        f.act(&set("inflight", 1.0));
        assert!(!f.reached(&want));
        f.act(&set("inflight", 5.0));
        f.act(&press("idem"));
        assert!(!f.reached(&want));
        assert!(f.readout().contains("0 written twice and 0 out of order"));
    }

    #[test]
    fn the_quorum_is_odd() {
        let lesson = replication();
        assert_eq!(asked(&lesson, "quorum"), 5.0);
        let text = words(&lesson);
        assert!(text.contains("With 5, 3 are left after 2 failures"));
        assert!(text.contains("survives 2 failures with 3 replicas"));
    }

    #[test]
    fn readouts_are_sentences() {
        for id in ["rep-isr", "rep-table", "rep-wait", "rep-retry"] {
            let f = figure(&fig(id)).unwrap();
            let r = f.readout();
            assert!(r.ends_with('.'), "{id}: {r}");
            assert!(r.chars().next().unwrap().is_uppercase(), "{id}: {r}");
            assert!(!f.draw().is_empty());
        }
        assert!(figure(&fig("rep-nothing")).is_none());
        assert_eq!(listed(&["B1".to_owned()]), "B1");
        assert_eq!(
            listed(&["B1".to_owned(), "B2".to_owned(), "B3".to_owned()]),
            "B1, B2 and B3"
        );
        assert_eq!(duration(20.0), "20 ms");
        assert_eq!(duration(28_000.0), "28 s");
    }
}
