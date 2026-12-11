//! Lesson 3: metrics, logs and alerts.
//!
//! Its figures: a counter scraped at an interval, with restarts and missed
//! scrapes placed by hand, and `increase()` computed over a window by
//! Prometheus's own extrapolation; a latency histogram whose bucket bounds
//! move, with `histogram_quantile` against the true quantile; an alert
//! with `for` and `keep_firing_for` over a flapping temperature, and the
//! pages Alertmanager sends from it; and thirty days of an error budget
//! with the SRE workbook's burn-rate alerts.
//!
//! Rules are from Prometheus at tag v3.16.0 (`promql/functions.go`,
//! `extrapolatedRate`; `promql/quantile.go`, `BucketQuantile`;
//! `rules/alerting.go`, `AlertingRule.Eval` and `sendAlerts`;
//! `rules/manager.go`, `SendAlerts`) and Alertmanager at tag v0.35.1
//! (`dispatch/dispatch.go`, the aggregation group's timer and flush;
//! `notify/dedup_stage.go`, `needsUpdate`; `nflog/nflog.go`), read on 10
//! December 2026 with their `docs/` at the same tags. The real tools ran
//! on `laptopthree` (Prometheus 3.16.0, node_exporter 1.13.1,
//! Alertmanager 0.35.1, from the release tarballs, on 127.0.0.1); the
//! figures run the rules above as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![metrics()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "prom-rate" => Box::new(Rate::new(spec)),
        "prom-quantile" => Box::new(Quantile::new(spec)),
        "prom-for" => Box::new(Flap::new(spec)),
        "prom-burn" => Box::new(Burn::new(spec)),
        _ => return None,
    })
}

// What the figures share.

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `x` with at most `places` decimals, trailing zeros cut, a real minus.
fn num(x: f64, places: usize) -> String {
    let x = x + 0.0;
    let s = format!("{x:.places$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    };
    if s == "-0" {
        "0".to_owned()
    } else {
        s.replace('-', "\u{2212}")
    }
}

/// A whole count with thin spaces between its thousands.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(x: f64) -> String {
    grouped(x.round().max(0.0) as u128)
}

// The counter and its rate.

/// The scrape intervals the rate figure offers, seconds.
const INTERVALS: [u32; 4] = [10, 15, 30, 60];
/// The time the rate figure covers, seconds.
const RATE_SPAN: f64 = 300.0;
/// The first scrape, seconds.
const FIRST_SCRAPE: f64 = 5.0;
/// How long before a scrape a restart happens, seconds.
const RESTART_LEAD: f64 = 5.0;

/// What happened at one scrape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Scraped,
    Missed,
    /// Scraped, with the process restarted just before.
    Restart,
}

/// The times of the scrapes, seconds.
fn scrape_times(interval: u32) -> Vec<f64> {
    let mut out = Vec::new();
    let mut t = FIRST_SCRAPE;
    while t <= RATE_SPAN {
        out.push(t);
        t += f64::from(interval);
    }
    out
}

/// The counter's value at `t`: one request a second, 100 at the first
/// scrape, and from 0 again after the last restart before `t`.
fn counter_at(t: f64, restarts: &[f64]) -> f64 {
    match restarts
        .iter()
        .copied()
        .filter(|r| *r <= t)
        .reduce(f64::max)
    {
        Some(r) => t - r,
        None => 95.0 + t,
    }
}

/// What `extrapolatedRate` works out for a counter.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rated {
    /// The increase over the window, extrapolated.
    increase: f64,
    /// Last minus first, with each reset's value added back.
    raw: f64,
    /// How far the result was extended towards each edge, seconds.
    to_start: f64,
    to_end: f64,
}

/// `extrapolatedRate`'s default path at v3.16.0 for a float counter (no
/// `anchored` or `smoothed`, no start timestamps): `samples` are those in
/// the window (`start`, `end`], in order.
fn extrapolated(samples: &[(f64, f64)], start: f64, end: f64) -> Option<Rated> {
    let (&(first_t, first_v), &(last_t, last_v)) = (samples.first()?, samples.last()?);
    if samples.len() < 2 {
        return None;
    }
    let mut result = last_v - first_v;
    for pair in samples.windows(2) {
        if pair[1].1 < pair[0].1 {
            result += pair[0].1;
        }
    }
    let raw = result;
    let mut to_start = first_t - start;
    let mut to_end = end - last_t;
    let sampled = last_t - first_t;
    let average = sampled / (samples.len() - 1) as f64;
    let threshold = average * 1.1;
    if to_start >= threshold {
        to_start = average / 2.0;
    }
    let mut to_zero = to_start;
    if result > 0.0 && first_v >= 0.0 {
        to_zero = sampled * (first_v / result);
    }
    if to_zero < to_start {
        to_start = to_zero;
    }
    if to_end >= threshold {
        to_end = average / 2.0;
    }
    let factor = (sampled + to_start + to_end) / sampled;
    Some(Rated {
        increase: result * factor,
        raw,
        to_start,
        to_end,
    })
}

/// A counter scraped at an interval, and one window over it.
#[derive(Clone, Debug)]
struct Rate {
    interval: usize,
    range: u32,
    end: u32,
    marks: Vec<Mark>,
}

impl Rate {
    /// `interval` (10, 15, 30 or 60 s; 15), `range` (10 to 240 s; 120),
    /// `end` (30 to 300 s; 300), and the indices of a `restart` and a
    /// `missed` scrape (none).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let want = spec.whole("interval", 15);
        let interval = INTERVALS
            .iter()
            .position(|i| i64::from(*i) == want)
            .unwrap_or(1);
        let mut marks = vec![Mark::Scraped; scrape_times(INTERVALS[interval]).len()];
        for (key, mark) in [("restart", Mark::Restart), ("missed", Mark::Missed)] {
            let at = spec.whole(key, -1);
            if let Ok(at) = usize::try_from(at)
                && at < marks.len()
            {
                marks[at] = mark;
            }
        }
        Self {
            interval,
            range: (spec.whole("range", 120).clamp(10, 240) as u32) / 5 * 5,
            end: (spec.whole("end", 300).clamp(30, 300) as u32) / 5 * 5,
            marks,
        }
    }

    fn every(&self) -> u32 {
        INTERVALS[self.interval]
    }

    fn restarts(&self) -> Vec<f64> {
        scrape_times(self.every())
            .into_iter()
            .zip(&self.marks)
            .filter(|(_, m)| **m == Mark::Restart)
            .map(|(t, _)| t - RESTART_LEAD)
            .collect()
    }

    fn window(&self) -> (f64, f64) {
        (
            f64::from(self.end) - f64::from(self.range),
            f64::from(self.end),
        )
    }

    /// The scraped samples, (time, value).
    fn samples(&self) -> Vec<(f64, f64)> {
        let restarts = self.restarts();
        scrape_times(self.every())
            .into_iter()
            .zip(&self.marks)
            .filter(|(_, m)| **m != Mark::Missed)
            .map(|(t, _)| (t, counter_at(t, &restarts)))
            .collect()
    }

    /// The samples the window selects: left-open, right-closed.
    fn used(&self) -> Vec<(f64, f64)> {
        let (start, end) = self.window();
        self.samples()
            .into_iter()
            .filter(|(t, _)| *t > start && *t <= end)
            .collect()
    }

    fn rated(&self) -> Option<Rated> {
        let (start, end) = self.window();
        extrapolated(&self.used(), start, end)
    }

    /// Last minus first, with nothing added back.
    fn naive(&self) -> Option<f64> {
        let used = self.used();
        (used.len() >= 2).then(|| used[used.len() - 1].1 - used[0].1)
    }

    fn extra(&self) -> bool {
        self.rated()
            .is_some_and(|r| r.raw > 0.0 && r.increase > 1.2 * r.raw)
    }

    fn negative(&self) -> bool {
        self.naive().is_some_and(|n| n < 0.0)
    }

    fn empty(&self) -> bool {
        self.range == 2 * self.every() && self.rated().is_none()
    }

    fn window_words(&self) -> String {
        let (start, end) = self.window();
        format!("({} s, {} s]", num(start, 0), num(end, 0))
    }
}

/// The rate figure's x for a time in seconds.
fn rate_x(t: f64) -> f64 {
    40.0 + t * 350.0 / RATE_SPAN
}

/// The rate figure's y for a counter value.
fn rate_y(v: f64) -> f64 {
    190.0 - v * 160.0 / 400.0
}

impl Figure for Rate {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (start, end) = self.window();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!("lab_requests_total, scraped every {} s", self.every()),
        );
        svg.rect(
            (
                rate_x(start.max(0.0)),
                24.0,
                rate_x(end) - rate_x(start.max(0.0)),
                166.0,
            ),
            0.0,
            "lf-soft",
        );
        svg.text(
            (rate_x(end) - 3.0, 34.0),
            "lf-small lf-end lf-accent",
            &format!("[{}s]", self.range),
        );
        svg.line((40.0, 190.0), (390.0, 190.0), "lf-line");
        for k in 0..=5 {
            let t = f64::from(k) * 60.0;
            svg.line((rate_x(t), 190.0), (rate_x(t), 194.0), "lf-line");
            // The last label ends at its tick, inside the figure.
            let (x, class) = if k == 5 {
                (rate_x(t) + 2.0, "lf-small lf-end lf-muted")
            } else {
                (rate_x(t), "lf-small lf-mid lf-muted")
            };
            svg.text((x, 206.0), class, &format!("{} s", k * 60));
        }
        for v in [0.0, 200.0, 400.0] {
            svg.text(
                (34.0, rate_y(v) + 4.0),
                "lf-small lf-end lf-muted",
                &num(v, 0),
            );
        }
        let samples = self.samples();
        for pair in samples.windows(2) {
            let class = if pair[1].1 < pair[0].1 {
                "lf-bad-line lf-thin lf-dash"
            } else {
                "lf-line lf-thin"
            };
            svg.line(
                (rate_x(pair[0].0), rate_y(pair[0].1)),
                (rate_x(pair[1].0), rate_y(pair[1].1)),
                class,
            );
        }
        if let Some(r) = self.rated() {
            let used = self.used();
            let (ft, fv) = used[0];
            let (lt, lv) = used[used.len() - 1];
            let slope = r.raw / (lt - ft);
            svg.line(
                (rate_x(ft - r.to_start), rate_y(fv - slope * r.to_start)),
                (rate_x(ft), rate_y(fv)),
                "lf-accent-line lf-dash",
            );
            svg.line(
                (rate_x(lt), rate_y(lv)),
                (rate_x(lt + r.to_end), rate_y(lv + slope * r.to_end)),
                "lf-accent-line lf-dash",
            );
        }
        let restarts = self.restarts();
        for (i, (t, mark)) in scrape_times(self.every())
            .into_iter()
            .zip(&self.marks)
            .enumerate()
        {
            let v = counter_at(t, &restarts);
            let inside = t > start && t <= end;
            let (class, word) = match mark {
                Mark::Scraped if inside => ("lf-on", "scraped, in the window"),
                Mark::Scraped => ("lf-bit", "scraped"),
                Mark::Missed => ("lf-box", "missed"),
                Mark::Restart => ("lf-fill-bad", "scraped after a restart"),
            };
            let (x, y) = (rate_x(t), rate_y(v));
            svg.hit(
                &format!("s:{i}"),
                &format!("Scrape at {} s: {word}. Press to change.", num(t, 0)),
                |s| {
                    s.circle((x, y), 5.0, class);
                },
            );
            match mark {
                Mark::Missed => {
                    svg.text((x, y - 8.0), "lf-tiny lf-mid lf-muted", "M");
                }
                Mark::Restart => {
                    svg.text((x, y - 8.0), "lf-tiny lf-mid lf-bad", "R");
                }
                Mark::Scraped => {}
            }
        }
        let used = self.used();
        let lines = [
            format!(
                "Window {}: {} used.",
                self.window_words(),
                match used.len() {
                    1 => "1 sample".to_owned(),
                    n => format!("{n} samples"),
                }
            ),
            match self.naive() {
                Some(n) => format!("Naive last \u{2212} first: {}.", num(n, 0)),
                None => "Naive last \u{2212} first: needs two samples.".to_owned(),
            },
            match self.rated() {
                Some(r) => format!(
                    "Resets added back: {}; edges +{} s and +{} s.",
                    num(r.raw, 0),
                    num(r.to_start, 1),
                    num(r.to_end, 1)
                ),
                None => "Fewer than two samples: no result at all.".to_owned(),
            },
            match self.rated() {
                Some(r) => format!(
                    "increase() = {}, rate() = {} a second.",
                    num(r.increase, 2),
                    num(r.increase / f64::from(self.range), 3)
                ),
                None => "increase() and rate() return nothing.".to_owned(),
            },
            "Truth: 1 request a second. Press a dot: M missed, R restart.".to_owned(),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 224.0 + 17.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "interval",
                "scrape_interval",
                &["10 s", "15 s", "30 s", "60 s"],
                self.interval,
            ),
            slider(
                "range",
                "range",
                (10.0, 240.0, 5.0),
                f64::from(self.range),
                format!("[{}s]", self.range),
            ),
            slider(
                "end",
                "evaluated at",
                (30.0, 300.0, 5.0),
                f64::from(self.end),
                format!("{} s", self.end),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("interval") {
            self.interval = o.min(INTERVALS.len() - 1);
            self.marks = vec![Mark::Scraped; scrape_times(self.every()).len()];
        }
        if let Some(v) = action.set("range")
            && v.is_finite()
        {
            self.range = ((v / 5.0).round() * 5.0).clamp(10.0, 240.0) as u32;
        }
        if let Some(v) = action.set("end")
            && v.is_finite()
        {
            self.end = ((v / 5.0).round() * 5.0).clamp(30.0, 300.0) as u32;
        }
        if let Some(i) = action.hit("s:").and_then(|i| i.parse::<usize>().ok())
            && let Some(mark) = self.marks.get_mut(i)
        {
            *mark = match mark {
                Mark::Scraped => Mark::Missed,
                Mark::Missed => Mark::Restart,
                Mark::Restart => Mark::Scraped,
            };
        }
    }

    fn readout(&self) -> String {
        let used = self.used().len();
        match (self.rated(), self.naive()) {
            (Some(r), Some(n)) => format!(
                "Over the window {} with a scrape every {} s, {used} samples are used: last minus first is {}, {} with resets added back, and increase() extrapolates that to {}, a rate of {} a second.",
                self.window_words(),
                self.every(),
                num(n, 0),
                num(r.raw, 0),
                num(r.increase, 2),
                num(r.increase / f64::from(self.range), 3)
            ),
            _ => format!(
                "Over the window {} with a scrape every {} s, only {} in the window, so increase() and rate() return nothing for this series.",
                self.window_words(),
                self.every(),
                if used == 1 {
                    "1 sample is".to_owned()
                } else {
                    format!("{used} samples are")
                }
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "extra" => flag(want, self.extra()),
            "negative" => flag(want, self.negative()),
            "empty" => flag(want, self.empty()),
            _ => false,
        })
    }
}

