//! Lesson 4: event time, processing time and watermarks.
//!
//! Its figures: a half hour of check-ins as points on event time against
//! processing time, with the watermark drawn through them and the late
//! ones counted; check-ins arriving one at a time into five-minute
//! windows, with the learner predicting each one's fate; three partitions
//! with their own watermarks and an operator that takes their minimum
//! (or, in Spark, one watermark from the stream's maximum); and Spark's
//! micro-batches, with the watermark a batch drops by against the one it
//! closes windows by.
//!
//! Spark's behaviour is from the Structured Streaming programming guide
//! of Spark 4.3.0 and from its source at the tag v4.3.0
//! (`statefulOperators.scala`: `WatermarkSupport.watermarkExpression`
//! compares with `LessThanOrEqual`, against the window's end for a
//! window; `IncrementalExecution.scala` and `WatermarkPropagator.scala`:
//! late rows are filtered with the previous batch's watermark, state is
//! evicted with the current one). Flink's from the documentation of
//! Apache Flink 2.3 (concepts/time, generating watermarks, built-in
//! watermark generators). Kafka's record timestamps from the Apache
//! Kafka 4.4 topic configuration and the `ProducerRecord` javadoc. The
//! Dataflow Model's vocabulary from the paper (VLDB 2015). All read on
//! 9 December 2026.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![time()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "wm-plane" => Box::new(Plane::new(spec)),
        "wm-step" => Box::new(Stepper::new(spec)),
        "wm-min" => Box::new(Minimum::new(spec)),
        "wm-batch" => Box::new(Batches::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// The hand calculation of a watermark: the largest event time seen, in
/// seconds after 08:00, the allowance, and the check-in that arrives.
const HAND_MAX: i64 = 17 * 60 + 40;
const HAND_ALLOWANCE: i64 = 10 * 60;
const HAND_EVENT: i64 = 6 * 60 + 30;

/// The loss question: check-ins a day, and a lateness given as shares.
const LOST_DAY: u64 = 1_200_000;
/// Per hundred thousand: the tunnel share (delays spread evenly between
/// `LOST_FROM` and `LOST_TO` minutes) and the depot share (over an hour).
const LOST_TUNNEL: u64 = 1_000;
const LOST_DEPOT: u64 = 200;
const LOST_FROM: u64 = 2;
const LOST_TO: u64 = 12;
const LOST_ALLOWANCE: u64 = 5;

/// Check-ins a day lost when only delays above the allowance are lost.
fn lost_per_day() -> u64 {
    let tunnel_lost = LOST_TUNNEL * (LOST_TO - LOST_ALLOWANCE) / (LOST_TO - LOST_FROM);
    LOST_DAY * (tunnel_lost + LOST_DEPOT) / 100_000
}

/// The delay question: an allowance and a steady delay, in seconds.
const DELAY_ALLOWANCE: i64 = 10 * 60;
const DELAY_ARRIVAL: i64 = 30;

/// Minutes after its end that a window's result comes out, when every
/// check-in arrives `arrival` seconds after it happened.
fn result_delay_minutes(allowance: i64, arrival: i64) -> f64 {
    (allowance + arrival) as f64 / 60.0
}

/// The minimum question: three partitions' watermarks, in seconds after
/// 08:00, and the windows from 08:10 to 08:40.
const MIN_PARTS: [i64; 3] = [41 * 60, 43 * 60 + 30, 27 * 60];

/// Windows of five minutes between 08:10 and 08:40 still open when the
/// operator's watermark is the minimum of `parts`.
fn open_windows(parts: &[i64]) -> usize {
    let wm = parts.iter().copied().min().unwrap_or(0);
    (2..8).filter(|k| (k + 1) * WINDOW > wm).count()
}

/// Five minutes, the windows of the whole lesson.
const WINDOW: i64 = 300;

fn time() -> Lesson {
    let hand_wm = HAND_MAX - HAND_ALLOWANCE;
    let hand_text = hms(hand_wm);
    let plane_best = Plane::smallest(PLANE_SHARE);
    let at_best = Plane::run(PLANE_SHARE, plane_best);
    let below_best = Plane::run(PLANE_SHARE, plane_best - 30);
    let big = Plane::run(PLANE_SHARE, 12 * 60);
    let none = Plane::run(PLANE_SHARE, 0);
    let lost = lost_per_day();
    let delay = result_delay_minutes(DELAY_ALLOWANCE, DELAY_ARRIVAL);
    let open = open_windows(&MIN_PARTS);
    let step_fates = fates(&STEP_TIMES, STEP_ALLOWANCE);
    let step_drops = step_fates.iter().filter(|f| !f.counted).count();
    let step_behind = step_fates.iter().filter(|f| f.behind && f.counted).count();
    Lesson::new(
        "streaming",
        "time",
        "Event time, processing time and watermarks",
        25,
    )
    .summary("Tell event time from processing time, compute a watermark and whether a check-in is late, choose an allowance from a lateness distribution, predict when a window's result comes out and what one silent partition does to it, and say exactly what Spark's withWatermark promises.")
    .text(
        r#"
**Two clocks.** A check-in in `checkins` is `{trip_id, card_id, station_id, event_time, kind}`, and `event_time` is set by the gate when the card touches it. That is the **event time**: when it happened in the world. Every part of the pipeline also has its own clock, and the time at which it sees the check-in is the check-in's **processing time** there. The Flink 2.3 documentation puts the pair in two lines: event time "is the time that each individual event occurred on its producing device", processing time "refers to the system time of the machine that is executing the respective operation".

The gap between them is not a constant. Most gates produce the moment the card touches, so most check-ins are seen a second or two later. A gate in a tunnel holds its check-ins until it has a connection again: minutes. A bus validator uploads at the depot: hours. And the gap is not only the producer's: a consumer that was down from 08:00 to 09:00 reads the hour's backlog at full speed when it comes back, so it sees check-ins of 08:00 at 09:00 and later. The Dataflow Model paper calls this the **skew** between the two domains, "inherent and dynamically changing".

Kafka has a timestamp of its own, and it is not the event time either. The `ProducerRecord` javadoc of Kafka 4.4: "If the user did not provide a timestamp, the producer will stamp the record with its current time", and a topic's `message.timestamp.type` is `CreateTime` by default (that stamp is kept) or `LogAppendTime` (the broker overwrites it with its own clock). For the tunnel gate, both are the time of the upload, when the producer does not set the timestamp itself. Structured Streaming's Kafka source shows that stamp as the column `timestamp`; the event time is the `event_time` inside the value, and you parse it out.
"#,
    )
    .text(
        r#"
**Questions about the world are questions in event time.** "How many check-ins at Utrecht Centraal between 08:00 and 08:05?" is about when cards touched gates. Answer it by when the pipeline saw them, by processing time, and the answer depends on the pipeline's health: the tunnel's check-ins land in a later bucket, and an hour's outage moves an hour of check-ins into the five minutes after the restart. The same data, read on a good day and on a bad one, gives two different counts. Counting by event time gives one count, whenever it is computed.

The price is a question processing time never has to ask. A count by processing time for 08:00 to 08:05 is finished when the clock says 08:05. A count by event time for 08:00 to 08:05 is finished when every check-in that happened in those five minutes has arrived, and the tunnel's may come at 08:12, the bus's at 23:40. In event time the hard question is **completeness**: when has the system seen everything up to 08:05? It cannot know.
"#,
    )
    .choice(
        "twotimes",
        "The counting job was down from 08:00 to 09:00 and on restart reads the hour's backlog in six minutes. The dashboard counts Utrecht Centraal's check-ins per five minutes by the time the job sees them. What does it show for the morning?",
        &[
            "Nothing from 08:00 to 09:00, then about an hour of check-ins in the bucket 09:00 to 09:05 and the next one",
            "The right counts for every bucket, only drawn an hour late",
            "The right counts, because Kafka kept the records of each partition in order",
            "Nothing from 08:00 to 09:00, because the backlog is skipped on restart",
        ],
        0,
        "Processing time is when the job sees a record, and the job saw nothing from 08:00 to 09:00 and the whole hour in the six minutes after: a hole and a spike that never happened at the gates. Order in the partition does not help: the records are read in order, but the bucket is chosen by the clock of the reader.

The second option is what a count by **event time** would give, and it is the reason to count that way: each check-in goes to the bucket of the minute it happened, whenever it is read. Nothing was skipped either: the group's committed offsets, from *Partitions, offsets and consumer groups*, bring it back exactly where it stopped.",
    )
    .text(
        &format!(
            r#"
**A watermark is the system's estimate of completeness**: an event time T, with the claim that check-ins older than T are no longer expected. Flink 2.3 defines it so: "A Watermark(t) declares that event time has reached time t in that stream", "meaning that there should be no more elements from the stream with a timestamp t' <= t". A check-in that comes anyway, at or behind the watermark, is **late**. The Dataflow Model paper is plain about what kind of claim it is: a watermark is "a lower bound (often heuristically established)", because "the system lacks sufficient knowledge to establish a 100% correct watermark".

The common heuristic: the **largest event time seen so far, less a fixed allowance**. Spark 4.3.0 spells it `withWatermark`; the guide's condition for a window ending at T is that its state is kept until "max event time seen by the engine - late threshold > T":

```python
counts = (checkins
    .withWatermark("event_time", "10 minutes")
    .groupBy(window("event_time", "5 minutes"), "station_id")
    .count())
```

Flink 2.3 calls it **bounded out-of-orderness**, a watermark that "lags behind the maximum (event-time) timestamp seen in the stream by a fixed amount of time"; its own example generator emits `currentMaxTimestamp - maxOutOfOrderness - 1`, one millisecond less, so that the check-ins exactly at the bound are still on time:

```java
WatermarkStrategy
    .<CheckIn>forBoundedOutOfOrderness(Duration.ofMinutes(10))
    .withTimestampAssigner((checkIn, ts) -> checkIn.eventTimeMillis());
```

So the watermark moves only when a check-in with a newer event time arrives, and it is the allowance behind it. With a largest event time of {} and an allowance of 10 minutes, the watermark is {}.
"#,
            hms(HAND_MAX - 60 * 3),
            hms(HAND_MAX - 60 * 3 - HAND_ALLOWANCE)
        ),
    )
    .word(
        "watermark",
        &format!(
            "The largest event time the job has seen is {}, and the allowance is 10 minutes. A check-in with event time {} arrives. What is the watermark when it arrives? Write it as hh:mm:ss.",
            hms(HAND_MAX),
            hms(HAND_EVENT)
        ),
        &[hand_text.as_str(), &hand_text[1..]],
        &format!(
            "{} − 10 minutes = {}. The check-in at {} is {} seconds behind it: late by the watermark's own claim.

The arriving check-in does not move the watermark, because its event time is not a new largest one; only a newer check-in moves it, and never backwards. Whether a late check-in is *dropped* is a second question, about the window it belongs to, and the rest of the lesson shows that the answer is not always yes.",
            hms(HAND_MAX),
            hms(hand_wm),
            hms(HAND_EVENT),
            hand_wm - HAND_EVENT
        ),
    )
    .hint("Subtract the allowance from the largest event time seen. The arriving check-in's own time plays no part.")
    .figure(
        fig("wm-plane"),
        &format!(
            "Half an hour of check-ins at one station, {PLANE_N} in the model, each a point at its event time (across) and the time it arrives (up). A check-in arrives 2 to 40 seconds after it happened, or, for the share held in a tunnel, 1 to 12 minutes after; the model draws both evenly. The stepped line is the watermark, the largest event time arrived so far less the allowance. A point left of the line when it arrives is late; the dotted line is where event time equals processing time."
        ),
    )
    .goal(
        "plane",
        &format!(
            "With {PLANE_SHARE}% of check-ins held in a tunnel, find the smallest allowance at which 1% of check-ins or fewer arrive late."
        ),
        fig("wm-plane"),
        &format!(
            "share={PLANE_SHARE}&late_pct_max=1&allowance_max={}",
            tidy(plane_best as f64 / 60.0, 1)
        ),
        &format!(
            "{} minutes: {} of {PLANE_N} check-ins are late. Half a minute less and it is {}. With no allowance at all, {} are late, because check-ins arrive a little out of order even without a tunnel, and every one that arrives after a newer one is behind a watermark of zero allowance.

The allowance you need is set by the tail of the delays, not by their middle: most check-ins arrive within 40 seconds, and the allowance is minutes because of the few in the tunnel. Move it to 12 minutes and {} are late, but the window 08:05 to 08:10 is then not complete until {} minutes after its end, against {} at the smallest allowance.",
            tidy(plane_best as f64 / 60.0, 1),
            at_best.late,
            below_best.late,
            none.late,
            big.late,
            tidy(big.wait.unwrap_or(0) as f64 / 60.0, 1),
            tidy(at_best.wait.unwrap_or(0) as f64 / 60.0, 1),
        ),
    )
    .hint("Leave the share at 5% and move the allowance up half a minute at a time until the readout says 1% or less.")
    .text(
        r#"
**What the allowance trades.** Too small, and the watermark is "too fast", in the paper's words: check-ins arrive behind it, and a result computed when it passed misses them. Too large, and it is "too slow": every window's result waits for the allowance, though nearly all its check-ins came long before, and the engine keeps the state of every open window for that long. Neither is a setting to get right once. The allowance is a choice of how many check-ins you are willing to lose for how much delay, made from the distribution of the delays, which you can measure: the difference between processing time and `event_time` for every check-in, over a few days, read at its high percentiles.

When the stream is steady and most check-ins arrive within seconds, the largest event time seen is about the current time, so a check-in is late about when its own delay is more than the allowance. That turns a distribution of delays into a share lost, by hand.
"#,
    )
    .number(
        "lost",
        &format!(
            "In a day of {} check-ins, 1% are held in a tunnel, with delays spread evenly between {LOST_FROM} and {LOST_TO} minutes, and 0.2% come from buses that upload more than an hour late; the rest arrive within seconds. With an allowance of {LOST_ALLOWANCE} minutes, about how many check-ins a day arrive late?",
            grouped(u128::from(LOST_DAY))
        ),
        lost as f64,
        "check-ins",
        &format!(
            "The tunnel's delays above {LOST_ALLOWANCE} minutes are those between {LOST_ALLOWANCE} and {LOST_TO}: (12 − 5) ÷ (12 − 2) = 70% of the tunnel's 1%, so 0.7%. Every bus check-in is late, 0.2%. Together 0.9% of {}: {}.

The buses are the lesson in this number. No allowance a dashboard can wait for catches a check-in an hour late, so the 0.2% is lost to any watermark of minutes; a count that must include them is a batch job over the day, run after the depots have uploaded, or a later correction. The tempting answer counts the whole tunnel share as lost, 1.2% or {}; but most of the tunnel's check-ins are back within the allowance.",
            grouped(u128::from(LOST_DAY)),
            grouped(u128::from(lost)),
            grouped(u128::from(LOST_DAY * 12 / 1000)),
        ),
    )
    .hint("Only the part of each share whose delay is longer than 5 minutes is late. For an even spread, that part is a ratio of lengths.")
    .text(
        &format!(
            r#"
**Behind the watermark is not yet dropped.** What an engine throws away is decided per window. A five-minute window is **closed** when the watermark reaches its end: its result is final, its state is freed, and a check-in for it that comes later is dropped. Until then a check-in behind the watermark still lands in a window that is open, and it is counted. Spark 4.3.0's source says so in its comparison: for a window, `WatermarkSupport.watermarkExpression` compares the window's *end* (`GetStructField(watermarkAttribute, 1)`) with the watermark, with `LessThanOrEqual`. A row is dropped when its window's end is at or before the watermark; the window is evicted on the same condition. The guide's sentence writes the condition as "max event time seen by the engine - late threshold > T"; the source drops a window already when the two are equal, and this lesson follows the source.

So the check-in at {} of the last question, with the watermark at {}, belongs to the window 08:05 to 08:10, which ends after the watermark: it is counted. The next figure lets you feel the rule before you are asked to predict it.
"#,
            hms(HAND_EVENT),
            hms(HAND_MAX - HAND_ALLOWANCE)
        ),
    )
    .figure(
        fig("wm-step"),
        &format!(
            "{} check-ins at one station arrive one at a time, out of order, into the windows 08:00 to 08:05, 08:05 to 08:10 and 08:10 to 08:15. Before each one, say whether it will be counted or dropped. The rule is Spark's, without its batches: the watermark is the largest event time arrived before the check-in less the allowance, a check-in is dropped when its window's end is at or before that watermark, and a window closes when the watermark reaches its end. Amber points arrived behind the watermark and were counted all the same; red ones were dropped. Moving the allowance starts again.",
            STEP_TIMES.len()
        ),
    )
    .goal(
        "step",
        &format!(
            "With an allowance of {} minutes, predict three check-ins in a row correctly, with at least one of your right answers a check-in that is dropped.",
            STEP_ALLOWANCE / 60
        ),
        fig("wm-step"),
        "streak_min=3&caught_min=1",
        &format!(
            "Of the {} check-ins, {step_drops} are dropped and {step_behind} more arrive behind the watermark and are counted all the same. The dropped ones are those whose window had closed: 08:04:55 arrives after 08:07:30 has moved the watermark to 08:05:30, past the end of its window; 08:09:50 arrives after 08:12:30 has closed 08:05 to 08:10.

The trap is the check-in at 08:04:00: behind the watermark of 08:04:20, so late by the watermark's claim, and still counted, because its window ends at 08:05 and is open. And 08:09:50 is dropped though it is only {} behind the largest event time: what decides is not how late a check-in is, but whether its window has been closed.",
            STEP_TIMES.len(),
            "2 minutes 40 seconds"
        ),
    )
    .hint("Before each press, compare the end of the next check-in's window with the watermark shown. The check-in's own time decides only which window it is in.")
    .about(
        "delay",
        &format!(
            "A job counts check-ins per five minutes with an allowance of {} minutes. Traffic is steady and every check-in arrives {} seconds after it happened. How many minutes after 08:10 does the window 08:05 to 08:10 close? Ignore the time between batches.",
            DELAY_ALLOWANCE / 60,
            DELAY_ARRIVAL
        ),
        delay,
        0.0,
        "minutes",
        &format!(
            "The window closes when the watermark reaches 08:10, so when the largest event time reaches 08:10 + 10 minutes = 08:20. The check-in of 08:20 arrives 30 seconds later, at 08:20:30: {} minutes after the window's end.

The allowance is paid in full by every window, however few of its check-ins were late: a final count every five minutes, each ten and a half minutes old when it comes out. In Spark, add up to one trigger interval, since the watermark a batch computes is used from the next batch on, and append mode writes the window only then. That is the cost of the large allowance in the figure before last, in minutes on a screen.",
            tidy(delay, 1)
        ),
    )
    .hint("The window closes when the watermark reaches its end. Which event time has to arrive for that, and when does it arrive?")
    .text(
        r#"
**Several inputs: the minimum.** A job reads `checkins` with one task per partition, and each source task tracks the event times of what it reads. An operator downstream sees several inputs, each with its own watermark, and it can claim completeness only as far as all of them: Flink 2.3, "Such an operator's current event time is the minimum of its input streams' event times." Flink keeps a watermark per Kafka partition inside the source and merges them "in the same way as watermarks are merged on stream shuffles", by the minimum.

So **one silent partition holds everything back**. If no check-in comes on partition 2, because its gates are down or because no key hashes there at night, its watermark stops, the minimum stops, and no window closes anywhere. Flink's remedy is idleness: `.withIdleness(Duration.ofMinutes(1))` marks an input that has had nothing for a minute as idle, and the minimum leaves it out until it sends again. The cost is the other side of the trade: once it is left out, the watermark can pass times for which that partition still has check-ins, and when they come they are late.

Spark does it differently. Within one input stream it tracks "the maximum event time seen in each input stream", one number for all the stream's partitions, so a silent partition holds nothing back, and a partition whose reader is behind sends check-ins that are late against the others and are dropped once their windows have closed. Between streams it takes the minimum by default: `spark.sql.streaming.multipleWatermarkPolicy` is `min`, "because it ensures that no data is accidentally dropped as too late if one of the streams falls behind the others"; `max` moves at the pace of the fastest, and then "data from the slower streams will be aggressively dropped".
"#,
    )
    .figure(
        fig("wm-min"),
        "Three partitions of `checkins` read by one job, each minute of processing time a step. A partition that is working delivers 6 check-ins a minute, 30 to 80 seconds old; one that is behind delivers check-ins 8 minutes older (switched to it during the run, it first pauses until the 8-minute-old check-ins it now reads are newer than the last one it read); a silent one delivers none. Flink: each partition's watermark is its largest event time less a minute, and the operator's is the minimum over the partitions that are not idle (no check-in for 1 minute, when the timeout is on). Spark: one watermark, the largest event time over all partitions less a minute. Neither moves back. A check-in is dropped when its five-minute window has closed under the watermark before the step.",
    )
    .goal(
        "unstick",
        "Partition 2 has gone silent and the operator's watermark has stopped. Keep partition 2 silent and the engine Flink, and get the watermark moving again.",
        fig("wm-min"),
        "p2=silent&engine=flink&moving=1",
        "Switch the idle timeout on and step a minute: partition 2 has had nothing for longer than the timeout, so it is left out, and the minimum over partitions 0 and 1 jumps forward to where they are. The windows that were waiting close in one step.

Then try the other settings. Switch the timeout off and make partition 2 *behind*: once it sends again, check-ins 8 minutes old, Flink's minimum is held 8 minutes back and every window waits for it, but nothing is lost. Do the same with the timeout on, and the pause before it sends makes it idle, the watermark runs ahead, and its check-ins are dropped when they come: the cost of idleness, in the figure. Switch to Spark with partition 2 behind, and its check-ins are dropped one window after another, because Spark's one watermark follows the fastest partitions. Silent under Spark costs nothing. Neither engine's choice is free: one waits for the slowest input, the other drops it.",
    )
    .hint("A partition that sends nothing can be left out of the minimum. Which control does that, and how long must the partition have been quiet?")
    .number(
        "minwm",
        &format!(
            "An operator reads three partitions whose watermarks are {}, {} and {}. Of the six five-minute windows from 08:10 to 08:40, how many are still open?",
            hms(MIN_PARTS[0]),
            hms(MIN_PARTS[1]),
            hms(MIN_PARTS[2])
        ),
        open as f64,
        "windows",
        &format!(
            "The operator's watermark is the minimum, {}. Windows whose end is at or before it are closed: those ending 08:15, 08:20 and 08:25. The three ending 08:30, 08:35 and 08:40 are open: {open}.

The tempting answer reads the watermark of the fastest partition, {}, and closes them all. That is what the operator would do if it trusted its quickest input, and the partition at {} would then send sixteen and a half minutes of check-ins that all arrive behind the watermark, those up to 08:40 into windows already closed.",
            hms(MIN_PARTS[2]),
            hms(MIN_PARTS[1]),
            hms(MIN_PARTS[2]),
        ),
    )
    .text(
        r#"
**Spark's watermark moves between batches.** Structured Streaming runs a query as micro-batches, and the watermark is not updated record by record. The guide draws it "set as (max event time - '10 mins') at the beginning of every trigger": a batch's data moves the largest event time, and the watermark that comes of it is used from the next batch on. The source at v4.3.0 goes one step further for late rows: since Spark 3.4 a stateful operator evicts state with the current batch's watermark but filters late rows with the *previous* batch's (`WatermarkSupport` in `statefulOperators.scala`: "the current batch watermark for state eviction but the previous batch watermark for late record filtering"), as long as the internal setting `spark.sql.streaming.statefulOperator.allowMultiple` keeps its default, true. A window that closes in a batch takes in every row of that batch before it is written out.

So a check-in later than the allowance can still be counted, and the guide says exactly what is and is not promised:

> A watermark delay (set with `withWatermark`) of "2 hours" guarantees that the engine will never drop any data that is less than 2 hours delayed. In other words, any data less than 2 hours behind (in terms of event-time) the latest data processed till then is guaranteed to be aggregated.
>
> However, the guarantee is strict only in one direction. Data delayed by more than 2 hours is not guaranteed to be dropped; it may or may not get aggregated. More delayed is the data, less likely is the engine going to process it.

What Spark did drop is in the query's progress: each stateful operator reports `numRowsDroppedByWatermark`, the count the operator adds to for every row it filters. In an aggregation that is after partial aggregation, one row for each key and window in a batch, so it is a lower bound on the check-ins dropped, not their number. On Databricks it is in the streaming query's progress for each batch; it is the first number to look at when a count is lower than expected.
"#,
    )
    .figure(
        fig("wm-batch"),
        "A Structured Streaming query with `withWatermark` counts check-ins per five minutes in append mode, over five micro-batches. Times are minutes and seconds after 08:00. Each batch's eviction watermark is the largest event time of the batches before it less the delay; it drops a row whose window ends at or before the *previous* batch's watermark and writes out the windows that end at or before its own, as Spark 4.3.0's source does. One check-in from a tunnel gate, event time 04:40, arrives in the batch you pick.",
    )
    .goal(
        "batch",
        "Make the tunnel's check-in arrive more than the allowance behind the largest event time Spark has seen, and still be counted.",
        fig("wm-batch"),
        "late_rule=1&counted=1",
        &format!(
            "Put it in batch 3 (or 4) with the delay at 3 minutes. In batch 3 the largest event time is 08:11:40, so the check-in at 08:04:40 is 7 minutes behind it, more than twice the delay; but batch 3 drops only rows whose window ends at or before {}, the watermark computed after batch 1, and its window ends at 08:05. It is counted, and the window 08:00 to 08:05 is written out with it in batch 4.

In batch 4 it is counted for the reason in the source: that batch closes windows up to 08:08:40 but drops only up to 08:04:20, so the window 08:00 to 08:05 takes the row and is written out in the same batch. In batch 5 it is dropped: the window was written out in batch 4, and a count already written in append mode is never corrected. That is the guide's one-directional promise, made concrete: a row 3 minutes late is always counted; a row 7 minutes late was counted here because of when the batches fell.",
            hms(Batches::eviction(&Batches::with_tunnel(2), 180)[1].unwrap_or(0))
        ),
    )
    .hint("The row is dropped only if its window has already been closed by the watermark a batch drops by. Which batch is the first whose dropping watermark has passed 05:00?")
    .multi(
        "promise",
        "A query counts check-ins with `withWatermark(\"event_time\", \"10 minutes\")` in Spark 4.3.0. Which of these does the guide promise?",
        &[
            "A check-in less than 10 minutes behind the largest event time processed before it is counted",
            "A check-in more than 10 minutes behind is dropped",
            "A check-in 25 minutes behind may still be counted",
            "A window's count is written exactly 10 minutes after the window ends",
        ],
        &[0, 2],
        "The guide's guarantee is \"strict only in one direction\": under the delay, a row \"is guaranteed to be aggregated\"; over it, a row \"may or may not get aggregated\". So 25 minutes behind may be counted, if its window is still open in the batch it lands in, as the figure showed with 7 minutes behind and a delay of 3.

The second option is the tempting reading of a threshold, and it is wrong: nothing is promised about late rows being dropped, so a job must not rely on the watermark to throw anything away. The last is wrong twice: the window is written when the watermark reaches its end, which is the delay after a newer check-in *arrives*, plus up to a batch, and with no new data at all it is not written until some comes.",
    )
    .text(
        r#"
**The vocabulary of the Dataflow Model.** The paper splits every streaming computation along four questions: "**What** results are being computed. **Where** in event time they are being computed. **When** in processing time they are materialized. **How** earlier results relate to later refinements." For the station counts: *what* is a count per station; *where* is the five-minute windows on `event_time`; *when* is the watermark passing the window's end, or something earlier; *how* says what a second result for the same window means.

The *when* is set by **triggers**. A watermark trigger fires once, when the window is complete by the estimate; a **processing-time trigger** fires on the clock, every minute say, with whatever has arrived, so that a reader sees a partial count early and a final one later. Spark's `trigger(processingTime="1 minute")` is that clock for the whole query (in append mode a window still comes out only once, at the watermark; counts so far every minute need update mode): "micro-batches will be kicked off at the user-specified intervals", and with no trigger set, a batch starts as soon as the last one is done. The paper names three answers to *how*: **discarding** (each result stands alone, a delta), **accumulating** ("later results become a refinement of previous results", each replaces the last) and **accumulating and retracting** (each new result comes with a retraction of the one before, for a reader that has already added it to something). Spark's output modes, in the next lesson, are its answers to *when* and *how*.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say which of a check-in's times a question is about, and why a count by processing time changes with the pipeline's health.
- Compute a watermark from the largest event time and an allowance, and say whether a check-in is behind it and whether it is dropped.
- Choose an allowance from a distribution of delays, and work out the share lost and the delay every result pays for it.
- Find an operator's watermark as the minimum over its inputs, and say what a silent or a lagging partition does in Flink, with and without idleness, and in Spark.
- Read Spark's micro-batch rule and its one-directional guarantee, and find dropped rows in `numRowsDroppedByWatermark`.

Next: windows of three kinds, the state they hold, and what happens to the data that comes after them.
"#,
    )
}

// Time as text.

/// Seconds after 08:00 as a clock time, "08:04:40".
fn hms(sec: i64) -> String {
    let t = 8 * 3600 + sec;
    format!(
        "{:02}:{:02}:{:02}",
        t.div_euclid(3600).rem_euclid(24),
        t.div_euclid(60).rem_euclid(60),
        t.rem_euclid(60)
    )
}

/// Seconds after 08:00 as hours and minutes, "08:05".
fn hm(sec: i64) -> String {
    let t = 8 * 3600 + sec;
    format!(
        "{:02}:{:02}",
        t.div_euclid(3600).rem_euclid(24),
        t.div_euclid(60).rem_euclid(60)
    )
}

/// Seconds after 08:00 as minutes and seconds, "04:40".
fn mmss(sec: i64) -> String {
    if sec < 0 {
        return "none".to_owned();
    }
    format!("{:02}:{:02}", sec / 60, sec % 60)
}

/// The five-minute window of `sec`, as "08:00–08:05".
fn window_name(start: i64) -> String {
    format!("{}–{}", hm(start), hm(start + WINDOW))
}

/// The end of the five-minute window that holds `sec`.
fn window_end(sec: i64) -> i64 {
    (sec.div_euclid(WINDOW) + 1) * WINDOW
}

// What the figures share.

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

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: i64, max: i64) -> i64 {
    if value.is_nan() {
        return min;
    }
    (value.round() as i64).clamp(min, max)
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

// Event time against processing time.

/// Check-ins in the plane.
const PLANE_N: usize = 400;
/// The half hour they happen in, in seconds.
const PLANE_SPAN: i64 = 1800;
/// The tunnel's share the lesson asks about, in percent.
const PLANE_SHARE: i64 = 5;
/// The longest a tunnel holds a check-in, in seconds.
const PLANE_TUNNEL_MAX: i64 = 720;
/// The most processing time drawn, in seconds.
const PLANE_TOP: i64 = PLANE_SPAN + PLANE_TUNNEL_MAX;

/// One check-in in the plane: when it happened and when it arrived.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    at: i64,
    arrives: i64,
}

