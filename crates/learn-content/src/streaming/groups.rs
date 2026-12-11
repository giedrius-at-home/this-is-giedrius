//! Lesson 2: partitions, offsets and consumer groups.
//!
//! Its figures: check-ins hashed for real, with the producer's own
//! murmur2, into the partitions of a topic, keyed by card, by station or
//! not at all; a consumer group whose members join and leave, assigned
//! by the range assignor with eager rebalancing or by a sticky assignor
//! with cooperative rebalancing; a consumer's loop of poll, process and
//! commit with a crash placed by the owner; and a day of check-ins
//! against a group's capacity, with the lag it leaves.
//!
//! Kafka's settings and defaults were read from the documentation of
//! Apache Kafka 4.4 (the producer, consumer and broker configuration
//! pages, the design and implementation sections, the operations pages
//! and the consumer's javadoc) on 9 December 2026, and the partitioner
//! from the source at the tag 4.4.0 (`BuiltInPartitioner`, `Utils`,
//! whose test vectors the hash here is checked against). Structured
//! Streaming's behaviour is from the Spark 4.3.0 documentation.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![groups()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "grp-route" => Box::new(Route::new(spec)),
        "grp-assign" => Box::new(Assign::new(spec)),
        "grp-commit" => Box::new(Commit::new(spec)),
        "grp-lag" => Box::new(Lag::new(spec)),
        _ => return None,
    })
}

// Kafka's hash of a key.

/// Kafka's `Utils.murmur2` (tag 4.4.0): MurmurHash2, 32 bits, with the
/// seed 0x9747b28c, over the key's bytes.
fn murmur2(data: &[u8]) -> i32 {
    const M: u32 = 0x5bd1_e995;
    const R: u32 = 24;
    let mut h: u32 = 0x9747_b28c ^ data.len() as u32;
    let (blocks, tail) = data.as_chunks::<4>();
    for b in blocks {
        let mut k = u32::from_le_bytes(*b);
        k = k.wrapping_mul(M);
        k ^= k >> R;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M);
        h ^= k;
    }
    if tail.len() == 3 {
        h ^= u32::from(tail[2]) << 16;
    }
    if tail.len() >= 2 {
        h ^= u32::from(tail[1]) << 8;
    }
    if !tail.is_empty() {
        h ^= u32::from(tail[0]);
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h as i32
}

/// `BuiltInPartitioner.partitionForKey`: `toPositive(murmur2(key)) %
/// partitions`, where `toPositive` clears the sign bit.
fn partition_of(key: &str, partitions: u32) -> u32 {
    (murmur2(key.as_bytes()) & 0x7fff_ffff) as u32 % partitions
}

// The numbers of the lesson's own examples.

/// The key of the hand calculation.
const HAND_KEY: &str = "card-1001";
/// Check-ins a second the topic must take at its peak, in the sizing
/// question.
const SIZE_PEAK: u32 = 18_000;
/// Check-ins a second one consumer of the job handles there.
const SIZE_ONE: u32 = 2_500;
/// The auto-commit question: check-ins a second, and the interval.
const AUTO_RATE: u32 = 2_000;
const AUTO_INTERVAL_S: u32 = 5;
/// `max.poll.records`, 500 by default in Kafka 4.4.
const MAX_POLL_RECORDS: u32 = 500;
/// The lag question: a lag, the arrivals and the group.
const LAG_RECORDS: u32 = 1_200_000;
const LAG_ARRIVING: u32 = 4_000;
const LAG_CONSUMERS: u32 = 6;
const LAG_EACH: u32 = 1_000;

/// Minutes to drain `lag` records when `capacity` a second are read and
/// `arriving` a second come in.
fn drain_minutes(lag: u32, arriving: u32, capacity: u32) -> f64 {
    f64::from(lag) / f64::from(capacity - arriving) / 60.0
}