// The histogram and its quantile.

/// Requests the quantile figure observes.
const REQUESTS: f64 = 10_000.0;
/// The model's latency: this many ms, plus an exponential part...
const FLOOR_MS: f64 = 20.0;
/// ...with this mean, ms.
const MEAN_MS: f64 = 30.0;
/// The bounds that do not move, ms.
const FIXED_LE: [f64; 2] = [25.0, 50.0];
/// The quantiles the figure offers.
const QS: [f64; 3] = [0.5, 0.9, 0.99];

/// The share of requests that take at most `ms`.
fn share_under(ms: f64) -> f64 {
    if ms <= FLOOR_MS {
        0.0
    } else {
        1.0 - (-(ms - FLOOR_MS) / MEAN_MS).exp()
    }
}

/// The true `q`-quantile of the model's latency, ms.
fn true_ms(q: f64) -> f64 {
    FLOOR_MS - MEAN_MS * (1.0 - q).ln()
}

/// The classic histogram of the model's requests with the fixed bounds and
/// `a` and `b`: (upper bound, cumulative count), ending with +Inf.
fn layout(a: u32, b: u32) -> Vec<(f64, f64)> {
    let mut bounds: Vec<f64> = FIXED_LE.to_vec();
    bounds.push(f64::from(a));
    bounds.push(f64::from(b));
    bounds.sort_by(f64::total_cmp);
    bounds.dedup();
    let mut out: Vec<(f64, f64)> = bounds
        .into_iter()
        .map(|le| (le, (REQUESTS * share_under(le)).round()))
        .collect();
    out.push((f64::INFINITY, REQUESTS));
    out
}

/// `BucketQuantile` at v3.16.0 for buckets already sorted, with distinct
/// bounds and counts that never fall: linear inside a bucket, 0 as the
/// lowest bucket's lower edge, the second-highest bound when the rank
/// falls in `+Inf`, NaN under two buckets.
fn bucket_quantile(q: f64, buckets: &[(f64, f64)]) -> f64 {
    let n = buckets.len();
    if n < 2 || !buckets[n - 1].0.is_infinite() {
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
    let mut start = 0.0;
    let end = buckets[b].0;
    let mut count = buckets[b].1;
    if b > 0 {
        start = buckets[b - 1].0;
        count -= buckets[b - 1].1;
        rank -= buckets[b - 1].1;
    }
    start + (end - start) * (rank / count)
}

/// A latency histogram with two bounds to move.
#[derive(Clone, Debug)]
struct Quantile {
    a: u32,
    b: u32,
    q: usize,
}

impl Quantile {
    /// `a` and `b` (100 to 600 ms; 100 and 250), `q` (0.5, 0.9 or 0.99;
    /// 0.99).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let q = spec.number("q", 0.99);
        Self {
            a: (spec.whole("a", 100).clamp(100, 600) as u32) / 10 * 10,
            b: (spec.whole("b", 250).clamp(100, 600) as u32) / 10 * 10,
            q: QS.iter().position(|x| (x - q).abs() < 1e-9).unwrap_or(2),
        }
    }

    fn buckets(&self) -> Vec<(f64, f64)> {
        layout(self.a, self.b)
    }

    fn estimate(&self) -> f64 {
        bucket_quantile(QS[self.q], &self.buckets())
    }

    fn truth(&self) -> f64 {
        true_ms(QS[self.q])
    }

    /// The estimate's error, as a share of the truth.
    fn error(&self) -> f64 {
        (self.estimate() - self.truth()) / self.truth()
    }

    /// The bucket the rank falls in: (lower, upper, count inside).
    fn home(&self) -> (f64, f64, f64) {
        let buckets = self.buckets();
        let rank = QS[self.q] * REQUESTS;
        let b = buckets[..buckets.len() - 1]
            .iter()
            .position(|(_, c)| *c >= rank)
            .unwrap_or(buckets.len() - 1);
        let (lower, below) = if b == 0 { (0.0, 0.0) } else { buckets[b - 1] };
        (lower, buckets[b].0, buckets[b].1 - below)
    }

    fn q_words(&self) -> String {
        num(QS[self.q], 2)
    }
}

/// The quantile figure's x for a latency in ms.
fn q_x(ms: f64) -> f64 {
    24.0 + ms * 0.56
}

fn bound_words(le: f64) -> String {
    if le.is_infinite() {
        "+Inf".to_owned()
    } else {
        num(le, 0)
    }
}

