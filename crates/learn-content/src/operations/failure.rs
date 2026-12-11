//! Lesson 5: failure: what breaks, how often, how to tell.
//!
//! Its figures: a job on N nodes that fail independently and exponentially,
//! with its chance of meeting a failure and its expected wall time with and
//! without checkpoints; times between failures drawn by a seeded generator
//! from an exponential and from a Weibull of the same mean; a fleet of new
//! nodes with weak ones among them, its hazard as a bathtub and a burn-in;
//! and eight nodes watched by a heartbeat, a latency probe and a comparison
//! with their peers while one of them slows and one dies.
//!
//! Sources, read in full on 10 December 2026 as text extracted from the
//! authors' or publishers' PDFs: Schroeder and Gibson, "A large-scale study
//! of failures in high-performance computing systems" (DSN 2006, the CMU
//! copy); Schroeder and Gibson, "Disk failures in the real world: What does
//! an MTTF of 1,000,000 hours mean to you?" and Pinheiro, Weber and Barroso,
//! "Failure Trends in a Large Disk Drive Population" (FAST 2007, USENIX);
//! Schroeder, Pinheiro and Weber, "DRAM Errors in the Wild" (SIGMETRICS
//! 2009, the Toronto copy); Meza, Wu, Kumar and Mutlu, "Revisiting Memory
//! Errors in Large-Scale Production Data Centers" (DSN 2015) and "A
//! Large-Scale Study of Flash Memory Failures in the Field" (SIGMETRICS
//! 2015, the CMU copies); Tiwari and others, "Understanding GPU Errors on
//! Large-scale HPC Systems and the Implications for System Design and
//! Operation" (HPCA 2015, OSTI 1185857); Huang and others, "Gray Failure:
//! The Achilles' Heel of Cloud-Scale Systems" (HotOS 2017, Microsoft's
//! copy); ORNL's research highlight of Ostrouchov and others' SC20 paper
//! (the paper itself could not be opened); Backblaze's "Drive Stats for Q2
//! 2026"; CINECA's Hardware Utilization page, read with curl at
//! hpc-dev.cineca.it (www.hpc.cineca.it answered 403). Not readable here: Schroeder, Lagisetty and Merchant (FAST 2016),
//! whose PDF's text could not be extracted; the Blue Waters study (DSN
//! 2014). The Llama 3 and Delta numbers are those of lesson 4. Every rate,
//! time and size inside a figure is the model's.

use std::f64::consts::PI;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![failure()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "fail-mtbf" => Box::new(Mtbf::new(spec)),
        "fail-weibull" => Box::new(Gaps::new(spec)),
        "fail-bathtub" => Box::new(Tub::new(spec)),
        "fail-gray" => Box::new(Watch::new(spec)),
        _ => return None,
    })
}

// What the figures share.

/// Hours in a year of 365 days.
const YEAR_H: f64 = 8760.0;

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
fn whole(x: f64) -> String {
    grouped(x.round().max(0.0) as u128)
}

/// A small seeded generator (SplitMix64), so that a figure's draws are the
/// same every time it is opened.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A uniform number in [0, 1).
    fn unit(&mut self) -> f64 {
        (self.bits() >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// ln Γ(x) for x > 0: shifted up past 10, then Stirling's series.
fn ln_gamma(x: f64) -> f64 {
    let mut x = x;
    let mut shift = 0.0;
    while x < 10.0 {
        shift -= x.ln();
        x += 1.0;
    }
    let inv = 1.0 / x;
    let inv2 = inv * inv;
    shift + (x - 0.5) * x.ln() - x
        + 0.5 * (2.0 * PI).ln()
        + inv * (1.0 / 12.0 - inv2 * (1.0 / 360.0 - inv2 * (1.0 / 1260.0 - inv2 / 1680.0)))
}

fn gamma(x: f64) -> f64 {
    ln_gamma(x).exp()
}

// The arithmetic of many nodes.

/// The checkpoint time of the model, in hours: 5 minutes.
const DELTA_H: f64 = 5.0 / 60.0;

/// A job's mean time between failures from its nodes', if the nodes fail
/// independently and exponentially.
fn system_mtbf(node_h: f64, nodes: f64) -> f64 {
    node_h / nodes
}

/// The chance of at least one failure in `t` hours at mean `m`.
fn p_fail(m: f64, t: f64) -> f64 {
    -(-t / m).exp_m1()
}

/// Expected wall time of `t` hours of work that restarts from zero after
/// every failure (exponential, restarts free): M(e^(T/M) − 1).
fn wall_restart(m: f64, t: f64) -> f64 {
    m * (t / m).exp_m1()
}

/// Young's interval √(2δM), the rule of *Checkpoints and burst buffers*.
fn young(delta: f64, m: f64) -> f64 {
    (2.0 * delta * m).sqrt()
}

/// Expected wall time with a checkpoint every Young interval (one at the
/// end of a job shorter than that): Daly's eq. 20 with no restart time.
fn wall_checkpointed(m: f64, t: f64) -> f64 {
    let tau = young(DELTA_H, m).min(t);
    t / tau * m * ((tau + DELTA_H) / m).exp_m1()
}

/// The smallest node count, in steps of 5, at which a job of `hours`
/// meets a failure more often than not.
fn half_nodes(years: f64, hours: f64) -> u32 {
    (1..=800)
        .map(|k| k * 5)
        .find(|n| p_fail(system_mtbf(years * YEAR_H, f64::from(*n)), hours) > 0.5)
        .unwrap_or(4000)
}

/// The shortest whole-hour job on `nodes` whose expected wall time without
/// checkpoints is at least twice its work.
fn double_hours(years: f64, nodes: u32) -> u32 {
    let m = system_mtbf(years * YEAR_H, f64::from(nodes));
    (1..=168)
        .find(|t| wall_restart(m, f64::from(*t)) >= 2.0 * f64::from(*t))
        .unwrap_or(168)
}

/// A job on many nodes.
#[derive(Clone, Debug)]
struct Mtbf {
    /// The node MTBF in half-years (1 to 40).
    halves: u32,
    nodes: u32,
    hours: u32,
}

impl Mtbf {
    /// `years` (node MTBF, 0.5 to 20; 5), `nodes` (5 to 4 000 in steps of 5; 65),
    /// `hours` (1 to 168; 24).
    fn new(spec: &FigureSpec) -> Self {
        Self {
            halves: (spec.number("years", 5.0) * 2.0).round().clamp(1.0, 40.0) as u32,
            nodes: Self::fives(spec.number("nodes", 65.0)),
            hours: spec.whole("hours", 24).clamp(1, 168) as u32,
        }
    }

    fn fives(v: f64) -> u32 {
        ((v / 5.0).round() * 5.0).clamp(5.0, 4000.0) as u32
    }

    fn years(&self) -> f64 {
        f64::from(self.halves) / 2.0
    }

    fn m(&self) -> f64 {
        system_mtbf(self.years() * YEAR_H, f64::from(self.nodes))
    }

    fn t(&self) -> f64 {
        f64::from(self.hours)
    }

    fn p(&self) -> f64 {
        p_fail(self.m(), self.t())
    }

    fn restart(&self) -> f64 {
        wall_restart(self.m(), self.t())
    }

    fn checkpointed(&self) -> f64 {
        wall_checkpointed(self.m(), self.t())
    }
}

/// Hours as read: two decimals under a thousand, then whole, then words.
fn hours_text(h: f64) -> String {
    if !h.is_finite() || h > 1e6 {
        "more than a million h".to_owned()
    } else if h < 1000.0 {
        format!("{} h", num(h, 2))
    } else {
        format!("{} h", whole(h))
    }
}

fn mtbf_x(t: f64) -> f64 {
    50.0 + t * 340.0 / 168.0
}

fn mtbf_y(p: f64) -> f64 {
    124.0 - p * 100.0
}

impl Figure for Mtbf {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = self.m();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "Chance a job on {} nodes has met no failure yet",
                grouped(u128::from(self.nodes))
            ),
        );
        svg.line((50.0, 24.0), (50.0, 124.0), "lf-rule");
        svg.line((50.0, 124.0), (390.0, 124.0), "lf-rule");
        for (p, label) in [(1.0, "100%"), (0.5, "50%"), (0.0, "0%")] {
            svg.text((44.0, mtbf_y(p) + 4.0), "lf-small lf-end lf-muted", label);
        }
        for h in [0, 24, 48, 72, 96, 120, 144, 168] {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if h == 168 {
                (mtbf_x(f64::from(h)) + 2.0, "lf-tiny lf-end lf-muted")
            } else {
                (mtbf_x(f64::from(h)), "lf-tiny lf-mid lf-muted")
            };
            svg.text((x, 138.0), class, &format!("{h} h"));
        }
        let mut d = String::new();
        for i in 0..=84 {
            let t = f64::from(i) * 2.0;
            let s = (-t / m).exp();
            d.push_str(&format!(
                "{}{} {}",
                if i == 0 { "M" } else { " L" },
                num(mtbf_x(t), 2),
                num(mtbf_y(s), 2)
            ));
        }
        svg.path(&d, "lf-none lf-line");
        let x = mtbf_x(self.t());
        svg.line((x, 24.0), (x, 124.0), "lf-accent-line lf-dash");
        svg.circle((x, mtbf_y(1.0 - self.p())), 4.0, "lf-dot");
        // The two strategies, as bars of hours.
        let restart = self.restart();
        let ckpt = self.checkpointed();
        let top = (3.0 * self.t()).max(ckpt);
        let w = |h: f64| (h.min(top) / top) * 340.0;
        svg.text(
            (8.0, 158.0),
            "lf-small",
            &format!(
                "Restart from zero: {} for {} h of work{}",
                hours_text(restart),
                self.hours,
                if restart > top {
                    " (off the scale)"
                } else {
                    ""
                }
            ),
        );
        svg.rect((50.0, 164.0, w(self.t()), 14.0), 2.0, "lf-c1");
        svg.rect(
            (50.0 + w(self.t()), 164.0, w(restart) - w(self.t()), 14.0),
            2.0,
            "lf-c2",
        );
        svg.text(
            (8.0, 198.0),
            "lf-small",
            &format!(
                "Checkpoints every {} min: {}",
                num(young(DELTA_H, m).min(self.t()) * 60.0, 0),
                hours_text(ckpt)
            ),
        );
        svg.rect((50.0, 204.0, w(self.t()), 14.0), 2.0, "lf-c1");
        svg.rect(
            (50.0 + w(self.t()), 204.0, w(ckpt) - w(self.t()), 14.0),
            2.0,
            "lf-c3",
        );
        let lines = [
            "Bars: work (first part), then time lost or spent checkpointing.".to_owned(),
            format!(
                "Node MTBF {} years ({} h); job MTBF {}.",
                num(self.years(), 1),
                whole(self.years() * YEAR_H),
                hours_text(m)
            ),
            format!(
                "A {} h job: {}% chance of a failure, {} expected.",
                self.hours,
                num(self.p() * 100.0, 2),
                num(self.t() / m, 3)
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 246.0 + 20.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "years",
                "node MTBF",
                (0.5, 20.0, 0.5),
                self.years(),
                format!("{} years", num(self.years(), 1)),
            ),
            slider(
                "nodes",
                "nodes in the job",
                (5.0, 4000.0, 5.0),
                f64::from(self.nodes),
                grouped(u128::from(self.nodes)),
            ),
            slider(
                "hours",
                "job length",
                (1.0, 168.0, 1.0),
                self.t(),
                format!("{} h", self.hours),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("years")
            && v.is_finite()
        {
            self.halves = (v * 2.0).round().clamp(1.0, 40.0) as u32;
        }
        if let Some(v) = action.set("nodes")
            && v.is_finite()
        {
            self.nodes = Self::fives(v);
        }
        if let Some(v) = action.set("hours")
            && v.is_finite()
        {
            self.hours = v.round().clamp(1.0, 168.0) as u32;
        }
    }

    fn readout(&self) -> String {
        format!(
            "On {} nodes with a node MTBF of {} years the job's MTBF is {}; a {}-hour job meets a failure with probability {}%, and takes {} restarting from zero after each failure, or {} with checkpoints.",
            grouped(u128::from(self.nodes)),
            num(self.years(), 1),
            hours_text(self.m()),
            self.hours,
            num(self.p() * 100.0, 2),
            hours_text(self.restart()),
            hours_text(self.checkpointed())
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "half" => flag(
                want,
                self.halves == 10 && self.hours == 24 && self.nodes == half_nodes(5.0, 24.0),
            ),
            "double" => flag(
                want,
                self.halves == 10 && self.nodes == 1000 && self.hours == double_hours(5.0, 1000),
            ),
            _ => false,
        })
    }
}

