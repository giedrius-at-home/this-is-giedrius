//! Lesson 5: windows, late data and state.
//!
//! Its figures: one card's touches in an hour, cut into tumbling, sliding
//! or session windows that the learner chooses; the state a windowed
//! count holds for a number of keys, a window, a slide and an allowance,
//! against a memory budget; Spark's micro-batches writing a window's count
//! in append or update mode, with one late check-in placed in a batch the
//! learner picks; and a stream-stream join of check-ins with check-outs,
//! with the rows each side keeps for a time bound and two allowances.
//!
//! Spark's behaviour is from the Structured Streaming programming guide of
//! Spark 4.3.0 (window types, output modes and their sinks, the conditions
//! for cleaning state, stream-stream joins, deduplication, arbitrary
//! state, and the page on `transformWithState`) and from its source at the
//! tag v4.3.0: `MergingSessionsIterator.scala` (a session merges into the
//! one before when its start is at or before that one's end),
//! `StreamingJoinHelper.getStateValueWatermark` (a side's state watermark
//! solved from the join condition with the query's one watermark, less a
//! millisecond for `<=` and `>=`) and `StreamingSymmetricHashJoinHelper`
//! (one eviction watermark for both sides). The lesson before follows the
//! same source on when late rows are dropped and windows closed. Flink's
//! from the documentation of Apache Flink 2.3 (windows: assigners,
//! allowed lateness, side output for late data, late firings, state size
//! considerations). All read on 9 December 2026.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![windows()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "win-assign" => Box::new(Assign::new(spec)),
        "win-state" => Box::new(StateSize::new(spec)),
        "win-late" => Box::new(Late::new(spec)),
        "win-join" => Box::new(Join::new(spec)),
        _ => return None,
    })
}

// The numbers of the lesson's own examples.

/// 08:00 UTC on any day, in seconds after midnight: Spark aligns window
/// starts to multiples of the slide counted from the epoch, and a day is a
/// whole number of minutes.
const EPOCH_0800: i64 = 8 * 3600;

/// The windows question: a check-in, a window size and a slide, seconds.
const HOLD_AT: i64 = 7 * 60 + 30;
const HOLD_SIZE: i64 = 10 * 60;
const HOLD_SLIDE: i64 = 4 * 60;

/// The sessions question: a card's touches, a gap, and a late one.
const SESS_TIMES: [i64; 5] = [0, 4 * 60, 12 * 60, 15 * 60, 27 * 60];
const SESS_GAP: i64 = 5 * 60;
const SESS_LATE: i64 = 8 * 60;

/// The state question: gates counted, a window, a slide and an allowance,
/// in minutes.
const ENT_KEYS: u64 = 4_000;
const ENT_SIZE: i64 = 10;
const ENT_SLIDE: i64 = 1;
const ENT_ALLOWANCE: i64 = 5;

/// The Flink question: the out-of-orderness, the allowed lateness and the
/// check-ins in the order they arrive, all in seconds after 08:00.
const FL_BOUND: i64 = 60;
const FL_LATENESS: i64 = 120;
const FL_TIMES: [i64; 7] = [190, 380, 270, 430, 290, 510, 120];

/// The join question: the guide's impressions and clicks, per second, and
/// its watermark delays and bound, in hours.
const AD_IMPRESSIONS: u64 = 500;
const AD_CLICKS: u64 = 20;
const AD_IMP_DELAY: u64 = 2;
const AD_CLICK_DELAY: u64 = 3;
const AD_BOUND: u64 = 1;

/// Rows a join of the guide's example holds: one watermark for the query,
/// the minimum, so the larger delay; impressions are kept the bound longer.
fn ad_rows() -> u64 {
    let delay = AD_IMP_DELAY.max(AD_CLICK_DELAY);
    AD_IMPRESSIONS * (delay + AD_BOUND) * 3600 + AD_CLICKS * delay * 3600
}

