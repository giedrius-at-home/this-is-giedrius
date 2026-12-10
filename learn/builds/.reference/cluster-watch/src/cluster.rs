//! GIVEN: a simulated cluster and a fault injector. You do not write this
//! module.
//!
//! Sixteen nodes, `node01` to `node16`, each with one GPU, and a Slurm-like
//! controller, in virtual time. Each node serves a page in the text format
//! (as node_exporter and a GPU exporter would, merged), the controller
//! another; [`Cluster::scrape`] returns the page a scrape at a time would
//! get, or a failure. Everything is drawn from the seed, so a seed is the
//! same cluster on every machine and in every test.
//!
//! **Everything here is the model's choice**, sized so that a good rule can
//! tell a fault from a healthy day and a naive one cannot; none of these
//! numbers is a measurement of a real machine. The model, as `README.md`
//! states it:
//!
//! - The state moves in steps of 15 s. A node's load follows a daily cycle
//!   (between about 0.1 and 0.6, each node at its own phase), with bursts
//!   of +0.4 lasting 10 to 40 minutes, about four a day, and noise.
//! - CPU: `node_cpu_busy_seconds_total`, 64 cores busy at the load.
//! - Memory (256 GiB): used is 10% plus 60% of the load, ±2%, so
//!   available never falls under 28% on a healthy node.
//! - Disk (`/scratch`, 3.84 TB): bursts write 4% of it an hour, the rest of
//!   the time 0.5% an hour; a purge brings used back to about 35% whenever
//!   it reaches 70%, so at least 30% is always free.
//! - Network (`ib0`): a carrier change pair (a flap) about once in 20 days,
//!   and a receive error now and then.
//! - Clock: `node_timex_offset_seconds` within ±0.5 ms, with a step of up to
//!   ±3 ms about once in 10 days that the time daemon corrects within
//!   minutes.
//! - GPU: temperature heads for 32 °C plus 50 °C times the load, ±2 °C (so
//!   at most 84 °C), reported in whole degrees, and a sensor glitch of
//!   +12 °C in about one scrape in 2 000; the SM clock is 1 980 MHz under
//!   load and 210 MHz idle; power 50 W plus 250 W times the load. Above
//!   87 °C, the model's slowdown temperature, the clock drops to 1 095 MHz
//!   and `gpu_throttle_seconds_total{reason="thermal"}` counts the time.
//!   Xid counters for 48, 63 and 94: a healthy GPU logs an Xid 63 about
//!   once in 10 days and an Xid 94 about once in 30.
//! - A scrape of a node misses (a timeout) about once in 500, never twice
//!   in a row; the controller is never missed.
//! - The controller serves `slurm_jobs{state}` (running, pending),
//!   `slurm_nodes{state}` (up, down, and drained: its health check drains a
//!   node whose GPU logged an Xid 48), `slurm_node_responding{node}` (0 once
//!   a node has not answered it for 5 minutes) and a histogram of the time
//!   jobs wait, `slurm_job_wait_seconds`.
//!
//! The faults ([`Fault`]), from their start:
//!
//! - `DiskFilling`: a job writes 20% of the disk an hour until it is full.
//! - `MemoryLeak`: a daemon leaks 20% of the memory an hour, never freed.
//! - `FanFailure`: the GPU heads for 100 °C whatever the load, so it holds
//!   at the slowdown temperature, throttled.
//! - `FlappingLink`: `ib0` flaps about once a minute and counts errors.
//! - `EccStorm`: an Xid 48 (double-bit ECC error) at once and every 2
//!   minutes after, an Xid 63 at 3 minutes and an Xid 94 at 5.
//! - `ClockDrift`: the offset runs away at 2 ms a minute, in a direction the
//!   seed picks.
//! - `SilentNode`: the node stops answering scrapes (each a timeout).

use crate::rng::{Rng, mix};

/// Nodes in the cluster.
pub const NODES: usize = 16;

/// The simulation's step.
pub const STEP_MS: i64 = 15_000;

/// How long a scrape that times out takes: Prometheus's default
/// `scrape_timeout`, 10 s.
pub const TIMEOUT_MS: i64 = 10_000;

/// The model's slowdown temperature, °C.
pub const SLOWDOWN_C: f64 = 87.0;

const HOUR: f64 = 3_600_000.0;
const DAY: f64 = 24.0 * HOUR;
const MEM_TOTAL: f64 = 256.0 * 1024.0 * 1024.0 * 1024.0;
const DISK_SIZE: f64 = 3.84e12;
const CORES: f64 = 64.0;

