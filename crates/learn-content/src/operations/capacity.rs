//! Lesson 8: capacity, accounting and users.
//!
//! Its figures: a cluster of c nodes as an M/M/c queue, with the share of
//! jobs that wait and the mean wait by Erlang C beside a seeded simulation
//! of the same queue; a month of accounting rows for two accounts, read as
//! four reports under three billing rules; a project's year of GPU-hours
//! against a planned burn, with Slurm's decaying usage counter beside the
//! real spend; and a rack's power, its PUE and its electricity bill.
//!
//! Sources, read on 10 December 2026: SchedMD's pages for Slurm 25.11 (the
//! release on the learner's laptops), served under
//! `slurm.schedmd.com/archive/slurm-25.11-latest/`: `sacct`, `sreport`,
//! `sshare`, `sacctmgr`, `slurm.conf`, `acct_gather.conf`,
//! `accounting.html`, `resource_limits.html` and `tres.html`; Adan and
//! Resing, "Queueing Systems" (Eindhoven University of Technology, 26 March
//! 2015), chapter 5, the M/M/c queue, eq. 5.1 to 5.3 and Table 5.1; LUMI's
//! "Billing policy" page; EuroHPC JU's "Access Policy and FAQ"; the Vrije
//! Universiteit's Research Support Handbook page on Snellius costs and
//! access; CSC's news item "Kajaani Data Center: Improving eco-efficiency"
//! (25 April 2023); NVIDIA's DGX GB200 User Guide, "Hardware" (last updated
//! 17 September 2026). Not readable here: SURF's Snellius accounting pages
//! (HTTP 401, they need a login), NWO's call page for computing time (not
//! found at the addresses tried), CSCS's annual-report PDFs (their text
//! could not be extracted). Real output is Run 25 of the course's laptop
//! runs (Slurm 25.11.2 on laptopthree). Every rate, size, price and job in
//! a figure is the model's.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![capacity()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "cap-queue" => Box::new(Queue::new(spec)),
        "cap-report" => Box::new(Report::new(spec)),
        "cap-budget" => Box::new(Budget::new(spec)),
        "cap-energy" => Box::new(Energy::new(spec)),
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
fn whole(x: f64) -> String {
    grouped(x.round().max(0.0) as u128)
}

/// A small seeded generator (SplitMix64), so that a run is the same every
/// time the figure is opened.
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

    /// An exponential draw of mean `mean`.
    fn exp(&mut self, mean: f64) -> f64 {
        -(1.0 - self.unit()).ln() * mean
    }
}

// The queue.

/// The model's mean job length, hours.
const JOB_H: f64 = 4.0;
/// The machine sizes that can be picked.
const SIZES: [usize; 4] = [2, 10, 100, 1000];
/// Jobs simulated, after the ones that warm the queue up.
const JOBS: usize = 100_000;
const WARM: usize = 10_000;

/// Erlang C: the chance a job waits in an M/M/c queue at occupation `rho`
/// per server (Adan and Resing, eq. 5.1). Both sides of 5.1 are divided by
/// (cρ)^c/c!, so the sum runs down from c and never overflows.
fn erlang_c(c: usize, rho: f64) -> f64 {
    let a = c as f64 * rho;
    let mut term = 1.0;
    let mut below = 0.0;
    for n in (1..=c).rev() {
        term *= n as f64 / a;
        below += term;
    }
    1.0 / ((1.0 - rho) * below + 1.0)
}

/// The mean wait, hours (eq. 5.3): Π_W ÷ (1 − ρ) ÷ (cμ), with 1/μ = 4 h.
fn mean_wait(c: usize, rho: f64) -> f64 {
    erlang_c(c, rho) / (1.0 - rho) * JOB_H / c as f64
}

/// Loads are kept in tenths of a per cent: 997 is 99.7%.
fn rho_of(load: u32) -> f64 {
    f64::from(load) / 1000.0
}

/// The lowest load, on the slider's steps, at which the mean wait on `c`
/// nodes passes an hour.
fn first_over(c: usize) -> u32 {
    over_for(c, JOB_H).unwrap_or(999)
}

/// The same for a mean job of `job_h` hours: the mean wait is
/// proportional to the job length. None if no load on the slider gets
/// there.
fn over_for(c: usize, job_h: f64) -> Option<u32> {
    (500..=999).find(|l| mean_wait(c, rho_of(*l)) / JOB_H * job_h > 1.0)
}

/// The highest load at which it stays within an hour, if any.
fn last_under(c: usize) -> Option<u32> {
    (500..=999)
        .filter(|l| mean_wait(c, rho_of(*l)) <= 1.0)
        .max()
}

/// An M/M/c queue served in order of arrival: the share of jobs that
/// waited and their mean wait in hours, over [`JOBS`] jobs after
/// [`WARM`]. Each arrival takes the node that frees first; the heap holds
/// the nodes' free times as bits, which order as the times do because
/// they are never negative.
fn simulate(c: usize, rho: f64, seed: u64) -> (f64, f64) {
    let mut rng = Rng(seed);
    let between = JOB_H / (rho * c as f64);
    let mut free: BinaryHeap<Reverse<u64>> = (0..c).map(|_| Reverse(0.0_f64.to_bits())).collect();
    let mut now = 0.0;
    let mut waited = 0_usize;
    let mut total = 0.0;
    for i in 0..JOBS + WARM {
        now += rng.exp(between);
        let service = rng.exp(JOB_H);
        let Reverse(bits) = free.pop().unwrap_or(Reverse(0));
        let start = f64::from_bits(bits).max(now);
        free.push(Reverse((start + service).to_bits()));
        if i >= WARM {
            if start > now {
                waited += 1;
            }
            total += start - now;
        }
    }
    (waited as f64 / JOBS as f64, total / JOBS as f64)
}

/// A wait as read: seconds, minutes or hours.
fn wait_text(h: f64) -> String {
    if h < 1.0 / 60.0 {
        format!("{} s", num(h * 3600.0, 1))
    } else if h < 1.0 {
        format!("{} min", num(h * 60.0, 1))
    } else {
        format!("{} h", num(h, 2))
    }
}

/// A cluster as a queue.
#[derive(Clone, Debug)]
struct Queue {
    size: usize,
    load: u32,
    seed: u64,
    sim: (f64, f64),
}

impl Queue {
    /// `nodes` (2, 10, 100 or 1 000; 1 000), `load` (50 to 99.9%; 95).
    fn new(spec: &FigureSpec) -> Self {
        let nodes = spec.whole("nodes", 1000).max(0) as usize;
        let mut q = Self {
            size: SIZES.iter().position(|s| *s == nodes).unwrap_or(3),
            load: Self::tenths(spec.number("load", 95.0)),
            seed: 1,
            sim: (0.0, 0.0),
        };
        q.run();
        q
    }

    fn tenths(v: f64) -> u32 {
        (v * 10.0).round().clamp(500.0, 999.0) as u32
    }

    fn c(&self) -> usize {
        SIZES[self.size]
    }

    fn rho(&self) -> f64 {
        rho_of(self.load)
    }

    fn run(&mut self) {
        self.sim = simulate(self.c(), self.rho(), self.seed);
    }

    /// Jobs arriving an hour.
    fn lambda(&self) -> f64 {
        self.rho() * self.c() as f64 / JOB_H
    }
}

fn q_x(load_pct: f64) -> f64 {
    50.0 + (load_pct - 50.0) * 340.0 / 50.0
}

fn q_y(h: f64) -> f64 {
    let l = h.clamp(0.01, 100.0).log10();
    30.0 + (2.0 - l) * 35.0
}

