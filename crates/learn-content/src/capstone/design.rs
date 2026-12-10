//! Lesson 1 of the capstone: the design document, written before the
//! code, with Drukte's as the worked example.
//!
//! Its figures: the envelope (Drukte's inputs as sliders: mean and peak
//! rates, bytes a day and after a retention, files a day); a request's
//! latency budget (three stages convolved exactly, the whole's
//! percentiles against the sum of the stages'); a fan-out to k shards
//! (the chance of one slow answer, computed and drawn from a fixed
//! generator); and the milestones of the build as cards to switch off
//! until the plan fits the hours.
//!
//! Read on 9 December 2026: Malte Ubl, "Design Docs at Google" (2020);
//! "Site Reliability Engineering", chapter 4; "The Site Reliability
//! Workbook", chapter 2; Michael Nygard, "Documenting Architecture
//! Decisions" (2011); Dean and Barroso, "The Tail at Scale",
//! Communications of the ACM 56(2), February 2013.

use std::collections::BTreeMap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![design()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cdes-envelope" => Box::new(Envelope::new(spec)),
        "cdes-budget" => Box::new(Budget::new(spec)),
        "cdes-fanout" => Box::new(Fanout::new(spec)),
        "cdes-scope" => Box::new(Scope::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn design() -> Lesson {
    let env = Envelope::new(&fig("cdes-envelope"));
    let year = Envelope::new(&fig("cdes-envelope").set("days", 365));
    let budget_start = Budget::new(&fig("cdes-budget"));
    let split = Budget::split_example();
    let two = two_stage_p99(&[(10, 98), (100, 2)]);
    let stall = two_stage_p99(&[(10, 991), (200, 9)]);
    let fan_paper = fan_slow(100, 0.01);
    let fan_big = fan_slow(2000, 0.0001);
    let scope_start = Scope::new(&fig("cdes-scope"));
    Lesson::new("capstone", "design", "Design: the write-up before the code", 30)
    .summary("Write a design document for one system: goals and non-goals, objectives as numbers, estimates on the back of an envelope, a latency budget that respects how percentiles combine, the alternatives you turned down, and milestones that fit the hours.")
    .text(
        r#"
This course has no answer at the back. You design one system, build it from the pieces of the last three stages, measure it, break it on purpose and write it up. The first piece of work is not code. It is a document of a few pages that says what the system must do, in numbers, and how you mean to get there.

Malte Ubl's "Design Docs at Google" (2020) lists what such a document is for. The first item: "Early identification of design issues when making changes is still cheap." A wrong number in a paragraph costs a minute; the same wrong number in a table format, a partitioning and a server costs a week. The document also finds the hard part before the code does, because writing the arithmetic down shows which part of the budget is tight. And the last item of his list: it "Acts as a summary artifact in the technical portfolio" of whoever wrote it. For you that is literal. Someone who hires will read the design and the report long before the code.

He is as clear about when not to write one: if a document "basically says 'This is how we are going to implement it' without going into trade-offs, alternatives, and explaining decision making", then "it would probably have been a better idea to write the actual program right away." A document earns its place where the solution is not obvious. Yours is: four objectives that pull against each other.

**The worked example of the whole course is Drukte** ("how busy"): it forecasts how busy each of 400 stations of a public-transport network will be in each hour, from the check-in events of the gates. Its numbers are choices fixed for this course, not measurements. The model is deliberately small, an average for each station and hour of the week, later a regression: the course is about the system around a model. You may build Drukte, or a system of your own of the same shape: events in, a table, a nightly model, an answer, a dashboard.
"#,
    )
    .text(
        r#"
Ubl's sections, in his order: **context and scope**, **goals and non-goals**, **the actual design**, **alternatives considered**, **cross-cutting concerns**. To his list this lesson adds what a system with objectives needs: requirements as numbers, estimates, budgets, risks, a measurement plan and milestones. Each part below comes with Drukte's text, as you would write it.

**Context.** His words: "a very rough overview of the landscape", and "This isn't a requirements doc." Three sentences are enough:

> Gates at 400 stations send a check-in event for every card that passes, 2 400 000 a day. Planners and travellers want to know how busy a station will be at a given hour of the week. Drukte turns the events into a table, a nightly forecast and an answer within 200 ms.

**Goals and non-goals.** A goal says what will be true when the work is done. A **non-goal**, in Ubl's words, is one of the "things that could reasonably be goals, but are explicitly chosen not to be goals". It is not a goal negated ("the system will not lose data" is a requirement, badly phrased). It is a thing someone could fairly ask for and will not get:

> Goals: a forecast of check-ins for every station and hour of the week, from a model trained every night on a fixed snapshot of the table; every event queryable within minutes; the answer within 200 ms.
> Non-goals: no forecasts for single vehicles or platforms; no exactly-once delivery across the loss of a whole machine room; no forecasts for events the network has not seen, such as a match or a strike; no user accounts.

Each non-goal closes a door that would otherwise cost a week: a reviewer who wanted forecasts per vehicle learns it now, not at the demonstration.
"#,
    )
    .choice(
        "nongoal",
        "Which of these is a non-goal in the sense of the design document, for Drukte?",
        &[
            "\"Drukte will not lose check-in events.\"",
            "\"Drukte will not forecast how full a single train or bus will be.\"",
            "\"Drukte will not be slow.\"",
            "\"Drukte will not forecast the weather.\"",
        ],
        1,
        "A non-goal is something one could reasonably want from this system and will not get. A forecast per vehicle is exactly that: it is the next thing a planner would ask for, and it would need vehicle data, another model and another table. Writing it down ends the discussion before it costs anything.

\"Will not lose events\" and \"will not be slow\" are goals turned inside out, and the second is not even a number: they belong in the requirements, as an objective each. The weather is not a non-goal either: nobody would reasonably expect it of a forecast of check-ins, so writing it down tells the reader nothing.",
    )
    .text(
        r#"
**Requirements as numbers.** The vocabulary is that of "Site Reliability Engineering", chapter 4, "Service Level Objectives". An **indicator** (SLI) is "a carefully defined quantitative measure of some aspect of the level of service that is provided". An **objective** (SLO) is "a target value or range of values for a service level that is measured by an SLI", and the chapter adds that SLOs "should specify how they're measured and the conditions under which they're valid".

"The Site Reliability Workbook", chapter 2, "Implementing SLOs", recommends one form for the indicator: "the number of good events divided by the total number of events", so that it runs from 0% ("nothing works") to 100% ("nothing is broken"). Each indicator is then a ratio, measured at a stated place, and each objective a target for that ratio over a window. Drukte's four:

- **Freshness.** Good: an event queryable in `trips_events` within 5 minutes of its `event_time`. All: events committed. Measured at the table, from the time each commit becomes visible to a reader against the event times it holds; an event that never lands is caught by comparing the gates' counts with the table's. Objective: 99%.
- **Serving latency.** Good: a request answered within 200 ms. All: requests received. Measured at the server, and checked from the load tester's side. Objective: 99%.
- **Availability.** Good: a request answered without an error. All: requests received. Measured at the server. Objective: 99.5% over 30 days.
- **Training.** Good: a day whose new model, trained on the snapshot of 00:00, is published by 06:00. All: days. Objective: 30 days out of 30, an absolute that chapter 4 advises against ("Avoid absolutes"), kept because a missed day is cheap: a missed day serves yesterday's model and says so.

The place matters. The chapter notes that measuring only at the server "can miss a range of problems that affect users": a request lost in the network never reaches the server's counters. And the objective is a budget as much as a target. Over 30 days, 99.5% allows 0.5% of the time, or of the requests, to go wrong: that is the **error budget**, priced in the lesson on operations.

Latency is a percentile, not an average: "Most metrics are better thought of as distributions rather than averages", says chapter 4. In this course the **99th percentile** of a set of times is the smallest time that at least 99% of them do not exceed.
"#,
    )
    .number(
        "badmin",
        "Drukte's availability objective is 99.5% over 30 days. If traffic were even over the 30 days, how many minutes of complete outage would use up the whole budget?",
        allowed_minutes(0.995, 30.0),
        "minutes",
        &format!(
            "30 days are 30 × 24 × 60 = 43 200 minutes, and 0.5% of them is {} minutes: three and a half hours a month. The same objective at 99.9% allows 43 minutes, and at 99% allows {}.

Traffic is not even: an outage at the peak hour spends the budget faster than one at night, because the budget counts requests, not minutes. That arithmetic comes back in the lesson on operations.",
            tidy(allowed_minutes(0.995, 30.0), 1),
            tidy(allowed_minutes(0.99, 30.0), 1),
        ),
    )
    .hint("Count the minutes in 30 days first. The budget is the 0.5% that may fail.")
    .text(
        &format!(
            r#"
**Estimates on the back of an envelope.** Before choosing anything, work out how big the problem is. Two rules make an estimate useful. Write its inputs down, so that a reader can disagree with one input instead of with the whole result. And keep one significant digit in what you conclude, because the inputs are not better than that: "about 30 events a second", not 27.78.

Drukte's inputs, all the example's choices: 2 400 000 events a day; the busiest hour carries 10% of the day; an event is about 100 bytes as a record; the table compresses it 5 times (columns of repeated station ids and close timestamps compress well, as *Compression: what it costs and what it saves* showed; 5 is a choice, to be measured); the table keeps everything.

```
mean rate   2 400 000 / 86 400 s            = {} events/s     about 30
peak rate   2 400 000 × 0.10 / 3 600 s     = {} events/s     about 70
raw bytes   2 400 000 × 100 B              = {} a day        about 0.2 GB
            × 365                          = {} a year
stored      a year / 5                     = {} a year     about 20 GB
requests    peak                           = 50 /s
```

Two conclusions fall out before any design. One machine can take this: 70 small records a second is nothing for a log or a table. And the hard part is not the volume. It is time: five minutes from a gate to a table, 200 ms for an answer, six hours for a model.
"#,
            tidy(env.mean_rate(), 2),
            tidy(env.peak_rate(), 2),
            size(env.raw_day()),
            size(env.raw_day() * 365.0),
            size(year.stored()),
        ),
    )
    .figure(
        fig("cdes-envelope"),
        &format!(
            "Drukte's day, from the example's inputs: events a day, the peak hour's share, the compression of the table and how long it keeps the events. The bars are the rate in each hour, with the peak at 08:00 and the rest spread evenly; the dashed line is the mean. Below: bytes a day, what the retention holds against a disk of {} GB set aside for the table (the example's choice), and the files a day when the writer commits every {} s, one file a commit at least.",
            tidy(env.disk / 1e9, 0),
            tidy(env.commit, 0),
        ),
    )
    .goal(
        "peak4",
        "A planner says the peak is \"about four times the average\". Find the smallest share of the day in the peak hour that makes the peak rate at least four times the mean rate.",
        fig("cdes-envelope"),
        "peakx_min=4&share_max=16.7",
        &format!(
            "The ratio of peak to mean is the share times 24: the peak hour carries a share s of the day in one hour, and the mean spreads the whole day over 24. Four times needs s = 4 ÷ 24 = 16.7%, and the slider's 16.7% gives {}. Drukte's 10% gives 2.4.

This is why the peak, not the mean, sizes a system. A writer, a topic and a server must keep up with the busiest hour; at a 16.7% peak, 2 400 000 events a day is {} events a second at 08:00, though the day averages {}.",
            tidy(0.167 * 24.0, 3),
            tidy(2_400_000.0 * 0.167 / 3600.0, 1),
            tidy(env.mean_rate(), 1),
        ),
    )
    .hint("The peak rate is the share of the day divided by one hour; the mean is the whole day divided by 24 hours. Their ratio does not depend on the events a day.")
    .about(
        "yearbytes",
        "With Drukte's inputs (2 400 000 events a day of 100 bytes, compressed 5 times in the table), how many gigabytes (10⁹ bytes) does the table hold after one year?",
        year.stored() / 1e9,
        0.2,
        "GB",
        &format!(
            "2 400 000 × 100 B = 240 MB a day raw; a fifth of it, 48 MB, stored; × 365 = {} GB. On the envelope: about 20 GB.

Find the retention at which the table passes the {} GB disk in the figure: {} days at 5 times, but already {} days with no compression. A forecast of hour-of-week averages needs perhaps a year of history; keeping five years is a choice with a price, and the document should say which you made.",
            tidy(year.stored() / 1e9, 2),
            tidy(env.disk / 1e9, 0),
            grouped(u128::from(Envelope::first_over_days(2, &env))),
            grouped(u128::from(Envelope::first_over_days(0, &env))),
        ),
    )
    .with(fig("cdes-envelope"))
    .hint("Bytes a day, divided by the compression, times 365.")
    .text(
        r#"
**Budgets.** An objective is met by every stage of a path together, so split it among them and give each stage its share before you build it. A stage that cannot keep to its share is the hard part.

Drukte's freshness of 5 minutes, along the data path, split as the example's choice:

```
gate to topic        up to   5 s    the gate's producer sends at once
topic to batch       up to  60 s    the writer collects a batch for one commit interval
batch to commit      up to  20 s    write the files, commit the table
commit to visible    up to  60 s    a reader picks up the new version
total                       145 s   of 300: the rest is margin
```

These are upper bounds, and upper bounds add: if no stage ever takes longer than its share, the path never takes longer than the sum.

The 200 ms of a request is split the same way, over the network, the queue and look-up in the server, and encoding the answer. But there the shares are **percentiles**, and percentiles do not add. The 99th percentile of a sum is the sum of the 99th percentiles only when the stages **move together**, when a slow moment for one is a slow moment for all. When they are independent, the 1% slow requests of one stage seldom meet the 1% of the next, and the whole is usually faster than the sum. Usually, not always: a stage that stalls 0.9% of the time has a fast 99th percentile and hides its stall, and two such stages in a row stall 1.8% of the time between them.

The only safe way to combine stages is the distribution itself: the distribution of a sum of independent stages is the convolution of theirs.
"#,
    )
    .number(
        "p99two",
        "Two stages in a row are independent. Each takes 10 ms with probability 0.98 and 100 ms with probability 0.02, so each has a 99th percentile of 100 ms. What is the 99th percentile of the two together, in ms?",
        f64::from(two),
        "ms",
        &format!(
            "The sum takes 20 ms when both are fast, 0.98² = 0.9604 of the time; 110 ms when exactly one is slow, 2 × 0.98 × 0.02 = 0.0392; and 200 ms when both are, 0.0004. Up to 20 ms holds 96.04% of requests, short of 99%; up to 110 ms holds 99.96%. So the 99th percentile is {two} ms, not the 200 ms the stages' percentiles add up to.

Now turn it round. Each stage takes 10 ms with probability 0.991 and 200 ms with probability 0.009: each 99th percentile is 10 ms, and their sum 20 ms. But both are fast only 0.991² = 98.2% of the time, so the whole's 99th percentile is {stall} ms. Splitting a budget by percentiles is a heuristic that usually leaves margin; the convolution is the check.",
        ),
    )
    .hint("List the three outcomes of the sum (both fast, one slow, both slow) with their probabilities, then add them up from the fastest until you reach 99%.")
    .figure(
        fig("cdes-budget"),
        &format!(
            "A forecast request in three stages, each with a median you set and a shape: **tight**, a **long tail** (8 times the median at the top 2%), or a **rare stall** (20 times the median 0.9% of the time). Press a stage to choose it. The figure convolves the three exactly on a 1 ms grid when they are independent, or adds their quantiles when they move together, and draws the whole's percentiles against the sum of the stages' and against the budget of 200 ms. It starts at the example's first guess: the whole's 99th percentile is {} ms and the stages' sum to {} ms.",
            budget_start.whole_p99(),
            budget_start.sum_p99(),
        ),
    )
    .goal(
        "budgetsplit",
        "With the stages independent, find medians and shapes for which the stages' 99th percentiles add up to more than 200 ms, yet the whole request meets 200 ms at its 99th percentile.",
        fig("cdes-budget"),
        "together=0&sum_min=201&p99_max=200",
        &format!(
            "One split that does it: network long-tailed with a median of {} ms, queue and look-up long-tailed at {} ms, encode tight at {} ms. The stages' 99th percentiles sum to {} ms, over budget, but the whole's 99th percentile is {} ms: the rare slow network and the rare slow look-up seldom happen to the same request.

Switch to **move together** with the same stages and the whole's 99th percentile becomes the sum, {} ms. Which one holds for Drukte is a fact about Drukte, not a choice: a garbage-collection pause or a busy neighbour on the server slows the queue and the encoding at once. Write in the document which you assumed, and measure the whole as well as the parts.",
            split.stages[0].0,
            split.stages[1].0,
            split.stages[2].0,
            split.sum_p99(),
            split.whole_p99(),
            split.sum_p99(),
        ),
    )
    .hint("Long tails make the stages' 99th percentiles large while most requests stay fast. Lower the medians until the whole is under 200 ms, and keep an eye on the sum.")
    .text(
        &format!(
            r#"
**Fan-out.** A request that asks k parts and waits for all of them waits for the slowest. If each part is slower than its own 99th percentile with chance 0.01, independently, the chance that at least one of k is slow is

```
P(at least one slow) = 1 − 0.99ᵏ
```

Dean and Barroso put it with numbers in "The Tail at Scale" (Communications of the ACM, February 2013): "consider a system where each server typically responds in 10ms but with a 99th-percentile latency of one second", and "If a user request must collect responses from 100 such servers in parallel, then 63% of user requests will take more than one second." Check it: 1 − 0.99¹⁰⁰ = {}. Their Table 1 measured a real Google service: the 99th percentile for one random leaf to finish was 10 ms, for all leaves 140 ms, and for 95% of them 70 ms, so "waiting for the slowest 5% of the requests to complete is responsible for half of the total 99%-percentile latency".

Drukte's answer reads one row of one model, so its request does not fan out. Its training job does, over the files of a snapshot, and so will any design of yours that splits a table into shards to answer one question. Every shard you add is another chance to be the slow one.
"#,
            percent(fan_paper),
        ),
    )
    .figure(
        fig("cdes-fanout"),
        "A request sent to k shards, each of which answers in 5 ms plus a random wait with an exponential distribution, the model's choice of shape; its mean is set by the pick. A shard is slow when it is slower than its own 99th percentile. The curve is the chance that a request meets at least one slow shard; **Send 10 000 requests** draws them from a fixed generator and counts.",
    )
    .goal(
        "fan10",
        "Find the largest number of shards at which fewer than 10% of requests meet a slow shard.",
        fig("cdes-fanout"),
        "slow_max=0.1&next_over=1",
        &format!(
            "k = 10: 1 − 0.99¹⁰ = {}, and at 11 it is {}. Solve 0.99ᵏ = 0.9 for k: ln 0.9 ÷ ln 0.99 = {}. Ten shards is not many, and the curve does not care how fast a shard is: the mean wait changes the milliseconds of the whole's 99th percentile, but the chance of meeting a slow shard is fixed by k and the 1%.

What changes the curve is the 1%: a fan-out of k that wants the whole to meet a 99th percentile needs each shard to meet roughly its 1 − 0.01 ÷ k quantile. That is why Dean and Barroso turn to hedged requests and other ways of living with the tail rather than removing it.",
            percent(fan_slow(10, 0.01)),
            percent(fan_slow(11, 0.01)),
            tidy(0.9_f64.ln() / 0.99_f64.ln(), 2),
        ),
    )
    .hint("Move k until the chance passes 10%, then step back one.")
    .about(
        "fanslow",
        "The paper's second example: each server is slower than one second for only 1 request in 10 000, and a request collects answers from 2 000 servers. What share of requests take more than a second, in percent?",
        fan_big * 100.0,
        0.3,
        "%",
        &format!(
            "1 − 0.9999²⁰⁰⁰ = {}. The paper says \"almost one in five user requests\", and the arithmetic agrees. A tail of one in ten thousand, which no dashboard of one server would show, becomes the experience of a fifth of the users.

A useful approximation for small p: 1 − (1 − p)ᵏ ≈ 1 − e^(−kp), here 1 − e^(−0.2) = 18.1%. When kp is small the answer is close to kp itself; when kp nears 1 it is not.",
            percent(fan_big),
        ),
    )
    .hint("The chance that all 2 000 are fast is 0.9999²⁰⁰⁰.")
    .text(
        r#"
**The design** is one diagram: boxes are processes, arrows are named interfaces, and each arrow says what it promises: order, delivery, schema, latency. "In many docs a system-context-diagram can be very useful," says Ubl. Drukte's:

```
gate simulator --(1) append--> log: checkins --(2) poll--> table writer
table writer --(3) commit--> table: trips_events
trips_events --(4) snapshot at 00:00--> training job --(5) publish--> registry
registry --(6) newest model--> forecast server --(7) GET /forecast--> client
```

1. **append**: one record a check-in, `{trip_id, card_id, station_id, event_time, kind}`, keyed by `station_id`; order kept within a station, not across stations; at least once.
2. **poll**: batches from the writer's committed offset; at least once.
3. **commit**: atomic; records the offsets it covers, so a repeated batch adds nothing; visible within the freshness budget.
4. **snapshot**: one fixed version of the table, named in the model's lineage, repeatable while retention keeps its files.
5. **publish**: atomic, with a version, a checksum and the lineage; by 06:00.
6. **newest model**: read by the server at start and when a new one appears; the old one stays in service when none does.
7. **forecast**: an answer within 200 ms at the 99th percentile, with the model version that gave it; a refusal, not a late answer, under overload.

Each promise is a contract a test can check, and each comes back in the lessons that follow: (1) to (4) in the data path, (4) and (5) in the training path, (6) and (7) in the serving path.
"#,
    )
    .text(
        r#"
**Alternatives considered.** Ubl calls this section "one of the most important ones as it shows very explicitly why the selected solution is the best". Each alternative is something that could reasonably have worked, turned down for a stated reason tied to a goal:

- **A batch every hour instead of a stream.** Simpler, and the forecast itself would not notice. Turned down: an event that arrives just after a batch waits an hour, against a freshness objective of 5 minutes.
- **A database instead of a table format.** At Drukte's size a database would cope: 20 GB a year is small. Turned down because training must read the table as it was at 00:00 and repeat that read weeks later, which a table format gives as a snapshot by version (*Snapshots and time travel*), and because the build reuses your table of stage two. The price, stated: a commit a minute makes small files, which need compaction.
- **Training on every commit instead of nightly.** A model of hour-of-week averages barely moves in a minute, and 1 440 trainings a day would buy nothing the objective asks for.

The short form of one such decision is Michael Nygard's **architecture decision record** ("Documenting Architecture Decisions", 2011): one or two pages, kept in the repository, with five parts. **Title**, a short noun phrase. **Context**, "the forces at play". **Decision**, "our response to these forces", in full sentences. **Status**, proposed or accepted, later perhaps superseded, never deleted: it is "still relevant to know that it *was* the decision". **Consequences**, "the resulting context, after applying the decision", good and bad.

> **ADR 3. Train once a night on the snapshot of 00:00.** Context: the forecast is an average by station and hour of the week; planners look a day ahead. Decision: we train once a night on version n of `trips_events` at 00:00 and publish by 06:00. Status: accepted. Consequences: the model is up to 30 hours behind the newest event; a run can be repeated from its lineage; a failed night serves yesterday's model.
"#,
    )
    .multi(
        "reasons",
        "You write the alternatives section of Drukte's document. Which of these are reasons that turn an alternative down as the section should?",
        &[
            "\"Hourly batches: an event arriving just after a batch would wait up to an hour, against the 5-minute freshness objective.\"",
            "\"A database: databases are old-fashioned.\"",
            "\"Training on every commit: 1 440 runs a day for a model of hour-of-week averages that barely changes, with no objective that asks for it.\"",
            "\"Kafka instead of my own log: Kafka is what big companies use.\"",
            "\"A database: training must re-read the table as it was at 00:00 weeks later; a table format gives that as a version, a database would need a copy kept each night or system-versioned tables.\"",
        ],
        &[0, 2, 4],
        "A reason that turns an alternative down names a goal or an objective the alternative fails, or a cost it brings, so that a reader who disagrees knows what to argue with. The hourly batch fails a number. Training on every commit costs work that no objective asks for. The database fails a requirement of training and the document says what the alternative would need instead.

\"Old-fashioned\" and \"what big companies use\" are not reasons: they would turn down anything or nothing. Had the database been turned down for scale, that would have been wrong too: the envelope says 20 GB a year, which any database holds.",
    )
    .text(
        &format!(
            r#"
**Risks, and the cheapest experiment.** List what could make the design fail, and for the worst one the cheapest experiment that could show it, done first. Drukte's worst risk is that commits every minute are too slow or leave the table too slow to read: {} commits a day, each a small file. The experiment takes an afternoon: commit a batch of 4 000 synthetic rows (a minute at the peak) in a loop, 1 440 times, and measure the commit time and the time to scan the resulting day. Written before running it: the design fails if a commit's 99th percentile is over 20 s, its share of the freshness budget.

**The measurement plan.** For each objective: what is measured, where, under what load, and what result counts as failure, all written *before* measuring, so that the result cannot move the line. For serving latency: the server's histogram of times and the load tester's own, at an open-loop 50 requests a second for 10 minutes after a minute of warm-up; failure is more than 1% of requests over 200 ms. The other three in the same form.

**Milestones.** Cut so that the first carries one record end to end: one check-in typed by hand goes into the log, the writer commits it, a job fits a model on that one row, the registry publishes it, and the server answers with it. Every part is a stub, but the path is whole, and every later milestone makes one part real without breaking it. Alistair Cockburn calls this a **walking skeleton**. Then cut the scope to the hours there are: this course is 40.
"#,
            grouped(86_400 / 60),
        ),
    )
    .figure(
        fig("cdes-scope"),
        &format!(
            "Drukte's build as milestones, with the example's estimates of hours. Press a card to switch it off or on. A card that needs another one switched off cannot count. The end-to-end path needs the five path cards; each objective is measured only if its measurement card and the cards it rests on are on. It starts with everything: {} hours.",
            scope_start.hours(),
        ),
    )
    .goal(
        "scope40",
        "Cut the plan to 40 hours or fewer, keeping the end-to-end path, the report, and at least three of the four objectives measured.",
        fig("cdes-scope"),
        "hours_max=40&path=1&measured_min=3&report=1",
        "The path is 24 hours, the four measurements 12, the report 5: 41, one hour over before anything else. So the regression model, the second machine, the dashboard and the drill go, and one measurement with them. The cheapest to drop is the training run log (1 hour), which leaves exactly 40; dropping the freshness probe leaves 39. Dropping the counters and histogram saves the most but takes availability with it, and the drill, which needs them.

That is the judgement the document records: which objective you will not be able to claim, and why. A plan that keeps the regression model and loses two measurements has a better model and a report that cannot say whether the system works.",
    )
    .hint("Switch off every card that is neither on the path, nor a measurement, nor the report. Then look at what is left over 40.")
    .text(
        "**What you can do now**

- Write a design document's parts in order: context, goals and non-goals, requirements, estimates, budgets, the design, alternatives, risks, a measurement plan and milestones.
- Tell a non-goal from a goal turned inside out.
- State an objective as an indicator of good events over all events, measured at a stated place, with a target over a window, and price its error budget.
- Estimate rates, bytes and files from written inputs, to one significant digit.
- Split a budget over stages, and check a latency split by convolution rather than by adding percentiles.
- Work out what a fan-out of k does to the tail.
- Record a decision with its context and consequences, and cut a plan to its hours with a walking skeleton first.

Now write the first two pages of the document for your own system: its context, goals, non-goals and four objectives as numbers.

Next: the data path.",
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

/// Whether a flag is `want` ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A probability as a percentage people read: "63.4%", "9.56%".
fn percent(p: f64) -> String {
    let pc = p * 100.0;
    if pc >= 10.0 {
        format!("{}%", tidy(pc, 1))
    } else if pc >= 0.01 {
        format!("{}%", tidy(pc, 2))
    } else if p > 0.0 {
        "under 0.01%".to_owned()
    } else {
        "0%".to_owned()
    }
}

/// A count of bytes in decimal units, as an estimate is written: "240 MB",
/// "17.5 GB".
fn size(count: f64) -> String {
    const UNITS: [&str; 6] = ["B", "kB", "MB", "GB", "TB", "PB"];
    let mut value = count;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let places = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    format!("{} {}", tidy(value, places), UNITS[unit])
}

/// The minutes of complete outage an objective allows over `days`.
fn allowed_minutes(objective: f64, days: f64) -> f64 {
    ((1.0 - objective) * days * 24.0 * 60.0 * 1e6).round() / 1e6
}

/// The chance that at least one of `k` parts is slow, each slow with
/// chance `p` on its own.
fn fan_slow(k: u32, p: f64) -> f64 {
    -(f64::from(k) * (-p).ln_1p()).exp_m1()
}

// The envelope.

/// The events a day on offer, in steps of this many.
const E_STEP: u32 = 400_000;
/// The compressions on offer.
const E_COMP: [f64; 4] = [1.0, 3.0, 5.0, 10.0];
/// The retentions on offer, in days.
const E_DAYS: [u32; 10] = [7, 30, 90, 180, 365, 730, 1095, 1460, 1825, 3650];
/// The hour of the peak.
const E_PEAK_HOUR: usize = 8;

/// Drukte's inputs on the back of an envelope.
#[derive(Clone, Debug)]
pub struct Envelope {
    /// Events a day, in steps of [`E_STEP`].
    events: u32,
    /// The peak hour's share of the day, in tenths of a percent.
    share: u32,
    /// Index into [`E_COMP`].
    comp: usize,
    /// Index into [`E_DAYS`].
    days: usize,
    /// Bytes an event.
    bytes: f64,
    /// The disk set aside, in bytes.
    disk: f64,
    /// Seconds between commits.
    commit: f64,
}

impl Envelope {
    /// `events` a day, `share` in percent, `comp`ression, `days` kept,
    /// `bytes` an event, `disk` in GB and `commit` in seconds.
    pub fn new(spec: &FigureSpec) -> Self {
        let days = spec.number("days", 365.0);
        let comp = spec.number("comp", 5.0);
        Self {
            events: stop(
                spec.number("events", 2_400_000.0) / f64::from(E_STEP),
                1,
                25,
            ),
            share: stop(spec.number("share", 10.0) * 10.0, 42, 250),
            comp: Self::nearest(&E_COMP, comp),
            days: Self::nearest(&E_DAYS.map(f64::from), days),
            bytes: spec.number("bytes", 100.0).max(1.0),
            disk: spec.number("disk", 50.0).max(1.0) * 1e9,
            commit: spec.number("commit", 60.0).max(1.0),
        }
    }

    fn nearest(stops: &[f64], value: f64) -> usize {
        (0..stops.len())
            .min_by(|a, b| {
                (stops[*a] - value)
                    .abs()
                    .total_cmp(&(stops[*b] - value).abs())
            })
            .unwrap_or(0)
    }

    fn per_day(&self) -> f64 {
        f64::from(self.events) * f64::from(E_STEP)
    }

    fn share(&self) -> f64 {
        f64::from(self.share) / 1000.0
    }

    fn mean_rate(&self) -> f64 {
        self.per_day() / 86_400.0
    }

    fn peak_rate(&self) -> f64 {
        self.per_day() * self.share() / 3600.0
    }

    /// The rate of an hour that is not the peak.
    fn other_rate(&self) -> f64 {
        self.per_day() * (1.0 - self.share()) / 23.0 / 3600.0
    }

    fn ratio(&self) -> f64 {
        self.share() * 24.0
    }

    fn raw_day(&self) -> f64 {
        self.per_day() * self.bytes
    }

    fn stored_day(&self) -> f64 {
        self.raw_day() / E_COMP[self.comp]
    }

    fn days(&self) -> u32 {
        E_DAYS[self.days]
    }

    fn stored(&self) -> f64 {
        self.stored_at(self.days)
    }

    fn stored_at(&self, days: usize) -> f64 {
        self.stored_day() * f64::from(E_DAYS[days])
    }

    fn files_day(&self) -> f64 {
        (86_400.0 / self.commit).ceil()
    }

    /// Whether this retention is the shortest on offer that passes the
    /// disk.
    fn first_over(&self) -> bool {
        self.stored() > self.disk && (self.days == 0 || self.stored_at(self.days - 1) <= self.disk)
    }

    /// The shortest retention on offer, in days, that passes the disk at
    /// compression `comp` with the inputs of `base`.
    fn first_over_days(comp: usize, base: &Self) -> u32 {
        let mut e = base.clone();
        e.comp = comp;
        (0..E_DAYS.len())
            .find(|d| e.stored_at(*d) > e.disk)
            .map_or(0, |d| E_DAYS[d])
    }
}

impl Figure for Envelope {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "{} events a day, {}% of them in the peak hour",
                grouped(self.per_day() as u128),
                tidy(self.share() * 100.0, 1)
            ),
        );
        // The hours.
        let (left, right, top, bottom) = (44.0, 392.0, 40.0, 140.0);
        let scale_max = self.peak_rate().max(self.other_rate()) * 1.15;
        let y_of = |rate: f64| bottom - (bottom - top) * rate / scale_max;
        let w = (right - left) / 24.0;
        for h in 0..24 {
            let rate = if h == E_PEAK_HOUR {
                self.peak_rate()
            } else {
                self.other_rate()
            };
            let y = y_of(rate);
            let class = if h == E_PEAK_HOUR {
                "lf-c2 lf-chosen"
            } else {
                "lf-c1"
            };
            svg.rect(
                (left + w * h as f64 + 1.0, y, w - 2.0, bottom - y),
                1.0,
                class,
            );
        }
        let peak_y = y_of(self.peak_rate());
        let peak_x = left + w * (E_PEAK_HOUR as f64 + 0.5);
        svg.text(
            (peak_x + 10.0, peak_y + 4.0),
            "lf-small lf-bold",
            &format!("peak {}/s", tidy(self.peak_rate(), 1)),
        );
        let mean_y = y_of(self.mean_rate());
        svg.line((left, mean_y), (right, mean_y), "lf-accent-line lf-dash");
        svg.text(
            (right, mean_y - 4.0),
            "lf-end lf-small lf-accent",
            &format!("mean {}/s", tidy(self.mean_rate(), 1)),
        );
        svg.line((left, bottom), (right, bottom), "lf-line");
        for (h, word) in [(0, "00"), (6, "06"), (12, "12"), (18, "18"), (24, "24")] {
            svg.text(
                (left + w * f64::from(h), bottom + 13.0),
                "lf-mid lf-small lf-muted",
                word,
            );
        }
        svg.text((left - 6.0, top + 4.0), "lf-end lf-small lf-muted", "per s");
        // The numbers.
        svg.text(
            (8.0, 176.0),
            "lf-small",
            &format!(
                "peak ÷ mean = {}; raw {} a day, {} a year",
                tidy(self.ratio(), 2),
                size(self.raw_day()),
                size(self.raw_day() * 365.0)
            ),
        );
        svg.text(
            (8.0, 194.0),
            "lf-small",
            &format!(
                "stored at {}×: {} a day; kept {} days: {}",
                tidy(E_COMP[self.comp], 0),
                size(self.stored_day()),
                grouped(u128::from(self.days())),
                size(self.stored())
            ),
        );
        // Storage against the disk.
        let (bl, br) = (8.0, 392.0);
        let full = self.disk * 2.0;
        let x_of = |b: f64| bl + (br - bl) * (b / full).min(1.0);
        svg.rect((bl, 206.0, br - bl, 22.0), 3.0, "lf-box");
        let over = self.stored() > self.disk;
        let fill = if over { "lf-fill-bad" } else { "lf-fill-good" };
        if x_of(self.stored()) - bl > 0.5 {
            svg.rect((bl, 206.0, x_of(self.stored()) - bl, 22.0), 3.0, fill);
        }
        let disk_x = x_of(self.disk);
        svg.line((disk_x, 200.0), (disk_x, 234.0), "lf-bad-line");
        svg.text(
            (disk_x, 246.0),
            "lf-mid lf-small",
            &format!("disk {}", size(self.disk)),
        );
        let verdict = if over {
            "the table passes the disk"
        } else {
            "the table fits on the disk"
        };
        svg.text(
            (8.0, 264.0),
            if over {
                "lf-small lf-bad"
            } else {
                "lf-small lf-good"
            },
            verdict,
        );
        svg.text(
            (8.0, 288.0),
            "lf-small",
            &format!(
                "a commit every {} s: {} commits and files a day,",
                tidy(self.commit, 0),
                grouped(self.files_day() as u128)
            ),
        );
        svg.text(
            (8.0, 306.0),
            "lf-small",
            &format!(
                "about {} a file before compaction",
                size(self.stored_day() / self.files_day())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "events",
                "Events a day",
                (1.0, 25.0, 1.0),
                f64::from(self.events),
                grouped(self.per_day() as u128),
            ),
            slider(
                "share",
                "Peak hour's share of the day",
                (4.2, 25.0, 0.1),
                self.share() * 100.0,
                format!("{}%", tidy(self.share() * 100.0, 1)),
            ),
            pick("comp", "Compression", &["1×", "3×", "5×", "10×"], self.comp),
            slider(
                "days",
                "Days kept",
                (0.0, (E_DAYS.len() - 1) as f64, 1.0),
                self.days as f64,
                grouped(u128::from(self.days())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("events") {
            self.events = stop(v, 1, 25);
        }
        if let Some(v) = action.set("share") {
            self.share = stop(v * 10.0, 42, 250);
        }
        if let Some(c) = action.picked("comp") {
            self.comp = c.min(E_COMP.len() - 1);
        }
        if let Some(v) = action.set("days") {
            self.days = stop(v, 0, (E_DAYS.len() - 1) as u32) as usize;
        }
    }

    fn readout(&self) -> String {
        format!(
            "At {} events a day with {}% in the peak hour, the mean is {} events a second and the peak {}, {} times the mean; {}-byte events make {} a day raw and {} stored at {} times compression, so {} days hold {}, {} the {} disk, and a commit every {} s makes {} files a day.",
            grouped(self.per_day() as u128),
            tidy(self.share() * 100.0, 1),
            tidy(self.mean_rate(), 1),
            tidy(self.peak_rate(), 1),
            tidy(self.ratio(), 2),
            tidy(self.bytes, 0),
            size(self.raw_day()),
            size(self.stored_day()),
            tidy(E_COMP[self.comp], 0),
            grouped(u128::from(self.days())),
            size(self.stored()),
            if self.stored() > self.disk {
                "more than"
            } else {
                "within"
            },
            size(self.disk),
            tidy(self.commit, 0),
            grouped(self.files_day() as u128),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "events" => is(want, self.per_day()),
            "comp" => is(want, E_COMP[self.comp]),
            "days" => is(want, f64::from(self.days())),
            "peakx_min" => at_least(want, self.ratio()),
            "share_max" => at_most(want, self.share() * 100.0),
            "over" => flag(want, self.stored() > self.disk),
            "first_over" => flag(want, self.first_over()),
            _ => false,
        })
    }
}

// A request's latency budget.

/// The budget of a request, in ms.
const B_BUDGET: u32 = 200;
/// The stages of a request.
const B_STAGES: [&str; 3] = ["network", "queue and look-up", "encode"];
/// The shapes on offer: a name, and points as (multiple of the median,
/// weight in thousandths).
const B_SHAPES: [(&str, &[(f64, u64)]); 3] = [
    ("tight", &[(0.8, 250), (1.0, 500), (1.25, 240), (1.5, 10)]),
    (
        "long tail",
        &[
            (0.6, 200),
            (1.0, 300),
            (1.5, 250),
            (2.5, 150),
            (4.0, 80),
            (8.0, 20),
        ],
    ),
    ("rare stall", &[(1.0, 991), (20.0, 9)]),
];
/// The milliseconds the bars span.
const B_SPAN: f64 = 500.0;

/// A distribution on a grid of 1 ms: (ms, weight), sorted, weights summing
/// to a power of 1 000.
type Dist = Vec<(u32, u64)>;

/// The distribution of one stage.
fn stage_dist(median: u32, shape: usize) -> Dist {
    let mut out: BTreeMap<u32, u64> = BTreeMap::new();
    for (mult, weight) in B_SHAPES[shape.min(B_SHAPES.len() - 1)].1 {
        let ms = (mult * f64::from(median)).round().max(1.0) as u32;
        *out.entry(ms).or_default() += weight;
    }
    out.into_iter().collect()
}

/// The distribution of the sum of two independent stages.
fn convolve(a: &Dist, b: &Dist) -> Dist {
    let mut out: BTreeMap<u32, u64> = BTreeMap::new();
    for (x, wx) in a {
        for (y, wy) in b {
            *out.entry(x + y).or_default() += wx * wy;
        }
    }
    out.into_iter().collect()
}

/// The smallest value that at least `num`/`den` of the weight does not
/// exceed.
fn quantile(d: &Dist, num: u64, den: u64) -> u32 {
    let total: u64 = d.iter().map(|(_, w)| w).sum();
    let mut cum = 0;
    for (x, w) in d {
        cum += w;
        if u128::from(cum) * u128::from(den) >= u128::from(num) * u128::from(total) {
            return *x;
        }
    }
    d.last().map_or(0, |(x, _)| *x)
}

/// The share of the weight above `limit`.
fn share_over(d: &Dist, limit: u32) -> f64 {
    let total: u64 = d.iter().map(|(_, w)| w).sum();
    let over: u64 = d.iter().filter(|(x, _)| *x > limit).map(|(_, w)| w).sum();
    over as f64 / total as f64
}

/// The 99th percentile of two independent stages that each take the
/// points given, as (ms, weight in hundredths or thousandths).
fn two_stage_p99(points: &[(u32, u64)]) -> u32 {
    let d: Dist = points.to_vec();
    quantile(&convolve(&d, &d), 99, 100)
}

/// Three stages of a request, and whether they move together.
#[derive(Clone, Debug)]
pub struct Budget {
    /// (median in ms, shape) of each stage.
    stages: [(u32, usize); 3],
    /// The stage the controls change.
    sel: usize,
    together: bool,
}

impl Budget {
    /// `net`, `queue`, `encode`: each stage's median; `net_shape` and so on:
    /// 0 tight, 1 long tail, 2 rare stall; `together`.
    pub fn new(spec: &FigureSpec) -> Self {
        let m = |name: &str, default: f64| stop(spec.number(name, default), 1, 60);
        let s = |name: &str, default: f64| stop(spec.number(name, default), 0, 2) as usize;
        Self {
            stages: [
                (m("net", 30.0), s("net_shape", 1.0)),
                (m("queue", 20.0), s("queue_shape", 1.0)),
                (m("encode", 4.0), s("encode_shape", 0.0)),
            ],
            sel: 0,
            together: spec.flag("together"),
        }
    }

    /// The split the goal's explanation gives.
    fn split_example() -> Self {
        Self {
            stages: [(20, 1), (15, 1), (4, 0)],
            sel: 0,
            together: false,
        }
    }

    fn dists(&self) -> [Dist; 3] {
        self.stages.map(|(m, s)| stage_dist(m, s))
    }

    fn whole(&self) -> Dist {
        let [a, b, c] = self.dists();
        convolve(&convolve(&a, &b), &c)
    }

    fn stage_q(&self, num: u64, den: u64) -> [u32; 3] {
        self.dists().map(|d| quantile(&d, num, den))
    }

    fn sum_p99(&self) -> u32 {
        self.stage_q(99, 100).iter().sum()
    }

    fn whole_q(&self, num: u64, den: u64) -> u32 {
        if self.together {
            self.stage_q(num, den).iter().sum()
        } else {
            quantile(&self.whole(), num, den)
        }
    }

    fn whole_p99(&self) -> u32 {
        self.whole_q(99, 100)
    }

    fn whole_p50(&self) -> u32 {
        self.whole_q(1, 2)
    }

    /// The share of requests over the budget.
    fn over(&self) -> f64 {
        if self.together {
            // Quantiles add level by level; the weights are thousandths.
            let late = (1..=1000)
                .filter(|j| self.stage_q(*j, 1000).iter().sum::<u32>() > B_BUDGET)
                .count();
            late as f64 / 1000.0
        } else {
            share_over(&self.whole(), B_BUDGET)
        }
    }

    fn x_of(ms: f64) -> f64 {
        20.0 + 360.0 * (ms / B_SPAN).min(1.0)
    }
}

impl Figure for Budget {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            "a forecast request in three stages; press one to change it",
        );
        let p99s = self.stage_q(99, 100);
        for (i, name) in B_STAGES.iter().enumerate() {
            let x = 8.0 + 130.0 * i as f64;
            let (m, s) = self.stages[i];
            let class = if i == self.sel {
                format!("lf-c{} lf-chosen", i + 1)
            } else {
                format!("lf-c{}", i + 1)
            };
            svg.hit(
                &format!("stage:{i}"),
                &format!("Choose the stage {name}"),
                |g| {
                    g.rect((x, 24.0, 124.0, 70.0), 4.0, &class);
                    g.text((x + 62.0, 40.0), "lf-mid lf-small lf-bold", name);
                    g.text(
                        (x + 62.0, 56.0),
                        "lf-mid lf-small",
                        &format!("median {m} ms"),
                    );
                    g.text((x + 62.0, 71.0), "lf-mid lf-small", B_SHAPES[s].0);
                    g.text(
                        (x + 62.0, 86.0),
                        "lf-mid lf-small",
                        &format!("99th {} ms", p99s[i]),
                    );
                },
            );
        }
        // The axis.
        let (axis_y, top) = (250.0, 104.0);
        svg.line(
            (Self::x_of(0.0), axis_y),
            (Self::x_of(B_SPAN), axis_y),
            "lf-line",
        );
        for ms in [0, 100, 200, 300, 400, 500] {
            let x = Self::x_of(f64::from(ms));
            svg.line((x, axis_y), (x, axis_y + 4.0), "lf-line");
            svg.text(
                (x, axis_y + 16.0),
                "lf-mid lf-small lf-muted",
                &ms.to_string(),
            );
        }
        svg.text((392.0, axis_y + 30.0), "lf-end lf-small lf-muted", "ms");
        // Sum of the stages' 99th percentiles, stacked.
        svg.text(
            (20.0, 120.0),
            "lf-small",
            &format!("the stages' 99th percentiles added: {} ms", self.sum_p99()),
        );
        let mut at = 0.0;
        for (i, p) in p99s.iter().enumerate() {
            let from = Self::x_of(at);
            at += f64::from(*p);
            let to = Self::x_of(at);
            if to - from > 0.5 {
                svg.rect(
                    (from, 126.0, to - from, 18.0),
                    2.0,
                    &format!("lf-c{}", i + 1),
                );
            }
        }
        // The whole.
        let p99 = self.whole_p99();
        let p50 = self.whole_p50();
        svg.text(
            (20.0, 166.0),
            "lf-small",
            &format!("99th percentile of the whole: {p99} ms"),
        );
        let class = if p99 <= B_BUDGET {
            "lf-fill-good"
        } else {
            "lf-fill-bad"
        };
        svg.rect(
            (
                Self::x_of(0.0),
                172.0,
                Self::x_of(f64::from(p99)) - Self::x_of(0.0),
                18.0,
            ),
            2.0,
            class,
        );
        svg.text(
            (20.0, 212.0),
            "lf-small",
            &format!("median of the whole: {p50} ms"),
        );
        svg.rect(
            (
                Self::x_of(0.0),
                218.0,
                Self::x_of(f64::from(p50)) - Self::x_of(0.0),
                18.0,
            ),
            2.0,
            "lf-soft",
        );
        let bx = Self::x_of(f64::from(B_BUDGET));
        svg.line((bx, top), (bx, axis_y), "lf-bad-line lf-dash");
        svg.text((bx + 4.0, top + 2.0), "lf-small lf-bad", "budget 200 ms");
        // What it means.
        let mode = if self.together {
            "stages move together: a slow moment slows all three"
        } else {
            "stages independent: one slow stage says nothing of the next"
        };
        svg.text((8.0, 296.0), "lf-small lf-muted", mode);
        let verdict = format!(
            "{} of requests over 200 ms: {}",
            percent(self.over()),
            if p99 <= B_BUDGET {
                "meets the budget"
            } else {
                "breaks the budget"
            }
        );
        svg.text(
            (8.0, 316.0),
            if p99 <= B_BUDGET {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &verdict,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (m, s) = self.stages[self.sel];
        vec![
            pick("stage", "Stage", &B_STAGES, self.sel),
            slider(
                "median",
                &format!("Median of {}", B_STAGES[self.sel]),
                (1.0, 60.0, 1.0),
                f64::from(m),
                format!("{m} ms"),
            ),
            pick(
                "shape",
                &format!("Shape of {}", B_STAGES[self.sel]),
                &B_SHAPES.map(|(n, _)| n),
                s,
            ),
            pick(
                "mode",
                "The stages",
                &["independent", "move together"],
                usize::from(self.together),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("stage") {
            self.sel = i.min(2);
        }
        if let Some(i) = action.hit("stage:").and_then(|s| s.parse::<usize>().ok()) {
            self.sel = i.min(2);
        }
        if let Some(v) = action.set("median") {
            self.stages[self.sel].0 = stop(v, 1, 60);
        }
        if let Some(s) = action.picked("shape") {
            self.stages[self.sel].1 = s.min(B_SHAPES.len() - 1);
        }
        if let Some(m) = action.picked("mode") {
            self.together = m == 1;
        }
    }

    fn readout(&self) -> String {
        let parts: Vec<String> = B_STAGES
            .iter()
            .zip(self.stages)
            .map(|(name, (m, s))| format!("{name} {} with median {m} ms", B_SHAPES[s].0))
            .collect();
        format!(
            "With {}, {}, the stages' 99th percentiles add up to {} ms, while the whole request has a median of {} ms and a 99th percentile of {} ms, so {} of requests take over 200 ms and the budget is {}.",
            parts.join(", "),
            if self.together {
                "moving together"
            } else {
                "independent"
            },
            self.sum_p99(),
            self.whole_p50(),
            self.whole_p99(),
            percent(self.over()),
            if self.whole_p99() <= B_BUDGET {
                "met"
            } else {
                "broken"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "together" => flag(want, self.together),
            "sum_min" => at_least(want, f64::from(self.sum_p99())),
            "sum_max" => at_most(want, f64::from(self.sum_p99())),
            "p99_max" => at_most(want, f64::from(self.whole_p99())),
            _ => false,
        })
    }
}

// Fan-out to k shards.

/// A shard's fixed part, in ms.
const F_BASE: f64 = 5.0;
/// The means of a shard's random wait on offer, in ms.
const F_MEANS: [f64; 4] = [2.0, 5.0, 10.0, 20.0];
/// The most shards.
const F_MAX: u32 = 200;
/// Requests a run sends.
const F_RUN: u32 = 10_000;

/// A request sent to k shards and waiting for all of them.
#[derive(Clone, Debug)]
pub struct Fanout {
    k: u32,
    mean: usize,
    runs: u64,
    /// The last run: requests that met a slow shard, and the 99th
    /// percentile of the whole, in ms.
    last: Option<(u32, f64)>,
}

impl Fanout {
    /// `k` shards (1 to 200) and the `mean` wait of a shard in ms.
    pub fn new(spec: &FigureSpec) -> Self {
        let mean = spec.number("mean", 5.0);
        Self {
            k: stop(spec.number("k", 100.0), 1, F_MAX),
            mean: (0..F_MEANS.len())
                .min_by(|a, b| {
                    (F_MEANS[*a] - mean)
                        .abs()
                        .total_cmp(&(F_MEANS[*b] - mean).abs())
                })
                .unwrap_or(1),
            runs: 0,
            last: None,
        }
    }

    fn b(&self) -> f64 {
        F_MEANS[self.mean]
    }

    /// A shard's time at quantile `u`.
    fn shard_q(&self, u: f64) -> f64 {
        F_BASE - self.b() * (-u).ln_1p()
    }

    fn shard_p99(&self) -> f64 {
        self.shard_q(0.99)
    }

    fn slow(&self) -> f64 {
        fan_slow(self.k, 0.01)
    }

    /// The whole's 99th percentile: the slowest of k is under x when all
    /// are, so F(x)ᵏ = 0.99.
    fn whole_p99(&self) -> f64 {
        self.shard_q(0.99_f64.powf(1.0 / f64::from(self.k)))
    }

    /// Sends [`F_RUN`] requests drawn from the fixed generator.
    fn simulate(&self, run: u64) -> (u32, f64) {
        let p99 = self.shard_p99();
        let mut slowest: Vec<f64> = Vec::with_capacity(F_RUN as usize);
        let mut slow = 0;
        for r in 0..u64::from(F_RUN) {
            let mut worst: f64 = 0.0;
            for s in 0..u64::from(self.k) {
                let draw = mix(run.wrapping_mul(0x1_0000_0001) ^ (r << 8) ^ s);
                let u = (draw >> 11) as f64 / (1u64 << 53) as f64;
                worst = worst.max(self.shard_q(u));
            }
            if worst > p99 {
                slow += 1;
            }
            slowest.push(worst);
        }
        slowest.sort_by(f64::total_cmp);
        let at = (F_RUN as usize * 99).div_ceil(100) - 1;
        (slow, slowest[at])
    }

    fn point(k: f64, p: f64) -> (f64, f64) {
        (
            52.0 + 336.0 * (k - 1.0) / f64::from(F_MAX - 1),
            196.0 - 160.0 * p,
        )
    }
}

impl Figure for Fanout {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            "requests that meet at least one slow shard, by shards asked",
        );
        for (p, word) in [(0.0, "0%"), (0.5, "50%"), (1.0, "100%")] {
            let (_, y) = Self::point(1.0, p);
            svg.line((52.0, y), (388.0, y), "lf-rule");
            svg.text((46.0, y + 4.0), "lf-end lf-small lf-muted", word);
        }
        let (_, y10) = Self::point(1.0, 0.1);
        svg.line((52.0, y10), (388.0, y10), "lf-bad-line lf-dash");
        svg.text((388.0, y10 - 4.0), "lf-end lf-small lf-bad", "10%");
        let mut d = String::new();
        for k in 1..=F_MAX {
            let (x, y) = Self::point(f64::from(k), fan_slow(k, 0.01));
            d.push_str(&format!("{}{x:.1} {y:.1} ", if k == 1 { "M" } else { "L" }));
        }
        svg.path(d.trim_end(), "lf-line lf-none");
        for k in [1, 50, 100, 150, 200] {
            let (x, _) = Self::point(f64::from(k), 0.0);
            svg.text((x, 212.0), "lf-mid lf-small lf-muted", &k.to_string());
        }
        svg.text(
            (220.0, 226.0),
            "lf-mid lf-small lf-muted",
            "shards asked, k",
        );
        let (x, y) = Self::point(f64::from(self.k), self.slow());
        svg.circle((x, y), 5.0, "lf-on");
        let label = format!("k = {}: {}", self.k, percent(self.slow()));
        if x > 250.0 {
            svg.text((x - 9.0, y + 16.0), "lf-end lf-small lf-bold", &label);
        } else {
            svg.text((x + 9.0, y + 16.0), "lf-small lf-bold", &label);
        }
        svg.text(
            (8.0, 250.0),
            "lf-small",
            &format!(
                "one shard: 99th percentile {} ms; the whole: {} ms",
                tidy(self.shard_p99(), 1),
                tidy(self.whole_p99(), 1)
            ),
        );
        match self.last {
            None => {
                svg.text(
                    (8.0, 272.0),
                    "lf-small lf-muted",
                    "press Send 10 000 requests to draw them",
                );
            }
            Some((slow, p99)) => {
                svg.text(
                    (8.0, 272.0),
                    "lf-small",
                    &format!(
                        "run {}: {} of {} met a slow shard ({})",
                        self.runs,
                        grouped(u128::from(slow)),
                        grouped(u128::from(F_RUN)),
                        percent(f64::from(slow) / f64::from(F_RUN))
                    ),
                );
                svg.text(
                    (8.0, 290.0),
                    "lf-small",
                    &format!("measured 99th percentile of the whole: {} ms", tidy(p99, 1)),
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "k",
                "Shards asked",
                (1.0, f64::from(F_MAX), 1.0),
                f64::from(self.k),
                self.k.to_string(),
            ),
            pick(
                "mean",
                "Mean wait of a shard",
                &["2 ms", "5 ms", "10 ms", "20 ms"],
                self.mean,
            ),
            button("run", "Send 10 000 requests", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(v) = action.set("k") {
            self.k = stop(v, 1, F_MAX);
            changed = true;
        }
        if let Some(m) = action.picked("mean") {
            self.mean = m.min(F_MEANS.len() - 1);
            changed = true;
        }
        if changed {
            self.last = None;
        }
        if action.pressed() == Some("run") {
            self.runs += 1;
            self.last = Some(self.simulate(self.runs));
        }
    }

    fn readout(&self) -> String {
        let mut out = format!(
            "A request to {} shards meets at least one slow shard with probability {}, and its 99th percentile is {} ms against {} ms for one shard",
            self.k,
            percent(self.slow()),
            tidy(self.whole_p99(), 1),
            tidy(self.shard_p99(), 1),
        );
        if let Some((slow, p99)) = self.last {
            out.push_str(&format!(
                "; in run {}, {} of {} requests met one and the measured 99th percentile was {} ms",
                self.runs,
                grouped(u128::from(slow)),
                grouped(u128::from(F_RUN)),
                tidy(p99, 1),
            ));
        }
        out.push('.');
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "k" => is(want, f64::from(self.k)),
            "slow_max" => self.slow() < want.parse::<f64>().unwrap_or(-1.0),
            "next_over" => flag(want, self.k == F_MAX || fan_slow(self.k + 1, 0.01) >= 0.1),
            "runs_min" => at_least(want, self.runs as f64),
            _ => false,
        })
    }
}

// The milestones and the hours.

/// What a card is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A part of the path from a gate to an answer.
    Path,
    /// What measures an objective.
    Measure,
    /// Anything else.
    Other,
}

/// A milestone: id, title, hours, what it needs, its kind.
type Card = (
    &'static str,
    &'static str,
    u32,
    &'static [&'static str],
    Kind,
);

/// Drukte's milestones, with the example's estimates of hours.
const CARDS: [Card; 14] = [
    ("gates", "Gates to topic checkins", 3, &[], Kind::Path),
    (
        "writer",
        "Writer: topic to table",
        8,
        &["gates"],
        Kind::Path,
    ),
    (
        "train",
        "Nightly fit on a snapshot",
        5,
        &["writer"],
        Kind::Path,
    ),
    (
        "registry",
        "Registry with lineage",
        3,
        &["train"],
        Kind::Path,
    ),
    ("server", "Forecast server", 5, &["registry"], Kind::Path),
    ("probe", "Freshness probe", 2, &["writer"], Kind::Measure),
    ("load", "Open-loop load test", 4, &["server"], Kind::Measure),
    (
        "metrics",
        "Counters and histogram",
        5,
        &["server"],
        Kind::Measure,
    ),
    ("runlog", "Training run log", 1, &["train"], Kind::Measure),
    ("report", "Report", 5, &[], Kind::Other),
    ("drill", "Failure drill", 4, &["metrics"], Kind::Other),
    ("dash", "Dashboard", 3, &["metrics"], Kind::Other),
    ("regress", "Regression model", 6, &["train"], Kind::Other),
    (
        "machines",
        "Across two machines",
        6,
        &["train"],
        Kind::Other,
    ),
];
/// The hours there are.
const S_HOURS: u32 = 40;
/// The objectives, and the cards that measure each.
const OBJECTIVES: [(&str, &[&str]); 4] = [
    ("freshness", &["probe"]),
    ("latency", &["load"]),
    ("availability", &["load", "metrics"]),
    ("training", &["runlog"]),
];

/// The milestones as cards to switch on and off.
#[derive(Clone, Debug)]
pub struct Scope {
    on: [bool; CARDS.len()],
}

impl Scope {
    /// `off`: ids of cards that start switched off, joined by commas.
    pub fn new(spec: &FigureSpec) -> Self {
        let off: Vec<&str> = spec.text("off", "").split(',').collect();
        let mut on = [true; CARDS.len()];
        for (i, card) in CARDS.iter().enumerate() {
            on[i] = !off.contains(&card.0);
        }
        Self { on }
    }

    fn index(id: &str) -> Option<usize> {
        CARDS.iter().position(|c| c.0 == id)
    }

    /// Whether a card is on and everything it needs counts.
    fn counts(&self, i: usize) -> bool {
        self.on[i]
            && CARDS[i]
                .3
                .iter()
                .all(|n| Self::index(n).is_some_and(|j| self.counts(j)))
    }

    fn hours(&self) -> u32 {
        CARDS
            .iter()
            .zip(self.on)
            .filter(|(_, on)| *on)
            .map(|(c, _)| c.2)
            .sum()
    }

    fn path(&self) -> bool {
        (0..CARDS.len())
            .filter(|i| CARDS[*i].4 == Kind::Path)
            .all(|i| self.counts(i))
    }

    fn measured(&self) -> Vec<&'static str> {
        OBJECTIVES
            .iter()
            .filter(|(_, by)| {
                by.iter()
                    .all(|id| Self::index(id).is_some_and(|i| self.counts(i)))
            })
            .map(|(name, _)| *name)
            .collect()
    }

    fn unmeasured(&self) -> Vec<&'static str> {
        let measured = self.measured();
        OBJECTIVES
            .iter()
            .map(|(name, _)| *name)
            .filter(|n| !measured.contains(n))
            .collect()
    }

    fn report(&self) -> bool {
        Self::index("report").is_some_and(|i| self.on[i])
    }

    fn list(names: &[&str]) -> String {
        match names {
            [] => "none".to_owned(),
            [one] => (*one).to_owned(),
            [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        }
    }
}

impl Figure for Scope {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let hours = self.hours();
        svg.text(
            (8.0, 14.0),
            if hours <= S_HOURS {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!("{hours} hours planned, of {S_HOURS}"),
        );
        for (i, (id, title, h, needs, kind)) in CARDS.iter().enumerate() {
            let (col, row) = (i / 7, i % 7);
            let x = 8.0 + 196.0 * col as f64;
            let y = 24.0 + 38.0 * row as f64;
            let on = self.on[i];
            let counts = self.counts(i);
            let class = if !on {
                "lf-box"
            } else if !counts {
                "lf-fill-warn"
            } else {
                match kind {
                    Kind::Path => "lf-c1",
                    Kind::Measure => "lf-c2",
                    Kind::Other => "lf-c3",
                }
            };
            let what = match kind {
                Kind::Path => "path",
                Kind::Measure => "measures",
                Kind::Other => "extra",
            };
            let label = format!(
                "{title}, {h} hours, {}: press to switch {}",
                if on { "on" } else { "off" },
                if on { "off" } else { "on" }
            );
            svg.hit(&format!("card:{id}"), &label, |g| {
                g.rect((x, y, 188.0, 34.0), 4.0, class);
                let text = if on { "lf-small" } else { "lf-small lf-muted" };
                g.text((x + 6.0, y + 14.0), text, title);
                g.text(
                    (x + 182.0, y + 14.0),
                    &format!("lf-end {text}"),
                    &format!("{h} h"),
                );
                let second = if !on {
                    "off".to_owned()
                } else if !counts {
                    format!("needs {}", needs.join(", "))
                } else {
                    what.to_owned()
                };
                let class = if on && !counts {
                    "lf-small lf-warn"
                } else {
                    "lf-small lf-muted"
                };
                g.text((x + 6.0, y + 28.0), class, &second);
            });
        }
        let path = self.path();
        svg.text(
            (8.0, 304.0),
            if path {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            if path {
                "a record travels end to end"
            } else {
                "no record travels end to end"
            },
        );
        svg.text(
            (8.0, 324.0),
            "lf-small",
            &format!("not measured: {}", Self::list(&self.unmeasured())),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![button(
            "all",
            "Switch every card on",
            self.on.iter().any(|o| !o),
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("card:").and_then(Self::index) {
            self.on[i] = !self.on[i];
        }
        if action.pressed() == Some("all") {
            self.on = [true; CARDS.len()];
        }
    }

    fn readout(&self) -> String {
        let measured = self.measured();
        format!(
            "The plan takes {} of {S_HOURS} hours; {}; {} measured ({}), {} not; the report is {}.",
            self.hours(),
            if self.path() {
                "a record travels end to end"
            } else {
                "no record travels end to end"
            },
            measured.len(),
            Self::list(&measured),
            Self::list(&self.unmeasured()),
            if self.report() { "in" } else { "out" },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "hours_max" => at_most(want, f64::from(self.hours())),
            "path" => flag(want, self.path()),
            "measured_min" => at_least(want, self.measured().len() as f64),
            "report" => flag(want, self.report()),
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

    fn picture(figure: &dyn Figure) -> String {
        figure.draw().replace('\u{202f}', " ")
    }

    fn told(figure: &dyn Figure) -> String {
        figure.readout().replace('\u{202f}', " ")
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("capstone.design.{key}");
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
    fn the_lesson_keeps_the_shape_it_promises() {
        let lesson = design();
        assert_eq!(lesson.id, "capstone.design");
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["cdes-envelope", "cdes-budget", "cdes-fanout", "cdes-scope"]
        );
        // A figure is followed by a question; never three texts in a row.
        let mut texts = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {i}");
        }
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the data path."));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let lesson = design();
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        for c in all.chars() {
            assert!(
                !('\u{300}'..='\u{36f}').contains(&c),
                "a combining character"
            );
        }
        for american in [
            "color", "behavior", "center ", "analyze", "organize", "meter ",
        ] {
            assert!(!all.contains(american), "{american}");
        }
        // Every figure id carries the prefix.
        for step in &lesson.steps {
            if let Step::Figure { figure, .. } = step {
                assert!(figure.id.starts_with("cdes-"));
            }
        }
    }

    #[test]
    fn the_envelope_numbers_are_drukte_s() {
        let e = Envelope::new(&fig("cdes-envelope"));
        assert_eq!(e.per_day(), 2_400_000.0);
        assert!((e.mean_rate() - 27.777_777).abs() < 1e-4);
        assert!((e.peak_rate() - 66.666_666).abs() < 1e-4);
        assert!((e.ratio() - 2.4).abs() < 1e-12);
        assert_eq!(e.raw_day(), 240e6);
        assert_eq!(size(e.raw_day()), "240 MB");
        assert_eq!(size(e.raw_day() * 365.0), "87.6 GB");
        assert_eq!(e.stored_day(), 48e6);
        assert_eq!(e.days(), 365);
        assert!((e.stored() - 17.52e9).abs() < 1.0);
        assert_eq!(size(e.stored()), "17.5 GB");
        assert_eq!(e.files_day(), 1440.0);
        assert_eq!(size(e.stored_day() / e.files_day()), "33.3 kB");
        // The other hours carry the rest of the day.
        let day = e.peak_rate() * 3600.0 + e.other_rate() * 3600.0 * 23.0;
        assert!((day - e.per_day()).abs() < 1e-6);
        // The disk: 3 years at 5 times, 1 year raw.
        assert_eq!(Envelope::first_over_days(2, &e), 1095);
        assert_eq!(Envelope::first_over_days(0, &e), 365);
        let lesson = design();
        assert!((asked(&lesson, "yearbytes") - 17.52).abs() < 1e-9);
        assert_eq!(asked(&lesson, "badmin"), 216.0);
        assert_eq!(allowed_minutes(0.999, 30.0), 43.2);
        assert_eq!(allowed_minutes(0.99, 30.0), 432.0);
        let text = words(&lesson);
        for shown in [
            "= 27.78 events/s",
            "= 66.67 events/s",
            "= 240 MB a day",
            "= 87.6 GB a year",
            "= 17.5 GB a year",
            "17.52 GB",
            "1 095 days at 5 times",
            "already 365 days",
        ] {
            assert!(text.contains(shown), "{shown}");
        }
    }

    #[test]
    fn the_envelope_reaches_its_goals() {
        let lesson = design();
        let (mut f, want) = goal(&lesson, "peak4");
        assert!(!f.reached(&want));
        f.act(&set("share", 16.6));
        assert!(!f.reached(&want), "16.6% gives 3.98");
        f.act(&set("share", 16.7));
        assert!(f.reached(&want));
        f.act(&set("share", 16.8));
        assert!(!f.reached(&want), "not the smallest");
        // The disk: the first retention that passes it.
        let mut f = Envelope::new(&fig("cdes-envelope"));
        assert!(!f.reached("first_over=1&comp=5"));
        f.act(&set("days", 6.0));
        assert!(f.reached("first_over=1&comp=5&days=1095"));
        f.act(&set("days", 7.0));
        assert!(!f.reached("first_over=1") && f.reached("over=1"));
        f.act(&choose("comp", 0));
        f.act(&set("days", 4.0));
        assert!(f.reached("first_over=1&comp=1&days=365"));
        f.act(&set("events", 1.0));
        assert!(f.reached("events=400000"));
        let shown = told(&f);
        assert!(shown.contains("400 000 events a day"), "{shown}");
    }

    #[test]
    fn the_envelope_draws_what_it_says() {
        let f = Envelope::new(&fig("cdes-envelope"));
        let drawn = picture(&f);
        for part in [
            "2 400 000 events a day",
            "peak 66.7/s",
            "mean 27.8/s",
            "peak ÷ mean = 2.4",
            "raw 240 MB a day, 87.6 GB a year",
            "stored at 5×: 48 MB a day; kept 365 days: 17.5 GB",
            "disk 50 GB",
            "the table fits on the disk",
            "1 440 commits and files a day",
            "about 33.3 kB a file",
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        assert_eq!(drawn.matches("<rect").count(), 24 + 2);
        let said = told(&f);
        assert!(
            said.contains("27.8 events a second and the peak 66.7"),
            "{said}"
        );
        assert!(said.ends_with("1 440 files a day."));
    }

    #[test]
    fn percentiles_of_two_stages_are_convolved() {
        // The question: 110 ms, not 200.
        assert_eq!(two_stage_p99(&[(10, 98), (100, 2)]), 110);
        // The stall that hides under each stage's 99th percentile.
        let d: Dist = vec![(10, 991), (200, 9)];
        assert_eq!(quantile(&d, 99, 100), 10);
        assert_eq!(two_stage_p99(&[(10, 991), (200, 9)]), 210);
        let both = convolve(&d, &d);
        assert!((share_over(&both, 20) - (1.0 - 0.991_f64.powi(2))).abs() < 1e-12);
        assert_eq!(asked(&design(), "p99two"), 110.0);
        // Shapes have the median they are given.
        for shape in 0..3 {
            for m in [5, 20, 37] {
                assert_eq!(quantile(&stage_dist(m, shape), 1, 2), m, "{shape} {m}");
            }
        }
        // The long tail's 99th percentile is 8 times the median, the
        // tight one's 1.25 times, the stall's the median.
        assert_eq!(quantile(&stage_dist(20, 1), 99, 100), 160);
        assert_eq!(quantile(&stage_dist(20, 0), 99, 100), 25);
        assert_eq!(quantile(&stage_dist(20, 2), 99, 100), 20);
    }

    #[test]
    fn moving_together_adds_the_quantiles() {
        // Comonotone: the sum's quantile at each level is the sum of the
        // stages'; check it against sorting the summed levels.
        let b = Budget {
            together: true,
            ..Budget::new(&fig("cdes-budget"))
        };
        let mut sums: Vec<u32> = (1..=1000)
            .map(|j| b.stage_q(j, 1000).iter().sum())
            .collect();
        sums.sort_unstable();
        assert_eq!(sums[989], b.whole_p99());
        assert_eq!(b.whole_p99(), b.sum_p99());
        // Independent stages: never more than the sum here, and less.
        let i = Budget::new(&fig("cdes-budget"));
        assert!(i.whole_p99() < i.sum_p99());
        let total: u64 = i.whole().iter().map(|(_, w)| w).sum();
        assert_eq!(total, 1_000_000_000);
    }

    #[test]
    fn the_budget_reaches_its_goal() {
        let lesson = design();
        let (mut f, want) = goal(&lesson, "budgetsplit");
        assert!(!f.reached(&want));
        let start = Budget::new(&fig("cdes-budget"));
        assert!(start.whole_p99() > B_BUDGET && start.sum_p99() > B_BUDGET);
        // The split of the explanation.
        f.act(&set("median", 20.0));
        f.act(&hit("stage:1"));
        f.act(&set("median", 15.0));
        f.act(&choose("stage", 2));
        f.act(&set("median", 4.0));
        assert!(f.reached(&want), "{}", f.readout());
        let split = Budget::split_example();
        assert!(split.sum_p99() > B_BUDGET && split.whole_p99() <= B_BUDGET);
        assert_eq!(told(&*f), {
            let mut b = Budget::new(&fig("cdes-budget"));
            b.stages = split.stages;
            b.sel = 2;
            told(&b)
        });
        // Together, the same split breaks the budget.
        f.act(&choose("mode", 1));
        assert!(!f.reached(&want));
        assert!(f.reached(&format!("together=1&sum_min={}", split.sum_p99())));
        assert!(!f.reached("p99_max=200"));
    }

    #[test]
    fn the_budget_draws_what_it_says() {
        let f = Budget::new(&fig("cdes-budget"));
        let drawn = picture(&f);
        for part in [
            "network",
            "queue and look-up",
            "encode",
            "median 30 ms",
            "99th 240 ms",
            "99th 160 ms",
            "99th 5 ms",
            "the stages' 99th percentiles added: 405 ms",
            &format!("99th percentile of the whole: {} ms", f.whole_p99()),
            "budget 200 ms",
            "breaks the budget",
            r#"data-hit="stage:2""#,
        ] {
            assert!(drawn.contains(part), "{part}");
        }
        let said = told(&f);
        assert!(said.contains("add up to 405 ms"), "{said}");
        assert!(said.ends_with("the budget is broken."));
        assert!(words(&design()).contains(&format!(
            "the whole's 99th percentile is {} ms and the stages' sum to 405 ms",
            f.whole_p99()
        )));
    }

    #[test]
    fn fan_out_matches_the_paper_and_the_simulation() {
        assert!((fan_slow(100, 0.01) - 0.633_967).abs() < 1e-6);
        assert_eq!(percent(fan_slow(100, 0.01)), "63.4%");
        assert!((fan_slow(2000, 0.0001) - 0.181_286).abs() < 1e-5);
        assert_eq!(percent(fan_slow(2000, 0.0001)), "18.1%");
        assert!((asked(&design(), "fanslow") - 18.1286).abs() < 1e-3);
        assert!(fan_slow(10, 0.01) < 0.1 && fan_slow(11, 0.01) >= 0.1);
        // The simulation agrees with the formula within 4 standard
        // errors, for the share and closely for the 99th percentile.
        for (k, mean) in [(10, 1), (100, 1), (1, 3), (37, 0)] {
            let mut f = Fanout::new(&fig("cdes-fanout").set("k", k).set("mean", F_MEANS[mean]));
            f.act(&press("run"));
            let (slow, p99) = f.last.expect("a run");
            let p = f.slow();
            let se = (p * (1.0 - p) / f64::from(F_RUN)).sqrt();
            let seen = f64::from(slow) / f64::from(F_RUN);
            assert!(
                (seen - p).abs() < 4.0 * se + 1e-9,
                "{k}: {seen} against {p}"
            );
            let rel = (p99 - f.whole_p99()).abs() / f.whole_p99();
            assert!(rel < 0.1, "{k}: {p99} against {}", f.whole_p99());
        }
        // One shard: its 99th percentile is 5 + 5 ln 100.
        let one = Fanout::new(&fig("cdes-fanout").set("k", 1));
        assert!((one.shard_p99() - (5.0 + 5.0 * 100_f64.ln())).abs() < 1e-9);
        assert!((one.whole_p99() - one.shard_p99()).abs() < 1e-9);
    }

    #[test]
    fn fan_out_reaches_its_goal() {
        let lesson = design();
        let (mut f, want) = goal(&lesson, "fan10");
        assert!(!f.reached(&want));
        f.act(&set("k", 11.0));
        assert!(!f.reached(&want));
        f.act(&set("k", 9.0));
        assert!(!f.reached(&want), "not the largest");
        f.act(&set("k", 10.0));
        assert!(f.reached(&want));
        f.act(&choose("mean", 3));
        assert!(f.reached(&want), "the mean does not move it");
        f.act(&press("run"));
        assert!(f.reached("runs_min=1"));
        let drawn = picture(&*f);
        assert!(drawn.contains("k = 10: 9.56%"), "{drawn}");
        assert!(drawn.contains("met a slow shard"));
        assert!(told(&*f).contains("in run 1"));
        f.act(&set("k", 12.0));
        assert!(!told(&*f).contains("in run"));
    }

    #[test]
    fn the_scope_counts_hours_and_what_rests_on_what() {
        let all = Scope::new(&fig("cdes-scope"));
        assert_eq!(all.hours(), 60);
        assert!(all.path() && all.report());
        assert_eq!(all.measured().len(), 4);
        let sum = |kind: Kind| -> u32 { CARDS.iter().filter(|c| c.4 == kind).map(|c| c.2).sum() };
        assert_eq!(sum(Kind::Path), 24);
        assert_eq!(sum(Kind::Measure), 12);
        // The writer off breaks the path, freshness and training.
        let mut f = all.clone();
        f.act(&hit("card:writer"));
        assert!(!f.path());
        assert!(f.measured().is_empty());
        assert!(picture(&f).contains("needs writer"));
        assert!(
            picture(&f).contains("not measured: freshness, latency, availability and training")
        );
        f.act(&press("all"));
        // The training job off: only freshness can still be measured.
        f.act(&hit("card:train"));
        assert_eq!(f.measured(), ["freshness"]);
        f.act(&press("all"));
        assert_eq!(f.hours(), 60);
        // Metrics off: availability goes, and the drill with it.
        let mut f = all.clone();
        f.act(&hit("card:metrics"));
        assert_eq!(f.unmeasured(), ["availability"]);
        assert!(!f.counts(Scope::index("drill").expect("a drill")));
    }

    #[test]
    fn the_scope_reaches_its_goal() {
        let lesson = design();
        let (mut f, want) = goal(&lesson, "scope40");
        assert!(!f.reached(&want));
        for id in ["regress", "machines", "dash", "drill"] {
            f.act(&hit(&format!("card:{id}")));
        }
        assert!(!f.reached(&want), "41 hours");
        assert!(told(&*f).contains("takes 41 of 40"));
        f.act(&hit("card:runlog"));
        assert!(f.reached(&want));
        assert!(told(&*f).contains("takes 40 of 40"), "{}", told(&*f));
        // Dropping the probe instead also fits.
        f.act(&hit("card:runlog"));
        f.act(&hit("card:probe"));
        assert!(f.reached(&want));
        // The report cannot be the thing cut.
        let mut g = Scope::new(&fig("cdes-scope"));
        for id in ["regress", "machines", "dash", "drill", "report"] {
            g.act(&hit(&format!("card:{id}")));
        }
        assert!(!g.reached(&want) && g.reached("hours_max=40&path=1&measured_min=4"));
    }

    #[test]
    fn every_figure_takes_every_control() {
        let lesson = design();
        let specs: Vec<FigureSpec> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.clone()),
                Step::Question(q) => q.figure.clone(),
                _ => None,
            })
            .collect();
        for spec in specs {
            let mut f = figure(&spec).expect("a figure");
            let (w, _) = f.size();
            assert!(w <= 400);
            for control in f.controls() {
                let action = match control {
                    Control::Slider { id, min, .. } => Action::Set(id.to_owned(), min),
                    Control::Toggle { id, .. } | Control::Button { id, .. } => {
                        Action::Press(id.to_owned())
                    }
                    Control::Pick { id, .. } => Action::Pick(id.to_owned(), 0),
                };
                f.act(&action);
                assert!(!f.draw().is_empty() && f.readout().ends_with('.'));
            }
        }
    }
}