impl Figure for Quantile {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let buckets = self.buckets();
        let mut densest: f64 = 0.0;
        let mut lower = 0.0;
        for (le, count) in buckets.iter().take(buckets.len() - 1) {
            let below = buckets
                .iter()
                .take_while(|(x, _)| x < le)
                .last()
                .map_or(0.0, |(_, c)| *c);
            densest = densest.max((count - below) / (le - lower));
            lower = *le;
        }
        let (top, bottom) = (46.0, 170.0);
        let mut lower = 0.0;
        let mut below = 0.0;
        for (le, count) in &buckets {
            let inside = count - below;
            if le.is_infinite() {
                svg.rect((366.0, bottom - 30.0, 30.0, 30.0), 2.0, "lf-c2");
                svg.text((381.0, bottom - 34.0), "lf-tiny lf-mid", &whole(inside));
            } else {
                let h = (bottom - top) * inside / (le - lower) / densest;
                svg.rect(
                    (q_x(lower), bottom - h, q_x(*le) - q_x(lower), h),
                    0.0,
                    "lf-c1",
                );
            }
            lower = *le;
            below = *count;
        }
        svg.line((24.0, bottom), (360.0, bottom), "lf-line");
        svg.text((381.0, bottom + 14.0), "lf-small lf-mid", "+Inf");
        let finite: Vec<f64> = buckets
            .iter()
            .map(|(le, _)| *le)
            .filter(|le| le.is_finite())
            .collect();
        for (k, le) in finite.iter().enumerate() {
            svg.line((q_x(*le), top - 4.0), (q_x(*le), bottom + 4.0), "lf-rule");
            let row = if k >= 2 && k % 2 == 1 { 26.0 } else { 14.0 };
            svg.text(
                (q_x(*le), bottom + row),
                "lf-tiny lf-mid",
                &bound_words(*le),
            );
        }
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Latency (ms), 10 000 requests",
        );
        let truth = self.truth();
        let estimate = self.estimate();
        let place = |x: f64| {
            if x > 300.0 {
                "lf-small lf-end"
            } else {
                "lf-small"
            }
        };
        let tx = q_x(truth);
        svg.line((tx, top - 8.0), (tx, bottom), "lf-good-line");
        let shift = |x: f64| if x > 300.0 { x - 3.0 } else { x + 3.0 };
        svg.text(
            (shift(tx), 30.0),
            &format!("{} lf-good", place(tx)),
            &format!("true p{}: {} ms", num(QS[self.q] * 100.0, 0), num(truth, 1)),
        );
        let ex = q_x(estimate.min(600.0));
        svg.line((ex, top - 4.0), (ex, bottom), "lf-bad-line lf-dash");
        svg.text(
            (shift(ex), 44.0),
            &format!("{} lf-bad", place(ex)),
            &format!("estimate: {} ms", num(estimate, 1)),
        );
        let (lo, hi, inside) = self.home();
        let lines = [
            "Model: 20 ms plus an exponential part of mean 30 ms.".to_owned(),
            format!(
                "Bounds (ms): {}, +Inf.",
                finite
                    .iter()
                    .map(|x| num(*x, 0))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "Rank {} falls in ({}, {}], which holds {}.",
                whole(QS[self.q] * REQUESTS),
                bound_words(lo),
                bound_words(hi),
                whole(inside)
            ),
            format!(
                "histogram_quantile({}): {} ms, error {}%.",
                self.q_words(),
                num(estimate, 1),
                num(self.error() * 100.0, 1)
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 226.0 + 18.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "a",
                "a bound",
                (100.0, 600.0, 10.0),
                f64::from(self.a),
                format!("le {} ms", self.a),
            ),
            slider(
                "b",
                "another bound",
                (100.0, 600.0, 10.0),
                f64::from(self.b),
                format!("le {} ms", self.b),
            ),
            pick("q", "quantile", &["0.5", "0.9", "0.99"], self.q),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        for (id, slot) in [("a", &mut self.a), ("b", &mut self.b)] {
            if let Some(v) = action.set(id)
                && v.is_finite()
            {
                *slot = ((v / 10.0).round() * 10.0).clamp(100.0, 600.0) as u32;
            }
        }
        if let Some(o) = action.picked("q") {
            self.q = o.min(QS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let (lo, hi, _) = self.home();
        format!(
            "With bounds at {} ms, the {} quantile's rank falls in the bucket ({}, {}], and histogram_quantile gives {} ms against a true {} ms, an error of {}%.",
            self.buckets()
                .iter()
                .filter(|(le, _)| le.is_finite())
                .map(|(le, _)| num(*le, 0))
                .collect::<Vec<_>>()
                .join(", "),
            self.q_words(),
            bound_words(lo),
            bound_words(hi),
            num(self.estimate(), 1),
            num(self.truth(), 1),
            num(self.error() * 100.0, 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let p99 = self.q == 2;
        all_wanted(goal, |key, want| match key {
            "close" => flag(want, p99 && self.error().abs() <= 0.05),
            "far" => flag(want, p99 && self.error().abs() >= 0.5),
            _ => false,
        })
    }
}

// The alert over a flapping temperature.

/// Minutes the alert figure covers, evaluated once a minute.
const MINUTES: usize = 240;
/// Stretches above 90 °C on both nodes: (first minute, minutes).
const SPIKES: [(usize, usize); 6] = [(20, 2), (47, 1), (80, 4), (130, 3), (170, 2), (205, 4)];
/// The faulty node is above 90 °C over these minutes...
const FAULT: (usize, usize) = (60, 180);
/// ...except in these dips: (first minute, minutes).
const DIPS: [(usize, usize); 2] = [(100, 3), (140, 2)];
/// Alertmanager's defaults, seconds.
const GROUP_WAIT: u64 = 30;
const GROUP_INTERVAL: u64 = 300;
/// The model's time to send a notification, seconds.
const SEND: u64 = 1;
/// The `repeat_interval`s the figure offers, seconds.
const REPEATS: [u64; 3] = [4 * 3600, 3600, 1800];

fn within(m: usize, (first, len): (usize, usize)) -> bool {
    (first..first + len).contains(&m)
}

/// Whether node `lane` (0 healthy, 1 faulty) is above 90 °C at minute `m`.
fn hot(lane: usize, m: usize) -> bool {
    let spike = SPIKES.iter().any(|s| within(m, *s));
    if lane == 0 || !(FAULT.0..FAULT.1).contains(&m) {
        spike
    } else {
        !DIPS.iter().any(|d| within(m, *d))
    }
}

/// The temperature drawn at minute `m`, °C (only its side of 90 counts).
fn temperature(lane: usize, m: usize) -> f64 {
    if hot(lane, m) {
        92.0 + ((m * 3) % 4) as f64 * 0.5
    } else {
        85.0 + ((m * 7) % 5) as f64 * 0.6
    }
}

/// An alert's state after an evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlertState {
    Inactive,
    Pending,
    Firing,
}

/// The rule's state at each minute, by `AlertingRule.Eval` at v3.16.0.
fn rule_states(lane: usize, hold: usize, keep: usize) -> Vec<AlertState> {
    let mut state = AlertState::Inactive;
    let mut active_at = 0;
    let mut keep_since: Option<usize> = None;
    let mut out = Vec::with_capacity(MINUTES + 1);
    for m in 0..=MINUTES {
        if hot(lane, m) {
            if state == AlertState::Inactive {
                state = AlertState::Pending;
                active_at = m;
            }
            keep_since = None;
        } else {
            match state {
                AlertState::Pending => state = AlertState::Inactive,
                AlertState::Firing => {
                    let since = *keep_since.get_or_insert(m);
                    if keep == 0 || m - since >= keep {
                        state = AlertState::Inactive;
                        keep_since = None;
                    }
                }
                AlertState::Inactive => {}
            }
        }
        if state == AlertState::Pending && m - active_at >= hold {
            state = AlertState::Firing;
        }
        out.push(state);
    }
    out
}

/// What Alertmanager sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    Page,
    Reminder,
    Resolved,
}

/// The notifications for one alert in one group, by the aggregation
/// group's timer (`group_wait`, then every `group_interval`) and
/// `needsUpdate`, with the notification log's time taken after sending:
/// (seconds, kind).
fn notifications(states: &[AlertState], repeat: u64) -> Vec<(u64, Note)> {
    let mut out = Vec::new();
    let mut tick: Option<u64> = None;
    let mut logged: Option<(bool, u64)> = None;
    for (m, state) in states.iter().enumerate() {
        let now = m as u64 * 60;
        let firing = *state == AlertState::Firing;
        let was = m > 0 && states[m - 1] == AlertState::Firing;
        if firing && !was && tick.is_none() {
            tick = Some(now + GROUP_WAIT);
        }
        while let Some(t) = tick
            && t < now + 60
        {
            let note = match logged {
                None => firing.then_some(Note::Page),
                Some((false, _)) => firing.then_some(Note::Page),
                Some((true, at)) if firing => (at + repeat < t).then_some(Note::Reminder),
                Some((true, _)) => Some(Note::Resolved),
            };
            if let Some(note) = note {
                out.push((t, note));
                logged = Some((firing, t + SEND));
            }
            tick = firing.then_some(t + GROUP_INTERVAL);
        }
    }
    out
}

/// One alert rule, run over a healthy and a faulty node.
#[derive(Clone, Debug)]
struct Flap {
    hold: usize,
    keep: usize,
    repeat: usize,
}

/// The shortest `for` that keeps the healthy node silent, minutes.
fn quiet_hold() -> usize {
    (0..=15)
        .find(|h| {
            notifications(&rule_states(0, *h, 0), REPEATS[0])
                .iter()
                .all(|(_, n)| *n != Note::Page)
        })
        .unwrap_or(15)
}

impl Flap {
    /// `for` (0 to 15 min; 0), `keep` (`keep_firing_for`, 0 to 30 min; 0),
    /// `repeat` (4, 1 or 0.5 h, given in minutes; 240).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let repeat = spec.whole("repeat", 240) * 60;
        Self {
            hold: spec.whole("for", 0).clamp(0, 15) as usize,
            keep: spec.whole("keep", 0).clamp(0, 30) as usize,
            repeat: REPEATS
                .iter()
                .position(|r| i64::try_from(*r).ok() == Some(repeat))
                .unwrap_or(0),
        }
    }

    fn states(&self, lane: usize) -> Vec<AlertState> {
        rule_states(lane, self.hold, self.keep)
    }

    fn notes(&self, lane: usize) -> Vec<(u64, Note)> {
        notifications(&self.states(lane), REPEATS[self.repeat])
    }

    fn count(&self, lane: usize, kind: Note) -> usize {
        self.notes(lane).iter().filter(|(_, n)| *n == kind).count()
    }

    /// Seconds from the fault's start to the faulty node's first page.
    fn first_page_after_fault(&self) -> Option<u64> {
        let start = FAULT.0 as u64 * 60;
        self.notes(1)
            .iter()
            .find(|(t, n)| *n == Note::Page && *t >= start)
            .map(|(t, _)| t - start)
    }

    fn short(&self) -> bool {
        self.hold == quiet_hold() && self.first_page_after_fault().is_some_and(|s| s <= 600)
    }

    fn one(&self) -> bool {
        self.count(0, Note::Page) == 0 && self.count(1, Note::Page) == 1
    }

    fn repeat_words(&self) -> &'static str {
        ["4 h", "1 h", "30 min"][self.repeat]
    }
}

/// The alert figure's x for a time in minutes.
fn flap_x(m: f64) -> f64 {
    40.0 + m * 350.0 / MINUTES as f64
}

fn pages_words(n: usize) -> String {
    if n == 1 {
        "1 page".to_owned()
    } else {
        format!("{n} pages")
    }
}

impl Figure for Flap {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let titles = [
            "Healthy node: short spikes",
            "Faulty node: hot from 1 h to 3 h",
        ];
        for (lane, title) in titles.iter().enumerate() {
            let y0 = 6.0 + 112.0 * lane as f64;
            svg.text((8.0, y0 + 10.0), "lf-small lf-bold", title);
            let pages = self.count(lane, Note::Page);
            svg.text(
                (392.0, y0 + 10.0),
                if pages == 0 {
                    "lf-small lf-end lf-good"
                } else {
                    "lf-small lf-end lf-bad"
                },
                &pages_words(pages),
            );
            let ty = |t: f64| y0 + 66.0 - (t - 84.0) / 12.0 * 50.0;
            svg.line(
                (40.0, ty(90.0)),
                (390.0, ty(90.0)),
                "lf-bad-line lf-dash lf-thin",
            );
            svg.text((36.0, ty(90.0) + 4.0), "lf-tiny lf-end lf-muted", "90 °C");
            let mut d = String::new();
            for m in 0..=MINUTES {
                let (x, y) = (flap_x(m as f64), ty(temperature(lane, m)));
                d.push_str(&format!("{}{x:.1} {y:.1} ", if m == 0 { "M" } else { "L" }));
            }
            svg.path(d.trim_end(), "lf-line lf-thin lf-none");
            svg.text((36.0, y0 + 81.0), "lf-tiny lf-end lf-muted", "state");
            let states = self.states(lane);
            let mut m = 0;
            while m < states.len() {
                let s = states[m];
                let mut e = m;
                while e < states.len() && states[e] == s {
                    e += 1;
                }
                let class = match s {
                    AlertState::Pending => Some("lf-fill-warn"),
                    AlertState::Firing => Some("lf-fill-bad"),
                    AlertState::Inactive => None,
                };
                if let Some(class) = class {
                    let x = flap_x(m as f64);
                    let w = (flap_x(e as f64) - x).min(390.0 - x).max(1.0);
                    svg.rect((x, y0 + 72.0, w, 12.0), 0.0, class);
                }
                m = e;
            }
            svg.rect((40.0, y0 + 72.0, 350.0, 12.0), 0.0, "lf-box lf-none");
            svg.text((36.0, y0 + 99.0), "lf-tiny lf-end lf-muted", "sent");
            for (t, note) in self.notes(lane) {
                let class = match note {
                    Note::Page => "lf-fill-bad",
                    Note::Reminder => "lf-fill-warn",
                    Note::Resolved => "lf-fill-good",
                };
                svg.circle((flap_x(t as f64 / 60.0), y0 + 95.0), 4.0, class);
            }
        }
        svg.line((40.0, 230.0), (390.0, 230.0), "lf-line");
        for h in 0..=4 {
            let x = flap_x(h as f64 * 60.0);
            svg.line((x, 230.0), (x, 234.0), "lf-line");
            svg.text((x, 245.0), "lf-small lf-mid lf-muted", &format!("{h} h"));
        }
        let lines = [
            "Band: pending (light), firing. Dots: page, reminder, resolved.".to_owned(),
            format!(
                "for: {} min, keep_firing_for: {} min, repeat_interval: {}.",
                self.hold,
                self.keep,
                self.repeat_words()
            ),
            "Evaluated every minute; group_wait 30 s, group_interval 5 min.".to_owned(),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 262.0 + 16.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "for",
                "for",
                (0.0, 15.0, 1.0),
                self.hold as f64,
                format!("{} min", self.hold),
            ),
            slider(
                "keep",
                "keep_firing_for",
                (0.0, 30.0, 1.0),
                self.keep as f64,
                format!("{} min", self.keep),
            ),
            pick(
                "repeat",
                "repeat_interval",
                &["4 h", "1 h", "30 min"],
                self.repeat,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("for")
            && v.is_finite()
        {
            self.hold = v.round().clamp(0.0, 15.0) as usize;
        }
        if let Some(v) = action.set("keep")
            && v.is_finite()
        {
            self.keep = v.round().clamp(0.0, 30.0) as usize;
        }
        if let Some(o) = action.picked("repeat") {
            self.repeat = o.min(REPEATS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let first = self.first_page_after_fault().map_or_else(
            || "no page after the fault began".to_owned(),
            |s| {
                format!(
                    "the first page {} min after the fault began",
                    num(s as f64 / 60.0, 1)
                )
            },
        );
        format!(
            "With for {} min and keep_firing_for {} min, the healthy node sends {} and the faulty node {}, {first}, with {} and {} after repeat_interval {}.",
            self.hold,
            self.keep,
            pages_words(self.count(0, Note::Page)),
            pages_words(self.count(1, Note::Page)),
            match self.count(1, Note::Resolved) {
                1 => "1 resolved message".to_owned(),
                n => format!("{n} resolved messages"),
            },
            match self.count(1, Note::Reminder) {
                1 => "1 reminder".to_owned(),
                n => format!("{n} reminders"),
            },
            self.repeat_words()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "short" => flag(want, self.short()),
            "one" => flag(want, self.one()),
            _ => false,
        })
    }
}

// The error budget and its burn rates.

/// Minutes in the 30-day SLO window.
const MONTH: f64 = 43_200.0;
/// The SLO's allowed error ratio: 99.9%.
const ALLOWED: f64 = 0.001;
/// The model's error ratio outside the incident.
const BASELINE: f64 = 0.0001;
/// The incident's start, minutes (day 27).
const INCIDENT_AT: f64 = 27.0 * 1440.0;
/// The incident's error ratios the figure offers, per cent.
const RATIOS: [f64; 11] = [0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0];
/// The incident's lengths, minutes.
const LENGTHS: [f64; 10] = [
    5.0, 10.0, 30.0, 60.0, 120.0, 180.0, 360.0, 720.0, 1440.0, 2880.0,
];
/// The workbook's alerts for 99.9%: long window, short window (minutes),
/// burn rate, and whether it pages.
const ALERTS: [(f64, f64, f64, bool); 3] = [
    (60.0, 5.0, 14.4, true),
    (360.0, 30.0, 6.0, true),
    (4320.0, 360.0, 1.0, false),
];

fn length_words(minutes: f64) -> String {
    if minutes < 60.0 {
        format!("{} min", num(minutes, 0))
    } else if minutes < 1440.0 {
        format!("{} h", num(minutes / 60.0, 0))
    } else {
        format!("{} d", num(minutes / 1440.0, 0))
    }
}

/// Thirty days of a service with one incident.
#[derive(Clone, Debug)]
struct Burn {
    ratio: usize,
    length: usize,
}

impl Burn {
    /// `ratio` (per cent of requests failing in the incident; 0.5) and
    /// `length` (minutes; 120), each snapped to the figure's choices.
    fn new(spec: &FigureSpec) -> Self {
        let ratio = spec.number("ratio", 0.5);
        let length = spec.number("length", 120.0);
        Self {
            ratio: RATIOS
                .iter()
                .position(|r| (r - ratio).abs() < 1e-9)
                .unwrap_or(3),
            length: LENGTHS
                .iter()
                .position(|l| (l - length).abs() < 1e-9)
                .unwrap_or(4),
        }
    }