fn windows() -> Lesson {
    let held = windows_holding(HOLD_AT, HOLD_SIZE, HOLD_SLIDE);
    let held_next = windows_holding(HOLD_AT + 60, HOLD_SIZE, HOLD_SLIDE);
    let before = sessions(&SESS_TIMES, SESS_GAP);
    let mut with_late = SESS_TIMES.to_vec();
    with_late.push(SESS_LATE);
    let after = sessions(&with_late, SESS_GAP);
    let per_key = open_per_key(ENT_SIZE, ENT_SLIDE, ENT_ALLOWANCE);
    let entries = ENT_KEYS * per_key;
    let best = StateSize::largest_allowance(BUDGET_KEYS, 10, 1);
    let best_bytes = StateSize::state_bytes(BUDGET_KEYS, 10, 1, best);
    let over_bytes = StateSize::state_bytes(BUDGET_KEYS, 10, 1, best + 1);
    let tumbling_best = StateSize::largest_allowance(BUDGET_KEYS, 10, 10);
    let flink = flink_window(&FL_TIMES, FL_BOUND, FL_LATENESS, 0);
    let ads = ad_rows();
    let least = Join::least();
    Lesson::new("streaming", "windows", "Windows, late data and state", 25)
    .summary("Assign check-ins to tumbling, sliding and session windows by hand, size the state a windowed count or a stream-stream join holds, choose an output mode a sink can take, and say what Spark and Flink do with a check-in that comes after its window has closed.")
    .text(
        r#"
**A count needs an end.** A stream never ends, so "the number of check-ins at Utrecht Centraal" never has a final value. A count over a **window** of event time does: the check-ins with `event_time` from 08:00 up to 08:05. The last lesson decided *when* such a window is complete, by the watermark; this one decides what the windows are, what the engine holds while they are open, and what comes out of them.

A window is a half-open interval of event time, [start, end): Spark's `window` function documents that "Window starts are inclusive but the window ends are exclusive", so 08:05:00 is in 08:05 to 08:10, not in 08:00 to 08:05. Spark 4.3.0's guide names three kinds; Flink 2.3 has the same three, and a global window besides:

- **Tumbling**: "a series of fixed-sized, non-overlapping and contiguous time intervals. An input can only be bound to a single window." Five minutes after five minutes.
- **Sliding**: a size and a slide; a new window starts every slide, so when the slide is shorter than the size "an input can be bound to the multiple windows". Ten minutes every five: 08:00 to 08:10, 08:05 to 08:15, and so on, and each check-in is in two of them. When the slide divides the size, a check-in is in exactly size ÷ slide windows.
- **Session**: no fixed size at all; the next step.

The starts are multiples of the slide counted from 1970-01-01 00:00 UTC, which is why five-minute windows start at :00 and :05 (the optional `startTime` moves them). In PySpark:

```python
from pyspark.sql.functions import window

per_station = (checkins
    .withWatermark("event_time", "10 minutes")
    .groupBy(window("event_time", "5 minutes"), "station_id")
    .count())

per_station_sliding = (checkins
    .withWatermark("event_time", "10 minutes")
    .groupBy(window("event_time", "10 minutes", "5 minutes"), "station_id")
    .count())
```
"#,
    )
    .text(
        r#"
**Sessions.** A card's journey is not five minutes long. A **session window** is a run of activity closed by a gap of inactivity; Spark 4.3.0's guide: "A session window starts with an input, and expands itself if following input has been received within gap duration." Each check-in opens a window [t, t + gap), and windows that touch are merged: in Spark's source (`MergingSessionsIterator`) a session merges into the one before when its start is at or before that one's end, so two touches exactly a gap apart are one session. The session is [first touch, last touch + gap).

Merging is what makes sessions hard in a stream. A late touch can fall between two sessions that were apart and **bridge** them, so two results become one. Flink 2.3 says it of late data in so many words: late firings "can further lead to merging of windows, as they may 'bridge' the gap between two pre-existing, unmerged windows."

```python
from pyspark.sql.functions import session_window

journeys = (checkins
    .withWatermark("event_time", "10 minutes")
    .groupBy(session_window("event_time", "20 minutes"), "card_id")
    .count())
```

The guide lists two restrictions for sessions in a streaming query: "Update mode" as output mode is not supported, and "there should be at least one column in addition to `session_window` in grouping key", here `card_id`. The gap may also be an expression of the row, a **dynamic gap**.
"#,
    )
    .figure(
        fig("win-assign"),
        &format!(
            "One card's {} touches between 08:00 and 09:00 UTC, at {}. Choose the kind of window and its size, slide or gap. Windows are drawn only where they hold a touch, as Spark creates them, aligned to the epoch (for a slide that does not divide a day the figure aligns to midnight UTC, which matches the epoch only on some days); sliding windows are spread over rows so that they can be told apart, and the number over a touch is how many windows count it. A session merges into the one before when it starts at or before that one's end.",
            ASSIGN_MIN.len(),
            ASSIGN_MIN.iter().map(|m| hm(m * 60)).collect::<Vec<_>>().join(", ")
        ),
    )
    .goal(
        "triple",
        "Make every touch count in exactly three sliding windows.",
        fig("win-assign"),
        "kind=sliding&copies=3",
        "Any size that is three times the slide: 15 minutes every 5, 6 every 2, 30 every 10. A touch at t is in every window whose start lies in (t − size, t], and starts come every slide, so there are size ÷ slide of them when the slide divides the size.

Try 10 minutes every 4: the numbers over the touches are 2 or 3, depending on where each falls. And note the cost before the next steps price it: every copy is a state entry and a row of output. Flink 2.3 warns of the same in its state size considerations: sliding windows \"create several of each element\", so \"a sliding window of size 1 day and slide 1 second might not be a good idea.\"",
    )
    .hint("Pick sliding, then set the size to three times the slide.")
    .number(
        "windows",
        &format!(
            "Spark counts check-ins in windows of {} minutes sliding every {} minutes. A check-in has event time {} UTC. In how many windows is it counted?",
            HOLD_SIZE / 60,
            HOLD_SLIDE / 60,
            hms(HOLD_AT)
        ),
        held.len() as f64,
        "windows",
        &format!(
            "The windows that hold it start in ({} − 10 minutes, {}], that is after {} and at or before {}. Starts are multiples of 4 minutes from the epoch, and 08:00 is one (480 minutes into the day), so the starts are 08:00, 08:04, 08:08 and so on. In the interval are {}: the windows {}. That is {}.
\nThe tempting answers are 10 ÷ 4 = 2.5, which no check-in can be in, or 3, rounding it up. When the slide does not divide the size, check-ins are in 2 or 3 windows depending on where they fall: one at {} is in {}.",
            hms(HOLD_AT),
            hms(HOLD_AT),
            hms(HOLD_AT - HOLD_SIZE),
            hms(HOLD_AT),
            held.iter().map(|s| hm(*s)).collect::<Vec<_>>().join(" and "),
            held.iter().map(|s| window_name(*s, HOLD_SIZE)).collect::<Vec<_>>().join(" and "),
            held.len(),
            hms(HOLD_AT + 60),
            held_next.len()
        ),
    )
    .hint("List the window starts at or before the check-in and less than 10 minutes before it. Starts are 08:00, 08:04, 08:08 …")
    .number(
        "sessions",
        &format!(
            "A card touches at {}, with a session gap of {} minutes. {} sessions are open. Then a late touch from a tunnel gate arrives, event time {}. How many sessions does the card have now?",
            SESS_TIMES.iter().map(|t| hm(*t)).collect::<Vec<_>>().join(", "),
            SESS_GAP / 60,
            capital(&number_word(before.len())),
            hm(SESS_LATE)
        ),
        after.len() as f64,
        "sessions",
        &format!(
            "Before the late touch: {}. The gaps between touches are 4, 8, 3 and 12 minutes, and only those over 5 minutes split.
\nThe touch at {} opens [{}, {}). It starts before the first session's end, {}, so it merges into it, and the merged session now ends at {}, after the second session starts at {}: they merge too. The late touch bridged them: {}. Nothing has been written for either old session yet, since append mode writes a session only when the watermark closes it; had they been closed and written, the late touch could no longer merge into them. Spark does not offer update mode for sessions at all; a sink holding two rows would have to be told that they are now one.",
            before.iter().map(session_name).collect::<Vec<_>>().join(", "),
            hm(SESS_LATE),
            hm(SESS_LATE),
            hm(SESS_LATE + SESS_GAP),
            hm(before[0].end),
            hm(SESS_LATE + SESS_GAP),
            hm(before[1].start),
            after.iter().map(session_name).collect::<Vec<_>>().join(", ")
        ),
    )
    .hint("A session is [first touch, last touch + 5 minutes). Place the late touch's own window and see which sessions it touches.")
    .text(
        r#"
**What the engine keeps.** For a count, Spark keeps one entry per key and per window in its state store: the key (`station_id` and the window's start and end) and the running count. Flink 2.3's `AggregateFunction` does the same, "one value per window"; a `ProcessWindowFunction` keeps every element instead. An entry lives until its window closes, when the watermark reaches its end. So at any moment a key holds the windows that have started, at or before the largest event time M, and have not yet closed, with an end after the watermark M − allowance. Their starts lie in an interval of allowance + size, one every slide:

```
open windows per key  ≈  (allowance + size) ÷ slide        (rounded up)
state entries         =  keys × open windows per key
state bytes           =  entries × bytes per entry
```

For five-minute tumbling windows and an allowance of 10 minutes: (10 + 5) ÷ 5 = 3 windows per station. The rule assumes every key has check-ins in every window, the busy case; a quiet key holds fewer. The allowance is paid twice, then: in the delay of every result, as the last lesson priced it, and here, in state. The slide is paid at a rate the size is not: halve it and the state doubles.
"#,
    )
    .number(
        "entries",
        &format!(
            "A job counts check-ins per gate, {} gates, in windows of {} minutes sliding every minute, with an allowance of {} minutes. Every gate has check-ins every minute. How many entries does the state hold?",
            grouped(u128::from(ENT_KEYS)),
            ENT_SIZE,
            ENT_ALLOWANCE
        ),
        entries as f64,
        "entries",
        &format!(
            "Open windows per gate: (5 + 10) ÷ 1 = {per_key}. Entries: {} × {per_key} = {}.
\nThe tempting answer counts only the windows that hold the newest check-in, 10 per gate, {}; but the five windows that ended in the last 5 minutes are still open, waiting for the allowance. At an entry of 200 bytes, the model's choice for the next figure, that is {}: small for gates. The same arithmetic for 1 000 000 cards is what makes a per-card window expensive.",
            grouped(u128::from(ENT_KEYS)),
            grouped(u128::from(entries)),
            grouped(u128::from(ENT_KEYS * 10)),
            bytes((entries * ENTRY_BYTES) as f64)
        ),
    )
    .hint("Count the windows still open: those that have started and whose end is not yet at or before the watermark. Their starts lie within allowance + size.")
    .figure(
        fig("win-state"),
        &format!(
            "The state of a windowed count, from the rule above: keys × open windows per key × {ENTRY_BYTES} bytes, the model's choice for one entry (a key, a window and a count, with the store's overhead). Every key is taken to have check-ins in every window. The drawing shows one key's open windows between the watermark and the largest event time, and the state against a budget of 1 GiB."
        ),
    )
    .goal(
        "budget",
        &format!(
            "With {} keys and windows of 10 minutes that slide every minute, keep the state within 1 GiB with the largest allowance you can.",
            grouped(u128::from(BUDGET_KEYS))
        ),
        fig("win-state"),
        &format!("keys={BUDGET_KEYS}&size=10&slide=1&bytes_max={BUDGET}&allowance_min={best}"),
        &format!(
            "{best} minutes. One window's entries for every key take {} × 200 B = {} bytes, and 1 GiB, {} bytes, holds {} of them, so (allowance + 10) ÷ 1 ≤ {}: an allowance of {best} gives {} bytes, one more minute gives {}.
\nNow change what the dashboard asked for instead of the allowance. With tumbling windows of 10 minutes, a count every 10 minutes instead of every minute, the same budget allows an allowance of {} minutes. The slide was the expensive choice, not the allowance.",
            grouped(u128::from(BUDGET_KEYS)),
            grouped(u128::from(BUDGET_KEYS * ENTRY_BYTES)),
            grouped(u128::from(BUDGET)),
            BUDGET / (BUDGET_KEYS * ENTRY_BYTES),
            BUDGET / (BUDGET_KEYS * ENTRY_BYTES),
            grouped(u128::from(best_bytes)),
            grouped(u128::from(over_bytes)),
            grouped(u128::from(tumbling_best as u64))
        ),
    )
    .hint("Leave the keys, size and slide as they are, and raise the allowance until the state passes 1 GiB; then step back one.")
    .text(
        r#"
**When a result comes out: the output modes.** A windowed count is a table that keeps changing, and the guide of Spark 4.3.0 offers three ways to send it to a sink:

- **Append** (the default): "only the new rows added to the Result Table since the last trigger will be outputted", supported only where rows "never going to change". For an aggregation that means the row of a window is written once, when the watermark closes it, and never again. It needs a watermark.
- **Update**: "Only the rows in the Result Table that were updated since the last trigger". A window's count is written in every batch that changed it: early, and again for each correction. State is still dropped by the watermark.
- **Complete**: "The whole Result Table will be outputted to the sink after every trigger." Every window ever seen, every batch: the guide says that complete mode "requires all aggregate data to be preserved, and hence cannot use watermarking to drop intermediate state". State grows for ever.

What each asks of the sink: append needs a sink that adds rows; update needs one that can *replace* a row by its key, since the same window comes again; complete needs one that can take the whole table each time. The guide's table of sinks: the file sink takes append only; Kafka, `foreach` and `foreachBatch` take all three, and the console too; the memory sink append and complete. A stream-stream join, later in this lesson, runs in append mode only.
"#,
    )
    .choice(
        "modes",
        "A job counts check-ins per station per five minutes with a watermark of 10 minutes and writes Parquet files with the file sink, in append mode. The dashboard team asks to see each window's count within a minute of its end, corrected later if late check-ins come. What do you change?",
        &[
            "Switch to update mode and write with foreachBatch, merging each batch's rows into a table keyed by station and window",
            "Switch the file sink to update mode",
            "Switch to complete mode, so that every batch rewrites the table with the latest counts",
            "Keep append mode and lower the watermark to 1 minute",
        ],
        0,
        "Update mode writes a window's count in the first batch that has it and again in each batch that changes it, which is what the team asked for; and since the same window comes again, the sink must replace a row by its key. `foreachBatch` takes update mode, and a `MERGE` on station and window into a Delta table, Delta's statement, does the replacing.

The file sink takes append only, so the second is refused. Complete mode is not supported by the file sink either, and it would keep every window for ever and rewrite all of them in every batch. Lowering the watermark gives early results by losing every check-in that arrives after the largest event time is a minute past its window's end, and a count written in append mode is never corrected: the team would get early numbers that are final and wrong.",
    )
    .figure(
        fig("win-late"),
        &format!(
            "A Structured Streaming query counts one station's check-ins per five minutes with a watermark delay of {} minutes. Each batch brings two check-ins from the minute before it (at 15 and 45 seconds past); one more, from a tunnel gate, has event time {} and arrives in the batch you choose. As in the last lesson and in Spark 4.3.0's source: a batch closes the windows that end at or before its watermark, the largest event time of the batches before it less the delay, and drops a row whose window ends at or before the previous batch's watermark. Append writes a window once, in the batch that closes it; update writes every window whose count changed in the batch. Press Next batch to run one.",
            LATE_DELAY / 60,
            hms(LATE_EVENT)
        ),
    )
    .goal(
        "correct",
        "Make the tunnel's check-in arrive behind the watermark and change a count the sink has already been sent.",
        fig("win-late"),
        "mode=update&corrected=1",
        &format!(
            "Update mode, with the check-in in batch {}, {} or {}, and run the batches up to it. Batch {} is the first whose watermark has passed {}, so from then on the check-in is behind it; its window, 08:00 to 08:05, was sent a count in each of batches 1 to 5, and it is open until batch {} closes it. The check-in raises the count by one and the sink gets the window again.
\nIn append mode the same check-in changes nothing the sink has seen: nothing was sent for the window before batch {}, and the one row written then includes it. Put it in batch {} or later and it is dropped in either mode: the window was closed in batch {}, and the batch drops rows whose window ends at or before the watermark of the batch before. That is the whole difference: append trades every early number for a result that is final; update sends early numbers and needs a sink that can take a correction.",
            Late::FIRST_BEHIND,
            Late::FIRST_BEHIND + 1,
            Late::CLOSES,
            Late::FIRST_BEHIND,
            hms(LATE_EVENT),
            Late::CLOSES,
            Late::CLOSES,
            Late::CLOSES + 1,
            Late::CLOSES
        ),
    )
    .hint("Pick update, set the tunnel's batch so that its watermark is past 08:03:30 but the window 08:00 to 08:05 is still open, then press Next batch until it has arrived.")
    .text(
        r#"
**What happens to a check-in after its window has closed** differs by engine. Spark drops it, and the operator's `numRowsDroppedByWatermark` grows (by rows after partial aggregation, not by check-ins): the last lesson's rule. Flink 2.3 drops it by default too ("By default, the allowed lateness is set to `0`"), and offers two more answers.

**Allowed lateness** keeps a window after the watermark has passed its end: "Elements that arrive after the watermark has passed the end of the window but before it passes the end of the window plus the allowed lateness, are still added to the window." With the default `EventTimeTrigger` each of them fires the window again, a **late firing**, and the documentation is plain about what that means downstream: "The elements emitted by a late firing should be treated as updated results of a previous computation". It is Flink's update mode, window by window. Its state cost is the one priced above: "Flink keeps the state of windows until their allowed lateness expires."

A **side output** catches what is later still, instead of losing it:

```java
final OutputTag<CheckIn> late = new OutputTag<CheckIn>("late-data"){};

SingleOutputStreamOperator<Long> counts = checkins
    .keyBy(c -> c.stationId)
    .window(TumblingEventTimeWindows.of(Duration.ofMinutes(5)))
    .allowedLateness(Duration.ofMinutes(2))
    .sideOutputLateData(late)
    .aggregate(new CountCheckIns());

DataStream<CheckIn> tooLate = counts.getSideOutput(late);
```

`tooLate` is a stream like any other: write it to a table and the bus check-ins of the last lesson, hours late, are kept for a batch job to add, instead of lost.
"#,
    )
    .number(
        "flink",
        &format!(
            "A Flink 2.3 job counts check-ins per five minutes with `forBoundedOutOfOrderness(Duration.ofMinutes({}))`, `.allowedLateness(Duration.ofMinutes({}))` and the default trigger. For one station, check-ins arrive in this order: {}. Take the watermark as moving right after each check-in. How many results does the window 08:00 to 08:05 emit?",
            FL_BOUND / 60,
            FL_LATENESS / 60,
            FL_TIMES.iter().map(|t| hms(*t)).collect::<Vec<_>>().join(", ")
        ),
        flink.firings.len() as f64,
        "results",
        &format!(
            "The watermark is the largest event time less a minute (and a millisecond, which changes nothing here). {} moves it to {}: past 08:05, the main firing, a count of {}. {} is late but the watermark is short of 08:05 + 2 minutes, so it is added and fires again: {}. {} moves the watermark to {}, still short of 08:07. {} is added and fires: {}. {} moves the watermark to {}, past 08:07: the window and its state are removed. {} is then dropped, or sent to the side output if one is set.
\nSo {} results, with counts {}, all for the same window: a sink that adds them up counts {} check-ins that were {}. The tempting answer is 1, one result per window, which is true only with no allowed lateness.",
            hms(FL_TIMES[1]),
            hms(FL_TIMES[1] - FL_BOUND),
            flink.firings[0],
            hms(FL_TIMES[2]),
            flink.firings[1],
            hms(FL_TIMES[3]),
            hms(FL_TIMES[3] - FL_BOUND),
            hms(FL_TIMES[4]),
            flink.firings[2],
            hms(FL_TIMES[5]),
            hms(FL_TIMES[5] - FL_BOUND),
            hms(FL_TIMES[6]),
            flink.firings.len(),
            flink
                .firings
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            flink.firings.iter().sum::<usize>(),
            flink.firings.last().copied().unwrap_or(0)
        ),
    )
    .hint("The window fires when the watermark first passes 08:05, again for every check-in added after that, and is removed when the watermark passes 08:07.")
    .text(
        r#"
**Joining two streams.** A trip is a check-in and a check-out with the same `trip_id`. Joining the two streams means every row must wait in state for partners that have not arrived yet, and without a limit on how long, it waits for ever. Spark 4.3.0's guide: without more, "the size of streaming state will keep growing indefinitely as *all* past input must be saved as any new input can match with any input from the past." It names two conditions for cleaning up:

> 1. Define watermark delays on both inputs such that the engine knows how delayed the input can be (similar to streaming aggregations)
> 2. Define a constraint on event-time across the two inputs such that the engine can figure out when old rows of one input is not going to be required (i.e. will not satisfy the time constraint) for matches with the other input.

The constraint is either a time range (`leftTime BETWEEN rightTime AND rightTime + INTERVAL 1 HOUR`) or equal event-time windows on both sides. Both are optional for an inner join, at the price of state without end; for an outer join "they must be specified", because to write a row with NULLs "the engine must know when an input row is not going to match with anything in the future".

```python
from pyspark.sql.functions import expr

ins = checkins.where("kind = 'in'").withWatermark("event_time", "10 minutes").alias("i")
outs = checkins.where("kind = 'out'").withWatermark("event_time", "10 minutes").alias("o")

trips = ins.join(outs, expr("""
    o.trip_id = i.trip_id AND
    o.event_time >= i.event_time AND
    o.event_time <= i.event_time + interval 2 hours
"""))
```
"#,
    )
    .text(
        r#"
**How long a row waits.** Spark solves the time condition for each side. A check-out arriving with event time at or before the watermark is dropped as late, so a check-in at time t, which can match check-outs up to t + bound, is useful while t + bound is after the watermark; the source (`getStateValueWatermark`) keeps it while t ≥ watermark − bound, a millisecond on the safe side. A check-out at time c can match check-ins from c − bound up to c, and check-ins at or before the watermark are dropped, so it is kept while c ≥ watermark. With steady streams the check-ins are kept for allowance + bound and the check-outs for the allowance alone: the condition is not symmetric, so neither is the state.

And there is one watermark, not two. `StreamingSymmetricHashJoinHelper` takes the query's eviction watermark for both sides, and with the default policy that is the minimum of the inputs' watermarks: the larger of the two allowances sets the state of both sides.
"#,
    )
    .figure(
        fig("win-join"),
        &format!(
            "Check-ins joined with check-outs on `trip_id`, a check-out between the check-in and the bound after it. It is 08:59: both streams arrive on time at {JOIN_RATE} rows a minute each (the model's choice), so each stream's largest event time is 08:59 and the watermark is 08:59 less the larger allowance. Rows are kept by the rule above, and a row arriving at or before the watermark is dropped (one watermark, without Spark's batches). One trip is marked: in at 08:00, out at 08:52, and the check-out arrives now, {} minutes after it happened.",
            JOIN_NOW - JOIN_PAIR_OUT
        ),
    )
    .goal(
        "join",
        "Find the settings with the least state that still match the marked trip.",
        fig("win-join"),
        &format!("matched=1&rows_max={least}"),
        &format!(
            "A bound of 52 minutes and an allowance of 8 minutes on the larger side, {} rows. Three things must hold: the bound must reach from 08:00 to 08:52, so at least 52 minutes; in this model, the check-out, 7 minutes late, must not be at or before the watermark, 08:59 less the allowance, so the allowance must be at least 8; and the check-in must still be kept, 08:00 at or after the watermark less the bound, which 52 and 8 give with a minute to spare.
\nThe other allowance can be anything up to 8 minutes for free: only the larger one sets the watermark. Raise the smaller above it and the state grows on both sides, for nothing. Every minute of allowance costs two minutes of rows here, one on each side; every minute of bound costs one, on the check-in side only.",
            grouped(u128::from(least as u64))
        ),
    )
    .hint("Lower the bound until the trip no longer fits, and the allowances until the check-out is dropped; the matched trip is drawn with a line.")
    .number(
        "buffered",
        &format!(
            "The guide's own example joins ad impressions with clicks: impressions with a watermark delay of {AD_IMP_DELAY} hours, clicks with {AD_CLICK_DELAY} hours, and a click between the impression and {AD_BOUND} hour after it. With {AD_IMPRESSIONS} impressions and {AD_CLICKS} clicks a second, steady and on time, how many rows does the join hold in state in Spark 4.3.0?"
        ),
        ads as f64,
        "rows",
        &format!(
            "One watermark for the query, the minimum: now − 3 hours. Impressions are kept while impression time + 1 hour is after it, so for the last 3 + 1 = 4 hours: {} × 14 400 s = {}. Clicks are kept while click time is after the watermark, the last 3 hours: {} × 10 800 s = {}. Together {}.
\nThe tempting answer gives each side its own delay: impressions for 2 + 1 hours and clicks for 3, {}. But Spark has one eviction watermark for both sides, so the impressions' smaller delay buys nothing; set both to 3 hours and the state is the same.",
            AD_IMPRESSIONS,
            grouped(u128::from(AD_IMPRESSIONS * 4 * 3600)),
            AD_CLICKS,
            grouped(u128::from(AD_CLICKS * 3 * 3600)),
            grouped(u128::from(ads)),
            grouped(u128::from(AD_IMPRESSIONS * 3 * 3600 + AD_CLICKS * 3 * 3600))
        ),
    )
    .hint("Find the watermark from the larger delay, then how far behind it each side's rows can still find a partner.")
    .text(
        r#"
**Two more kinds of state.** *Deduplication* is a join of a stream with its own past. A gate that loses its connection may send a check-in twice, and `dropDuplicates` keeps every key it has seen to recognise the second copy. Without a watermark, the guide says, "the query stores the data from all the past records as state"; with one, and the event time among the keys, "the query will use the watermark to remove old state data from past records that are not expected to get any duplicates anymore":

```python
deduped = (checkins
    .withWatermark("event_time", "10 minutes")
    .dropDuplicates(["trip_id", "kind", "event_time"]))

deduped_by_id = (checkins
    .withWatermark("event_time", "10 minutes")
    .dropDuplicatesWithinWatermark(["trip_id", "kind"]))
```

The second keys on the identifier alone and removes copies whose event times differ by less than the watermark delay: "Users are encouraged to set the delay threshold of watermark longer than max timestamp differences among duplicated events."

*Arbitrary state* is for what windows cannot say, such as "this card checked in two hours ago and has not checked out": an absence, found by a timer. Since Spark 4.0 the guide points to `transformWithState`, "the next generation replacement for the old mapGroupsWithState/flatMapGroupsWithState API in Scala and the applyInPandasWithState API in Python". It keeps value, list and map state per key, registers timers that call `handleExpiredTimer`, and can expire state with a time-to-live (in processing-time mode only); in Python it is `transformWithStateInPandas`, or `transformWithState` on rows. Every rule of this lesson applies to it, by hand: what it keeps, it must also remove.

None of the PySpark or Java in this lesson was run here: there is no Spark or Flink on this machine, and the code follows the guides' own examples.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say which tumbling, sliding and session windows a check-in belongs to, including when the slide does not divide the size and when a late touch merges two sessions.
- Size the state of a windowed count from keys, size, slide and allowance, and say which of them to change to fit a budget.
- Choose an output mode and a sink that can take it, and say when a window's result is written in each.
- Follow a late check-in through Spark's batches and through Flink's allowed lateness and side output, and count the results a window emits.
- Size the state of a stream-stream join from its time bound and the query's one watermark, and keep deduplication and custom state bounded.

Next: surviving a crash, and what a checkpoint holds of all this state.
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

/// A window from `start` of `size` seconds, "08:00–08:05".
fn window_name(start: i64, size: i64) -> String {
    format!("{}–{}", hm(start), hm(start + size))
}

fn number_word(n: usize) -> String {
    const WORDS: [&str; 11] = [
        "no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |c| {
        c.to_uppercase().collect::<String>() + chars.as_str()
    })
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

// Assigning check-ins to windows.

/// The starts of the windows of `size` that start every `slide` and hold
/// `t`, all in seconds after 08:00 UTC, aligned to the epoch as Spark's
/// are, oldest first.
fn windows_holding(t: i64, size: i64, slide: i64) -> Vec<i64> {
    let abs = EPOCH_0800 + t;
    let mut start = abs.div_euclid(slide) * slide;
    let mut out = Vec::new();
    while start + size > abs {
        out.push(start - EPOCH_0800);
        start -= slide;
    }
    out.reverse();
    out
}

/// A session: its start, its end (last touch + gap) and its touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Session {
    start: i64,
    end: i64,
    count: usize,
}

fn session_name(s: &Session) -> String {
    format!("{}–{} ({})", hm(s.start), hm(s.end), s.count)
}

/// Sessions of `times` with `gap`: each touch opens [t, t + gap), and one
/// merges into the session before when it starts at or before its end.
fn sessions(times: &[i64], gap: i64) -> Vec<Session> {
    let mut sorted = times.to_vec();
    sorted.sort_unstable();
    let mut out: Vec<Session> = Vec::new();
    for t in sorted {
        match out.last_mut() {
            Some(s) if t <= s.end => {
                s.end = s.end.max(t + gap);
                s.count += 1;
            }
            _ => out.push(Session {
                start: t,
                end: t + gap,
                count: 1,
            }),
        }
    }
    out
}

/// One card's touches in the hour, in minutes after 08:00.
const ASSIGN_MIN: [i64; 10] = [2, 5, 11, 13, 31, 34, 36, 52, 55, 58];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Tumbling,
    Sliding,
    Session,
}

impl Kind {
    const NAMES: [&'static str; 3] = ["tumbling", "sliding", "session"];

    fn index(self) -> usize {
        match self {
            Self::Tumbling => 0,
            Self::Sliding => 1,
            Self::Session => 2,
        }
    }

    fn from_index(i: usize) -> Self {
        match i {
            0 => Self::Tumbling,
            1 => Self::Sliding,
            _ => Self::Session,
        }
    }
}

/// A drawn window: start, end, touches, and the row it is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    start: i64,
    end: i64,
    count: usize,
    row: usize,
}

/// One card's touches, cut into windows of a kind the learner picks.
#[derive(Clone, Debug)]
pub struct Assign {
    kind: Kind,
    /// Size, slide and gap in minutes.
    size: i64,
    slide: i64,
    gap: i64,
}

impl Assign {
    /// `kind` (tumbling, sliding or session), `size`, `slide` and `gap`
    /// in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        let kind = match spec.text("kind", "tumbling") {
            "sliding" => Kind::Sliding,
            "session" => Kind::Session,
            _ => Kind::Tumbling,
        };
        let mut out = Self {
            kind,
            size: stop(spec.number("size", 10.0), 2, 30),
            slide: stop(spec.number("slide", 5.0), 1, 30),
            gap: stop(spec.number("gap", 5.0), 1, 20),
        };
        out.fit_slide();
        out
    }

    /// The slide is at most the size, and at least a sixth of it, so that
    /// six rows hold the windows apart.
    fn fit_slide(&mut self) {
        let least = (self.size as u64).div_ceil(6) as i64;
        self.slide = self.slide.clamp(least, self.size);
    }

    fn times() -> Vec<i64> {
        ASSIGN_MIN.iter().map(|m| m * 60).collect()
    }

    /// The slide in force: the size for tumbling windows.
    fn step(&self) -> i64 {
        match self.kind {
            Kind::Sliding => self.slide,
            _ => self.size,
        }
    }

    /// The windows that hold a touch, with their rows.
    fn drawn(&self) -> Vec<Drawn> {
        if self.kind == Kind::Session {
            return sessions(&Self::times(), self.gap * 60)
                .into_iter()
                .map(|s| Drawn {
                    start: s.start,
                    end: s.end,
                    count: s.count,
                    row: 0,
                })
                .collect();
        }
        let (size, slide) = (self.size * 60, self.step() * 60);
        let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
        for t in Self::times() {
            for s in windows_holding(t, size, slide) {
                *counts.entry(s).or_insert(0) += 1;
            }
        }
        let rows = (size as u64).div_ceil(slide as u64) as i64;
        counts
            .into_iter()
            .map(|(start, count)| Drawn {
                start,
                end: start + size,
                count,
                row: (EPOCH_0800 + start).div_euclid(slide).rem_euclid(rows) as usize,
            })
            .collect()
    }

    /// How many windows count each touch.
    fn copies(&self) -> Vec<usize> {
        match self.kind {
            Kind::Sliding => Self::times()
                .iter()
                .map(|t| windows_holding(*t, self.size * 60, self.slide * 60).len())
                .collect(),
            _ => vec![1; ASSIGN_MIN.len()],
        }
    }

    fn describe(&self) -> String {
        match self.kind {
            Kind::Tumbling => format!("tumbling windows of {} min", self.size),
            Kind::Sliding => format!(
                "sliding windows of {} min every {} min",
                self.size, self.slide
            ),
            Kind::Session => format!("sessions with a gap of {} min", self.gap),
        }
    }
}