fn groups() -> Lesson {
    let hash = murmur2(HAND_KEY.as_bytes());
    let positive = hash & 0x7fff_ffff;
    let hand = partition_of(HAND_KEY, 6);
    let wrong = hash.unsigned_abs() % 6;
    let moved_6_12 = Route::moved_between(KeyBy::Card, 6, 12);
    let moved_6_7 = Route::moved_between(KeyBy::Card, 6, 7);
    let alone = Route::first_alone();
    let asd = checkins().iter().filter(|r| r.station == 0).count();
    let size_parts = SIZE_PEAK.div_ceil(SIZE_ONE);
    let auto_repeat = AUTO_RATE * AUTO_INTERVAL_S;
    let auto_extra = MAX_POLL_RECORDS;
    let lag_min = drain_minutes(LAG_RECORDS, LAG_ARRIVING, LAG_CONSUMERS * LAG_EACH);
    let fewest = Lag::fewest(1000);
    let fewest_run = Lag::run(fewest, 12, 1000);
    let one_fewer = Lag::run(fewest - 1, 12, 1000);
    let peak = Lag::run(LAG_START_CONSUMERS, 6, 1000);
    Lesson::new(
        "streaming",
        "groups",
        "Partitions, offsets and consumer groups",
        25,
    )
    .summary("Say which records of a topic stay in order and where a key goes, predict what a consumer group's members read and what a rebalance stops, choose when to commit for the guarantee you want, and size partitions and consumers from a rate and a lag.")
    .text(
        r#"
*The log* gave you one log: one directory of segments on one broker, written at its end and read by readers that are each one number. That log has a ceiling. All its appends go through one machine's disk and network, and a reader that wants all of it reads it alone, at the speed of one process. Check-ins from every gate of the country at the morning peak are more than one log on one machine should carry, and more than one process can count.

So a Kafka topic is cut into **partitions**: P logs of their own, numbered 0 to P − 1, each with its own offsets, its own segments and its own end. `checkins` with 12 partitions is 12 directories, `checkins-0` to `checkins-11`, which can live on 12 brokers. Everything *The log* said holds for each partition. Nothing holds *across* them:

- Offset 41 of partition 3 and offset 41 of partition 7 are unrelated records. An offset means something only together with its partition.
- Order is total inside a partition and does not exist between partitions. A reader of partitions 3 and 7 sees each in order, and the two interleaved however the fetches happen to come back.

The design section puts it in one line: "Our topic is divided into a set of totally ordered partitions, each of which is consumed by exactly one consumer within each subscribing consumer group at any given time." The first half of that sentence is this half of the lesson; the second half is the rest.
"#,
    )
    .text(
        r#"
**Where a record goes.** A producer that names a partition gets it. Otherwise Kafka 4.4's producer, with `partitioner.class` left at its default (null), decides:

- **With a key**: "choose a partition based on a hash of the key". In the source (`BuiltInPartitioner.partitionForKey`) that is `Utils.toPositive(Utils.murmur2(serializedKey)) % numPartitions`: MurmurHash2 of the key's bytes, a 32-bit signed number; `toPositive` clears its sign bit (`number & 0x7fffffff`); then the remainder by P.
- **Without a key**: "choose the sticky partition that changes when at least batch.size bytes are produced to the partition". The producer fills a batch for one partition, then picks another one at random (weighted towards brokers that keep up, since `partitioner.adaptive.partitioning.enable` is `true` by default). Records without a key spread over all the partitions over time, more of them to partitions on brokers that keep up, but the records of one card land wherever the current batch happened to be going.

So the **key is the choice of what stays in order**. Key `checkins` by `card_id` and every check-in of one card is in one partition, in the order it was produced: the job that builds a card's journeys can trust it. Key it by `station_id` and a station's check-ins are in order, but a card that checks in at Utrecht and out at Amsterdam has its two events in two partitions, read in no particular order. No key, and nothing is in order but what one batch held.

Here is the partitioner in Rust, a copy of Kafka's `murmur2` that a test checks against the vectors in Kafka's own `UtilsTest` ("foobar" hashes to −790332482):

```rust
fn murmur2(data: &[u8]) -> i32 {
    const M: u32 = 0x5bd1_e995;
    let mut h: u32 = 0x9747_b28c ^ data.len() as u32;
    let (blocks, tail) = data.as_chunks::<4>();
    for b in blocks {
        let mut k = u32::from_le_bytes(*b);
        k = k.wrapping_mul(M);
        k ^= k >> 24;
        k = k.wrapping_mul(M);
        h = h.wrapping_mul(M) ^ k;
    }
    if tail.len() == 3 { h ^= u32::from(tail[2]) << 16; }
    if tail.len() >= 2 { h ^= u32::from(tail[1]) << 8; }
    if !tail.is_empty() { h ^= u32::from(tail[0]); h = h.wrapping_mul(M); }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^= h >> 15;
    h as i32
}

fn main() {
    for key in ["foobar", "card-1001", "card-1004"] {
        let h = murmur2(key.as_bytes());
        println!("{key}: {h} -> partition {} of 6", (h & 0x7fff_ffff) % 6);
    }
}
```

```
foobar: -790332482 -> partition 0 of 6
card-1001: -1305194246 -> partition 0 of 6
card-1004: -594962833 -> partition 1 of 6
```

The hash is of the key's **bytes**, as the key serialiser wrote them. The string "1001" and the 64-bit integer 1001 are different bytes and go to different partitions, and so do two producers in two languages that serialise one key two ways. A Python producer built on librdkafka, such as `confluent-kafka`, does not hash like Java by default: librdkafka's `partitioner` is `consistent_random`, a CRC32 of the key, and `murmur2_random` is the setting its documentation calls "functionally equivalent to the default partitioner in the Java Producer". Check that every producer of a topic hashes the same way before you rely on a key's partition."#,
    )
    .choice(
        "keyorder",
        "`checkins` is keyed by `station_id`. A job that builds each card's journeys reads it. Which of these can it rely on?",
        &[
            "The check-ins of one station arrive in the order they were produced; the check-ins of one card may not",
            "The check-ins of one card arrive in order, because each card is read by one consumer",
            "All check-ins arrive in the order they were produced, because offsets only grow",
            "Nothing at all is in order once there is more than one partition",
        ],
        0,
        "A station's check-ins share a key, so they share a partition, and a partition is read in offset order. One card's check-ins carry different stations, so they hash to different partitions, and the reads of two partitions interleave however the fetches come back: the check-out at Amsterdam may be read before the check-in at Utrecht.

Offsets only grow *within* a partition; offset 41 of one partition and offset 40 of another say nothing about which came first. And the last option goes too far: order inside a partition is exactly as strong as in *The log*. If the journeys job needs a card's events in order, the topic should be keyed by `card_id`.",
    )
    .number(
        "partition",
        &format!(
            "Kafka's `murmur2` of the key `{HAND_KEY}` is {}. Which partition of a topic with 6 partitions does Kafka's default partitioner send it to?",
            signed(i64::from(hash))
        ),
        f64::from(hand),
        "",
        &format!(
            "`toPositive` keeps the low 31 bits: for a negative number that adds 2³¹, so {} + 2 147 483 648 = {}. Then {} mod 6 = {hand}: partition {hand}.

The tempting answer is {wrong}, from dropping the minus sign: {} mod 6 = {wrong}. Java's `%` on the negative number itself gives −{wrong}, which is no partition at all. Clearing the sign bit is neither of those, and it is what every Java producer does, so a tool that predicts partitions must do it too.",
            signed(i64::from(hash)),
            grouped(u128::from(positive.unsigned_abs())),
            grouped(u128::from(positive.unsigned_abs())),
            grouped(u128::from(hash.unsigned_abs())),
        ),
    )
    .hint("Clearing the sign bit of a negative 32-bit number adds 2³¹ = 2 147 483 648 to it.")
    .figure(
        fig("grp-route"),
        &format!("48 check-ins of 12 cards at 10 stations, produced to a topic of P partitions. Each row is a partition, each cell a record in offset order. Keyed records go where Kafka's own `murmur2` sends them; records without a key go to a sticky partition that the model changes every 6 records, picked at random. Dark cells are the records of the one card or station the figure follows. Station ASD, Amsterdam Centraal, has {asd} of the 48 check-ins."),
    )
    .goal(
        "alone",
        "Key the topic by station and find the fewest partitions at which Amsterdam Centraal has a partition to itself.",
        fig("grp-route").set("partitions", 4),
        &format!("key=station&alone=1&partitions_max={alone}"),
        &format!(
            "{alone} partitions. Below that, ASD shares its partition with at least one other station, because 10 stations hashed into fewer partitions collide. Even at {alone}, look at what being alone bought: the busiest partition still holds every ASD check-in, {asd} of the 48, {:.0}% of the topic. More partitions spread the other stations thinner; no number of partitions splits one key.

That is the hot key of *Skew, and four ways to deal with it*, now in a log. A partition is read by one consumer of a group, so the consumer of ASD's partition sets the pace of the whole job, and adding consumers does not help it. The ways out are the same as there: a key with more values (card rather than station), or a salt added to the hot key, which spreads it and gives up its order.",
            asd as f64 / 48.0 * 100.0
        ),
    )
    .hint("Switch the key to station, then move P one step at a time and read the line under the rows: does ASD share its partition?")
    .text(
        &format!(
            r#"
**Changing P moves keys.** The partition is the hash modulo P, so a new P is a new layout. Of the 12 cards in the figure, going from 6 partitions to 12 moves {moved_6_12} of them: a key stays only if its hash modulo 12 is below 6, about half of all keys. Going from 6 to 7 moves {moved_6_7}, most of them. The operations section says so directly: "the default partitioner's mapping logic changes when the partition count increases", and "messages with the same key may be routed to different partitions after the expansion".

What that breaks: card-1001 is in partition {from} of 6 and partition {to} of 12. Its old check-ins stay in partition {from}, its new ones go to partition {to}, and a reader can see a new one before an old one. Any state kept per partition, a count per key in the consumer that read it, now belongs to the wrong consumer. And the other direction does not exist: "Kafka does not currently support reducing the number of partitions for a topic." The command adds partitions and nothing else:

```
$ bin/kafka-topics.sh --bootstrap-server localhost:9092 --alter --topic checkins --partitions 24
```

So P is chosen up front, for the throughput the topic will need, and a keyed topic is grown, if ever, by writing a new topic and moving its readers.
"#,
            from = partition_of(HAND_KEY, 6),
            to = partition_of(HAND_KEY, 12),
        ),
    )
    .text(
        r#"
**A consumer group** shares the work of reading a topic. Every consumer started with the same `group.id` is a **member**. The group's **coordinator**, one of the brokers, keeps track of the members, and the partitions are divided among them so that each partition has exactly one reader in the group. In the classic protocol one member, the leader, computes that division with the assignor in `partition.assignment.strategy`, and the coordinator passes it on. A member may have several partitions; a partition never has two members. Three things follow:

- **The most members that can work is P.** With 12 partitions, a 13th member gets nothing and waits. Parallelism within a group is set when the topic is created.
- **Another group is another reader.** The counting job and the alerting job each use their own `group.id`, each get every record, each at its own offsets. This is *The log*'s "many readers cost nothing", one group at a time.
- **Membership changes move partitions.** When a member joins, leaves or stops answering, the partitions are divided again: a **rebalance**.

A member is declared gone in two ways (Kafka 4.4 defaults for the classic protocol, which the consumer still uses unless `group.protocol=consumer` is set; under the new protocol the broker sets the session timeout, 45 000 ms, and the heartbeat interval, 5 000 ms). It sends heartbeats from a background thread, every `heartbeat.interval.ms` (3 000), and if the broker hears none for `session.timeout.ms`, 45 000 ms, it "will remove this client from the group and initiate a rebalance". And it must call `poll()` again within `max.poll.interval.ms`, 300 000 ms, five minutes; if it does not, "the consumer is considered failed and the group will rebalance". The first catches a dead process, the second a live one stuck in its processing.

What stops during a rebalance depends on the assignor, within the classic protocol. With the default assignment, `[RangeAssignor, CooperativeStickyAssignor]`, which uses the range assignor, rebalancing is **eager**: every member gives up all its partitions ("onPartitionsRevoked will be called with the full set of assigned partitions"), and the whole group reads nothing until the new assignment is out. With the `CooperativeStickyAssignor` it is **cooperative**: a member gives up only the partitions that move, and the others keep being read. Kafka 4.0 made a third way generally available, the new consumer protocol (`group.protocol=consumer`, KIP-848), where the coordinator computes the assignment itself, incrementally, with no group-wide barrier; in 4.4 the client still defaults to `classic`.
"#,
    )
    .figure(
        fig("grp-assign"),
        "The group `journeys` reads `checkins`, here with 6 partitions; up to 8 consumers. Press **Join** to add a consumer, a consumer's name to make it leave. Eager uses the range assignor: consumers in name order, 6 ÷ N partitions each, the first ones one extra. Cooperative uses a sticky rule (the model's): every consumer keeps what it has up to its fair share, and only the rest move. Paused partitions are the ones nobody read during the last rebalance. The group `alerts` reads the same partitions on its own.",
    )
    .goal(
        "coop",
        "The group has 3 consumers. Add a fourth so that the rebalance pauses no more than one partition.",
        fig("grp-assign"),
        "members=4&paused_max=1",
        "Switch to cooperative, then join. Before, c1, c2 and c3 hold 2 partitions each. With 4 members the fair shares are 2, 2, 1 and 1: c1 and c2 keep theirs, c3 keeps p4 and gives up p5, and c4 takes p5. One partition changed hands, and only it paused.

Eager, the same join pauses all 6: everyone revokes everything first, even the 5 partitions that end with the owner they had. The range assignor also lands on one move here, but that does not matter: the pause is the whole group's either way. On a group of 50 consumers that restarts one at a time for a deploy, every leave and every join is a rebalance (unless the members are static, with a `group.instance.id`, and come back within the session timeout), and eager makes each of them a stop of the whole group.",
    )
    .hint("Look at the protocol first. Which partitions does each protocol stop?")
    .number(
        "sizing",
        &format!(
            "At the morning peak `checkins` receives {} check-ins a second. One consumer of your job handles {} a second. What is the fewest partitions the topic needs for one group to keep up at the peak?",
            grouped(u128::from(SIZE_PEAK)),
            grouped(u128::from(SIZE_ONE))
        ),
        f64::from(size_parts),
        "partitions",
        &format!(
            "{} ÷ {} = {:.1} consumers, so {size_parts} consumers, and since each partition has one reader in a group, {size_parts} consumers need at least {size_parts} partitions. With 7 partitions an eighth consumer would sit idle and the group would fall behind by {} a second.

In practice you round up further, because P is hard to change later: to a number with many divisors (12 or 24 spread evenly over 2, 3, 4 or 6 consumers), with room for the traffic to grow. The ceiling has costs too. Every partition is a directory of segments and index files on a broker, and a producer keeps one batch per partition: at the same rate, twice the partitions means batches half as full, so the delay and the header cost of *The log*'s batching rise.",
            grouped(u128::from(SIZE_PEAK)),
            grouped(u128::from(SIZE_ONE)),
            f64::from(SIZE_PEAK) / f64::from(SIZE_ONE),
            grouped(u128::from(SIZE_PEAK - 7 * SIZE_ONE)),
        ),
    )
    .hint("How many consumers does the rate need, and how many partitions do that many consumers need to all have work?")
    .multi(
        "slowpoll",
        "One member of the group gets a poll of records that takes it 7 minutes to process, with every setting at Kafka 4.4's default and the classic protocol. Which of these happen?",
        &[
            "Its heartbeats keep going, so the broker does not see it as dead within `session.timeout.ms`",
            "After 5 minutes without a `poll()`, it is considered failed and its partitions go to other members",
            "The records it is processing will be read and processed again by the member that takes its partitions",
            "The broker waits for it to finish before giving its partitions away",
        ],
        &[0, 1, 2],
        "Heartbeats come from a background thread, so a busy member still looks alive: `session.timeout.ms` catches processes that died, not ones that are slow. `max.poll.interval.ms`, 300 000 ms, catches this one: after 5 minutes the client \"will proactively leave the group so that another consumer can take over its partitions\".

It had not committed the offsets of this poll, so the new owner starts from the last commit and processes the same records again; when the slow member finally commits, the commit is refused because it no longer owns the partitions (an automatic commit fails with only a line in the log; `commitSync()` throws `CommitFailedException`). Nobody waits for it. The fixes are fewer records per poll (`max.poll.records`, 500 by default), faster processing, or a longer interval; a member that is regularly killed this way makes the group rebalance in a loop and repeat work each time.",
    )
    .text(
        r#"
**Where a group remembers its place.** A member's position is the offset of the next record it will read, one number per partition. When it **commits**, the position is written to the coordinator, which appends it to "a special compacted Kafka topic named __consumer_offsets" (implementation section), keyed by group, topic and partition, and replies only "after all the replicas of the offsets topic receive the offsets". It is *The log*'s compacted topic used as a table: the last commit of each partition is the group's place. The topic has 50 partitions by default (`offsets.topic.num.partitions`), and a group's commits are kept for `offsets.retention.minutes`, 10 080, one week, counted from when the group becomes empty. A group that is stopped for longer loses its place.

When a partition changes hands, the new owner starts at the committed offset. So **when** you commit decides what a crash costs, and the design section lists the two choices: a consumer that will "read the messages, then save its position in the log, and finally process the messages" loses records if it crashes between the saving and the processing, which is **at most once**; one that will "read the messages, process the messages, and finally save its position" sees again the records it processed but did not commit, which is **at least once**.

**Auto-commit** is on by default (`enable.auto.commit=true`, every `auto.commit.interval.ms`, 5 000 ms). The Java client commits inside `poll()`, the position as of the records the previous polls returned. If you process every record of a poll before you call `poll()` again, that is at least once, as the javadoc says: auto-commit "can also give you "at-least-once" delivery", provided "you must consume all data returned from each call to poll(Duration) before any subsequent calls". Hand the records to another thread and poll on, and the commit can run ahead of the processing: at most once without your choosing it.

A group with no committed offset for a partition, a new group or one whose place expired, starts where `auto.offset.reset` says: `latest` by default (only what arrives from now on), `earliest`, `none` (an error), or `by_duration:` followed by an ISO 8601 duration such as `PT6M`.
"#,
    )
    .figure(
        fig("grp-commit"),
        "One consumer's loop over 40 records of a partition, in polls of 4 (`max.poll.records` in the model). Pick the order of the loop, then place the crash: the consumer dies just before it processes the record you choose. A new owner starts at the last committed offset. In the auto-commit model each record takes 250 ms, so a poll comes every second, and a commit runs inside the first poll at least `auto.commit.interval.ms`, 5 s, after the last one.",
    )
    .goal(
        "lose",
        "Make the crash lose exactly one record: one that the new owner skips and nobody ever processed.",
        fig("grp-commit"),
        "lost=1",
        "Commit, then process, with the crash just before the last record of a poll, for example record 7. The loop polled 4 to 7, committed 8, processed 4, 5 and 6, and died. The new owner starts at 8: record 7 was committed as read and never processed.

Put the crash before the first record of a poll instead, before record 4, and it loses all four of 4 to 7: the commit came straight after the poll. With process, then commit, the same crash before record 7 loses nothing and repeats 4, 5 and 6, which were processed but not yet committed. That is the whole difference between at most once and at least once: which side of the processing the commit is on. Neither of them is exactly once, which needs the processing's output and the offset to be saved together, the subject of a later lesson.",
    )
    .hint("Which order commits before processing? Then the number lost is the records of the poll that came after the crash.")
    .about(
        "autorepeat",
        &format!(
            "A consumer with auto-commit at its default interval reads {} check-ins a second and processes every poll before polling again. It is killed. At most about how many check-ins does its replacement process a second time? Ignore the length of one poll.",
            grouped(u128::from(AUTO_RATE))
        ),
        f64::from(auto_repeat),
        f64::from(MAX_POLL_RECORDS),
        "check-ins",
        &format!(
            "Auto-commit commits at a `poll()` once `auto.commit.interval.ms`, 5 000 ms, has passed since the last commit, and it commits everything processed up to then. The worst moment to die is just before the next commit: 5 s of processing is not committed, {} × 5 = {} check-ins, and the replacement reads them all again.

The commit only happens at a poll, so it can come up to one poll's processing later than 5 s, which adds at most one poll's records, `max.poll.records` = {auto_extra}: about {} in the very worst case. A shorter interval shrinks the repeats and writes more to `__consumer_offsets`; nothing short of a commit after every record removes them, and even that repeats the one record in progress. With at least once, the processing must survive seeing a record twice: a count must be computed so that a repeat does not count twice.",
            grouped(u128::from(AUTO_RATE)),
            grouped(u128::from(auto_repeat)),
            grouped(u128::from(auto_repeat + auto_extra)),
        ),
    )
    .with(fig("grp-commit").set("mode", "auto"))
    .text(
        r#"
**Lag** is how far a group is behind: for each partition, the log's end offset minus the group's committed offset. It is the first number to watch on any consumer, and Kafka ships a tool that shows it (operations section, its example output):

```
$ bin/kafka-consumer-groups.sh --bootstrap-server localhost:9092 --describe --group my-group
TOPIC     PARTITION  CURRENT-OFFSET  LOG-END-OFFSET  LAG  CONSUMER-ID                                     HOST        CLIENT-ID
my-topic  0          2               4               2    consumer-1-029af89c-873c-4751-a720-cefd41a669d6 /127.0.0.1  consumer-1
my-topic  1          2               3               1    consumer-1-029af89c-873c-4751-a720-cefd41a669d6 /127.0.0.1  consumer-1
my-topic  2          2               3               1    consumer-2-42c1abd4-e3b2-425d-a8bb-e1ea49b29bb2 /127.0.0.1  consumer-2
```

Lag in records says how much work is waiting. Lag **in time** says how old the data is that the group is working on now, which is what a dashboard's reader feels: if the record at the committed offset arrived 12 minutes ago, every count is 12 minutes late. The two differ through the day: 100 000 records behind is about 11 seconds at a morning peak of 9 000 a second, and over half an hour at night at 50 a second. And watch the lag against retention: a group whose lag in time approaches `log.retention.hours` is about to fall off the end of the log, as reader C did in *The log*.
"#,
    )
    .figure(
        fig("grp-lag"),
        &format!(
            "A day of check-ins on `checkins` in the model: about 50 a second at night, 800 by day, a morning peak of about {} a second at 08:00 and an evening one at 17:30. The group's capacity is consumers × the rate one consumer handles, but only as many consumers as there are partitions get any. The lower plot is the lag; the readout gives it in records and in minutes.",
            grouped(u128::from(peak.peak_rate))
        ),
    )
    .goal(
        "drain",
        "The morning peak, at 08:00, may leave a lag, but by 09:00 it must be gone. Reach that with the fewest consumers that do it, each handling 1 000 a second.",
        fig("grp-lag"),
        &format!("drained=1&consumers_max={fewest}&each=1000"),
        &format!(
            "{fewest} consumers, and for that the topic needs at least {fewest} partitions: with 6, the seventh and later consumers sit idle and the capacity stops at 6 000 a second, under the peak, whatever you add. With {fewest} consumers on 12 partitions the lag peaks at {} records, about {} minutes behind, and is gone by {}.

One consumer fewer and the backlog of the peak is not cleared until {}. Sizing for the peak itself, with no lag at all, would need {} consumers. Whether a lag of minutes at the peak is acceptable is a question about the readers: a count per station every five minutes can live with it; an alert on overcrowding cannot.",
            grouped(u128::from(fewest_run.max_lag)),
            fewest_run.max_minutes,
            clock(fewest_run.drained_at.unwrap_or(0)),
            clock(one_fewer.drained_at.unwrap_or(0)),
            peak.peak_rate.div_ceil(1000),
        ),
    )
    .hint("First check the partitions: how many consumers can work at all? Then add consumers one at a time and watch the time at which the lag is gone.")
    .about(
        "lagtime",
        &format!(
            "At 08:40 a group of {LAG_CONSUMERS} consumers, each handling {} a second, has a lag of {} records, and {} check-ins a second are arriving. If the arrivals stay at that rate, in how many minutes is the lag gone?",
            grouped(u128::from(LAG_EACH)),
            grouped(u128::from(LAG_RECORDS)),
            grouped(u128::from(LAG_ARRIVING))
        ),
        lag_min,
        0.1,
        "minutes",
        &format!(
            "The group reads {} a second and {} arrive, so the lag shrinks by {} a second: {} ÷ {} = {} seconds, {} minutes.

The tempting answer divides by the full capacity, {} ÷ {} = {} seconds, 3.3 minutes: as if nothing new arrived while the group catches up. Only the spare capacity drains a lag, which is why a group sized just above its arrival rate takes hours to recover from a stop of minutes.",
            grouped(u128::from(LAG_CONSUMERS * LAG_EACH)),
            grouped(u128::from(LAG_ARRIVING)),
            grouped(u128::from(LAG_CONSUMERS * LAG_EACH - LAG_ARRIVING)),
            grouped(u128::from(LAG_RECORDS)),
            grouped(u128::from(LAG_CONSUMERS * LAG_EACH - LAG_ARRIVING)),
            LAG_RECORDS / (LAG_CONSUMERS * LAG_EACH - LAG_ARRIVING),
            tidy(lag_min, 1),
            grouped(u128::from(LAG_RECORDS)),
            grouped(u128::from(LAG_CONSUMERS * LAG_EACH)),
            LAG_RECORDS / (LAG_CONSUMERS * LAG_EACH),
        ),
    )
    .hint("Only the capacity left over after the new arrivals eats into the lag.")
    .text(
        r#"
**Structured Streaming reads Kafka differently.** A query with `format("kafka")` does not join your group or commit to it. The Spark 4.3.0 Kafka integration guide lists `enable.auto.commit` among the settings that cannot be set, because the "Kafka source doesn't commit any offset", and `group.id`, because the "Kafka source will create a unique group id for each query automatically" (prefixed `spark-kafka-source` unless you set `groupIdPrefix`). Its own record of where it is lives in the query's checkpoint; the Structured Streaming guide says: "The engine uses checkpointing and write-ahead logs to record the offset range of the data being processed in each trigger." `auto.offset.reset` cannot be set either; `startingOffsets` takes its place, `latest` by default for a streaming query, and it applies only to a new query: "resuming will always pick up from where the query left off".

```python
checkins = (spark.readStream.format("kafka")
    .option("kafka.bootstrap.servers", "broker:9092")
    .option("subscribe", "checkins")
    .option("startingOffsets", "earliest")
    .load())
```

Three consequences for your Databricks jobs. The query's place is in its checkpoint directory, so deleting the checkpoint starts the query over from `startingOffsets`, whatever any group has committed. `kafka-consumer-groups.sh` shows no useful lag for it; the query's progress reports carry its offsets instead. And the parallelism is the same as a group's: "By default, Spark has a 1-1 mapping of topicPartitions to Spark partitions consuming from Kafka", one task per Kafka partition, unless `minPartitions` asks Spark to split them.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say which records of a topic are in order (those of one partition, so those of one key) and choose the key by the order your readers need.
- Compute the partition of a key the way Kafka's producer does, and say which keys move when P changes and why P is chosen up front.
- Predict what a group's members read: one reader per partition, at most P working members, and another group reading everything on its own.
- Say what starts a rebalance (`session.timeout.ms`, `max.poll.interval.ms`) and what it stops, eager or cooperative.
- Choose when to commit for at most once or at least once, work out what auto-commit repeats after a crash, and set `auto.offset.reset`.
- Work out lag in records and in time, the consumers and partitions a peak needs, and how long a lag takes to drain.

Next: what it means that a write was acknowledged, when a partition is kept on several brokers.
"#,
    )
}