    fn incident(&self) -> (f64, f64, f64) {
        let len = LENGTHS[self.length];
        (INCIDENT_AT, INCIDENT_AT + len, RATIOS[self.ratio] / 100.0)
    }

    /// The figure's "now": an hour after the incident ended.
    fn now(&self) -> f64 {
        self.incident().1 + 60.0
    }

    /// Failed requests over (`a`, `b`], in minutes of full outage.
    fn errors(&self, a: f64, b: f64) -> f64 {
        let (s, e, r) = self.incident();
        let overlap = (b.min(e) - a.max(s)).max(0.0);
        BASELINE * (b - a) + (r - BASELINE) * overlap
    }

    /// The burn rate over the `window` minutes ending at `t`.
    fn burn(&self, t: f64, window: f64) -> f64 {
        self.errors(t - window, t) / window / ALLOWED
    }

    fn active(&self, alert: usize, t: f64) -> bool {
        let (long, short, rate, _) = ALERTS[alert];
        self.burn(t, long) > rate && self.burn(t, short) > rate
    }

    /// The minutes from the incident's start to now.
    fn minutes(&self) -> impl Iterator<Item = f64> {
        let (s, now) = (self.incident().0, self.now());
        (0..=(now - s) as u64).map(move |k| s + k as f64)
    }

    fn ever(&self, alert: usize) -> bool {
        self.minutes().any(|t| self.active(alert, t))
    }

    fn paged(&self) -> bool {
        self.ever(0) || self.ever(1)
    }

    fn ticketed(&self) -> bool {
        self.ever(2)
    }

    fn paging_now(&self) -> bool {
        self.active(0, self.now()) || self.active(1, self.now())
    }

    /// The share of the 30-day budget the incident's own failures take.
    fn incident_share(&self) -> f64 {
        let (s, e, r) = self.incident();
        r * (e - s) / (MONTH * ALLOWED)
    }

    /// The share of the budget left now, over the 30 days ending now.
    fn left(&self) -> f64 {
        let now = self.now();
        1.0 - self.errors(now - MONTH, now) / (MONTH * ALLOWED)
    }

    fn stops(&self) -> bool {
        self.paged() && !self.paging_now() && self.burn(self.now(), 360.0) > 6.0
    }