impl Figure for Queue {
    fn size(&self) -> (u32, u32) {
        (400, 310)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Mean wait against load, jobs of 4 h on average",
        );
        svg.line((50.0, 30.0), (50.0, 170.0), "lf-rule");
        svg.line((50.0, 170.0), (390.0, 170.0), "lf-rule");
        for (h, label) in [
            (100.0, "100 h"),
            (10.0, "10 h"),
            (1.0, "1 h"),
            (0.1, "6 min"),
            (0.01, "36 s"),
        ] {
            svg.text((44.0, q_y(h) + 4.0), "lf-small lf-end lf-muted", label);
        }
        for p in [50, 60, 70, 80, 90, 100] {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if p == 100 {
                (q_x(f64::from(p)) + 2.0, "lf-small lf-end lf-muted")
            } else {
                (q_x(f64::from(p)), "lf-small lf-mid lf-muted")
            };
            svg.text((x, 186.0), class, &format!("{p}%"));
        }
        svg.line((50.0, q_y(1.0)), (390.0, q_y(1.0)), "lf-bad-line lf-dash");
        for (k, c) in SIZES.iter().enumerate() {
            let mut d = String::new();
            for i in 0..=100 {
                let load = (500 + i * 5).min(999);
                let x = q_x(f64::from(load) / 10.0);
                let y = q_y(mean_wait(*c, rho_of(load)));
                d.push_str(&format!(
                    "{}{} {}",
                    if i == 0 { "M" } else { " L" },
                    num(x, 2),
                    num(y, 2)
                ));
            }
            let class = if k == self.size {
                "lf-none lf-accent-line"
            } else {
                "lf-none lf-line lf-thin lf-dash"
            };
            svg.path(&d, class);
        }
        let w = mean_wait(self.c(), self.rho());
        svg.circle((q_x(f64::from(self.load) / 10.0), q_y(w)), 4.0, "lf-dot");
        let lines = [
            "Curves: 2, 10, 100 and 1 000 nodes, left to right.".to_owned(),
            format!(
                "{} nodes at {}% load: {} jobs an hour.",
                grouped(self.c() as u128),
                num(f64::from(self.load) / 10.0, 1),
                num(self.lambda(), 2)
            ),
            format!(
                "Erlang C: {}% of jobs wait; mean wait {}.",
                num(erlang_c(self.c(), self.rho()) * 100.0, 2),
                wait_text(w)
            ),
            format!(
                "Simulated, seed {}: {}% wait; mean wait {}.",
                self.seed,
                num(self.sim.0 * 100.0, 2),
                wait_text(self.sim.1)
            ),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((8.0, 216.0 + 22.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("nodes", "nodes", &["2", "10", "100", "1 000"], self.size),
            slider(
                "load",
                "load",
                (50.0, 99.9, 0.1),
                f64::from(self.load) / 10.0,
                format!("{}%", num(f64::from(self.load) / 10.0, 1)),
            ),
            button("seed", "New seed", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        let mut changed = false;
        if let Some(o) = action.picked("nodes") {
            self.size = o.min(SIZES.len() - 1);
            changed = true;
        }
        if let Some(v) = action.set("load")
            && v.is_finite()
        {
            self.load = Self::tenths(v);
            changed = true;
        }
        if action.pressed() == Some("seed") {
            self.seed += 1;
            changed = true;
        }
        if changed {
            self.run();
        }
    }

    fn readout(&self) -> String {
        format!(
            "On {} nodes at {}% load, {} jobs an hour of 4 hours each on average, Erlang C says {}% of jobs wait and the mean wait is {}; the seeded simulation of 100 000 jobs (seed {}) gives {}% and {}.",
            grouped(self.c() as u128),
            num(f64::from(self.load) / 10.0, 1),
            num(self.lambda(), 2),
            num(erlang_c(self.c(), self.rho()) * 100.0, 2),
            wait_text(mean_wait(self.c(), self.rho())),
            self.seed,
            num(self.sim.0 * 100.0, 2),
            wait_text(self.sim.1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "over" => flag(want, self.c() == 1000 && self.load == first_over(1000)),
            _ => false,
        })
    }
}

// A month of accounting.

/// One user's jobs in the month: all of one shape.
#[derive(Clone, Copy, Debug)]
struct Kind {
    user: &'static str,
    account: usize,
    gpus: u32,
    cores: u32,
    mem_gb: u32,
    minutes: u32,
    jobs: u32,
    /// Mean GPU utilisation, per cent.
    util: u32,
}

const ACCOUNTS: [&str; 2] = ["mobility", "vision"];
/// Each account's budget for the month, in billed GPU-hours.
const BUDGETS: [f64; 2] = [3000.0, 800.0];
/// GPU-hours in the month: one node of 8 GPUs for 30 days.
const AVAILABLE: f64 = 8.0 * 720.0;
const RULES: [&str; 3] = ["Per GPU", "Per slice", "Per node"];
const REPORTS: [&str; 4] = ["Utilisation", "By account", "By user", "Efficiency"];

const KINDS: [Kind; 5] = [
    Kind {
        user: "anouk",
        account: 0,
        gpus: 1,
        cores: 8,
        mem_gb: 48,
        minutes: 60,
        jobs: 400,
        util: 75,
    },
    Kind {
        user: "bram",
        account: 0,
        gpus: 2,
        cores: 24,
        mem_gb: 192,
        minutes: 90,
        jobs: 30,
        util: 50,
    },
    Kind {
        user: "chen",
        account: 1,
        gpus: 4,
        cores: 28,
        mem_gb: 240,
        minutes: 600,
        jobs: 4,
        util: 90,
    },
    Kind {
        user: "daan",
        account: 1,
        gpus: 4,
        cores: 16,
        mem_gb: 128,
        minutes: 360,
        jobs: 20,
        util: 25,
    },
    Kind {
        user: "eva",
        account: 1,
        gpus: 1,
        cores: 16,
        mem_gb: 192,
        minutes: 240,
        jobs: 22,
        util: 40,
    },
];

impl Kind {
    fn hours(&self) -> f64 {
        f64::from(self.jobs * self.minutes) / 60.0
    }

    fn gpu_hours(&self) -> f64 {
        f64::from(self.gpus) * self.hours()
    }

    fn used(&self) -> f64 {
        self.gpu_hours() * f64::from(self.util) / 100.0
    }

    /// The billing TRES of one job under `rule`: GPUs; the largest of
    /// GPUs, slices of 8 cores and slices of 64 GB; or the node's 8.
    fn billing(&self, rule: usize) -> u32 {
        match rule {
            0 => self.gpus,
            1 => self
                .gpus
                .max(self.cores.div_ceil(8))
                .max(self.mem_gb.div_ceil(64)),
            _ => 8,
        }
    }

    fn billed(&self, rule: usize) -> f64 {
        f64::from(self.billing(rule)) * self.hours()
    }

    fn ratio(&self, rule: usize) -> f64 {
        self.billed(rule) / self.used()
    }
}

fn account_billed(account: usize, rule: usize) -> f64 {
    KINDS
        .iter()
        .filter(|k| k.account == account)
        .map(|k| k.billed(rule))
        .sum()
}

/// An account's part of all billed usage.
fn usage_share(account: usize, rule: usize) -> f64 {
    let all: f64 = (0..ACCOUNTS.len()).map(|a| account_billed(a, rule)).sum();
    account_billed(account, rule) / all
}

/// Over its fair share (shares are equal: over half) and within budget.
fn over_but_within(account: usize, rule: usize) -> bool {
    usage_share(account, rule) > 0.5 && account_billed(account, rule) <= BUDGETS[account]
}

/// A month's report.
#[derive(Clone, Debug)]
struct Report {
    report: usize,
    rule: usize,
    chosen: Option<usize>,
}

impl Report {
    /// `report` (0 to 3; 0), `rule` (0 to 2; 2).
    fn new(spec: &FigureSpec) -> Self {
        Self {
            report: spec.whole("report", 0).clamp(0, 3) as usize,
            rule: spec.whole("rule", 2).clamp(0, 2) as usize,
            chosen: None,
        }
    }

    fn row_hits(&self) -> bool {
        self.report >= 2
    }
}

/// A cell's text at a column.
fn cells(svg: &mut Svg, y: f64, cols: &[(f64, &str)], class: &str) {
    for (x, text) in cols {
        svg.text((*x, y), class, text);
    }
}

impl Figure for Report {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let rule = self.rule;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "{}, billed {} (GPU-hours), 30 days",
                REPORTS[self.report],
                RULES[rule].to_lowercase()
            ),
        );
        let head = "lf-small lf-muted lf-end";
        let cell = "lf-small lf-end";
        match self.report {
            0 => {
                let alloc: f64 = KINDS.iter().map(Kind::gpu_hours).sum();
                let used: f64 = KINDS.iter().map(Kind::used).sum();
                let billed: f64 = KINDS.iter().map(|k| k.billed(rule)).sum();
                let rows = [
                    ("Available: 1 node of 8 GPUs", AVAILABLE),
                    ("Allocated (gres/gpu × Elapsed)", alloc),
                    ("Used (× GPU utilisation)", used),
                    ("Billed under this rule", billed),
                ];
                cells(
                    &mut svg,
                    40.0,
                    &[(300.0, "GPU-hours"), (390.0, "of available")],
                    head,
                );
                for (i, (name, v)) in rows.iter().enumerate() {
                    let y = 64.0 + 24.0 * i as f64;
                    svg.text((8.0, y), "lf-small", name);
                    let value = num(*v, 1);
                    let part = format!("{}%", num(v / AVAILABLE * 100.0, 2));
                    cells(
                        &mut svg,
                        y,
                        &[(300.0, value.as_str()), (390.0, part.as_str())],
                        cell,
                    );
                }
            }
            1 => {
                cells(
                    &mut svg,
                    40.0,
                    &[
                        (110.0, "shares"),
                        (190.0, "of usage"),
                        (270.0, "billed"),
                        (340.0, "budget"),
                    ],
                    head,
                );
                for (a, name) in ACCOUNTS.iter().enumerate() {
                    let y = 64.0 + 44.0 * a as f64;
                    let share = usage_share(a, rule);
                    let billed = account_billed(a, rule);
                    svg.text((8.0, y), "lf-small lf-bold", name);
                    let share_text = format!("{}%", num(share * 100.0, 2));
                    let billed_text = whole(billed);
                    let budget_text = whole(BUDGETS[a]);
                    cells(
                        &mut svg,
                        y,
                        &[
                            (110.0, "50%"),
                            (190.0, share_text.as_str()),
                            (270.0, billed_text.as_str()),
                            (340.0, budget_text.as_str()),
                        ],
                        cell,
                    );
                    let verdict = format!(
                        "{} its share, {} its budget",
                        if share > 0.5 { "over" } else { "within" },
                        if billed > BUDGETS[a] {
                            "over"
                        } else {
                            "within"
                        }
                    );
                    svg.text((20.0, y + 20.0), "lf-small lf-muted", &verdict);
                }
            }
            _ => {
                let eff = self.report == 3;
                let cols: &[(f64, &str)] = if eff {
                    &[
                        (140.0, "GPU-h"),
                        (200.0, "used"),
                        (255.0, "eff."),
                        (320.0, "billed"),
                        (390.0, "÷ used"),
                    ]
                } else {
                    &[
                        (165.0, "jobs"),
                        (240.0, "GPU-h"),
                        (320.0, "billed"),
                        (390.0, "per hour"),
                    ]
                };
                cells(&mut svg, 40.0, cols, head);
                svg.text((8.0, 40.0), "lf-small lf-muted", "user");
                for (i, k) in KINDS.iter().enumerate() {
                    let y = 50.0 + 26.0 * i as f64;
                    let chosen = self.chosen == Some(i);
                    let class = if chosen {
                        "lf-box lf-chosen"
                    } else {
                        "lf-clear"
                    };
                    svg.hit(&format!("user:{i}"), &format!("Choose {}", k.user), |s| {
                        s.rect((4.0, y, 392.0, 22.0), 3.0, class);
                    });
                    let ty = y + 15.0;
                    svg.text(
                        (10.0, ty),
                        "lf-small",
                        &format!("{} ({})", k.user, &ACCOUNTS[k.account][..3]),
                    );
                    let row: Vec<(f64, String)> = if eff {
                        vec![
                            (140.0, num(k.gpu_hours(), 1)),
                            (200.0, num(k.used(), 1)),
                            (255.0, format!("{}%", k.util)),
                            (320.0, num(k.billed(rule), 1)),
                            (390.0, num(k.ratio(rule), 2)),
                        ]
                    } else {
                        vec![
                            (165.0, k.jobs.to_string()),
                            (240.0, num(k.gpu_hours(), 1)),
                            (320.0, num(k.billed(rule), 1)),
                            (390.0, k.billing(rule).to_string()),
                        ]
                    };
                    for (x, t) in &row {
                        svg.text((*x, ty), cell, t);
                    }
                }
            }
        }
        let rule_line = match rule {
            0 => "Per GPU: GPUs × hours (TRESBillingWeights GRES/gpu=1).",
            1 => "Per slice: max(GPUs, slices of 8 cores, of 64 GB) × hours.",
            _ => "Per node: 8 GPU-hours a node-hour, whatever is asked.",
        };
        svg.text((8.0, 246.0), "lf-small lf-muted", rule_line);
        if let Some(i) = self.chosen.filter(|_| self.row_hits()) {
            let k = &KINDS[i];
            svg.text(
                (8.0, 272.0),
                "lf-small lf-mono",
                &format!(
                    "AllocTRES billing={},cpu={},gres/gpu={},mem={}G,node=1",
                    k.billing(rule),
                    k.cores,
                    k.gpus,
                    k.mem_gb
                ),
            );
            svg.text(
                (8.0, 296.0),
                "lf-small",
                &format!(
                    "{}: {} jobs of {} min, GPU utilisation {}%.",
                    k.user, k.jobs, k.minutes, k.util
                ),
            );
        } else if self.row_hits() {
            svg.text(
                (8.0, 272.0),
                "lf-small lf-muted",
                "Press a user for a job's record.",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("report", "report", &REPORTS, self.report),
            pick("rule", "billing", &RULES, self.rule),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("report") {
            self.report = o.min(REPORTS.len() - 1);
        }
        if let Some(o) = action.picked("rule") {
            self.rule = o.min(RULES.len() - 1);
        }
        if let Some(i) = action.hit("user:").and_then(|s| s.parse::<usize>().ok())
            && i < KINDS.len()
            && self.row_hits()
        {
            self.chosen = Some(i);
        }
    }

    fn readout(&self) -> String {
        let rule = self.rule;
        let alloc: f64 = KINDS.iter().map(Kind::gpu_hours).sum();
        let mut out = format!(
            "Billed {}, the month's {} allocated GPU-hours of {} available are billed as {}; mobility has {}% of the billed usage against a budget of {}, vision {}% against {}.",
            RULES[rule].to_lowercase(),
            num(alloc, 1),
            whole(AVAILABLE),
            num(KINDS.iter().map(|k| k.billed(rule)).sum::<f64>(), 1),
            num(usage_share(0, rule) * 100.0, 2),
            whole(BUDGETS[0]),
            num(usage_share(1, rule) * 100.0, 2),
            whole(BUDGETS[1])
        );
        if let Some(i) = self.chosen.filter(|_| self.row_hits()) {
            let k = &KINDS[i];
            out.push_str(&format!(
                " {} is billed {} GPU-hours for {} used, {} times.",
                k.user,
                num(k.billed(rule), 1),
                num(k.used(), 1),
                num(k.ratio(rule), 2)
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "thrice" => flag(
                want,
                self.report == 3
                    && self
                        .chosen
                        .is_some_and(|i| (KINDS[i].ratio(self.rule) - 3.0).abs() < 1e-9),
            ),
            "overshare" => flag(
                want,
                self.report == 1 && (0..ACCOUNTS.len()).any(|a| over_but_within(a, self.rule)),
            ),
            _ => false,
        })
    }
}

// A year's budget.

/// GPU-hours granted for the year.
const GRANT: f64 = 20_000.0;
/// A fine-tune: 4 GPUs for 10 hours. A sweep trial: 1 GPU for an hour. A
/// nightly build: 2 GPUs for an hour and a half, every night.
const TUNE_GPU_H: f64 = 40.0;
const NIGHT_GPU_H: f64 = 3.0;
/// The half-life of Slurm's usage decay, days (`PriorityDecayHalfLife`'s
/// default, 7-0).
const HALF_LIFE_DAYS: f64 = 7.0;

fn yearly(tunes: u32, sweeps: u32, nightly: bool) -> f64 {
    12.0 * (TUNE_GPU_H * f64::from(tunes) + f64::from(sweeps))
        + if nightly { NIGHT_GPU_H * 365.0 } else { 0.0 }
}

/// The most sweep trials a month, in steps of 50, that leave 10% of the
/// grant at the end of the year.
fn most_sweeps(tunes: u32, nightly: bool) -> u32 {
    (0..=60)
        .map(|k| k * 50)
        .filter(|s| yearly(tunes, *s, nightly) <= 0.9 * GRANT + 1e-9)
        .max()
        .unwrap_or(0)
}

/// The decayed usage after `days` of a steady burn of `per_day`.
fn decayed(per_day: f64, days: f64) -> f64 {
    let tau = HALF_LIFE_DAYS / std::f64::consts::LN_2;
    per_day * tau * -(-days / tau).exp_m1()
}

/// A project's year.
#[derive(Clone, Debug)]
struct Budget {
    tunes: u32,
    sweeps: u32,
    nightly: bool,
    decay: bool,
}

impl Budget {
    /// `tunes` (0 to 10; 4), `sweeps` (0 to 3 000 in steps of 50; 2 000),
    /// `nightly` (1), `decay` (0).
    fn new(spec: &FigureSpec) -> Self {
        Self {
            tunes: spec.whole("tunes", 4).clamp(0, 10) as u32,
            sweeps: Self::fifties(spec.number("sweeps", 2000.0)),
            nightly: spec.whole("nightly", 1) != 0,
            decay: spec.flag("decay"),
        }
    }

    fn fifties(v: f64) -> u32 {
        ((v / 50.0).round() * 50.0).clamp(0.0, 3000.0) as u32
    }

    fn year(&self) -> f64 {
        yearly(self.tunes, self.sweeps, self.nightly)
    }

    /// Months the grant lasts at this burn (more than 12: it lasts).
    fn months(&self) -> f64 {
        let monthly = self.year() / 12.0;
        if monthly > 0.0 {
            GRANT / monthly
        } else {
            f64::INFINITY
        }
    }

    fn margin(&self) -> f64 {
        1.0 - self.year() / GRANT
    }

    fn level(&self) -> f64 {
        decayed(self.year() / 365.0, 365.0)
    }
}

impl Figure for Budget {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "GPU-hours spent through the year, against the grant",
        );
        let top = (GRANT * 1.25).max(self.year() * 1.05);
        let x = |m: f64| 60.0 + m * 330.0 / 12.0;
        let y = |v: f64| 170.0 - v / top * 140.0;
        svg.line((60.0, 30.0), (60.0, 170.0), "lf-rule");
        svg.line((60.0, 170.0), (390.0, 170.0), "lf-rule");
        for m in [0, 3, 6, 9, 12] {
            // The last label ends at its tick, inside the figure.
            let (lx, class) = if m == 12 {
                (x(f64::from(m)) + 2.0, "lf-small lf-end lf-muted")
            } else {
                (x(f64::from(m)), "lf-small lf-mid lf-muted")
            };
            svg.text((lx, 184.0), class, &format!("{m} mo"));
        }
        svg.line((60.0, y(GRANT)), (390.0, y(GRANT)), "lf-bad-line");
        svg.text((54.0, y(GRANT) + 4.0), "lf-small lf-end lf-muted", "grant");
        svg.line(
            (60.0, y(0.9 * GRANT)),
            (390.0, y(0.9 * GRANT)),
            "lf-line lf-dash",
        );
        svg.text(
            (54.0, y(0.9 * GRANT) + 12.0),
            "lf-small lf-end lf-muted",
            "90%",
        );
        svg.line(
            (x(0.0), y(0.0)),
            (x(12.0), y(self.year())),
            "lf-accent-line",
        );
        if self.months() < 12.0 {
            let m = self.months();
            svg.circle((x(m), y(GRANT)), 4.0, "lf-dot");
        }
        if self.decay {
            let per_day = self.year() / 365.0;
            let mut d = String::new();
            for i in 0..=73 {
                let days = f64::from(i) * 5.0;
                d.push_str(&format!(
                    "{}{} {}",
                    if i == 0 { "M" } else { " L" },
                    num(x(days / 365.0 * 12.0), 2),
                    num(y(decayed(per_day, days)), 2)
                ));
            }
            svg.path(&d, "lf-none lf-line");
        }
        let lasts = if self.months() >= 12.0 {
            format!(
                "The grant lasts the year, {}% left at its end.",
                num(self.margin() * 100.0, 1)
            )
        } else {
            format!("The grant runs out after {} months.", num(self.months(), 2))
        };
        let lines = [
            format!(
                "Burn: {} GPU-hours a year, {} a month.",
                num(self.year(), 1),
                num(self.year() / 12.0, 2)
            ),
            lasts,
            if self.decay {
                format!(
                    "Plain line: Slurm's decayed usage, flat near {} GPU-h.",
                    whole(self.level())
                )
            } else {
                "Accent: what is spent. Usage decay is off.".to_owned()
            },
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((8.0, 220.0 + 22.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "tunes",
                "fine-tunes a month",
                (0.0, 10.0, 1.0),
                f64::from(self.tunes),
                self.tunes.to_string(),
            ),
            slider(
                "sweeps",
                "sweep trials a month",
                (0.0, 3000.0, 50.0),
                f64::from(self.sweeps),
                grouped(u128::from(self.sweeps)),
            ),
            toggle("nightly", "nightly build", self.nightly),
            toggle("decay", "show Slurm's decayed usage", self.decay),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("tunes")
            && v.is_finite()
        {
            self.tunes = v.round().clamp(0.0, 10.0) as u32;
        }
        if let Some(v) = action.set("sweeps")
            && v.is_finite()
        {
            self.sweeps = Self::fifties(v);
        }
        match action.pressed() {
            Some("nightly") => self.nightly = !self.nightly,
            Some("decay") => self.decay = !self.decay,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let fate = if self.months() >= 12.0 {
            format!(
                "it lasts the year with {}% to spare",
                num(self.margin() * 100.0, 1)
            )
        } else {
            format!("it runs out after {} months", num(self.months(), 2))
        };
        let mut out = format!(
            "{} fine-tunes and {} sweep trials a month{} burn {} GPU-hours a year of the 20 000 granted: {fate}.",
            self.tunes,
            grouped(u128::from(self.sweeps)),
            if self.nightly {
                " with the nightly build"
            } else {
                ""
            },
            num(self.year(), 1),
        );
        if self.decay {
            out.push_str(&format!(
                " Decayed with a 7-day half-life, Slurm's usage levels off near {} GPU-hours.",
                whole(self.level())
            ));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "margin" => flag(
                want,
                self.tunes == 4 && self.nightly && self.sweeps == most_sweeps(4, true),
            ),
            _ => false,
        })
    }
}

// A rack's power.

/// Nodes in the rack and each node's power idle and busy, kW.
const RACK_NODES: f64 = 8.0;
const IDLE_KW: f64 = 1.2;
const BUSY_KW: f64 = 10.0;
/// Hours in the model's month of 30 days.
const MONTH_H: f64 = 720.0;
/// The reference: half the idle nodes off at a PUE of 1.40.
const REF_OFF: u32 = 50;
const REF_PUE: u32 = 140;

/// The rack's IT power, kW, at `load` per cent of node-time busy with
/// `off` per cent of the idle node-time switched off.
fn it_kw(load: u32, off: u32) -> f64 {
    let u = f64::from(load) / 100.0;
    let on = 1.0 - f64::from(off) / 100.0;
    RACK_NODES * (u * BUSY_KW + (1.0 - u) * on * IDLE_KW)
}

/// The highest PUE, in hundredths on the slider, at which the rack with
/// every node on draws no more than the reference.
fn equal_pue(load: u32) -> Option<u32> {
    let target = it_kw(load, REF_OFF) * f64::from(REF_PUE);
    (103..=160)
        .filter(|p| it_kw(load, 0) * f64::from(*p) <= target + 1e-9)
        .max()
}

/// A rack and its bill.
#[derive(Clone, Debug)]
struct Energy {
    load: u32,
    pue: u32,
    price: u32,
    off: u32,
}

impl Energy {
    /// `load` (0 to 100% in steps of 5; 60), `pue` (1.03 to 1.60; 1.40),
    /// `price` (0.05 to 0.40 euro a kWh; 0.20), `off` (0 to 100% in steps
    /// of 10; 0).
    fn new(spec: &FigureSpec) -> Self {
        Self {
            load: Self::fives(spec.number("load", 60.0)),
            pue: (spec.number("pue", 1.40) * 100.0)
                .round()
                .clamp(103.0, 160.0) as u32,
            price: (spec.number("price", 0.20) * 100.0)
                .round()
                .clamp(5.0, 40.0) as u32,
            off: ((spec.number("off", 0.0) / 10.0).round() * 10.0).clamp(0.0, 100.0) as u32,
        }
    }

    fn fives(v: f64) -> u32 {
        ((v / 5.0).round() * 5.0).clamp(0.0, 100.0) as u32
    }

    fn it(&self) -> f64 {
        it_kw(self.load, self.off)
    }

    fn pue(&self) -> f64 {
        f64::from(self.pue) / 100.0
    }

    fn facility(&self) -> f64 {
        self.it() * self.pue()
    }

    fn kwh(&self) -> f64 {
        self.facility() * MONTH_H
    }

    fn euros(&self) -> f64 {
        self.kwh() * f64::from(self.price) / 100.0
    }

    /// One fine-tune: half a busy node (4 of its 8 GPUs) for 10 hours,
    /// at the facility, kWh.
    fn job_kwh(&self) -> f64 {
        0.5 * BUSY_KW * 10.0 * self.pue()
    }
}

impl Figure for Energy {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "A rack of 8 GPU nodes: power at the meter, kW",
        );
        let u = f64::from(self.load) / 100.0;
        let busy = RACK_NODES * u * BUSY_KW;
        let idle = self.it() - busy;
        let over = self.facility() - self.it();
        let full = RACK_NODES * BUSY_KW * 1.6;
        let w = |kw: f64| kw / full * 380.0;
        let mut x = 10.0;
        for (kw, class) in [(busy, "lf-c1"), (idle, "lf-c2"), (over, "lf-c3")] {
            if kw > 0.0 {
                svg.rect((x, 30.0, w(kw), 30.0), 2.0, class);
            }
            x += w(kw);
        }
        let parts = [
            ("lf-c1", format!("busy nodes: {} kW", num(busy, 2))),
            ("lf-c2", format!("idle nodes on: {} kW", num(idle, 2))),
            (
                "lf-c3",
                format!("cooling and losses (PUE − 1): {} kW", num(over, 2)),
            ),
        ];
        for (i, (class, text)) in parts.iter().enumerate() {
            let y = 80.0 + 22.0 * i as f64;
            svg.rect((10.0, y - 10.0, 12.0, 12.0), 2.0, class);
            svg.text((30.0, y), "lf-small", text);
        }
        let lines = [
            format!(
                "IT {} kW × PUE {} = {} kW at the meter.",
                num(self.it(), 2),
                num(self.pue(), 2),
                num(self.facility(), 2)
            ),
            format!(
                "A month of 30 days: {} kWh, {} euros at {} a kWh.",
                whole(self.kwh()),
                whole(self.euros()),
                num(f64::from(self.price) / 100.0, 2)
            ),
            format!(
                "One fine-tune (4 GPUs, 10 h): {} kWh, {} euros.",
                num(self.job_kwh(), 1),
                num(self.job_kwh() * f64::from(self.price) / 100.0, 2)
            ),
            format!("{}% of the idle node-time is switched off.", self.off),
        ];
        for (i, line) in lines.iter().enumerate() {
            svg.text((8.0, 166.0 + 24.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "load",
                "node-time busy",
                (0.0, 100.0, 5.0),
                f64::from(self.load),
                format!("{}%", self.load),
            ),
            slider(
                "pue",
                "PUE",
                (1.03, 1.6, 0.01),
                self.pue(),
                num(self.pue(), 2),
            ),
            slider(
                "price",
                "price a kWh",
                (0.05, 0.4, 0.01),
                f64::from(self.price) / 100.0,
                format!("{} euro", num(f64::from(self.price) / 100.0, 2)),
            ),
            slider(
                "off",
                "idle node-time off",
                (0.0, 100.0, 10.0),
                f64::from(self.off),
                format!("{}%", self.off),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("load")
            && v.is_finite()
        {
            self.load = Self::fives(v);
        }
        if let Some(v) = action.set("pue")
            && v.is_finite()
        {
            self.pue = (v * 100.0).round().clamp(103.0, 160.0) as u32;
        }
        if let Some(v) = action.set("price")
            && v.is_finite()
        {
            self.price = (v * 100.0).round().clamp(5.0, 40.0) as u32;
        }
        if let Some(v) = action.set("off")
            && v.is_finite()
        {
            self.off = ((v / 10.0).round() * 10.0).clamp(0.0, 100.0) as u32;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {}% of node-time busy and {}% of the idle node-time switched off, the rack draws {} kW of IT power and {} kW at a PUE of {}: {} kWh and {} euros in a month of 30 days at {} euro a kWh; one fine-tune takes {} kWh.",
            self.load,
            self.off,
            num(self.it(), 2),
            num(self.facility(), 2),
            num(self.pue(), 2),
            whole(self.kwh()),
            whole(self.euros()),
            num(f64::from(self.price) / 100.0, 2),
            num(self.job_kwh(), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pue" => flag(
                want,
                self.off == 0 && self.load == 60 && Some(self.pue) == equal_pue(60),
            ),
            _ => false,
        })
    }
}

// The lesson.

#[allow(clippy::too_many_lines)]
fn capacity() -> Lesson {
    let util = 38_000.0 / (46_080.0 - 1536.0 - 960.0) * 100.0;
    let pw2 = erlang_c(2, 0.8);
    let w2 = mean_wait(2, 0.8);
    let over = first_over(1000);
    let under100 = last_under(100).unwrap_or(500);
    let split = mean_wait(100, rho_of(over));
    let start = Energy::new(&fig("cap-energy"));
    Lesson::new("operations", "capacity", "Capacity, accounting and users", 45)
        .summary("Compute a cluster's utilisation from node-hours, predict from Erlang C why a cluster near full makes jobs wait and why one large machine beats several small ones, read Slurm's sacct, sreport and sshare, bill a job under LUMI's rules and a partition's billing weights, plan a year's GPU budget, set association limits and know which decay, and put a rack's energy into kWh and euros.")
        .text(
            r##"
Counting what was used starts with one number. A cluster is bought for its hours: a node that stands idle for an hour has lost that hour for good. So the first number an operator reports is **utilisation**: node-hours allocated to jobs over node-hours available, in a period. A **node-hour** is one node for one hour; a cluster of 64 nodes has 64 × 720 = 46 080 of them in a month of 30 days. Sites count in core-hours or GPU-hours too, the same idea with a smaller unit.

What "available" means is a choice. Slurm's `sreport cluster utilization` splits all the time it has records for into parts. This lesson quotes SchedMD's pages for **Slurm 25.11**, because your laptops run 25.11.2 and their output is quoted beside them; the Schedulers course follows 26.11. The fields and flags the lesson relies on (sreport's six fields, sacct's `Planned`, `TRESBillingWeights` and `MAX_TRES`, `GrpTRESMins` and its decay, the `NoDecay` flag) are on the current pages too, which say "Version 26.11" (checked 10 December 2026). From the `sreport` page:

- **Allocated**: "Time that nodes were in use with active jobs or an active reservation";
- **Down**: "Time that nodes were marked as Down or fully Drained, or time that slurmctld was not responding (if TrackSlurmctldDown is set in slurmdbd.conf)";
- **PLND Down** (PlannedDown): time in a reservation "created with the MAINT flag but not the IGNORE_JOBS flag", or nodes in the FUTURE or POWERED_DOWN state;
- **Planned**: time "not Allocated, Down or PlannedDown with eligible jobs in the queue that were unable to start due to time or size constraints";
- **Idle**: time "not Allocated, Down, PlannedDown, or Planned";
- **Reported**: "Total time that records are available for".

The first five add up to Reported. `-t percent` prints each of them as a share of Reported, and Reported itself as a share of all the time in the window, which falls below 100% when nodes were added or removed during it (the page: percentages then "deviate from 100%"). Another denominator, by my reading the fairer one for asking how busy the usable machine was, is Reported less Down and PLND Down, the time the nodes could have run jobs. Say which one a number is.
"##,
        )
        .text(
            r##"
The laptops' cluster `homelab` (three nodes, 32 CPUs, 2 GPUs) after a day of the course's test jobs, read on `laptopthree` on 10 December 2026 (Run 25; read only, nothing submitted):

```
$ sreport -t hours cluster utilization start=2026-12-01 end=2026-12-11
--------------------------------------------------------------------------------
Cluster Utilization 2026-12-01T00:00:00 - 2026-12-10T05:59:59
Usage reported in CPU Hours
--------------------------------------------------------------------------------
  Cluster Allocate     Down PLND Dow     Idle  Planned Reported
--------- -------- -------- -------- -------- -------- --------
  homelab        0        0        0      200        0      200
$ sreport -P -t seconds cluster utilization start=2026-12-01 end=2026-12-11 --tres=cpu,gres/gpu
--------------------------------------------------------------------------------
Cluster Utilization 2026-12-01T00:00:00 - 2026-12-10T05:59:59
Usage reported in TRES Seconds
--------------------------------------------------------------------------------
Cluster|TRES Name|Allocated|Down|PLND Down|Idle|Planned|Reported
homelab|cpu|304|688|0|719436|308|720736
homelab|gres/gpu|95|86|0|44865|0|45046
```

The report stops at 05:59:59 on the day it was read, not at the end asked for. In seconds the parts add up: 304 + 688 + 0 + 719 436 + 308 = 720 736 CPU-seconds, and 720 736 ÷ 32 CPUs = 22 523 s, so the records cover only 6.26 hours of the ten days asked for. By my reading they run from 22:44 on 9 December, when the cluster ran its first job, to 05:00 on the 10th, the last hourly rollup done when it was read, whatever the header says: 80 minutes later, a window with the same end held 7.26 hours (Run 32). The page: nodes added during a period "only contribute usage data for the time they were present". Utilisation was 304 ÷ 720 736 = 0.042% of CPU time, 95 ÷ 45 046 = 0.21% of GPU time: a cluster that runs a few test jobs a day. The 304 allocated CPU-seconds are the sum of the jobs' `CPUTimeRAW` below.
"##,
        )
        .about(
            "util",
            "A cluster of 64 nodes, a month of 30 days: 46 080 node-hours recorded. Jobs held nodes for 38 000 node-hours, nodes were down for 960 and in a maintenance reservation for 1 536 (a day of the whole cluster). What is its utilisation over the node-hours that were available for jobs, in per cent?",
            util,
            0.05,
            "%",
            &format!(
                "{}%: 38 000 ÷ (46 080 − 1 536 − 960) = 38 000 ÷ 43 584. The hours a node was down or in maintenance could not have run a job, so they leave the denominator.
\nThe tempting 82.47% is what `sreport -t percent` would show as Allocated, 38 000 ÷ 46 080, over all the time recorded. Both are honest; they answer different questions (how busy were the usable nodes, how much of the machine bought was used). Comparing one site's first with another's second is the mistake.",
                num(util, 2)
            ),
        )
        .hint("Take the down and maintenance hours out of the hours available.")
        .text(
            r##"
**Why 100% is not the goal.** Jobs arrive when people send them, not when nodes come free. Model the cluster as *c* nodes, each running one job at a time, jobs arriving at random at rate λ and lasting an exponential time of mean 1/μ, served in order of arrival: the **M/M/c** queue. Its occupation rate per node is ρ = λ ÷ (cμ), which is the utilisation. Adan and Resing's *Queueing Systems* (Eindhoven University of Technology, 2015), chapter 5, give the chance that an arriving job must wait, the **delay probability** or **Erlang C** (eq. 5.1):

Π_W = ((cρ)^c ÷ c!) × [(1 − ρ) Σ_{n=0}^{c−1} (cρ)^n ÷ n! + (cρ)^c ÷ c!]^(−1)

and the mean wait (eq. 5.3): **E(W) = Π_W × 1 ÷ (1 − ρ) × 1 ÷ (cμ)**. With one node, Π_W = ρ and E(W) = ρ ÷ (1 − ρ) × 1/μ: at 90% the wait is 9 job lengths, at 99% 99, and it grows without bound as ρ nears 1. The same arithmetic governs a model server answering requests (*Inference serving*). Their Table 5.1, c = 2 and ρ = 0.9 with mean service 1: Π_W = 0.85, E(W) = 4.26.

It is a model. Real jobs are not exponential (many end at their time limit, many fail in a minute), they ask for many nodes, not one, and Slurm does not serve in order of arrival: priorities and backfill (*Priority, fair share and backfill*) reorder the queue. Use Erlang C for the shape of the answer, how wait rises with load and falls with size, not for a site's minutes.
"##,
        )
        .about(
            "erlang2",
            "Two GPU nodes; jobs of 4 hours on average arrive at 0.4 an hour, at random. Model it as M/M/2. What is the mean wait, in hours?",
            w2,
            0.02,
            "h",
            &format!(
                "{} h. The load is ρ = 0.4 × 4 ÷ 2 = 0.8. For c = 2 the bracket of eq. 5.1 is (1 − ρ)(1 + 2ρ) + (2ρ)² ÷ 2 = 0.2 × 2.6 + 1.28 = 1.8, and (2ρ)² ÷ 2 = 1.28, so Π_W = 1.28 ÷ 1.8 = {}: {}% of jobs wait. Then E(W) = {} ÷ 0.2 ÷ (2 × 0.25 an hour) = {} h.
\nThe tempting 16 h is one node's formula, ρ ÷ (1 − ρ) × 4 h: two nodes at the same load wait less than one, since a job can take whichever frees first. The mean wait of the jobs that do wait is 1 ÷ (cμ − λ) = 1 ÷ 0.1 = 10 h; over every job, those that start at once included, it is {} h.",
                num(w2, 2),
                num(pw2, 4),
                num(pw2 * 100.0, 2),
                num(pw2, 4),
                num(w2, 2),
                num(w2, 2)
            ),
        )
        .hint("ρ = λ ÷ (cμ). For c = 2, Π_W simplifies to 2ρ² ÷ (1 + ρ).")
        .figure(
            fig("cap-queue"),
            "A cluster as an M/M/c queue, every number the model's: jobs of exponential length with a mean of 4 hours, each on one node, arriving at random, started in order of arrival. Pick the nodes and set the load, the utilisation ρ; the arrival rate follows, λ = ρc ÷ 4 h. The curves are Erlang C's mean wait for the four sizes on a log scale, the red line an hour. Under the plot, Erlang C's numbers and those of a seeded simulation of the same queue: 100 000 jobs after 10 000 that fill it up, each taking the node that frees first. At moderate loads, such as 2 nodes at 50 to 80% or 10 nodes at 80%, the two agree within a few per cent. Near full load on many nodes, such as 1 000 nodes at 99%, one run's mean wait can be off by a factor of two or more: by my reading, a queue that full drifts for longer than the run lasts. Press New seed to see how far.",
        )
        .goal(
            "over",
            "Keep 1 000 nodes and the model's jobs of 4 hours on average. Find the **lowest** load, on the slider's steps of 0.1%, at which the mean wait passes an hour.",
            fig("cap-queue"),
            "over=1",
            &format!(
                "{}%. There the mean wait is {} and {}% of jobs wait; at {}% it is {}. With jobs of 4 hours on average, a thousand nodes can, in the model, run full to within a third of a per cent before the average job waits an hour; the threshold moves with the job length, since the mean wait is proportional to it: with jobs of 24 hours it is {}%, with jobs of 1 hour no load up to 99.9% reaches it.
\nBut look at how steep the curve is: from 99.0% to 99.9% the wait grows nearly fifteenfold, in the model. The tempting answer is a round 95%: there the mean wait on 1 000 nodes is {}, and {}% of jobs never wait at all.",
                num(f64::from(over) / 10.0, 1),
                wait_text(mean_wait(1000, rho_of(over))),
                num(erlang_c(1000, rho_of(over)) * 100.0, 2),
                num(f64::from(over - 1) / 10.0, 1),
                wait_text(mean_wait(1000, rho_of(over - 1))),
                num(f64::from(over_for(1000, 24.0).unwrap_or(999)) / 10.0, 1),
                wait_text(mean_wait(1000, 0.95)),
                num((1.0 - erlang_c(1000, 0.95)) * 100.0, 1)
            ),
        )
        .hint("Pick 1 000 nodes, slide the load up to 99% and on in steps, watching the mean wait.")
        .choice(
            "pool",
            &format!(
                "At {}% load the 1 000 pooled nodes keep the mean wait near an hour. The same jobs are split into ten separate clusters of 100 nodes, each with a tenth of the arrivals. What happens to the mean wait?",
                num(f64::from(over) / 10.0, 1)
            ),
            &[
                &format!("It rises about elevenfold, to {}: each small cluster at the same utilisation queues far longer", wait_text(split)),
                "Nothing: the utilisation is the same, so the wait is the same",
                "It falls tenfold: each cluster has a tenth of the queue",
                "It becomes unbounded: a cluster of 100 cannot run at that load",
            ],
            0,
            &format!(
                "{}. Pick 100 nodes at the same load in the figure. In one big pool a job waits only until *any* of 1 000 nodes frees, and with jobs of 4 hours on 997 busy nodes one frees about every 14 seconds; in a cluster of 100 it waits for one of its own, about every 2.4 minutes, and an unlucky run of arrivals there cannot spill onto the idle nodes next door. This is why sites pool machines into one queue, and why a group's private corner of a cluster costs more waiting than its share of the nodes suggests. The other way round: for a mean wait within an hour, 100 nodes may run at most at {}%, 1 000 nodes at {}%. Size buys utilisation.
\nThe wait is not unbounded, since ρ is still below 1, and the utilisation alone does not set it: Erlang C depends on c.",
                wait_text(split),
                num(f64::from(under100) / 10.0, 1),
                num(f64::from(over - 1) / 10.0, 1)
            ),
        )
        .with(fig("cap-queue").set("load", 99.7))
        .text(
            r##"
**What Slurm records.** slurmdbd keeps a record of every job and every step (*Slurm from the inside: daemons and their state*), and `sacct` reads it. Ask for fields by name with `--format` (`-o`); `sacct --helpformat` lists them, here as 25.11.2 printed them on `laptopthree`, in part:

```
$ sacct --helpformat
Account             AdminComment        AllocCPUS           AllocNodes
AllocTRES           AssocID             AveCPU              AveCPUFreq
...
CPUTime             CPUTimeRAW          DBIndex             DerivedExitCode
Elapsed             ElapsedRaw          Eligible            End
...
MaxRSS              MaxRSSNode          MaxRSSTask          MaxVMSize
...
TimelimitRaw        TotalCPU            TRESUsageInAve      TRESUsageInMax
...
TRESUsageInMinTask  TRESUsageInTot      TRESUsageOutAve     TRESUsageOutMax
...
```

From the 25.11 page: `ElapsedRaw` is "The job's elapsed time in seconds" (`Elapsed` the same as days, hours, minutes and seconds); `CPUTimeRAW` is "Time used (Elapsed time * CPU count) by a job or step in cpu-seconds", so it counts allocated CPUs, not busy ones; `AllocTRES` the resources "allocated to the job/step after the job started running"; `ReqMem` "Minimum required memory for the job", "only from the job allocation, not the step"; `MaxRSS` "Maximum resident set size of all tasks in job"; `TRESUsageInTot` "Tres total usage in by all tasks in job". `State` is one of the codes the page lists (`COMPLETED`, `FAILED`, `TIMEOUT`, `OUT_OF_MEMORY`, `NODE_FAIL`, `CANCELLED`, `PREEMPTED` and others), with a `+` when it was cut to fit.

Two traps. Without `-j` or `--state`, `--starttime` "defaults to Midnight": a plain `sacct` shows today's jobs only. And `-X` (`--allocations`) shows the job lines without their steps, but "Without including steps, utilization statistics for job allocation(s) will be reported as zero": measured memory and CPU live on the step lines.

The same cluster (Run 25), one line a job, rows cut where marked:

```
$ sacct -a -X --starttime=2026-12-01 --format=JobID,User,Account,Partition,State,ExitCode,Elapsed,ElapsedRaw,CPUTimeRAW,AllocCPUS,ReqMem,AllocTRES%50,NodeList%25
JobID             User    Account  Partition      State ExitCode    Elapsed ElapsedRaw CPUTimeRAW  AllocCPUS     ReqMem                                          AllocTRES                  NodeList
------------ --------- ---------- ---------- ---------- -------- ---------- ---------- ---------- ---------- ---------- -------------------------------------------------- -------------------------
...
8                learn        lab        lab OUT_OF_ME+    0:125   00:00:02          2          4          2       200M                    billing=2,cpu=2,mem=200M,node=1               laptopthree
...
13               learn        lab        lab  COMPLETED      0:0   00:00:40         40         80          2       500M         billing=2,cpu=2,gres/gpu=1,mem=500M,node=1                 laptoptwo
...
19               learn        lab        lab  COMPLETED      0:0   00:00:02          2          8          4      1000M        billing=4,cpu=4,gres/gpu=2,mem=1000M,node=2       laptopone,laptoptwo
20               learn        lab        lab     FAILED      1:0   00:00:00          0          0          0       500M                                                                None assigned
...
```

Job 13 held 2 CPUs for 40 s: `CPUTimeRAW` 80. Job 19 spread 4 CPUs and 2 GPUs over two nodes. Job 20 failed before it was given a node and holds nothing. `billing` equals `cpu` on every line: with no billing weights set, Slurm bills the allocated CPUs. Asked without `-X`, job 13's lines were `13` and `13.batch`, with `TotalCPU` `00:00.007` and `MaxRSS` and `TRESUsageInTot` empty: by my reading these jobs mostly slept, for under a minute, and nothing was recorded there (why exactly was not looked into). The efficiency arithmetic on these fields, `seff`'s, is *Resources: cores, memory, GPUs, cgroups*'s.
"##,
        )
        .text(
            r##"
**Counting GPUs, and billing.** A **TRES** is a trackable resource. `AccountingStorageTRES` in `slurm.conf` names what is recorded; "By default Billing, CPU, Energy, Memory, Node, FS/Disk, Pages and VMem are tracked", so a GPU is not counted until a site adds `gres/gpu`, and "Setting gres/gpu will also set gres/gpumem and gres/gpuutil". The laptops' cluster has: `AccountingStorageTRES = cpu,mem,energy,node,billing,fs/disk,vmem,pages,gres/gpu,gres/gpumem,gres/gpuutil`.

The `billing` TRES is what fair share and billing limits count. A partition's `TRESBillingWeights` sets it; "By default, jobs are billed against the total number of allocated CPUs". `tres.html`'s example: with `TRESBillingWeights="CPU=1.0,Mem=0.25G,GRES/gpu=2.0,license/licA=1.5"`, a job of 1 CPU and 8 GB is billed (1 × 1.0) + (8 × 0.25) + (0 × 2.0) + (0 × 1.5) = 3.0, "stored as an integer and truncated if needed". With `PriorityFlags=MAX_TRES` the node-bound TRES count by their largest, MAX(1 × 1.0, 8 × 0.25, 0 × 2.0) = 2.0: the same shape as LUMI's slice rule, by my reading, though LUMI's page does not say how it is configured.

The reports, with `-t` for the unit (`Seconds`, `Minutes` by default, `Hours`, `Percent` and mixes) and `--tres` for the resource ("By default CPU resource use is reported"). All three of these only read, and each ran on `laptopthree` (Run 25). The two reports showed 0 CPU-hours for every account and user: the day's 304 CPU-seconds round away. `sshare` showed `RawUsage` 0 and `LevelFS` `inf`, which its page gives to associations "with no usage": the fair-share counter held none of those seconds. Why was not found: the cluster runs `PriorityType = priority/multifactor` with the 7-day half-life, which keeps usage, and the same zeros came back 80 minutes later (Run 32). The commands:

```
sreport -t hours cluster AccountUtilizationByUser start=2026-12-01 end=2026-12-11
sreport -t hours user topusage start=2026-12-01 end=2026-12-11
sshare -a -l
```

`AccountUtilizationByUser` lists each account's use with its users under it; `user topusage` "Displays the top users on a cluster", 10 by default (`TopCount=`). `sshare -l` shows each association's shares, `RawUsage` ("The number of tres-seconds (cpu-seconds if TRESBillingWeights is not defined)", decayed with `PriorityDecayHalfLife`), `EffectvUsage`, `FairShare` and `LevelFS`: the numbers of *Priority, fair share and backfill*, which this lesson does not derive again.
"##,
        )
        .figure(
            fig("cap-report"),
            "A month of accounting for the two accounts, every job and number the model's: one node of 8 GPUs, 64 cores and 512 GB; five users, each running jobs of one shape (GPUs, cores, memory, minutes, count) at a mean GPU utilisation. Allocated GPU-hours are GPUs × Elapsed; used are those × the utilisation. Three billing rules give the billing TRES of a job, counted in GPU-hours: **per GPU**, the GPUs (`TRESBillingWeights=GRES/gpu=1`); **per slice**, the largest of the GPUs, the cores in slices of 8 and the memory in slices of 64 GB, LUMI's `small-g` rule with LUMI's slices but without its factor of 0.5; **per node**, 8 whatever is asked, LUMI's `standard-g` rule in this unit. Shares are equal, so an account is over its fair share above 50% of the billed usage; the budgets, 3 000 and 800 billed GPU-hours, are the model's, and usage is not decayed within the month. In the user reports, press a user to see one of their jobs' `AllocTRES` with its `billing`.",
        )
        .goal(
            "thrice",
            "In the efficiency report, find the rule and the user that is billed exactly **three times** the GPU-hours used, and press that user.",
            fig("cap-report"),
            "thrice=1",
            "`bram` under the per-slice rule. His jobs ask for 2 GPUs, 24 cores and 192 GB: three slices of cores and three of memory, so each hour is billed 3 GPU-hours while his GPUs are busy half the time, 2 × 0.5 = 1 used. 3 ÷ 1 = 3. Of the 15 pairs of user and rule, his is the only 3.
\n`daan` is the outline's case, four GPUs asked and one used: billed 4 times what he used under the per-GPU and per-slice rules, 8 times per node. His fix is in his request; `bram`'s is in his cores and memory, three slices of each, which nobody else can use. The tempting `eva`, billed 3 GPU-hours an hour for her 192 GB on one GPU, uses only 40% of that GPU: 7.5 times. Per node, every small job is billed for 8 GPUs, `anouk`'s one-GPU sweeps 10.67 times what they use: the cost of a partition that allocates whole nodes (*A job, a queue, a partition*).",
        )
        .hint("Pick Efficiency and look at the last column for each rule. The memory and cores of a job matter only under one rule.")
        .goal(
            "overshare",
            "In the account report, find the billing rule under which an account is **over its fair share** of usage and yet **within its budget**.",
            fig("cap-report"),
            "overshare=1",
            "Per GPU: `vision` has 728 of the 1 218 billed GPU-hours, 59.77%, over its half, and is within its budget of 800. Per slice it is over both (904, 62.82%): `eva`'s memory slices push it past the budget. Per node, `mobility` is over its share (3 560, 64.21%) and its budget of 3 000, and `vision` is under its share but over its budget (1 984).
\nTwo lessons. Fair share and a budget measure different things: fair share compares an account with its siblings over the last weeks, so an account can be over it and still have money, and Slurm then only lowers its priority; a budget is a limit on the total. And the billing rule decides both: the same jobs make a different account the heavy user under a different rule, because Slurm's usage is counted in the `billing` TRES whenever weights are set.",
        )
        .hint("Pick By account and try each rule; read the line under each account.")
        .text(
            r##"
**Real budgets.** A European project does not pay euros per job; it is granted units for a period, and the site counts them down.

- **LUMI** (its "Billing policy" page, read 10 December 2026): compute "in units of CPU-core-hours for CPU nodes, and in GPU-hours for GPU nodes", storage "in units of TB-hours"; `lumi-allocations` "will report the CPU-core-hours and GPU-hours allocated and consumed for all the projects you are a part of". The compute rules are those of *A job, a queue, a partition*. Storage: the main LUMI-P "billed directly as" volume × time; flash, LUMI-F, "billed at a 3x rate"; object storage, LUMI-O, at 0.25. The page's example: 1.2 TB for 4 days is 1.2 × 24 × 4 = 115.2 TB-hours on LUMI-P and 345.6 on LUMI-F.
- **Snellius** counts in SBU, one thin-node core for an hour (the NWO call quoted in *A job, a queue, a partition*). SURF's pages with the weights per partition and GPU answer with HTTP 401 without a login, so no weight is given here. The Vrije Universiteit's page on Snellius costs and access (last modified 6 July 2026, read the same day) gives the university's rules on that date: its researchers "can request up to 500.000 CPU and/or 300.000 GPU SBUs per person, per year" under the university's contract with SURF, starting with "the default 50.000", and projects "involving more than 1.000.000 CPU and/or GPU SBUs" should apply for "an NWO Large Compute applications grant". NWO's own call page could not be opened here.
- **EuroHPC** (its "Access Policy and FAQ"): the Joint Undertaking manages "from 35% for petascale systems up to 50% of pre-exascale and exascale systems total capacity" through calls (Extreme Scale, Regular, AI for Science and Collaborative EU Projects, Development, Benchmark), and users commit to "produce and submit a report after completion of a resource allocation".

**A published utilisation.** CINECA, which runs Leonardo, publishes both numbers for 2025 (its "Hardware Utilization" page, hpc-dev.cineca.it/services/service-statistics/hardware-utilization/, read 10 December 2026): "The overall availability in 2025 on average has been of 95%." and "The overall utilization has been on average of about 73%." It does not say whether the 73% is of all the time or only of the available time; if the latter, the machine was busy about 0.73 × 0.95 = 69% of all its hours (my arithmetic). Ask for the denominator before comparing.
"##,
        )
        .number(
            "lumi",
            "On LUMI's `small-g`, a job allocates 2 GCDs, 32 CPU cores and 100 GB of memory for 12 hours. How many GPU-hours is it billed?",
            24.0,
            "GPU-hours",
            "24. The rule: max(⌈cores ÷ 8⌉, ⌈memory ÷ 64 GB⌉, GCDs) × hours × 0.5 = max(4, 2, 2) × 12 × 0.5. The cores set the bill: 32 cores are four slices of 8, twice the GCDs asked.
\nThe tempting 12 counts the GCDs only, 2 × 12 × 0.5; the page's own advice, at most 7 cores and 60 GB a GCD, would have billed exactly that. The tempting 48 forgets the 0.5: on LUMI a GPU-hour is a whole MI250X module of two GCDs. And on `standard-g` the same job would bill a whole node: 4 × 12 = 48.",
        )
        .hint("Slices of 8 cores, slices of 64 GB, GCDs: take the largest, then hours and the factor 0.5.")
        .text(
            r##"
**Users, accounts and limits.** Slurm's policy hangs on **associations**: in `resource_limits.html`'s words, "a 4-tuple consisting of the cluster name, account, user and (optionally) the Slurm partition". `sacctmgr` creates them (cluster, then accounts, then users: "You must define clusters before you add accounts and you must add accounts before you can add users", says `accounting.html`) and sets their limits. On `laptopthree`:

```
$ sacctmgr show assoc format=Cluster,Account,User,Partition,Share,GrpTRES,GrpTRESMins,MaxJobs,MaxWall,QOS
   Cluster    Account       User  Partition     Share       GrpTRES   GrpTRESMins MaxJobs     MaxWall                  QOS
---------- ---------- ---------- ---------- --------- ------------- ------------- ------- ----------- --------------------
   homelab       root                               1                                                               normal
   homelab       root       root                    1                                                               normal
   homelab        lab                               1                                                               normal
   homelab        lab      learn                    1                                                               normal
   homelab        lab      other                    1                                                               normal
```

No limits. The ones a site sets most, from the 25.11 pages (the commands **not run**: they change the cluster):

```
sacctmgr modify account where name=vision set GrpTRESMins=billing=48000
sacctmgr modify user where name=daan account=vision set MaxJobs=4 MaxWall=1-00:00:00
```

- `GrpTRESMins`: "The total number of TRES minutes that can possibly be used by past, present and future jobs running from an association and its children". When reached, "all running jobs with that TRES in this group will be killed, and no new jobs will be allowed to run". But: "This usage is decayed (at a rate of PriorityDecayHalfLife)". A budget written as `GrpTRESMins` with the default 7-day half-life forgets old use: under a steady burn the counter settles near a day's use × 7 ÷ ln 2, about 10.1 days of it, so the limit caps roughly the last ten days' use, not the grant's total, and a project that spreads its hours out never meets it (`billing=48000` minutes, 800 hours, trips only above about 79 billed hours a day); sites that sell hours set `PriorityDecayHalfLife=0` with a `PriorityUsageResetPeriod`, or a QOS with the `NoDecay` flag, which "will act as a time-limited quota".
- `MaxJobs`: running jobs at once; `MaxWall`: "Maximum wall clock time each job can use in this association".
- None of it is enforced unless `AccountingStorageEnforce` includes `limits` ("This will enforce limits set to associations").

**Leaving.** When someone leaves, remove the association: "When an association is deleted, all running or pending jobs which belong to that association are immediately canceled". The record stays: "In most cases, removed entities are preserved in the Slurm database, but flagged as deleted", and their usage "will be rolled into its parent". The account on the login node is another matter: an account that outlives its owner is a credential nobody watches, *Security on a shared machine*'s subject.
"##,
        )
        .figure(
            fig("cap-budget"),
            "A project's year, every number the model's: 20 000 GPU-hours granted; a fine-tune takes 4 GPUs for 10 hours (40 GPU-hours), a sweep trial 1 GPU for an hour, the nightly build 2 GPUs for an hour and a half every night of 365. The burn is spread evenly over twelve equal months. The accent line is what is spent; the red line the grant, the dashed line 90% of it, a dot where the grant runs out. With **decayed usage** on, the plain line is what a `GrpTRESMins` counter would hold under Slurm's default `PriorityDecayHalfLife` of 7 days, with the burn spread over the days and decayed continuously (the model's simplification of Slurm's per-period decay).",
        )
        .goal(
            "margin",
            "Keep 4 fine-tunes a month and the nightly build. Find the **most** sweep trials a month, on the slider's steps of 50, for which the grant lasts the year with at least 10% left.",
            fig("cap-budget"),
            "margin=1",
            &format!(
                "{}. The year then burns 12 × (4 × 40 + 1 200) + 3 × 365 = 17 415 GPU-hours, leaving 12.9%; at 1 250 it burns 18 015, leaving 9.9%, just short. As the figure starts, 2 000 trials a month burn 27 015 a year and the grant runs out after 20 000 ÷ (27 015 ÷ 12) = 8.88 months.
\nTurn on the decayed usage: at the starting burn of 74 GPU-hours a day the counter levels off near {} GPU-hours, the day's burn × 7 ÷ ln 2, far below 20 000. By my reading, a grant entered as `GrpTRESMins` on a cluster with the default decay would never stop this project; only the site's own count would. That is why the budget lives in a separate tool on real sites (`lumi-allocations` on LUMI) or in a limit that does not decay.",
                most_sweeps(4, true),
                whole(Budget::new(&fig("cap-budget")).level())
            ),
        )
        .hint("The year's burn is 12 × (fine-tunes × 40 + trials) + 1 095. It must stay at or under 18 000.")
        .text(
            r##"
**Energy.** A site pays for electricity at the meter, and the meter sees more than the nodes. **PUE**, power usage effectiveness, is the facility's power over the IT equipment's: 1.0 would mean no power at all for cooling and losses. CSC on LUMI's data centre in Kajaani (its news item of 25 April 2023): "LUMI's PUE value with excess heat utilization is 1.24 and without 1.04", higher with reuse "because the priming of the heat with heat pumps will consume energy"; the heat provides "20% of Kajaani's annual district heat". So a PUE alone does not rank sites. A rack of GPUs is a large load: NVIDIA's DGX GB200 user guide (updated 17 September 2026) says of its rack, whose compute trays are liquid-cooled, "The rack power consumption is approximately 120kW". The datacentre course's *Cooling: air, liquid, and what limits density* follows that heat out of the room.

Per job, Slurm can record energy: `AcctGatherEnergyType` picks a plugin (`acct_gather_energy/rapl`, `ipmi`, `pm_counters`, `xcc`, or `gpu`, "Only available for rsmi at present", that is AMD GPUs), and `sacct`'s `ConsumedEnergy` is in joules. But collection "takes place on the node level, hence only in case of exclusive job allocation the energy consumption measurements will reflect the job's real consumption". The laptops' cluster has `AcctGatherEnergyType = (null)`: nothing is collected. For NVIDIA GPUs the counters of *GPU health: errors, temperatures, throttling* (`nvidia-smi`'s `power.draw`, or DCGM) give a GPU's power, and power × time is energy.
"##,
        )
        .figure(
            fig("cap-energy"),
            "A rack of 8 GPU nodes, every number the model's: a busy node draws 10 kW, an idle node 1.2 kW, a node switched off nothing. You set the share of node-time busy, the PUE, the price of a kWh (the model's, not a tariff) and the share of idle node-time switched off. IT power is 8 × (busy share × 10 + idle share × on × 1.2) kW; at the meter it is that × PUE; a month is 30 days. One fine-tune is half a busy node, 4 of its 8 GPUs, for 10 hours.",
        )
        .goal(
            "pue",
            "At 60% busy, switching off half the idle node-time at a PUE of 1.40 lowers the meter to 69.89 kW. Leave every node on and find the **highest** PUE, on the slider's steps, at which the rack draws no more than that.",
            fig("cap-energy"),
            "pue=1",
            "1.34: 51.84 kW × 1.34 = 69.47 kW; at 1.35 it is 69.98, just over. Switching off half the idle nodes saves 8 × 0.4 × 0.5 × 1.2 = 1.92 kW of IT power, worth 1.40 × 49.92 ÷ 51.84 = 1.348 in PUE: about 0.05.
\nThe trade depends on the load. At 30% busy the same switch-off is worth a PUE of 1.25, at 90% only 1.39: idle power matters most on an idle cluster. Note what a lower PUE cannot do: it scales the whole bill, busy and idle alike, while switching nodes off removes only waste, and costs a boot when the queue fills (*Booting over the network*).",
        )
        .hint("Set the idle switch-off to 0, keep 60% busy, and lower the PUE until the meter's kW is at or under 69.89.")
        .about(
            "kwh",
            "At the figure's start, 60% busy, every node on, a PUE of 1.40 and 0.20 euro a kWh, what does the rack cost in a month of 30 days, in euros?",
            start.euros(),
            5.0,
            "euros",
            &format!(
                "About {} euros. IT power 8 × (0.6 × 10 + 0.4 × 1.2) = 51.84 kW; × 1.40 = 72.58 kW at the meter; × 720 h = {} kWh; × 0.20 = {} euros. One fine-tune is 0.5 × 10 kW × 10 h × 1.40 = {} kWh, {} euros.
\nThe tempting 7 465 euros leaves out the PUE: it is the IT power's bill alone, and the meter is 40% higher. The prices and powers are the model's; the arithmetic is the same at any.",
                whole(start.euros()).replace('\u{202f}', " "),
                whole(start.kwh()).replace('\u{202f}', " "),
                num(start.euros(), 2),
                num(start.job_kwh(), 0),
                num(start.job_kwh() * 0.2, 2)
            ),
        )
        .hint("kW at the meter = IT kW × PUE; kWh = kW × hours; euros = kWh × price.")
        .text(
            r##"
**Forecasting demand.** The queue's history is the best forecast a site has. Monthly `sreport` with Allocated and Planned (time eligible jobs waited for nodes) shows both what ran and what wanted to; pending time per account (`sacct`'s `Planned`, "derived from how long a job was waiting from eligible time to when it started or was cancelled") shows who waited. A trend in Allocated plus Planned, the grants coming in (LUMI's and Snellius's allocations are known months ahead) and the curve of the first figure say when to buy: by my reading, buy before the load you expect passes where the mean wait you promise breaks, since near that point a few per cent more work multiply the wait. Count the time a purchase takes to arrive and burn in (*Failure: what breaks, how often, how to tell*).
"##,
        )
        .text(
            "**What you can do now**

- Compute a cluster's utilisation from node-hours, say which denominator a number uses, and read `sreport cluster utilization`'s six parts.
- Compute Erlang C's chance of waiting and mean wait for a small cluster by hand, and say why a cluster near full makes jobs wait and why one large pool waits less than several small ones.
- Read `sacct` with `--format`, `--starttime` and `-X`, knowing what `Elapsed`, `CPUTimeRAW`, `AllocTRES`, `ReqMem`, `MaxRSS` and `State` hold, and find GPUs in the accounting with `AccountingStorageTRES` and `--tres`.
- Bill a job under LUMI's rules and a partition's `TRESBillingWeights`, and find the user billed far beyond what was used.
- Plan a year's grant, and say why `GrpTRESMins` with decay is not a budget.
- Set association limits with `sacctmgr`, and offboard a user.
- Put a rack's power into kWh and euros at a stated PUE and price.

Next: the lab.",
        )
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer as Asked, Step as Stage};

    use super::*;

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("operations.capacity.{key}");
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
                Stage::Text { body } | Stage::Do { body } => body.clone(),
                Stage::Figure { caption, .. } => caption.clone(),
                Stage::Question(q) => format!("{}\n{}", q.prompt, q.explain),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn near(x: f64, want: f64, tol: f64) -> bool {
        (x - want).abs() <= tol
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = capacity();
        let steps = &lesson.steps;
        assert_eq!(steps.len(), 24);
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
            ["cap-queue", "cap-report", "cap-budget", "cap-energy"]
        );
        let Some(Stage::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the lab."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        assert!(!texts(&lesson).contains('\u{2014}'), "an em dash");
    }

    #[test]
    fn erlang_c_is_the_books() {
        // Adan and Resing, Table 5.1: c = 2, ρ = 0.9, mean service 1.
        assert!(near(erlang_c(2, 0.9), 0.85, 0.005));
        assert!(near(erlang_c(2, 0.9) / 0.1 / 2.0, 4.26, 0.005));
        assert!(near(erlang_c(10, 0.9), 0.67, 0.005));
        // One server: Π_W = ρ.
        assert!(near(erlang_c(1, 0.9), 0.9, 1e-12));
        // c = 2 in closed form: 2ρ² / (1 + ρ).
        for i in 1..100 {
            let r = f64::from(i) / 100.0;
            assert!(near(erlang_c(2, r), 2.0 * r * r / (1.0 + r), 1e-12));
        }
        // The question: ρ = 0.8 on 2 nodes, 4-hour jobs.
        assert!(near(erlang_c(2, 0.8), 0.7111, 0.00005));
        assert!(near(mean_wait(2, 0.8), 7.11, 0.005));
        let (v, t) = asked(&capacity(), "erlang2");
        assert!(near(v, 7.11, 0.005) && t > 0.0);
        assert!(near(1.0 / (2.0 * 0.25 - 0.4), 10.0, 1e-9));
        // Over the slider's whole space: the wait rises with load and falls
        // with size.
        for c in SIZES {
            for l in 500..999 {
                assert!(mean_wait(c, rho_of(l + 1)) > mean_wait(c, rho_of(l)));
            }
        }
        for pair in SIZES.windows(2) {
            for l in 500..=999 {
                assert!(mean_wait(pair[1], rho_of(l)) < mean_wait(pair[0], rho_of(l)));
            }
        }
    }

    #[test]
    fn the_queue_numbers_are_the_texts() {
        assert_eq!(first_over(1000), 997);
        // The threshold moves with the job length.
        assert_eq!(over_for(1000, 24.0), Some(987));
        assert_eq!(over_for(1000, 1.0), None);
        assert!(mean_wait(1000, 0.999) / JOB_H < 1.0);
        assert!(near(mean_wait(1000, 0.997), 1.18, 0.005));
        assert!(near(mean_wait(1000, 0.996) * 60.0, 51.1, 0.05));
        assert!(near(erlang_c(1000, 0.997) * 100.0, 88.69, 0.005));
        assert_eq!(last_under(100), Some(972));
        assert_eq!(last_under(1000), Some(996));
        assert!(near(mean_wait(100, 0.997), 12.85, 0.005));
        assert!(near(
            mean_wait(100, 0.997) / mean_wait(1000, 0.997),
            10.9,
            0.05
        ));
        let steep = mean_wait(1000, 0.999) / mean_wait(1000, 0.990);
        assert!((14.0..15.0).contains(&steep), "{steep}");
        assert!(near(mean_wait(1000, 0.95) * 3600.0, 19.66, 0.005));
        assert!(near((1.0 - erlang_c(1000, 0.95)) * 100.0, 93.17, 0.005));
        // The gaps between nodes freeing: 4 h over 997 busy nodes, and over
        // 99.7 busy nodes of 100, in seconds and minutes.
        assert!(near(JOB_H * 3600.0 / 997.0, 14.44, 0.005));
        assert!(near(JOB_H * 60.0 / 99.7, 2.41, 0.005));
        let all = texts(&capacity());
        for want in [
            "the mean wait on 1 000 nodes is 19.7 s, and 93.2% of jobs never wait",
            "over every job, those that start at once included, it is 7.11 h",
            "99.7%. There the mean wait is 1.18 h and 88.69% of jobs wait",
            "with jobs of 24 hours it is 98.7%",
            "Keep 1 000 nodes and the model's jobs of 4 hours on average",
            "at 99.6% it is 51.1 min",
            "12.85 h",
            "at most at 97.2%, 1 000 nodes at 99.6%",
            "7.11 h",
            "0.7111",
            "87.19%",
            "Π_W = 0.85, E(W) = 4.26",
        ] {
            assert!(all.contains(want), "{want}");
        }
    }

    #[test]
    fn the_simulation_matches_the_formula_where_the_caption_says() {
        for (c, rho) in [(2, 0.5), (2, 0.8), (10, 0.8)] {
            for seed in 1..=3 {
                let (share, wait) = simulate(c, rho, seed);
                assert!(
                    near(share, erlang_c(c, rho), 0.02),
                    "{c} {rho} {seed}: {share}"
                );
                let w = mean_wait(c, rho);
                assert!(
                    (wait - w).abs() / w <= 0.05,
                    "{c} {rho} {seed}: {wait} against {w}"
                );
            }
        }
        // Near full on many nodes, runs scatter by more than a factor of 2.
        let waits: Vec<f64> = (1..=4).map(|s| simulate(1000, 0.99, s).1).collect();
        let hi = waits.iter().copied().fold(0.0, f64::max);
        let lo = waits.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(hi / lo > 2.0, "{waits:?}");
    }

    #[test]
    fn the_queue_figure_reaches_its_goal() {
        let lesson = capacity();
        let (mut f, g) = goal(&lesson, "over");
        assert!(!f.reached(&g));
        f.act(&set("load", 99.6));
        assert!(!f.reached(&g));
        f.act(&set("load", 99.8));
        assert!(!f.reached(&g), "99.8 is over but not the lowest");
        f.act(&set("load", 99.7));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("1.18 h"), "{}", f.readout());
        f.act(&press("seed"));
        assert!(f.reached(&g));
        f.act(&choose("nodes", 2));
        assert!(!f.reached(&g));
        assert!(f.readout().contains("12.85 h"), "{}", f.readout());
        let q = question(&lesson, "pool");
        let Asked::Choice { options, correct } = &q.answer else {
            panic!("pool is a choice");
        };
        assert!(options[*correct].contains("12.85 h"));
    }