// Times between failures.

/// The mean time between one node's failures in the figure, hours.
const GAP_MEAN: f64 = 720.0;
/// Draws of each kind.
const SAMPLES: usize = 4000;
/// The windows that can be picked, in hours.
const WINDOWS: [(f64, &str); 3] = [(1.0, "1 hour"), (24.0, "1 day"), (168.0, "1 week")];

/// The scale of a Weibull of shape `k` and mean [`GAP_MEAN`].
fn weibull_scale(k: f64) -> f64 {
    GAP_MEAN / gamma(1.0 + 1.0 / k)
}

/// The chance the next failure comes within `t` hours, Weibull of shape `k`.
fn weibull_within(t: f64, k: f64) -> f64 {
    -(-(t / weibull_scale(k)).powf(k)).exp_m1()
}

/// The same for the exponential of the same mean.
fn exp_within(t: f64) -> f64 {
    p_fail(GAP_MEAN, t)
}

/// How many times as likely a failure within `t` is under the Weibull.
fn ratio(t: f64, k: f64) -> f64 {
    weibull_within(t, k) / exp_within(t)
}

/// The largest shape, in hundredths on the slider's steps of 5, at which a
/// failure within the hour is at least twice as likely as the exponential
/// says.
fn twice_shape() -> u32 {
    (10..=30)
        .map(|i| i * 5)
        .filter(|s| ratio(1.0, f64::from(*s) / 100.0) >= 2.0)
        .max()
        .unwrap_or(50)
}

/// `SAMPLES` gaps of each kind from one seeded stream: the same uniform
/// number gives the exponential gap and the Weibull gap. Both sorted.
fn draw_gaps(seed: u64, k: f64) -> (Vec<f64>, Vec<f64>) {
    let mut rng = Rng(seed);
    let eta = weibull_scale(k);
    let mut exp = Vec::with_capacity(SAMPLES);
    let mut wb = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let e = -(1.0 - rng.unit()).ln();
        exp.push(GAP_MEAN * e);
        wb.push(eta * e.powf(1.0 / k));
    }
    exp.sort_by(f64::total_cmp);
    wb.sort_by(f64::total_cmp);
    (exp, wb)
}

/// The share of sorted `gaps` no longer than `t`.
fn share_within(gaps: &[f64], t: f64) -> f64 {
    gaps.partition_point(|g| *g <= t) as f64 / gaps.len() as f64
}