/// The half hour of check-ins with `share` percent held in a tunnel, in
/// the order they arrive.
fn plane_points(share: i64) -> Vec<Point> {
    let mut out: Vec<Point> = (0..PLANE_N as u64)
        .map(|i| {
            let at = (mix(i * 3 + 11) % PLANE_SPAN as u64) as i64;
            let tunnel = (mix(i * 5 + 7) % 100) < share as u64;
            let delay = if tunnel {
                60 + (mix(i ^ 0x7777) % 661) as i64
            } else {
                2 + (mix(i * 13 + 1) % 39) as i64
            };
            Point {
                at,
                arrives: at + delay,
            }
        })
        .collect();
    out.sort_by_key(|p| (p.arrives, p.at));
    out
}

/// What one setting of the plane gives.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PlaneRun {
    points: Vec<Point>,
    /// Whether each point arrived at or behind the watermark.
    behind: Vec<bool>,
    /// The watermark after each point.
    marks: Vec<i64>,
    late: usize,
    /// Seconds after 08:10 that the window 08:05 to 08:10 closes.
    wait: Option<i64>,
}

/// The plane: check-ins on event time against processing time, and the
/// watermark through them.
#[derive(Clone, Debug)]
pub struct Plane {
    share: i64,
    /// The allowance in seconds, a multiple of 30.
    allowance: i64,
}