/// Every metric name the cluster's pages expose. The scraper adds `up`
/// and `scrape_duration_seconds`.
pub const METRICS: [&str; 18] = [
    "node_cpu_busy_seconds_total",
    "node_memory_available_bytes",
    "node_memory_total_bytes",
    "node_filesystem_avail_bytes",
    "node_filesystem_size_bytes",
    "node_network_carrier_changes_total",
    "node_network_receive_errors_total",
    "node_timex_offset_seconds",
    "gpu_temperature_celsius",
    "gpu_sm_clock_mhz",
    "gpu_power_watts",
    "gpu_throttle_seconds_total",
    "gpu_xid_errors_total",
    "slurm_jobs",
    "slurm_nodes",
    "slurm_node_responding",
    "slurm_job_wait_seconds_bucket",
    "slurm_job_wait_seconds_count",
];

/// The histogram's sum is exposed too.
pub const HISTOGRAM_SUM: &str = "slurm_job_wait_seconds_sum";

/// The faults the injector can start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fault {
    DiskFilling,
    MemoryLeak,
    FanFailure,
    FlappingLink,
    EccStorm,
    ClockDrift,
    SilentNode,
}

impl Fault {
    pub const ALL: [Fault; 7] = [
        Fault::DiskFilling,
        Fault::MemoryLeak,
        Fault::FanFailure,
        Fault::FlappingLink,
        Fault::EccStorm,
        Fault::ClockDrift,
        Fault::SilentNode,
    ];

    /// The alert that must page for this fault, by its `alertname`.
    pub fn alert(self) -> &'static str {
        match self {
            Fault::DiskFilling => "DiskFilling",
            Fault::MemoryLeak => "MemoryLeak",
            Fault::FanFailure => "GpuThrottled",
            Fault::FlappingLink => "LinkFlapping",
            Fault::EccStorm => "GpuEccErrors",
            Fault::ClockDrift => "ClockDrift",
            Fault::SilentNode => "NodeDown",
        }
    }

    /// How soon after the fault starts the page must be sent (the drill's
    /// deadline, `README.md`'s table).
    pub fn deadline_ms(self) -> i64 {
        let min = 60_000;
        match self {
            Fault::DiskFilling => 120 * min,
            Fault::MemoryLeak => 270 * min,
            Fault::FanFailure => 20 * min,
            Fault::FlappingLink => 30 * min,
            Fault::EccStorm => 5 * min,
            Fault::ClockDrift => 30 * min,
            Fault::SilentNode => 10 * min,
        }
    }
}

/// One fault on one node from one time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaultPlan {
    pub fault: Fault,
    /// The node's index, 0 for `node01`.
    pub node: usize,
    pub start_ms: i64,
}

impl FaultPlan {
    /// The node and the start a seed picks: any node, between 2 and 4
    /// hours in, on a whole second.
    pub fn seeded(fault: Fault, seed: u64) -> FaultPlan {
        let mut rng = Rng::new(mix(seed ^ 0xfa17));
        let node = rng.below(NODES as u64) as usize;
        let start_ms = (2 * 3_600 + rng.below(2 * 3_600) as i64) * 1_000;
        FaultPlan {
            fault,
            node,
            start_ms,
        }
    }
}

/// A node's name: `node01` for index 0.
pub fn node_name(node: usize) -> String {
    format!("node{:02}", node + 1)
}

/// Why a scrape got no page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScrapeFailure {
    /// No answer within the timeout.
    Timeout,
    /// The connection was refused or broke.
    Connection(String),
    /// An answer that is not a page: a status other than 200, a wrong
    /// content type, a body that is not text.
    BadResponse(String),
}

impl std::fmt::Display for ScrapeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScrapeFailure::Timeout => write!(f, "timeout"),
            ScrapeFailure::Connection(e) => write!(f, "connection: {e}"),
            ScrapeFailure::BadResponse(e) => write!(f, "bad response: {e}"),
        }
    }
}

/// What a scrape got: a page and how long it took, or a failure and how
/// long that took.
pub type Scrape = (Result<String, ScrapeFailure>, i64);

/// A target: the labels the scraper adds to everything it scrapes there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub job: String,
    pub instance: String,
    /// `node` for a node, none for the controller.
    pub node: Option<String>,
}