/// A signed number with thin spaces in its thousands and a real minus.
fn signed(value: i64) -> String {
    let digits = grouped(u128::from(value.unsigned_abs()));
    if value < 0 {
        format!("−{digits}")
    } else {
        digits
    }
}

/// A minute of the day as a clock time, "08:40".
fn clock(minute: u32) -> String {
    format!("{:02}:{:02}", (minute / 60) % 24, minute % 60)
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

// Records hashed into partitions.

/// Cards in the route figure.
const CARDS: u32 = 12;
/// The stations, by their NS codes; ASD is Amsterdam Centraal.
const STATIONS: [&str; 10] = [
    "ASD", "UT", "RTD", "GVC", "EHV", "SHL", "AMF", "ZL", "HT", "LEDN",
];
/// Check-ins the figure produces.
const RECORDS: usize = 48;
/// Records a sticky partition takes before the model picks another.
const STICKY: usize = 6;
/// The most partitions the figure offers.
const MOST_PARTITIONS: u32 = 12;
/// The card the figure follows.
const FOLLOWED_CARD: u32 = 3;

/// What the topic is keyed by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyBy {
    Card,
    Station,
    Nothing,
}

impl KeyBy {
    const NAMES: [&'static str; 3] = ["card", "station", "none"];

    fn index(self) -> usize {
        match self {
            Self::Card => 0,
            Self::Station => 1,
            Self::Nothing => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::Card,
            1 => Self::Station,
            _ => Self::Nothing,
        }
    }

    /// The keys there are.
    fn keys(self) -> Vec<String> {
        match self {
            Self::Card => (0..CARDS).map(card_name).collect(),
            Self::Station => STATIONS.iter().map(|s| (*s).to_owned()).collect(),
            Self::Nothing => Vec::new(),
        }
    }
}

fn card_name(card: u32) -> String {
    format!("card-{}", 1001 + card)
}

/// One check-in: its card and its station.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CheckIn {
    card: u32,
    station: usize,
}