impl Plane {
    /// `share` (percent in a tunnel) and `allowance` (minutes).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            share: stop(spec.number("share", PLANE_SHARE as f64), 0, 20),
            allowance: stop(spec.number("allowance", 0.5) * 2.0, 0, 24) * 30,
        }
    }

    fn run(share: i64, allowance: i64) -> PlaneRun {
        let points = plane_points(share);
        let mut max: Option<i64> = None;
        let mut behind = Vec::with_capacity(points.len());
        let mut marks = Vec::with_capacity(points.len());
        let mut wait = None;
        for p in &points {
            behind.push(max.is_some_and(|m| p.at <= m - allowance));
            let m = max.map_or(p.at, |m| m.max(p.at));
            max = Some(m);
            let mark = m - allowance;
            if wait.is_none() && mark >= 600 {
                wait = Some(p.arrives - 600);
            }
            marks.push(mark);
        }
        let late = behind.iter().filter(|b| **b).count();
        PlaneRun {
            points,
            behind,
            marks,
            late,
            wait,
        }
    }

    /// The smallest allowance, in seconds, at which 1% or fewer are late.
    fn smallest(share: i64) -> i64 {
        (0..=24)
            .map(|k| k * 30)
            .find(|a| Self::run(share, *a).late * 100 <= PLANE_N)
            .unwrap_or(720)
    }

    fn now(&self) -> PlaneRun {
        Self::run(self.share, self.allowance)
    }
}