const AX0: f64 = 34.0;
const AX1: f64 = 386.0;

fn ax(t: i64) -> f64 {
    AX0 + t.clamp(0, 3600) as f64 / 3600.0 * (AX1 - AX0)
}

impl Figure for Assign {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let drawn = self.drawn();
        svg.text(
            (10.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} · {}",
                self.describe(),
                counted(drawn.len(), "window", "windows")
            ),
        );
        let axis = 62.0;
        svg.line((AX0, axis), (AX1, axis), "lf-line");
        for m in [0, 10, 20, 30, 40, 50, 60] {
            let x = ax(m * 60);
            svg.line((x, axis - 3.0), (x, axis + 3.0), "lf-line");
            svg.text((x, axis + 15.0), "lf-mid lf-tiny lf-muted", &hm(m * 60));
        }
        let copies = self.copies();
        for (t, c) in Self::times().iter().zip(&copies) {
            svg.circle((ax(*t), axis - 12.0), 4.0, "lf-c1");
            if self.kind == Kind::Sliding {
                svg.text((ax(*t), axis - 22.0), "lf-mid lf-small", &c.to_string());
            }
        }
        let top = 88.0;
        for w in &drawn {
            let y = top + w.row as f64 * 26.0;
            let (x0, x1) = (ax(w.start), ax(w.end));
            let width = (x1 - x0).max(2.0);
            svg.rect((x0, y, width, 20.0), 3.0, "lf-c2");
            if width >= 14.0 {
                svg.text(
                    ((x0 + x1) / 2.0, y + 14.0),
                    "lf-mid lf-small",
                    &w.count.to_string(),
                );
            }
        }
        let summary = match self.kind {
            Kind::Sliding => {
                let lo = copies.iter().min().copied().unwrap_or(0);
                let hi = copies.iter().max().copied().unwrap_or(0);
                if lo == hi {
                    format!(
                        "every touch is counted in {}",
                        counted(lo, "window", "windows")
                    )
                } else {
                    format!("each touch is counted in {lo} or {hi} windows")
                }
            }
            _ => "every touch is counted in 1 window".to_owned(),
        };
        svg.text((10.0, 262.0), "lf-small", &summary);
        svg.text(
            (10.0, 280.0),
            "lf-small lf-muted",
            &format!(
                "{} touches · numbers in boxes: touches per window",
                ASSIGN_MIN.len()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("kind", "Window", &Kind::NAMES, self.kind.index()),
            slider(
                "size",
                "Size",
                (2.0, 30.0, 1.0),
                self.size as f64,
                format!("{} min", self.size),
            ),
            slider(
                "slide",
                "Slide",
                (1.0, 30.0, 1.0),
                self.slide as f64,
                format!("{} min", self.slide),
            ),
            slider(
                "gap",
                "Session gap",
                (1.0, 20.0, 1.0),
                self.gap as f64,
                format!("{} min", self.gap),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("kind") {
            self.kind = Kind::from_index(i);
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 2, 30);
        }
        if let Some(v) = action.set("slide") {
            self.slide = stop(v, 1, 30);
        }
        if let Some(v) = action.set("gap") {
            self.gap = stop(v, 1, 20);
        }
        self.fit_slide();
    }

    fn readout(&self) -> String {
        let drawn = self.drawn();
        let counts: Vec<String> = drawn.iter().map(|w| w.count.to_string()).collect();
        let copies = self.copies();
        let lo = copies.iter().min().copied().unwrap_or(0);
        let hi = copies.iter().max().copied().unwrap_or(0);
        let each = if lo == hi {
            format!("each touch is counted {}", times_word(lo))
        } else {
            format!("each touch is counted {lo} or {hi} times")
        };
        format!(
            "With {}, the card's {} touches fall in {} holding {} touches, and {each}.",
            self.describe(),
            ASSIGN_MIN.len(),
            counted(drawn.len(), "window", "windows"),
            counts.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let copies = self.copies();
        all_wanted(goal, |key, want| match key {
            "kind" => Kind::NAMES[self.kind.index()] == want,
            "copies" => copies.iter().all(|c| is(want, *c as f64)),
            "sessions" => self.kind == Kind::Session && is(want, self.drawn().len() as f64),
            _ => false,
        })
    }
}

fn times_word(n: usize) -> String {
    match n {
        1 => "once".to_owned(),
        2 => "twice".to_owned(),
        _ => format!("{n} times"),
    }
}

// The state a windowed count holds.

/// Bytes of one state entry, the model's choice.
const ENTRY_BYTES: u64 = 200;
/// The budget of the goal, 1 GiB.
const BUDGET: u64 = 1 << 30;
/// The keys of the goal.
const BUDGET_KEYS: u64 = 100_000;
/// The key counts offered.
const KEY_STOPS: [u64; 4] = [1_000, 10_000, 100_000, 1_000_000];

/// A state size, with two decimals from a GiB up, so that a size just
/// over the budget does not read as 1.0 GiB.
fn state_text(b: u64) -> String {
    if b >= BUDGET {
        format!("{:.2} GiB", b as f64 / BUDGET as f64)
    } else {
        bytes(b as f64)
    }
}

/// Windows open per key at most: starts every `slide` within an interval
/// of `allowance + size`, all in minutes.
fn open_per_key(size: i64, slide: i64, allowance: i64) -> u64 {
    let span = (allowance + size) as u64;
    span.div_ceil(slide as u64)
}

/// The state of a windowed count against a budget.
#[derive(Clone, Debug)]
pub struct StateSize {
    keys: usize,
    size: i64,
    slide: i64,
    allowance: i64,
}

impl StateSize {
    /// `keys` (one of 1 000, 10 000, 100 000, 1 000 000), `size`, `slide`
    /// and `allowance` in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        let want = spec.whole("keys", BUDGET_KEYS as i64);
        let keys = KEY_STOPS
            .iter()
            .position(|k| *k as i64 == want)
            .unwrap_or(2);
        let size = stop(spec.number("size", 10.0), 1, 60);
        Self {
            keys,
            size,
            slide: stop(spec.number("slide", 1.0), 1, size),
            allowance: stop(spec.number("allowance", 10.0), 0, 60),
        }
    }

    fn state_bytes(keys: u64, size: i64, slide: i64, allowance: i64) -> u64 {
        keys * open_per_key(size, slide, allowance) * ENTRY_BYTES
    }

    /// The largest allowance, up to 600 minutes, whose state fits.
    fn largest_allowance(keys: u64, size: i64, slide: i64) -> i64 {
        (0..=600)
            .rev()
            .find(|a| Self::state_bytes(keys, size, slide, *a) <= BUDGET)
            .unwrap_or(-1)
    }

    fn key_count(&self) -> u64 {
        KEY_STOPS[self.keys]
    }

    fn open(&self) -> u64 {
        open_per_key(self.size, self.slide, self.allowance)
    }

    fn total(&self) -> u64 {
        Self::state_bytes(self.key_count(), self.size, self.slide, self.allowance)
    }
}

