//! Lesson 5 of the capstone: operating Drukte. What to measure on each
//! path, how Prometheus counts it, what the objectives allow to fail, when
//! a person is woken, and a failure drill run on purpose.
//!
//! Its figures: a latency histogram whose bounds are picked from sets,
//! with `histogram_quantile`'s linear interpolation against the true
//! percentile of a fixed sequence; an error budget with incidents added by
//! hand; a 30-day trace of error ratios from a fixed sequence under four
//! sets of alert rules; and Drukte as five boxes, one of them stopped, with
//! the freshness of every check-in simulated second by second and the
//! serving path computed from the M/M/1 formula of the serving lesson.
//!
//! Read on 9 December 2026: "Site Reliability Engineering", chapters 3
//! ("Embracing Risk"), 6 ("Monitoring Distributed Systems") and 15
//! ("Postmortem Culture: Learning from Failure"); "The Site Reliability
//! Workbook", chapter 5 ("Alerting on SLOs"); the Prometheus documentation
//! at tag v3.16.0 (`docs/querying/functions.md`,
//! `docs/configuration/alerting_rules.md`) and its source
//! (`promql/quantile.go`, `BucketQuantile`); the Prometheus pages "Metric
//! types" and "Exposition formats" (text format `version=0.0.4`); the
//! Principles of Chaos Engineering (principlesofchaos.org, last updated
//! March 2019).

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![operations()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cops-histogram" => Box::new(Hist::new(spec)),
        "cops-budget" => Box::new(Budget::new(spec)),
        "cops-burn" => Box::new(Burn::new(spec)),
        "cops-drill" => Box::new(Drill::new(spec)),
        _ => return None,
    })
}

// Drukte's numbers, the course's choices (lessons 1 to 4), and this
// lesson's own, all the example's.

/// Check-ins a day, and the peak hour's share of the day.
const DAY_EVENTS: f64 = 2_400_000.0;
const PEAK_SHARE: f64 = 0.10;
/// Requests a second at the peak (lesson 1).
const PEAK_REQ: f64 = 50.0;
/// The window of every objective, in days.
const WINDOW_DAYS: f64 = 30.0;
/// The objectives: availability, latency within 200 ms, freshness.
const AVAIL: f64 = 0.995;
const LATENCY: f64 = 0.99;
const FRESH: f64 = 0.99;
/// The serving lesson's replica: mean work 20 ms, so 50 a second, four
/// replicas, and the server's share of the 200 ms.
const MU: f64 = 50.0;
const REPLICAS: f64 = 4.0;
const SHARE_S: f64 = 0.150;

/// Requests a day: this lesson's choice, that requests have the
/// check-ins' shape, the peak hour carrying 10% of the day.
fn day_requests() -> f64 {
    PEAK_REQ * 3600.0 / PEAK_SHARE
}

/// Requests a minute on average.
fn per_minute() -> f64 {
    day_requests() / 1440.0
}

/// Requests a second in an hour that is not the peak.
fn off_peak_requests() -> f64 {
    day_requests() * (1.0 - PEAK_SHARE) / 23.0 / 3600.0
}

/// Check-ins a second in an hour that is not the peak, and at the peak.
fn off_peak_events() -> f64 {
    DAY_EVENTS * (1.0 - PEAK_SHARE) / 23.0 / 3600.0
}

fn peak_events() -> f64 {
    DAY_EVENTS * PEAK_SHARE / 3600.0
}

/// Failed requests an objective allows over the window.
fn budget_requests(objective: f64) -> f64 {
    (1.0 - objective) * day_requests() * WINDOW_DAYS
}

/// Late check-ins the freshness objective allows over the window.
fn fresh_budget() -> f64 {
    (1.0 - FRESH) * DAY_EVENTS * WINDOW_DAYS
}

/// Minutes of complete outage that spend a budget at `rate` a second.
fn outage_minutes(objective: f64, rate: f64) -> f64 {
    budget_requests(objective) / (rate * 60.0)
}

/// The burn rate of an error ratio against an objective.
fn burn_rate(ratio: f64, objective: f64) -> f64 {
    ratio / (1.0 - objective)
}

/// Minutes until a rule of window `window` (minutes) and burn rate
/// `burn` fires, from a clean start, at a steady error ratio `ratio`: the
/// Workbook's (1 − objective) ÷ error ratio × window × burn rate.
fn minutes_to_fire(objective: f64, ratio: f64, window: f64, burn: f64) -> f64 {
    (1.0 - objective) / ratio * window * burn
}

/// The share of a 30-day budget a rule has consumed when it fires: burn
/// rate × window ÷ 720 hours.
fn consumed(burn: f64, window_hours: f64) -> f64 {
    burn * window_hours / (WINDOW_DAYS * 24.0)
}

/// `histogram_quantile` on classic buckets, as `BucketQuantile` in
/// `promql/quantile.go` at v3.16.0 does it: `bounds` with their
/// cumulative counts, the last bound +Inf.
fn bucket_quantile(q: f64, buckets: &[(f64, f64)]) -> f64 {
    let n = buckets.len();
    if n < 2 {
        return f64::NAN;
    }
    let observations = buckets[n - 1].1;
    if observations == 0.0 {
        return f64::NAN;
    }
    let mut rank = q * observations;
    let b = buckets[..n - 1]
        .iter()
        .position(|(_, count)| *count >= rank)
        .unwrap_or(n - 1);
    if b == n - 1 {
        return buckets[n - 2].0;
    }
    if b == 0 && buckets[0].0 <= 0.0 {
        return buckets[0].0;
    }
    let (mut start, end, mut count) = (0.0, buckets[b].0, buckets[b].1);
    if b > 0 {
        start = buckets[b - 1].0;
        count -= buckets[b - 1].1;
        rank -= buckets[b - 1].1;
    }
    start + (end - start) * (rank / count)
}

/// The interpolation question's buckets, in seconds.
const INTERP: [(f64, f64); 4] = [
    (0.1, 9_000.0),
    (0.2, 9_850.0),
    (0.5, 9_990.0),
    (f64::INFINITY, 10_000.0),
];