fn mean(xs: &[f64]) -> f64 {
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// Times between one node's failures.
#[derive(Clone, Debug)]
struct Gaps {
    /// The Weibull shape in hundredths (50 to 150, steps of 5).
    shape: u32,
    window: usize,
    seed: u64,
    exp: Vec<f64>,
    wb: Vec<f64>,
}

impl Gaps {
    /// `shape` (0.5 to 1.5; 1), `window` (0 one hour, 1 one day, 2 one
    /// week; 1).
    fn new(spec: &FigureSpec) -> Self {
        let mut g = Self {
            shape: Self::steps(spec.number("shape", 1.0)),
            window: spec.whole("window", 1).clamp(0, 2) as usize,
            seed: 1,
            exp: Vec::new(),
            wb: Vec::new(),
        };
        g.redraw();
        g
    }

    fn steps(k: f64) -> u32 {
        ((k * 20.0).round() * 5.0).clamp(50.0, 150.0) as u32
    }

    fn k(&self) -> f64 {
        f64::from(self.shape) / 100.0
    }

    fn redraw(&mut self) {
        let (exp, wb) = draw_gaps(self.seed, self.k());
        self.exp = exp;
        self.wb = wb;
    }

    fn w(&self) -> f64 {
        WINDOWS[self.window].0
    }
}

fn gap_x(h: f64) -> f64 {
    50.0 + (h.log10() + 1.0) * 340.0 / 6.0
}

fn gap_y(p: f64) -> f64 {
    180.0 - p * 150.0
}

impl Figure for Gaps {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Chance the next failure comes within a time",
        );
        svg.line((50.0, 30.0), (50.0, 180.0), "lf-rule");
        svg.line((50.0, 180.0), (390.0, 180.0), "lf-rule");
        for (p, label) in [(1.0, "100%"), (0.5, "50%"), (0.0, "0%")] {
            svg.text((44.0, gap_y(p) + 4.0), "lf-small lf-end lf-muted", label);
        }
        for (e, label) in [
            (-1, "0.1"),
            (0, "1"),
            (1, "10"),
            (2, "100"),
            (3, "1k"),
            (4, "10k"),
            (5, "100k"),
        ] {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if e == 5 {
                (gap_x(10_f64.powi(e)) + 2.0, "lf-small lf-end lf-muted")
            } else {
                (gap_x(10_f64.powi(e)), "lf-small lf-mid lf-muted")
            };
            svg.text((x, 194.0), class, label);
        }
        svg.text(
            (220.0, 210.0),
            "lf-tiny lf-mid lf-muted",
            "hours since the last failure (log scale)",
        );
        let k = self.k();
        let curve = |f: &dyn Fn(f64) -> f64| {
            let mut d = String::new();
            for i in 0..=60 {
                let h = 10_f64.powf(-1.0 + f64::from(i) * 0.1);
                d.push_str(&format!(
                    "{}{} {}",
                    if i == 0 { "M" } else { " L" },
                    num(gap_x(h), 2),
                    num(gap_y(f(h)), 2)
                ));
            }
            d
        };
        svg.path(&curve(&exp_within), "lf-none lf-line lf-dash lf-thin");
        svg.path(
            &curve(&|h| weibull_within(h, k)),
            "lf-none lf-accent-line lf-dash lf-thin",
        );
        svg.path(&curve(&|h| share_within(&self.exp, h)), "lf-none lf-line");
        svg.path(
            &curve(&|h| share_within(&self.wb, h)),
            "lf-none lf-accent-line",
        );
        let x = gap_x(self.w());
        svg.line((x, 30.0), (x, 180.0), "lf-bad-line");
        svg.text((x + 4.0, 40.0), "lf-small", WINDOWS[self.window].1);
        let w = self.w();
        let lines = [
            "Plain: exponential. Accent: Weibull. Dashed: the formula.".to_owned(),
            format!(
                "Exponential: within {} {}% (sampled {}%).",
                WINDOWS[self.window].1,
                num(exp_within(w) * 100.0, 2),
                num(share_within(&self.exp, w) * 100.0, 2)
            ),
            format!(
                "Weibull, shape {}: {}% (sampled {}%), {} times as likely.",
                num(k, 2),
                num(weibull_within(w, k) * 100.0, 2),
                num(share_within(&self.wb, w) * 100.0, 2),
                num(ratio(w, k), 2)
            ),
            format!(
                "Sample means: {} h and {} h; the true mean is 720 h.",
                whole(mean(&self.exp)),
                whole(mean(&self.wb))
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((8.0, 236.0 + 20.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "shape",
                "Weibull shape",
                (0.5, 1.5, 0.05),
                self.k(),
                num(self.k(), 2),
            ),
            pick(
                "window",
                "window",
                &["1 hour", "1 day", "1 week"],
                self.window,
            ),
            button("redraw", "New draw", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("shape")
            && v.is_finite()
        {
            self.shape = Self::steps(v);
            self.redraw();
        }
        if let Some(o) = action.picked("window") {
            self.window = o.min(WINDOWS.len() - 1);
        }
        if action.pressed() == Some("redraw") {
            self.seed += 1;
            self.redraw();
        }
    }

    fn readout(&self) -> String {
        let w = self.w();
        format!(
            "With a mean of 720 hours between failures, the next failure comes within {} of the last with probability {}% if the gaps are exponential and {}% if they are Weibull of shape {}, {} times as likely; this draw of 4 000 gaps gives {}% and {}%.",
            WINDOWS[self.window].1,
            num(exp_within(w) * 100.0, 2),
            num(weibull_within(w, self.k()) * 100.0, 2),
            num(self.k(), 2),
            num(ratio(w, self.k()), 2),
            num(share_within(&self.exp, w) * 100.0, 2),
            num(share_within(&self.wb, w) * 100.0, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "twice" => flag(want, self.window == 0 && self.shape == twice_shape()),
            _ => false,
        })
    }
}

// The bathtub.

/// The mean time to a weak node's defect, days.
const INFANT_DAYS: f64 = 10.0;
/// The wear-out Weibull's shape.
const WEAR_SHAPE: f64 = 4.0;

/// A fleet of new nodes: a share of weak ones, a constant random rate, a
/// wear-out.
#[derive(Clone, Debug)]
struct Tub {
    /// Weak share, percent (0 to 20).
    weak: u32,
    /// Random rate in halves of a percent a year (1 to 10).
    rate: u32,
    /// Wear-out scale, years (3 to 10).
    wear: u32,
    /// Burn-in, days (0 to 60).
    burn: u32,
}

/// The share of infant failures a burn-in of `days` removes.
fn removed(days: f64) -> f64 {
    -(-days / INFANT_DAYS).exp_m1()
}

/// The shortest whole-day burn-in that removes 90% of infant failures.
fn burnin_days() -> u32 {
    (0..=60)
        .find(|b| removed(f64::from(*b)) >= 0.9)
        .unwrap_or(60)
}

impl Tub {
    /// `weak` (0 to 20%; 5), `rate` (0.5 to 5% a year; 2), `wear` (3 to 10
    /// years; 6), `burn` (0 to 60 days; 0).
    fn new(spec: &FigureSpec) -> Self {
        Self {
            weak: spec.whole("weak", 5).clamp(0, 20) as u32,
            rate: (spec.number("rate", 2.0) * 2.0).round().clamp(1.0, 10.0) as u32,
            wear: spec.whole("wear", 6).clamp(3, 10) as u32,
            burn: spec.whole("burn", 0).clamp(0, 60) as u32,
        }
    }

    fn p(&self) -> f64 {
        f64::from(self.weak) / 100.0
    }

    /// The random rate, failures per node-year.
    fn lambda(&self) -> f64 {
        f64::from(self.rate) / 200.0
    }

    fn eta(&self) -> f64 {
        f64::from(self.wear)
    }

    /// The share of nodes, weak or not, still working at `days`.
    fn survive(&self, days: f64) -> f64 {
        let years = days / 365.0;
        let common = (-self.lambda() * years - (years / self.eta()).powf(WEAR_SHAPE)).exp();
        let weak = (-days / INFANT_DAYS).exp();
        (self.p() * weak + 1.0 - self.p()) * common
    }

    /// The three parts of the fleet's hazard at `days`, per node-year:
    /// infant, random, wear-out.
    fn hazards(&self, days: f64) -> [f64; 3] {
        let years = days / 365.0;
        let weak = (-days / INFANT_DAYS).exp();
        let infant = 365.0 * self.p() * weak / INFANT_DAYS / (self.p() * weak + 1.0 - self.p());
        let wear = WEAR_SHAPE / self.eta() * (years / self.eta()).powf(WEAR_SHAPE - 1.0);
        [infant, self.lambda(), wear]
    }

    fn hazard(&self, days: f64) -> f64 {
        self.hazards(days).iter().sum()
    }

    /// The share of sound nodes the burn-in takes.
    fn sound_lost(&self) -> f64 {
        let years = f64::from(self.burn) / 365.0;
        -(-self.lambda() * years - (years / self.eta()).powf(WEAR_SHAPE)).exp_m1()
    }

    /// The share of nodes that pass the burn-in and fail in their first
    /// year after it.
    fn first_year(&self) -> f64 {
        let b = f64::from(self.burn);
        1.0 - self.survive(b + 365.0) / self.survive(b)
    }
}

fn tub_x(days: f64) -> f64 {
    50.0 + days.max(1.0).log10() * 340.0 / 3650_f64.log10()
}

fn tub_y(h: f64) -> f64 {
    let l = h.max(1e-3).log10().min(2.0);
    186.0 - (l + 3.0) * 160.0 / 5.0
}

impl Figure for Tub {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Failures per node-year, by age (both axes log)",
        );
        if self.burn >= 1 {
            let x = tub_x(f64::from(self.burn));
            svg.rect((50.0, 26.0, x - 50.0, 160.0), 0.0, "lf-soft");
        }
        svg.line((50.0, 26.0), (50.0, 186.0), "lf-rule");
        svg.line((50.0, 186.0), (390.0, 186.0), "lf-rule");
        for (e, label) in [
            (-3, "0.001"),
            (-2, "0.01"),
            (-1, "0.1"),
            (0, "1"),
            (1, "10"),
            (2, "100"),
        ] {
            svg.text(
                (44.0, tub_y(10_f64.powi(e)) + 4.0),
                "lf-small lf-end lf-muted",
                label,
            );
        }
        for (d, label) in [
            (1.0, "1 day"),
            (10.0, "10 days"),
            (100.0, "100 days"),
            (1000.0, "1 000 days"),
        ] {
            svg.text((tub_x(d), 200.0), "lf-small lf-mid lf-muted", label);
        }
        let curve = |part: Option<usize>| {
            let mut d = String::new();
            for i in 0..=70 {
                let days = 3650_f64.powf(f64::from(i) / 70.0);
                let h = match part {
                    Some(k) => self.hazards(days)[k],
                    None => self.hazard(days),
                };
                d.push_str(&format!(
                    "{}{} {}",
                    if i == 0 { "M" } else { " L" },
                    num(tub_x(days), 2),
                    num(tub_y(h), 2)
                ));
            }
            d
        };
        let parts = if self.weak > 0 { 0..3 } else { 1..3 };
        for k in parts {
            svg.path(&curve(Some(k)), "lf-none lf-line lf-dash lf-thin");
        }
        svg.path(&curve(None), "lf-none lf-accent-line");
        let lines = [
            "Accent: the fleet. Dashed: infant, random, wear-out.".to_owned(),
            format!(
                "Shaded: a burn-in of {} days; it removes {}% of infant failures.",
                self.burn,
                num(removed(f64::from(self.burn)) * 100.0, 2)
            ),
            format!(
                "It also takes {}% of the sound nodes.",
                num(self.sound_lost() * 100.0, 3)
            ),
            format!(
                "First year in production: {}% of nodes fail.",
                num(self.first_year() * 100.0, 2)
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((8.0, 226.0 + 20.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "weak",
                "weak nodes",
                (0.0, 20.0, 1.0),
                f64::from(self.weak),
                format!("{}%", self.weak),
            ),
            slider(
                "rate",
                "random failures",
                (0.5, 5.0, 0.5),
                f64::from(self.rate) / 2.0,
                format!("{}% a year", num(f64::from(self.rate) / 2.0, 1)),
            ),
            slider(
                "wear",
                "wear-out scale",
                (3.0, 10.0, 1.0),
                self.eta(),
                format!("{} years", self.wear),
            ),
            slider(
                "burn",
                "burn-in",
                (0.0, 60.0, 1.0),
                f64::from(self.burn),
                format!("{} days", self.burn),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("weak")
            && v.is_finite()
        {
            self.weak = v.round().clamp(0.0, 20.0) as u32;
        }
        if let Some(v) = action.set("rate")
            && v.is_finite()
        {
            self.rate = (v * 2.0).round().clamp(1.0, 10.0) as u32;
        }
        if let Some(v) = action.set("wear")
            && v.is_finite()
        {
            self.wear = v.round().clamp(3.0, 10.0) as u32;
        }
        if let Some(v) = action.set("burn")
            && v.is_finite()
        {
            self.burn = v.round().clamp(0.0, 60.0) as u32;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {}% weak nodes, random failures at {}% a year and wear-out at a scale of {} years, a burn-in of {} days removes {}% of the infant failures and takes {}% of the sound nodes; {}% of the nodes then fail in their first year in production.",
            self.weak,
            num(self.lambda() * 100.0, 1),
            self.wear,
            self.burn,
            num(removed(f64::from(self.burn)) * 100.0, 2),
            num(self.sound_lost() * 100.0, 3),
            num(self.first_year() * 100.0, 2)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "burnin" => flag(want, self.weak > 0 && self.burn == burnin_days()),
            _ => false,
        })
    }
}

// Telling a slow node from a dead one.

/// Minutes watched, nodes, and which node slows and which dies (indices).
const MINUTES: usize = 180;
const NODES: usize = 8;
const SLOW: usize = 6;
const DEAD: usize = 7;
/// Minute the slow node starts to slow, and the minute the other dies.
const ONSET: usize = 30;
const DIES: usize = 75;
/// The busy half hour, when every latency is [`BUSY_TIMES`] as long.
const BUSY: (usize, usize) = (100, 130);
const BUSY_TIMES: f64 = 5.0;
/// A healthy probe's latency, ms; the share of probes that are slow, and
/// how much slower.
const BASE_MS: f64 = 10.0;
const SPIKE_SHARE: f64 = 0.04;
const SPIKE_TIMES: f64 = 2.5;
/// How fast the slow node slows, ms a minute.
const DRIFT: f64 = 0.4;
/// The seed of the series.
const SEED: u64 = 20_261_210;
/// The probe's thresholds and the peer factors that can be picked.
const PROBES: [Option<f64>; 4] = [None, Some(20.0), Some(50.0), Some(100.0)];
const PEERS: [Option<f64>; 4] = [None, Some(1.5), Some(2.0), Some(3.0)];

type Minute = [Option<f64>; NODES];

/// Every node's probe latency each minute; `None` once a node is dead.
fn series() -> Vec<Minute> {
    let mut rng = Rng(SEED);
    let mut out = Vec::with_capacity(MINUTES);
    for t in 0..MINUTES {
        let fleet = if (BUSY.0..BUSY.1).contains(&t) {
            BUSY_TIMES
        } else {
            1.0
        };
        let mut row = [None; NODES];
        for (n, cell) in row.iter_mut().enumerate() {
            let u = rng.unit();
            let spike = rng.unit() < SPIKE_SHARE;
            let mut v = BASE_MS * (0.9 + 0.2 * u) * fleet;
            if spike {
                v *= SPIKE_TIMES;
            }
            if n == SLOW && t >= ONSET {
                v += DRIFT * (t - ONSET) as f64 * fleet;
            }
            *cell = if n == DEAD && t >= DIES {
                None
            } else {
                Some(v)
            };
        }
        out.push(row);
    }
    out
}

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    let m = xs.len();
    if m.is_multiple_of(2) {
        (xs[m / 2 - 1] + xs[m / 2]) / 2.0
    } else {
        xs[m / 2]
    }
}

/// The minute each node is first flagged: at once when its heartbeat stops,
/// else when the probe or the peer comparison has held for `hold` minutes.
fn first_alarms(
    lat: &[Minute],
    probe: Option<f64>,
    peer: Option<f64>,
    hold: u32,
) -> [Option<usize>; NODES] {
    let mut first = [None; NODES];
    let mut run = [0_u32; NODES];
    for (t, row) in lat.iter().enumerate() {
        let med = median(row.iter().flatten().copied().collect());
        for (n, cell) in row.iter().enumerate() {
            let alarm = match cell {
                None => true,
                Some(v) => {
                    let bad = probe.is_some_and(|p| *v > p) || peer.is_some_and(|f| *v > f * med);
                    run[n] = if bad { run[n] + 1 } else { 0 };
                    run[n] >= hold
                }
            };
            if alarm && first[n].is_none() {
                first[n] = Some(t);
            }
        }
    }
    first
}

/// What a detector set finds: minutes from the slowing to node 7's first
/// alarm, the healthy nodes it flags, minutes from the death to node 8's
/// (negative: flagged before).
#[derive(Clone, Debug, PartialEq)]
struct Found {
    slow: Option<i64>,
    healthy: usize,
    dead: Option<i64>,
}

fn minutes_from(t: usize, event: usize) -> i64 {
    t as i64 - event as i64
}

fn found(lat: &[Minute], probe: usize, peer: usize, hold: u32) -> Found {
    let first = first_alarms(lat, PROBES[probe], PEERS[peer], hold);
    Found {
        slow: first[SLOW].map(|t| minutes_from(t, ONSET)),
        healthy: first[..SLOW].iter().filter(|f| f.is_some()).count(),
        dead: first[DEAD].map(|t| minutes_from(t, DIES)),
    }
}

/// The goal: node 7 flagged within an hour of its slowing (not before),
/// no healthy node flagged.
fn caught(f: &Found) -> bool {
    f.healthy == 0 && f.slow.is_some_and(|m| (0..=60).contains(&m))
}

/// Eight nodes and three ways of watching them.
#[derive(Clone, Debug)]
struct Watch {
    probe: usize,
    peer: usize,
    hold: u32,
    lat: Vec<Minute>,
}

impl Watch {
    /// `probe` (0 off, 1 20 ms, 2 50 ms, 3 100 ms; 2), `peer` (0 off, 1
    /// 1.5×, 2 2×, 3 3×; 0), `hold` (1 to 10 minutes; 5).
    fn new(spec: &FigureSpec) -> Self {
        Self {
            probe: spec.whole("probe", 2).clamp(0, 3) as usize,
            peer: spec.whole("peer", 0).clamp(0, 3) as usize,
            hold: spec.whole("hold", 5).clamp(1, 10) as u32,
            lat: series(),
        }
    }

    fn found(&self) -> Found {
        found(&self.lat, self.probe, self.peer, self.hold)
    }
}

fn watch_x(t: f64) -> f64 {
    62.0 + t * 300.0 / MINUTES as f64
}

fn minutes(m: i64) -> String {
    if m.abs() == 1 {
        "1 minute".to_owned()
    } else {
        format!("{} minutes", m.abs())
    }
}

/// When node 7 is flagged, as read.
fn slow_when(m: Option<i64>) -> String {
    match m {
        Some(m) if m >= 0 => format!("{} after it starts to slow", minutes(m)),
        Some(m) => format!("{} before it starts to slow (a false alarm)", minutes(m)),
        None => "never".to_owned(),
    }
}

/// When node 8 is flagged, as read.
fn dead_when(m: Option<i64>) -> String {
    match m {
        Some(0) => "the minute it dies, by its heartbeat".to_owned(),
        Some(m) if m < 0 => format!("{} before it dies, by probe or peers", minutes(m)),
        Some(m) => format!("{} after it dies", minutes(m)),
        None => "never".to_owned(),
    }
}

impl Figure for Watch {
    fn size(&self) -> (u32, u32) {
        (400, 350)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let first = first_alarms(&self.lat, PROBES[self.probe], PEERS[self.peer], self.hold);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Probe latency of eight nodes (drawn up to 100 ms)",
        );
        svg.text((392.0, 14.0), "lf-tiny lf-end lf-muted", "alarm");
        let (bx0, bx1) = (watch_x(BUSY.0 as f64), watch_x(BUSY.1 as f64));
        svg.rect((bx0, 22.0, bx1 - bx0, 8.0 * 26.0), 0.0, "lf-soft");
        for (n, flagged) in first.iter().enumerate() {
            let top = 22.0 + 26.0 * n as f64;
            let bottom = top + 22.0;
            svg.text(
                (56.0, top + 15.0),
                "lf-small lf-end",
                &format!("node {}", n + 1),
            );
            svg.line((62.0, bottom), (362.0, bottom), "lf-rule");
            let mut d = String::new();
            let mut pen = false;
            for (t, row) in self.lat.iter().enumerate() {
                match row[n] {
                    Some(v) => {
                        let y = bottom - 20.0 * v.min(100.0) / 100.0;
                        d.push_str(&format!(
                            "{}{} {}",
                            if pen { " L" } else { " M" },
                            num(watch_x(t as f64), 2),
                            num(y, 2)
                        ));
                        pen = true;
                    }
                    None => pen = false,
                }
            }
            svg.path(d.trim_start(), "lf-none lf-line lf-thin");
            match *flagged {
                Some(t) => {
                    svg.rect(
                        (watch_x(t as f64) - 1.5, top, 3.0, 22.0),
                        1.0,
                        "lf-fill-bad",
                    );
                    svg.text(
                        (392.0, top + 15.0),
                        "lf-small lf-end lf-bad",
                        &format!("{t}"),
                    );
                }
                None => {
                    svg.text((392.0, top + 15.0), "lf-small lf-end lf-muted", "none");
                }
            }
        }
        for t in [0, 60, 120, 180] {
            svg.text(
                (watch_x(f64::from(t)), 248.0),
                "lf-small lf-mid lf-muted",
                &format!("{t} min"),
            );
        }
        let f = self.found();
        let lines = [
            "Node 7 slows from minute 30; node 8 dies at 75. Shaded: busy.".to_owned(),
            format!(
                "Probe: {}. Peers: {}. Hold: {} min. Heartbeat: on.",
                match PROBES[self.probe] {
                    Some(p) => format!("{} ms", num(p, 0)),
                    None => "off".to_owned(),
                },
                match PEERS[self.peer] {
                    Some(p) => format!("{}× median", num(p, 1)),
                    None => "off".to_owned(),
                },
                self.hold
            ),
            format!("Node 7 flagged: {}.", slow_when(f.slow)),
            format!("Node 8 flagged: {}.", dead_when(f.dead)),
            format!("Healthy nodes flagged: {} of 6.", f.healthy),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((8.0, 268.0 + 18.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "probe",
                "latency probe",
                &["off", "20 ms", "50 ms", "100 ms"],
                self.probe,
            ),
            pick(
                "peer",
                "peer comparison",
                &["off", "1.5×", "2×", "3×"],
                self.peer,
            ),
            slider(
                "hold",
                "must hold for",
                (1.0, 10.0, 1.0),
                f64::from(self.hold),
                format!("{} min", self.hold),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("probe") {
            self.probe = o.min(PROBES.len() - 1);
        }
        if let Some(o) = action.picked("peer") {
            self.peer = o.min(PEERS.len() - 1);
        }
        if let Some(v) = action.set("hold")
            && v.is_finite()
        {
            self.hold = v.round().clamp(1.0, 10.0) as u32;
        }
    }

    fn readout(&self) -> String {
        let f = self.found();
        format!(
            "With these detectors node 7 is flagged {}, {} of the 6 healthy nodes are flagged, and node 8 is flagged {}.",
            slow_when(f.slow),
            f.healthy,
            dead_when(f.dead)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gray" => flag(want, caught(&self.found())),
            _ => false,
        })
    }
}

// The lesson.

fn failure() -> Lesson {
    Lesson::new(
        "operations",
        "failure",
        "Failure: what breaks, how often, how to tell",
        45,
    )
    .summary("Compute how often a job on N nodes meets a failure and what it costs with and without checkpoints, read MTTF, MTBF, MTTR, availability and annualised rates as their publishers define them, tell a failure from an error, an interruption and a replacement in field studies, put a confidence interval on a rate from few events, recognise decreasing hazards, burn-in, censored data and correlated failures, and choose detectors that see a slow node as well as a dead one.")
    .text(
        r##"
*GPU health* ended with counts: 419 unexpected interruptions of Llama 3's training in a 54-day snapshot, and memory errors on Delta's GPUs. This lesson turns counts into rates, rates into the chance that your job meets one, and asks how much a rate is worth when it rests on a handful of events.

First the words, because the studies below count different things:

- a **failure**: a part stops doing its job (a node down, a drive dead);
- an **error**: a wrong bit or a fault detected, often corrected, after which the part may go on working (a correctable memory error);
- an **interruption**: a job stopped, whatever the cause, software included;
- a **replacement**: a part swapped by people who judged it bad by their own test.

A published number is a rate of the thing its authors counted, and of no other.

**MTTF**, mean time to failure, is the mean life of a part that is not repaired: a drive, a DIMM. **MTBF**, mean time between failures, is the mean working time between failures of something that is repaired and goes back into service: a node. **MTTR**, mean time to repair, is how long it is out each time. Over a long run a node is up for the share **availability = MTBF ÷ (MTBF + MTTR)** of the time. Vendors do not all use the words the same way (some count MTBF from one failure to the next, repair included), so read how a datasheet defines them.
"##,
    )
    .text(
        r##"
**Many nodes at once.** Take a node whose failures come at random at a constant rate λ = 1/M_node, the **exponential** model: the chance it survives t hours is e^(−t/M_node), whatever its age. A job on N such nodes survives only if every node does, and if they fail independently the chances multiply:

P(no failure in t) = e^(−t/M_node) × … × e^(−t/M_node) = e^(−Nt/M_node)

That is exponential again, with rate Nλ and mean M = M_node/N: the rule *Checkpoints and burst buffers* (*Storage systems*) used to size its checkpoint interval, which this lesson does not derive again. That lesson gave a node an MTBF of 5 years, 43 800 h (a model's number, not a measurement): 1 000 such nodes together have M = 43.8 h, and a 64-node job of 24 h meets a failure with probability 1 − e^(−64 × 24 ÷ 43 800) = 3.4% (the figure below moves in fives: 65 nodes give 3.50%).

Read backwards it turns a fleet's interval into a part's. Llama 3's 419 unexpected interruptions in 54 days are one every 54 × 24 ÷ 419 = 3.09 h. Charged to 16 384 GPUs that is 16 384 × 3.09 ≈ 50 700 h, 5.8 years, per GPU (my computation). Take it as a scale, not a GPU's MTBF: the paper says "up to 16K" GPUs, and only 268 of the 419 are in the rows it files under the GPU.
"##,
    )
    .figure(
        fig("fail-mtbf"),
        "A job on N nodes that fail independently, each exponentially with the node MTBF you set (the model's: no age is riskier than another). The curve is the chance the job has met no failure yet, against hours; the dashed line is your job's length. The bars are the expected wall time to finish its work. Restarting from zero after each failure: M(e^(T/M) − 1), with restarts free. With checkpoints: one every Young interval √(2δM) with δ = 5 minutes (the model's), timed by Daly's expected-time formula from *Checkpoints and burst buffers* with the restart time left out (the model's simplification); a job shorter than the interval writes one checkpoint, at its end.",
    )
    .goal(
        "half",
        "Keep the node MTBF at 5 years and the job at 24 hours. Find the **smallest** node count, on the slider's steps of 5, at which the job meets a failure more often than not.",
        fig("fail-mtbf"),
        "half=1",
        "1 265 nodes: 1 − e^(−1 265 × 24 ÷ 43 800) = 50.0002%; at 1 260 it is 49.86%. Solve e^(−Nt/M_node) = ½: N = ln 2 × 43 800 ÷ 24 = 1 264.99. A 512-node day-long job, a modest training run, meets a failure 24.5% of the time (in the figure's fives, 510 nodes give 24.38%).
\nThe tempting 1 825 sets the expected number of failures, Nt/M_node, to one. But one failure expected is a 1 − 1/e = 63% chance of at least one, not 50%: some runs meet two or three, and they pull the mean up while the chance of none stays at 37%.",
    )
    .hint("Watch the percentage under the curve while you slide the nodes up past a thousand.")
    .goal(
        "double",
        "On 1 000 nodes at a node MTBF of 5 years, find the **shortest** job, in whole hours, whose expected wall time when it restarts from zero is at least twice its work.",
        fig("fail-mtbf"),
        "double=1",
        "56 hours. The job's M is 43.8 h, and M(e^(T/M) − 1) is 113.50 h at 56 h, against 109.95 h at 55 h, just under twice. The formula is a standard result, derived here (each attempt is cut short by a failure with probability 1 − e^(−T/M), and the time lost to a cut attempt is its length up to the failure); the lesson's tests check it against 20 000 seeded runs. It grows as e^(T/M): a job longer than M does not take a little longer, it takes exponentially longer. With checkpoints every 162 minutes, Young's interval for δ = 5 min and M = 43.8 h, the same 56 hours of work take 59.60 h.
\nThe tempting 43.8 h reasons that a job as long as M loses about one run of itself. At T = M the expected wall time is M(e − 1) = 1.72 M: bad, but not yet double.",
    )
    .hint("Set 1 000 nodes, then raise the job length until the first bar is twice the work.")
    .text(
        r##"
**Repair and availability.** In Schroeder and Gibson's study of Los Alamos (below), "The mean repair time across all failures (independent of root cause) is close to 6 hours" (§6, Table 2); from one system to another the mean "varies from less than an hour to more than a day", and repair times "are well modeled by a lognormal distribution" (the abstract). Most repairs are short and a few very long: the median was "about 10 times lower than the mean" for software failures and "4 times lower" for hardware ones.

A node with an MTBF of 43 800 h and an MTTR of 6 h is up 43 800 ÷ 43 806 = 99.986% of the time. That says how much of the fleet is up, not whether your job survives: the 64-node job above still meets a failure 3.4% of the time (3.50% for the figure's 65), and the failure stops the job however fast the node returns. What MTTR does set is how many nodes are out at once, and so how many spares a site keeps: on average N × MTTR ÷ (MTBF + MTTR).
"##,
    )
    .about(
        "down",
        "A cluster's 1 000 nodes have a node MTBF of 43 800 h. A failed node waits for a part and is out for 72 h on average. How many nodes are out at any moment, on average?",
        1000.0 * 72.0 / (43_800.0 + 72.0),
        0.02,
        "nodes",
        "About 1.64. Each node is out 72 ÷ (43 800 + 72) = 0.164% of the time (an availability of 99.836%), and 1 000 × 0.00164 = 1.64. The site fails a node every 43.8 h and each stays out 72 h, so one or two are always waiting.
\nThe tempting 8.2 divides by a year instead of by the MTBF, 1 000 × 72 ÷ 8 760, as if every node failed once a year. The tempting 0.14 uses Los Alamos's 6 hours, which is a repair done on site, not a wait for a part.",
    )
    .hint("The share of time a node is out is MTTR ÷ (MTBF + MTTR).")
    .text(
        r##"
**What the field studies counted**, each with its system, years and unit:

- **Los Alamos, every failure.** Schroeder and Gibson, "A large-scale study of failures in high-performance computing systems" (DSN 2006): 22 systems "in production use at LANL between 1996 and November 2005", 4 750 nodes and 24 101 processors, "23000 failures". The database holds "a record for every failure that occurred in LANL's HPC systems since June 1996 and that required intervention of a system administrator", hardware or not. Per system "from only 17 failures per year for system 2, to an average of 1159 failures per year for system 7" (§5.1, Figure 2); per processor much closer, "indicating that failure rates are not growing significantly faster than linearly with system size". Hardware was "the single largest component, with the actual percentage ranging from 30% to more than 60%", software "from 5% to 24%", and in most systems the cause "remained undetermined for 20–30% of the failures" (§4).
- **Disks, replacements.** Schroeder and Gibson, "Disk failures in the real world" (FAST 2007): seven data sets from HPC sites and internet services, "more than 100,000 drives", "primarily of hardware replacement logs". So it reports an **annual replacement rate**, ARR, "to reflect the fact that, strictly speaking, disk replacements that are reported in the customer logs do not necessarily equal disk failures" (§2.2); "a disk vendor has reported that for 43% of all disks returned by customers they find no problem". Datasheet MTTFs of "1,000,000 hours to 1,500,000 hours, corresponding to AFRs of 0.58% to 0.88%" met "observed ARRs" ranging "from 0.5% to as high as 13.5%", 3.01% on average weighted by drives (§4.1, Figure 1).
- **Disks at Google.** Pinheiro, Weber and Barroso, "Failure Trends in a Large Disk Drive Population" (FAST 2007): "a drive is considered to have failed if it was replaced as part of a repairs procedure". Its AFRs ran "from 1.7%, for drives that were in their first year of operation, to over 8.6%, observed in the 3-year old population" (§3.1, Figure 2). Of the older groups the authors write: "The higher baseline AFR for 3 and 4 year old drives is more strongly influenced by the underlying reliability of the particular models in that vintage than by disk drive aging effects".
- **Backblaze** (*RAID and erasure coding*): 1.73% for the second quarter of 2026 and 1.41% in its lifetime table (drive models with more than 500 drives and more than 100 000 lifetime drive days), as failures per drive-year.
"##,
    )
    .text(
        r##"
**Memory, flash and GPUs**, where the unit is often an error:

- **DRAM at Google.** Schroeder, Pinheiro and Weber, "DRAM Errors in the Wild" (SIGMETRICS 2009), "a large fleet of commodity servers over a period of 2.5 years": per year, 32.2% of machines and 8.2% of DIMMs saw a correctable error, 1.29% of machines and 0.22% of DIMMs an uncorrectable one (Table 1). Errors were "dominated by hard errors, rather than soft errors", and "20% of the machines with errors make up more than 90% of all observed errors for that platform" (§3.1). A correctable error is not a failure; an uncorrectable one stops the machine, and there "a single uncorrectable error is considered serious enough to replace the dual in-line memory module (DIMM) that caused it".
- **DRAM at Facebook.** Meza, Wu, Kumar and Mutlu (DSN 2015), the whole fleet over fourteen months: "memory errors follow a power-law, specifically, a Pareto distribution with decreasing hazard rate, with average error rate exceeding median error rate by around 55×" (the abstract): a distribution of errors across servers, not over time.
- **Flash at Facebook.** Meza and others (SIGMETRICS 2015) call an SSD failed when it reports an error it could not correct itself (the host corrected it): "between 4.2% and 34.1% of the SSDs in the platforms we examine" did (§3.2), counting SSDs that had reported at least one such error in their service so far: a share, not a yearly rate. Google's flash study (Schroeder, Lagisetty and Merchant, FAST 2016) could not be read here, so it gives no number.
- **GPUs on Titan** (Oak Ridge, 18 688 GPUs). Tiwari and others (HPCA 2015) counted GPU errors that crash an application, February 2013 to August 2014: "typically occurring once in two days on an average", where the card's vendor MTBF predicted "more than two failures per day"; in production the mean time to application interruption from all failure events was "more than 40 hours", against "the estimated MTBF of the whole system (11.7 hours) using the vendor specified MTBF for the GPU card". They point to "rigorous stress tests and high-standard acceptance tests". Later, in ORNL's summary of Ostrouchov and others (SC20; the paper could not be opened here): "Starting in 2016, GPGPUs started failing due to silver sulfide corrosion of a resistor on the GPGPU boards", with "strong correlations between GPGPU failures and heat dissipation, explainable by cooling air transport".

European operators publish little. CINECA's Hardware Utilization page (read on 10 December 2026 at hpc-dev.cineca.it; the same page at www.hpc.cineca.it refused the request): "Here we show the availability of compute nodes of each system. A system may not be available because of issues but also during its periodic maintenance needed to keep it up to date and in good shape. The overall availability in 2025 on average has been of 95%." That is an availability, not a failure rate, and scheduled maintenance is inside it: the page does not split the downtime into failures and maintenance, so no MTBF or MTTR can be read back from it with the formula above. CSCS's 2022 annual report gives neither, and the service level agreement LUMI's site links to could not be fetched.
"##,
    )
    .about(
        "afr",
        "A datasheet gives a drive an MTTF of 1 500 000 hours, powered on all year. What annualised failure rate does that imply, in percent?",
        8760.0 / 1.5e6 * 100.0,
        0.005,
        "%",
        "0.584%: a powered-on year is 8 760 hours, and at one failure per 1 500 000 drive-hours a drive-year holds 8 760 ÷ 1 500 000 = 0.00584 failures. FAST 2007's 0.58% for the same MTTF is this number. Strictly, the chance one drive fails within the year is 1 − e^(−0.00584) = 0.582%; at rates this small the two agree.
\nThe tempting reading divides the other way, 1 500 000 ÷ 8 760 = 171 years, and concludes a drive lasts 171 years. An MTTF is a rate over a population in its rated service life, a few years, not a life expectancy: 1 000 such drives should lose about 6 a year while they are young enough for the rating to apply.",
    )
    .hint("Hours in a year over the MTTF.")
    .choice(
        "datasheet",
        "Your storage cluster has 2 000 drives whose datasheet gives an MTTF of 1 200 000 hours. Last year you replaced 60 of them. What do you conclude?",
        &[
            "Nothing alarming yet: 60 of 2 000 is an ARR of 3.0%, about 4 times the datasheet's 0.73%, a gap the field studies found typical; and a replacement is not the vendor's failure",
            "A bad batch: 60 replacements against the 15 the datasheet predicts means the drives are defective, so return them",
            "The datasheet promises each drive 137 years, so 60 replacements in a year must be a fault in the enclosures",
            "The vendor misstated its MTTF fourfold, so its rated MTTF should be divided by 4 for every future purchase",
        ],
        0,
        "The datasheet's AFR is 8 760 ÷ 1 200 000 = 0.73%, 14.6 drives a year from 2 000; you saw 60, an ARR of 3.0%. FAST 2007 found the same gap everywhere (3.01% weighted average against datasheets of 0.58% to 0.88%), and named reasons: your test for \"bad\" is not the vendor's, and a vendor found nothing wrong with 43% of the disks returned to it. 60 against 14.6 is far too many to be chance, so the datasheet does not predict your fleet; it does not follow that these drives are worse than others.
\nA bad batch shows itself differently: replacements bunched in time and in one model, as in FAST 2007's HPC3, whose 11 000 SATA drives were all replaced over media errors (and, the paper notes, \"not recorded as failures\"). 137 years is an MTTF read as a life. And the gap is not a fixed factor: FAST 2007's ARRs ran from 0.5% to 13.5%.",
    )
    .text(
        r##"
**Hazard.** The **hazard rate** h(t) is the rate of failure at time t among those that have lasted until t: h = f ÷ (1 − F), with f the density and F the distribution (FAST 2007 writes it so, §2.4). The exponential's is constant: a part's past tells you nothing about its next hour. The **Weibull** distribution has survival e^(−(t/η)^k): its hazard (k/η)(t/η)^(k−1) falls with time for a shape k below 1, is constant at k = 1 (the exponential), and rises above 1; its mean is ηΓ(1 + 1/k).

Keep two things apart. The **lifetime** of one part runs from its start to its failure; the **time between failures** of something repaired (a node, a whole system) runs from one failure to the next, and its parts may be new or old. The studies fit Weibulls to the time between failures:

- Los Alamos, one node, node 22 of system 20, in 2000 to 2005: "a Weibull distribution with shape parameter 0.7, indicating that the hazard rate function is decreasing" (DSN 2006, §5.3, Figure 6). This is the only per-node fit here.
- The whole of system 20, a failure on any of its nodes: "Weibull shape parameter of 0.78" (the same section).
- Disk replacements anywhere in the cluster HPC1: shapes 0.71 to 0.76 (FAST 2007, §5.3). Right after a replacement "the expected time until the next disk replacement becomes necessary was around 4 days"; after ten days without one, it "had grown from initially 4 to 10 days".
- GPU failures anywhere on Titan: "the shape parameter (k) for the Weibull distribution is less than 1 for each type of failure" (Tiwari and others, Figure 8).

A shape below 1 means failures come in bunches. For one node, its next failure is likeliest soon after its last; for a whole system, only that the next failure *somewhere* comes soon. FAST 2007 warns against reading the second as a part's life: "here we look at the distribution of the time between disk replacements in a cluster, not disk lifetime distributions (i.e. how long did a drive live until it was replaced)".
"##,
    )
    .figure(
        fig("fail-weibull"),
        "Times between one node's failures, 4 000 of each, from an exponential and from a Weibull with the same mean of 720 hours (30 days, the model's) and the shape you set, drawn from one seeded generator: the same uniform number gives both gaps, so a short exponential gap is a short Weibull gap. The curves are the chance that the next failure comes within a time, on a log scale from 6 minutes to about 11 years: solid from the samples, dashed from the formula. The red line is the window you pick. New draw takes the next seed.",
    )
    .goal(
        "twice",
        "Pick the one-hour window. Find the **largest** shape at which a failure within an hour of the last is at least twice as likely as the exponential of the same mean says.",
        fig("fail-weibull"),
        "twice=1",
        "0.90: within an hour the Weibull gives 0.28% against the exponential's 0.139%, 2.02 times as likely; at 0.95 only 1.42 times. At Los Alamos's 0.7 it is 1.17% against 0.139%, 8.4 times. So a node that has just failed is drained and tested, not handed straight back to the queue: with a per-node shape like LANL's 0.7 for node 22, the hour after a node's failure is its riskiest; the cluster-wide shapes (HPC1, Titan) say only that the next failure somewhere comes soon. Another finding points the same way: in the DRAM study 20% of the machines with errors made more than 90% of them, and on Titan \"six GPU cards are responsible for 25% of all DBE errors\" (Tiwari and others): a fleet mixes a few bad parts with many good ones, and a part that just failed is likelier one of the bad. (That the two lead to the same practice is my reading; the studies do not separate them.)
\nThe tempting 0.7 is the shape Los Alamos found for node 22, not where the factor of 2 lies. At 1.0 the factor is exactly 1: that is the exponential itself. The sampled shares in the figure scatter around the formula's by the luck of 4 000 draws; press New draw to see how much.",
    )
    .hint("Choose 1 hour, then lower the shape from 1 in steps and watch the factor in the readout.")
    .text(
        r##"
**The bathtub.** The textbook lifetime of a part adds three hazards: *infant mortality*, falling, from parts made with a defect; a constant *random* hazard; and *wear-out*, rising. Plotted, the sum is a bathtub. The cure for the first is **burn-in**: run new parts hard before they take work, so the weak ones fail on your bench (the next course's "Firmware and burn-in" runs one). What the field found is less tidy:

- Disks: "Contrary to common and proposed models, hard drive replacement rates do not enter steady state after the first year of operation. Instead replacement rates seem to steadily increase over time", and "Early onset of wear-out seems to have a much stronger impact on lifecycle replacement rates than infant mortality" (FAST 2007, Observations 5 and 6). Google's drives did show a raised rate in their first three months (Pinheiro and others, §3.1).
- Flash at Facebook: the failure rate against data written "does not follow the conventional bathtub curve"; it rises, falls, then rises again (§4.1).
- Whole systems at Los Alamos, a repaired system's failures per month by its age (not a part's lifetime): mostly "high initially, and then drop significantly during the first months", but some systems (types D and G, G the first NUMA clusters at LANL) rose for "nearly 20 months" before they fell (DSN 2006, §5.2, Figure 4).
- Titan's GPUs: acceptance tests before production, and a failure rate far under the vendor's estimate; then, from 2016, failures from silver sulfide corrosion of a resistor (ORNL's summary): a failure mode that arrived years into service, which no vendor estimate had in it.
"##,
    )
    .figure(
        fig("fail-bathtub"),
        "A fleet of new nodes, every number the model's: the share of weak nodes you set, each failing from its defect after an exponential time of mean 10 days; every node, weak or not, also fails at the constant random rate you set and wears out as a Weibull of shape 4 and the scale you set. Both axes are logarithmic: age in days, and the fleet's hazard in failures per node-year (accent), with its three parts (dashed). The shaded band is the burn-in, during which failures happen on the bench, not in production. The infant failures it removes are the weak nodes' defects that come within it, 1 − e^(−b ÷ 10 days).",
    )
    .goal(
        "burnin",
        "Find the **shortest** burn-in, in whole days, that removes at least 90% of the infant failures.",
        fig("fail-bathtub"),
        "burnin=1",
        "24 days removes 90.93%; 23 days 89.97%. Solve 1 − e^(−b/10) = 0.9: b = 10 × ln 10 = 23.03 days, so 24 whole days. It depends on no other slider: in the model, the share of the weak nodes' defects that show within b days is set by their own mean alone. The other sliders set the price and the gain. At the starting settings the 24 days also take 0.131% of the sound nodes, and the share of nodes that fail in their first year in production falls from 6.95% to 2.54%.
\nNotice that the fleet's hazard falls through the first weeks although every weak node's own hazard is constant: a falling hazard by age can come from a mix of weak and strong parts; so can a falling hazard of the times between failures, when a few bad parts fail again and again (the DRAM and Titan findings above). The model shows the first is possible, not that it is so. The tempting 10 days, the weak nodes' mean, removes only 63%.",
    )
    .hint("The infant failures removed are shown under the plot; raise the burn-in a day at a time.")
    .text(
        r##"
**How sure is a rate?** Failures at a constant rate λ over an exposure T (node-years, drive-days) make the count k a Poisson variable with mean λT, and the estimate is k ÷ T. With few events it is loose. The exact 95% interval inverts the Poisson distribution: its upper end is the λT at which k or fewer events would happen only 2.5% of the time, its lower end the λT at which k or more would. For k = 3 the lesson's code finds 0.619 and 8.77 events: a fleet of 20 nodes with 3 failures in a year has a rate of 0.15 per node-year, and anything from 0.031 to 0.44 fits. The normal approximation k ± 1.96√k gives −0.39 to 6.39 there, below zero; it needs tens of events. Llama 3's 419 interruptions are enough, ±9.6%; its 6 silent data corruptions in 54 days (lesson 4's table) give an exact 2.20 to 13.06, a factor of six.

With **no** events, the 95% upper bound is the λT at which zero events happen 5% of the time: e^(−λT) = 0.05, so λT = ln 20 ≈ 3.00. This is the **rule of three**: after an exposure T with no failure, λ < 3/T at 95% confidence, one-sided. The k = 3 interval above is two-sided: its upper end alone is a 97.5% bound, and the two-sided analogue at k = 0 would be ln 40 = 3.69. All of this is standard statistics, derived here; the numbers come from the lesson's own code.
"##,
    )
    .about(
        "zero",
        "A new GPU node type has run for 40 node-years in your fleet without one failure. At 95% confidence, its MTBF is at least how many years?",
        40.0 / 20_f64.ln(),
        0.05,
        "years",
        "About 13.3 years. Zero events in 40 node-years bound the rate at λ < ln 20 ÷ 40 = 0.0749 per node-year, so the MTBF is above 40 ÷ 2.996 = 13.35 years (40 ÷ 3 = 13.33 by the rule of three).
\nThe tempting 40 years is right only at 63% confidence: if the MTBF were exactly 40 years, 40 node-years would pass without a failure e^(−1) = 37% of the time. And \"no failures, so it never fails\" forgets that a short exposure cannot show a rare event.",
    )
    .hint("Set e^(−T/MTBF) = 0.05 and solve for the MTBF.")
    .text(
        r##"
**Censoring and survivors.** Fleet data rarely shows every life from start to end. A drive still running when the study ends is **censored**: you know only that it lived at least that long. Averaging the lives of the parts that failed throws away the time of all the others. For a constant rate, divide the failures by the total time every unit was watched, failed or not: failures per drive-year. Backblaze's tables give drive days and failures; 1 498 failures ÷ (31 553 350 drive days ÷ 365) = 1.73%, its quarterly rate (my computation: the page gives the columns, not the formula). FAST 2007 says only that "For some systems the number of drives changed during the data collection period, and we account for that in our analysis"; Google left out drives "replaced due to an upgrade" and dated a failure at the replacement, which "can sometimes be a few days after the observed failure event".

**Survivorship** is the other trap: an old population is what is left of a bigger one. Google's drives older than a year failed at most moderately more under high load than under low, and in the three-year group the other way round. "One possible explanation for this behavior is the survival of the fittest theory": it is possible, they write, that the failure modes tied to high utilisation strike early, and "If that is the case, the drives that survive the infant mortality phase are the least susceptible to that failure mode" (Pinheiro and others, Figure 3). A rate measured on survivors describes survivors.
"##,
    )
    .choice(
        "survivor",
        "Of 200 nodes watched for two years, 12 failed and were retired, on average 9 months in; the other 188 are still running. A colleague reports an MTBF of 9 months. What is the better estimate?",
        &[
            "About 32 years: 12 failures in 188 × 2 + 12 × 0.75 = 385 node-years; the 188 survivors are censored and their time counts",
            "9 months: only the nodes that failed say anything about when nodes fail",
            "About 12.5 years: the 9 months scaled by 200 ÷ 12 nodes",
            "About 33 years: 400 node-years ÷ 12, since 200 nodes were watched for two years",
        ],
        0,
        "385 ÷ 12 = 32.1 years. Every node-year watched counts, the 376 of the survivors and the 9 of the nodes that failed, and only the 12 failures go on top. 9 months is the mean of the failed nodes' lives: by construction it can never exceed the two years watched, whatever the true MTBF. With only 12 failures the exact 95% interval for the count, 6.20 to 20.96, puts the MTBF between 18.4 and 62 years. (Nodes retired rather than repaired make this strictly an MTTF; under a constant rate the number is the same.)
\nThe 400 node-years of the last option count the retired nodes' time after they were gone, 15 node-years that nobody watched; with nodes repaired and returned it would be right. Scaling 9 months by 200 ÷ 12 has no meaning at all.",
    )
    .text(
        r##"
**When independence fails.** M = M_node ÷ N assumed the nodes fail independently. They do not when a cause is shared. In system 20 at Los Alamos in its early years "an exceptionally large number (> 30%) of inter-arrival times are zero, indicating a simultaneous failure of two or more nodes" (DSN 2006, §5.3); in HPC1 "The correlation coefficient between consecutive weeks is 0.72" for disk replacements, and a week after a bad week saw on average 9 times as many as a week after a quiet one (FAST 2007, §5.2). The shared causes are the ones a site builds: a rack's power (in the next course's *Power: from the grid to the rail*, losing feed A overloads feed B and the rack goes dark), a switch, a cooling loop, a firmware batch, a configuration rolled out too fast (*Images and configuration as code* rolled changes in batches with `serial` and `max_fail_percentage` for exactly this). My reading of what follows: a job's failures arrive in bunches rather than as a Poisson stream, so a restarted job is likelier to be hit again soon; and redundancy that shares a cause is weaker than *RAID and erasure coding*'s arithmetic, which multiplied independent chances, makes it look.

**How to tell.** A failure nobody sees is not handled. A **heartbeat** says a process is alive (slurmd answering within `SlurmdTimeout`, in *Slurm from the inside*); a **probe** does what a user does and times it; a **comparison with peers** asks whether a node is slower than nodes doing the same work, as *GPU health* compared a GPU's clock with its peers'. Huang and others, "Gray Failure: The Achilles' Heel of Cloud-Scale Systems" (HotOS 2017, from Azure), name **gray failure**: "component failures whose manifestations are fairly subtle and thus defy quick and definitive detection", such as "severe performance degradation, random packet loss, flaky I/O". Its mark is **differential observability**: "if a system's request-handling module is stuck but its heartbeat module is not, then an error-handling module relying on heartbeats will perceive the system as healthy while a client seeking service will perceive it as failed." One approach they propose: "One feasible approach is for a system to measure metrics that approximate the observations of its apps", for example probes "to measure server-to-server latency and reachability".
"##,
    )
    .figure(
        fig("fail-gray"),
        "Eight nodes answering a probe once a minute for three hours, as a model with every number the model's, drawn from a seeded generator: about 10 ms when healthy, with 4% of probes 2.5 times slower; from minute 100 to 130 the whole cluster is busy and every latency is 5 times as long. Node 7 starts to slow at minute 30, by 0.4 ms more each minute (5 times that while busy); node 8 dies at minute 75 and its heartbeat stops. The heartbeat, always on, flags a node the minute its heartbeat stops. The probe flags a latency above the threshold you pick; the peer comparison flags one above the factor you pick times the median of the nodes that answer. An alarm needs a run of bad minutes, by either detector, as long as the hold you set. Each row is a node's latency; the red mark and the number at the right are its first alarm, in minutes.",
    )
    .goal(
        "gray",
        "Choose detectors that flag node 7 within an hour of when it starts to slow and never flag any of the six healthy nodes.",
        fig("fail-gray").set("probe", 2).set("hold", 5),
        "gray=1",
        "For example the peer comparison at 1.5× with a hold of 3 minutes, the probe off: node 7 is flagged 19 minutes after it starts to slow. The same comparison with a 100 ms probe ties it, and only one setting is faster (below). Of the 160 settings, 65 meet the goal, and every one uses the peer comparison. The probe alone never does: at 20 ms it flags all six healthy nodes at every hold (at a hold of 1, most of them on a single slow probe long before the busy half hour); at 50 ms and 100 ms it either flags healthy nodes there (with holds up to 5 and 2 minutes) or first sees node 7 when the busy period multiplies its latency, 72 minutes or more after it began to slow. A 20 ms probe spoils every set it is in. With the probe off, 1.5× and 2× need a hold of at least 3 minutes (at least 6 beside a 50 ms probe): shorter, one slow probe of a healthy node, or two in a row, trips it. At 3× a hold of 1 minute passes too, by catching one slow probe of node 7 ten minutes in: luck, not design.
\nThe heartbeat flags node 8 the minute it dies and never flags node 7, whose heartbeat goes on: the differential observability of Huang and others. The busy half hour is why the comparison is with peers: when everything slows, no node is slow next to the others.",
    )
    .hint("Turn the probe off, switch on the peer comparison, and find the shortest hold that flags no healthy node.")
    .text(
        "**What you can do now**

- Compute a job's MTBF from its nodes', the chance a job meets a failure, and its expected wall time with and without checkpoints.
- Turn an MTTF into an annualised rate, an MTTR into nodes out at once, and a fleet's interval into a rough per-part scale.
- Say what a published rate counted (a failure, an error, an interruption, a replacement), on which system and years, and compare only like with like.
- Put an exact interval on a rate from a few events, and a bound on one from none.
- Read a Weibull shape under 1 as failures in bunches, choose a burn-in, and spot censoring and survivors in fleet data.
- Watch a cluster with a heartbeat for the dead and a comparison with peers for the slow.

Next: changing a cluster while it works.",
    )
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{LN_2, LN_10};

    use learn_types::{Answer as Asked, Step as Stage};

    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("operations.failure.{key}");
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
                Stage::Text { body } | Stage::Do { body } => body.as_str(),
                Stage::Figure { caption, .. } => caption.as_str(),
                Stage::Question(q) => q.explain.as_str(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn near(x: f64, want: f64, tol: f64) -> bool {
        (x - want).abs() <= tol
    }

    /// The chance of k or fewer events at mean `lam`.
    fn poisson_cdf(k: u32, lam: f64) -> f64 {
        let mut term = (-lam).exp();
        let mut sum = term;
        for i in 1..=k {
            term *= lam / f64::from(i);
            sum += term;
        }
        sum
    }

    /// The exact 95% interval for a Poisson count `k`, by bisection.
    fn exact(k: u32) -> (f64, f64) {
        let solve = |holds: &dyn Fn(f64) -> bool| {
            let (mut lo, mut hi) = (0.0, 200.0);
            for _ in 0..200 {
                let mid = (lo + hi) / 2.0;
                if holds(mid) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            (lo + hi) / 2.0
        };
        let upper = solve(&|l| poisson_cdf(k, l) <= 0.025);
        let lower = if k == 0 {
            0.0
        } else {
            solve(&|l| 1.0 - poisson_cdf(k - 1, l) >= 0.025)
        };
        (lower, upper)
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = failure();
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
        assert_eq!(numbers, 3);
        let mut run = 0;
        for (i, step) in steps.iter().enumerate() {
            if matches!(step, Stage::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three text steps in a row at {i}");
            } else {
                run = 0;
            }
            if matches!(step, Stage::Figure { .. }) {
                assert!(
                    matches!(steps.get(i + 1), Some(Stage::Question(_))),
                    "the figure at {i} is not followed by a question"
                );
            }
        }
        let figures: Vec<_> = steps
            .iter()
            .filter_map(|s| match s {
                Stage::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["fail-mtbf", "fail-weibull", "fail-bathtub", "fail-gray"]
        );
        let Some(Stage::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: changing a cluster while it works."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        let all = texts(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
    }

    #[test]
    fn the_arithmetic_of_many_nodes_holds() {
        let m = system_mtbf(5.0 * YEAR_H, 1000.0);
        assert!(near(m, 43.8, 1e-9));
        let p64 = p_fail(system_mtbf(43_800.0, 64.0), 24.0);
        assert!(near(p64 * 100.0, 3.4, 0.05), "{p64}");
        assert!(near(
            p_fail(system_mtbf(43_800.0, 512.0), 24.0) * 100.0,
            24.5,
            0.05
        ));
        // Llama 3: one interruption every 3.09 h; 16 384 GPUs give 50 700 h.
        let gap = 54.0 * 24.0 / 419.0;
        assert!(near(gap, 3.09, 0.005));
        assert!(near(16_384.0 * gap, 50_700.0, 50.0));
        assert!(near(16_384.0 * gap / YEAR_H, 5.8, 0.05));
        assert_eq!(148 + 72 + 19 + 17 + 6 + 6, 268);
        // The half goal: 1 265 nodes, ln 2 × 43 800 / 24 = 1 264.99.
        assert_eq!(half_nodes(5.0, 24.0), 1265);
        let at = |n: f64| p_fail(system_mtbf(43_800.0, n), 24.0) * 100.0;
        assert!(at(1265.0) > 50.0 && near(at(1265.0), 50.0002, 0.0001));
        assert!(near(at(1260.0), 49.86, 0.005));
        assert!(near(LN_2 * 43_800.0 / 24.0, 1264.99, 0.005));
        assert!(near(43_800.0 / 24.0, 1825.0, 1e-9));
        assert!(near((1.0 - (-1.0_f64).exp()) * 100.0, 63.0, 0.5));
        // The double goal: 56 h on 1 000 nodes.
        assert_eq!(double_hours(5.0, 1000), 56);
        assert!(near(wall_restart(43.8, 56.0), 113.50, 0.005));
        assert!(near(wall_restart(43.8, 55.0), 109.95, 0.005));
        assert!(wall_restart(43.8, 55.0) < 110.0);
        assert!(near(young(DELTA_H, 43.8) * 60.0, 162.0, 0.5));
        assert!(near(wall_checkpointed(43.8, 56.0), 59.60, 0.005));
        assert!(near(wall_restart(43.8, 43.8) / 43.8, 1.72, 0.005));
        // Availability and nodes out.
        assert!(near(43_800.0 / 43_806.0 * 100.0, 99.986, 0.0005));
        let (v, t) = asked(&failure(), "down");
        assert!(near(v, 1.64, 0.005) && t > 0.0);
        assert!(near(72.0 / 43_872.0 * 100.0, 0.164, 0.0005));
        assert!(near(1000.0 * 72.0 / 8760.0, 8.2, 0.05));
        assert!(near(1000.0 * 6.0 / 43_806.0, 0.14, 0.005));
    }

    #[test]
    fn restarting_from_zero_costs_what_the_formula_says() {
        // 20 000 seeded jobs of 24 h on M = 43.8 h, restarting from zero.
        let (m, t) = (43.8, 24.0);
        let mut rng = Rng(7);
        let runs = 20_000;
        let mut walls = Vec::with_capacity(runs);
        for _ in 0..runs {
            let mut wall = 0.0;
            loop {
                let f = -m * (1.0 - rng.unit()).ln();
                if f >= t {
                    wall += t;
                    break;
                }
                wall += f;
            }
            walls.push(wall);
        }
        let mean_wall = mean(&walls);
        let sd = (walls.iter().map(|w| (w - mean_wall).powi(2)).sum::<f64>() / (runs as f64 - 1.0))
            .sqrt();
        let want = wall_restart(m, t);
        assert!(near(want, 31.96, 0.005));
        assert!(
            (mean_wall - want).abs() <= 4.0 * sd / (runs as f64).sqrt(),
            "{mean_wall} against {want}"
        );
    }

    #[test]
    fn the_mtbf_figure_reaches_its_goals() {
        let lesson = failure();
        let (mut f, g) = goal(&lesson, "half");
        assert!(!f.reached(&g));
        f.act(&set("nodes", 1260.0));
        assert!(!f.reached(&g));
        f.act(&set("nodes", 1270.0));
        assert!(
            !f.reached(&g),
            "1 270 fails more often, but is not the smallest"
        );
        f.act(&set("nodes", 1265.0));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&set("years", 6.0));
        assert!(!f.reached(&g));
        let (mut f, g) = goal(&lesson, "double");
        assert!(!f.reached(&g));
        f.act(&set("nodes", 1000.0));
        f.act(&set("hours", 55.0));
        assert!(!f.reached(&g));
        f.act(&set("hours", 56.0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("113.5 h"));
        assert!(f.readout().contains("59.6 h"));
    }

    #[test]
    fn rates_from_datasheets_and_tables() {
        let lesson = failure();
        let (v, _) = asked(&lesson, "afr");
        assert!(near(v, 0.584, 1e-9));
        assert!(near(-(-0.00584_f64).exp_m1() * 100.0, 0.582, 0.0005));
        assert!(near(1.5e6 / 8760.0, 171.0, 0.5));
        assert!(near(8760.0 / 1.0e6 * 100.0, 0.88, 0.005));
        assert!(near(8760.0 / 1.2e6 * 100.0, 0.73, 1e-9));
        assert!(near(2000.0 * 8760.0 / 1.2e6, 14.6, 1e-9));
        assert!(near(1.2e6 / 8760.0, 137.0, 0.5));
        // Backblaze: drive days to an annualised rate.
        assert!(near(1498.0 / (31_553_350.0 / 365.0) * 100.0, 1.73, 0.005));
        assert!(near(
            21_609.0 / (558_148_607.0 / 365.0) * 100.0,
            1.41,
            0.005
        ));
    }

    #[test]
    fn the_intervals_are_the_texts() {
        let (lo, hi) = exact(3);
        assert!(near(lo, 0.619, 0.0005) && near(hi, 8.77, 0.005));
        assert!(near(lo / 20.0, 0.031, 0.0005) && near(hi / 20.0, 0.44, 0.005));
        assert!(near(3.0 - 1.96 * 3_f64.sqrt(), -0.39, 0.005));
        assert!(near(3.0 + 1.96 * 3_f64.sqrt(), 6.39, 0.005));
        assert!(near(1.96 / 419_f64.sqrt() * 100.0, 9.6, 0.05));
        let (lo, hi) = exact(6);
        assert!(near(lo, 2.20, 0.005) && near(hi, 13.06, 0.005));
        assert!(near(hi / lo, 6.0, 0.1));
        // Zero events: the one-sided bound is ln 20.
        assert!(near(20_f64.ln(), 3.00, 0.005));
        let (v, t) = asked(&failure(), "zero");
        assert!(near(v, 13.35, 0.005));
        assert!(near(40.0 / 3.0, v, t), "the rule of three is accepted");
        assert!(near(20_f64.ln() / 40.0, 0.0749, 0.00005));
        assert!(near((-1.0_f64).exp() * 100.0, 37.0, 0.5));
        // The survivors: 385 node-years, 32.1 years, 18.4 to 62.
        let years = 188.0 * 2.0 + 12.0 * 0.75;
        assert!(near(years, 385.0, 1e-9));
        assert!(near(years / 12.0, 32.1, 0.05));
        let (lo, hi) = exact(12);
        assert!(near(lo, 6.20, 0.005) && near(hi, 20.96, 0.005));
        assert!(near(years / hi, 18.4, 0.05) && near(years / lo, 62.0, 0.5));
        assert!(near(400.0 / 12.0, 33.3, 0.05));
    }

    #[test]
    fn gamma_is_right() {
        assert!(near(gamma(1.5), PI.sqrt() / 2.0, 1e-10));
        assert!(near(gamma(2.0), 1.0, 1e-10));
        assert!(near(gamma(3.0), 2.0, 1e-10));
        assert!(near(gamma(5.0), 24.0, 1e-9));
    }

    #[test]
    fn the_weibull_shares_are_the_texts() {
        assert_eq!(twice_shape(), 90);
        assert!(near(ratio(1.0, 0.9), 2.02, 0.005));
        assert!(near(ratio(1.0, 0.95), 1.42, 0.005));
        assert!(ratio(1.0, 0.95) < 2.0);
        assert!(near(weibull_within(1.0, 0.9) * 100.0, 0.28, 0.005));
        assert!(near(exp_within(1.0) * 100.0, 0.139, 0.0005));
        assert!(near(weibull_within(1.0, 0.7) * 100.0, 1.17, 0.005));
        assert!(near(ratio(1.0, 0.7), 8.4, 0.05));
        assert!(near(ratio(1.0, 1.0), 1.0, 1e-9));
        // The ratio falls as the shape rises, at every window.
        for (w, _) in WINDOWS {
            for i in 10..30 {
                let k = f64::from(i) * 0.05;
                assert!(ratio(w, k) > ratio(w, k + 0.05), "{w} {k}");
            }
        }
    }

    #[test]
    fn the_draws_agree_with_the_formulas() {
        let n = SAMPLES as f64;
        for seed in 1..=3 {
            for i in 10..=30 {
                let k = f64::from(i) * 0.05;
                let (exp, wb) = draw_gaps(seed, k);
                // Means within 6 standard errors (the Weibull's tail is
                // long at small shapes).
                let cv = (gamma(1.0 + 2.0 / k) / gamma(1.0 + 1.0 / k).powi(2) - 1.0).sqrt();
                assert!(
                    (mean(&wb) - GAP_MEAN).abs() <= 6.0 * GAP_MEAN * cv / n.sqrt(),
                    "seed {seed} shape {k}: {}",
                    mean(&wb)
                );
                assert!((mean(&exp) - GAP_MEAN).abs() <= 5.0 * GAP_MEAN / n.sqrt());
                // Shares within each window within 5 binomial errors.
                for (w, _) in WINDOWS {
                    for (got, want) in [
                        (share_within(&wb, w), weibull_within(w, k)),
                        (share_within(&exp, w), exp_within(w)),
                    ] {
                        let se = (want * (1.0 - want) / n).sqrt();
                        assert!(
                            (got - want).abs() <= 5.0 * se + 0.5 / n,
                            "seed {seed} shape {k} window {w}: {got} against {want}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_weibull_figure_reaches_its_goal() {
        let lesson = failure();
        let (mut f, g) = goal(&lesson, "twice");
        assert!(!f.reached(&g));
        f.act(&set("shape", 0.9));
        assert!(!f.reached(&g), "the window is still a day");
        f.act(&choose("window", 0));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&Action::Press("redraw".to_owned()));
        assert!(f.reached(&g), "a new draw does not move the goal");
        f.act(&set("shape", 0.85));
        assert!(!f.reached(&g), "0.85 is not the largest");
        f.act(&set("shape", 0.7));
        assert!(f.readout().contains("shape 0.7,"), "{}", f.readout());
    }

    #[test]
    fn the_bathtub_is_the_texts() {
        assert_eq!(burnin_days(), 24);
        assert!(near(removed(24.0) * 100.0, 90.93, 0.005));
        assert!(near(removed(23.0) * 100.0, 89.97, 0.005));
        assert!(near(INFANT_DAYS * LN_10, 23.03, 0.005));
        assert!(near(removed(10.0) * 100.0, 63.0, 0.5));
        let start = Tub::new(&fig("fail-bathtub"));
        assert!(near(start.first_year() * 100.0, 6.95, 0.005));
        let burnt = Tub::new(&fig("fail-bathtub").set("burn", 24));
        assert!(near(burnt.first_year() * 100.0, 2.54, 0.005));
        assert!(near(burnt.sound_lost() * 100.0, 0.131, 0.0005));
        // Over every setting with weak nodes: the goal's day is the same,
        // and the fleet's hazard falls through the first month.
        for weak in 1..=20 {
            for rate in 1..=10 {
                for wear in 3..=10 {
                    let t = Tub {
                        weak,
                        rate,
                        wear,
                        burn: 24,
                    };
                    assert!(t.reached("burnin=1"));
                    assert!(t.hazard(1.0) > t.hazard(30.0), "{t:?}");
                    let before = Tub { burn: 0, ..t };
                    assert!(t.first_year() < before.first_year(), "{t:?}");
                }
            }
        }
        assert!(!Tub::new(&fig("fail-bathtub").set("weak", 0).set("burn", 24)).reached("burnin=1"));
    }

    #[test]
    fn the_bathtub_figure_reaches_its_goal() {
        let lesson = failure();
        let (mut f, g) = goal(&lesson, "burnin");
        assert!(!f.reached(&g));
        f.act(&set("burn", 23.0));
        assert!(!f.reached(&g));
        f.act(&set("burn", 25.0));
        assert!(!f.reached(&g), "25 is not the shortest");
        f.act(&set("burn", 24.0));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&set("weak", 12.0));
        f.act(&set("rate", 4.5));
        assert!(f.reached(&g), "the other sliders do not move it");
    }

    #[test]
    fn the_gray_sweep_is_the_texts() {
        let lat = series();
        let mut good = Vec::new();
        for probe in 0..4 {
            for peer in 0..4 {
                for hold in 1..=10 {
                    let f = found(&lat, probe, peer, hold);
                    // Node 8 is flagged by the minute it dies, whatever is
                    // set; earlier only by detectors that flag every
                    // healthy node too.
                    assert!(f.dead.is_some_and(|m| m <= 0), "{f:?}");
                    if f.healthy == 0 {
                        assert_eq!(f.dead, Some(0), "{probe} {peer} {hold}");
                        assert!(f.slow.is_none_or(|m| m >= 0));
                    }
                    if caught(&f) {
                        good.push((probe, peer, hold, f.slow.unwrap_or(0)));
                    }
                    // A 20 ms probe flags all six healthy nodes.
                    if probe == 1 {
                        assert_eq!(f.healthy, 6, "{probe} {peer} {hold}");
                    }
                    if peer == 0 {
                        // The probe alone: healthy nodes at short holds,
                        // node 7 only from the busy period on.
                        let short = match probe {
                            2 => hold <= 5,
                            3 => hold <= 2,
                            _ => false,
                        };
                        if probe >= 2 {
                            assert_eq!(f.healthy > 0, short, "{probe} {hold}");
                            if !short {
                                assert!(f.slow.is_some_and(|m| m >= 72), "{f:?}");
                            }
                        }
                        if probe == 0 {
                            assert_eq!((f.healthy, f.slow), (0, None));
                        }
                    }
                    if probe == 0 && (peer == 1 || peer == 2) {
                        assert_eq!(f.healthy > 0, hold <= 2, "{peer} {hold}");
                    }
                }
            }
        }
        // A 20 ms probe: at a hold of 1, healthy nodes 1, 3, 4 and 6 are
        // first flagged on single slow probes long before the busy period;
        // at longer holds every healthy node only in the busy period.
        for peer in PEERS {
            let first = first_alarms(&lat, PROBES[1], peer, 1);
            assert_eq!(
                first[..SLOW],
                [Some(22), Some(97), Some(9), Some(24), Some(100), Some(2)]
            );
            for hold in 2..=10 {
                let first = first_alarms(&lat, PROBES[1], peer, hold);
                assert!(
                    first[..SLOW].iter().all(|t| t.is_some_and(|t| t >= BUSY.0)),
                    "{peer:?} {hold}"
                );
            }
        }
        // With a 50 ms probe the comparison at 1.5× and 2× needs a hold of 6.
        for peer in [1, 2] {
            let holds: Vec<u32> = (1..=10)
                .filter(|h| caught(&found(&lat, 2, peer, *h)))
                .collect();
            assert_eq!(holds, [6, 7, 8, 9, 10]);
        }
        assert_eq!(good.len(), 65);
        assert!(good.contains(&(3, 1, 3, 19)), "a 100 ms probe ties at 19");
        assert!(
            good.iter().all(|g| g.1 > 0),
            "every one compares with peers"
        );
        assert!(good.iter().all(|g| g.0 != 1));
        // The fastest is the lucky 3× at a hold of 1; then 19 minutes.
        assert_eq!(good.iter().map(|g| g.3).min(), Some(10));
        let quick: Vec<_> = good.iter().filter(|g| g.3 < 19).collect();
        assert_eq!(quick, [&(0, 3, 1, 10)]);
        assert!(good.contains(&(0, 1, 3, 19)));
        assert!(good.contains(&(0, 3, 1, 10)));
        // The smallest probe that misses the busy period still flags node 7
        // only 72 minutes after it began to slow.
        assert_eq!(found(&lat, 3, 0, 3).slow, Some(72));
        // The starting state: one healthy node flagged, node 7 late.
        let start = found(&lat, 2, 0, 5);
        assert_eq!((start.healthy, start.slow), (1, Some(74)));
    }

    #[test]
    fn the_gray_figure_reaches_its_goal() {
        let lesson = failure();
        let (mut f, g) = goal(&lesson, "gray");
        assert!(!f.reached(&g));
        f.act(&choose("probe", 0));
        f.act(&choose("peer", 1));
        f.act(&set("hold", 2.0));
        assert!(!f.reached(&g), "a hold of 2 flags healthy nodes");
        f.act(&set("hold", 3.0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("19 minutes after it starts to slow"));
        f.act(&choose("probe", 1));
        assert!(!f.reached(&g), "a 20 ms probe spoils it");
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        let all = texts(&failure());
        for want in [
            "1 265 nodes",
            "49.86%",
            "24.5% of the time",
            "113.50 h at 56 h",
            "109.95 h at 55 h",
            "every 162 minutes",
            "59.60 h",
            "1.72 M",
            "99.986%",
            "About 1.64",
            "99.836%",
            "0.584%",
            "14.6 drives",
            "2.02 times",
            "1.42 times",
            "8.4 times",
            "90.93%",
            "89.97%",
            "0.131%",
            "from 6.95% to 2.54%",
            "0.619 and 8.77",
            "2.20 to 13.06",
            "13.35 years",
            "32.1 years",
            "18.4 and 62 years",
            "65 meet the goal",
            "19 minutes",
            "72 minutes or more",
            "65 nodes give 3.50%",
            "510 nodes give 24.38%",
            "40 ÷ 2.996 = 13.35 years",
            "ln 40 = 3.69",
            "average has been of 95%",
        ] {
            assert!(all.contains(want), "{want}");
        }
        assert!(near(weibull_within(1.0, 0.7) / exp_within(1.0), 8.4, 0.05));
        let at = |n: f64| p_fail(system_mtbf(43_800.0, n), 24.0) * 100.0;
        assert!(near(at(65.0), 3.50, 0.005));
        assert!(near(at(510.0), 24.38, 0.005));
        assert!(near(20_f64.ln(), 2.996, 0.0005));
        assert!(near(40_f64.ln(), 3.69, 0.005));
        assert!(near(exact(0).1, 40_f64.ln(), 1e-9));
    }

    #[test]
    fn drawings_hold_what_they_should() {
        let m = Mtbf::new(&fig("fail-mtbf"));
        let d = m.draw();
        assert!(d.contains("Restart from zero") && d.contains("Checkpoints every"));
        assert!(
            m.readout().contains("65 nodes") && m.readout().contains("probability 3.5%"),
            "{}",
            m.readout()
        );
        let g = Gaps::new(&fig("fail-weibull"));
        assert!(g.draw().contains("1 day") && g.draw().contains("hours since the last failure"));
        let t = Tub::new(&fig("fail-bathtub").set("burn", 24));
        assert!(t.draw().contains("burn-in of 24 days"));
        let w = Watch::new(&fig("fail-gray"));
        let d = w.draw();
        assert!(d.contains("node 8") && d.contains("Healthy nodes flagged: 1 of 6"));
        assert!(w.readout().contains("74 minutes after it starts to slow"));
        // The worst case of the MTBF figure still draws finite numbers.
        let mut worst = Mtbf::new(&fig("fail-mtbf"));
        worst.act(&set("years", 0.5));
        worst.act(&set("nodes", 4000.0));
        worst.act(&set("hours", 168.0));
        assert!(!worst.draw().contains("NaN") && !worst.draw().contains("inf"));
        assert!(worst.readout().contains("more than a million h"));
    }
}