/// The 48 check-ins, the same on every run: about 40% at ASD.
fn checkins() -> Vec<CheckIn> {
    (0..RECORDS as u64)
        .map(|i| {
            let card = (mix(i * 7 + 1) % u64::from(CARDS)) as u32;
            let r = mix(i ^ 0xABC) % 100;
            let station = if r < 40 {
                0
            } else {
                1 + ((r - 40) % 9) as usize
            };
            CheckIn { card, station }
        })
        .collect()
}

/// Check-ins keyed `by` into `partitions`: the partition of each.
fn route(records: &[CheckIn], by: KeyBy, partitions: u32) -> Vec<u32> {
    let mut sticky = 0;
    records
        .iter()
        .enumerate()
        .map(|(i, r)| match by {
            KeyBy::Card => partition_of(&card_name(r.card), partitions),
            KeyBy::Station => partition_of(STATIONS[r.station], partitions),
            KeyBy::Nothing => {
                if i % STICKY == 0 {
                    sticky = (mix((i / STICKY) as u64 ^ 0x51) % u64::from(partitions)) as u32;
                }
                sticky
            }
        })
        .collect()
}

/// A topic's records keyed one way into P partitions.
#[derive(Clone, Debug)]
pub struct Route {
    by: KeyBy,
    partitions: u32,
    /// P before the last change, for the keys that moved.
    before: u32,
    records: Vec<CheckIn>,
}

impl Route {
    /// `key` (card, station or none) and `partitions`.
    pub fn new(spec: &FigureSpec) -> Self {
        let by = match spec.text("key", "card") {
            "station" => KeyBy::Station,
            "none" => KeyBy::Nothing,
            _ => KeyBy::Card,
        };
        let partitions = stop(spec.number("partitions", 6.0), 1, MOST_PARTITIONS);
        Self {
            by,
            partitions,
            before: partitions,
            records: checkins(),
        }
    }

    fn placed(&self) -> Vec<u32> {
        route(&self.records, self.by, self.partitions)
    }

    /// Records in each partition.
    fn counts(&self) -> Vec<usize> {
        let mut out = vec![0; self.partitions as usize];
        for p in self.placed() {
            out[p as usize] += 1;
        }
        out
    }

    /// Whether record `i` is one of those the figure follows.
    fn followed(&self, i: usize) -> bool {
        match self.by {
            KeyBy::Station => self.records[i].station == 0,
            _ => self.records[i].card == FOLLOWED_CARD,
        }
    }

    /// The partitions of the followed records, in the order produced.
    fn followed_path(&self) -> Vec<u32> {
        let placed = self.placed();
        (0..self.records.len())
            .filter(|i| self.followed(*i))
            .map(|i| placed[i])
            .collect()
    }

    /// Whether ASD's partition holds no other station's records.
    fn hot_alone(&self) -> bool {
        if self.by != KeyBy::Station {
            return false;
        }
        let hot = partition_of(STATIONS[0], self.partitions);
        STATIONS[1..]
            .iter()
            .all(|s| partition_of(s, self.partitions) != hot)
    }

    /// Keys of `by` whose partition differs between `from` and `to`.
    fn moved_between(by: KeyBy, from: u32, to: u32) -> usize {
        by.keys()
            .iter()
            .filter(|k| partition_of(k, from) != partition_of(k, to))
            .count()
    }

    fn moved(&self) -> usize {
        Self::moved_between(self.by, self.before, self.partitions)
    }

    /// The fewest partitions at which ASD has one to itself.
    fn first_alone() -> u32 {
        (1..=MOST_PARTITIONS)
            .find(|p| {
                let hot = partition_of(STATIONS[0], *p);
                STATIONS[1..].iter().all(|s| partition_of(s, *p) != hot)
            })
            .unwrap_or(MOST_PARTITIONS)
    }

    fn followed_name(&self) -> String {
        match self.by {
            KeyBy::Station => "ASD".to_owned(),
            _ => card_name(FOLLOWED_CARD),
        }
    }

    /// The followed records' partitions in words.
    fn path_words(&self) -> String {
        let path = self.followed_path();
        let mut distinct = path.clone();
        distinct.sort_unstable();
        distinct.dedup();
        let name = self.followed_name();
        if distinct.len() == 1 {
            format!(
                "all {} of {name} are in partition {}, in the order produced",
                counted(path.len(), "record", "records"),
                distinct[0]
            )
        } else {
            format!(
                "the {} records of {name} are spread over {} partitions, so no reader sees them in order",
                path.len(),
                distinct.len()
            )
        }
    }
}

impl Figure for Route {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let placed = self.placed();
        let counts = self.counts();
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "checkins, keyed by {}, in {}",
                KeyBy::NAMES[self.by.index()],
                counted(self.partitions as usize, "partition", "partitions")
            ),
        );
        let row = (216.0 / f64::from(self.partitions)).min(18.0);
        let cell_h = (row - 4.0).clamp(4.0, 13.0);
        let busiest = counts.iter().copied().max().unwrap_or(0);
        for p in 0..self.partitions {
            let y = 26.0 + f64::from(p) * row;
            if row >= 12.0 {
                svg.text(
                    (10.0, y + cell_h - 2.0),
                    "lf-small lf-mono",
                    &format!("p{p}"),
                );
            }
            let mut slot = 0.0;
            for (i, at) in placed.iter().enumerate() {
                if *at != p {
                    continue;
                }
                let class = if self.followed(i) { "lf-on" } else { "lf-c1" };
                svg.rect((36.0 + slot * 7.0, y, 6.0, cell_h), 1.0, class);
                slot += 1.0;
            }
            let n = counts[p as usize];
            let class = if n == busiest && n > 0 {
                "lf-end lf-small lf-bold"
            } else {
                "lf-end lf-small"
            };
            if row >= 12.0 {
                svg.text((392.0, y + cell_h - 2.0), class, &n.to_string());
            }
        }
        let share = busiest as f64 / RECORDS as f64 * 100.0;
        let hot_line = match self.by {
            KeyBy::Station if self.hot_alone() => "; ASD alone in it".to_owned(),
            KeyBy::Station => "; ASD shares it".to_owned(),
            _ => String::new(),
        };
        svg.text(
            (10.0, 262.0),
            "lf-small",
            &format!("busiest: {busiest} of {RECORDS} records ({share:.0}%){hot_line}"),
        );
        let moved = if self.by == KeyBy::Nothing {
            "no keys: nothing stays together to move".to_owned()
        } else if self.before == self.partitions {
            "change P to see which keys move".to_owned()
        } else {
            format!(
                "from {} to {} partitions: {} of {} keys moved",
                self.before,
                self.partitions,
                self.moved(),
                self.by.keys().len()
            )
        };
        svg.text((10.0, 280.0), "lf-small", &moved);
        svg.text(
            (10.0, 298.0),
            "lf-small lf-muted",
            &format!("dark: {}", self.followed_name()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "key",
                "Key",
                &["Card", "Station", "No key"],
                self.by.index(),
            ),
            slider(
                "partitions",
                "Partitions",
                (1.0, f64::from(MOST_PARTITIONS), 1.0),
                f64::from(self.partitions),
                self.partitions.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("key") {
            self.by = KeyBy::from_index(i);
        }
        if let Some(v) = action.set("partitions") {
            let p = stop(v, 1, MOST_PARTITIONS);
            if p != self.partitions {
                self.before = self.partitions;
                self.partitions = p;
            }
        }
    }

    fn readout(&self) -> String {
        let counts = self.counts();
        let least = counts.iter().copied().min().unwrap_or(0);
        let most = counts.iter().copied().max().unwrap_or(0);
        let moved = if self.by != KeyBy::Nothing && self.before != self.partitions {
            format!(
                ", and {} of the {} keys moved when P went from {} to {}",
                self.moved(),
                self.by.keys().len(),
                self.before,
                self.partitions
            )
        } else {
            String::new()
        };
        let keyed = match self.by {
            KeyBy::Nothing => "Without a key".to_owned(),
            by => format!("Keyed by {}", KeyBy::NAMES[by.index()]),
        };
        format!(
            "{keyed}, the {RECORDS} check-ins go to {} holding {least} to {most} records each; {}{moved}.",
            counted(self.partitions as usize, "partition", "partitions"),
            self.path_words()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "key" => want == KeyBy::NAMES[self.by.index()],
            "alone" => is(want, f64::from(u8::from(self.hot_alone()))),
            "partitions" => is(want, f64::from(self.partitions)),
            "partitions_max" => at_most(want, f64::from(self.partitions)),
            "moved" => is(want, self.moved() as f64),
            _ => false,
        })
    }
}