#[allow(clippy::too_many_lines)]
fn operations() -> Lesson {
    let budget = budget_requests(AVAIL);
    let even = outage_minutes(AVAIL, per_minute() / 60.0);
    let at_peak = outage_minutes(AVAIL, PEAK_REQ);
    let off_peak = outage_minutes(AVAIL, off_peak_requests());
    let interp = bucket_quantile(0.99, &INTERP);
    let h_start = Hist::with(0, 2);
    let h_coarse = Hist::with(1, 2);
    let h_around = Hist::with(2, 2);
    let h_fine = Hist::with(3, 2);
    let incident = PEAK_REQ * 60.0 * 20.0 * 0.3;
    let burn_q = burn_rate(0.015, AVAIL);
    let fire = minutes_to_fire(AVAIL, 0.10, 60.0, 14.4);
    let ticket_q = minutes_to_fire(AVAIL, 0.015, 72.0 * 60.0, 1.0);
    let rules: Vec<Burn> = (0..4).map(Burn::with).collect();
    let night = off_peak_events() * 6.0 * 3600.0 / fresh_budget();
    let writer = Drill::with(0, 10, true);
    let writer_no_txn = Drill::with(0, 10, false);
    let train = Drill::with(1, 30, true);
    let train_longest = (1..=D_MAX)
        .take_while(|d| Drill::with(1, *d, true).train_ok())
        .last()
        .unwrap_or(0);
    let registry = Drill::with(2, 30, true);
    let replica = Drill::with(3, 10, true);
    let disk = Drill::with(4, 10, true);
    let disk_long = Drill::with(4, 40, true);
    let longest = Drill::longest_writer();
    let at_longest = Drill::with(0, longest, true);
    let past_longest = Drill::with(0, longest + 1, true);
    Lesson::new("capstone", "operations", "Operations: metrics, alerts, a failure drill", 30)
    .summary("Run Drukte as its own operator: choose the signals of each path, expose them as Prometheus counters, gauges and histograms, estimate percentiles from buckets and know their error, price the error budget in minutes and requests, alert on the rate it burns, and run a failure drill with a hypothesis, an abort condition and a record.")
    .text(
        r#"
**Keeping the promises visible.** The last four lessons built Drukte's paths and wrote down what each promises. This one is about knowing, at any moment, whether the promises hold: what to measure, how it is counted, how much failure the objectives allow, when a person must be woken, and how you find out, on purpose and in daylight, what the system does when a part of it stops.

"Site Reliability Engineering", chapter 6, "Monitoring Distributed Systems", gives the starting list: "If you can only measure four metrics of your user-facing system, focus on these four." These are the **four golden signals**:

- **Latency**, the time it takes to serve a request, with a warning: "It's important to distinguish between the latency of successful requests and the latency of failed requests." A 503 sent in a millisecond is not a fast answer.
- **Traffic**, "A measure of how much demand is being placed on your system".
- **Errors**, "The rate of requests that fail".
- **Saturation**, in the chapter's words how "full" your service is: the resource that runs out first.

For Drukte's server they are the time to an answer, requests a second, the share answered with a 5xx code (the 503 refusals of the serving lesson included), and how busy the replicas are against the target utilisation, with the queue's length beside it. A pipeline and a batch job have no requests, but the same four questions have answers:

```
             serving path               data path                        training path
latency      time to an answer          freshness: event to queryable    the run's duration
traffic      requests a second          check-ins a second               rows read
errors       5xx answers, 503 too       failed batches, quarantined      failed attempts, retries
saturation   busy share, queue length   lag, in records and in seconds   margin before 05:40
```

A batch job's indicator is one bit a day: published by 06:00 or not. Its duration, recorded every night, is what warns before the bit flips.
"#,
    )
    .text(
        r#"
**Metrics, as Prometheus defines them** (version 3.16, the release of 4 November 2026). A server keeps a few numbers in memory and shows them as text at `/metrics`; Prometheus reads, or **scrapes**, that page at a fixed interval and stores each number as a series over time. Three types carry almost everything, in the words of the page "Metric types":

- A **counter** "is a cumulative metric that represents a single monotonically increasing counter whose value can only increase or be reset to zero on restart". "Do not use a counter to expose a value that can decrease."
- A **gauge** "represents a single numerical value that can arbitrarily go up and down".
- A **histogram** "records observations (usually things like request durations or response sizes)" by "counting them in configurable buckets": "cumulative counters for the observation buckets, exposed as `<basename>_bucket{le="<upper inclusive bound>"}`", with a sum and a count beside them.

What one replica of Drukte's server shows at 08:14 (the numbers are made up; the form is the text format, `version=0.0.4`):

```
# HELP drukte_requests_total Forecast requests answered, by status code.
# TYPE drukte_requests_total counter
drukte_requests_total{code="200"} 1041785
drukte_requests_total{code="503"} 312
# HELP drukte_model_age_seconds Seconds since the model in service was published.
# TYPE drukte_model_age_seconds gauge
drukte_model_age_seconds 14400
# HELP drukte_request_duration_seconds Time from a request's arrival to its answer.
# TYPE drukte_request_duration_seconds histogram
drukte_request_duration_seconds_bucket{le="0.05"} 905110
drukte_request_duration_seconds_bucket{le="0.1"} 1010500
drukte_request_duration_seconds_bucket{le="0.15"} 1035900
drukte_request_duration_seconds_bucket{le="0.2"} 1040020
drukte_request_duration_seconds_bucket{le="0.3"} 1041700
drukte_request_duration_seconds_bucket{le="+Inf"} 1042097
drukte_request_duration_seconds_sum 41236.5
drukte_request_duration_seconds_count 1042097
```

The rules the sample keeps, from the page "Exposition formats": "Only one `TYPE` line may exist for a given metric name", and it "must appear before the first sample is reported for that metric name"; a histogram named x gives its sum as `x_sum` and its count as `x_count`; it "_must_ have a bucket with `{le="+Inf"}`. Its value _must_ be identical to the value of `x_count`"; the buckets "must appear in increasing numerical order of their label values"; and "The last line must end with a line feed character." Every bucket counts all requests up to its bound, so the counts never fall from one bound to the next. The 503s are in the histogram too: a refusal sent in a millisecond lands in the lowest bucket as if it were a fast answer, so a latency indicator that should count answers only needs the histogram split by a `code` label as well.
"#,
    )
    .multi(
        "types",
        "Drukte exports each of these. Which must be gauges, not counters?",
        &[
            "Requests answered, by status code",
            "The writer's lag, in records",
            "Seconds since the model in service was published",
            "Check-ins sent to `trips_quarantine`",
            "Replicas ready to answer",
            "Training runs started",
        ],
        &[1, 2, 4],
        "A counter only goes up (or back to zero when its process restarts), so it fits anything that happens and is counted: requests, quarantined check-ins, runs started. Their rate is what you read. The lag falls when the writer catches up, the model's age falls to zero at every publication, and replicas come and go: each is a level, not a count of events, and a counter of it would be read by `rate()` as a restart every time it fell.

The tempting mistake is the quarantine: it feels like a level, \"how many are in there\". But rows are added to it and the question is how fast: a counter, whose `rate()` is the share of a batch that failed its checks.",
    )
    .text(
        r#"
**From counters to indicators.** A counter's value means little on its own; its slope is the signal. `rate(x[5m])` "calculates the per-second average rate of increase of the time series in the range vector"; "Breaks in monotonicity (such as counter resets due to target restarts) are automatically adjusted for"; it "extrapolates to the ends of the time range"; and with several replicas, "always take a `rate()` first, then aggregate". Each of Drukte's indicators is then a ratio of good to all, as the design lesson wrote them:

```
# availability: requests answered without a 5xx
1 - sum(rate(drukte_requests_total{code=~"5.."}[5m]))
  / sum(rate(drukte_requests_total[5m]))

# latency: requests answered within 200 ms
sum(rate(drukte_request_duration_seconds_bucket{le="0.2"}[5m]))
  / sum(rate(drukte_request_duration_seconds_count[5m]))

# freshness: check-ins queryable within 300 s of their event time
sum(rate(drukte_event_age_seconds_bucket{le="300"}[5m]))
  / sum(rate(drukte_event_age_seconds_count[5m]))
```

The latency line is exact only because 0.2 is one of the bounds: a histogram can say how many requests fell under a bound, and nothing finer. The freshness histogram is the writer's: when a commit becomes visible, it observes the age of every check-in in it. A check-in that never lands is never observed, which is why the data lesson's count against the offsets stays beside it.

**A dashboard for each path.** At the top, the path's indicator over the window, with the objective drawn as a line across it, and the budget left. Below, the four signals of that path. Someone who opens it should see in five seconds whether the path keeps its promise and in a minute where it does not: three dashboards, serving, data and training, and nothing on them that no decision uses.
"#,
    )
    .text(
        &format!(
            r#"
**Percentiles from buckets.** `histogram_quantile(0.99, sum by (le) (rate(drukte_request_duration_seconds_bucket[5m])))` estimates the 99th percentile over the last five minutes from the buckets of all replicas. The documentation states how: "it assumes a uniform distribution of observations within the bucket (also called _linear interpolation_)"; "If a quantile is located in the highest bucket, the upper bound of the second highest bucket is returned"; and the lowest bucket starts at 0 when its bound is above 0. The source (`BucketQuantile` in `promql/quantile.go`, tag v3.16.0) does this:

```
rank = q × count
b    = the first bucket whose cumulative count reaches rank
est  = lower bound of b + (upper − lower) × (rank − count below b) ÷ (count in b)
```

The truth lies somewhere in bucket b; the estimate is a straight line drawn across it. So the error is at most the bucket's width, and it is large where the buckets are wide. Put bounds where decisions are made: 200 ms must be one, and the bounds around it close together.

**Across replicas, add the buckets, never the percentiles.** `sum by (le)` adds the four replicas' counts bound by bound, and the result is the histogram of all requests. The mean of their four 99th percentiles is the percentile of nothing. Say replica A answered 9 000 requests, all within 50 ms, and replica B, on a slow laptop, 1 000, of which 50 took 400 ms. Their 99th percentiles are 50 ms and 400 ms, with a mean of {} ms: the objective looks broken. Of all 10 000 requests, 50 took longer than 50 ms, 0.5%, so the 99th percentile of the whole is 50 ms and the objective holds. Turn the traffic round and the mean hides a breach instead: it weighs a replica that answered 100 requests like one that answered 100 000.
"#,
            tidy((50.0 + 400.0) / 2.0, 0),
        ),
    )
    .about(
        "interp",
        "A replica's latency histogram holds these cumulative counts: `le=\"0.1\"` 9 000, `le=\"0.2\"` 9 850, `le=\"0.5\"` 9 990, `le=\"+Inf\"` 10 000. What does `histogram_quantile(0.99, …)` return, in milliseconds?",
        interp * 1000.0,
        0.5,
        "ms",
        &format!(
            "The rank is 0.99 × 10 000 = 9 900. The first bucket whose count reaches it is `le=\"0.5\"`, with 9 850 below it and 140 in it. The rank is 50 into those 140, so the estimate is 0.2 + 0.3 × 50 ÷ 140 = {} s, {} ms.

All the buckets say is that the 99th percentile is between 200 and 500 ms: it could be 201 ms or 499. The answer looks precise and is a guess at a straight line. The tempting 200 ms, the bucket's lower edge, is not what Prometheus returns; and the share within 200 ms, 9 850 ÷ 10 000 = 98.5%, is exact, because 0.2 is a bound. That share, not the interpolated percentile, is what the objective should be read from.",
            tidy(interp, 4),
            tidy(interp * 1000.0, 1),
        ),
    )
    .hint("Find the bucket where the cumulative count first reaches 9 900, then go the same fraction of the way across it.")
    .figure(
        fig("cops-histogram"),
        &format!(
            "{} latencies of one replica from a fixed sequence, the model's choice: 95% are 15 ms plus an exponential wait with a mean of 30 ms, 5% are 60 ms plus one with a mean of 70 ms. Pick the bucket bounds and the percentile. The dark curve is the true share of requests up to each time; the accent line joins the histogram's cumulative counts at its bounds, which is what `histogram_quantile` assumes. Where each crosses the percentile's level is the true value and the estimate. It starts with bounds at 10, 100 and 1 000 ms: the 99th percentile is {} ms, and the histogram says {} ms.",
            grouped(H_N as u128),
            tidy(h_start.truth(), 1),
            tidy(h_start.estimate(), 1),
        ),
    )
    .goal(
        "bounds",
        "Keep the 99th percentile chosen and pick bounds for which `histogram_quantile` lands within 5% of the true value.",
        fig("cops-histogram"),
        "q=99&within5=1",
        &format!(
            "Bounds around 200 ms give {} ms against a true {} ms ({}), and bounds every 25 ms give {} ms. The coarse set, without 200, says {} ms, {}% too high, and a dashboard that reads it pages someone for a breach that is not there, because the truth is under 200. The decades say {} ms: a straight line across the whole bucket from 100 to 1 000 ms, which knows almost nothing about this replica.

Look at the share within 200 ms too: with 200 as a bound it is exact, {} of the {} requests; without it the histogram cannot say. Pick the 99.9th percentile and even the bounds around 200 miss by {}: the tail beyond 300 ms is one bucket wide. Bounds are part of the objective's design, chosen with it, and changing them later breaks every graph drawn before.",
            tidy(h_around.estimate(), 1),
            tidy(h_around.truth(), 1),
            signed(h_around.error()),
            tidy(h_fine.estimate(), 1),
            tidy(h_coarse.estimate(), 1),
            tidy(h_coarse.error() * 100.0, 1),
            tidy(h_start.estimate(), 1),
            percent(h_around.within_true(200.0)),
            grouped(H_N as u128),
            signed(Hist::with(2, 3).error()),
        ),
    )
    .hint("The estimate can only be as good as the bucket the 99th percentile falls in. Which sets have a narrow bucket near 190 ms?")
    .text(
        &format!(
            r#"
**The error budget.** "Site Reliability Engineering", chapter 3, "Embracing Risk": product and SRE "define a quarterly error budget based on the service's service level objective". While the budget lasts, "new releases can be pushed"; once it is spent, "releases are temporarily halted". The budget is what the objective allows to go wrong, and it is meant to be spent: on releases, on experiments, on the drills of this lesson, and on incidents nobody chose.

Drukte's availability objective is 99.5% over 30 days. The design lesson priced it at {} minutes of complete outage, with even traffic. Priced in requests, it needs the traffic over the whole day, which lesson 1 gave only at the peak: this lesson's choice is that requests have the check-ins' shape, the peak hour carrying 10% of the day, so 50 × 3 600 ÷ 0.10 = {} requests a day, {} a minute on average, and {} in 30 days. The budget is 0.5% of them: **{} failed requests**. A complete outage spends them at the rate requests arrive:

```
on average     {} a minute    {} ÷ {}  = {} min
at the peak    {} a minute    {} ÷ {}  = {} min
off-peak hour  {} a minute    {} ÷ {}  = {} min
```

Drukte's policy, written out for a system one person runs, with the example's numbers:

> **Error budget policy.** Window: 30 days, rolling. While more than a quarter of any budget is left: releases and drills as planned. Below a quarter: no drills, and releases only behind a canary. When a budget is spent: no change but fixes until the window has budget again, and the postmortem of what spent it comes first.
"#,
            tidy(even, 0),
            grouped(day_requests() as u128),
            grouped(per_minute() as u128),
            grouped((day_requests() * WINDOW_DAYS) as u128),
            grouped(budget.round() as u128),
            grouped(per_minute() as u128),
            grouped(budget.round() as u128),
            grouped(per_minute() as u128),
            tidy(even, 0),
            grouped((PEAK_REQ * 60.0) as u128),
            grouped(budget.round() as u128),
            grouped((PEAK_REQ * 60.0) as u128),
            tidy(at_peak, 0),
            grouped((off_peak_requests() * 60.0).round() as u128),
            grouped(budget.round() as u128),
            grouped((off_peak_requests() * 60.0).round() as u128),
            tidy(off_peak, 0),
        ),
    )
    .about(
        "incident",
        "In Drukte's peak hour, at 50 requests a second, a bad release makes 30% of requests fail for 20 minutes before it is rolled back. What share of the 30-day availability budget does the incident spend, in percent?",
        incident / budget * 100.0,
        0.05,
        "%",
        &format!(
            "50 × 60 × 20 = 60 000 requests arrive in those 20 minutes, and 30% of them fail: {} requests, of a budget of {}: {}.

The tempting way counts minutes: 20 minutes of a 216-minute budget is 9.3%, or 30% of that, 2.8%. Minutes are right only for even traffic; at the peak a minute holds 3 000 requests, not 1 250, so the same incident at 03:00 would have cost well under half as much. Count requests, and count them where they failed: the same release at night is a different incident.",
            grouped(incident as u128),
            grouped(budget.round() as u128),
            percent(incident / budget),
        ),
    )
    .hint("Failed requests first: rate × seconds × share failing. Then divide by the budget in requests.")
    .figure(
        fig("cops-budget"),
        &format!(
            "An objective over 30 days at Drukte's traffic, taken as even in this figure, {} requests a minute. Set an incident's length and the share of requests that fail in it, and press **Add incident**; press an incident in the list to remove it. The bar is the budget spent; the last line says when the budget runs out if the window goes on as it began, taking today as day {} of the 30 (the model's choice).",
            grouped(per_minute() as u128),
            tidy(B_TODAY, 0),
        ),
    )
    .goal(
        "half",
        "With the 99.5% objective, add incidents until exactly half the budget is spent.",
        fig("cops-budget"),
        "objective=99.5&half=1",
        &format!(
            "Half the budget is {} requests, {} minutes of complete failure at {} a minute. One incident of 108 minutes at 100% does it, or 216 minutes at 50%, or 60 minutes at 100% and 96 at 50%: what counts is minutes × share = 108.

At that rate, half in the first {} days, the budget runs out on day {}: the policy's quarter is crossed long before, and the drills planned for the second half of the month should wait. Now pick 99.9% with the same incidents: the budget is {} requests, {} minutes, and the same 108 minutes spend {}. One incident of under an hour spends all of it: the 0.4 points between 99.5% and 99.9% look small on paper and are a factor of five in what may fail.",
            grouped((budget / 2.0).round() as u128),
            tidy(even / 2.0, 0),
            grouped(per_minute() as u128),
            tidy(B_TODAY, 0),
            tidy(B_TODAY / 0.5, 0),
            grouped(budget_requests(0.999).round() as u128),
            tidy(outage_minutes(0.999, per_minute() / 60.0), 1),
            percent(108.0 * per_minute() / budget_requests(0.999)),
        ),
    )
    .hint("At 100% failing, how many minutes is half of 216?")
    .text(
        &format!(
            r#"
**Alerting on the rate the budget burns.** "The Site Reliability Workbook", chapter 5, "Alerting on SLOs": "Burn rate is how fast, relative to the SLO, the service consumes the error budget." In numbers, the error ratio divided by what the objective allows: burn rate = error ratio ÷ (1 − objective). At burn rate 1 the budget lasts exactly the window; at 2, half of it; at 14.4, about two days. For Drukte's 99.5%, burn rate 1 is 0.5% of requests failing.

The chapter walks through simpler rules first. Alerting whenever the error ratio over 10 minutes reaches 1 − objective fires on blips that cost nothing: "you could receive up to 144 alerts per day every day, not act upon any alerts, and still meet the SLO". It ends at **multiple windows and multiple burn rates**, with this starting point, its Table 5-8 (written for 99.9%; the burn rates and shares hold for any objective, as the last column shows):

```
severity   long window   short window   burn rate   budget consumed when it fires
page       1 hour        5 minutes      14.4        14.4 × 1 h  ÷ 720 h = {}
page       6 hours       30 minutes      6           6 × 6 h   ÷ 720 h = {}
ticket     3 days        6 hours          1           1 × 72 h  ÷ 720 h = {}
```

(30 days are 720 hours; each share is recomputed here.) "We recommend 2% budget consumption in one hour and 5% budget consumption in six hours" for pages, and "10% budget consumption in three days as a good baseline for ticket alerts". A rule fires when **both** windows are over the rate. The long window makes it sure that the budget is really burning; the short one, "A good guideline is to make the short window 1/12 the duration of the long window", makes the alert stop soon after the errors stop, instead of an hour later: the chapter calls that delay the **reset time**.

When does a rule fire? At a steady error ratio e from a clean start, the long window's average reaches burn rate × (1 − objective) after

```
time to fire = (1 − objective) ÷ e × window × burn rate
```

the formula the chapter gives, true while the time is shorter than the window.
"#,
            percent(consumed(14.4, 1.0)),
            percent(consumed(6.0, 6.0)),
            percent(consumed(1.0, 72.0)),
        ),
    )
    .number(
        "burn",
        "Drukte's availability objective is 99.5%. Over the last six hours, 1.5% of requests failed. What is the burn rate?",
        burn_q,
        "",
        &format!(
            "1.5% ÷ 0.5% = {}. At that rate the 30-day budget lasts 30 ÷ 3 = 10 days.

Neither page fires: the six-hour rule wants 6 × 0.5% = 3%. That is the design: a burn of 3 is a problem for the morning, not for three in the night, and the ticket rule catches it. From a clean start it fires after (0.5% ÷ 1.5%) × 72 h × 1 = {} hours, having consumed {} of the budget. The tempting 1.5 reads the error ratio as the burn rate, which is only true of a 99% objective.",
            tidy(burn_q, 2),
            tidy(ticket_q / 60.0, 0),
            percent(consumed(1.0, 72.0)),
        ),
    )
    .hint("Divide the error ratio by the share of requests the objective allows to fail.")
    .about(
        "fire",
        "Drukte's errors jump from none to 10% of requests and stay there. After how many minutes does the page rule of 1 hour at burn rate 14.4 fire? (Its 5-minute window is over the rate from the fifth minute.)",
        fire,
        0.1,
        "min",
        &format!(
            "(1 − 0.995) ÷ 0.10 × 60 min × 14.4 = {} minutes. The rule wants the last hour's error ratio above 14.4 × 0.5% = 7.2%; with 10% failing from a clean start, the hour's average is 10% × t ÷ 60, which passes 7.2% at t = 43.2.

By then the incident has spent 43.2 × 1 250 × 10% = {} requests, {} of the budget, exactly the 2% of the table. That is no coincidence: the rule fires when the hour has spent 2%, whatever the error ratio. At 100% failing it fires after {} minutes, at 7.3% after nearly an hour, and below 7.2% never; then the six-hour rule takes over.",
            tidy(fire, 1),
            grouped((fire * per_minute() * 0.10).round() as u128),
            percent(fire * per_minute() * 0.10 / budget),
            tidy(minutes_to_fire(AVAIL, 1.0, 60.0, 14.4), 2),
        ),
    )
    .hint("The hour's average error ratio grows as 10% × t ÷ 60 minutes. When does it pass 14.4 × 0.5%?")
    .figure(
        fig("cops-burn"),
        &format!(
            "Thirty days of Drukte's availability, minute by minute, from a fixed sequence: a background of 0.01% to 0.03% failing, a **blip** on day 4 (10 minutes at 20%, {} of the budget), an **outage** on day 12 (20 minutes at 100%, {}), and a **leak** from day 20 06:00 to day 21 18:00 (4% failing, {}). Traffic is taken as even. The curve is each hour's burn rate on a logarithmic axis; below it, when the rules you pick page and file tickets. The lines under the chart say, for each event, when the first alert came and how much of the budget was gone by then.",
            percent(rules[0].event_spent(0)),
            percent(rules[0].event_spent(1)),
            percent(rules[0].event_spent(2)),
        ),
    )
    .goal(
        "leak",
        "Pick rules that alert on the leak before it has spent 10% of the budget, and send no page for the blip.",
        fig("cops-burn"),
        "leak_max=10&false=0",
        &format!(
            "The Workbook's rules. With both windows, the six-hour page fires {} into the leak, with {} of the budget gone, and the ticket rule {} in, at {}. The plain threshold pages on the blip ({}), and on the leak at once; the single hour at 14.4 never sees the leak at all, since 4% is a burn rate of 8.

The long windows alone also pass this goal; compare their pages after the outage. Without the short windows the six-hour rule keeps paging for {} after the outage ended; with them, for {}. A page that goes on for hours after the fix teaches whoever carries the pager to ignore it.",
            mins(rules[3].first_alert(2).map(|(t, _)| t)),
            percent(rules[3].first_alert(2).map_or(0.0, |(_, s)| s)),
            mins(rules[3].first_ticket(2)),
            percent(rules[3].spent_after(2, rules[3].first_ticket(2).unwrap_or(0))),
            counted(rules[0].false_pages(), "false page", "false pages"),
            mins(rules[2].reset(1)),
            mins(rules[3].reset(1)),
        ),
    )
    .hint("The leak burns at 8. Which rules can fire below 14.4, and which also stay quiet for 10 minutes at 20%?")
    .text(
        &format!(
            r#"
**An alert is for a person to act on.** Chapter 6 again: "Every page should be actionable", and the question to ask of a rule: "Can I take action in response to this alert?" The Workbook adds that "pages and tickets are the only valid ways to get a human to take action". A dashboard is for looking; an alert is a request for work, and it carries the first step of that work with it. In Prometheus's rule files (`docs/configuration/alerting_rules.md`) the `annotations` hold it:

```yaml
groups:
- name: drukte-availability
  rules:
  - alert: DrukteAvailabilityFastBurn
    expr: |
      (
          sum(rate(drukte_requests_total{{code=~"5.."}}[1h])) / sum(rate(drukte_requests_total[1h])) > (14.4 * 0.005)
        and
          sum(rate(drukte_requests_total{{code=~"5.."}}[5m])) / sum(rate(drukte_requests_total[5m])) > (14.4 * 0.005)
      )
      or
      (
          sum(rate(drukte_requests_total{{code=~"5.."}}[6h])) / sum(rate(drukte_requests_total[6h])) > (6 * 0.005)
        and
          sum(rate(drukte_requests_total{{code=~"5.."}}[30m])) / sum(rate(drukte_requests_total[30m])) > (6 * 0.005)
      )
    labels:
      severity: page
    annotations:
      summary: Drukte is spending its 30-day availability budget fast.
      runbook: Open the serving dashboard. Errors on one replica, restart it; on all, roll back the last pointer; 503s, look at the queue.
```

**The on-call view, for one person.** Drukte has one operator, who sleeps. So the line between a page and a ticket is drawn by two questions: is something being lost now that cannot be won back, and can a person at 03:00 do something about it?

- **Wakes him** (page): availability or latency burning fast (2% in an hour, 5% in six): people get errors now. Freshness burning fast: a writer down all night makes every check-in of those hours late, and six off-peak hours are {} check-ins, {} of the month's freshness budget. The log's disk past 80%: once it is full, the gates' buffers fill, and a check-in a gate drops is gone for good.
- **Waits for the morning** (ticket): every slow burn (10% in three days); a model older than 26 hours, which means the night's run missed and the server is answering with yesterday's model and saying so; a training run that needed a retry; a quarantine that grows; the loader failing to reach the registry while the model in service is fine.

Each alert has a runbook line, and a page without one is a bug in the alerting. Each page is reviewed the next day: did it need a person, and could a ticket have done?
"#,
            grouped((off_peak_events() * 6.0 * 3600.0).round() as u128),
            percent(night),
        ),
    )
    .text(
        &format!(
            r#"
**The failure drill.** A drill is an experiment, and the Principles of Chaos Engineering (principlesofchaos.org, last updated March 2019) give its form in four steps: "Start by defining 'steady state' as some measurable output of a system that indicates normal behavior"; "Hypothesize that this steady state will continue in both the control group and the experimental group"; "Introduce variables that reflect real world events like servers that crash, hard drives that malfunction", and so on; "Try to disprove the hypothesis by looking for a difference in steady state". One of its advanced principles is "Minimize Blast Radius": "Experimenting in production has the potential to cause unnecessary customer pain." So a drill is planned like a release: what it may break, when it stops, and what budget it may spend. Drukte's first, written before it is run:

> **Drill 1: the writer stops.** *Steady state*: in the hour before, every check-in queryable within 5 minutes, lag under 2 000 records. *Hypothesis*: if the table writer stops for ten minutes, freshness breaks its objective, serving does not, and no check-in is lost or doubled after it returns. *Blast radius*: one process; the log keeps a week; serving and training do not read the writer. *Abort*: the lag passes 30 minutes of check-ins, or any serving alert fires: start the writer at once. *Injection*: at 10:00 on a weekday, `kill -9` the writer's pid, captured when the drill script started it, then start it again at 10:10. *Budget*: freshness may spend up to 10% (the example's choice); the drill does not run if less than a quarter is left.

The figure is Drukte's model of itself, the one the hypothesis comes from: five boxes, with the buffers and retries of the earlier lessons. A check-in reaches the log 5 s after its event time; the writer commits every 60 s, a commit takes 20 s, and after a stop it catches up at {} check-ins a second (the example's choice, more than twice the peak); the log keeps a week; each gate holds {} minutes of check-ins when the log refuses them (the model's choice). The serving path is the serving lesson's: four replicas of μ = 50 a second, the M/M/1 formula, and a load balancer that needs {} s to notice a dead replica (the model's choice).
"#,
            tidy(D_CATCHUP, 0),
            tidy(D_GATE_BUFFER / 60.0, 0),
            tidy(D_DETECT, 0),
        ),
    )
    .figure(
        fig("cops-drill"),
        "Drukte's five boxes with one fault you pick, at its time of day, for as long as you set. The writer is killed just after a table commit and before it commits its offset, the worst moment; **the table commit records offsets** is the data lesson's `txn`. The table gives each indicator over the drill's window, from the fault's start to an hour after it ends, against its objective, the share of its 30-day budget the drill spent, and how long after the start it first moved. The strip below is the share of each minute's check-ins that were late. Rates, buffers and times are the model's choices.",
    )
    .goal(
        "freshonly",
        "Find a drill that breaks the freshness objective over its window and nothing else: serving and training hold, and no check-in is lost or doubled.",
        fig("cops-drill"),
        "fresh_ok=0&others_ok=1&lost=0&doubled=0",
        &format!(
            "Drill 1 as written, with **the table commit records offsets** on: {} of the window's check-ins are queryable in time, against 99%, and the drill spends {} of the freshness budget; latency, availability and training hold, and nothing is lost or doubled. Without the `txn` the same drill doubles {} check-ins, the batch whose offset never reached the group: the hypothesis's last clause is what the drill was for.

Filling the log's disk for ten minutes does it too, since the gates hold what the log refuses. For more than {} minutes it does not: the gates' buffers fill and check-ins are lost, {} of them at {} minutes.",
            percent(writer.fresh_share()),
            percent(writer.fresh_spent()),
            grouped(writer_no_txn.doubled() as u128),
            tidy(D_GATE_BUFFER / 60.0, 0),
            grouped(disk_long.lost() as u128),
            disk_long.minutes,
        ),
    )
    .hint("Start from the writer. What else does the drill break as it starts, and which switch stops that?")
    .goal(
        "longest",
        "Stop the writer, and find the longest stop, in whole minutes, that spends under 10% of the freshness budget.",
        fig("cops-drill"),
        "fault=0&fresh_spent_max=10&longest=1",
        &format!(
            "{} minutes spend {}; {} minutes spend {}. The budget is 1% of 30 days of check-ins, {}; at 10:00 they arrive at {} a second, so every minute the writer is down makes about {} more late, and the first few minutes of a stop cost nothing, because 5 minutes minus the 85 s of a normal commit is slack.

This is the number the drill's plan needs: it sets the abort condition. A drill planned at 10 minutes, with an abort at 30, can never spend more than the policy allows, whatever goes wrong while it runs.",
            longest,
            percent(at_longest.fresh_spent()),
            longest + 1,
            percent(past_longest.fresh_spent()),
            grouped(fresh_budget() as u128),
            tidy(off_peak_events(), 1),
            grouped((off_peak_events() * 60.0).round() as u128),
        ),
    )
    .hint("Raise the minutes until the freshness budget spent passes 10%, then step back one.")
    .text(
        &format!(
            r#"
**Drukte's five drills**, each run in the figure first, so that the hypothesis is written from a model and the drill can disprove it:

1. **Stop the writer** for 10 minutes at 10:00. Freshness moves after {}: {} of the window's check-ins in time, {} of the budget. Serving does not notice. With the `txn`, nothing lost or doubled.
2. **Kill a training worker at 03:00**, down 30 minutes before the scheduler runs it again. The fit loses the 6 minutes since its 02:54 checkpoint, waits, restarts in 5, and ends at {} instead of 03:54; the model is published at {}. Nothing else moves. The night survives a worker down for up to {} minutes; past that, the server keeps yesterday's model, says `"stale": true`, and the ticket for a model older than 26 hours is filed: training breaks its objective, and only training.
3. **Make the registry unreachable at 06:00**, for 30 minutes. Tonight's model was published at 04:14 and loaded within a minute, so no indicator moves at all. The drill passes only if the dashboard shows the {} failed look-ups of the four loaders (one a minute each, the model's choice); if it shows nothing, the drill has found a blind spot, which is a result.
4. **Kill a serving replica at 08:00**, the peak, restarted after 10 minutes. The {} requests sent to it before the load balancer notices fail, {} of the availability budget; the three left take 16.7 a second each, and the share answered within the server's 150 ms over the window is {}. Both objectives hold, as the N + 1 of the serving lesson promised.
5. **Fill the log's disk** at 10:00 for 10 minutes. The gates hold the check-ins and send them when the disk has room: freshness moves as for the writer, {} in time, and nothing is lost. At 40 minutes, {} check-ins are.

**After each drill**, a short record in the form of a postmortem. Chapter 15 of the SRE book, "Postmortem Culture: Learning from Failure", asks that it "focus on identifying the contributing causes of the incident without indicting any individual or team", and lists triggers that apply to a drill gone wrong as much as to an incident: "User-visible downtime or degradation beyond a certain threshold", "Data loss of any kind". The record says what was expected, what was seen on the dashboards and when, the budget spent, and what changes: an alert that was missing, a buffer that was too small, a runbook line that was wrong. A drill that changes nothing was either perfect or not looked at.
"#,
            mins(writer.first_late_minutes()),
            percent(writer.fresh_share()),
            percent(writer.fresh_spent()),
            hhmm(train.out.fit_end as i64),
            hhmm((train.out.fit_end + 20.0) as i64),
            train_longest,
            grouped(registry.loader_failures() as u128),
            grouped(replica.out.failed.round() as u128),
            percent(replica.avail_spent()),
            percent(replica.latency_share()),
            percent(disk.fresh_share()),
            grouped(disk_long.lost() as u128),
        ),
    )
    .text(
        "**What you can do now**

- Name the four golden signals of a serving path, and their counterparts for a pipeline and a batch job.
- Choose a counter, a gauge or a histogram for a quantity, write it in Prometheus's text format, and turn counters into indicators with `rate()`.
- Estimate a percentile from buckets as `histogram_quantile` does, bound its error by the bucket's width, put 200 ms among the bounds, and add buckets across replicas instead of averaging percentiles.
- Price an error budget in minutes and in requests, at the peak and at night, and say what spends it and what happens when it is gone.
- Compute a burn rate and the time a rule takes to fire, and alert with two windows and two burn rates: pages for fast burns, tickets for slow ones, each with a runbook line.
- Plan a failure drill with a hypothesis, a blast radius, an abort condition and a budget, predict it from a model, run it, and write its record without blame.

Now write the operations section of your own design document: the signals of each path, the metrics with their types and bounds, the error budget policy, the alert rules with their runbook lines, and the first drill's plan.

Next: the report.",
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

/// A number in [0, 1) from `seed`.
fn unit(seed: u64) -> f64 {
    (mix(seed) >> 11) as f64 / (1_u64 << 53) as f64
}

/// Whether `have` is `want`, a number.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
}