#[derive(Clone, Debug)]
struct Node {
    rng: Rng,
    phase: f64,
    load: f64,
    burst_until: f64,
    cpu_busy: f64,
    mem_used: f64,
    leak: f64,
    disk_used: f64,
    carrier_changes: f64,
    rx_errors: f64,
    offset: f64,
    offset_step: f64,
    drift: f64,
    temp: f64,
    throttle: f64,
    xid: [f64; 3],
    last_missed: bool,
    silent_since: Option<f64>,
}

/// The cluster: sixteen nodes and a controller, from a seed.
#[derive(Clone, Debug)]
pub struct Cluster {
    seed: u64,
    nodes: Vec<Node>,
    fault: Option<FaultPlan>,
    drift_sign: f64,
    /// The time the state has reached, ms.
    now: f64,
    jobs_running: f64,
    jobs_pending: f64,
    wait_buckets: [f64; 5],
    wait_sum: f64,
    wait_count: f64,
    ctl_rng: Rng,
}

/// The upper bounds of `slurm_job_wait_seconds`, before `+Inf`.
pub const WAIT_BOUNDS: [f64; 4] = [60.0, 300.0, 900.0, 3_600.0];

impl Cluster {
    /// A healthy cluster.
    pub fn new(seed: u64) -> Cluster {
        Cluster::with_fault(seed, None)
    }

    /// A cluster with a fault (or none).
    pub fn with_fault(seed: u64, fault: Option<FaultPlan>) -> Cluster {
        let mut rng = Rng::new(mix(seed));
        let day_phase = rng.unit();
        let nodes = (0..NODES)
            .map(|i| {
                let mut r = Rng::new(mix(seed.wrapping_mul(31).wrapping_add(i as u64 + 1)));
                Node {
                    phase: day_phase + r.range(-0.08, 0.08),
                    load: 0.3,
                    burst_until: 0.0,
                    cpu_busy: r.range(1e6, 1e8).round(),
                    mem_used: 0.3,
                    leak: 0.0,
                    disk_used: r.range(0.3, 0.6),
                    carrier_changes: 2.0 * r.below(3) as f64,
                    rx_errors: r.below(50) as f64,
                    offset: 0.0,
                    offset_step: 0.0,
                    drift: 0.0,
                    temp: 45.0,
                    throttle: 0.0,
                    xid: [0.0; 3],
                    last_missed: false,
                    silent_since: None,
                    rng: r,
                }
            })
            .collect();
        Cluster {
            seed,
            nodes,
            fault,
            drift_sign: if rng.chance(0.5) { 1.0 } else { -1.0 },
            now: 0.0,
            jobs_running: 20.0,
            jobs_pending: 5.0,
            wait_buckets: [0.0; 5],
            wait_sum: 0.0,
            wait_count: 0.0,
            ctl_rng: Rng::new(mix(seed ^ 0xc71)),
        }
    }

    /// The targets, in a fixed order: the sixteen nodes, then the
    /// controller.
    pub fn targets(&self) -> Vec<Target> {
        let mut out: Vec<Target> = (0..NODES)
            .map(|i| Target {
                job: "node".to_owned(),
                instance: format!("{}:9100", node_name(i)),
                node: Some(node_name(i)),
            })
            .collect();
        out.push(Target {
            job: "slurm".to_owned(),
            instance: "ctl:9817".to_owned(),
            node: None,
        });
        out
    }

    /// Scrapes target `target` (an index into [`Cluster::targets`]) at
    /// `t_ms`. Times must not go backwards.
    pub fn scrape(&mut self, target: usize, t_ms: i64) -> Scrape {
        self.advance_to(t_ms as f64);
        if target == NODES {
            let h = mix(self.seed ^ (t_ms as u64).wrapping_mul(0x9e37));
            return (Ok(self.controller_page()), 20 + (h % 30) as i64);
        }
        let silent = self.nodes[target].silent_since.is_some();
        let h = mix(self.seed ^ mix(target as u64 + 1) ^ (t_ms as u64).wrapping_mul(0x51_7cc1));
        let node = &mut self.nodes[target];
        let missed = silent || (!node.last_missed && h.is_multiple_of(500));
        node.last_missed = missed && !silent;
        if missed {
            return (Err(ScrapeFailure::Timeout), TIMEOUT_MS);
        }
        let glitch = (h >> 20) % 2_000 == 1;
        (
            Ok(self.node_page(target, glitch)),
            5 + ((h >> 40) % 40) as i64,
        )
    }