impl Figure for StateSize {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let open = self.open() as i64;
        let span = self.allowance + self.size;
        svg.text(
            (10.0, 14.0),
            "lf-small lf-bold",
            "one key's open windows, in event time",
        );
        // Event time from the watermark less a size to the newest
        // window's end, M + size, with M the largest event time.
        let from = -span;
        let to = self.size;
        let x = |m: i64| 20.0 + (m - from) as f64 / (to - from).max(1) as f64 * 360.0;
        let axis = 132.0;
        svg.line((20.0, axis), (380.0, axis), "lf-line");
        let wm = -self.allowance;
        svg.line((x(wm), 42.0), (x(wm), axis + 4.0), "lf-accent-line");
        svg.line((x(0), 42.0), (x(0), axis + 4.0), "lf-line lf-dash");
        if x(wm) > 100.0 {
            svg.text(
                (x(wm) - 3.0, axis + 16.0),
                "lf-end lf-small lf-accent",
                "watermark",
            );
        } else {
            svg.text(
                (x(wm) + 3.0, axis + 16.0),
                "lf-small lf-accent",
                "watermark",
            );
        }
        svg.text((x(0), axis + 30.0), "lf-end lf-small", "largest event time");
        // The oldest open window and the newest.
        let newest = 0;
        let oldest = -(open - 1) * self.slide;
        if open > 1 {
            svg.rect(
                (x(oldest), 44.0, x(oldest + self.size) - x(oldest), 18.0),
                3.0,
                "lf-c2",
            );
        }
        svg.rect(
            (x(newest), 100.0, x(newest + self.size) - x(newest), 18.0),
            3.0,
            "lf-c2",
        );
        svg.text(
            (10.0, 184.0),
            "lf-small lf-muted",
            if open > 1 {
                "boxes: the oldest open window (top), the newest (below)"
            } else {
                "box: the one open window"
            },
        );
        svg.text(
            (10.0, 202.0),
            "lf-small",
            &format!(
                "({} + {}) ÷ {} min → {} per key",
                self.allowance,
                self.size,
                self.slide,
                counted(open as usize, "window", "windows")
            ),
        );
        svg.text(
            (10.0, 218.0),
            "lf-small",
            &format!(
                "{} keys × {} × {} B = {}",
                grouped(u128::from(self.key_count())),
                open,
                ENTRY_BYTES,
                state_text(self.total())
            ),
        );
        // The state against the budget, on a scale to 4 GiB.
        let scale = 4.0 * BUDGET as f64;
        let w = (self.total() as f64 / scale).min(1.0) * 360.0;
        let fits = self.total() <= BUDGET;
        svg.rect((20.0, 228.0, 360.0, 20.0), 3.0, "lf-box");
        svg.rect(
            (20.0, 228.0, w.max(1.5), 20.0),
            3.0,
            if fits { "lf-fill-good" } else { "lf-fill-bad" },
        );
        let bx = 20.0 + 90.0;
        svg.line((bx, 223.0), (bx, 253.0), "lf-accent-line");
        svg.text((bx, 266.0), "lf-mid lf-small lf-accent", "1 GiB budget");
        svg.text((380.0, 266.0), "lf-end lf-small lf-muted", "4 GiB");
        svg.text(
            (10.0, 285.0),
            "lf-small lf-bold",
            if fits {
                "within the budget"
            } else {
                "over the budget"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "keys",
                "Keys",
                &["1 000", "10 000", "100 000", "1 000 000"],
                self.keys,
            ),
            slider(
                "size",
                "Window size",
                (1.0, 60.0, 1.0),
                self.size as f64,
                format!("{} min", self.size),
            ),
            slider(
                "slide",
                "Slide",
                (1.0, 60.0, 1.0),
                self.slide as f64,
                format!("{} min", self.slide),
            ),
            slider(
                "allowance",
                "Allowance",
                (0.0, 60.0, 1.0),
                self.allowance as f64,
                format!("{} min", self.allowance),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("keys") {
            self.keys = i.min(KEY_STOPS.len() - 1);
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 1, 60);
        }
        if let Some(v) = action.set("slide") {
            self.slide = stop(v, 1, 60);
        }
        if let Some(v) = action.set("allowance") {
            self.allowance = stop(v, 0, 60);
        }
        self.slide = self.slide.min(self.size);
    }