/// Whether `have` is at most `want`.
fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

/// Whether a flag is `want` ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// A share as a percentage people read: "63.4%", "0.95%".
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

/// A relative error with its sign: "+23.8%", "−1.2%".
fn signed(e: f64) -> String {
    let text = tidy((e * 100.0).abs(), 1);
    if e < 0.0 {
        format!("\u{2212}{text}%")
    } else {
        format!("+{text}%")
    }
}

/// "1 false page", "3 false pages".
fn counted(n: usize, one: &str, many: &str) -> String {
    crate::kit::counted(n, one, many)
}

/// Minutes as people say them: "45 min", "4 h 25 min", or "never".
fn mins(minutes: Option<usize>) -> String {
    match minutes {
        None => "never".to_owned(),
        Some(m) if m < 60 => format!("{m} min"),
        Some(m) if m % 60 == 0 => format!("{} h", m / 60),
        Some(m) => format!("{} h {} min", m / 60, m % 60),
    }
}

/// Minutes after midnight as a clock: "04:05".
fn hhmm(minutes: i64) -> String {
    let m = minutes.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

// The histogram.

/// Latencies in the fixed sequence.
const H_N: usize = 20_000;
/// The sets of bounds on offer, in ms; +Inf follows each.
const H_SETS: [(&str, &[f64]); 4] = [
    ("decades", &[10.0, 100.0, 1000.0]),
    ("coarse", &[50.0, 100.0, 250.0, 500.0, 1000.0]),
    (
        "around 200",
        &[25.0, 50.0, 100.0, 150.0, 200.0, 300.0, 500.0, 1000.0],
    ),
    (
        "every 25 ms",
        &[
            25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 175.0, 200.0, 225.0, 250.0, 275.0, 300.0, 325.0,
            350.0, 375.0, 400.0, 1000.0,
        ],
    ),
];
/// The percentiles on offer: per 1 000, and their names.
const H_QS: [(u32, &str); 4] = [(500, "50th"), (900, "90th"), (990, "99th"), (999, "99.9th")];
/// The span drawn, in ms.
const H_TOP: f64 = 600.0;

/// One latency of the fixed sequence, in ms.
fn h_latency(i: u64) -> f64 {
    let (u, v) = (unit(2 * i + 1), unit(2 * i + 2));
    if u < 0.95 {
        15.0 - 30.0 * (1.0 - v).ln()
    } else {
        60.0 - 70.0 * (1.0 - v).ln()
    }
}

/// Latencies in buckets whose bounds are picked from sets.
#[derive(Clone, Debug)]
pub struct Hist {
    set: usize,
    q: usize,
    /// The latencies, sorted.
    xs: Vec<f64>,
}

impl Hist {
    pub fn new(spec: &FigureSpec) -> Self {
        let q = spec.number("q", 99.0);
        let q = H_QS
            .iter()
            .position(|(p, _)| (f64::from(*p) / 10.0 - q).abs() < 1e-9)
            .unwrap_or(2);
        Self::with(stop(spec.number("set", 0.0), 0, 3) as usize, q)
    }

    fn with(set: usize, q: usize) -> Self {
        let mut xs: Vec<f64> = (0..H_N as u64).map(h_latency).collect();
        xs.sort_by(f64::total_cmp);
        Self { set, q, xs }
    }

    fn bounds(&self) -> &'static [f64] {
        H_SETS[self.set].1
    }

    fn q(&self) -> f64 {
        f64::from(H_QS[self.q].0) / 1000.0
    }

    /// Requests at or under `ms`.
    fn under(&self, ms: f64) -> usize {
        self.xs.partition_point(|x| *x <= ms)
    }

    /// The buckets: each bound in seconds with its cumulative count.
    fn buckets(&self) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = self
            .bounds()
            .iter()
            .map(|b| (b / 1000.0, self.under(*b) as f64))
            .collect();
        out.push((f64::INFINITY, self.xs.len() as f64));
        out
    }

    /// The true percentile: the smallest latency that at least that share
    /// of them do not exceed.
    fn truth(&self) -> f64 {
        let k = (self.xs.len() * H_QS[self.q].0 as usize)
            .div_ceil(1000)
            .max(1);
        self.xs[k - 1]
    }

    /// What `histogram_quantile` returns, in ms.
    fn estimate(&self) -> f64 {
        bucket_quantile(self.q(), &self.buckets()) * 1000.0
    }

    fn error(&self) -> f64 {
        self.estimate() / self.truth() - 1.0
    }

    fn within_true(&self, ms: f64) -> f64 {
        self.under(ms) as f64 / self.xs.len() as f64
    }

    fn exact200(&self) -> bool {
        self.bounds().iter().any(|b| (*b - 200.0).abs() < 1e-9)
    }

    /// Whether the estimate came from the +Inf bucket.
    fn in_top(&self) -> bool {
        let bs = self.buckets();
        let rank = self.q() * self.xs.len() as f64;
        bs[..bs.len() - 1].iter().all(|(_, c)| *c < rank)
    }

    fn bounds_text(&self) -> String {
        let list: Vec<String> = self.bounds().iter().map(|b| tidy(*b, 0)).collect();
        if list.len() > 8 {
            "every 25 ms to 400, then 1 000 and +Inf".to_owned()
        } else {
            format!("{} ms and +Inf", list.join(", "))
        }
    }

    fn share_text(&self) -> String {
        if self.exact200() {
            format!(
                "within 200 ms: {} by the le=\"0.2\" bucket, exact",
                percent(self.within_true(200.0))
            )
        } else {
            format!(
                "within 200 ms: {} in truth; no bucket ends at 200, so the buckets cannot say",
                percent(self.within_true(200.0))
            )
        }
    }
}