    fn fault_on(&self, node: usize, fault: Fault, at: f64) -> Option<f64> {
        let plan = self.fault?;
        (plan.node == node && plan.fault == fault && at >= plan.start_ms as f64)
            .then(|| (at - plan.start_ms as f64) / 60_000.0)
    }

    fn advance_to(&mut self, t: f64) {
        while self.now + STEP_MS as f64 <= t {
            self.now += STEP_MS as f64;
            self.step();
        }
    }

    fn step(&mut self) {
        let t = self.now;
        let dt_h = STEP_MS as f64 / HOUR;
        let mut total_load = 0.0;
        for i in 0..NODES {
            let leak = self.fault_on(i, Fault::MemoryLeak, t).is_some();
            let filling = self.fault_on(i, Fault::DiskFilling, t).is_some();
            let fan = self.fault_on(i, Fault::FanFailure, t).is_some();
            let flapping = self.fault_on(i, Fault::FlappingLink, t).is_some();
            let ecc = self.fault_on(i, Fault::EccStorm, t);
            let drift = self.fault_on(i, Fault::ClockDrift, t).is_some();
            let silent = self.fault_on(i, Fault::SilentNode, t).is_some();
            let sign = self.drift_sign;
            let n = &mut self.nodes[i];
            let r = &mut n.rng;

            // Load: a daily cycle, bursts and noise.
            if t >= n.burst_until && r.chance(STEP_MS as f64 / (6.0 * HOUR)) {
                n.burst_until = t + r.range(10.0, 40.0) * 60_000.0;
            }
            let cycle = 0.35 + 0.25 * (std::f64::consts::TAU * (t / DAY + n.phase)).sin();
            let burst = if t < n.burst_until { 0.4 } else { 0.0 };
            n.load = (cycle + burst + r.range(-0.05, 0.05)).clamp(0.02, 1.0);
            total_load += n.load;
            n.cpu_busy += (STEP_MS as f64 / 1_000.0) * CORES * n.load;

            // Memory follows the jobs; a leak adds and never frees.
            let target = 0.10 + 0.60 * n.load + r.range(-0.02, 0.02);
            n.mem_used += 0.3 * (target - n.mem_used);
            if leak {
                n.leak += 0.20 * dt_h;
            }

            // Disk: bursts write, a purge at 70%.
            let rate = if filling {
                0.20
            } else if burst > 0.0 {
                0.04
            } else {
                0.005
            };
            n.disk_used = (n.disk_used + rate * dt_h).min(1.0);
            if !filling && n.disk_used >= 0.70 {
                n.disk_used = 0.35 + r.range(-0.05, 0.05);
            }

            // Network.
            let flap_p = if flapping {
                0.25
            } else {
                STEP_MS as f64 / (20.0 * DAY)
            };
            if r.chance(flap_p) {
                n.carrier_changes += 2.0;
            }
            if flapping {
                n.rx_errors += r.range(5.0, 15.0).round();
            } else if r.chance(0.01) {
                n.rx_errors += 1.0;
            }

            // Clock.
            if r.chance(STEP_MS as f64 / (10.0 * DAY)) {
                n.offset_step = r.range(-0.003, 0.003);
            }
            n.offset_step *= 0.8;
            if drift {
                n.drift += sign * 0.0005;
            }
            n.offset = n.drift + n.offset_step + r.range(-0.0005, 0.0005);

            // GPU heat and throttling.
            let heat = if fan {
                100.0 + 10.0 * n.load
            } else {
                32.0 + 50.0 * n.load + r.range(-2.0, 2.0)
            };
            n.temp += 0.25 * (heat - n.temp);
            if n.temp >= SLOWDOWN_C {
                n.temp = n.temp.min(SLOWDOWN_C + 1.0);
                n.throttle += STEP_MS as f64 / 1_000.0;
            }

            // Xid counters: 48, 63, 94.
            if let Some(minutes) = ecc {
                let before = minutes - STEP_MS as f64 / 60_000.0;
                let crossed = |m: f64| before < m && minutes >= m;
                if crossed(0.0) || (1..=5).any(|k| crossed(2.0 * k as f64)) {
                    n.xid[0] += 1.0;
                }
                if crossed(3.0) {
                    n.xid[1] += 1.0;
                }
                if crossed(5.0) {
                    n.xid[2] += 1.0;
                }
            }
            if r.chance(STEP_MS as f64 / (10.0 * DAY)) {
                n.xid[1] += 1.0;
            }
            if r.chance(STEP_MS as f64 / (30.0 * DAY)) {
                n.xid[2] += 1.0;
            }

            if silent && n.silent_since.is_none() {
                n.silent_since = Some(t);
            }
        }

        // The controller: jobs, and how long they waited.
        let r = &mut self.ctl_rng;
        self.jobs_running = (total_load * 4.0).round();
        self.jobs_pending = (self.jobs_pending + r.range(-2.0, 2.2))
            .clamp(0.0, 60.0)
            .round();
        let starts = r.below(3);
        for _ in 0..starts {
            let wait = -600.0 * (1.0 - r.unit()).ln();
            self.wait_sum += wait;
            self.wait_count += 1.0;
            for (k, bound) in WAIT_BOUNDS.iter().enumerate() {
                if wait <= *bound {
                    self.wait_buckets[k] += 1.0;
                }
            }
            self.wait_buckets[4] += 1.0;
        }
    }