    fn readout(&self) -> String {
        let verdict = if self.total() <= BUDGET {
            "within"
        } else {
            "over"
        };
        format!(
            "{} keys, windows of {} minutes every {} with an allowance of {} minutes: {} open per key, {} entries and {} of state, {verdict} the budget of 1 GiB.",
            grouped(u128::from(self.key_count())),
            self.size,
            self.slide,
            self.allowance,
            self.open(),
            grouped(u128::from(self.key_count() * self.open())),
            state_text(self.total())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "keys" => is(want, self.key_count() as f64),
            "size" => is(want, self.size as f64),
            "slide" => is(want, self.slide as f64),
            "bytes_max" => at_most(want, self.total() as f64),
            "allowance_min" => at_least(want, self.allowance as f64),
            _ => false,
        })
    }
}

// A late check-in through Spark's batches, in append and update mode.

/// The watermark delay of the late figure, seconds.
const LATE_DELAY: i64 = 120;
/// The tunnel's check-in, seconds after 08:00.
const LATE_EVENT: i64 = 210;
/// Batches run.
const LATE_BATCHES: usize = 12;
/// The windows drawn: their starts. Five minutes each.
const LATE_WINDOWS: [i64; 3] = [0, 300, 600];
const LATE_SIZE: i64 = 300;