// A consumer group and its rebalances.

/// The most members the figure allows.
const MOST_MEMBERS: usize = 8;

/// One rebalance: what moved and what paused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Rebalance {
    what: String,
    /// Partitions whose owner changed.
    moved: Vec<u32>,
    /// Partitions nobody read while it ran.
    paused: Vec<u32>,
}

/// The range assignor: members in name order, P ÷ N each, the first
/// P mod N one extra, in contiguous runs.
fn range_assign(members: &[u32], partitions: u32) -> Vec<Vec<u32>> {
    let n = members.len() as u32;
    if n == 0 {
        return Vec::new();
    }
    let (each, extra) = (partitions / n, partitions % n);
    let mut next = 0;
    (0..n)
        .map(|i| {
            let take = each + u32::from(i < extra);
            let run: Vec<u32> = (next..next + take).collect();
            next += take;
            run
        })
        .collect()
}

/// The model's sticky assignor: fair shares (the members that hold the
/// most get the extra ones), each member keeps its lowest partitions up
/// to its share, and the free ones go in order to members under theirs.
fn sticky_assign(members: &[u32], owned: &[Vec<u32>], partitions: u32) -> Vec<Vec<u32>> {
    let n = members.len();
    if n == 0 {
        return Vec::new();
    }
    let (each, extra) = (partitions as usize / n, partitions as usize % n);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|i| (std::cmp::Reverse(owned[*i].len()), members[*i]));
    let mut share = vec![each; n];
    for i in order.iter().take(extra) {
        share[*i] += 1;
    }
    let mut out: Vec<Vec<u32>> = (0..n)
        .map(|i| {
            let mut mine = owned[i].clone();
            mine.sort_unstable();
            mine.truncate(share[i]);
            mine
        })
        .collect();
    let taken: Vec<u32> = out.iter().flatten().copied().collect();
    let mut free = (0..partitions).filter(|p| !taken.contains(p));
    for i in 0..n {
        while out[i].len() < share[i] {
            match free.next() {
                Some(p) => out[i].push(p),
                None => break,
            }
        }
        out[i].sort_unstable();
    }
    out
}

/// A consumer group on one topic, rebalanced as members come and go.
#[derive(Clone, Debug)]
pub struct Assign {
    partitions: u32,
    cooperative: bool,
    /// Members by number, in name order.
    members: Vec<u32>,
    /// Each member's partitions.
    owned: Vec<Vec<u32>>,
    last: Rebalance,
    start_members: usize,
}

impl Assign {
    /// `partitions`, `members` at the start, `protocol` (eager or
    /// cooperative).
    pub fn new(spec: &FigureSpec) -> Self {
        let partitions = stop(spec.number("partitions", 6.0), 1, 8);
        let start = stop(spec.number("members", 3.0), 1, MOST_MEMBERS as u32) as usize;
        let cooperative = spec.text("protocol", "eager") == "cooperative";
        let mut a = Self {
            partitions,
            cooperative,
            members: Vec::new(),
            owned: Vec::new(),
            last: Rebalance::default(),
            start_members: start,
        };
        a.reset();
        a
    }

    fn reset(&mut self) {
        self.members = (1..=self.start_members as u32).collect();
        self.owned = range_assign(&self.members, self.partitions);
        self.last = Rebalance {
            what: format!(
                "the group started with {}",
                counted(self.members.len(), "consumer", "consumers")
            ),
            moved: Vec::new(),
            paused: Vec::new(),
        };
    }

    /// The owner of each partition, as a member number.
    fn owners(&self) -> Vec<Option<u32>> {
        let mut out = vec![None; self.partitions as usize];
        for (i, parts) in self.owned.iter().enumerate() {
            for p in parts {
                out[*p as usize] = Some(self.members[i]);
            }
        }
        out
    }

    /// Divide the partitions again after a change of members; `owned`
    /// is what the remaining members held.
    fn rebalance(&mut self, what: String) {
        let before = self.owners();
        self.owned = if self.cooperative {
            sticky_assign(&self.members, &self.owned, self.partitions)
        } else {
            range_assign(&self.members, self.partitions)
        };
        let after = self.owners();
        let moved: Vec<u32> = (0..self.partitions)
            .filter(|p| before[*p as usize].is_some() && before[*p as usize] != after[*p as usize])
            .collect();
        let paused = if self.cooperative {
            moved.clone()
        } else {
            (0..self.partitions)
                .filter(|p| before[*p as usize].is_some())
                .collect()
        };
        self.last = Rebalance {
            what,
            moved,
            paused,
        };
    }

    fn join(&mut self) {
        if self.members.len() >= MOST_MEMBERS {
            return;
        }
        let id = (1..).find(|n| !self.members.contains(n)).unwrap_or(1);
        let at = self.members.partition_point(|m| *m < id);
        self.members.insert(at, id);
        self.owned.insert(at, Vec::new());
        self.rebalance(format!("c{id} joined"));
    }

    fn leave(&mut self, id: u32) {
        if self.members.len() <= 1 {
            return;
        }
        if let Some(at) = self.members.iter().position(|m| *m == id) {
            self.members.remove(at);
            self.owned.remove(at);
            self.rebalance(format!("c{id} left"));
        }
    }

    fn idle(&self) -> usize {
        self.owned.iter().filter(|o| o.is_empty()).count()
    }

    fn protocol(&self) -> &'static str {
        if self.cooperative {
            "cooperative"
        } else {
            "eager"
        }
    }
}

impl Figure for Assign {
    fn size(&self) -> (u32, u32) {
        (400, 296)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "group journeys on checkins ({} partitions), {}",
                self.partitions,
                self.protocol()
            ),
        );
        for (i, id) in self.members.iter().enumerate() {
            let y = 26.0 + i as f64 * 22.0;
            let name = format!("c{id}");
            svg.hit(
                &format!("leave:{id}"),
                &format!("Make consumer {name} leave the group"),
                |s| {
                    s.rect((10.0, y, 40.0, 18.0), 3.0, "lf-bit");
                    s.text((30.0, y + 13.0), "lf-mid lf-small lf-bold", &name);
                },
            );
            if self.owned[i].is_empty() {
                svg.text((60.0, y + 13.0), "lf-small lf-warn", "idle: no partition");
            }
            for (k, p) in self.owned[i].iter().enumerate() {
                let x = 60.0 + k as f64 * 34.0;
                let class = if self.last.paused.contains(p) {
                    "lf-fill-warn"
                } else {
                    "lf-c2"
                };
                svg.rect((x, y, 30.0, 18.0), 3.0, class);
                svg.text(
                    (x + 15.0, y + 13.0),
                    "lf-mid lf-small lf-mono",
                    &format!("p{p}"),
                );
            }
        }
        let foot = 222.0;
        svg.text(
            (10.0, foot),
            "lf-small lf-bold",
            &format!("last rebalance: {}", self.last.what),
        );
        // The counts go on the next line: "the group started with 8
        // consumers" and them do not fit on one.
        svg.text(
            (10.0, foot + 20.0),
            "lf-small",
            &format!(
                "{} moved, {} paused; {} working, {}",
                self.last.moved.len(),
                self.last.paused.len(),
                counted(self.members.len() - self.idle(), "consumer", "consumers"),
                counted(self.idle(), "idle", "idle")
            ),
        );
        let alerts = range_assign(&[1, 2], self.partitions);
        let runs: Vec<String> = alerts
            .iter()
            .enumerate()
            .map(|(i, r)| match (r.first(), r.last()) {
                (Some(a), Some(b)) if a != b => format!("a{} p{a} to p{b}", i + 1),
                (Some(a), _) => format!("a{} p{a}", i + 1),
                _ => format!("a{} idle", i + 1),
            })
            .collect();
        svg.text(
            (10.0, foot + 40.0),
            "lf-small lf-muted",
            &format!("group alerts, its own offsets: {}", runs.join(", ")),
        );
        svg.text(
            (10.0, foot + 60.0),
            "lf-small lf-muted",
            "press a consumer to make it leave; amber: paused",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("join", "Join", self.members.len() < MOST_MEMBERS),
            button("leave", "Last consumer leaves", self.members.len() > 1),
            pick(
                "protocol",
                "Rebalancing",
                &["Eager", "Cooperative"],
                usize::from(self.cooperative),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("protocol") {
            self.cooperative = i == 1;
        }
        if let Some(id) = action.hit("leave:").and_then(|i| i.parse::<u32>().ok()) {
            self.leave(id);
        }
        match action.pressed() {
            Some("join") => self.join(),
            Some("leave") => {
                if let Some(id) = self.members.last().copied() {
                    self.leave(id);
                }
            }
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let parts: Vec<String> = self
            .members
            .iter()
            .zip(&self.owned)
            .map(|(id, o)| {
                if o.is_empty() {
                    format!("c{id} idle")
                } else {
                    let ps: Vec<String> = o.iter().map(|p| format!("p{p}")).collect();
                    format!("c{id} {}", ps.join(" "))
                }
            })
            .collect();
        format!(
            "With {} rebalancing, {}: {} moved and {} paused; the group now reads {}.",
            self.protocol(),
            self.last.what,
            counted(self.last.moved.len(), "partition", "partitions"),
            self.last.paused.len(),
            parts.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "members" => is(want, self.members.len() as f64),
            "paused_max" => at_most(want, self.last.paused.len() as f64),
            "idle" => is(want, self.idle() as f64),
            "protocol" => want == self.protocol(),
            _ => false,
        })
    }
}

// A consumer's loop and a crash.

/// Records in the commit figure.
const LOOP_RECORDS: u32 = 40;
/// Records a poll returns in the model.
const POLL: u32 = 4;
/// Milliseconds one record takes to process in the auto-commit model.
const RECORD_MS: u32 = 250;
/// `auto.commit.interval.ms`.
const AUTO_MS: u32 = 5000;

/// The order of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    CommitFirst,
    ProcessFirst,
    Auto,
}

impl Mode {
    const NAMES: [&'static str; 3] = ["commit-first", "process-first", "auto"];

    fn index(self) -> usize {
        match self {
            Self::CommitFirst => 0,
            Self::ProcessFirst => 1,
            Self::Auto => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::CommitFirst,
            1 => Self::ProcessFirst,
            _ => Self::Auto,
        }
    }
}

/// One step of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    /// Records from this offset, `POLL` of them.
    Poll(u32),
    /// The committed offset: the next record to read.
    Commit(u32),
    Process(u32),
}