    #[test]
    fn the_reports_are_the_texts() {
        let hours: Vec<f64> = KINDS.iter().map(Kind::hours).collect();
        assert_eq!(hours, [400.0, 45.0, 40.0, 120.0, 88.0]);
        let alloc: f64 = KINDS.iter().map(Kind::gpu_hours).sum();
        assert!(near(alloc, 1218.0, 1e-9));
        // Exactly one pair of user and rule is billed three times its use.
        let mut threes = Vec::new();
        for rule in 0..RULES.len() {
            for (i, k) in KINDS.iter().enumerate() {
                if (k.ratio(rule) - 3.0).abs() < 1e-9 {
                    threes.push((rule, i));
                }
            }
        }
        assert_eq!(threes, [(1, 1)]);
        // bram's cores and memory are three slices each: lowering either
        // alone leaves him billed 3 per hour.
        let bram = KINDS[1];
        assert_eq!((bram.cores.div_ceil(8), bram.mem_gb.div_ceil(64)), (3, 3));
        let less_mem = Kind { mem_gb: 64, ..bram };
        let fewer_cores = Kind { cores: 8, ..bram };
        assert_eq!((less_mem.billing(1), fewer_cores.billing(1)), (3, 3));
        // A decaying GrpTRESMins of 800 hours trips only above about 79
        // billed hours a day.
        let tau = HALF_LIFE_DAYS / std::f64::consts::LN_2;
        assert!(near(800.0 / tau, 79.2, 0.05));
        assert!(near(KINDS[3].ratio(0), 4.0, 1e-9) && near(KINDS[3].ratio(1), 4.0, 1e-9));
        assert!(near(KINDS[3].ratio(2), 8.0, 1e-9));
        assert!(near(KINDS[4].ratio(1), 7.5, 1e-9));
        assert!(near(KINDS[0].ratio(2), 10.67, 0.005));
        // The accounts.
        let billed: Vec<[f64; 2]> = (0..3)
            .map(|r| [account_billed(0, r), account_billed(1, r)])
            .collect();
        assert_eq!(billed, [[490.0, 728.0], [535.0, 904.0], [3560.0, 1984.0]]);
        assert!(near(usage_share(1, 0) * 100.0, 59.77, 0.005));
        assert!(near(usage_share(1, 1) * 100.0, 62.82, 0.005));
        assert!(near(usage_share(0, 2) * 100.0, 64.21, 0.005));
        let fits: Vec<_> = (0..3)
            .flat_map(|r| (0..2).map(move |a| (r, a)))
            .filter(|(r, a)| over_but_within(*a, *r))
            .collect();
        assert_eq!(fits, [(0, 1)]);
        assert!(usage_share(1, 2) < 0.5 && account_billed(1, 2) > BUDGETS[1]);
        // The tempting slip of the kwh question: no PUE.
        assert!(near(51.84 * 720.0 * 0.2, 7464.96, 1e-6));
    }