/// What one run of the batches gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LateRun {
    /// (batch, window start, count) sent to the sink, in order.
    sent: Vec<(usize, i64, usize)>,
    /// Each window's count in state, and whether it is closed.
    windows: Vec<(usize, bool)>,
    /// The watermark a batch closes by and the one it drops by.
    close: Option<i64>,
    drop: Option<i64>,
    /// The late check-in: not yet arrived, counted or dropped.
    late_counted: Option<bool>,
    /// It arrived behind the watermark of its batch.
    late_behind: bool,
    /// It changed a count the sink had already been sent.
    corrected: bool,
}

/// One station's check-ins in micro-batches, with one from a tunnel.
#[derive(Clone, Debug)]
pub struct Late {
    update: bool,
    /// The batch the tunnel's check-in arrives in, from 1.
    late_batch: usize,
    /// Batches run so far.
    done: usize,
}

impl Late {
    /// The first batch whose watermark has passed the tunnel's check-in.
    const FIRST_BEHIND: usize = 7;
    /// The batch that closes the window 08:00 to 08:05.
    const CLOSES: usize = 9;

    /// `mode` (append or update) and `late` (its batch).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            update: spec.text("mode", "append") == "update",
            late_batch: stop(spec.number("late", 10.0), 1, LATE_BATCHES as i64) as usize,
            done: 0,
        }
    }

    /// The event times arriving in batch `b`.
    fn arrivals(b: usize, late_batch: usize) -> Vec<i64> {
        let base = (b as i64 - 1) * 60;
        let mut out = vec![base + 15, base + 45];
        if b == late_batch {
            out.push(LATE_EVENT);
        }
        out
    }

    /// Runs batches 1 to `done`.
    fn run(update: bool, late_batch: usize, done: usize) -> LateRun {
        let mut max: Option<i64> = None;
        let mut prev_close: Option<i64> = None;
        let mut counts = [0usize; 3];
        let mut closed = [false; 3];
        let mut run = LateRun::default();
        for b in 1..=done {
            let close = max.map(|m| m - LATE_DELAY);
            let drop = prev_close;
            let mut changed = [false; 3];
            for t in Self::arrivals(b, late_batch) {
                let start = t.div_euclid(LATE_SIZE) * LATE_SIZE;
                let dropped = drop.is_some_and(|d| start + LATE_SIZE <= d);
                if let Some(k) = LATE_WINDOWS.iter().position(|s| *s == start)
                    && !dropped
                {
                    counts[k] += 1;
                    changed[k] = true;
                }
                if b == late_batch && t == LATE_EVENT {
                    run.late_counted = Some(!dropped);
                    run.late_behind = close.is_some_and(|c| t <= c);
                    let sent_before = run.sent.iter().any(|(_, s, _)| *s == start);
                    run.corrected = update && !dropped && run.late_behind && sent_before;
                }
            }
            for (k, start) in LATE_WINDOWS.iter().enumerate() {
                let closes = !closed[k] && close.is_some_and(|c| start + LATE_SIZE <= c);
                if update {
                    if changed[k] {
                        run.sent.push((b, *start, counts[k]));
                    }
                } else if closes && counts[k] > 0 {
                    run.sent.push((b, *start, counts[k]));
                }
                if closes {
                    closed[k] = true;
                }
            }
            for t in Self::arrivals(b, late_batch) {
                max = Some(max.map_or(t, |m| m.max(t)));
            }
            prev_close = close;
            run.close = close;
            run.drop = drop;
        }
        run.windows = counts.iter().copied().zip(closed).collect();
        run
    }

    fn now(&self) -> LateRun {
        Self::run(self.update, self.late_batch, self.done)
    }

    fn mode(&self) -> &'static str {
        if self.update { "update" } else { "append" }
    }
}

impl Figure for Late {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let run = self.now();
        let mark = |w: Option<i64>| w.map_or_else(|| "none yet".to_owned(), hms);
        svg.text(
            (10.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{} mode · batch {} of {LATE_BATCHES} run",
                self.mode(),
                self.done
            ),
        );
        svg.text(
            (10.0, 32.0),
            "lf-small",
            &format!(
                "closes up to {} · drops up to {}",
                mark(run.close),
                mark(run.drop)
            ),
        );
        for (k, (count, closed)) in run.windows.iter().enumerate() {
            let x = 10.0 + k as f64 * 128.0;
            let class = if *closed { "lf-fill-good" } else { "lf-box" };
            svg.rect((x, 44.0, 122.0, 46.0), 4.0, class);
            svg.text(
                (x + 61.0, 61.0),
                "lf-mid lf-small lf-bold",
                &window_name(LATE_WINDOWS[k], LATE_SIZE),
            );
            let state = if *closed {
                format!("closed at {count}")
            } else {
                format!("open: {count} so far")
            };
            svg.text((x + 61.0, 79.0), "lf-mid lf-small", &state);
        }
        let fate = match run.late_counted {
            None => format!(
                "tunnel {}: due in batch {}",
                hms(LATE_EVENT),
                self.late_batch
            ),
            Some(true) if run.late_behind => format!(
                "tunnel {} in batch {}: behind the watermark, counted",
                hms(LATE_EVENT),
                self.late_batch
            ),
            Some(true) => format!(
                "tunnel {} in batch {}: counted",
                hms(LATE_EVENT),
                self.late_batch
            ),
            Some(false) => format!(
                "tunnel {} in batch {}: window closed, dropped",
                hms(LATE_EVENT),
                self.late_batch
            ),
        };
        let class = if run.late_counted == Some(false) {
            "lf-small lf-bad"
        } else {
            "lf-small"
        };
        svg.text((10.0, 110.0), class, &fate);
        svg.text(
            (10.0, 134.0),
            "lf-small lf-bold",
            "the sink received (latest last):",
        );
        let from = run.sent.len().saturating_sub(8);
        if run.sent.is_empty() {
            svg.text((20.0, 152.0), "lf-small lf-muted", "nothing yet");
        }
        for (i, (b, start, count)) in run.sent[from..].iter().enumerate() {
            let y = 152.0 + i as f64 * 17.0;
            let again = run.sent[..from + i].iter().any(|(_, s, _)| s == start);
            let note = if again { " (again)" } else { "" };
            svg.text(
                (20.0, y),
                "lf-small lf-mono",
                &format!(
                    "batch {b:>2}: {} = {count}{note}",
                    window_name(*start, LATE_SIZE)
                ),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "mode",
                "Output mode",
                &["append", "update"],
                usize::from(self.update),
            ),
            slider(
                "late",
                "Tunnel check-in arrives in batch",
                (1.0, LATE_BATCHES as f64, 1.0),
                self.late_batch as f64,
                self.late_batch.to_string(),
            ),
            button("next", "Next batch", self.done < LATE_BATCHES),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.update = i == 1;
        }
        if let Some(v) = action.set("late") {
            self.late_batch = stop(v, 1, LATE_BATCHES as i64) as usize;
        }
        match action.pressed() {
            Some("next") => self.done = (self.done + 1).min(LATE_BATCHES),
            Some("reset") => self.done = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let run = self.now();
        let fate = match run.late_counted {
            None => format!(
                "the tunnel's check-in has not arrived (it comes in batch {})",
                self.late_batch
            ),
            Some(true) if run.corrected => {
                "the tunnel's check-in arrived behind the watermark and corrected a count already sent"
                    .to_owned()
            }
            Some(true) => "the tunnel's check-in was counted".to_owned(),
            Some(false) => "the tunnel's check-in was dropped".to_owned(),
        };
        format!(
            "In {} mode after {}, the sink has received {}, and {fate}.",
            self.mode(),
            counted(self.done, "batch", "batches"),
            counted(run.sent.len(), "row", "rows")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.now();
        all_wanted(goal, |key, want| match key {
            "mode" => self.mode() == want,
            "corrected" => is(want, f64::from(u8::from(run.corrected))),
            "dropped" => is(want, f64::from(u8::from(run.late_counted == Some(false)))),
            _ => false,
        })
    }
}

/// What Flink does with one window: the counts of its firings, and the
/// check-ins it dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FlinkWindow {
    firings: Vec<usize>,
    dropped: usize,
}

/// Flink 2.3's event-time window starting at `start` (five minutes), with
/// bounded out-of-orderness `bound` and `lateness`, all in seconds, and
/// the watermark moved after each check-in. In milliseconds as Flink has
/// them: the watermark is max − bound − 1, the window's last instant is
/// end − 1; it fires when the watermark reaches that, fires again for
/// each element added after, and is late (dropped, state removed) when
/// that instant plus the lateness is at or before the watermark.
fn flink_window(times: &[i64], bound: i64, lateness: i64, start: i64) -> FlinkWindow {
    let end_ms = (start + 300) * 1000;
    let last = end_ms - 1;
    let mut max: Option<i64> = None;
    let mut count = 0;
    let mut fired = false;
    let mut out = FlinkWindow {
        firings: Vec::new(),
        dropped: 0,
    };
    for t in times {
        let ms = t * 1000;
        let wm = max.map(|m| m - bound * 1000 - 1);
        let mine = ms >= start * 1000 && ms < end_ms;
        if mine {
            if wm.is_some_and(|w| last + lateness * 1000 <= w) {
                out.dropped += 1;
            } else {
                count += 1;
                if fired {
                    out.firings.push(count);
                }
            }
        }
        max = Some(max.map_or(ms, |m| m.max(ms)));
        let wm = max.map(|m| m - bound * 1000 - 1);
        if !fired && wm.is_some_and(|w| last <= w) && count > 0 {
            fired = true;
            out.firings.push(count);
        }
    }
    out
}