    fn node_page(&self, i: usize, glitch: bool) -> String {
        let n = &self.nodes[i];
        let mut p = Page::default();
        p.family(
            "node_cpu_busy_seconds_total",
            "counter",
            "Seconds the CPUs spent busy, all cores.",
        );
        p.line(
            "node_cpu_busy_seconds_total",
            "",
            &format!("{:.2}", n.cpu_busy),
        );
        let used = (n.mem_used + n.leak).min(0.98);
        p.family(
            "node_memory_available_bytes",
            "gauge",
            "Memory available, bytes.",
        );
        p.line(
            "node_memory_available_bytes",
            "",
            &format!(
                "{:.0}",
                (MEM_TOTAL * (1.0 - used) / 4096.0).round() * 4096.0
            ),
        );
        p.family(
            "node_memory_total_bytes",
            "gauge",
            "Memory installed, bytes.",
        );
        p.line("node_memory_total_bytes", "", &format!("{MEM_TOTAL:.0}"));
        let fs = "mountpoint=\"/scratch\"";
        p.family("node_filesystem_avail_bytes", "gauge", "Free space, bytes.");
        p.line(
            "node_filesystem_avail_bytes",
            fs,
            &format!(
                "{:.0}",
                (DISK_SIZE * (1.0 - n.disk_used) / 1e6).round() * 1e6
            ),
        );
        p.family("node_filesystem_size_bytes", "gauge", "Size, bytes.");
        p.line("node_filesystem_size_bytes", fs, &format!("{DISK_SIZE:.0}"));
        let dev = "device=\"ib0\"";
        p.family(
            "node_network_carrier_changes_total",
            "counter",
            "Times the link went up or down.",
        );
        p.line(
            "node_network_carrier_changes_total",
            dev,
            &format!("{}", n.carrier_changes),
        );
        p.family(
            "node_network_receive_errors_total",
            "counter",
            "Frames received with errors.",
        );
        p.line(
            "node_network_receive_errors_total",
            dev,
            &format!("{}", n.rx_errors),
        );
        p.family(
            "node_timex_offset_seconds",
            "gauge",
            "The clock's offset from its time source, seconds.",
        );
        p.line("node_timex_offset_seconds", "", &format!("{:.6}", n.offset));

        let gpu = "gpu=\"0\"";
        let temp = n.temp.round() + if glitch { 12.0 } else { 0.0 };
        p.family(
            "gpu_temperature_celsius",
            "gauge",
            "GPU temperature, degrees Celsius.",
        );
        p.line("gpu_temperature_celsius", gpu, &format!("{temp}"));
        let clock = if n.temp >= SLOWDOWN_C {
            1_095.0
        } else if n.load > 0.15 {
            1_980.0
        } else {
            210.0
        };
        p.family("gpu_sm_clock_mhz", "gauge", "SM clock, MHz.");
        p.line("gpu_sm_clock_mhz", gpu, &format!("{clock}"));
        p.family("gpu_power_watts", "gauge", "Board power, watts.");
        p.line(
            "gpu_power_watts",
            gpu,
            &format!("{:.1}", 50.0 + 250.0 * n.load),
        );
        p.family(
            "gpu_throttle_seconds_total",
            "counter",
            "Seconds the clock was held down, by reason.",
        );
        p.line(
            "gpu_throttle_seconds_total",
            "gpu=\"0\",reason=\"thermal\"",
            &format!("{}", n.throttle),
        );
        p.family(
            "gpu_xid_errors_total",
            "counter",
            "Xid errors the driver logged, by code.",
        );
        for (k, code) in ["48", "63", "94"].iter().enumerate() {
            p.line(
                "gpu_xid_errors_total",
                &format!("gpu=\"0\",xid=\"{code}\""),
                &format!("{}", n.xid[k]),
            );
        }
        p.0
    }