impl Figure for Hist {
    fn size(&self) -> (u32, u32) {
        (400, 324)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (l, r, top, bottom) = (44.0, 392.0, 54.0, 236.0);
        let lo = match self.q {
            0 => 0.0,
            1 => 0.8,
            2 => 0.95,
            _ => 0.99,
        };
        let n = self.xs.len() as f64;
        let x_of = |ms: f64| l + (r - l) * ms.clamp(0.0, H_TOP) / H_TOP;
        let y_of =
            |share: f64| bottom - (bottom - top) * ((share - lo) / (1.0 - lo)).clamp(0.0, 1.0);
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!("Bounds: {}", self.bounds_text()),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "{} percentile: true {} ms, histogram_quantile {} ms ({})",
                H_QS[self.q].1,
                tidy(self.truth(), 1),
                tidy(self.estimate(), 1),
                signed(self.error())
            ),
        );
        svg.rect((l, top, r - l, bottom - top), 2.0, "lf-box");
        // The bounds.
        let mut last_label = f64::NEG_INFINITY;
        for b in self.bounds() {
            if *b > H_TOP {
                continue;
            }
            let x = x_of(*b);
            svg.line((x, top), (x, bottom), "lf-rule lf-dash");
            if x - last_label >= 26.0 {
                svg.text((x, bottom + 14.0), "lf-mid lf-tiny lf-muted", &tidy(*b, 0));
                last_label = x;
            }
        }
        svg.text((l, bottom + 14.0), "lf-mid lf-tiny lf-muted", "0");
        svg.text(
            (r, bottom + 28.0),
            "lf-end lf-tiny lf-muted",
            "ms (beyond 600 at the edge)",
        );
        // The objective's 200 ms.
        let x200 = x_of(200.0);
        svg.line((x200, top), (x200, bottom), "lf-bad-line lf-dash");
        svg.text((x200 + 3.0, top + 12.0), "lf-small lf-bad", "200 ms");
        // The levels.
        svg.text((l - 4.0, top + 4.0), "lf-end lf-tiny lf-muted", "100%");
        svg.text(
            (l - 4.0, bottom + 4.0),
            "lf-end lf-tiny lf-muted",
            &format!("{}%", tidy(lo * 100.0, 0)),
        );
        let yq = y_of(self.q());
        svg.line((l, yq), (r, yq), "lf-rule");
        // The true curve.
        let mut d = String::new();
        let mut ms = 0.0;
        while ms <= H_TOP + 1e-9 {
            let share = self.under(ms) as f64 / n;
            d.push_str(&format!(
                "{}{:.1} {:.1} ",
                if d.is_empty() { "M" } else { "L" },
                x_of(ms),
                y_of(share)
            ));
            ms += 2.0;
        }
        svg.path(&d, "lf-none lf-line");
        // The histogram's straight lines.
        let mut d = format!("M{:.1} {:.1} ", x_of(0.0), y_of(0.0));
        for (b, c) in self.buckets() {
            let ms = (b * 1000.0).min(H_TOP);
            let share = if b.is_finite() { c / n } else { 1.0 };
            if b.is_finite() && b * 1000.0 > H_TOP {
                // Draw to the edge along the bucket's line.
                let prev = self
                    .bounds()
                    .iter()
                    .copied()
                    .rfind(|x| *x <= H_TOP)
                    .unwrap_or(0.0);
                let pc = self.under(prev) as f64 / n;
                let t = (H_TOP - prev) / (b * 1000.0 - prev);
                d.push_str(&format!(
                    "L{:.1} {:.1} ",
                    x_of(H_TOP),
                    y_of(pc + (share - pc) * t)
                ));
                break;
            }
            if !b.is_finite() {
                break;
            }
            d.push_str(&format!("L{:.1} {:.1} ", x_of(ms), y_of(share)));
        }
        svg.path(&d, "lf-none lf-accent-line");
        // The two answers.
        let xt = x_of(self.truth());
        svg.circle((xt, yq), 4.0, "lf-dot");
        svg.line((xt, yq), (xt, bottom), "lf-line lf-thin");
        let xe = x_of(self.estimate());
        svg.circle((xe, yq), 4.0, "lf-fill-accent");
        svg.line((xe, yq), (xe, bottom), "lf-accent-line lf-thin");
        let (tl, el) = if xe >= xt {
            ((xt - 4.0, "lf-end"), (xe + 4.0, ""))
        } else {
            ((xt + 4.0, ""), (xe - 4.0, "lf-end"))
        };
        svg.text((tl.0, yq - 6.0), &format!("lf-small {}", tl.1), "true");
        let (word, wide) = if self.estimate() > H_TOP {
            ("estimate, off the edge", 126.0)
        } else {
            ("estimate", 50.0)
        };
        // Too near the right edge for the label on the right of its
        // point: it goes on the left, under the line, clear of "true".
        let (ex, ey, anchor) = if el.1.is_empty() && el.0 + wide > 396.0 {
            (xe - 4.0, yq + 16.0, "lf-end")
        } else {
            (el.0, yq - 6.0, el.1)
        };
        svg.text((ex, ey), &format!("lf-small lf-accent {anchor}"), word);
        // The share on two lines when the buckets cannot say it.
        let share = self.share_text();
        match share.split_once("; ") {
            Some((head, tail)) => {
                svg.text((8.0, 278.0), "lf-small", &format!("{head};"));
                svg.text((8.0, 294.0), "lf-small", tail);
            }
            None => {
                svg.text((8.0, 278.0), "lf-small", &share);
            }
        }
        svg.text(
            (8.0, 314.0),
            "lf-small lf-muted",
            if self.in_top() {
                "The percentile is in the +Inf bucket: the answer is the last finite bound."
            } else {
                "Dark: the true share up to each time. Accent: the buckets joined by lines."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "set",
                "Bounds",
                &H_SETS.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
                self.set,
            ),
            pick(
                "q",
                "Percentile",
                &H_QS.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
                self.q,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("set") {
            self.set = i.min(H_SETS.len() - 1);
        }
        if let Some(i) = action.picked("q") {
            self.q = i.min(H_QS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With bounds {}, the {} percentile of {} latencies is {} ms and histogram_quantile estimates {} ms, {} off; {}.",
            self.bounds_text(),
            H_QS[self.q].1,
            grouped(self.xs.len() as u128),
            tidy(self.truth(), 1),
            tidy(self.estimate(), 1),
            signed(self.error()),
            self.share_text(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "q" => is(want, f64::from(H_QS[self.q].0) / 10.0),
            "set" => is(want, self.set as f64),
            "within5" => flag(want, self.error().abs() <= 0.05),
            "exact200" => flag(want, self.exact200()),
            _ => false,
        })
    }
}

// The error budget.

/// The objectives on offer.
const B_OBJECTIVES: [(f64, &str); 3] = [(0.99, "99%"), (0.995, "99.5%"), (0.999, "99.9%")];
/// Today, as a day of the window.
const B_TODAY: f64 = 10.0;
/// The most incidents in the list.
const B_MAX: usize = 6;

/// An objective's budget and the incidents that spent it.
#[derive(Clone, Debug)]
pub struct Budget {
    objective: usize,
    /// The next incident's length in minutes and its share failing, %.
    minutes: u32,
    share: u32,
    incidents: Vec<(u32, u32)>,
}

impl Budget {
    pub fn new(spec: &FigureSpec) -> Self {
        let o = spec.number("objective", 99.5);
        Self {
            objective: B_OBJECTIVES
                .iter()
                .position(|(v, _)| (v * 100.0 - o).abs() < 1e-9)
                .unwrap_or(1),
            minutes: stop(spec.number("minutes", 30.0), 1, 600),
            share: stop(spec.number("share", 100.0) / 5.0, 1, 20) * 5,
            incidents: Vec::new(),
        }
    }

    fn budget(&self) -> f64 {
        budget_requests(B_OBJECTIVES[self.objective].0)
    }

    fn cost(minutes: u32, share: u32) -> f64 {
        f64::from(minutes) * per_minute() * f64::from(share) / 100.0
    }

    fn spent(&self) -> f64 {
        self.incidents.iter().map(|(m, s)| Self::cost(*m, *s)).sum()
    }

    fn fraction(&self) -> f64 {
        self.spent() / self.budget()
    }

    /// The day the budget runs out at the rate of the first days.
    fn runs_out(&self) -> Option<f64> {
        let f = self.fraction();
        (f > 0.0).then(|| B_TODAY / f)
    }

    fn runs_out_text(&self) -> String {
        match self.runs_out() {
            None => "Nothing spent yet: at this rate the budget lasts the window.".to_owned(),
            Some(d) if d <= B_TODAY + 1e-9 => {
                "The budget is already spent: only fixes until the window has budget again."
                    .to_owned()
            }
            Some(d) if d <= WINDOW_DAYS => format!(
                "At the rate of the first {} days, the budget runs out on day {}.",
                tidy(B_TODAY, 0),
                tidy(d, 1)
            ),
            Some(_) => format!(
                "At the rate of the first {} days, the budget lasts the window.",
                tidy(B_TODAY, 0)
            ),
        }
    }

    fn incident_text(minutes: u32, share: u32, budget: f64) -> String {
        let cost = Self::cost(minutes, share);
        format!(
            "{} min at {}% failing: {} requests, {}",
            minutes,
            share,
            grouped(cost.round() as u128),
            percent(cost / budget)
        )
    }
}

impl Figure for Budget {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let budget = self.budget();
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "Objective {} over 30 days, {} requests a day",
                B_OBJECTIVES[self.objective].1,
                grouped(day_requests() as u128)
            ),
        );
        svg.text(
            (8.0, 34.0),
            "lf-small lf-muted",
            &format!(
                "Budget: {} failed requests, or {} min of complete outage",
                grouped(budget.round() as u128),
                tidy(budget / per_minute(), 1)
            ),
        );
        let f = self.fraction();
        svg.rect((8.0, 44.0, 384.0, 22.0), 4.0, "lf-box");
        if f > 0.0 {
            let class = if f >= 1.0 {
                "lf-fill-bad"
            } else if f >= 0.75 {
                "lf-fill-warn"
            } else {
                "lf-fill-accent"
            };
            svg.rect((8.0, 44.0, 384.0 * f.min(1.0), 22.0), 4.0, class);
        }
        svg.text(
            (8.0, 84.0),
            "lf-small",
            &format!(
                "Spent {} ({} requests); left {}",
                percent(f),
                grouped(self.spent().round() as u128),
                if f >= 1.0 {
                    "nothing".to_owned()
                } else {
                    percent(1.0 - f)
                }
            ),
        );
        svg.text(
            (8.0, 106.0),
            "lf-small lf-muted",
            &format!(
                "Incidents in the first {} days (press one to remove it):",
                tidy(B_TODAY, 0)
            ),
        );
        if self.incidents.is_empty() {
            svg.text(
                (8.0, 128.0),
                "lf-small lf-muted",
                "none yet: set one below and press Add incident",
            );
        }
        for (i, (m, s)) in self.incidents.iter().enumerate() {
            let y = 114.0 + 22.0 * i as f64;
            let label = format!("{}. {}", i + 1, Self::incident_text(*m, *s, budget));
            svg.hit(
                &format!("inc:{i}"),
                &format!("Remove incident {}", i + 1),
                |s| {
                    s.rect((8.0, y, 384.0, 19.0), 3.0, "lf-bit");
                    s.text((14.0, y + 14.0), "lf-small", &label);
                },
            );
        }
        svg.text(
            (8.0, 266.0),
            "lf-small",
            &format!(
                "Next: {}",
                Self::incident_text(self.minutes, self.share, budget)
            ),
        );
        svg.text((8.0, 288.0), "lf-small", &self.runs_out_text());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "objective",
                "Objective",
                &B_OBJECTIVES.iter().map(|(_, n)| *n).collect::<Vec<_>>(),
                self.objective,
            ),
            slider(
                "minutes",
                "Incident length",
                (1.0, 600.0, 1.0),
                f64::from(self.minutes),
                format!("{} min", self.minutes),
            ),
            slider(
                "share",
                "Requests failing",
                (5.0, 100.0, 5.0),
                f64::from(self.share),
                format!("{}%", self.share),
            ),
            button("add", "Add incident", self.incidents.len() < B_MAX),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("objective") {
            self.objective = i.min(B_OBJECTIVES.len() - 1);
        }
        if let Some(v) = action.set("minutes") {
            self.minutes = stop(v, 1, 600);
        }
        if let Some(v) = action.set("share") {
            self.share = stop(v / 5.0, 1, 20) * 5;
        }
        if action.pressed() == Some("add") && self.incidents.len() < B_MAX {
            self.incidents.push((self.minutes, self.share));
        }
        if let Some(i) = action.hit("inc:").and_then(|i| i.parse::<usize>().ok())
            && i < self.incidents.len()
        {
            self.incidents.remove(i);
        }
    }

    fn readout(&self) -> String {
        format!(
            "Objective {}: a budget of {} failed requests; {} so far, spending {} of it and leaving {}. {}",
            B_OBJECTIVES[self.objective].1,
            grouped(self.budget().round() as u128),
            counted(self.incidents.len(), "incident", "incidents"),
            percent(self.fraction()),
            if self.fraction() >= 1.0 {
                "nothing".to_owned()
            } else {
                percent(1.0 - self.fraction())
            },
            self.runs_out_text(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "objective" => is(want, B_OBJECTIVES[self.objective].0 * 100.0),
            "half" => flag(want, (self.fraction() - 0.5).abs() < 1e-9),
            "whole_under" => want.parse::<f64>().is_ok_and(|limit| {
                self.incidents.iter().any(|(m, s)| {
                    f64::from(*m) < limit && Self::cost(*m, *s) >= self.budget() - 1e-6
                })
            }),
            "spent_min" => want
                .parse::<f64>()
                .is_ok_and(|w| self.fraction() * 100.0 >= w - 1e-9),
            _ => false,
        })
    }
}