// A stream-stream join.

/// Rows a minute on each side, the model's choice.
const JOIN_RATE: i64 = 50;
/// Now, the check-out of the marked trip and its check-in, minutes after
/// 08:00.
const JOIN_NOW: i64 = 59;
const JOIN_PAIR_IN: i64 = 0;
const JOIN_PAIR_OUT: i64 = 52;

/// Check-ins joined with check-outs, a time bound and two allowances.
#[derive(Clone, Debug)]
pub struct Join {
    /// Minutes.
    bound: i64,
    allow_in: i64,
    allow_out: i64,
}

/// What one setting of the join gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JoinState {
    watermark: i64,
    in_rows: i64,
    out_rows: i64,
    /// The marked check-out dropped as late.
    out_dropped: bool,
    /// The marked check-in already removed from state.
    in_gone: bool,
    /// The marked check-out outside the bound.
    outside: bool,
}

impl JoinState {
    fn matched(&self) -> bool {
        !self.out_dropped && !self.in_gone && !self.outside
    }

    fn rows(&self) -> i64 {
        self.in_rows + self.out_rows
    }
}

impl Join {
    /// `bound`, `in` and `out` (the allowances), in minutes.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            bound: stop(spec.number("bound", 60.0), 30, 90),
            allow_in: stop(spec.number("in", 10.0), 0, 20),
            allow_out: stop(spec.number("out", 5.0), 0, 20),
        }
    }

    /// The state at 08:59, by the rule of the lesson: one watermark for
    /// both sides, a check-in kept while its time is at or after the
    /// watermark less the bound, a check-out while its time is at or after
    /// the watermark, and a row at or before the watermark dropped on
    /// arrival. Each minute's rows are taken at that minute.
    fn state(bound: i64, allow_in: i64, allow_out: i64) -> JoinState {
        let watermark = JOIN_NOW - allow_in.max(allow_out);
        JoinState {
            watermark,
            in_rows: JOIN_RATE * (JOIN_NOW - (watermark - bound) + 1),
            out_rows: JOIN_RATE * (JOIN_NOW - watermark + 1),
            out_dropped: JOIN_PAIR_OUT <= watermark,
            in_gone: JOIN_PAIR_IN < watermark - bound,
            outside: JOIN_PAIR_OUT > JOIN_PAIR_IN + bound,
        }
    }

    /// The least state of any setting that matches the marked trip.
    fn least() -> i64 {
        let mut best = i64::MAX;
        for bound in 30..=90 {
            for a in 0..=20 {
                for b in 0..=20 {
                    let s = Self::state(bound, a, b);
                    if s.matched() {
                        best = best.min(s.rows());
                    }
                }
            }
        }
        best
    }

    fn now(&self) -> JoinState {
        Self::state(self.bound, self.allow_in, self.allow_out)
    }
}

const JX0: f64 = 40.0;
const JX1: f64 = 380.0;

/// Minutes after 08:00, from 07:00 to 09:00, across.
fn jx(m: i64) -> f64 {
    JX0 + (m.clamp(-60, 60) + 60) as f64 / 120.0 * (JX1 - JX0)
}

impl Figure for Join {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let s = self.now();
        svg.text(
            (10.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "at 08:59 · bound {} min · watermark {}",
                self.bound,
                hm(s.watermark * 60)
            ),
        );
        let axis = 176.0;
        svg.line((JX0, axis), (JX1, axis), "lf-line");
        for m in [-60, -30, 0, 30, 60] {
            let x = jx(m);
            svg.line((x, axis - 3.0), (x, axis + 3.0), "lf-line");
            svg.text((x, axis + 15.0), "lf-mid lf-small lf-muted", &hm(m * 60));
        }
        // What each side keeps.
        let keep_in = s.watermark - self.bound;
        svg.text((JX0, 40.0), "lf-small", "check-ins kept");
        svg.rect(
            (
                jx(keep_in),
                46.0,
                (jx(JOIN_NOW) - jx(keep_in)).max(2.0),
                22.0,
            ),
            3.0,
            "lf-c1",
        );
        svg.text((JX0, 102.0), "lf-small", "check-outs kept");
        svg.rect(
            (
                jx(s.watermark),
                108.0,
                (jx(JOIN_NOW) - jx(s.watermark)).max(2.0),
                22.0,
            ),
            3.0,
            "lf-c2",
        );
        svg.line(
            (jx(s.watermark), 30.0),
            (jx(s.watermark), axis + 3.0),
            "lf-accent-line",
        );
        svg.text(
            (jx(s.watermark) - 4.0, 150.0),
            "lf-end lf-small lf-accent",
            "watermark",
        );
        // The marked trip.
        let (xi, yi) = (jx(JOIN_PAIR_IN), 57.0);
        let (xo, yo) = (jx(JOIN_PAIR_OUT), 119.0);
        if s.matched() {
            svg.line((xi, yi), (xo, yo), "lf-good-line");
        }
        svg.circle(
            (xi, yi),
            5.0,
            if s.in_gone { "lf-fill-bad" } else { "lf-on" },
        );
        svg.circle(
            (xo, yo),
            5.0,
            if s.out_dropped {
                "lf-fill-bad"
            } else {
                "lf-on"
            },
        );
        let verdict = if s.matched() {
            "the marked trip is matched".to_owned()
        } else if s.outside {
            "no match: 08:52 is outside the bound".to_owned()
        } else if s.out_dropped {
            "no match: the check-out is late and dropped".to_owned()
        } else {
            "no match: the check-in was already removed".to_owned()
        };
        svg.text(
            (10.0, 218.0),
            if s.matched() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &verdict,
        );
        svg.text(
            (10.0, 238.0),
            "lf-small",
            &format!(
                "kept: {} check-ins + {} check-outs = {} rows",
                grouped(s.in_rows as u128),
                grouped(s.out_rows as u128),
                grouped(s.rows() as u128)
            ),
        );
        svg.text(
            (10.0, 258.0),
            "lf-small lf-muted",
            "dots: in at 08:00, out at 08:52 arriving 08:59",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "bound",
                "Bound",
                (30.0, 90.0, 1.0),
                self.bound as f64,
                format!("{} min", self.bound),
            ),
            slider(
                "in",
                "Check-in allowance",
                (0.0, 20.0, 1.0),
                self.allow_in as f64,
                format!("{} min", self.allow_in),
            ),
            slider(
                "out",
                "Check-out allowance",
                (0.0, 20.0, 1.0),
                self.allow_out as f64,
                format!("{} min", self.allow_out),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("bound") {
            self.bound = stop(v, 30, 90);
        }
        if let Some(v) = action.set("in") {
            self.allow_in = stop(v, 0, 20);
        }
        if let Some(v) = action.set("out") {
            self.allow_out = stop(v, 0, 20);
        }
    }