    #[test]
    fn the_report_figure_reaches_its_goals() {
        let lesson = capacity();
        let (mut f, g) = goal(&lesson, "thrice");
        assert!(!f.reached(&g));
        f.act(&choose("report", 3));
        f.act(&hit("user:1"));
        assert!(!f.reached(&g), "per node bram is 8");
        f.act(&choose("rule", 1));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(
            f.draw()
                .contains("billing=3,cpu=24,gres/gpu=2,mem=192G,node=1")
        );
        f.act(&hit("user:4"));
        assert!(!f.reached(&g));
        let (mut f, g) = goal(&lesson, "overshare");
        assert!(!f.reached(&g));
        f.act(&choose("report", 1));
        assert!(!f.reached(&g), "per node nobody fits");
        f.act(&choose("rule", 1));
        assert!(!f.reached(&g));
        f.act(&choose("rule", 0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.draw().contains("over its share, within its budget"));
    }

    #[test]
    fn the_budget_is_the_texts() {
        assert_eq!(most_sweeps(4, true), 1200);
        assert!(near(yearly(4, 1200, true), 17_415.0, 1e-9));
        assert!(near(yearly(4, 1250, true), 18_015.0, 1e-9));
        let start = Budget::new(&fig("cap-budget"));
        assert!(near(start.year(), 27_015.0, 1e-9));
        assert!(near(start.months(), 8.88, 0.005));
        assert!(near(start.year() / 365.0, 74.0, 0.05));
        assert!(near(start.level(), 747.0, 1.0));
        // The counter never nears the grant at any setting.
        let mut b = start.clone();
        b.tunes = 10;
        b.sweeps = 3000;
        assert!(b.level() < 0.2 * GRANT);
        let (mut f, g) = goal(&capacity(), "margin");
        assert!(!f.reached(&g));
        f.act(&set("sweeps", 1250.0));
        assert!(!f.reached(&g));
        f.act(&set("sweeps", 1200.0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("12.9% to spare"), "{}", f.readout());
        f.act(&press("decay"));
        assert!(f.reached(&g), "the counter does not move the goal");
        f.act(&press("nightly"));
        assert!(!f.reached(&g));
    }

    #[test]
    fn the_energy_is_the_texts() {
        assert!(near(it_kw(60, 0), 51.84, 1e-9));
        assert!(near(it_kw(60, 50), 49.92, 1e-9));
        assert!(near(it_kw(60, 50) * 1.4, 69.888, 1e-9));
        assert_eq!(equal_pue(60), Some(134));
        assert!(near(it_kw(60, 0) * 1.34, 69.47, 0.005));
        assert!(near(it_kw(60, 0) * 1.35, 69.98, 0.005));
        assert!(near(1.4 * it_kw(30, 50) / it_kw(30, 0), 1.25, 0.005));
        assert!(near(1.4 * it_kw(90, 50) / it_kw(90, 0), 1.39, 0.005));
        // The worth of switching off falls as the load rises.
        for l in (0..100_u32).step_by(5) {
            assert!(it_kw(l, 50) / it_kw(l, 0) < it_kw(l + 5, 50) / it_kw(l + 5, 0));
        }
        let start = Energy::new(&fig("cap-energy"));
        assert!(near(start.kwh(), 52_254.72, 1e-6));
        assert!(near(start.euros(), 10_450.94, 0.005));
        assert!(near(start.job_kwh(), 70.0, 1e-9));
        let (v, t) = asked(&capacity(), "kwh");
        assert!(near(v, 10_450.94, 0.005) && t > 0.0);
        let (mut f, g) = goal(&capacity(), "pue");
        assert!(!f.reached(&g));
        f.act(&set("pue", 1.35));
        assert!(!f.reached(&g));
        f.act(&set("pue", 1.34));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&set("off", 50.0));
        assert!(!f.reached(&g));
    }

    #[test]
    fn the_other_numbers_are_computed() {
        let (v, _) = asked(&capacity(), "util");
        assert!(near(v, 87.19, 0.005));
        assert!(near(38_000.0 / 46_080.0 * 100.0, 82.47, 0.005));
        assert!(near(64.0 * 720.0, 46_080.0, 1e-9));
        // The run's sreport: the parts add up; 32 CPUs and 2 GPUs.
        let cpu: [u32; 5] = [304, 688, 0, 719_436, 308];
        let gpu: [u32; 5] = [95, 86, 0, 44_865, 0];
        assert_eq!(cpu.iter().sum::<u32>(), 720_736);
        assert_eq!(gpu.iter().sum::<u32>(), 45_046);
        let reported: Vec<u32> = [(720_736, 32), (45_046, 2)]
            .iter()
            .map(|(r, n)| r / n)
            .collect();
        assert_eq!(reported, [22_523, 22_523]);
        assert!(near(22_523.0 / 3600.0, 6.26, 0.005));
        assert!(near(304.0 / 720_736.0 * 100.0, 0.042, 0.0005));
        assert!(near(95.0 / 45_046.0 * 100.0, 0.21, 0.005));
        // The run's CPUTimeRAW column sums to the allocated seconds.
        let raw = [
            30, 18, 4, 0, 0, 4, 4, 4, 4, 2, 2, 2, 80, 10, 10, 62, 40, 12, 8, 0, 8, 0, 0,
        ];
        assert_eq!(raw.iter().sum::<u32>(), 304);
        // LUMI: small-g and storage.
        let (v, _) = asked(&capacity(), "lumi");
        let slices = [32_u32.div_ceil(8), 100_u32.div_ceil(64), 2];
        let most = slices.iter().copied().max().unwrap_or(0);
        assert!(near(v, f64::from(most) * 12.0 * 0.5, 1e-9));
        assert!(near(1.2 * 24.0 * 4.0, 115.2, 1e-9));
        assert!(near(3.0 * 1.2 * 24.0 * 4.0, 345.6, 1e-9));
        // tres.html's example.
        assert!(near(1.0 + 8.0 * 0.25, 3.0, 1e-9));
        // The decayed counter's level: a day's burn × 7 / ln 2 days.
        assert!(near(HALF_LIFE_DAYS / std::f64::consts::LN_2, 10.1, 0.005));
    }

    #[test]
    fn drawings_hold_what_they_should() {
        let q = Queue::new(&fig("cap-queue"));
        assert!(q.draw().contains("Erlang C:") && q.draw().contains("Simulated, seed 1"));
        assert!(
            q.readout().contains("1\u{202f}000 nodes at 95% load"),
            "{}",
            q.readout()
        );
        let r = Report::new(&fig("cap-report"));
        assert!(r.draw().contains("Available: 1 node of 8 GPUs"));
        let b = Budget::new(&fig("cap-budget").set("decay", 1));
        assert!(b.draw().contains("decayed usage, flat near 747"));
        let e = Energy::new(&fig("cap-energy"));
        assert!(e.draw().contains("72.58 kW at the meter"), "{}", e.draw());
        for f in [
            Box::new(q) as Box<dyn Figure>,
            Box::new(r),
            Box::new(b),
            Box::new(e),
        ] {
            assert!(!f.draw().contains("NaN") && !f.draw().contains("inf"));
        }
    }
}