// The burn rate.

/// Minutes in the 30 days.
const R_N: usize = 43_200;
/// The share of requests the availability objective allows to fail.
const R_B: f64 = 1.0 - AVAIL;

const fn at(day: usize, hour: usize, minute: usize) -> usize {
    day * 1440 + hour * 60 + minute
}

/// The events of the trace: name, first and last minute (exclusive), the
/// error ratio, and whether it is worth a page.
const R_EVENTS: [(&str, usize, usize, f64, bool); 3] = [
    ("blip", at(4, 14, 0), at(4, 14, 10), 0.20, false),
    ("outage", at(12, 8, 0), at(12, 8, 20), 1.0, true),
    ("leak", at(20, 6, 0), at(21, 18, 0), 0.04, true),
];

/// The rule sets on offer.
const R_RULES: [&str; 4] = [
    "10 min at 0.5%",
    "1 h at 14.4",
    "Workbook, long windows",
    "Workbook, both windows",
];

/// One span of an alert firing, in minutes.
#[derive(Clone, Copy, Debug)]
struct Span {
    start: usize,
    end: usize,
    page: bool,
    /// The event it is put down to, if any.
    event: Option<usize>,
}

/// A 30-day trace of error ratios, and the rules that watch it.
#[derive(Clone, Debug)]
pub struct Burn {
    rules: usize,
    /// Prefix sums of the error ratio, one entry a minute and one more.
    pre: Vec<f64>,
    spans: Vec<Span>,
}

impl Burn {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(stop(spec.number("rules", 0.0), 0, 3) as usize)
    }

    fn trace() -> Vec<f64> {
        let mut r: Vec<f64> = (0..R_N as u64)
            .map(|i| 0.0001 + 0.0002 * unit(i + 7_000_000))
            .collect();
        for (_, s, e, v, _) in R_EVENTS {
            for x in &mut r[s..e] {
                *x = v;
            }
        }
        r
    }

    fn with(rules: usize) -> Self {
        let mut pre = Vec::with_capacity(R_N + 1);
        pre.push(0.0);
        for x in Self::trace() {
            pre.push(pre.last().copied().unwrap_or(0.0) + x);
        }
        let mut burn = Self {
            rules,
            pre,
            spans: Vec::new(),
        };
        burn.spans = burn.find_spans();
        burn
    }

    /// The mean error ratio of the `w` minutes ending with minute `i`.
    fn avg(&self, i: usize, w: usize) -> f64 {
        let w = w.min(i + 1);
        (self.pre[i + 1] - self.pre[i + 1 - w]) / w as f64
    }

    /// Whether the rules page, and whether they file a ticket, at `i`.
    fn fires(&self, i: usize) -> (bool, bool) {
        let over = |w: usize, burn: f64| self.avg(i, w) > burn * R_B;
        match self.rules {
            0 => (self.avg(i, 10) >= R_B, false),
            1 => (over(60, 14.4), false),
            2 => (over(60, 14.4) || over(360, 6.0), over(4320, 1.0)),
            _ => (
                (over(60, 14.4) && over(5, 14.4)) || (over(360, 6.0) && over(30, 6.0)),
                over(4320, 1.0) && over(360, 1.0),
            ),
        }
    }

    fn find_spans(&self) -> Vec<Span> {
        let mut spans = Vec::new();
        let mut open: [Option<usize>; 2] = [None, None];
        for i in 0..=R_N {
            let now = if i < R_N {
                let (p, t) = self.fires(i);
                [p, t]
            } else {
                [false, false]
            };
            for k in 0..2 {
                match (open[k], now[k]) {
                    (None, true) => open[k] = Some(i),
                    (Some(s), false) => {
                        spans.push(Span {
                            start: s,
                            end: i,
                            page: k == 0,
                            event: R_EVENTS
                                .iter()
                                .position(|(_, es, ee, _, _)| *es <= s && s < ee + 60),
                        });
                        open[k] = None;
                    }
                    _ => {}
                }
            }
        }
        spans
    }

    /// The share of the 30-day budget spent from minute `from` to `to`.
    fn spent_between(&self, from: usize, to: usize) -> f64 {
        (self.pre[to.min(R_N)] - self.pre[from]) / (R_B * R_N as f64)
    }

    fn event_spent(&self, e: usize) -> f64 {
        self.spent_between(R_EVENTS[e].1, R_EVENTS[e].2)
    }

    /// The share spent by event `e` from its start until `after` minutes
    /// later, the alert's minute included.
    fn spent_after(&self, e: usize, after: usize) -> f64 {
        let s = R_EVENTS[e].1;
        self.spent_between(s, s + after + 1)
    }

    fn first(&self, e: usize, page: Option<bool>) -> Option<usize> {
        self.spans
            .iter()
            .filter(|s| s.event == Some(e) && page.is_none_or(|p| s.page == p))
            .map(|s| s.start - R_EVENTS[e].1)
            .min()
    }

    /// Minutes from the event's start to its first alert of any kind,
    /// with the budget spent by then.
    fn first_alert(&self, e: usize) -> Option<(usize, f64)> {
        self.first(e, None).map(|t| (t, self.spent_after(e, t)))
    }

    fn first_page(&self, e: usize) -> Option<usize> {
        self.first(e, Some(true))
    }

    fn first_ticket(&self, e: usize) -> Option<usize> {
        self.first(e, Some(false))
    }

    /// Minutes the pages for event `e` go on after it ends.
    fn reset(&self, e: usize) -> Option<usize> {
        self.spans
            .iter()
            .filter(|s| s.event == Some(e) && s.page)
            .map(|s| s.end.saturating_sub(R_EVENTS[e].2))
            .max()
    }

    /// Pages put down to nothing worth a page.
    fn false_pages(&self) -> usize {
        self.spans
            .iter()
            .filter(|s| s.page && s.event.is_none_or(|e| !R_EVENTS[e].4))
            .count()
    }

    fn pages(&self) -> usize {
        self.spans.iter().filter(|s| s.page).count()
    }

    fn event_line(&self, e: usize) -> String {
        let (name, ..) = R_EVENTS[e];
        let head = format!("{name} ({} of budget): ", percent(self.event_spent(e)));
        let tail = match (self.first_page(e), self.first_ticket(e)) {
            (None, None) => "no alert".to_owned(),
            (Some(p), _) if !R_EVENTS[e].4 => {
                format!("paged after {}, a false page", mins(Some(p)))
            }
            (Some(p), t) => {
                let mut s = format!(
                    "page after {}, {} gone",
                    mins(Some(p)),
                    percent(self.spent_after(e, p))
                );
                if let Some(t) = t {
                    s.push_str(&format!("; ticket after {}", mins(Some(t))));
                }
                s
            }
            (None, Some(t)) => format!(
                "ticket after {}, {} gone",
                mins(Some(t)),
                percent(self.spent_after(e, t))
            ),
        };
        head + &tail
    }
}