    fn controller_page(&self) -> String {
        let mut p = Page::default();
        p.family("slurm_jobs", "gauge", "Jobs by state.");
        p.line(
            "slurm_jobs",
            "state=\"running\"",
            &format!("{}", self.jobs_running),
        );
        p.line(
            "slurm_jobs",
            "state=\"pending\"",
            &format!("{}", self.jobs_pending),
        );
        let not_responding: Vec<bool> = self
            .nodes
            .iter()
            .map(|n| n.silent_since.is_some_and(|s| self.now - s >= 300_000.0))
            .collect();
        let down = not_responding.iter().filter(|d| **d).count();
        // The controller's health check drains a node whose GPU logged a
        // double-bit ECC error (Xid 48) and that still answers.
        let drained = self
            .nodes
            .iter()
            .zip(&not_responding)
            .filter(|(n, d)| n.xid[0] > 0.0 && !**d)
            .count();
        p.family("slurm_nodes", "gauge", "Nodes by state.");
        p.line(
            "slurm_nodes",
            "state=\"up\"",
            &format!("{}", NODES - down - drained),
        );
        p.line("slurm_nodes", "state=\"down\"", &format!("{down}"));
        p.line("slurm_nodes", "state=\"drained\"", &format!("{drained}"));
        p.family(
            "slurm_node_responding",
            "gauge",
            "1 while the node's daemon answers the controller.",
        );
        for (i, d) in not_responding.iter().enumerate() {
            p.line(
                "slurm_node_responding",
                &format!("node=\"{}\"", node_name(i)),
                if *d { "0" } else { "1" },
            );
        }
        p.family(
            "slurm_job_wait_seconds",
            "histogram",
            "Time jobs waited in the queue, seconds.",
        );
        for (k, bound) in WAIT_BOUNDS.iter().enumerate() {
            p.line(
                "slurm_job_wait_seconds_bucket",
                &format!("le=\"{bound}\""),
                &format!("{}", self.wait_buckets[k]),
            );
        }
        p.line(
            "slurm_job_wait_seconds_bucket",
            "le=\"+Inf\"",
            &format!("{}", self.wait_buckets[4]),
        );
        p.line(HISTOGRAM_SUM, "", &format!("{:.3}", self.wait_sum));
        p.line(
            "slurm_job_wait_seconds_count",
            "",
            &format!("{}", self.wait_count),
        );
        p.0
    }
}

#[derive(Default)]
struct Page(String);

impl Page {
    fn family(&mut self, name: &str, kind: &str, help: &str) {
        self.0
            .push_str(&format!("# HELP {name} {help}\n# TYPE {name} {kind}\n"));
    }

    fn line(&mut self, name: &str, labels: &str, value: &str) {
        if labels.is_empty() {
            self.0.push_str(&format!("{name} {value}\n"));
        } else {
            self.0.push_str(&format!("{name}{{{labels}}} {value}\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_seed_is_the_same_cluster() {
        let (mut a, mut b) = (Cluster::new(3), Cluster::new(3));
        for t in (0..3_600_000).step_by(60_000) {
            for target in 0..=NODES {
                assert_eq!(a.scrape(target, t), b.scrape(target, t));
            }
        }
    }

    #[test]
    fn every_metric_is_on_a_page() {
        let mut c = Cluster::new(1);
        let pages: String = (0..=NODES)
            .filter_map(|i| c.scrape(i, 60_000).0.ok())
            .collect();
        for m in METRICS {
            assert!(pages.contains(&format!("\n{m}")), "{m}");
        }
    }

    #[test]
    fn a_silent_node_times_out_and_the_controller_notices_after_5_minutes() {
        let plan = FaultPlan {
            fault: Fault::SilentNode,
            node: 4,
            start_ms: 600_000,
        };
        let mut c = Cluster::with_fault(9, Some(plan));
        assert!(c.scrape(4, 540_000).0.is_ok() || c.scrape(4, 541_000).0.is_ok());
        assert_eq!(c.scrape(4, 615_000).0, Err(ScrapeFailure::Timeout));
        let page = c.scrape(NODES, 840_000).0.unwrap();
        assert!(page.contains("slurm_node_responding{node=\"node05\"} 1"));
        let page = c.scrape(NODES, 915_000).0.unwrap();
        assert!(page.contains("slurm_node_responding{node=\"node05\"} 0"));
    }
}