/// The loop's steps in `mode`, until all records are processed.
fn loop_steps(mode: Mode) -> Vec<Move> {
    let mut out = Vec::new();
    let mut last_commit_ms = 0;
    for k in 0..LOOP_RECORDS / POLL {
        let from = k * POLL;
        let now_ms = from * RECORD_MS;
        if mode == Mode::Auto && from > 0 && now_ms - last_commit_ms >= AUTO_MS {
            out.push(Move::Commit(from));
            last_commit_ms = now_ms;
        }
        out.push(Move::Poll(from));
        if mode == Mode::CommitFirst {
            out.push(Move::Commit(from + POLL));
        }
        for r in from..from + POLL {
            out.push(Move::Process(r));
        }
        if mode == Mode::ProcessFirst {
            out.push(Move::Commit(from + POLL));
        }
    }
    out
}

/// What a crash just before processing record `crash` leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Crash {
    committed: u32,
    processed: Vec<u32>,
    lost: Vec<u32>,
    repeated: Vec<u32>,
    /// The last few steps before the crash.
    tail: Vec<Move>,
}

fn crash(mode: Mode, before: u32) -> Crash {
    let steps = loop_steps(mode);
    let stop_at = steps
        .iter()
        .position(|s| *s == Move::Process(before))
        .unwrap_or(steps.len());
    let done = &steps[..stop_at];
    let committed = done
        .iter()
        .filter_map(|s| match s {
            Move::Commit(c) => Some(*c),
            _ => None,
        })
        .next_back()
        .unwrap_or(0);
    let processed: Vec<u32> = done
        .iter()
        .filter_map(|s| match s {
            Move::Process(r) => Some(*r),
            _ => None,
        })
        .collect();
    let lost = (0..committed).filter(|r| !processed.contains(r)).collect();
    let repeated = processed
        .iter()
        .copied()
        .filter(|r| *r >= committed)
        .collect();
    let tail = done[done.len().saturating_sub(4)..].to_vec();
    Crash {
        committed,
        processed,
        lost,
        repeated,
        tail,
    }
}

/// A consumer's loop of poll, process and commit, with a crash.
#[derive(Clone, Debug)]
pub struct Commit {
    mode: Mode,
    /// The consumer dies just before it processes this record.
    before: u32,
}

impl Commit {
    /// `mode` (commit-first, process-first or auto) and `crash`.
    pub fn new(spec: &FigureSpec) -> Self {
        let mode = match spec.text("mode", "process-first") {
            "commit-first" => Mode::CommitFirst,
            "auto" => Mode::Auto,
            _ => Mode::ProcessFirst,
        };
        Self {
            mode,
            before: stop(spec.number("crash", 6.0), 1, LOOP_RECORDS - 1),
        }
    }

    fn now(&self) -> Crash {
        crash(self.mode, self.before)
    }

    fn mode_words(&self) -> &'static str {
        match self.mode {
            Mode::CommitFirst => "commit, then process",
            Mode::ProcessFirst => "process, then commit",
            Mode::Auto => "auto-commit",
        }
    }
}

fn step_words(s: Move) -> String {
    match s {
        Move::Poll(from) => format!("poll {from} to {}", from + POLL - 1),
        Move::Commit(c) => format!("commit {c}"),
        Move::Process(r) => format!("process {r}"),
    }
}

/// Offsets as a short list, "4, 5 and 6".
fn offsets(list: &[u32]) -> String {
    match list {
        [] => "none".to_owned(),
        [one] => one.to_string(),
        [first, .., last] if list.len() > 4 => format!("{first} to {last}"),
        _ => {
            let (last, rest) = list.split_last().unwrap_or((&0, &[]));
            let rest: Vec<String> = rest.iter().map(u32::to_string).collect();
            format!("{} and {last}", rest.join(", "))
        }
    }
}