impl Figure for Burn {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (l, r, top, bottom) = (34.0, 392.0, 40.0, 166.0);
        let x_of = |minute: f64| l + (r - l) * minute / R_N as f64;
        let (b_lo, b_hi) = (0.05_f64.log10(), 200_f64.log10());
        let y_of =
            |burn: f64| bottom - (bottom - top) * (burn.max(0.05).log10() - b_lo) / (b_hi - b_lo);
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!("Rules: {}", R_RULES[self.rules]),
        );
        svg.rect((l, top, r - l, bottom - top), 2.0, "lf-box");
        for (burn, label) in [(14.4, "14.4"), (6.0, "6"), (1.0, "1")] {
            let y = y_of(burn);
            svg.line((l, y), (r, y), "lf-rule lf-dash");
            svg.text((l - 3.0, y + 4.0), "lf-end lf-tiny lf-muted", label);
        }
        svg.text((l - 3.0, top + 8.0), "lf-end lf-tiny lf-muted", "200");
        // Each hour's burn rate.
        let mut d = String::new();
        for h in 0..R_N / 60 {
            let burn = (self.pre[(h + 1) * 60] - self.pre[h * 60]) / 60.0 / R_B;
            d.push_str(&format!(
                "{}{:.1} {:.1} ",
                if d.is_empty() { "M" } else { "L" },
                x_of(h as f64 * 60.0 + 30.0),
                y_of(burn)
            ));
        }
        svg.path(&d, "lf-none lf-line");
        for (name, s, ..) in R_EVENTS {
            svg.text((x_of(s as f64), top - 4.0), "lf-mid lf-tiny", name);
        }
        for day in (0..=30).step_by(5) {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if day == 30 {
                (x_of(day as f64 * 1440.0) + 2.0, "lf-end lf-tiny lf-muted")
            } else {
                (x_of(day as f64 * 1440.0), "lf-mid lf-tiny lf-muted")
            };
            svg.text((x, bottom + 12.0), class, &format!("day {day}"));
        }
        // The alerts.
        for (row, (page, label)) in [(true, "pages"), (false, "tickets")].iter().enumerate() {
            let y = 184.0 + 18.0 * row as f64;
            svg.text((l - 3.0, y + 10.0), "lf-end lf-tiny", label);
            svg.rect((l, y, r - l, 12.0), 2.0, "lf-soft");
            for s in self.spans.iter().filter(|s| s.page == *page) {
                let x0 = x_of(s.start as f64);
                let w = (x_of(s.end as f64) - x0).max(2.0);
                let class = if *page { "lf-fill-bad" } else { "lf-fill-warn" };
                svg.rect((x0, y, w, 12.0), 1.0, class);
            }
        }
        for e in 0..R_EVENTS.len() {
            svg.text(
                (8.0, 242.0 + 20.0 * e as f64),
                "lf-small",
                &self.event_line(e),
            );
        }
        svg.text(
            (8.0, 306.0),
            "lf-small lf-muted",
            &format!(
                "{} in 30 days, {}; the trace spends {} of the budget",
                counted(self.pages(), "page", "pages"),
                counted(self.false_pages(), "false page", "false pages"),
                percent(self.spent_between(0, R_N))
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![pick("rules", "Alert rules", &R_RULES, self.rules)]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("rules")
            && i != self.rules
        {
            *self = Self::with(i.min(R_RULES.len() - 1));
        }
    }

    fn readout(&self) -> String {
        format!(
            "With the rules \"{}\": {}; {}; {}. {} in 30 days, {}.",
            R_RULES[self.rules],
            self.event_line(0),
            self.event_line(1),
            self.event_line(2),
            counted(self.pages(), "page", "pages"),
            counted(self.false_pages(), "false page", "false pages"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "rules" => is(want, self.rules as f64),
            "leak_max" => self
                .first_alert(2)
                .is_some_and(|(_, s)| at_most(want, s * 100.0)),
            "false" => is(want, self.false_pages() as f64),
            _ => false,
        })
    }
}

// The drill.

/// The faults on offer, and the minute of the day each starts.
const D_FAULTS: [(&str, u32); 5] = [
    ("stop the writer", 600),
    ("kill a training worker", 180),
    ("registry unreachable", 360),
    ("kill a serving replica", 480),
    ("fill the log's disk", 600),
];
/// The longest fault, in minutes.
const D_MAX: u32 = 180;
/// Seconds from an event to the log; the writer's interval and commit;
/// the freshness limit.
const D_GATE: i64 = 5;
const D_INTERVAL: i64 = 60;
const D_COMMIT: i64 = 20;
const D_LIMIT: i64 = 300;
/// What the writer reads a second when it has a backlog.
const D_CATCHUP: f64 = 150.0;
/// Seconds of check-ins a gate holds when the log refuses them.
const D_GATE_BUFFER: f64 = 1800.0;
/// Seconds the load balancer needs to notice a dead replica.
const D_DETECT: f64 = 10.0;
/// The training run: its start, work, checkpoint interval and cost, and
/// restart, in minutes; and the fit's deadline (lesson 3).
const D_FIT_START: f64 = 50.0;
const D_FIT_WORK: f64 = 180.0;
const D_CKPT_EVERY: f64 = 60.0;
const D_CKPT_COST: f64 = 2.0;
const D_RESTART: f64 = 5.0;
const D_DEADLINE: f64 = 340.0;

/// Check-ins a second at second `t` of the day.
fn events_at(t: i64) -> f64 {
    if t.div_euclid(3600).rem_euclid(24) == 8 {
        peak_events()
    } else {
        off_peak_events()
    }
}

/// Requests a second at second `t` of the day.
fn requests_at(t: i64) -> f64 {
    if t.div_euclid(3600).rem_euclid(24) == 8 {
        PEAK_REQ
    } else {
        off_peak_requests()
    }
}

/// Requests a second that take longer than the server's share, with `n`
/// replicas sharing `rate` at random, by the M/M/1 formula.
fn slow_rate(rate: f64, n: f64) -> f64 {
    let each = rate / n;
    if each >= MU {
        rate
    } else {
        rate * (-(MU - each) * SHARE_S).exp()
    }
}

/// When the fit ends, minutes after midnight, if a worker dies at `kill`
/// and stays down `down` minutes; with no failure when `kill` is None.
fn fit_end(kill: Option<f64>, down: f64) -> f64 {
    // Walk the schedule: work in intervals, a checkpoint after each one
    // that is not the last.
    let mut t = D_FIT_START;
    let mut done = 0.0;
    let mut saved = 0.0;
    let mut killed = false;
    while done < D_FIT_WORK - 1e-9 {
        let chunk = D_CKPT_EVERY.min(D_FIT_WORK - done);
        if let Some(k) = kill
            && !killed
            && k < t + chunk
        {
            // Dies part-way through this chunk: lose the work since the
            // last checkpoint.
            killed = true;
            t = k.max(t) + down + D_RESTART;
            done = saved;
            continue;
        }
        t += chunk;
        done += chunk;
        if done < D_FIT_WORK - 1e-9 {
            if let Some(k) = kill
                && !killed
                && k < t + D_CKPT_COST
            {
                killed = true;
                t = k.max(t) + down + D_RESTART;
                done = saved;
                continue;
            }
            t += D_CKPT_COST;
            saved = done;
        }
    }
    t
}

/// What the freshness simulation found, over the drill's window.
#[derive(Clone, Debug, Default)]
struct FreshRun {
    late: f64,
    total: f64,
    /// Seconds from the fault's start to the first check-in going late.
    first_late: Option<i64>,
    lost: f64,
    /// The batch committed just before the fault.
    last_batch: f64,
    /// Late and all check-ins by minute of event time in the window.
    by_minute: Vec<(f64, f64)>,
}

/// What kind of fault the freshness simulation plays.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Path {
    Normal,
    Writer,
    Disk,
}

/// Every check-in from an hour before the fault to well after the window,
/// second by second, as amounts: the log, the writer's batch, commits.
fn fresh_run(path: Path, t0: i64, down: i64) -> FreshRun {
    let t1 = t0 + down;
    let end = t1 + 3600;
    let mut out = FreshRun {
        by_minute: vec![(0.0, 0.0); ((end - t0) / 60) as usize],
        ..FreshRun::default()
    };
    let mut log: VecDeque<(i64, f64)> = VecDeque::new();
    let mut held: Vec<(i64, f64)> = Vec::new();
    let mut batch: Vec<(i64, f64)> = Vec::new();
    let mut pending: VecDeque<(i64, Vec<(i64, f64)>)> = VecDeque::new();
    let start = t0 - 3600;
    let mut next_commit = start + D_INTERVAL;
    for t in start..end + 1800 {
        let e = t - D_GATE;
        let rate = events_at(e);
        let refused = path == Path::Disk && (t0..t1).contains(&t);
        if path == Path::Disk && t == t1 {
            for h in held.drain(..) {
                log.push_back(h);
            }
        }
        if refused {
            if ((t - t0) as f64) < D_GATE_BUFFER {
                held.push((e, rate));
            } else if (t0..end).contains(&e) {
                out.lost += rate;
            }
        } else {
            log.push_back((e, rate));
        }
        let down_now = path == Path::Writer && (t0..t1).contains(&t);
        if path == Path::Writer && t == t1 {
            next_commit = t1 + D_INTERVAL;
        }
        if !down_now {
            let mut room = D_CATCHUP;
            while room > 1e-12 {
                let Some(front) = log.front_mut() else {
                    break;
                };
                let take = front.1.min(room);
                batch.push((front.0, take));
                room -= take;
                if take >= front.1 - 1e-12 {
                    log.pop_front();
                } else {
                    front.1 -= take;
                }
            }
            if t + 1 >= next_commit {
                if t + 1 == t0 {
                    out.last_batch = batch.iter().map(|(_, c)| c).sum();
                }
                pending.push_back((t + 1 + D_COMMIT, std::mem::take(&mut batch)));
                next_commit += D_INTERVAL;
            }
        }
        while pending.front().is_some_and(|(v, _)| *v <= t + 1) {
            let Some((visible, rows)) = pending.pop_front() else {
                break;
            };
            for (e, c) in rows {
                if !(t0..end).contains(&e) {
                    continue;
                }
                out.total += c;
                let m = ((e - t0) / 60) as usize;
                out.by_minute[m].1 += c;
                if visible - e > D_LIMIT {
                    out.late += c;
                    out.by_minute[m].0 += c;
                    let went = e + D_LIMIT - t0;
                    out.first_late = Some(out.first_late.map_or(went, |f: i64| f.min(went)));
                }
            }
        }
    }
    // Check-ins still waiting when the simulation ends are late too, and
    // the lost ones count against freshness as never queryable.
    for (e, c) in log.iter().chain(batch.iter()).chain(held.iter()) {
        if (t0..end).contains(e) {
            out.total += c;
            out.late += c;
        }
    }
    out
}

/// What one drill came to over its window.
#[derive(Clone, Debug)]
struct DrillOut {
    fresh: FreshRun,
    requests: f64,
    slow: f64,
    slow_normal: f64,
    failed: f64,
    /// When the fit ends, minutes after midnight.
    fit_end: f64,
}