    fn readout(&self) -> String {
        let s = self.now();
        let verdict = if s.matched() {
            "the marked trip is matched"
        } else if s.outside {
            "the marked trip is not matched, its check-out being outside the bound"
        } else if s.out_dropped {
            "the marked trip is not matched, its check-out being dropped as late"
        } else {
            "the marked trip is not matched, its check-in having been removed"
        };
        format!(
            "With a bound of {} minutes and allowances of {} and {} minutes, the watermark is {}, the join keeps {} check-ins and {} check-outs, {} rows, and {verdict}.",
            self.bound,
            self.allow_in,
            self.allow_out,
            hm(s.watermark * 60),
            grouped(s.in_rows as u128),
            grouped(s.out_rows as u128),
            grouped(s.rows() as u128)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let s = self.now();
        all_wanted(goal, |key, want| match key {
            "matched" => is(want, f64::from(u8::from(s.matched()))),
            "rows_max" => at_most(want, s.rows() as f64),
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
        let id = format!("streaming.windows.{key}");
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
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        all.push_str(&options.join("\n"));
                    }
                }
            }
            all.push('\n');
        }
        all.replace('\u{202f}', " ")
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = windows();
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
        assert!(!text.contains("\\n"), "an escaped newline");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 4);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!(numbers, 5);
    }

    #[test]
    fn windows_hold_what_spark_says() {
        // 08:07:30 in 10 minutes every 4: the windows from 08:00 and 08:04.
        assert_eq!(
            windows_holding(HOLD_AT, HOLD_SIZE, HOLD_SLIDE),
            vec![0, 240]
        );
        assert_eq!(
            windows_holding(HOLD_AT + 60, HOLD_SIZE, HOLD_SLIDE),
            vec![0, 240, 480]
        );
        // Ends are exclusive: 08:05 is in 08:05–08:10 only.
        assert_eq!(windows_holding(300, 300, 300), vec![300]);
        // Ten minutes every five: two windows.
        assert_eq!(windows_holding(420, 600, 300), vec![0, 300]);
        let lesson = windows();
        assert_eq!(asked(&lesson, "windows"), 2.0);
        let text = words(&lesson);
        assert!(text.contains("the windows 08:00–08:10 and 08:04–08:14. That is 2."));
        assert!(text.contains("one at 08:08:30 is in 3."));
        assert!(text.contains("after 07:57:30 and at or before 08:07:30"));
    }

    #[test]
    fn sessions_merge_as_spark_merges_them() {
        let before = sessions(&SESS_TIMES, SESS_GAP);
        assert_eq!(before.len(), 3);
        assert_eq!(
            before[0],
            Session {
                start: 0,
                end: 540,
                count: 2
            }
        );
        let mut late = SESS_TIMES.to_vec();
        late.push(SESS_LATE);
        let after = sessions(&late, SESS_GAP);
        assert_eq!(after.len(), 2);
        assert_eq!(after[0].end, 20 * 60);
        assert_eq!(after[0].count, 5);
        // Exactly a gap apart is one session; a second more is two.
        assert_eq!(sessions(&[0, 300], 300).len(), 1);
        assert_eq!(sessions(&[0, 301], 300).len(), 2);
        let lesson = windows();
        assert_eq!(asked(&lesson, "sessions"), 2.0);
        let text = words(&lesson);
        assert!(text.contains("Three sessions are open."));
        assert!(text.contains("08:00–08:09 (2), 08:12–08:20 (2), 08:27–08:32 (1)"));
        assert!(text.contains("bridged them: 08:00–08:20 (5), 08:27–08:32 (1)"));
    }

    #[test]
    fn the_state_arithmetic() {
        assert_eq!(open_per_key(5, 5, 10), 3);
        assert_eq!(open_per_key(ENT_SIZE, ENT_SLIDE, ENT_ALLOWANCE), 15);
        assert_eq!(open_per_key(10, 4, 0), 3);
        let lesson = windows();
        assert_eq!(asked(&lesson, "entries"), 60_000.0);
        let text = words(&lesson);
        assert!(text.contains("4 000 × 15 = 60 000"));
        assert!(text.contains("10 per gate, 40 000"));
        assert!(text.contains("that is 11.4 MiB"));
        // The budget: 53 windows of 100 000 keys fit in 1 GiB.
        let best = StateSize::largest_allowance(BUDGET_KEYS, 10, 1);
        assert_eq!(best, 43);
        assert!(StateSize::state_bytes(BUDGET_KEYS, 10, 1, 43) <= BUDGET);
        assert!(StateSize::state_bytes(BUDGET_KEYS, 10, 1, 44) > BUDGET);
        assert_eq!(StateSize::largest_allowance(BUDGET_KEYS, 10, 10), 520);
        assert!(text.contains(
            "an allowance of 43 gives 1 060 000 000 bytes, one more minute gives 1 080 000 000."
        ));
        assert!(text.contains(
            "100 000 × 200 B = 20 000 000 bytes, and 1 GiB, 1 073 741 824 bytes, holds 53"
        ));
        assert!(text.contains("an allowance of 520 minutes"));
    }

    #[test]
    fn the_assign_goal() {
        let lesson = windows();
        let (mut f, want) = goal(&lesson, "triple");
        assert!(!f.reached(&want));
        f.act(&choose("kind", 1));
        f.act(&set("size", 10.0));
        f.act(&set("slide", 4.0));
        assert!(!f.reached(&want), "2 or 3 is not 3");
        assert!(f.readout().contains("2 or 3 times"));
        f.act(&set("size", 15.0));
        f.act(&set("slide", 5.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("every touch is counted in 3 windows"));
        f.act(&choose("kind", 0));
        assert!(!f.reached(&want));
    }

    #[test]
    fn the_assign_draws_its_windows() {
        let mut f = Assign::new(&fig("win-assign"));
        // Tumbling 10: windows 08:00, 08:10, 08:30, 08:50.
        assert_eq!(f.drawn().len(), 4);
        assert!(f.readout().contains("4 windows holding 2, 2, 3, 3 touches"));
        f.act(&choose("kind", 2));
        f.act(&set("gap", 6.0));
        assert!(f.reached("sessions=3"));
        f.act(&set("gap", 5.0));
        assert!(f.reached("sessions=4"));
        f.act(&set("gap", 2.0));
        assert!(f.reached("sessions=8"));
        // The slide keeps to six rows and to the size.
        f.act(&choose("kind", 1));
        f.act(&set("size", 30.0));
        f.act(&set("slide", 1.0));
        assert_eq!(f.slide, 5);
        assert!(f.drawn().iter().all(|w| w.row < 6));
        f.act(&set("size", 4.0));
        assert_eq!(f.slide, 4);
        assert!(f.draw().contains("lf-c2"));
    }

    #[test]
    fn the_state_goal() {
        let lesson = windows();
        let (mut f, want) = goal(&lesson, "budget");
        assert!(!f.reached(&want));
        f.act(&set("allowance", 44.0));
        assert!(!f.reached(&want));
        assert!(f.draw().contains("over the budget"));
        f.act(&set("allowance", 43.0));
        assert!(f.reached(&want));
        assert!(f.readout().contains("53 open per key"));
        f.act(&set("slide", 10.0));
        assert!(!f.reached(&want), "the slide must stay");
        f.act(&set("slide", 1.0));
        f.act(&choose("keys", 3));
        assert!(!f.reached(&want));
        assert!(f.draw().replace('\u{202f}', " ").contains("1 000 000 keys"));
    }

    #[test]
    fn the_batches_close_and_drop() {
        // Batch 7 is the first whose close watermark has passed 08:03:30.
        let at = |b: usize| Late::run(true, b, LATE_BATCHES);
        assert!(!at(Late::FIRST_BEHIND - 1).late_behind);
        assert!(at(Late::FIRST_BEHIND).late_behind);
        for b in Late::FIRST_BEHIND..=Late::CLOSES {
            assert!(at(b).corrected, "batch {b}");
        }
        assert!(!at(Late::FIRST_BEHIND - 1).corrected);
        assert_eq!(at(Late::CLOSES + 1).late_counted, Some(false));
        // Append: the window is written once, in batch 9, with the late one.
        let append = Late::run(false, Late::CLOSES, LATE_BATCHES);
        let first: Vec<_> = append.sent.iter().filter(|(_, s, _)| *s == 0).collect();
        assert_eq!(first, vec![&(Late::CLOSES, 0, 11)]);
        assert!(!append.corrected);
        let append_late = Late::run(false, Late::CLOSES + 1, LATE_BATCHES);
        assert_eq!(append_late.late_counted, Some(false));
        assert!(append_late.sent.contains(&(Late::CLOSES, 0, 10)));
        // The window 08:00–08:05 closes in batch 9 and not before.
        let close_8 = Late::run(false, 12, 8);
        assert!(!close_8.windows[0].1);
        let close_9 = Late::run(false, 12, 9);
        assert!(close_9.windows[0].1);
    }

    #[test]
    fn the_late_goal() {
        let lesson = windows();
        let (mut f, want) = goal(&lesson, "correct");
        assert!(!f.reached(&want));
        f.act(&set("late", 8.0));
        for _ in 0..8 {
            f.act(&press("next"));
        }
        assert!(!f.reached(&want), "append corrects nothing");
        f.act(&choose("mode", 1));
        assert!(f.reached(&want));
        assert!(f.readout().contains("corrected a count already sent"));
        assert!(f.draw().contains("(again)"));
        f.act(&set("late", 10.0));
        f.act(&press("next"));
        f.act(&press("next"));
        assert!(f.reached("dropped=1"));
        assert!(f.draw().contains("dropped"));
        f.act(&press("reset"));
        assert!(f.draw().contains("nothing yet"));
    }

    #[test]
    fn flink_fires_three_times() {
        let w = flink_window(&FL_TIMES, FL_BOUND, FL_LATENESS, 0);
        assert_eq!(w.firings, vec![1, 2, 3]);
        assert_eq!(w.dropped, 1);
        // With no allowed lateness, one result and three dropped.
        let none = flink_window(&FL_TIMES, FL_BOUND, 0, 0);
        assert_eq!(none.firings, vec![1]);
        assert_eq!(none.dropped, 3);
        let lesson = windows();
        assert_eq!(asked(&lesson, "flink"), 3.0);
        let text = words(&lesson);
        assert!(text.contains("08:06:20 moves it to 08:05:20"));
        assert!(text.contains("08:08:30 moves the watermark to 08:07:30"));
        assert!(text.contains("with counts 1, 2, 3"));
        assert!(text.contains("counts 6 check-ins that were 3"));
    }

    #[test]
    fn the_join_keeps_what_can_still_match() {
        let s = Join::state(52, 8, 0);
        assert!(s.matched());
        assert_eq!(s.watermark, 51);
        assert_eq!(s.rows(), 3_500);
        assert_eq!(Join::least(), 3_500);
        // One minute less of either and the trip is lost.
        assert!(Join::state(51, 8, 0).outside);
        assert!(Join::state(52, 7, 0).out_dropped);
        assert!(!Join::state(52, 0, 7).matched());
        // The smaller allowance costs nothing; above the larger it does.
        assert_eq!(Join::state(52, 8, 8).rows(), 3_500);
        assert!(Join::state(52, 9, 8).rows() > 3_500);
        // A long bound with a short allowance: the check-in survives but
        // the check-out is late.
        assert!(Join::state(90, 0, 0).out_dropped);
        // The guide's example.
        assert_eq!(ad_rows(), 7_416_000);
        let lesson = windows();
        assert_eq!(asked(&lesson, "buffered"), 7_416_000.0);
        let text = words(&lesson);
        assert!(text.contains("500 × 14 400 s = 7 200 000"));
        assert!(text.contains("20 × 10 800 s = 216 000"));
        assert!(text.contains("for 2 + 1 hours and clicks for 3, 5 616 000"));
        assert!(text.contains("8 minutes on the larger side, 3 500 rows"));
    }

    #[test]
    fn the_join_goal() {
        let lesson = windows();
        let (mut f, want) = goal(&lesson, "join");
        assert!(!f.reached(&want));
        assert!(
            f.reached("matched=1"),
            "the start matches, with too much state"
        );
        f.act(&set("bound", 52.0));
        f.act(&set("in", 3.0));
        f.act(&set("out", 8.0));
        assert!(f.reached(&want));
        assert!(f.draw().contains("lf-good-line"));
        f.act(&set("out", 7.0));
        assert!(!f.reached(&want));
        assert!(f.readout().contains("dropped as late"));
        f.act(&set("out", 8.0));
        f.act(&set("bound", 51.0));
        assert!(f.draw().contains("outside the bound"));
    }

    #[test]
    fn times_read_right() {
        assert_eq!(hms(-150), "07:57:30");
        assert_eq!(hm(SESS_LATE), "08:08");
        assert_eq!(window_name(240, 600), "08:04–08:14");
        assert_eq!(capital(&number_word(3)), "Three");
        assert_eq!(times_word(2), "twice");
    }
}