impl Figure for Commit {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let c = self.now();
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            &format!(
                "one partition, read by a loop that does {}",
                self.mode_words()
            ),
        );
        let (left, w) = (10.0, 9.5);
        let top = 44.0;
        for r in 0..LOOP_RECORDS {
            let x = left + f64::from(r) * w;
            let class = if c.lost.contains(&r) {
                "lf-fill-bad"
            } else if c.repeated.contains(&r) {
                "lf-fill-warn"
            } else if c.processed.contains(&r) {
                "lf-c1"
            } else {
                "lf-box"
            };
            svg.rect((x, top, w - 1.0, 22.0), 1.0, class);
            if r % POLL == 0 {
                svg.line(
                    (x - 0.5, top - 4.0),
                    (x - 0.5, top + 26.0),
                    "lf-line lf-thin",
                );
                svg.text(
                    (x + 4.0, top + 38.0),
                    "lf-mid lf-tiny lf-muted",
                    &r.to_string(),
                );
            }
        }
        // The committed offset and the crash.
        let cx = left + f64::from(c.committed) * w - 0.5;
        svg.arrow((cx, top - 22.0), (cx, top - 2.0), "lf-accent-line");
        let (anchor, lx) = if cx > 300.0 {
            ("lf-end lf-small lf-accent", cx - 3.0)
        } else {
            ("lf-small lf-accent", cx + 3.0)
        };
        svg.text(
            (lx, top - 14.0),
            anchor,
            &format!("committed {}", c.committed),
        );
        let kx = left + f64::from(self.before) * w + 4.0;
        svg.arrow((kx, top + 66.0), (kx, top + 46.0), "lf-bad-line");
        let (anchor, lx) = if kx > 300.0 {
            ("lf-end lf-small lf-bad", kx - 4.0)
        } else {
            ("lf-small lf-bad", kx + 4.0)
        };
        svg.text(
            (lx, top + 64.0),
            anchor,
            &format!("crash before {}", self.before),
        );
        let steps: Vec<String> = c.tail.iter().map(|s| step_words(*s)).collect();
        svg.text(
            (10.0, 142.0),
            "lf-small",
            &format!("… {}", steps.join(", ")),
        );
        svg.text(
            (10.0, 172.0),
            "lf-small lf-bold",
            &format!("the new owner starts at {}", c.committed),
        );
        svg.text(
            (10.0, 192.0),
            if c.lost.is_empty() {
                "lf-small"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "lost, never processed: {} ({})",
                c.lost.len(),
                offsets(&c.lost)
            ),
        );
        svg.text(
            (10.0, 212.0),
            if c.repeated.is_empty() {
                "lf-small"
            } else {
                "lf-small lf-warn"
            },
            &format!(
                "processed twice: {} ({})",
                c.repeated.len(),
                offsets(&c.repeated)
            ),
        );
        svg.text(
            (10.0, 236.0),
            "lf-small lf-muted",
            "red: lost; amber: repeated; blue: processed once",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "The loop",
                &[
                    "Commit, then process",
                    "Process, then commit",
                    "Auto-commit",
                ],
                self.mode.index(),
            ),
            slider(
                "crash",
                "Crash before record",
                (1.0, f64::from(LOOP_RECORDS - 1), 1.0),
                f64::from(self.before),
                self.before.to_string(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.mode = Mode::from_index(i);
        }
        if let Some(v) = action.set("crash") {
            self.before = stop(v, 1, LOOP_RECORDS - 1);
        }
    }

    fn readout(&self) -> String {
        let c = self.now();
        format!(
            "With {}, a crash just before record {} leaves offset {} committed, so the new owner starts there: {} lost and {} processed twice.",
            self.mode_words(),
            self.before,
            c.committed,
            counted(c.lost.len(), "record is", "records are"),
            counted(c.repeated.len(), "record is", "records are"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let c = self.now();
        all_wanted(goal, |key, want| match key {
            "mode" => want == Mode::NAMES[self.mode.index()],
            "lost" => is(want, c.lost.len() as f64),
            "lost_min" => at_least(want, c.lost.len() as f64),
            "repeated" => is(want, c.repeated.len() as f64),
            "repeated_min" => at_least(want, c.repeated.len() as f64),
            _ => false,
        })
    }
}

// A day of arrivals against a group's capacity.

/// Minutes in the day.
const DAY_MINUTES: u32 = 1440;
/// Consumers the lag figure starts with.
const LAG_START_CONSUMERS: u32 = 4;
/// The minute by which the goal wants the lag gone: 09:00.
const DRAIN_BY: u32 = 540;
/// The partition counts on offer.
const LAG_PARTITIONS: [u32; 3] = [6, 12, 24];
/// What one consumer handles, records a second, on offer.
const LAG_EACHES: [u32; 3] = [500, 1000, 2000];

/// Check-ins a second arriving at minute `m` of the day, in the model.
fn arrivals(m: u32) -> f64 {
    let t = f64::from(m);
    let base = if t < 300.0 {
        50.0
    } else if t < 360.0 {
        50.0 + (t - 300.0) / 60.0 * 750.0
    } else if t < 1380.0 {
        800.0
    } else {
        800.0 - (t - 1380.0) / 60.0 * 750.0
    };
    let bump = |centre: f64, width: f64, height: f64| {
        height * (-((t - centre) / width).powi(2) / 2.0).exp()
    };
    (base + bump(480.0, 35.0, 8200.0) + bump(1050.0, 45.0, 6200.0)).round()
}

/// One day run with a group.
#[derive(Clone, Debug, PartialEq)]
struct Day {
    /// Lag at the end of each minute.
    lag: Vec<u64>,
    /// Lag in minutes at the end of each minute.
    behind: Vec<u32>,
    max_lag: u64,
    max_minutes: u32,
    /// The first minute after the morning peak's lag at which it is 0.
    drained_at: Option<u32>,
    peak_rate: u32,
    capacity: u32,
}

/// The day with `consumers`, `partitions` and `each` records a second a
/// consumer.
fn day(consumers: u32, partitions: u32, each: u32) -> Day {
    let working = consumers.min(partitions);
    let capacity = working * each;
    let mut lag = Vec::with_capacity(DAY_MINUTES as usize);
    let mut arrived = Vec::with_capacity(DAY_MINUTES as usize);
    let mut now: f64 = 0.0;
    let mut total = 0.0;
    for m in 0..DAY_MINUTES {
        let a = arrivals(m);
        total += a * 60.0;
        arrived.push(total);
        now = (now + (a - f64::from(capacity)) * 60.0).max(0.0);
        lag.push(now.round() as u64);
    }
    let behind: Vec<u32> = (0..DAY_MINUTES as usize)
        .map(|m| {
            if lag[m] == 0 {
                return 0;
            }
            let read = arrived[m] - lag[m] as f64;
            let first = arrived.partition_point(|a| *a < read) as u32;
            m as u32 - first.min(m as u32)
        })
        .collect();
    // The morning: the first minute after the lag began at which it is 0.
    let began = lag[..DAY_MINUTES as usize / 2].iter().position(|l| *l > 0);
    let drained_at = began.and_then(|b| {
        lag.iter()
            .enumerate()
            .skip(b)
            .find(|(_, l)| **l == 0)
            .map(|(m, _)| m as u32)
    });
    let peak_rate = (0..DAY_MINUTES).map(arrivals).fold(0.0, f64::max) as u32;
    let morning_max = |v: &[u64]| v[..DAY_MINUTES as usize / 2].iter().copied().max();
    Day {
        max_lag: morning_max(&lag).unwrap_or(0),
        max_minutes: behind[..DAY_MINUTES as usize / 2]
            .iter()
            .copied()
            .max()
            .unwrap_or(0),
        lag,
        behind,
        drained_at,
        peak_rate,
        capacity,
    }
}

/// A day of check-ins against a consumer group.
#[derive(Clone, Debug)]
pub struct Lag {
    consumers: u32,
    /// Which of [`LAG_PARTITIONS`].
    partitions: usize,
    /// Which of [`LAG_EACHES`].
    each: usize,
}

impl Lag {
    /// `consumers`, `partitions`, `each`.
    pub fn new(spec: &FigureSpec) -> Self {
        let p = u32::try_from(spec.whole("partitions", 6)).unwrap_or(6);
        let e = u32::try_from(spec.whole("each", 1000)).unwrap_or(1000);
        Self {
            consumers: stop(
                spec.number("consumers", f64::from(LAG_START_CONSUMERS)),
                1,
                16,
            ),
            partitions: LAG_PARTITIONS.iter().position(|x| *x == p).unwrap_or(0),
            each: LAG_EACHES.iter().position(|x| *x == e).unwrap_or(1),
        }
    }

    fn run(consumers: u32, partitions: u32, each: u32) -> Day {
        day(consumers, partitions, each)
    }

    fn now(&self) -> Day {
        day(
            self.consumers,
            LAG_PARTITIONS[self.partitions],
            LAG_EACHES[self.each],
        )
    }

    /// Whether the morning's lag is gone by 09:00.
    fn drained(d: &Day) -> bool {
        d.lag[DRAIN_BY as usize] == 0
            && d.lag[DRAIN_BY as usize..DAY_MINUTES as usize / 2]
                .iter()
                .all(|l| *l == 0)
    }

    /// The fewest consumers, on enough partitions, that drain by 09:00.
    fn fewest(each: u32) -> u32 {
        (1..=24)
            .find(|n| Self::drained(&day(*n, 24, each)))
            .unwrap_or(24)
    }
}

impl Figure for Lag {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let d = self.now();
        let (left, span) = (10.0, 380.0);
        let x = |m: f64| left + span * m / f64::from(DAY_MINUTES);
        // Arrivals against capacity.
        let (top, h) = (22.0, 86.0);
        let scale = 10_000.0;
        let y = |rate: f64| top + h - h * (rate / scale).min(1.0);
        svg.text(
            (10.0, 13.0),
            "lf-small lf-muted",
            "check-ins a second, and the group's capacity",
        );
        let mut path = String::new();
        for m in (0..DAY_MINUTES).step_by(5) {
            let _ = std::fmt::Write::write_fmt(
                &mut path,
                format_args!(
                    "{}{:.1} {:.1} ",
                    if m == 0 { "M" } else { "L" },
                    x(f64::from(m)),
                    y(arrivals(m))
                ),
            );
        }
        svg.path(path.trim_end(), "lf-line lf-none");
        let cy = y(f64::from(d.capacity));
        svg.line((left, cy), (left + span, cy), "lf-accent-line lf-dash");
        svg.text(
            (left + span, cy - 4.0),
            "lf-end lf-small lf-accent",
            &format!("capacity {}", grouped(u128::from(d.capacity))),
        );
        // Lag.
        let (top2, h2) = (140.0, 70.0);
        let most = d.lag.iter().copied().max().unwrap_or(0).max(1) as f64;
        svg.text((10.0, top2 - 8.0), "lf-small lf-muted", "lag in records");
        let mut area = format!("M{left} {}", top2 + h2);
        for m in (0..DAY_MINUTES).step_by(5) {
            let v = d.lag[m as usize] as f64;
            let _ = std::fmt::Write::write_fmt(
                &mut area,
                format_args!(" L{:.1} {:.1}", x(f64::from(m)), top2 + h2 - h2 * v / most),
            );
        }
        let _ = std::fmt::Write::write_fmt(
            &mut area,
            format_args!(" L{} {} Z", left + span, top2 + h2),
        );
        svg.path(&area, "lf-soft");
        svg.line((left, top2 + h2), (left + span, top2 + h2), "lf-rule");
        let dx = x(f64::from(DRAIN_BY));
        svg.line((dx, top2 - 4.0), (dx, top2 + h2), "lf-line lf-thin lf-dash");
        svg.text((dx + 3.0, top2 + 6.0), "lf-tiny lf-muted", &clock(DRAIN_BY));
        for hour in [0_u32, 6, 12, 18, 24] {
            let at = x(f64::from(hour * 60));
            let class = match hour {
                0 => "lf-tiny lf-muted",
                24 => "lf-end lf-tiny lf-muted",
                _ => "lf-mid lf-tiny lf-muted",
            };
            svg.text((at, top2 + h2 + 12.0), class, &format!("{hour:02}:00"));
        }
        let working = self.consumers.min(LAG_PARTITIONS[self.partitions]);
        svg.text(
            (10.0, 246.0),
            "lf-small",
            &format!(
                "{} of {} consumers working on {} partitions",
                working, self.consumers, LAG_PARTITIONS[self.partitions]
            ),
        );
        let gone = match d.drained_at {
            _ if d.max_lag == 0 => "no lag in the morning".to_owned(),
            Some(m) => format!("morning lag gone at {}", clock(m)),
            None => "morning lag never gone".to_owned(),
        };
        svg.text(
            (10.0, 264.0),
            "lf-small lf-bold",
            &format!(
                "lag up to {} records, {} min behind",
                grouped(u128::from(d.max_lag)),
                d.max_minutes
            ),
        );
        svg.text((10.0, 282.0), "lf-small lf-bold", &gone);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "consumers",
                "Consumers",
                (1.0, 16.0, 1.0),
                f64::from(self.consumers),
                self.consumers.to_string(),
            ),
            pick(
                "partitions",
                "Partitions",
                &["6", "12", "24"],
                self.partitions,
            ),
            pick(
                "each",
                "One consumer handles",
                &["500/s", "1 000/s", "2 000/s"],
                self.each,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("consumers") {
            self.consumers = stop(v, 1, 16);
        }
        if let Some(i) = action.picked("partitions") {
            self.partitions = i.min(LAG_PARTITIONS.len() - 1);
        }
        if let Some(i) = action.picked("each") {
            self.each = i.min(LAG_EACHES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let d = self.now();
        let working = self.consumers.min(LAG_PARTITIONS[self.partitions]);
        let when = if d.max_lag == 0 {
            "there is no lag in the morning".to_owned()
        } else {
            match d.drained_at {
                Some(m) => format!("the lag is gone at {}", clock(m)),
                None => "the lag is never gone".to_owned(),
            }
        };
        format!(
            "The group has {}, {working} of them working on {} partitions, with a capacity of {} check-ins a second against a morning peak of {}; the morning lag reaches {} records, {} minutes behind, and {when}.",
            counted(self.consumers as usize, "consumer", "consumers"),
            LAG_PARTITIONS[self.partitions],
            grouped(u128::from(d.capacity)),
            grouped(u128::from(d.peak_rate)),
            grouped(u128::from(d.max_lag)),
            d.max_minutes,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let d = self.now();
        all_wanted(goal, |key, want| match key {
            "drained" => is(want, f64::from(u8::from(Self::drained(&d)))),
            "consumers_max" => at_most(want, f64::from(self.consumers)),
            "each" => is(want, f64::from(LAG_EACHES[self.each])),
            "partitions" => is(want, f64::from(LAG_PARTITIONS[self.partitions])),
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("streaming.groups.{key}");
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
        let lesson = groups();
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
    }

    #[test]
    fn the_hash_is_kafkas() {
        // The vectors of Kafka's UtilsTest.testMurmur2 at 4.4.0.
        for (key, want) in [
            (&b"21"[..], -973_932_308),
            (b"foobar", -790_332_482),
            (b"a-little-bit-long-string", -985_981_536),
            (b"a-little-bit-longer-string", -1_486_304_829),
            (
                b"lkjh234lh9fiuh90y23oiuhsafujhadof229phr9h19h89h8",
                -58_897_971,
            ),
            (b"abc", 479_470_107),
        ] {
            assert_eq!(murmur2(key), want);
        }
        // The program in the lesson.
        assert_eq!(murmur2(b"card-1001"), -1_305_194_246);
        assert_eq!(murmur2(b"card-1004"), -594_962_833);
        assert_eq!(partition_of("foobar", 6), 0);
        assert_eq!(partition_of("card-1001", 6), 0);
        assert_eq!(partition_of("card-1004", 6), 1);
        let text = words(&groups());
        assert!(text.contains("card-1001: -1305194246 -> partition 0 of 6"));
        assert!(text.contains("card-1004: -594962833 -> partition 1 of 6"));
    }

    #[test]
    fn the_hand_calculation_clears_the_sign_bit() {
        let lesson = groups();
        assert_eq!(asked(&lesson, "partition"), 0.0);
        // 2 147 483 648 − 1 305 194 246 = 842 289 402, a multiple of 6.
        assert_eq!(2_147_483_648_u64 - 1_305_194_246, 842_289_402);
        assert_eq!(842_289_402 % 6, 0);
        // Dropping the sign gives 2; Java's % gives −2.
        assert_eq!(1_305_194_246 % 6, 2);
        assert_eq!(-1_305_194_246_i32 % 6, -2);
        let text = words(&lesson);
        assert!(text.contains("−1 305 194 246 + 2 147 483 648 = 842 289 402"));
        assert!(text.contains("The tempting answer is 2"));
    }

    #[test]
    fn keys_keep_their_order_and_move_with_p() {
        let mut f = Route::new(&fig("grp-route"));
        assert_eq!(f.followed_path().len(), 8);
        let path = f.followed_path();
        assert!(path.iter().all(|p| *p == path[0]));
        assert!(
            f.readout()
                .contains("all 8 records of card-1004 are in partition 1")
        );
        // Without a key one card is spread.
        f.act(&choose("key", 2));
        let mut spread = f.followed_path();
        spread.sort_unstable();
        spread.dedup();
        assert!(spread.len() > 1);
        assert!(f.readout().contains("no reader sees them in order"));
        // Records of one sticky run share a partition.
        let placed = route(&checkins(), KeyBy::Nothing, 6);
        for run in placed.chunks(STICKY) {
            assert!(run.iter().all(|p| *p == run[0]));
        }
        // Keys that move.
        assert_eq!(Route::moved_between(KeyBy::Card, 6, 12), 5);
        assert_eq!(Route::moved_between(KeyBy::Card, 6, 7), 10);
        // A key stays from 6 to 12 exactly when its hash mod 12 is below 6.
        for k in KeyBy::Card.keys() {
            let stays = partition_of(&k, 12) < 6;
            assert_eq!(stays, partition_of(&k, 6) == partition_of(&k, 12));
        }
        let text = words(&groups());
        assert!(text.contains("going from 6 partitions to 12 moves 5 of them"));
        assert!(text.contains("Going from 6 to 7 moves 10"));
        assert!(text.contains("card-1001 is in partition 0 of 6 and partition 6 of 12"));
        let mut g = Route::new(&fig("grp-route"));
        g.act(&set("partitions", 12.0));
        assert!(
            g.draw()
                .contains("from 6 to 12 partitions: 5 of 12 keys moved")
        );
        assert!(g.reached("moved=5"));
        // Every record lands in a partition that exists.
        for by in [KeyBy::Card, KeyBy::Station, KeyBy::Nothing] {
            for p in 1..=MOST_PARTITIONS {
                let r = route(&checkins(), by, p);
                assert!(r.iter().all(|x| *x < p));
            }
        }
    }

    #[test]
    fn the_hot_station_goal() {
        let lesson = groups();
        let asd = checkins().iter().filter(|r| r.station == 0).count();
        assert_eq!(asd, 19);
        assert_eq!(Route::first_alone(), 6);
        let (mut f, want) = goal(&lesson, "alone");
        assert!(!f.reached(&want));
        f.act(&choose("key", 1));
        assert!(!f.reached(&want), "4 partitions: ASD shares");
        f.act(&set("partitions", 5.0));
        assert!(!f.reached(&want));
        f.act(&set("partitions", 6.0));
        assert!(f.reached(&want));
        assert!(
            f.draw()
                .contains("busiest: 19 of 48 records (40%); ASD alone in it")
        );
        // 7 is also alone, but not the fewest.
        f.act(&set("partitions", 7.0));
        assert!(!f.reached(&want));
        // No P puts ASD's partition under its own 19 records.
        for p in 1..=MOST_PARTITIONS {
            let r = Route::new(&fig("grp-route").set("key", "station").set("partitions", p));
            assert!(r.counts().iter().copied().max().unwrap_or(0) >= 19);
        }
        assert!(words(&lesson).contains("every ASD check-in, 19 of the 48, 40% of the topic"));
    }

    #[test]
    fn assignments_follow_the_rules() {
        // Range: 6 over 4 gives 2, 2, 1, 1 in runs.
        assert_eq!(
            range_assign(&[1, 2, 3, 4], 6),
            vec![vec![0, 1], vec![2, 3], vec![4], vec![5]]
        );
        // Sticky keeps what fits and moves the rest.
        let owned = vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![]];
        assert_eq!(
            sticky_assign(&[1, 2, 3, 4], &owned, 6),
            vec![vec![0, 1], vec![2, 3], vec![4], vec![5]]
        );
        // Every partition has exactly one owner, and shares differ by at
        // most one, after any sequence of joins and leaves.
        let mut f = Assign::new(&fig("grp-assign").set("protocol", "cooperative"));
        for i in 0..40_u64 {
            match mix(i) % 3 {
                0 => f.act(&press("leave")),
                1 => f.act(&press("join")),
                _ => {
                    let id = f.members[(mix(i ^ 9) % f.members.len() as u64) as usize];
                    f.act(&Action::Hit(format!("leave:{id}")));
                }
            }
            let mut all: Vec<u32> = f.owned.iter().flatten().copied().collect();
            all.sort_unstable();
            assert_eq!(all, (0..6).collect::<Vec<_>>());
            let sizes: Vec<usize> = f.owned.iter().map(Vec::len).collect();
            let lo = sizes.iter().min().copied().unwrap_or(0);
            let hi = sizes.iter().max().copied().unwrap_or(0);
            assert!(hi - lo <= 1, "{sizes:?}");
            assert_eq!(f.last.moved, f.last.paused);
        }
        // More members than partitions: idle ones.
        let mut g = Assign::new(&fig("grp-assign"));
        for _ in 0..10 {
            g.act(&press("join"));
        }
        assert_eq!((g.members.len(), g.idle()), (8, 2));
        assert!(g.draw().contains("idle: no partition"));
        assert!(g.draw().contains("2 idle"));
    }

    #[test]
    fn the_cooperative_goal() {
        let (mut f, want) = goal(&groups(), "coop");
        assert!(!f.reached(&want));
        // Eager pauses everything, though one partition moves.
        f.act(&press("join"));
        assert!(!f.reached(&want));
        assert!(
            f.readout()
                .contains("c4 joined: 1 partition moved and 6 paused")
        );
        f.act(&press("reset"));
        f.act(&choose("protocol", 1));
        f.act(&press("join"));
        assert!(f.reached(&want));
        assert!(f.readout().contains("c1 p0 p1, c2 p2 p3, c3 p4, c4 p5"));
        let d = f.draw();
        assert!(d.contains("last rebalance: c4 joined<"));
        assert!(d.contains("1 moved, 1 paused; "));
        assert!(d.contains("group alerts"));
        assert!(d.contains(r#"data-hit="leave:4""#));
    }

    #[test]
    fn the_loop_loses_or_repeats() {
        // Commit first never repeats; process first and auto never lose.
        for before in 1..LOOP_RECORDS {
            assert!(crash(Mode::CommitFirst, before).repeated.is_empty());
            assert!(crash(Mode::ProcessFirst, before).lost.is_empty());
            assert!(crash(Mode::Auto, before).lost.is_empty());
        }
        let c = crash(Mode::CommitFirst, 7);
        assert_eq!((c.committed, c.lost), (8, vec![7]));
        assert_eq!(crash(Mode::CommitFirst, 4).lost, vec![4, 5, 6, 7]);
        assert_eq!(crash(Mode::ProcessFirst, 7).repeated, vec![4, 5, 6]);
        // Auto: the first commit is at the poll 5 s in, of offset 20.
        assert_eq!(crash(Mode::Auto, 19).committed, 0);
        assert_eq!(crash(Mode::Auto, 19).repeated.len(), 19);
        assert_eq!(crash(Mode::Auto, 20).committed, 20);
        assert!(crash(Mode::Auto, 20).repeated.is_empty());
        let (mut f, want) = goal(&groups(), "lose");
        assert!(!f.reached(&want));
        f.act(&choose("mode", 0));
        f.act(&set("crash", 4.0));
        assert!(!f.reached(&want), "four lost");
        f.act(&set("crash", 7.0));
        assert!(f.reached(&want));
        let d = f.draw();
        assert!(d.contains("lost, never processed: 1 (7)"));
        assert!(d.contains("commit 8"));
        assert_eq!(offsets(&[4, 5, 6]), "4, 5 and 6");
        assert_eq!(offsets(&(0..19).collect::<Vec<_>>()), "0 to 18");
    }

    #[test]
    fn the_numbers_add_up() {
        let lesson = groups();
        assert_eq!(asked(&lesson, "sizing"), 8.0);
        assert_eq!(asked(&lesson, "autorepeat"), 10_000.0);
        assert!((asked(&lesson, "lagtime") - 10.0).abs() < 1e-9);
        let text = words(&lesson);
        assert!(text.contains("18 000 ÷ 2 500 = 7.2 consumers"));
        assert!(text.contains("1 200 000 ÷ 2 000 = 600 seconds, 10 minutes"));
        assert!(text.contains("1 200 000 ÷ 6 000 = 200 seconds"));
        assert!(text.contains("2 000 × 5 = 10 000 check-ins"));
        assert!(text.contains("about 10 500 in the very worst case"));
    }

    #[test]
    fn the_lag_goal_needs_partitions() {
        assert_eq!(Lag::fewest(1000), 7);
        assert_eq!(day(1, 6, 1000).peak_rate, 9000);
        let (mut f, want) = goal(&groups(), "drain");
        assert!(!f.reached(&want));
        f.act(&set("consumers", 7.0));
        assert!(!f.reached(&want), "6 partitions: the seventh is idle");
        assert!(
            f.readout()
                .contains("The group has 7 consumers, 6 of them working on 6 partitions")
        );
        f.act(&choose("partitions", 1));
        assert!(f.reached(&want));
        let d = f.draw();
        assert!(d.contains("7 of 7 consumers working on 12 partitions"));
        assert!(d.contains("morning lag gone at 08:58"));
        assert!(d.contains("capacity 7\u{202f}000"));
        f.act(&set("consumers", 6.0));
        assert!(!f.reached(&want));
        f.act(&set("consumers", 8.0));
        assert!(!f.reached(&want), "not the fewest");
        // With nine there is no lag at all.
        assert_eq!(day(9, 12, 1000).max_lag, 0);
        let seven = day(7, 12, 1000);
        assert_eq!(seven.drained_at, Some(538));
        assert_eq!(day(6, 12, 1000).drained_at, Some(560));
        let text = words(&groups());
        assert!(text.contains("is gone by 08:58"));
        assert!(text.contains("not cleared until 09:20"));
        assert!(text.contains("would need 9 consumers"));
        // The time behind is the age of the record being read.
        assert!(seven.behind.iter().all(|b| *b <= 60));
    }

    #[test]
    fn readouts_are_sentences() {
        for id in ["grp-route", "grp-assign", "grp-commit", "grp-lag"] {
            let f = figure(&fig(id)).unwrap();
            let r = f.readout();
            assert!(r.ends_with('.'), "{id}: {r}");
            assert!(r.chars().next().unwrap().is_uppercase(), "{id}: {r}");
            assert!(!f.draw().is_empty());
        }
    }
}