/// Drukte as five boxes, with one of them stopped for a while.
#[derive(Clone, Debug)]
pub struct Drill {
    fault: usize,
    minutes: u32,
    txn: bool,
    out: DrillOut,
}

impl Drill {
    pub fn new(spec: &FigureSpec) -> Self {
        Self::with(
            stop(spec.number("fault", 0.0), 0, 4) as usize,
            stop(spec.number("minutes", 10.0), 1, D_MAX),
            spec.flag("txn"),
        )
    }

    fn with(fault: usize, minutes: u32, txn: bool) -> Self {
        let mut d = Self {
            fault,
            minutes,
            txn,
            out: DrillOut {
                fresh: FreshRun::default(),
                requests: 0.0,
                slow: 0.0,
                slow_normal: 0.0,
                failed: 0.0,
                fit_end: 0.0,
            },
        };
        d.out = d.compute();
        d
    }

    fn t0(&self) -> i64 {
        i64::from(D_FAULTS[self.fault].1) * 60
    }

    fn down(&self) -> i64 {
        i64::from(self.minutes) * 60
    }

    fn compute(&self) -> DrillOut {
        let (t0, down) = (self.t0(), self.down());
        let path = match self.fault {
            0 => Path::Writer,
            4 => Path::Disk,
            _ => Path::Normal,
        };
        let fresh = fresh_run(path, t0, down);
        let (mut requests, mut slow, mut slow_normal) = (0.0, 0.0, 0.0);
        for t in t0..t0 + down + 3600 {
            let rate = requests_at(t);
            let n = if self.fault == 3 && t < t0 + down {
                REPLICAS - 1.0
            } else {
                REPLICAS
            };
            requests += rate;
            slow += slow_rate(rate, n);
            slow_normal += slow_rate(rate, REPLICAS);
        }
        let failed = if self.fault == 3 {
            requests_at(t0) / REPLICAS * D_DETECT
        } else {
            0.0
        };
        let fit_end = if self.fault == 1 {
            fit_end(Some(f64::from(D_FAULTS[1].1)), f64::from(self.minutes))
        } else {
            fit_end(None, 0.0)
        };
        DrillOut {
            fresh,
            requests,
            slow,
            slow_normal,
            failed,
            fit_end,
        }
    }

    fn fresh_share(&self) -> f64 {
        let f = &self.out.fresh;
        if f.total > 0.0 {
            1.0 - f.late / f.total
        } else {
            1.0
        }
    }

    fn fresh_spent(&self) -> f64 {
        self.out.fresh.late / fresh_budget()
    }

    fn latency_share(&self) -> f64 {
        1.0 - self.out.slow / self.out.requests
    }

    fn latency_spent(&self) -> f64 {
        (self.out.slow - self.out.slow_normal).max(0.0) / budget_requests(LATENCY)
    }

    fn avail_share(&self) -> f64 {
        1.0 - self.out.failed / self.out.requests
    }

    fn avail_spent(&self) -> f64 {
        self.out.failed / budget_requests(AVAIL)
    }

    fn fresh_ok(&self) -> bool {
        self.fresh_share() >= FRESH - 1e-12
    }

    fn latency_ok(&self) -> bool {
        self.latency_share() >= LATENCY - 1e-12
    }

    fn avail_ok(&self) -> bool {
        self.avail_share() >= AVAIL - 1e-12
    }

    fn train_ok(&self) -> bool {
        self.out.fit_end <= D_DEADLINE + 1e-9
    }

    fn lost(&self) -> f64 {
        self.out.fresh.lost.round()
    }

    fn doubled(&self) -> f64 {
        if self.fault == 0 && !self.txn {
            self.out.fresh.last_batch.round()
        } else {
            0.0
        }
    }

    fn loader_failures(&self) -> u32 {
        if self.fault == 2 { 4 * self.minutes } else { 0 }
    }

    /// Minutes from the fault's start until the first check-in is late.
    fn first_late_minutes(&self) -> Option<usize> {
        self.out
            .fresh
            .first_late
            .map(|s| (s.max(0) as f64 / 60.0).round() as usize)
    }

    /// The longest writer stop, in minutes, that spends under 10% of the
    /// freshness budget.
    fn longest_writer() -> u32 {
        (1..=D_MAX)
            .take_while(|m| Self::with(0, *m, true).fresh_spent() < 0.10)
            .last()
            .unwrap_or(0)
    }

    fn window_text(&self) -> String {
        let t0 = i64::from(D_FAULTS[self.fault].1);
        format!(
            "{} at {} for {} min; window {} to {}",
            D_FAULTS[self.fault].0,
            hhmm(t0),
            self.minutes,
            hhmm(t0),
            hhmm(t0 + i64::from(self.minutes) + 60)
        )
    }

    /// The four rows: name, value, holds, budget spent, when it moved.
    fn rows(&self) -> [(String, String, bool, String, String); 4] {
        let moved_at_once = |yes: bool| {
            if yes {
                "at once".to_owned()
            } else {
                "never".to_owned()
            }
        };
        let fit_moved = if self.fault == 1 {
            if self.train_ok() {
                "later, in time".to_owned()
            } else {
                format!("at {}", hhmm(D_DEADLINE as i64))
            }
        } else {
            "never".to_owned()
        };
        [
            (
                "freshness".to_owned(),
                percent(self.fresh_share()),
                self.fresh_ok(),
                format!("{} spent", percent(self.fresh_spent())),
                match self.first_late_minutes() {
                    None => "never".to_owned(),
                    Some(m) => format!("after {m} min"),
                },
            ),
            (
                "latency".to_owned(),
                percent(self.latency_share()),
                self.latency_ok(),
                format!("{} spent", percent(self.latency_spent())),
                moved_at_once(self.fault == 3),
            ),
            (
                "availability".to_owned(),
                percent(self.avail_share()),
                self.avail_ok(),
                format!("{} spent", percent(self.avail_spent())),
                moved_at_once(self.fault == 3),
            ),
            (
                "training".to_owned(),
                format!("fit {}", hhmm(self.out.fit_end as i64)),
                self.train_ok(),
                if self.train_ok() {
                    "no day missed".to_owned()
                } else {
                    "a day missed".to_owned()
                },
                fit_moved,
            ),
        ]
    }

    fn box_state(&self, b: usize) -> (&'static str, bool) {
        // Boxes: log, writer, training, registry, server.
        match (b, self.fault) {
            (0, 4) => ("disk full", true),
            (0, _) => ("keeps a week", false),
            (1, 0) => ("stopped", true),
            (1, _) => ("every 60 s", false),
            (2, 1) => ("worker dead", true),
            (2, _) => ("from 00:50", false),
            (3, 2) => ("unreachable", true),
            (3, _) => ("reachable", false),
            (_, 3) => ("3 of 4 up", true),
            _ => ("4 replicas", false),
        }
    }
}