    fn words(&self, alert: usize) -> String {
        let (long, short, rate, _) = ALERTS[alert];
        format!(
            "{} {} over {} and {}",
            if ALERTS[alert].3 { "Page" } else { "Ticket" },
            num(rate, 1),
            length_words(long),
            length_words(short)
        )
    }
}

impl Figure for Burn {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let now = self.now();
        let from = now - 4320.0;
        let x = |t: f64| 40.0 + (t - from) * 350.0 / 4320.0;
        let y = |r: f64| 110.0 - (r.log10() + 4.0) / 4.0 * 80.0;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Error ratio over the last 3 days (log scale)",
        );
        for (r, label) in [(0.0001, "0.01%"), (0.01, "1%"), (1.0, "100%")] {
            svg.line((40.0, y(r)), (390.0, y(r)), "lf-rule");
            svg.text((36.0, y(r) + 4.0), "lf-tiny lf-end lf-muted", label);
        }
        svg.line(
            (40.0, y(ALLOWED)),
            (390.0, y(ALLOWED)),
            "lf-accent-line lf-dash lf-thin",
        );
        svg.text(
            (388.0, y(ALLOWED) - 3.0),
            "lf-tiny lf-end lf-accent",
            "SLO: 0.1%",
        );
        let (s, e, r) = self.incident();
        let (xs, xe) = (x(s.max(from)), x(e));
        let d = format!(
            "M40 {b:.1} H{xs:.1} V{h:.1} H{xe:.1} V{b:.1} H390",
            b = y(BASELINE),
            h = y(r)
        );
        svg.path(&d, "lf-bad-line lf-none");
        for (alert, &(_, _, _, pages)) in ALERTS.iter().enumerate() {
            let y0 = 124.0 + 30.0 * alert as f64;
            svg.text((40.0, y0 + 8.0), "lf-tiny lf-muted", &self.words(alert));
            svg.rect((40.0, y0 + 12.0, 350.0, 10.0), 0.0, "lf-box");
            let mut run: Option<f64> = None;
            let class = if pages { "lf-fill-bad" } else { "lf-fill-warn" };
            let close = |svg: &mut Svg, a: f64, b: f64| {
                svg.rect((x(a), y0 + 12.0, (x(b) - x(a)).max(1.5), 10.0), 0.0, class);
            };
            for t in self.minutes() {
                match (run, self.active(alert, t)) {
                    (None, true) => run = Some(t),
                    (Some(a), false) => {
                        close(&mut svg, a, t);
                        run = None;
                    }
                    _ => {}
                }
            }
            if let Some(a) = run {
                close(&mut svg, a, now);
            }
        }
        let spent = (1.0 - self.left()).clamp(0.0, 1.0);
        svg.text((8.0, 222.0), "lf-small", "Error budget of 30 days, now:");
        svg.rect((8.0, 228.0, 384.0, 12.0), 2.0, "lf-box");
        svg.rect((8.0, 228.0, 384.0 * spent, 12.0), 2.0, "lf-fill-bad");
        let lines = [
            format!(
                "Incident: {}% of requests fail for {}, burn rate {}.",
                num(RATIOS[self.ratio], 2),
                length_words(LENGTHS[self.length]),
                num(r / ALLOWED, 1)
            ),
            format!(
                "It spends {}% of the budget; {}% is left an hour after.",
                num(self.incident_share() * 100.0, 1),
                num(self.left() * 100.0, 1)
            ),
            format!(
                "Paged: {}. Ticket: {}. Paging now: {}.",
                if self.paged() { "yes" } else { "no" },
                if self.ticketed() { "yes" } else { "no" },
                if self.paging_now() { "yes" } else { "no" }
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 260.0 + 18.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "ratio",
                "errors in the incident",
                (0.0, (RATIOS.len() - 1) as f64, 1.0),
                self.ratio as f64,
                format!("{}% of requests", num(RATIOS[self.ratio], 2)),
            ),
            slider(
                "length",
                "incident length",
                (0.0, (LENGTHS.len() - 1) as f64, 1.0),
                self.length as f64,
                length_words(LENGTHS[self.length]),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("ratio")
            && v.is_finite()
        {
            self.ratio = v.round().clamp(0.0, (RATIOS.len() - 1) as f64) as usize;
        }
        if let Some(v) = action.set("length")
            && v.is_finite()
        {
            self.length = v.round().clamp(0.0, (LENGTHS.len() - 1) as f64) as usize;
        }
    }

    fn readout(&self) -> String {
        format!(
            "An incident in which {}% of requests fail for {} burns the budget {} times as fast as the SLO allows and spends {}% of it; an hour after it ended {}% is left, it {}, it {}, and it is {} now.",
            num(RATIOS[self.ratio], 2),
            length_words(LENGTHS[self.length]),
            num(self.incident().2 / ALLOWED, 1),
            num(self.incident_share() * 100.0, 1),
            num(self.left() * 100.0, 1),
            if self.paged() { "paged" } else { "never paged" },
            if self.ticketed() {
                "opened a ticket"
            } else {
                "opened no ticket"
            },
            if self.paging_now() {
                "still paging"
            } else {
                "not paging"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "burn5" => flag(want, self.incident_share() >= 0.05 && self.paged()),
            "leak" => flag(want, self.ticketed() && !self.paged()),
            "stops" => flag(want, self.stops()),
            _ => false,
        })
    }
}

// The lesson.

/// Series for the cardinality question: nodes × GPUs × metrics.
const CARD_NODES: u64 = 1000;
const CARD_GPUS: u64 = 4;
const CARD_METRICS: u64 = 30;
/// The scrape interval for the storage sum, seconds.
const STORE_EVERY: u64 = 15;
/// Gorilla's average bytes per sample.
const GORILLA_BYTES: f64 = 1.37;

fn card_series() -> u64 {
    CARD_NODES * CARD_GPUS * CARD_METRICS
}

/// Bytes a day for the cardinality question's series at Gorilla's rate.
fn bytes_a_day() -> f64 {
    (card_series() * 86_400 / STORE_EVERY) as f64 * GORILLA_BYTES
}

/// The worked example: increase over [1m] at 60 s of samples at 5, 20,
/// 35, 50 s, without and with a restart before the third.
fn worked(restart: bool) -> f64 {
    let restarts: Vec<f64> = if restart { vec![30.0] } else { Vec::new() };
    let samples: Vec<(f64, f64)> = [5.0, 20.0, 35.0, 50.0]
        .iter()
        .map(|t| (*t, counter_at(*t, &restarts)))
        .collect();
    extrapolated(&samples, 0.0, 60.0).map_or(f64::NAN, |r| r.increase)
}

/// The by-hand histogram: le 0.05, 0.1, 0.25, 0.5, +Inf with 600, 900,
/// 980, 990, 1 000.
fn by_hand(q: f64) -> f64 {
    bucket_quantile(
        q,
        &[
            (0.05, 600.0),
            (0.1, 900.0),
            (0.25, 980.0),
            (0.5, 990.0),
            (f64::INFINITY, 1000.0),
        ],
    )
}

#[allow(clippy::too_many_lines)]
fn metrics() -> Lesson {
    let series = card_series();
    let per_day = bytes_a_day();
    let plain = worked(false);
    let reset = worked(true);
    let hand = by_hand(0.95) * 1000.0;
    let default_q = Quantile::new(&fig("prom-quantile"));
    let hold = quiet_hold();
    let budget_minutes = MONTH * ALLOWED;
    let hour5 = 0.05 * 60.0 / budget_minutes * 100.0;
    Lesson::new("operations", "metrics", "Metrics, logs and alerts", 35)
        .summary("Watch a cluster with Prometheus: read the text format an exporter serves, keep labels from exploding, compute rate and increase as Prometheus does across resets and missed scrapes, estimate a percentile from histogram buckets and know its error, write an alert with for and keep_firing_for that pages once, route it through Alertmanager, and page on an error budget's burn rate.")
        .text(
            r##"
*Images and configuration as code* ended with drift as a number to collect and alert on. This lesson builds the collecting and the alerting. Three kinds of signal leave a machine:

- **metrics**: numbers sampled over time, each named and labelled (a node's temperature, the requests a server has answered): small, cheap to keep for months, and what alerts are written on;
- **logs**: one line of text per event, with a time (a daemon's start, a job's failure, a kernel message): what you read to find out *why*;
- **traces**: the path of one request through several services, with the time each step took: the tool for a chain of services, such as a model server behind a gateway, and little use for a batch job.

What to measure? Google's *Site Reliability Engineering* book, chapter "Monitoring Distributed Systems" (Google, CC BY-NC-ND 4.0): "The four golden signals of monitoring are latency, traffic, errors, and saturation." Latency is "The time it takes to service a request", traffic "A measure of how much demand is being placed on your system", saturation "How "full" your service is". That list looks at a service from outside. Brendan Gregg's USE method looks at each part from inside, as *Asking the kernel what is going on* did for one machine: "For every resource, check utilization, saturation, and errors", where saturation is "the degree to which the resource has extra work which it can't service, often queued".
"##,
        )
        .multi(
            "signals",
            "On the cluster, which of these measure **saturation**, in either sense?",
            &[
                "Jobs pending in the `gpu` partition because every GPU is taken",
                "`/proc/pressure/memory` showing tasks stalled waiting for memory",
                "The 99th percentile of an inference server's response time",
                "Requests a second that fail with HTTP 500",
                "A CPU busy 70% of the time",
                "Requests a second reaching the model server",
            ],
            &[0, 1],
            "The pending jobs and the memory stall: both are work that is waiting because a resource is full, which is Gregg's \"extra work which it can't service, often queued\" and the book's \"How full\". A queue of pending jobs is the cluster's own saturation signal.
\nThe percentile is latency and the 500s are errors. The CPU busy 70% of the time is the tempting one: it is **utilisation**, the share of time the resource was busy, and a CPU at 70% may have nothing waiting at all, while one at 100% may have a queue of ten or of none. Requests a second are traffic.",
        )
        .text(
            r##"
**Prometheus's model** (Prometheus 3.16.0, its `docs/` at the tag and the project's concepts pages). A **time series** is a metric name and a set of **labels**, key-value pairs: `node_load1{instance="laptopthree:9100", job="node"}`. Each **sample** is "a float64 or native histogram value" with "a millisecond-precision timestamp".

Prometheus **pulls**: every `scrape_interval` (default `1m`, timing out after `scrape_timeout`, default `10s`) it fetches `/metrics` from each **target** over HTTP, and every `evaluation_interval` (default `1m`) it evaluates its rules. With each scrape it writes a series of its own, `up{job="<job-name>", instance="<instance-id>"}`: "`1` if the instance is healthy, i.e. reachable, or `0` if the scrape failed". So a dead node is a value, not a silence.

The **text format** an exporter serves, `Content-Type: text/plain; version=0.0.4`:

```
# HELP lab_request_seconds Request latency.
# TYPE lab_request_seconds histogram
lab_request_seconds_bucket{le="0.1"} 900
lab_request_seconds_bucket{le="0.25"} 980
lab_request_seconds_bucket{le="+Inf"} 1000
lab_request_seconds_sum 80.00
lab_request_seconds_count 1000
```

`# HELP` and `# TYPE` describe the metric; then one sample a line. In a label value "the backslash (`\`), double-quote (`"`), and line feed (`\n`) characters have to be escaped as `\\`, `\"`, and `\n`". A histogram is several series: cumulative `_bucket`s, each labelled with its upper bound `le`, then `_sum` and `_count`, and it "_must_ have a bucket with `{le="+Inf"}`. Its value _must_ be identical to the value of `x_count`." **OpenMetrics 1.0** is a standard grown from this format (`application/openmetrics-text;version=1.0.0`), and the one Prometheus asks for first by default.

Since 3.0 the Content-Type matters: Prometheus 2 parsed a reply with none or a strange one as text, but "Prometheus v3 will now fail the scrape in such cases" (`docs/migration.md`), unless the scrape config names a `fallback_scrape_protocol`.
"##,
        )
        .task(
            r##"
An exporter is a small web server; you can write one with Python's standard library. This one serves `/proc/pressure` (the stall times of *Asking the kernel what is going on*, in microseconds, turned into seconds) and `/proc/loadavg`, on 127.0.0.1 only:

```
class Metrics(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path != "/metrics":
            self.send_error(404)
            return
        body = ("\n".join(pressure() + loadavg()) + "\n").encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; version=0.0.4; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

HTTPServer(("127.0.0.1", PORT), Metrics).serve_forever()
```

where `pressure()` reads each `total=` of `/proc/pressure/{cpu,memory,io}`. Run as `python3 -I exporter.py 9464 &` on the course's ARM server (Python 3.14, 10 December 2026; port 9464 checked free with `ss -ltn` first) and scraped with `curl`:

```
$ curl -si http://127.0.0.1:9464/metrics
HTTP/1.0 200 OK
Server: BaseHTTP/0.6 Python/3.14.4
Date: Thu, 10 Dec 2026 01:54:55 GMT
Content-Type: text/plain; version=0.0.4; charset=utf-8
Content-Length: 688

# HELP node_pressure_waiting_seconds_total Time some task waited, from /proc/pressure.
# TYPE node_pressure_waiting_seconds_total counter
node_pressure_waiting_seconds_total{resource="cpu",kind="some"} 5478.153245
node_pressure_waiting_seconds_total{resource="cpu",kind="full"} 0.0
node_pressure_waiting_seconds_total{resource="memory",kind="some"} 26.166641
node_pressure_waiting_seconds_total{resource="memory",kind="full"} 22.235528
node_pressure_waiting_seconds_total{resource="io",kind="some"} 1087.205072
node_pressure_waiting_seconds_total{resource="io",kind="full"} 610.599454
# HELP node_load1 One-minute load average, from /proc/loadavg.
# TYPE node_load1 gauge
node_load1 1.24
```

After `sleep 10`, the second scrape's CPU line read `node_pressure_waiting_seconds_total{resource="cpu",kind="some"} 5478.399504`. A rate by hand: (5478.399504 − 5478.153245) ÷ 10 ≈ 0.025 seconds of stall each second, so some task waited for a CPU about 2.5% of the time (about: the gap between the scrapes was 10 s plus the time `curl` took). Then `kill` the PID that `$!` printed, never a name.
"##,
        )
        .text(
            r##"
**Four types.** A **counter**'s "value can only increase or be reset to zero on restart": requests served, seconds waited, bytes sent. Its value means little; its rate is everything. A **gauge** "can arbitrarily go up and down": a temperature, a load average, memory in use. A **histogram** counts observations into buckets you choose in advance, as above. A **summary** computes quantiles in the client itself, and "you cannot aggregate quantiles" from many of them (the practices page on histograms), so for a cluster of servers the histogram wins.

**Cardinality.** Every distinct set of labels is a new series, held in memory and in the index. The naming guide: "Do not use labels to store dimensions with high cardinality (many different label values), such as user IDs, email addresses, or other unbounded sets of values." On a cluster the trap is a Slurm job id or a user name as a label: every job then creates new series, which stay in memory while the current block is open and, since each block's index "maps metric names and labels to the time series" in it (`docs/storage.md`), stay listed on disk for the whole retention (15 days by default), long after the job has ended (my reading of that page; it does not say it in so many words). One node_exporter 1.13.1 on `laptopthree` gave Prometheus 902 samples a scrape (`scrape_samples_scraped`), from one laptop with its default collectors.
"##,
        )
        .number(
            "series",
            "The course's second example: 1 000 nodes of 4 GPUs. A GPU exporter serves 30 metrics per GPU, each labelled only by `instance` and `gpu`. How many series does Prometheus hold for them?",
            series as f64,
            "series",
            &format!(
                "{}: 1 000 × 4 × 30. Each metric has one series per label combination, and the combinations are the 4 000 GPUs.
\nAdd a `job_id` label and the count is no longer fixed: a GPU running 6 jobs a day makes 6 × 30 = 180 series a day, {} a day for the site, every one of them new. That growth is how a Prometheus runs out of memory: nothing was wrong with any single scrape. A job's id belongs in a log line or in Slurm's accounting, not in a label.",
                grouped(u128::from(series)),
                grouped(u128::from(CARD_NODES * CARD_GPUS * 6 * CARD_METRICS))
            ),
        )
        .text(
            r##"
**PromQL, as far as alerts need it.** A selector picks series by name and labels: `node_load1{job="node"}`, with `=~` for a regular expression ("fully anchored") and `!=`. At an evaluation time it gives an **instant vector**: for each series "the newest sample that is less than the lookback period ago", 5 minutes by default (`--query.lookback-delta`). A series that a scrape no longer returns is not kept alive for those 5 minutes: it "will be marked as stale", and "If a query is evaluated at a sampling timestamp after a time series is marked as stale, then no value is returned". On `laptopthree`, 20 s after the exporter stopped serving a temperature, `lab_temperature_celsius` returned nothing, while `lab_temperature_celsius[1m]` still listed its last two samples, about 50 s and 35 s old.

`x[5m]` is a **range vector**: all samples in a window, which "is a left-open and right-closed interval". `rate()` "calculates the per-second average rate of increase", and `increase()` is "syntactic sugar for `rate(v)` multiplied by the number of seconds". Both run `extrapolatedRate` in `promql/functions.go` at v3.16.0, which on its default path does:

1. Take the first and last sample in the window: result = last − first.
2. For each pair of neighbours where the value fell, a counter reset, add the earlier value back.
3. Extend the result towards each edge of the window. The source's comment: "If samples are close enough to the (lower or upper) boundary of the range, we extrapolate the rate all the way to the boundary in question. "Close enough" is defined as "up to 10% more than the average duration between samples within the range"". Otherwise only "by half of the average duration between samples".
4. For a counter, never extend below zero: "If the duration to the zero point is shorter than the durationToStart, we take the zero point as the start of the series, thereby avoiding extrapolation to negative counter values."
5. Scale: result × (sampled time + both extensions) ÷ sampled time; `rate` then divides by the range.

On this default path, fewer than two samples give no result at all. Three things take other paths in 3.16 and are not modelled here: the `anchored` and `smoothed` modifiers ("No extrapolation or interpolation is applied" with `anchored`), and start timestamps from exporters that send them.
"##,
        )
        .about(
            "rate",
            "A counter is scraped every 15 s, at 5, 20, 35 and 50 s, and reads 100, 115, 5, 20: the process restarted between the second and third scrape. What does `increase(x[1m])` return at 60 s?",
            reset,
            0.05,
            "",
            &format!(
                "{}. Last − first is 20 − 100 = −80; 5 < 115 is a reset, so 115 is added back: 35. The samples span 45 s, 15 s apart on average, so the threshold is 16.5 s; the first sample is 5 s after the window's start (at 0 s, excluded) and the last 10 s before its end, both closer, so both edges are reached: 35 × 60 ÷ 45 = {}. The zero point, 45 × 100 ÷ 35 ≈ 129 s back, is further than 5 s and changes nothing.
\nWithout the restart (100, 115, 130, 145) the same arithmetic gives 45 × 60 ÷ 45 = {}, a `rate` of exactly 1 a second. The tempting 35 forgets the extrapolation; −80 forgets the reset.",
                num(reset, 2),
                num(reset, 2),
                num(plain, 0)
            ),
        )
        .hint("Add the reset back first, then scale by the window over the time the samples span.")
        .figure(
            fig("prom-rate"),
            "A counter that counts one request a second, scraped from 5 s on, at the interval you pick, as a model. A dot is a scrape: press it to make it a **missed** scrape (M), then a **restart** (R: the process restarted 5 s before that scrape and counts from 0), then normal again. The shaded window is (end − range, end]; the dashed accent lines are how far `extrapolatedRate`'s default path at v3.16.0 extends the result towards each edge. Below: last − first, the result with resets added back, `increase()` and `rate()`, and the truth.",
        )
        .goal(
            "empty",
            "Make a window exactly two scrape intervals long return nothing at all.",
            fig("prom-rate"),
            "empty=1",
            "Set the range to twice the interval (30 s at 15 s) and press one scrape inside the window once, to make it missed. A two-interval window normally holds exactly two samples: the left edge is open, so one sample sits just inside each interval. One missed scrape leaves one sample, and with one sample there is no first and last: `rate`, `increase` and any alert written on them return nothing for that series.
\nThat is why a rate window spans several scrape intervals. An alert on `rate(x[30s])` at a 15 s interval does not fire low, it vanishes, and an alert waiting in `for` starts again. A restart instead of a missed scrape keeps two samples, so it still gives an answer: the reset is added back.",
        )
        .hint("Count how many samples the window holds when nothing is missed. What happens if one of them is?")
        .text(
            r##"
**The real thing.** Prometheus 3.16.0, node_exporter 1.13.1 and Alertmanager 0.35.1 ran on `laptopthree` (10 December 2026), from the official release tarballs checked against each release's `sha256sums.txt`, as an ordinary user and on 127.0.0.1 only, scraping every 15 s a small exporter whose counter `lab_requests_total` counts one request a second since its process started. Its process was killed and started again at 02:58:37.9; at 1796867997 (Unix seconds):

```
$ promtool query instant --time=1796867997 http://127.0.0.1:19090 "lab_requests_total[2m]"
lab_requests_total{instance="127.0.0.1:19464", job="lab"} =>
78 @[1796867886.563]
93 @[1796867901.563]
108 @[1796867916.563]
13 @[1796867931.563]
28 @[1796867946.563]
43 @[1796867961.563]
58 @[1796867976.563]
73 @[1796867991.563]
$ promtool query instant --time=1796867997 http://127.0.0.1:19090 "increase(lab_requests_total[2m])"
{instance="127.0.0.1:19464", job="lab"} => 117.71428571428571 @[1796867997]
$ promtool query instant --time=1796867997 http://127.0.0.1:19090 "resets(lab_requests_total[2m])"
{instance="127.0.0.1:19464", job="lab"} => 1 @[1796867997]
$ promtool query instant --time=1796867997 http://127.0.0.1:19090 "increase(lab_requests_total[2m] anchored)"
{instance="127.0.0.1:19464", job="lab"} => 118 @[1796867997]
```

By the five steps: 73 − 78 + 108 = 103 over 105 s of samples, 15 s apart; the window starts 9.563 s before the first and ends 5.437 s after the last, both under 16.5 s, so 103 × 120 ÷ 105 = 117.714. The exporter counted one request a second, 120 in the window; the 1.4 s between the last scrape of the old process and its kill were counted by a process that no scrape saw again, so no query can find them.

**How long a window?** Prometheus's documentation at v3.16.0 gives no rule; the arithmetic above gives the floor, two samples, so more than one interval and, to survive a missed scrape, at least three. Grafana's blog post "New in Grafana 7.2: $__rate_interval for Prometheus rate queries that just work" (Björn Rabenstein, September 2020) advises: "The range in a `rate` query should be at least four times the scrape interval", and defines `$__rate_interval` as the larger of `$__interval` plus the scrape interval and four times the scrape interval. For an alert, `[5m]` over a 15 s scrape holds 20 samples.

**Percentiles from buckets.** `histogram_quantile(0.99, sum by (le) (rate(x_bucket[5m])))` estimates a quantile from the rates of a histogram's buckets. It is not the nearest-rank percentile of *Measuring a network*: the raw values are gone, so `BucketQuantile` in `promql/quantile.go` interpolates. Its comment: "The quantile value is interpolated assuming a linear distribution within a bucket. However, if the quantile falls into the highest bucket, the upper bound of the 2nd highest bucket is returned. A natural lower bound of 0 is assumed if the upper bound of the lowest bucket is greater 0." And "If 'buckets' has fewer than 2 elements, NaN is returned." In numbers: rank = q × count; find the first bucket whose cumulative count reaches the rank; answer = lower bound + width × (rank − count below) ÷ (count in the bucket). Every answer lies inside its bucket, so the bucket's width is the error bound: put bounds where your threshold is. On `laptopthree`, the exporter's histogram (99 of 100 requests at or under 0.5 s) gave `histogram_quantile(0.99, rate(lab_request_seconds_bucket[2m]))` as `0.5`, a bucket's edge.

**Native histograms** (one series holding exponential buckets that need no bounds chosen in advance) need no feature flag in 3.16 (`--enable-feature=native-histograms` only logs that it "is a no-op"), but they are scraped only with `scrape_native_histograms: true`, which defaults to false (`[ scrape_native_histograms: <bool> | default = false ]` in the configuration docs).
"##,
        )
        .about(
            "byhand",
            "A classic histogram over 10 minutes holds `le=\"0.05\"` 600, `0.1` 900, `0.25` 980, `0.5` 990 and `+Inf` 1 000. What does `histogram_quantile(0.95, …)` return, in milliseconds?",
            hand,
            0.5,
            "ms",
            &format!(
                "{} ms. The rank is 0.95 × 1 000 = 950. The first bucket whose cumulative count reaches 950 is `le=\"0.25\"` (980; `0.1` has only 900). Inside it are 80 requests, between 0.1 s and 0.25 s, and the rank is the 50th of them: 0.1 + 0.15 × 50 ÷ 80 = 0.19375 s.
\nThe tempting 250 ms takes the bucket's upper bound; the tempting 100 ms its lower. Prometheus assumes the 80 are spread evenly inside the bucket, so its answer is somewhere between, and the truth could be anywhere from 100 to 250 ms. For q = 0.995 the rank 995 falls past the 990 of `le=\"0.5\"` into `+Inf`, and the answer is 0.5 s, the second-highest bound, whatever the slow requests really took.",
                num(hand, 2)
            ),
        )
        .hint("Rank first, then the bucket that reaches it, then how far into that bucket.")
        .figure(
            fig("prom-quantile"),
            "As a model: 10 000 requests whose latency is 20 ms plus an exponential part with a mean of 30 ms, so the true 99th percentile is 20 + 30 × ln 100 = 158.2 ms. The histogram has fixed bounds at 25 and 50 ms and two you move, plus `+Inf`; each bucket's counts are what the distribution puts there (rounded), and its bar's height is requests per ms. The green line is the true quantile, the dashed one `BucketQuantile` at v3.16.0.",
        )
        .goal(
            "close",
            "Move the two bounds so that `histogram_quantile(0.99)` lands within 5% of the true 158.2 ms.",
            fig("prom-quantile"),
            "close=1",
            &format!(
                "Put the two bounds close together around the truth, for example 150 and 170 ms: the rank 9 900 then falls in a bucket only 20 ms wide, and linear interpolation inside it cannot be far off (159.7 ms, 1% high). The figure starts at 100 and 250 ms, and there the estimate is {} ms, {}% high: the bucket (100, 250] holds requests that thin out fast towards 250, and the even spread Prometheus assumes puts too many of them late.
\nMove both bounds below the truth instead (say 100 and 120 ms) and the rank falls in `+Inf`: the answer is the second-highest bound, 120 ms, too low by a quarter, and it will never go higher whatever happens to the slow requests. Bounds are chosen once, in the exporter, before anyone knows the answer: a histogram for an SLO of \"99% under 200 ms\" needs a bound at 200 ms, so at least the question that matters is answered exactly.",
                num(default_q.estimate(), 1),
                num(default_q.error() * 100.0, 0)
            ),
        )
        .hint("The error can be no larger than the width of the bucket the rank falls in.")
        .text(
            &r##"
**Storage, in a paragraph.** "Ingested samples are grouped into two-hour blocks", and "The current block for incoming samples is kept in memory", secured by a write-ahead log (`docs/storage.md`). Samples are compressed as Facebook's Gorilla paper taught, with "delta-of-delta timestamps and XOR'd floating point values". Gorilla compressed "time series to an average of 1.37 bytes per point, a 12x reduction in size"; Prometheus's `docs/storage.md` says "an average of only 1-2 bytes per sample". 3.16 adds a second float chunk format, `xor2`, which "gives better disk compression than XOR for typical Prometheus workloads and can store start timestamps", chosen with `chunk_encoding.floats` (the default is still `xor` unless a feature flag picks `xor2`). At Gorilla's 1.37 bytes, the 120 000 GPU series of the question above, scraped every 15 s, take 120 000 × 5 760 × 1.37 = {per_day} bytes a day, about 1 GB.

**Alerting rules** (`docs/configuration/alerting_rules.md` at v3.16.0):

```
groups:
  - name: lab
    rules:
      - alert: HotNode
        expr: lab_temperature_celsius > 90
        for: 1m
        keep_firing_for: 2m
        labels:
          severity: page
        annotations:
          summary: "{{ $labels.instance }} is at {{ $value }} degrees"
```

Each series the `expr` returns is an alert. `for` (the documentation's example has `for: 10m`): "Prometheus will check that the alert continues to be active during each evaluation for 10 minutes before firing the alert. Elements that are active, but not firing yet, are in the pending state." In `rules/alerting.go`, an alert becomes pending with `ActiveAt` at its first evaluation, fires at the first evaluation where `ts.Sub(a.ActiveAt) >= r.holdDuration`, and a pending alert whose series disappears is dropped at once. `keep_firing_for` keeps a firing alert firing "for the specified duration after the firing condition was last met": the source notes the first evaluation without the series and keeps firing while `ts.Sub(a.KeepFiringSince) < r.keepFiringFor`. Both states are written as series: `ALERTS{alertname="<alert name>", alertstate="<pending or firing>", …}`.

`promtool test rules` checks this without a server. The test fed `lab_temperature_celsius{instance="laptopthree"}` with `values: '85 95x7 85x15'` every 15 s and expected no firing alert at 30 s, `HotNode` firing at 75 s and still at 3 min, and none at 4m30s; on `laptopthree` it printed `SUCCESS`. The same test asking for firing at 1 min and for nothing at 4 min failed on both (output cut to its essentials):

```
  FAILED:
    alertname: HotNode, time: 1m,
        exp:[
            0:
              Labels:{alertname="HotNode", instance="laptopthree", severity="page"}
              Annotations:{summary="laptopthree is at 95 degrees"}
            ],
        got:[]
    alertname: HotNode, time: 4m,
        exp:[],
        got:[
            0:
              Labels:{alertname="HotNode", instance="laptopthree", severity="page"}
              Annotations:{summary="laptopthree is at 95 degrees"}
            ]
```

At 1 min the alert, active since 15 s, has been pending 45 s; at 4 min the temperature has been low since 2m15s, but `keep_firing_for` holds it until 4m15s. Note the annotation at 3 min: still 95, the last value the expression returned.
"##
            .replace("{per_day}", &whole(per_day)),
        )
        .text(
            r##"
**Alertmanager** (0.35.1, `docs/configuration.md` at the tag) takes alerts from Prometheus and decides who hears about them, and when:

```
route:
  receiver: oncall
  group_by: [alertname, partition]
  group_wait: 30s
  group_interval: 5m
  repeat_interval: 4h
inhibit_rules:
  - source_matchers: [alertname="NodeDown"]
    target_matchers: [severity="page"]
    equal: [instance]
```

The **route** is a tree: an alert enters at the top and goes down the first child whose matchers it matches. Alerts with the same `group_by` labels form one **group**, sent as one notification. Its timer, in `dispatch/dispatch.go`: a new group waits `group_wait` (default 30s), to gather alerts that arrive together; then every `group_interval` (default 5m) it flushes, and `needsUpdate` in `notify/dedup_stage.go` decides whether to send: yes if an alert is new, or all have resolved, or (with `send_resolved`) some have resolved; otherwise only if the last notification is older than `repeat_interval` (default 4h). Only a flush can send it, and the log records a notification when its sending ends, so with `group_interval: 5m` and `repeat_interval: 30m` the reminder comes on the flush 35 minutes after the page, not 30. The documentation says a `repeat_interval` that is a multiple of `group_interval` is kept as it is ("If it's not, the repeat_interval is rounded up to the next multiple of the group_interval"); the source (`needsUpdate` compares strictly, `nflog.Log` stamps the entry after the send) adds one more interval. That is my reading of the source at v0.35.1, and the figure below follows it; no notification was sent in the laptop run. A group whose alerts have all resolved is deleted after it says so, so the next firing starts a new group and waits `group_wait` again. Prometheus sends a firing alert with `StartsAt` its firing time and resends it at the first evaluation more than `--rules.alert.resend-delay` (default `1m`) after the last send: every 75 s at a 15 s evaluation interval, every 2 minutes at the default 1 m (read from `needsSending` in `rules/alerting.go`, which compares strictly; not measured).

**Inhibition** "mutes an alert (target) matching a set of matchers when an alert (source) exists that matches another set", where both "must have the same label values for the label names in the `equal` list": above, a node that is down mutes its own pages, not other nodes'. **Silences** "mute alerts for a given time", set by hand for maintenance. On `laptopthree`, after the temperature file read 95, `promtool query instant … "ALERTS"` showed `alertstate="pending"`, and a minute later:

```
ALERTS{alertname="HotNode", alertstate="firing", instance="127.0.0.1:19464", job="lab", severity="page"} => 1 @[1796867909.406]
$ amtool --alertmanager.url=http://127.0.0.1:19093 alert query
Alertname  Starts At                Summary                           State
HotNode    2026-12-10 01:58:17 UTC  127.0.0.1:19464 is at 95 degrees  active
```
"##,
        )
        .figure(
            fig("prom-for"),
            "One rule, `lab_temperature_celsius > 90`, evaluated every minute over 4 hours of two nodes, as a model of `rules/alerting.go` at v3.16.0 and Alertmanager 0.35.1's group timer and `needsUpdate`: one alert per group, `group_wait` 30 s, `group_interval` 5 min. The healthy node runs hot in short spikes (at most 4 minutes); the faulty one is hot from 1 h to 3 h, with dips of 3 and 2 minutes. The temperatures are the model's; only their side of 90 °C counts. The model sends a notification in 1 s and leaves out Prometheus's periodic resends, which change nothing here (a resolved alert resent to a deleted group makes a new group with nothing to say).",
        )
        .goal(
            "shortfor",
            "Find the **shortest** `for` that never pages for the healthy node, yet pages within 10 minutes of the fault's start.",
            fig("prom-for"),
            "short=1",
            &format!(
                "`for: {hold}m`. The healthy node's longest spike is hot for 4 minutes, minutes 80 to 83, so 4 evaluations return it. The alert goes pending at the first, `ActiveAt` 80, and fires at the first evaluation with `ts − ActiveAt >= for`: with `for: 3m` that is minute 83, inside the spike, and Alertmanager pages 30 s later. With 4 minutes, minute 84 would be needed and the spike is over: the pending alert is dropped. On the fault, pending at 60, firing at 64, paged at 64 min 30 s: 4.5 minutes.
\nThe tempting 5 min reasons that a 4-minute spike needs `for` longer than 4 minutes; but 4 evaluations a minute apart span only 3 minutes from first to last. 5 works too, a minute slower, and anything up to 9 still pages within 10 minutes. The price of `for` is exactly that delay on every real fault."
            ),
        )
        .hint("Count the evaluations in the longest spike, and the minutes between the first and the last of them.")
        .goal(
            "onepage",
            "The faulty node now sends 3 pages for one fault. Make it send one, without paging for the healthy node.",
            fig("prom-for").set("for", hold),
            "one=1",
            "`keep_firing_for` of 3 minutes or more. With 0, each dip resolves the alert at its first cool evaluation; Alertmanager's next flush says so and deletes the group; when the node is hot again the alert must sit through `for` once more, fires, and a new group pages after `group_wait`: pages at 64.5, 107.5 and 146.5 minutes. With `keep_firing_for: 3m` the 3-minute dip (cool at 100, 101 and 102) never resolves the alert, because at 102 it has kept firing only 2 minutes; at 103 it is hot again and the count starts over. The 2-minute dip is covered too.
\n2 minutes, the length of the shorter dip, is the tempting answer and still gives 2 pages. Nor does Alertmanager hide the flap by itself: its flush every 5 minutes sees a resolved alert first. The cost of `keep_firing_for` is a resolution that comes that much later, so keep it near the longest gap a real fault leaves.",
        )
        .hint("Which is the longest dip, and at which evaluation would it resolve the alert?")
        .text(
            r##"
**What deserves a page.** The SRE book: "Every page should be actionable", and "Your monitoring system should address two questions: what's broken, and why?" A page belongs to a **symptom** users feel (jobs failing, a model server's latency); a **cause** (one disk filling, one node at 91 °C) is a ticket or a dashboard, unless it will become a symptom before morning.

**Error budgets.** An SLO of 99.9% over 30 days allows 0.1% of requests to fail: as full outage, 30 × 24 × 60 × 0.001 = 43.2 minutes. *The Site Reliability Workbook*, "Alerting on SLOs" (Google, CC BY-NC-ND 4.0): "Burn rate is how fast, relative to the SLO, the service consumes the error budget", that is the error ratio over (1 − SLO). At burn rate 1 the budget lasts exactly the 30 days. Its recommended alerts for 99.9%, each needing both of its windows over the rate:

- page: burn rate 14.4 over 1 hour and over 5 minutes (2% of the budget spent);
- page: 6 over 6 hours and over 30 minutes (5%);
- ticket: 1 over 3 days and over 6 hours (10%).

"A good guideline is to make the short window 1/12 the duration of the long window". The long window says enough budget has gone to matter; the short one that it is still going, so the page stops soon after the fault is fixed. In the workbook's rule, with `job:slo_errors_per_request:ratio_rate1h` a recording rule of the error ratio over 1 h, the first of its two conditions:

```
expr: (
        job:slo_errors_per_request:ratio_rate1h{job="myjob"} > (14.4*0.001)
      and
        job:slo_errors_per_request:ratio_rate5m{job="myjob"} > (14.4*0.001)
      )
```
"##,
        )
        .about(
            "budget",
            "SLO 99.9% over 30 days. An incident fails 5% of requests for one hour. What percentage of the 30-day error budget does it spend?",
            hour5,
            0.05,
            "%",
            &format!(
                "{}%. The burn rate is 0.05 ÷ 0.001 = 50; one hour at 50 times the allowed rate spends 50 hours' worth of a 720-hour budget, 50 ÷ 720. In minutes of full outage: 5% of 60 minutes is 3 minutes, of the {} allowed.
\nIt pages twice over: 50 is above 14.4 for the 1 h and 5 min windows, and above 6 for 6 h and 30 min (the 6-hour window averages 50 × 1 ÷ 6 ≈ 8.3 at the incident's end). The tempting 5% confuses the share of requests failing with the share of the budget spent; the budget is a month, the incident an hour.",
                num(hour5, 2),
                num(budget_minutes, 1)
            ),
        )
        .hint("Burn rate times the incident's share of 30 days.")
        .figure(
            fig("prom-burn"),
            "As a model: a service at 99.9% over 30 days that fails 0.01% of requests on a normal day (a tenth of the budget a month), and one incident on day 27 whose error ratio and length you set. \"Now\" is an hour after the incident ends. Above, the error ratio over the last 3 days; below it, when each of the workbook's three alerts was active (both windows over their burn rate, evaluated every minute); then the budget spent over the 30 days ending now.",
        )
        .goal(
            "leak",
            "Make an incident that never pages, yet opens the ticket.",
            fig("prom-burn"),
            "leak=1",
            "A slow leak: a burn rate above 1 but below 6, for long enough. 0.2% of requests failing (burn rate 2) for 2 days does it: at the incident's end the 3-day window averages 0.1 × 1 ÷ 3 + 2 × 2 ÷ 3 ≈ 1.37 and the last 6 hours 2, both over 1, so the ticket fires; 2 is never above 6 or 14.4, so nothing pages. It spends 13.3% of the budget, more than the 5-minute disasters that page.
\nThat is the design: a fast burn wakes someone, a slow one waits for working hours, and the ticket's 3-day window is long enough to see a leak that no hour-long window ever would. The other way round is in the figure too: 5% of requests failing for an hour pages, and an hour after it ended the 6-hour window still reads about 8.4, over 6, but the 30-minute window is clean, so the page has stopped.",
        )
        .hint("Which alert has a burn rate of 1? Stay below the pages' 6 for long enough to fill its window.")
        .text(
            r##"
**Logs.** On a node, systemd's journal collects every service's output (*Services that stay up*). On the course's ARM server, as an ordinary user:

```
$ dmesg
dmesg: read kernel buffer failed: Operation not permitted
$ journalctl --user --disk-usage
Archived and active journals take up 9.8M in the file system.
$ journalctl -n 1 --no-pager
Hint: You are currently not seeing messages from other users and the system.
      Users in groups 'adm', 'systemd-journal' can see all messages.
      Pass -q to turn off this notice.
```

So a shipper runs with the rights to read them, and logs leave the node as they are written, which on a stateless node of the last lesson is the only way they survive a reboot. **Loki** (3.7.11) stores them centrally and cheaply because "Loki does not index the contents of the logs, but only indexes metadata about your logs as a set of labels for each log stream": find the stream by labels, then search its text. The cardinality rule holds for those labels too. Not run: nothing of Loki or Grafana (13.4.0 is current) ran for this lesson.

The best log alert is a count. A kernel line of the form `NVRM: Xid (PCI:…): 79, …` (the form of the example in NVIDIA's "Xid Errors" pages, whose catalog describes Xid 79 as "GPU has fallen off the bus"; no such line was seen on the laptops) means nothing as one line in a million; `count_over_time` of lines matching `GPU has fallen off the bus` per node over 10 minutes, above 0, is a metric, and alerts like any other. *GPU health* reads those lines; the BMC and decoding hardware error records belong to the course after this one.

**node_exporter** (1.13.1, listening on port 9100 by default) is the standard exporter for a node: its README lists among others `pressure` ("pressure stall statistics from `/proc/pressure/`"), `hwmon` (temperatures from `/sys/class/hwmon/`), `edac` (memory error correction counts), `timex` (the clock's adjtimex state), `filesystem`, `systemd` and `textfile`, which "Exposes statistics read from local disk" and needs `--collector.textfile.directory`: a cron job or a Slurm epilog writes a `.prom` file there, such as the `changed` count of a nightly check-mode playbook. On `laptopthree` it served `node_pressure_cpu_waiting_seconds_total 9.022934` and `node_load1 0.07`.
"##,
        )
        .text(
            "**What you can do now**

- Name metrics, logs and traces, and sort a signal into the four golden signals and USE.
- Write an exporter that serves the text format, and keep labels to bounded sets.
- Compute `rate` and `increase` as Prometheus does: resets added back, edges within 1.1 intervals reached, others half an interval, never below zero; and choose a window that survives a missed scrape.
- Estimate a quantile from histogram buckets by hand, and place bounds where the error matters.
- Write an alerting rule with `for` and `keep_firing_for`, test it with `promtool`, and predict Alertmanager's pages from `group_wait`, `group_interval` and `repeat_interval`.
- Compute an error budget and a burn rate, and say which of the workbook's alerts an incident fires.

Next: the part that fails most in an ML cluster.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step};

    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("operations.metrics.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Asked::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Asked::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn texts(lesson: &Lesson) -> String {
        lesson
            .steps
            .iter()
            .map(|s| match s {
                Step::Text { body } | Step::Do { body } => body.as_str(),
                Step::Figure { caption, .. } => caption.as_str(),
                Step::Question(q) => q.explain.as_str(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = metrics();
        let steps = &lesson.steps;
        assert!((22..=25).contains(&steps.len()), "{} steps", steps.len());
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Goal { .. }))
            .count();
        assert_eq!(goals, 5);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Asked::Number { .. }))
            .count();
        assert_eq!(numbers, 4);
        let mut run = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three text steps in a row at {i}");
            } else {
                run = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Step::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["prom-rate", "prom-quantile", "prom-for", "prom-burn"]
        );
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the part that fails most in an ML cluster."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        let all = texts(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(!all.contains("{per_day}"));
    }

    #[test]
    fn the_worked_rates_are_the_sources() {
        // 100, 115, 130, 145 at 5, 20, 35, 50 s over (0, 60]: 45 × 60 / 45.
        assert!((worked(false) - 60.0).abs() < 1e-9);
        // 100, 115, 5, 20: 35 after the reset, × 60 / 45.
        let values: Vec<f64> = [5.0, 20.0, 35.0, 50.0]
            .iter()
            .map(|t| counter_at(*t, &[30.0]))
            .collect();
        assert_eq!(values, [100.0, 115.0, 5.0, 20.0]);
        assert!((worked(true) - 35.0 * 60.0 / 45.0).abs() < 1e-9);
        let lesson = metrics();
        let (value, tolerance) = asked(&lesson, "rate");
        assert!((value - 46.67).abs() <= tolerance);
    }

    #[test]
    fn the_laptop_run_is_reproduced() {
        let t0 = 1_796_867_886.563;
        let samples: Vec<(f64, f64)> = [78.0, 93.0, 108.0, 13.0, 28.0, 43.0, 58.0, 73.0]
            .iter()
            .enumerate()
            .map(|(k, v)| (t0 + 15.0 * k as f64, *v))
            .collect();
        let end = 1_796_867_997.0;
        let r = extrapolated(&samples, end - 120.0, end).expect("eight samples");
        assert!((r.raw - 103.0).abs() < 1e-9);
        assert!((r.increase - 117.714_285_714_285_71).abs() < 1e-6);
        assert!((r.increase / 120.0 - 0.980_952_380_952_380_9).abs() < 1e-9);
    }

    #[test]
    fn edges_follow_the_threshold_and_the_zero_point() {
        // A window that starts well before the first sample: half an interval.
        let s = [(100.0, 10.0), (110.0, 20.0), (120.0, 30.0)];
        let r = extrapolated(&s, 50.0, 125.0).expect("three samples");
        assert!((r.to_start - 5.0).abs() < 1e-9 && (r.to_end - 5.0).abs() < 1e-9);
        // A counter that starts at 2 after the window opened: stop at zero.
        let s = [(100.0, 2.0), (110.0, 12.0), (120.0, 22.0)];
        let r = extrapolated(&s, 95.0, 120.0).expect("three samples");
        assert!((r.to_start - 2.0).abs() < 1e-9);
        assert!(extrapolated(&[(1.0, 1.0)], 0.0, 10.0).is_none());
    }

    #[test]
    fn the_rate_figure_reaches_its_goals() {
        let lesson = metrics();
        let (mut f, g) = goal(&lesson, "empty");
        assert!(!f.reached(&g));
        f.act(&set("range", 30.0));
        assert!(!f.reached(&g), "two samples without a missed scrape");
        // At 15 s, end 300, (270, 300] holds 275 and 290: index 18 is 275.
        f.act(&hit("s:18"));
        assert!(f.reached(&g));
        assert!(f.readout().contains("1 sample is"));

        let mut f = Rate::new(&fig("prom-rate"));
        assert!(!f.reached("extra=1") && !f.reached("negative=1"));
        f.act(&set("range", 60.0));
        assert!(f.reached("extra=1"));
        f.act(&hit("s:17"));
        f.act(&hit("s:17"));
        assert!(f.reached("negative=1"), "{}", f.readout());
        // The worked example as a figure.
        let f = Rate::new(
            &fig("prom-rate")
                .set("end", 60)
                .set("range", 60)
                .set("restart", 2),
        );
        assert!(f.readout().contains("46.67"), "{}", f.readout());
    }

    #[test]
    fn a_two_interval_window_holds_two_samples_at_every_interval() {
        for (k, every) in INTERVALS.iter().copied().enumerate() {
            let mut f = Rate::new(&fig("prom-rate"));
            f.act(&choose("interval", k));
            if 2 * every > 240 {
                continue;
            }
            f.act(&set("range", f64::from(2 * every)));
            for end in (30..=300).step_by(5) {
                f.act(&set("end", f64::from(end)));
                let (start, _) = f.window();
                if start >= FIRST_SCRAPE {
                    assert_eq!(f.used().len(), 2, "every {every} s, end {end}");
                }
            }
        }
    }

    #[test]
    fn the_quantile_is_the_sources() {
        assert!((by_hand(0.95) - 0.193_75).abs() < 1e-12);
        assert!((by_hand(0.995) - 0.5).abs() < 1e-12);
        assert!(bucket_quantile(0.5, &[(f64::INFINITY, 10.0)]).is_nan());
        assert!((true_ms(0.99) - 158.155).abs() < 0.001);
        let lesson = metrics();
        let (value, tolerance) = asked(&lesson, "byhand");
        assert!((value - 193.75).abs() <= tolerance);
        let f = Quantile::new(&fig("prom-quantile"));
        assert!(f.error() > 0.05 && f.error() < 0.5, "{}", f.error());
    }

    #[test]
    fn the_quantile_figure_reaches_its_goals() {
        let lesson = metrics();
        let (mut f, g) = goal(&lesson, "close");
        assert!(!f.reached(&g) && !f.reached("far=1"));
        f.act(&set("a", 150.0));
        f.act(&set("b", 170.0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("159.7"), "{}", f.readout());
        f.act(&set("a", 100.0));
        f.act(&set("b", 500.0));
        assert!(f.reached("far=1"), "{}", f.readout());
        let q = Quantile {
            a: 100,
            b: 120,
            q: 2,
        };
        assert!((q.estimate() - 120.0).abs() < 1e-9, "the +Inf case");
    }

    #[test]
    fn the_rule_follows_alerting_go() {
        // The promtool test on laptopthree: 15 s steps, as quarter minutes.
        // Pending at the first hot sample, firing once for has passed.
        let states = rule_states(0, 4, 0);
        assert_eq!(states[80], AlertState::Pending);
        assert_eq!(states[83], AlertState::Pending);
        assert_eq!(states[84], AlertState::Inactive);
        let states = rule_states(0, 3, 0);
        assert_eq!(states[83], AlertState::Firing);
        assert_eq!(quiet_hold(), 4);
        // Among every for from 0 to 15, 4 is the only one meeting the goal.
        let meets: Vec<usize> = (0..=15)
            .filter(|h| {
                Flap {
                    hold: *h,
                    keep: 0,
                    repeat: 0,
                }
                .short()
            })
            .collect();
        assert_eq!(meets, [4]);
    }

    #[test]
    fn the_pages_are_alertmanagers() {
        let f = Flap {
            hold: 4,
            keep: 0,
            repeat: 0,
        };
        let pages: Vec<u64> = f
            .notes(1)
            .iter()
            .filter(|(_, n)| *n == Note::Page)
            .map(|(t, _)| *t)
            .collect();
        assert_eq!(pages, [3870, 6450, 8790]);
        assert_eq!(f.count(0, Note::Page), 0);
        assert_eq!(f.first_page_after_fault(), Some(270));
        // The smallest keep_firing_for that makes one page is 3 minutes.
        let one: Vec<usize> = (0..=30)
            .filter(|k| {
                Flap {
                    hold: 4,
                    keep: *k,
                    repeat: 0,
                }
                .one()
            })
            .collect();
        assert_eq!(one.first(), Some(&3));
        assert!(!one.contains(&2));
        // A 30-minute repeat lands on the next flush after 30 minutes: 35.
        let f = Flap {
            hold: 4,
            keep: 3,
            repeat: 2,
        };
        let notes = f.notes(1);
        assert_eq!(notes[0], (3870, Note::Page));
        assert_eq!(notes[1], (3870 + 2100, Note::Reminder));
    }

    #[test]
    fn the_flap_figure_reaches_its_goals() {
        let lesson = metrics();
        let (mut f, g) = goal(&lesson, "shortfor");
        assert!(!f.reached(&g));
        f.act(&set("for", 5.0));
        assert!(!f.reached(&g), "5 is quiet and fast but not the shortest");
        f.act(&set("for", 4.0));
        assert!(f.reached(&g));
        let (mut f, g) = goal(&lesson, "onepage");
        assert!(!f.reached(&g));
        assert!(f.readout().contains("3 pages"), "{}", f.readout());
        f.act(&set("keep", 3.0));
        assert!(f.reached(&g), "{}", f.readout());
    }

    #[test]
    fn the_workbook_numbers_hold() {
        assert!((MONTH * ALLOWED - 43.2).abs() < 1e-9);
        for ((long, _, rate, _), share) in ALERTS.iter().zip([0.02, 0.05, 0.10]) {
            assert!((rate * long / MONTH - share).abs() < 1e-9);
        }
        let lesson = metrics();
        let (value, tolerance) = asked(&lesson, "budget");
        assert!((value - 50.0 / 720.0 * 100.0).abs() <= tolerance);
        let b = Burn::new(&fig("prom-burn").set("ratio", 5).set("length", 60));
        assert!((b.incident_share() * 100.0 - value).abs() < 1e-9);
        assert!(b.paged() && b.stops());
        assert!((b.burn(b.now(), 360.0) - (0.1 * 300.0 + 50.0 * 60.0) / 360.0).abs() < 1e-9);
    }

    #[test]
    fn the_burn_figure_reaches_its_goals() {
        let lesson = metrics();
        let (mut f, g) = goal(&lesson, "leak");
        for key in ["leak=1", "burn5=1", "stops=1"] {
            assert!(!f.reached(key), "{key} at the start");
        }
        f.act(&set("ratio", 2.0));
        f.act(&set("length", 9.0));
        assert!(f.reached(&g), "{}", f.readout());
        let b = Burn::new(&fig("prom-burn").set("ratio", 0.2).set("length", 2880));
        assert!((b.burn(b.incident().1, 4320.0) - (0.144 + 5.76) / 4.32).abs() < 1e-9);
        assert!((b.incident_share() - 0.1333).abs() < 0.001);
        f.act(&set("ratio", 6.0));
        f.act(&set("length", 3.0));
        assert!(
            f.reached("burn5=1") && f.reached("stops=1"),
            "{}",
            f.readout()
        );
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        assert_eq!(card_series(), 120_000);
        assert!((bytes_a_day() - 946_944_000.0).abs() < 1.0);
        let lesson = metrics();
        let (value, _) = asked(&lesson, "series");
        assert!((value - 120_000.0).abs() < 1e-9);
        let all = texts(&lesson);
        assert!(all.contains("946\u{202f}944\u{202f}000 bytes a day"));
        assert!(all.contains("158.2 ms"));
        let f = Quantile::new(&fig("prom-quantile"));
        assert!(all.contains(&format!(
            "there the estimate is {} ms",
            num(f.estimate(), 1)
        )));
    }

    #[test]
    fn drawings_hold_what_they_should() {
        let r = Rate::new(&fig("prom-rate"));
        let d = r.draw();
        assert!(d.contains("data-hit=\"s:0\"") && d.contains("increase() = 120"));
        let q = Quantile::new(&fig("prom-quantile"));
        let d = q.draw();
        assert!(d.contains("true p99: 158.2 ms") && d.contains("+Inf"));
        let f = Flap {
            hold: 4,
            keep: 0,
            repeat: 0,
        };
        let d = f.draw();
        assert!(d.contains("3 pages") && d.contains("lf-fill-warn"));
        let b = Burn::new(&fig("prom-burn"));
        let d = b.draw();
        assert!(d.contains("SLO: 0.1%") && d.contains("Paged: no"));
        assert!(b.readout().contains("never paged"));
    }
}