/// The plane's drawing area.
const PX0: f64 = 44.0;
const PX1: f64 = 390.0;
const PY0: f64 = 262.0;
const PY1: f64 = 34.0;

fn px(e: i64) -> f64 {
    let e = e.clamp(0, PLANE_SPAN) as f64;
    PX0 + e / PLANE_SPAN as f64 * (PX1 - PX0)
}

fn py(p: i64) -> f64 {
    PY0 - p.clamp(0, PLANE_TOP) as f64 / PLANE_TOP as f64 * (PY0 - PY1)
}

impl Figure for Plane {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let run = self.now();
        let mut svg = Svg::new();
        svg.text(
            (PX0, 13.0),
            "lf-small lf-muted",
            "processing time (arrival) ↑",
        );
        svg.circle((262.0, 9.0), 3.0, "lf-c1");
        svg.text((268.0, 13.0), "lf-small", "on time");
        svg.circle((320.0, 9.0), 3.0, "lf-fill-bad");
        svg.text((326.0, 13.0), "lf-small", "late");
        svg.line((PX0, PY0), (PX1, PY0), "lf-line");
        svg.line((PX0, PY0), (PX0, PY1), "lf-line");
        for m in [0, 10, 20, 30] {
            let x = px(m * 60);
            svg.line((x, PY0), (x, PY0 + 4.0), "lf-line");
            svg.text((x.min(383.0), PY0 + 16.0), "lf-mid lf-small", &hm(m * 60));
        }
        for m in [0, 10, 20, 30, 40] {
            let y = py(m * 60);
            svg.line((PX0 - 4.0, y), (PX0, y), "lf-line");
            svg.text((PX0 - 6.0, y + 4.0), "lf-end lf-small", &hm(m * 60));
        }
        svg.text(
            (PX1, PY0 + 34.0),
            "lf-end lf-small lf-muted",
            "event time (when the card touched) →",
        );
        svg.line(
            (px(0), py(0)),
            (px(PLANE_SPAN), py(PLANE_SPAN)),
            "lf-rule lf-dash",
        );
        for (p, late) in run.points.iter().zip(&run.behind) {
            let class = if *late { "lf-fill-bad" } else { "lf-c1" };
            let r = if *late { 2.6 } else { 1.8 };
            svg.circle((px(p.at), py(p.arrives)), r, class);
        }
        let mut d = String::new();
        for (i, (p, mark)) in run.points.iter().zip(&run.marks).enumerate() {
            let (x, y) = (px(*mark), py(p.arrives));
            if i == 0 {
                d.push_str(&format!("M{x:.1} {y:.1}"));
            } else {
                d.push_str(&format!(" V{y:.1} H{x:.1}"));
            }
        }
        d.push_str(&format!(" V{PY1:.1}"));
        svg.path(&d, "lf-none lf-accent-line");
        svg.text(
            (PX0 + 6.0, PY1 + 12.0),
            "lf-small lf-bold",
            &format!(
                "allowance {} min: {} late",
                tidy(self.allowance as f64 / 60.0, 1),
                run.late
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "share",
                "Held in a tunnel",
                (0.0, 20.0, 1.0),
                self.share as f64,
                format!("{}%", self.share),
            ),
            slider(
                "allowance",
                "Allowance",
                (0.0, 12.0, 0.5),
                self.allowance as f64 / 60.0,
                format!("{} min", tidy(self.allowance as f64 / 60.0, 1)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("share") {
            self.share = stop(v, 0, 20);
        }
        if let Some(v) = action.set("allowance") {
            self.allowance = stop(v * 2.0, 0, 24) * 30;
        }
    }

    fn readout(&self) -> String {
        let run = self.now();
        let wait = run.wait.map_or_else(
            || "the window 08:05 to 08:10 does not close in this half hour".to_owned(),
            |w| {
                format!(
                    "the window 08:05 to 08:10 closes {} minutes after its end",
                    tidy(w as f64 / 60.0, 1)
                )
            },
        );
        format!(
            "With {}% of check-ins held in a tunnel and an allowance of {} minutes, {} of {PLANE_N} check-ins ({}%) arrive behind the watermark, and {wait}.",
            self.share,
            tidy(self.allowance as f64 / 60.0, 1),
            run.late,
            tidy(run.late as f64 * 100.0 / PLANE_N as f64, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.now();
        all_wanted(goal, |key, want| match key {
            "share" => is(want, self.share as f64),
            "late_pct_max" => at_most(want, run.late as f64 * 100.0 / PLANE_N as f64),
            "allowance_max" => at_most(want, self.allowance as f64 / 60.0),
            _ => false,
        })
    }
}

// Check-ins one at a time into windows.

/// The check-ins of the step figure, in the order they arrive, as
/// seconds after 08:00.
const STEP_TIMES: [i64; 14] = [
    40, 130, 270, 230, 380, 240, 450, 295, 490, 340, 750, 590, 660, 620,
];
/// The allowance the lesson asks about, in seconds.
const STEP_ALLOWANCE: i64 = 120;
/// The windows drawn: their starts.
const STEP_WINDOWS: [i64; 3] = [0, 300, 600];

/// What happened to one check-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fate {
    /// The watermark when it arrived, if any check-in came before.
    mark: Option<i64>,
    /// At or behind that watermark.
    behind: bool,
    /// Counted in its window (not dropped).
    counted: bool,
}

/// The fate of each of `times` in turn, under `allowance`.
fn fates(times: &[i64], allowance: i64) -> Vec<Fate> {
    let mut max: Option<i64> = None;
    times
        .iter()
        .map(|t| {
            let mark = max.map(|m| m - allowance);
            let fate = Fate {
                mark,
                behind: mark.is_some_and(|m| *t <= m),
                counted: mark.is_none_or(|m| window_end(*t) > m),
            };
            max = Some(max.map_or(*t, |m| m.max(*t)));
            fate
        })
        .collect()
}

/// Check-ins arriving one at a time, with the learner predicting each.
#[derive(Clone, Debug)]
pub struct Stepper {
    allowance: i64,
    /// Check-ins arrived so far.
    next: usize,
    streak: usize,
    best: usize,
    /// Drops predicted right.
    caught: usize,
    said: Option<(bool, bool)>,
}

impl Stepper {
    /// `allowance` in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        let allowance = stop(spec.number("allowance", 2.0) * 2.0, 0, 12) * 30;
        Self {
            allowance,
            next: 0,
            streak: 0,
            best: 0,
            caught: 0,
            said: None,
        }
    }

    fn restart(&mut self) {
        self.next = 0;
        self.streak = 0;
        self.best = 0;
        self.caught = 0;
        self.said = None;
    }

    fn fates(&self) -> Vec<Fate> {
        fates(&STEP_TIMES, self.allowance)
    }

    /// The largest event time and the watermark after the arrived ones.
    fn marks(&self) -> (Option<i64>, Option<i64>) {
        let max = STEP_TIMES[..self.next].iter().copied().max();
        (max, max.map(|m| m - self.allowance))
    }

    /// Each window's count so far, and whether it is closed.
    fn windows(&self) -> Vec<(usize, usize, bool)> {
        let fates = self.fates();
        let (_, mark) = self.marks();
        STEP_WINDOWS
            .iter()
            .map(|start| {
                let mine = |i: &usize| window_end(STEP_TIMES[*i]) == start + WINDOW;
                let counted = (0..self.next)
                    .filter(|i| mine(i) && fates[*i].counted)
                    .count();
                let dropped = (0..self.next)
                    .filter(|i| mine(i) && !fates[*i].counted)
                    .count();
                let closed = mark.is_some_and(|m| start + WINDOW <= m);
                (counted, dropped, closed)
            })
            .collect()
    }

    fn predict(&mut self, counted: bool) {
        if self.next >= STEP_TIMES.len() {
            return;
        }
        let fate = self.fates()[self.next];
        let right = fate.counted == counted;
        if right {
            self.streak += 1;
            self.best = self.best.max(self.streak);
            if !counted {
                self.caught += 1;
            }
        } else {
            self.streak = 0;
        }
        self.said = Some((counted, right));
        self.next += 1;
    }

    /// The last check-in in words, two lines.
    fn last_words(&self) -> (String, String) {
        let Some((said, right)) = self.said else {
            return (
                "Press a prediction for the next check-in.".to_owned(),
                String::new(),
            );
        };
        let i = self.next - 1;
        let t = STEP_TIMES[i];
        let fate = self.fates()[i];
        let mark = fate.mark.map_or_else(|| "none yet".to_owned(), hms);
        let first = if fate.behind {
            format!("{}: behind the watermark {mark}", hms(t))
        } else {
            format!("{}: not behind the watermark {mark}", hms(t))
        };
        let open = if fate.counted { "open" } else { "closed" };
        let what = if fate.counted { "counted" } else { "dropped" };
        let you = if said { "counted" } else { "dropped" };
        let verdict = if right { "right" } else { "wrong" };
        (
            first,
            format!("window {open}, so {what}; you said {you}: {verdict}"),
        )
    }
}

const SX0: f64 = 30.0;
const SX1: f64 = 390.0;
const S_AXIS: f64 = 96.0;

fn sx(t: i64) -> f64 {
    SX0 + t.clamp(0, 900) as f64 / 900.0 * (SX1 - SX0)
}

impl Figure for Stepper {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let fates = self.fates();
        let (max, mark) = self.marks();
        let head = match STEP_TIMES.get(self.next) {
            Some(t) => format!(
                "allowance {} min · next: {} (window {})",
                tidy(self.allowance as f64 / 60.0, 1),
                hms(*t),
                window_name(window_end(*t) - WINDOW)
            ),
            None => format!(
                "allowance {} min · all {} check-ins have arrived",
                tidy(self.allowance as f64 / 60.0, 1),
                STEP_TIMES.len()
            ),
        };
        svg.text((10.0, 14.0), "lf-small lf-bold", &head);
        svg.line((SX0, S_AXIS), (SX1, S_AXIS), "lf-line");
        for start in [0, 300, 600, 900] {
            let x = sx(start);
            svg.line((x, S_AXIS - 4.0), (x, S_AXIS + 4.0), "lf-line");
            svg.text((x.min(383.0), S_AXIS + 17.0), "lf-mid lf-small", &hm(start));
        }
        if let Some(t) = STEP_TIMES.get(self.next) {
            svg.circle((sx(*t), 32.0), 4.0, "lf-box lf-chosen");
            svg.text((sx(*t) + 7.0, 36.0), "lf-small lf-muted", "next");
        }
        for (i, t) in STEP_TIMES[..self.next].iter().enumerate() {
            let f = fates[i];
            let class = if !f.counted {
                "lf-fill-bad"
            } else if f.behind {
                "lf-fill-warn"
            } else {
                "lf-c1"
            };
            let y = 54.0 + (i % 3) as f64 * 12.0;
            svg.circle((sx(*t), y), 4.0, class);
        }
        if let Some(m) = max {
            svg.line((sx(m), 44.0), (sx(m), S_AXIS), "lf-line lf-dash");
        }
        if let Some(w) = mark
            && w >= 0
        {
            svg.line((sx(w), 44.0), (sx(w), S_AXIS + 4.0), "lf-accent-line");
        }
        svg.text(
            (10.0, 136.0),
            "lf-small",
            &format!(
                "largest event time (dashed): {}",
                max.map_or_else(|| "none yet".to_owned(), hms)
            ),
        );
        svg.text(
            (10.0, 152.0),
            "lf-small lf-accent",
            &format!(
                "watermark (line): {}",
                mark.map_or_else(|| "none yet".to_owned(), hms)
            ),
        );
        for (k, (counted, dropped, closed)) in self.windows().into_iter().enumerate() {
            let x = 10.0 + k as f64 * 128.0;
            let class = if closed { "lf-fill-good" } else { "lf-box" };
            svg.rect((x, 164.0, 122.0, 54.0), 4.0, class);
            svg.text(
                (x + 61.0, 180.0),
                "lf-mid lf-small lf-bold",
                &window_name(STEP_WINDOWS[k]),
            );
            let state = if closed {
                format!("closed: {counted} out")
            } else {
                format!("open: {counted} so far")
            };
            svg.text((x + 61.0, 196.0), "lf-mid lf-small", &state);
            if dropped > 0 {
                svg.text(
                    (x + 61.0, 212.0),
                    "lf-mid lf-small lf-bad",
                    &format!("{dropped} dropped"),
                );
            }
        }
        let (first, second) = self.last_words();
        svg.text((10.0, 240.0), "lf-small", &first);
        svg.text((10.0, 256.0), "lf-small", &second);
        svg.text(
            (10.0, 286.0),
            "lf-small lf-muted",
            &format!(
                "right in a row: {} (best {}) · drops called: {}",
                self.streak, self.best, self.caught
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let more = self.next < STEP_TIMES.len();
        vec![
            button("counted", "It will be counted", more),
            button("dropped", "It will be dropped", more),
            slider(
                "allowance",
                "Allowance",
                (0.0, 6.0, 0.5),
                self.allowance as f64 / 60.0,
                format!("{} min", tidy(self.allowance as f64 / 60.0, 1)),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("allowance") {
            let a = stop(v * 2.0, 0, 12) * 30;
            if a != self.allowance {
                self.allowance = a;
                self.restart();
            }
        }
        match action.pressed() {
            Some("counted") => self.predict(true),
            Some("dropped") => self.predict(false),
            Some("reset") => self.restart(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (max, mark) = self.marks();
        let closed: Vec<String> = self
            .windows()
            .iter()
            .enumerate()
            .filter(|(_, w)| w.2)
            .map(|(k, w)| format!("{} with {}", window_name(STEP_WINDOWS[k]), w.0))
            .collect();
        let closed = if closed.is_empty() {
            "no window is closed".to_owned()
        } else {
            format!("closed: {}", closed.join(", "))
        };
        format!(
            "{} of {} check-ins have arrived; the largest event time is {} and the watermark {}; {closed}; you have {} right in a row and have called {}.",
            self.next,
            STEP_TIMES.len(),
            max.map_or_else(|| "none yet".to_owned(), hms),
            mark.map_or_else(|| "none yet".to_owned(), hms),
            self.streak,
            counted(self.caught, "drop", "drops")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "streak_min" => at_least(want, self.best as f64),
            "caught_min" => at_least(want, self.caught as f64),
            "allowance" => is(want, self.allowance as f64 / 60.0),
            _ => false,
        })
    }
}

// Several partitions and the minimum.

/// What partition 2 does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Working,
    Silent,
    Behind,
}

impl Mode {
    const NAMES: [&'static str; 3] = ["working", "silent", "behind"];

    fn index(self) -> usize {
        match self {
            Self::Working => 0,
            Self::Silent => 1,
            Self::Behind => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::Working,
            1 => Self::Silent,
            _ => Self::Behind,
        }
    }
}

/// The allowance of each partition and of Spark's stream, in seconds.
const MIN_ALLOWANCE: i64 = 60;
/// The idle timeout, in seconds.
const IDLE_AFTER: i64 = 60;
/// How far behind a lagging partition reads, in seconds.
const BEHIND_BY: i64 = 480;
/// Minutes run before the figure is shown: working, then in its mode.
const WARM_WORKING: usize = 6;
const WARM_MODE: usize = 6;

/// One engine's watermark and what it dropped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Engine {
    mark: Option<i64>,
    moved: bool,
    dropped: usize,
}

impl Engine {
    fn take(&mut self, times: &[i64]) {
        for t in times {
            if self.mark.is_some_and(|m| window_end(*t) <= m) {
                self.dropped += 1;
            }
        }
    }

    fn advance(&mut self, to: Option<i64>) {
        let before = self.mark;
        if let Some(to) = to {
            self.mark = Some(before.map_or(to, |b| b.max(to)));
        }
        self.moved = self.mark != before && before.is_some();
    }
}

/// Three partitions, each with its own watermark, and an operator that
/// combines them.
#[derive(Clone, Debug)]
pub struct Minimum {
    /// Processing time, in seconds after 08:00.
    now: i64,
    p2: Mode,
    idleness: bool,
    spark: bool,
    maxes: [Option<i64>; 3],
    last_seen: [i64; 3],
    flink: Engine,
    sparks: Engine,
}

impl Minimum {
    /// `p2` (working, silent or behind), `idle` (the timeout on), `engine`
    /// (flink or spark).
    pub fn new(spec: &FigureSpec) -> Self {
        let mode = match spec.text("p2", "silent") {
            "working" => Mode::Working,
            "behind" => Mode::Behind,
            _ => Mode::Silent,
        };
        let mut m = Self {
            now: 0,
            p2: Mode::Working,
            idleness: spec.flag("idle"),
            spark: spec.text("engine", "flink") == "spark",
            maxes: [None; 3],
            last_seen: [0; 3],
            flink: Engine::default(),
            sparks: Engine::default(),
        };
        if mode != Mode::Behind {
            for _ in 0..WARM_WORKING {
                m.step();
            }
        }
        m.p2 = mode;
        let rest = if mode == Mode::Behind {
            WARM_WORKING + WARM_MODE
        } else {
            WARM_MODE
        };
        for _ in 0..rest {
            m.step();
        }
        m
    }

    /// The check-ins partition `p` delivers in the minute ending at `t`.
    fn delivered(&self, p: usize, t: i64) -> Vec<i64> {
        let mode = if p == 2 { self.p2 } else { Mode::Working };
        let back = match mode {
            Mode::Working => 30,
            Mode::Behind => 30 + BEHIND_BY,
            Mode::Silent => return Vec::new(),
        };
        // A partition that falls behind resumes after what it has read.
        let read = self.maxes[p].unwrap_or(i64::MIN);
        (0..6)
            .map(|k| t - back - 10 * k)
            .filter(|e| *e > read)
            .collect()
    }

    fn idle(&self, p: usize) -> bool {
        self.idleness && self.now - self.last_seen[p] >= IDLE_AFTER
    }

    /// Each partition's watermark.
    fn part_mark(&self, p: usize) -> Option<i64> {
        self.maxes[p].map(|m| m - MIN_ALLOWANCE)
    }

    fn step(&mut self) {
        let t = self.now + 60;
        let mut all = Vec::new();
        for p in 0..3 {
            let got = self.delivered(p, t);
            if let Some(m) = got.iter().copied().max() {
                self.maxes[p] = Some(self.maxes[p].map_or(m, |x| x.max(m)));
                self.last_seen[p] = t;
            }
            all.extend(got);
        }
        self.flink.take(&all);
        self.sparks.take(&all);
        self.now = t;
        let active: Vec<i64> = (0..3)
            .filter(|p| !self.idle(*p))
            .filter_map(|p| self.part_mark(p))
            .collect();
        let flink_to = if active.len() == (0..3).filter(|p| !self.idle(*p)).count() {
            active.iter().copied().min()
        } else {
            None
        };
        self.flink.advance(flink_to);
        let spark_to = self.maxes.iter().flatten().max().map(|m| m - MIN_ALLOWANCE);
        self.sparks.advance(spark_to);
    }

    fn engine(&self) -> &Engine {
        if self.spark {
            &self.sparks
        } else {
            &self.flink
        }
    }

    fn engine_name(&self) -> &'static str {
        if self.spark { "spark" } else { "flink" }
    }

    /// The end of the last closed window, and how long the oldest open one
    /// has waited past its end.
    fn windows(&self) -> (Option<i64>, i64) {
        let mark = self.engine().mark;
        let closed = mark.map(|m| m.div_euclid(WINDOW) * WINDOW);
        let oldest_open_end = closed.map_or(WINDOW, |c| c + WINDOW);
        (closed, self.now - oldest_open_end)
    }

    /// Partition 2's state in words.
    fn p2_words(&self) -> String {
        match self.p2 {
            Mode::Working => "working".to_owned(),
            Mode::Behind => "8 min behind".to_owned(),
            Mode::Silent => {
                let quiet = (self.now - self.last_seen[2]) / 60;
                let idle = if self.idle(2) && !self.spark {
                    ", idle: left out"
                } else {
                    ""
                };
                format!("silent for {quiet} min{idle}")
            }
        }
    }
}

const MX0: f64 = 50.0;
const MX1: f64 = 300.0;

impl Minimum {
    fn mx(&self, t: i64) -> f64 {
        let lo = self.now - 1200;
        MX0 + (t - lo).clamp(0, 1200) as f64 / 1200.0 * (MX1 - MX0)
    }
}

impl Figure for Minimum {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let rule = if self.spark {
            "Spark: largest of all, less 1 min"
        } else {
            "Flink: minimum over partitions"
        };
        svg.text(
            (10.0, 14.0),
            "lf-small",
            &format!("processing time {} · {rule}", hm(self.now)),
        );
        for p in 0..3 {
            let y = 30.0 + p as f64 * 38.0;
            svg.text((10.0, y + 10.0), "lf-small lf-bold", &format!("p{p}"));
            let mark = self.part_mark(p);
            let left_out = p == 2 && !self.spark && self.idle(2);
            let class = if left_out { "lf-soft" } else { "lf-c1" };
            let end = mark.map_or(MX0, |m| self.mx(m));
            svg.rect((MX0, y, (end - MX0).max(2.0), 12.0), 2.0, class);
            svg.text(
                (392.0, y + 10.0),
                "lf-end lf-small lf-mono",
                &mark.map_or_else(|| "none".to_owned(), hms),
            );
            let words = if p == 2 {
                self.p2_words()
            } else {
                "working: 6 check-ins a minute".to_owned()
            };
            svg.text((MX0, y + 26.0), "lf-small lf-muted", &words);
        }
        let y = 148.0;
        let mark = self.engine().mark;
        svg.text((10.0, y + 10.0), "lf-small lf-bold", "job");
        let end = mark.map_or(MX0, |m| self.mx(m));
        svg.rect((MX0, y, (end - MX0).max(2.0), 12.0), 2.0, "lf-on");
        svg.text(
            (392.0, y + 10.0),
            "lf-end lf-small lf-mono lf-bold",
            &mark.map_or_else(|| "none".to_owned(), hms),
        );
        let moved = if self.engine().moved {
            "moved in the last minute"
        } else {
            "did not move in the last minute"
        };
        svg.text(
            (MX0, y + 26.0),
            "lf-small",
            &format!("the job's watermark {moved}"),
        );
        let lo = self.now - 1200;
        let first = (lo.div_euclid(WINDOW) + 1) * WINDOW;
        let (closed, waited) = self.windows();
        let mut start = first;
        while start + WINDOW <= self.now {
            let (x0, x1) = (self.mx(start), self.mx(start + WINDOW));
            let shut = closed.is_some_and(|c| start + WINDOW <= c);
            let class = if shut { "lf-fill-good" } else { "lf-box" };
            svg.rect((x0 + 1.0, 194.0, x1 - x0 - 2.0, 22.0), 3.0, class);
            svg.text(((x0 + x1) / 2.0, 209.0), "lf-mid lf-small", &hm(start));
            start += WINDOW;
        }
        svg.text(
            (10.0, 188.0),
            "lf-small lf-muted",
            "five-minute windows, by start; green: closed",
        );
        svg.text(
            (10.0, 238.0),
            "lf-small",
            &format!(
                "closed up to {}; the oldest open window has waited {} min",
                closed.map_or_else(|| "none".to_owned(), hm),
                waited / 60
            ),
        );
        svg.text(
            (10.0, 258.0),
            "lf-small",
            &format!(
                "dropped so far: Flink {}, Spark {}",
                self.flink.dropped, self.sparks.dropped
            ),
        );
        svg.text(
            (10.0, 278.0),
            "lf-small lf-muted",
            &format!(
                "idle timeout {} · bars end at each watermark, last 20 min",
                if self.idleness { "1 min" } else { "off" }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "p2",
                "Partition 2",
                &["Working", "Silent", "8 min behind"],
                self.p2.index(),
            ),
            toggle("idle", "Idle timeout, 1 minute", self.idleness),
            pick(
                "engine",
                "Engine",
                &["Flink", "Spark"],
                usize::from(self.spark),
            ),
            button("step", "1 minute on", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("p2") {
            self.p2 = Mode::from_index(i);
        }
        if let Some(i) = action.picked("engine") {
            self.spark = i == 1;
        }
        match action.pressed() {
            Some("idle") => self.idleness = !self.idleness,
            Some("step") => self.step(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (closed, waited) = self.windows();
        let mark = self.engine().mark;
        format!(
            "At {} with {} and partition 2 {}, the job's watermark is {} and {} in the last minute; windows are closed up to {} and the oldest open one has waited {} minutes past its end; {} dropped so far.",
            hm(self.now),
            if self.spark { "Spark" } else { "Flink" },
            self.p2_words(),
            mark.map_or_else(|| "none".to_owned(), hms),
            if self.engine().moved {
                "it moved"
            } else {
                "it did not move"
            },
            closed.map_or_else(|| "none".to_owned(), hm),
            waited / 60,
            counted(self.engine().dropped, "check-in was", "check-ins were")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p2" => want == Mode::NAMES[self.p2.index()],
            "engine" => want == self.engine_name(),
            "moving" => is(want, f64::from(u8::from(self.engine().moved))),
            "idle" => is(want, f64::from(u8::from(self.idleness))),
            "dropped_min" => at_least(want, self.engine().dropped as f64),
            _ => false,
        })
    }
}

// Spark's micro-batches.

/// The check-ins of each batch, seconds after 08:00, without the tunnel's.
const BATCH_TIMES: [&[i64]; 5] = [
    &[60, 150, 240],
    &[310, 360, 440],
    &[510, 550, 700],
    &[720, 810, 890],
    &[960, 1030],
];
/// The tunnel's check-in, 08:04:40.
const TUNNEL: i64 = 280;

/// One batch as the query runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct BatchRow {
    times: Vec<i64>,
    /// The watermark it drops rows by (the previous batch's).
    drops_by: Option<i64>,
    /// The watermark it closes windows by (its own).
    closes_by: Option<i64>,
    /// Whether each check-in was counted.
    counted: Vec<bool>,
    /// Windows written out in this batch: start and count.
    out: Vec<(i64, usize)>,
}

/// A query over five micro-batches, with the tunnel's check-in in one.
#[derive(Clone, Debug)]
pub struct Batches {
    /// The batch (0 to 4) the tunnel's check-in arrives in.
    tunnel: usize,
    /// `withWatermark`'s delay, in seconds.
    delay: i64,
}

impl Batches {
    /// `batch` (1 to 5) for the tunnel's check-in, `delay` in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            tunnel: (stop(spec.number("batch", 2.0), 1, 5) - 1) as usize,
            delay: stop(spec.number("delay", 3.0) * 2.0, 0, 20) * 30,
        }
    }

    /// The batches with the tunnel's check-in in batch `tunnel`.
    fn with_tunnel(tunnel: usize) -> Vec<Vec<i64>> {
        BATCH_TIMES
            .iter()
            .enumerate()
            .map(|(k, b)| {
                let mut v = b.to_vec();
                if k == tunnel {
                    v.push(TUNNEL);
                }
                v
            })
            .collect()
    }

    /// Each batch's eviction watermark: from the batches before it.
    fn eviction(batches: &[Vec<i64>], delay: i64) -> Vec<Option<i64>> {
        let mut out = Vec::with_capacity(batches.len());
        let mut mark: Option<i64> = None;
        let mut max: Option<i64> = None;
        for b in batches {
            out.push(mark);
            if let Some(m) = b.iter().copied().max() {
                max = Some(max.map_or(m, |x| x.max(m)));
            }
            if let Some(m) = max {
                let to = m - delay;
                mark = Some(mark.map_or(to, |w| w.max(to)));
            }
        }
        out
    }

    fn rows(&self) -> Vec<BatchRow> {
        let batches = Self::with_tunnel(self.tunnel);
        let evict = Self::eviction(&batches, self.delay);
        let mut counts: Vec<(i64, usize)> = Vec::new();
        let mut written: Vec<i64> = Vec::new();
        let mut rows = Vec::new();
        for (k, times) in batches.into_iter().enumerate() {
            let drops_by = if k == 0 { None } else { evict[k - 1] };
            let closes_by = evict[k];
            let counted: Vec<bool> = times
                .iter()
                .map(|t| drops_by.is_none_or(|m| window_end(*t) > m))
                .collect();
            for (t, c) in times.iter().zip(&counted) {
                if *c {
                    let start = window_end(*t) - WINDOW;
                    match counts.iter_mut().find(|(s, _)| *s == start) {
                        Some(entry) => entry.1 += 1,
                        None => counts.push((start, 1)),
                    }
                }
            }
            let mut out = Vec::new();
            if let Some(m) = closes_by {
                for (start, n) in &counts {
                    if start + WINDOW <= m && !written.contains(start) {
                        written.push(*start);
                        out.push((*start, *n));
                    }
                }
            }
            out.sort_unstable();
            rows.push(BatchRow {
                times,
                drops_by,
                closes_by,
                counted,
                out,
            });
        }
        rows
    }

    /// The largest event time up to and including the tunnel's batch.
    fn max_at_tunnel(&self) -> i64 {
        Self::with_tunnel(self.tunnel)[..=self.tunnel]
            .iter()
            .flatten()
            .copied()
            .max()
            .unwrap_or(TUNNEL)
    }

    /// Seconds the tunnel's check-in is behind that largest event time.
    fn tunnel_behind(&self) -> i64 {
        self.max_at_tunnel() - TUNNEL
    }

    /// Whether it is later than the allowance by the rule.
    fn late_by_rule(&self) -> bool {
        self.tunnel_behind() > self.delay
    }

    fn tunnel_counted(&self) -> bool {
        let row = &self.rows()[self.tunnel];
        let at = row.times.iter().position(|t| *t == TUNNEL).unwrap_or(0);
        row.counted[at]
    }
}

impl Figure for Batches {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let head = "lf-small lf-muted";
        svg.text((10.0, 16.0), head, "batch");
        svg.text((54.0, 16.0), head, "check-ins");
        svg.text((262.0, 16.0), "lf-mid lf-small lf-muted", "drops ≤");
        svg.text((314.0, 16.0), "lf-mid lf-small lf-muted", "closes ≤");
        svg.text((346.0, 16.0), head, "writes");
        for (k, row) in self.rows().iter().enumerate() {
            let y = 28.0 + k as f64 * 44.0;
            svg.text((10.0, y + 13.0), "lf-small lf-bold", &format!("{}", k + 1));
            for (i, (t, c)) in row.times.iter().zip(&row.counted).enumerate() {
                let x = 54.0 + i as f64 * 42.0;
                let tunnel = *t == TUNNEL;
                let class = match (c, tunnel) {
                    (false, _) => "lf-fill-bad",
                    (true, true) => "lf-fill-warn lf-chosen",
                    (true, false) => "lf-c1",
                };
                svg.rect((x, y, 38.0, 18.0), 3.0, class);
                svg.text((x + 19.0, y + 13.0), "lf-mid lf-small lf-mono", &mmss(*t));
                if tunnel {
                    let fate = if *c { "counted" } else { "dropped" };
                    svg.text(
                        (54.0, y + 33.0),
                        "lf-small",
                        &format!(
                            "tunnel, {} behind the largest: {fate}",
                            mmss(self.tunnel_behind())
                        ),
                    );
                }
            }
            svg.text(
                (262.0, y + 13.0),
                "lf-mid lf-small lf-mono",
                &row.drops_by.map_or_else(|| "none".to_owned(), mmss),
            );
            svg.text(
                (314.0, y + 13.0),
                "lf-mid lf-small lf-mono",
                &row.closes_by.map_or_else(|| "none".to_owned(), mmss),
            );
            for (j, (start, n)) in row.out.iter().enumerate() {
                svg.text(
                    (346.0, y + 13.0 + j as f64 * 14.0),
                    "lf-small",
                    &format!("{:02}–{:02}: {n}", start / 60, (start + WINDOW) / 60),
                );
            }
        }
        svg.text(
            (10.0, 256.0),
            "lf-small",
            &format!(
                "withWatermark delay {} min · windows of 5 min, append mode",
                tidy(self.delay as f64 / 60.0, 1)
            ),
        );
        let verdict = match (self.late_by_rule(), self.tunnel_counted()) {
            (true, true) => "later than the delay, and counted",
            (true, false) => "later than the delay, and dropped",
            (false, true) => "within the delay, and counted",
            (false, false) => "within the delay, and dropped",
        };
        svg.text(
            (10.0, 276.0),
            "lf-small lf-bold",
            &format!(
                "tunnel check-in 04:40 in batch {}: {verdict}",
                self.tunnel + 1
            ),
        );
        svg.text(
            (10.0, 296.0),
            "lf-small lf-muted",
            "red: dropped · amber edge: the tunnel's check-in",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "batch",
                "Tunnel check-in arrives in batch",
                &["1", "2", "3", "4", "5"],
                self.tunnel,
            ),
            slider(
                "delay",
                "withWatermark delay",
                (0.0, 10.0, 0.5),
                self.delay as f64 / 60.0,
                format!("{} min", tidy(self.delay as f64 / 60.0, 1)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("batch") {
            self.tunnel = i.min(4);
        }
        if let Some(v) = action.set("delay") {
            self.delay = stop(v * 2.0, 0, 20) * 30;
        }
    }

    fn readout(&self) -> String {
        let row = &self.rows()[self.tunnel];
        format!(
            "With a delay of {} minutes, the tunnel's check-in at 08:04:40 arrives in batch {}, {} behind the largest event time, which is {} the delay; that batch drops rows whose window ends at or before {}, so it is {}.",
            tidy(self.delay as f64 / 60.0, 1),
            self.tunnel + 1,
            mmss(self.tunnel_behind()),
            if self.late_by_rule() {
                "more than"
            } else {
                "within"
            },
            row.drops_by
                .map_or_else(|| "no time at all".to_owned(), hms),
            if self.tunnel_counted() {
                "counted"
            } else {
                "dropped"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "late_rule" => is(want, f64::from(u8::from(self.late_by_rule()))),
            "counted" => is(want, f64::from(u8::from(self.tunnel_counted()))),
            "batch" => is(want, (self.tunnel + 1) as f64),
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
        let id = format!("streaming.time.{key}");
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
        let lesson = time();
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
    fn the_hand_calculations() {
        let lesson = time();
        let Answer::Word { accepted } = &question(&lesson, "watermark").answer else {
            panic!("watermark is a word");
        };
        assert_eq!(accepted[0], "08:07:40");
        assert_eq!(accepted[1], "8:07:40");
        assert_eq!(HAND_MAX - HAND_ALLOWANCE - HAND_EVENT, 70);
        let text = words(&lesson);
        assert!(text.contains("08:17:40 − 10 minutes = 08:07:40"));
        assert!(text.contains("is 70 seconds behind it"));
        assert!(text.contains("the watermark is 08:04:40."));
        // The 08:06:30 check-in's window ends after the watermark.
        assert!(window_end(HAND_EVENT) > HAND_MAX - HAND_ALLOWANCE);
        // The share lost: 0.7% + 0.2% of 1 200 000.
        assert_eq!(lost_per_day(), 10_800);
        assert_eq!(asked(&lesson, "lost"), 10_800.0);
        assert!(text.contains("0.9% of 1 200 000: 10 800"));
        assert!(text.contains("1.2% or 14 400"));
        // The delay of a window's result.
        assert_eq!(asked(&lesson, "delay"), 10.5);
        // The minimum over partitions.
        assert_eq!(open_windows(&MIN_PARTS), 3);
        assert_eq!(asked(&lesson, "minwm"), 3.0);
        assert!(text.contains("The operator's watermark is the minimum, 08:27:00"));
    }

    #[test]
    fn the_plane_counts_what_is_behind() {
        let at_zero = Plane::run(PLANE_SHARE, 0);
        // Late counts fall as the allowance grows, and never rise.
        let mut last = usize::MAX;
        for k in 0..=24 {
            let run = Plane::run(PLANE_SHARE, k * 30);
            assert!(run.late <= last);
            last = run.late;
        }
        assert!(at_zero.late > 4);
        // The watermark never moves back and stays below every arrival.
        let run = Plane::run(PLANE_SHARE, 90);
        assert!(run.marks.windows(2).all(|w| w[0] <= w[1]));
        for (p, m) in run.points.iter().zip(&run.marks) {
            assert!(*m <= p.arrives);
        }
        // A tunnel share of 0 leaves only the seconds of disorder.
        let calm = Plane::smallest(0);
        assert!(calm <= 60, "{calm}");
        let best = Plane::smallest(PLANE_SHARE);
        assert!(best > 30);
        assert!(Plane::run(PLANE_SHARE, best).late * 100 <= PLANE_N);
        assert!(Plane::run(PLANE_SHARE, best - 30).late * 100 > PLANE_N);
        // The wait grows with the allowance.
        let short = Plane::run(PLANE_SHARE, best).wait.unwrap();
        let long = Plane::run(PLANE_SHARE, 720).wait.unwrap();
        assert!(long > short && long >= 720);
        println!(
            "plane: best {best} s, late {} / {}, at zero {}, at 12 min {}, waits {short} and {long}",
            Plane::run(PLANE_SHARE, best).late,
            Plane::run(PLANE_SHARE, best - 30).late,
            at_zero.late,
            Plane::run(PLANE_SHARE, 720).late
        );
    }

    #[test]
    fn the_plane_goal() {
        let lesson = time();
        let (mut f, want) = goal(&lesson, "plane");
        assert!(!f.reached(&want));
        let best = Plane::smallest(PLANE_SHARE);
        f.act(&set("allowance", 12.0));
        assert!(
            !f.reached(&want),
            "the largest allowance is not the smallest"
        );
        f.act(&set("allowance", best as f64 / 60.0 - 0.5));
        assert!(!f.reached(&want));
        f.act(&set("allowance", best as f64 / 60.0));
        assert!(f.reached(&want));
        f.act(&set("share", 0.0));
        assert!(!f.reached(&want), "the share must stay");
        assert!(f.draw().contains("lf-accent-line"));
        assert!(f.draw().contains("event time"));
    }

    #[test]
    fn the_step_fates() {
        let f = fates(&STEP_TIMES, STEP_ALLOWANCE);
        let dropped: Vec<i64> = STEP_TIMES
            .iter()
            .zip(&f)
            .filter(|(_, f)| !f.counted)
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(dropped, vec![295, 590]);
        let behind_counted: Vec<i64> = STEP_TIMES
            .iter()
            .zip(&f)
            .filter(|(_, f)| f.behind && f.counted)
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(behind_counted, vec![240, 340, 620]);
        // 08:04:00 behind 08:04:20 and counted; 08:09:50 is 2:40 behind.
        assert_eq!(f[5].mark, Some(260));
        assert_eq!(STEP_TIMES[10] - STEP_TIMES[11], 160);
        assert_eq!(f[7].mark, Some(330));
        let text = words(&time());
        assert!(text.contains("2 are dropped and 3 more arrive behind"));
        assert!(text.contains("check-in at 08:04:00: behind the watermark of 08:04:20"));
    }

    #[test]
    fn the_step_goal() {
        let lesson = time();
        let (mut f, want) = goal(&lesson, "step");
        assert!(!f.reached(&want));
        // Always saying counted never catches a drop.
        for _ in 0..STEP_TIMES.len() {
            f.act(&press("counted"));
        }
        assert!(!f.reached(&want));
        f.act(&press("reset"));
        let truth = fates(&STEP_TIMES, STEP_ALLOWANCE);
        for fate in truth {
            f.act(&press(if fate.counted { "counted" } else { "dropped" }));
        }
        assert!(f.reached(&want));
        assert!(f.readout().contains("14 of 14 check-ins have arrived"));
        assert!(f.draw().contains("closed: 5 out"));
        // Moving the allowance starts again.
        f.act(&set("allowance", 6.0));
        assert!(!f.reached(&want));
        assert!(f.readout().starts_with("0 of 14"));
    }

    #[test]
    fn the_step_draws_windows() {
        let mut f = Stepper::new(&fig("wm-step"));
        for _ in 0..7 {
            f.act(&press("counted"));
        }
        let w = f.windows();
        assert_eq!(w[0], (5, 0, true));
        assert!(!w[1].2);
        let d = f.draw();
        assert!(d.contains("08:00–08:05"));
        assert!(d.contains("watermark (line): 08:05:30"));
        f.act(&press("dropped"));
        assert_eq!(f.windows()[0], (5, 1, true));
        assert!(f.draw().contains("1 dropped"));
    }

    #[test]
    fn the_minimum_waits_for_the_silent() {
        let f = Minimum::new(&fig("wm-min"));
        assert_eq!(f.now, 720);
        // Flink is stuck where partition 2 went quiet.
        assert!(!f.flink.moved);
        assert_eq!(f.flink.mark, Some(360 - 30 - 60));
        // Spark is not.
        assert!(f.sparks.moved);
        assert_eq!(f.sparks.mark, Some(720 - 30 - 60));
        assert_eq!(f.flink.dropped, 0);
        assert!(f.readout().contains("it did not move"));
    }

    #[test]
    fn the_minimum_goal() {
        let lesson = time();
        let (mut f, want) = goal(&lesson, "unstick");
        assert!(!f.reached(&want));
        f.act(&press("step"));
        assert!(!f.reached(&want));
        f.act(&choose("engine", 1));
        assert!(!f.reached(&want), "Spark moves, but the goal wants Flink");
        f.act(&choose("engine", 0));
        f.act(&press("idle"));
        f.act(&press("step"));
        assert!(f.reached(&want));
        assert!(f.readout().contains("idle: left out"));
    }

    #[test]
    fn behind_waits_in_flink_and_drops_in_spark() {
        let mut f = Minimum::new(&fig("wm-min").set("p2", "behind"));
        for _ in 0..4 {
            f.act(&press("step"));
        }
        assert_eq!(f.flink.dropped, 0);
        assert!(f.sparks.dropped > 0);
        // Flink's watermark sits 8 minutes back.
        assert_eq!(f.flink.mark, Some(f.now - 30 - BEHIND_BY - MIN_ALLOWANCE));
        f.act(&choose("engine", 1));
        assert!(f.reached("engine=spark&dropped_min=1"));
        assert!(f.draw().contains("8 min behind"));
    }

    #[test]
    fn idleness_costs_the_late_partition() {
        for (idle, lost) in [(false, false), (true, true)] {
            let mut f = Minimum::new(&fig("wm-min"));
            if idle {
                f.act(&press("idle"));
            }
            f.act(&choose("p2", 2));
            for _ in 0..6 {
                f.act(&press("step"));
            }
            assert_eq!(f.flink.dropped > 0, lost, "idle {idle}");
        }
    }

    #[test]
    fn the_batches_follow_the_source() {
        let b = Batches::new(&fig("wm-batch"));
        let rows = b.rows();
        let evict: Vec<_> = rows.iter().map(|r| r.closes_by).collect();
        assert_eq!(evict, vec![None, Some(60), Some(260), Some(520), Some(710)]);
        let drops: Vec<_> = rows.iter().map(|r| r.drops_by).collect();
        assert_eq!(drops, vec![None, None, Some(60), Some(260), Some(520)]);
        // The first window is written out in batch 4 with the tunnel's.
        assert_eq!(rows[3].out, vec![(0, 4)]);
        assert_eq!(rows[4].out, vec![(300, 5)]);
        // Batch by batch for the tunnel.
        let fate = |k: usize| {
            let f = Batches {
                tunnel: k,
                delay: 180,
            };
            (f.late_by_rule(), f.tunnel_counted())
        };
        assert_eq!(fate(0), (false, true));
        assert_eq!(fate(1), (false, true));
        assert_eq!(fate(2), (true, true));
        assert_eq!(fate(3), (true, true));
        assert_eq!(fate(4), (true, false));
        let text = words(&time());
        assert!(text.contains("at or before 08:01:00, the watermark computed after batch 1"));
    }

    #[test]
    fn the_batch_goal() {
        let lesson = time();
        let (mut f, want) = goal(&lesson, "batch");
        assert!(!f.reached(&want));
        f.act(&choose("batch", 4));
        assert!(!f.reached(&want), "batch 5 drops it");
        f.act(&choose("batch", 2));
        assert!(f.reached(&want));
        assert!(f.draw().contains("later than the delay, and counted"));
        assert!(f.readout().contains("batch 3, 07:00 behind"));
    }

    #[test]
    fn times_read_right() {
        assert_eq!(hms(0), "08:00:00");
        assert_eq!(hms(280), "08:04:40");
        assert_eq!(hms(-80), "07:58:40");
        assert_eq!(hm(300), "08:05");
        assert_eq!(mmss(700), "11:40");
        assert_eq!(window_end(299), 300);
        assert_eq!(window_end(300), 600);
        assert_eq!(window_name(0), "08:00–08:05");
    }
}