impl Figure for Drill {
    fn size(&self) -> (u32, u32) {
        (400, 336)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let names = ["log", "writer", "training", "registry", "server"];
        let (w, gap) = (68.0, 11.0);
        for (i, name) in names.iter().enumerate() {
            let x = 8.0 + (w + gap) * i as f64;
            let (state, hit) = self.box_state(i);
            svg.rect(
                (x, 8.0, w, 40.0),
                5.0,
                if hit { "lf-fill-bad" } else { "lf-c1" },
            );
            svg.text((x + w / 2.0, 24.0), "lf-mid lf-small lf-bold", name);
            svg.text((x + w / 2.0, 40.0), "lf-mid lf-tiny", state);
            if i + 1 < names.len() {
                svg.arrow((x + w + 1.0, 28.0), (x + w + gap - 1.0, 28.0), "lf-line");
            }
        }
        svg.text((8.0, 66.0), "lf-small", &self.window_text());
        // The table.
        let cols = [8.0, 92.0, 146.0, 202.0, 300.0];
        for (x, head) in cols
            .iter()
            .zip(["indicator", "window", "", "budget", "moved"])
        {
            svg.text((*x, 86.0), "lf-tiny lf-muted", head);
        }
        for (i, (name, value, ok, spent, moved)) in self.rows().iter().enumerate() {
            let y = 104.0 + 20.0 * i as f64;
            svg.text((cols[0], y), "lf-small", name);
            svg.text((cols[1], y), "lf-small", value);
            svg.text(
                (cols[2], y),
                if *ok {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                if *ok { "holds" } else { "breaks" },
            );
            svg.text((cols[3], y), "lf-small", spent);
            svg.text((cols[4], y), "lf-small", moved);
        }
        svg.text(
            (8.0, 192.0),
            "lf-small",
            &format!(
                "Check-ins lost: {}. Doubled: {}.{}",
                grouped(self.lost() as u128),
                grouped(self.doubled() as u128),
                if self.fault == 2 {
                    format!(
                        " Loader look-ups failed: {}.",
                        grouped(u128::from(self.loader_failures()))
                    )
                } else {
                    String::new()
                }
            ),
        );
        // The strip: share late by minute of event time.
        let (l, r, top, bottom) = (8.0, 392.0, 226.0, 300.0);
        svg.text(
            (8.0, 216.0),
            "lf-small lf-muted",
            "Share of each minute's check-ins that were late",
        );
        svg.rect((l, top, r - l, bottom - top), 2.0, "lf-box");
        let m = self.out.fresh.by_minute.len().max(1);
        let bw = (r - l) / m as f64;
        for (i, (late, all)) in self.out.fresh.by_minute.iter().enumerate() {
            if *all > 0.0 && *late > 0.0 {
                let h = (bottom - top) * (late / all).min(1.0);
                svg.rect(
                    (l + bw * i as f64, bottom - h, bw.max(0.8), h),
                    0.0,
                    "lf-fill-bad",
                );
            }
        }
        let t0 = i64::from(D_FAULTS[self.fault].1);
        svg.text((l, bottom + 14.0), "lf-tiny lf-muted", &hhmm(t0));
        svg.text(
            (r, bottom + 14.0),
            "lf-end lf-tiny lf-muted",
            &hhmm(t0 + i64::from(self.minutes) + 60),
        );
        svg.text(
            ((l + r) / 2.0, bottom + 14.0),
            "lf-mid lf-tiny lf-muted",
            "100% at the top",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "fault",
                "Fault",
                &D_FAULTS.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
                self.fault,
            ),
            slider(
                "minutes",
                "How long",
                (1.0, f64::from(D_MAX), 1.0),
                f64::from(self.minutes),
                format!("{} min", self.minutes),
            ),
            toggle("txn", "The table commit records offsets", self.txn),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(i) = action.picked("fault") {
            self.fault = i.min(D_FAULTS.len() - 1);
            changed = true;
        }
        if let Some(v) = action.set("minutes") {
            self.minutes = stop(v, 1, D_MAX);
            changed = true;
        }
        if action.pressed() == Some("txn") {
            self.txn = !self.txn;
        }
        if changed {
            self.out = self.compute();
        }
    }

    fn readout(&self) -> String {
        let rows = self.rows();
        let parts: Vec<String> = rows
            .iter()
            .map(|(name, value, ok, spent, moved)| {
                format!(
                    "{name} {value}, {} ({spent}, moved {moved})",
                    if *ok { "holds" } else { "breaks" }
                )
            })
            .collect();
        format!(
            "Drill: {}. {}. Check-ins lost: {}, doubled: {}.",
            self.window_text(),
            parts.join("; "),
            grouped(self.lost() as u128),
            grouped(self.doubled() as u128),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "fault" => is(want, self.fault as f64),
            "minutes" => is(want, f64::from(self.minutes)),
            "fresh_ok" => flag(want, self.fresh_ok()),
            "others_ok" => flag(
                want,
                self.latency_ok() && self.avail_ok() && self.train_ok(),
            ),
            "lost" => is(want, self.lost()),
            "doubled" => is(want, self.doubled()),
            "fresh_spent_max" => at_most(want, self.fresh_spent() * 100.0),
            "longest" => flag(
                want,
                self.fault == 0
                    && self.fresh_spent() < 0.10
                    && (self.minutes == D_MAX
                        || Self::with(0, self.minutes + 1, self.txn).fresh_spent() >= 0.10),
            ),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Question, Step};

    use super::*;

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a Question {
        let id = format!("{}.{key}", lesson.id);
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn number(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            _ => panic!("{key} is not a number"),
        }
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
        let lesson = operations();
        assert_eq!(lesson.id, "capstone.operations");
        assert_eq!(lesson.title, "Operations: metrics, alerts, a failure drill");
        let n = lesson.steps.len();
        assert!((22..=25).contains(&n), "{n} steps");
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
            ["cops-histogram", "cops-budget", "cops-burn", "cops-drill"]
        );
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
        let count = |f: fn(&Answer) -> bool| lesson.questions().filter(|q| f(&q.answer)).count();
        assert!(count(|a| matches!(a, Answer::Goal { .. })) >= 2);
        assert!(count(|a| matches!(a, Answer::Number { .. })) >= 3);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the report."));
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let lesson = operations();
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        for c in all.chars() {
            assert!(
                !('\u{300}'..='\u{36f}').contains(&c),
                "a combining character"
            );
        }
        for american in [
            "color",
            "behavior ",
            "center ",
            "analyze",
            "organize",
            "optimize",
            "artifact",
            "utilization",
        ] {
            assert!(!all.contains(american), "{american}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        assert!(!all.contains("NaN") && !all.contains("inf ms"));
        assert!(!all.contains("never min"));
    }

    #[test]
    fn the_budget_arithmetic() {
        assert!((day_requests() - 1_800_000.0).abs() < 1e-6);
        assert!((per_minute() - 1250.0).abs() < 1e-9);
        assert!((budget_requests(AVAIL) - 270_000.0).abs() < 1e-6);
        assert!((outage_minutes(AVAIL, per_minute() / 60.0) - 216.0).abs() < 1e-9);
        assert!((outage_minutes(AVAIL, PEAK_REQ) - 90.0).abs() < 1e-9);
        assert!((outage_minutes(AVAIL, off_peak_requests()) - 230.0).abs() < 1e-6);
        assert!((budget_requests(0.999) - 54_000.0).abs() < 1e-6);
        assert!((fresh_budget() - 720_000.0).abs() < 1e-6);
        let lesson = operations();
        assert!((number(&lesson, "incident") - 100.0 * 18_000.0 / 270_000.0).abs() < 1e-9);
    }

    #[test]
    fn the_burn_arithmetic() {
        assert!((burn_rate(0.015, AVAIL) - 3.0).abs() < 1e-9);
        assert!((minutes_to_fire(AVAIL, 0.10, 60.0, 14.4) - 43.2).abs() < 1e-9);
        assert!((minutes_to_fire(AVAIL, 1.0, 60.0, 14.4) - 4.32).abs() < 1e-9);
        assert!((minutes_to_fire(AVAIL, 0.015, 4320.0, 1.0) - 1440.0).abs() < 1e-6);
        assert!((consumed(14.4, 1.0) - 0.02).abs() < 1e-12);
        assert!((consumed(6.0, 6.0) - 0.05).abs() < 1e-12);
        assert!((consumed(1.0, 72.0) - 0.10).abs() < 1e-12);
        // At the moment the 1-hour rule fires, the hour has spent 2%.
        let spent = 43.2 * per_minute() * 0.10 / budget_requests(AVAIL);
        assert!((spent - 0.02).abs() < 1e-9);
    }

    #[test]
    fn bucket_quantile_follows_prometheus() {
        let q = bucket_quantile(0.99, &INTERP);
        assert!((q - (0.2 + 0.3 * 50.0 / 140.0)).abs() < 1e-12);
        assert!((q * 1000.0 - 307.142_857).abs() < 1e-3);
        // The top bucket gives the second highest bound.
        let top = [(0.1, 10.0), (0.2, 20.0), (f64::INFINITY, 100.0)];
        assert!((bucket_quantile(0.99, &top) - 0.2).abs() < 1e-12);
        // The lowest bucket starts at 0.
        assert!((bucket_quantile(0.05, &top) - 0.05).abs() < 1e-12);
        assert!(bucket_quantile(0.5, &[(f64::INFINITY, 3.0)]).is_nan());
    }

    #[test]
    fn the_histogram_estimates_and_the_truth() {
        let start = Hist::with(0, 2);
        assert!(start.estimate() > 800.0, "{}", start.estimate());
        assert!(start.error() > 1.0);
        let coarse = Hist::with(1, 2);
        assert!(coarse.error() > 0.15, "{}", coarse.error());
        let around = Hist::with(2, 2);
        assert!(around.error().abs() <= 0.05, "{}", around.error());
        let fine = Hist::with(3, 2);
        assert!(fine.error().abs() <= 0.05);
        assert!((180.0..200.0).contains(&start.truth()), "{}", start.truth());
        let within = start.within_true(200.0);
        assert!(within > 0.99 && within < 0.995, "{within}");
        // The share within 200 ms from the bucket is the true one.
        let b = around.buckets();
        let at200 = b.iter().find(|(x, _)| (*x - 0.2).abs() < 1e-12).unwrap().1;
        assert!((at200 / H_N as f64 - within).abs() < 1e-12);
        assert!(around.exact200() && !coarse.exact200());
        // The counts never fall.
        assert!(b.windows(2).all(|w| w[0].1 <= w[1].1));
        assert!(Hist::with(2, 3).error() > 0.05);
    }

    #[test]
    fn the_bounds_goal() {
        let lesson = operations();
        let (mut f, want) = goal(&lesson, "bounds");
        assert!(!f.reached(&want));
        f.act(&Action::Pick("set".into(), 1));
        assert!(!f.reached(&want));
        f.act(&Action::Pick("set".into(), 2));
        assert!(f.reached(&want));
        assert!(f.draw().contains("200 ms"));
        assert!(f.readout().contains("histogram_quantile"));
        f.act(&Action::Pick("q".into(), 3));
        assert!(!f.reached(&want));
    }

    #[test]
    fn the_half_goal_and_the_whole() {
        let lesson = operations();
        let (mut f, want) = goal(&lesson, "half");
        assert!(!f.reached(&want));
        f.act(&Action::Set("minutes".into(), 108.0));
        f.act(&Action::Press("add".into()));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.readout().contains("day 20"));
        assert!(f.draw().contains("inc:0"));
        f.act(&Action::Hit("inc:0".into()));
        assert!(!f.reached(&want));
        // 60 min at 100% and 96 min at 50%.
        f.act(&Action::Set("minutes".into(), 60.0));
        f.act(&Action::Press("add".into()));
        f.act(&Action::Set("minutes".into(), 96.0));
        f.act(&Action::Set("share".into(), 50.0));
        f.act(&Action::Press("add".into()));
        assert!(f.reached(&want));
        // At 99.9%, under an hour spends the whole.
        let mut b = Budget::new(&fig("cops-budget"));
        assert!(!b.reached("whole_under=60"));
        b.act(&Action::Pick("objective".into(), 2));
        b.act(&Action::Set("minutes".into(), 44.0));
        b.act(&Action::Press("add".into()));
        assert!(b.reached("objective=99.9&whole_under=60"));
        let mut c = Budget::new(&fig("cops-budget"));
        c.act(&Action::Set("minutes".into(), 59.0));
        c.act(&Action::Press("add".into()));
        assert!(!c.reached("whole_under=60"));
    }

    #[test]
    fn the_budget_list_is_bounded() {
        let mut b = Budget::new(&fig("cops-budget"));
        b.act(&Action::Set("minutes".into(), 60.0));
        for _ in 0..10 {
            b.act(&Action::Press("add".into()));
        }
        assert_eq!(b.incidents.len(), B_MAX);
        assert!(b.reached("spent_min=100"));
        assert!(b.readout().contains("already spent"));
    }

    #[test]
    fn the_burn_rules_behave_as_the_chapter_says() {
        let thr = Burn::with(0);
        assert!(thr.false_pages() >= 1);
        assert!(thr.first_page(0).is_some());
        let one = Burn::with(1);
        assert!(one.first_alert(2).is_none(), "a burn of 8 is under 14.4");
        assert_eq!(one.false_pages(), 0);
        // The outage at 100%: the 1-hour rule fires within 5 minutes.
        let p = one.first_page(1).unwrap();
        assert!(p <= 5, "{p}");
        let long = Burn::with(2);
        let two = Burn::with(3);
        for b in [&long, &two] {
            assert_eq!(b.false_pages(), 0);
            let (_, spent) = b.first_alert(2).unwrap();
            assert!(spent < 0.10, "{spent}");
            assert!(b.first_page(2).is_some());
        }
        // The six-hour page fires at about 5% spent.
        let p = two.first_page(2).unwrap();
        assert!((two.spent_after(2, p) - 0.05).abs() < 0.003);
        // The short windows cut the reset time.
        assert!(two.reset(1).unwrap() < long.reset(1).unwrap());
        assert!(two.reset(1).unwrap() <= 30);
        assert!(long.reset(1).unwrap() >= 300);
        assert!((two.event_spent(1) - 20.0 / 216.0).abs() < 1e-3);
        assert!((two.event_spent(2) - 0.40).abs() < 1e-3);
    }

    #[test]
    fn the_leak_goal() {
        let lesson = operations();
        let (mut f, want) = goal(&lesson, "leak");
        assert!(!f.reached(&want));
        f.act(&Action::Pick("rules".into(), 1));
        assert!(!f.reached(&want));
        f.act(&Action::Pick("rules".into(), 3));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.draw().contains("pages"));
    }

    #[test]
    fn the_fit_schedule_matches_the_training_lesson() {
        assert!((fit_end(None, 0.0) - 234.0).abs() < 1e-9, "03:54");
        // Killed at 03:00, 6 minutes after the 02:54 checkpoint.
        assert!((fit_end(Some(180.0), 30.0) - 275.0).abs() < 1e-9);
        assert!((fit_end(Some(180.0), 95.0) - 340.0).abs() < 1e-9);
        let lesson_longest = (1..=D_MAX)
            .take_while(|d| Drill::with(1, *d, true).train_ok())
            .last();
        assert_eq!(lesson_longest, Some(95));
    }

    #[test]
    fn a_normal_writer_keeps_every_check_in_fresh() {
        let run = fresh_run(Path::Normal, 600 * 60, 600);
        assert_eq!(run.late, 0.0);
        let want = off_peak_events() * 4200.0;
        assert!((run.total - want).abs() < 1.0, "{} {want}", run.total);
        assert!((run.last_batch - off_peak_events() * 60.0).abs() < 1e-6);
    }

    #[test]
    fn the_writer_drill() {
        let d = Drill::with(0, 10, true);
        assert!(!d.fresh_ok());
        assert!(d.latency_ok() && d.avail_ok() && d.train_ok());
        assert_eq!(d.lost(), 0.0);
        assert_eq!(d.doubled(), 0.0);
        assert!(
            (d.fresh_share() - 0.895).abs() < 0.01,
            "{}",
            d.fresh_share()
        );
        let first = d.first_late_minutes().unwrap();
        assert!((3..=5).contains(&first), "{first}");
        // Nothing is lost: every check-in of the window is counted once.
        let all = off_peak_events() * 4200.0;
        assert!((d.out.fresh.total - all).abs() < 1.0);
        let no_txn = Drill::with(0, 10, false);
        assert_eq!(no_txn.doubled(), (off_peak_events() * 60.0).round());
        let longest = Drill::longest_writer();
        assert!((40..=46).contains(&longest), "{longest}");
        assert!(Drill::with(0, longest, true).fresh_spent() < 0.10);
        assert!(Drill::with(0, longest + 1, true).fresh_spent() >= 0.10);
    }

    #[test]
    fn the_other_drills() {
        let train = Drill::with(1, 30, true);
        assert!(train.fresh_ok() && train.train_ok());
        assert_eq!(hhmm(train.out.fit_end as i64), "04:35");
        assert!(!Drill::with(1, 96, true).train_ok());
        let registry = Drill::with(2, 30, true);
        assert!(registry.fresh_ok() && registry.latency_ok() && registry.avail_ok());
        assert_eq!(registry.loader_failures(), 120);
        let replica = Drill::with(3, 10, true);
        assert!((replica.out.failed - 125.0).abs() < 1e-9);
        assert!(replica.latency_ok() && replica.avail_ok());
        assert!(replica.latency_spent() > 0.0);
        assert!((replica.avail_spent() - 125.0 / 270_000.0).abs() < 1e-12);
        let disk = Drill::with(4, 10, true);
        assert!(!disk.fresh_ok());
        assert_eq!(disk.lost(), 0.0);
        let long = Drill::with(4, 40, true);
        assert!((long.lost() - (off_peak_events() * 600.0).round()).abs() <= 1.0);
    }

    #[test]
    fn the_drill_goals() {
        let lesson = operations();
        let (mut f, want) = goal(&lesson, "freshonly");
        assert!(!f.reached(&want));
        f.act(&Action::Press("txn".into()));
        assert!(f.reached(&want), "{}", f.readout());
        let (mut g, want) = goal(&lesson, "longest");
        assert!(!g.reached(&want));
        let longest = Drill::longest_writer();
        g.act(&Action::Set("minutes".into(), f64::from(longest)));
        assert!(g.reached(&want));
        g.act(&Action::Set("minutes".into(), f64::from(longest + 1)));
        assert!(!g.reached(&want));
        assert!(g.draw().contains("writer"));
        // The disk, short and long.
        let mut d = Drill::new(&fig("cops-drill").set("txn", 1));
        d.act(&Action::Pick("fault".into(), 4));
        assert!(d.reached("fresh_ok=0&others_ok=1&lost=0&doubled=0"));
        d.act(&Action::Set("minutes".into(), 40.0));
        assert!(!d.reached("lost=0"));
    }

    #[test]
    fn every_figure_draws_in_its_box() {
        for spec in [
            fig("cops-histogram"),
            fig("cops-budget"),
            fig("cops-burn"),
            fig("cops-drill"),
        ] {
            let mut f = figure(&spec).unwrap();
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340);
            assert!(!f.draw().contains("NaN"));
            assert!(f.readout().ends_with('.'));
            let n = f.controls().len();
            assert!(n <= 4);
            for c in f.controls() {
                if let Control::Pick { id, options, .. } = c {
                    for i in 0..options.len() {
                        f.act(&Action::Pick(id.to_owned(), i));
                        assert!(!f.draw().contains("NaN"), "{} {id} {i}", spec.id);
                    }
                }
            }
        }
    }
}
