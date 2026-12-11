//! Lesson 4: GPU health: errors, temperatures, throttling.
//!
//! Its figures: a GPU as a stated thermal model, with a software clock
//! controller at a target temperature, a hardware slowdown that halves the
//! clock, a fan that can fail, and two alerts (temperature, and clock
//! against a healthy peer); fifteen kernel log lines of the Xid catalogue's
//! kinds to classify by immediate action, ending in an Xid 154; a
//! synchronous training step with one GPU at a clock share you set; and a
//! site's decision table run against a scripted week on 16 nodes.
//!
//! Sources, read on 10 December 2026: NVIDIA's "Xid Errors" (Docs Hub, last
//! updated 4 December 2026) with its pages "Working with Xid Errors" and
//! "Analyzing Xid Errors with the Xid Catalog"; NVIDIA's "GPU Memory Error
//! Management" (last updated 11 November 2026: "Supported GPUs", "Error
//! Containment", "Row Remapping", "User Visible Statistics", "RMA Policy");
//! `nvml.h` of NVML 13.5.37 as vendored in NVIDIA/go-nvml at tag v0.13.5-0;
//! `etc/default-counters.csv` of NVIDIA/dcgm-exporter at tag 4.10.0 (built
//! on DCGM 4.8.0); DCGM's documentation as published that day (its
//! changelog's newest entry is 4.8.0); Slurm's `slurm.conf.5` and
//! `scontrol.1` at tag slurm-26-11-0-1; NVIDIA/k8s-device-plugin's
//! `internal/rm/health.go` at tag v0.20.2; kubernetes/node-problem-detector
//! at tag v1.37.0; the Kubernetes documentation's "Device Plugins" page;
//! LBNL NHC at tag 1.5.1; "The Llama 3 Herd of Models" (arXiv 2407.21783v3)
//! and "Story of Two GPUs" (arXiv 2503.11901). The laptop output is Run 19
//! of laptop-runs.md (10 December 2026). Every temperature, power, rate and
//! time inside a figure that is not named as NVIDIA's is the model's.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![gpuhealth()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "gpuh-heat" => Box::new(Heat::new(spec)),
        "gpuh-xid" => Box::new(Xids::new(spec)),
        "gpuh-step" => Box::new(Step::new(spec)),
        "gpuh-policy" => Box::new(Policy::new(spec)),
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

// The thermal model.

/// Inlet air, °C.
const INLET: f64 = 30.0;
/// Heat the GPU and its heatsink hold, J/K.
const MASS: f64 = 1500.0;
/// The software controller's target, °C.
const TARGET: f64 = 85.0;
/// Hardware slowdown halves the clock from here, °C.
const SLOWDOWN: f64 = 90.0;
/// The GPU turns itself off here, °C.
const SHUTDOWN: f64 = 95.0;
/// The highest clock, MHz, and the base clock as a share of it.
const MAX_MHZ: f64 = 2000.0;
const BASE: f64 = 0.7;
/// The lowest clock share the software controller goes to.
const FLOOR: f64 = 0.25;
/// Seconds simulated before the window, with the fan healthy.
const WARM: i32 = 1200;
/// Seconds in the window drawn.
const SPAN: i32 = 2400;
/// The second of the window at which a failing fan fails.
const FAIL_AT: i32 = 300;
/// An alert must hold this many seconds to fire (`for: 1m`).
const HOLD: u32 = 60;
/// The clock alert's share of the peer's clock.
const PEER_SHARE: f64 = 0.9;

/// Heat carried away per kelvin above the inlet, W/K, at fan share `f`.
fn conductance(f: f64) -> f64 {
    2.0 + 15.5 * f
}

/// The GPU's power at clock share `s`, W.
fn power(s: f64) -> f64 {
    80.0 + 620.0 * s * s * s
}

/// One second of the thermal model.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Tick {
    /// Second of the window.
    t: i32,
    /// Temperature at the end of the second, °C.
    temp: f64,
    /// The clock share the GPU ran at during the second.
    clock: f64,
    /// Whether hardware slowdown held during the second.
    hw: bool,
    /// Whether the GPU had shut itself down.
    off: bool,
}

/// The window's seconds for a fan at `fan` percent that, if `fail`, drops
/// to `left` percent at `FAIL_AT`.
fn trace(fan: u32, fail: bool, left: u32) -> Vec<Tick> {
    let mut temp = 40.0;
    let mut s: f64 = 1.0;
    let mut off = false;
    let mut out = Vec::with_capacity(SPAN as usize);
    for t in -WARM..SPAN {
        let pct = if fail && t >= FAIL_AT { left } else { fan };
        let f = f64::from(pct) / 100.0;
        let hw = temp >= SLOWDOWN;
        if temp >= SHUTDOWN {
            off = true;
        }
        let clock = if off {
            0.0
        } else if hw {
            s * 0.5
        } else {
            s
        };
        let p = if off { 0.0 } else { power(clock) };
        temp += (p - conductance(f) * (temp - INLET)) / MASS;
        if !off {
            if temp > TARGET {
                s = (s - 0.01).max(FLOOR);
            } else if temp < TARGET - 1.0 && s < 1.0 {
                s = (s + 0.01).min(1.0);
            }
        }
        if t >= 0 {
            out.push(Tick {
                t,
                temp,
                clock,
                hw,
                off,
            });
        }
    }
    out
}

/// When each alert first fires, in seconds of the window: temperature above
/// `alert` °C, and the clock below 90% of a healthy peer's, each for a
/// minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fired {
    temp: Option<i32>,
    clock: Option<i32>,
}

fn fired(me: &[Tick], peer: &[Tick], alert: u32) -> Fired {
    let mut out = Fired {
        temp: None,
        clock: None,
    };
    let (mut hot, mut slow) = (0, 0);
    for (a, b) in me.iter().zip(peer) {
        hot = if a.temp > f64::from(alert) {
            hot + 1
        } else {
            0
        };
        slow = if a.clock < PEER_SHARE * b.clock {
            slow + 1
        } else {
            0
        };
        if hot >= HOLD && out.temp.is_none() {
            out.temp = Some(a.t);
        }
        if slow >= HOLD && out.clock.is_none() {
            out.clock = Some(a.t);
        }
    }
    out
}

/// The mean clock share over the window's last ten minutes.
fn settled(ticks: &[Tick]) -> f64 {
    let tail = &ticks[ticks.len() - 600..];
    tail.iter().map(|k| k.clock).sum::<f64>() / 600.0
}

/// The highest fan speed, in 5% steps, at which a healthy GPU settles
/// below its base clock.
fn highest_below_base() -> u32 {
    (0..=20)
        .map(|k| k * 5)
        .filter(|fan| settled(&trace(*fan, false, 0)) < BASE)
        .max()
        .unwrap_or(0)
}

/// The failed fan speeds, in 5% steps, that the goal of the fan failure
/// accepts from the figure's start (fan 80%, alert 88 °C).
fn hidden_failures() -> Vec<u32> {
    (0..16)
        .map(|k| k * 5)
        .filter(|left| Heat::new(&fig("gpuh-heat").set("fail", 1).set("left", left)).missed())
        .collect()
}

/// A GPU on the thermal model, with a peer whose fan never fails.
#[derive(Clone, Debug)]
struct Heat {
    fan: u32,
    fail: bool,
    left: u32,
    alert: u32,
    me: Vec<Tick>,
    peer: Vec<Tick>,
}

impl Heat {
    /// `fan` (0 to 100%; 80), `fail` (0), `left` (the failed fan's speed,
    /// 0 to 100%; 0), `alert` (80 to 95 °C; 88).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let mut h = Self {
            fan: (spec.whole("fan", 80).clamp(0, 100) as u32) / 5 * 5,
            fail: spec.flag("fail"),
            left: (spec.whole("left", 0).clamp(0, 100) as u32) / 5 * 5,
            alert: spec.whole("alert", 88).clamp(80, 95) as u32,
            me: Vec::new(),
            peer: Vec::new(),
        };
        h.run();
        h
    }

    fn run(&mut self) {
        self.me = trace(self.fan, self.fail, self.left);
        self.peer = trace(self.fan, false, 0);
    }

    fn fired(&self) -> Fired {
        fired(&self.me, &self.peer, self.alert)
    }

    /// Whether the fan really fails: on, and to a lower speed.
    fn failing(&self) -> bool {
        self.fail && self.left < self.fan
    }

    fn hottest(&self) -> f64 {
        self.me.iter().map(|k| k.temp).fold(f64::MIN, f64::max)
    }

    /// The goal of the fan failure: the temperature alert silent for ten
    /// minutes after it, the clock alert firing within two.
    fn missed(&self) -> bool {
        let f = self.fired();
        self.failing()
            && f.temp.is_none_or(|t| t - FAIL_AT >= 600)
            && f.clock.is_some_and(|t| t - FAIL_AT <= 120)
    }

    fn below_base(&self) -> bool {
        !self.failing() && settled(&self.me) < BASE && self.fan == highest_below_base()
    }

    fn when(t: Option<i32>) -> String {
        match t {
            Some(t) if t >= FAIL_AT => format!("{} s after the failure", t - FAIL_AT),
            Some(t) => format!("at {t} s"),
            None => "never".to_owned(),
        }
    }
}

/// The heat figure's x for a second of the window.
fn heat_x(t: f64) -> f64 {
    40.0 + t * 350.0 / f64::from(SPAN)
}

/// The heat figure's y for a temperature.
fn temp_y(c: f64) -> f64 {
    130.0 - (c - 60.0) * 100.0 / 40.0
}

/// The heat figure's y for a clock share.
fn clock_y(s: f64) -> f64 {
    225.0 - s * 70.0
}

impl Figure for Heat {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold", "Temperature (\u{b0}C)");
        for (c, word) in [
            (TARGET, "target 85"),
            (SLOWDOWN, "slowdown 90"),
            (SHUTDOWN, "shutdown 95"),
        ] {
            svg.line((40.0, temp_y(c)), (390.0, temp_y(c)), "lf-rule");
            svg.text((392.0, temp_y(c) + 3.0), "lf-tiny lf-end lf-muted", word);
        }
        let a = f64::from(self.alert);
        svg.line(
            (40.0, temp_y(a)),
            (390.0, temp_y(a)),
            "lf-accent-line lf-dash",
        );
        // The label starts past the T mark when the alert fires under it.
        let label_y = temp_y(a) + 10.0;
        let label_x = match self.fired().temp {
            Some(t) if heat_x(f64::from(t)) < 112.0 && (label_y - 63.0).abs() < 12.0 => {
                heat_x(f64::from(t)) + 10.0
            }
            _ => 42.0,
        };
        svg.text(
            (label_x, label_y),
            "lf-tiny lf-accent",
            &format!("alert > {} \u{b0}C", self.alert),
        );
        for c in [60.0, 80.0, 100.0] {
            svg.text(
                (34.0, temp_y(c) + 4.0),
                "lf-small lf-end lf-muted",
                &num(c, 0),
            );
        }
        let path = |pick: &dyn Fn(&Tick) -> f64, y: &dyn Fn(f64) -> f64, ticks: &[Tick]| {
            let mut d = String::new();
            for (k, tick) in ticks.iter().enumerate().step_by(10) {
                let cmd = if k == 0 { 'M' } else { 'L' };
                d.push_str(&format!(
                    "{cmd}{:.1} {:.1} ",
                    heat_x(f64::from(tick.t)),
                    y(pick(tick))
                ));
            }
            d
        };
        let temp_of = |k: &Tick| k.temp.clamp(60.0, 100.0);
        let clock_of = |k: &Tick| k.clock;
        svg.path(&path(&temp_of, &temp_y, &self.me), "lf-none lf-bad-line");
        svg.text((8.0, 146.0), "lf-small lf-bold", "Clock (MHz)");
        svg.line((40.0, clock_y(BASE)), (390.0, clock_y(BASE)), "lf-rule");
        svg.text(
            (392.0, clock_y(BASE) + 3.0),
            "lf-tiny lf-end lf-muted",
            "base 1400",
        );
        for s in [0.0, 1.0] {
            svg.text(
                (34.0, clock_y(s) + 4.0),
                "lf-small lf-end lf-muted",
                &num(s * MAX_MHZ, 0),
            );
        }
        svg.path(
            &path(&clock_of, &clock_y, &self.peer),
            "lf-none lf-good-line lf-dash",
        );
        svg.path(&path(&clock_of, &clock_y, &self.me), "lf-none lf-line");
        svg.line((40.0, 228.0), (390.0, 228.0), "lf-line");
        for m in [0, 10, 20, 30, 40] {
            let x = heat_x(f64::from(m * 60));
            // The last label ends at its tick, inside the figure.
            let (x, class) = if m == 40 {
                (x + 2.0, "lf-small lf-end lf-muted")
            } else {
                (x, "lf-small lf-mid lf-muted")
            };
            svg.text((x, 240.0), class, &format!("{m} min"));
        }
        if self.failing() {
            let x = heat_x(f64::from(FAIL_AT));
            svg.line((x, 24.0), (x, 228.0), "lf-bad-line lf-dash");
            svg.text((x + 3.0, 34.0), "lf-tiny lf-bad", "fan fails");
        }
        let f = self.fired();
        for (t, y, word) in [(f.temp, 60.0, "T"), (f.clock, 160.0, "C")] {
            if let Some(t) = t {
                let x = heat_x(f64::from(t));
                svg.circle((x, y), 6.0, "lf-fill-warn");
                svg.text((x, y + 4.0), "lf-tiny lf-mid", word);
            }
        }
        let last = self.me[self.me.len() - 1];
        let lines = [
            format!(
                "Fan {}%{}; hottest {} \u{b0}C; hardware slowdown {} s.",
                self.fan,
                if self.failing() {
                    format!(", {}% from 5 min", self.left)
                } else {
                    String::new()
                },
                num(self.hottest(), 1),
                self.me.iter().filter(|k| k.hw).count()
            ),
            format!(
                "At 40 min: {} \u{b0}C and {} MHz (peer, dashed: {} MHz).",
                num(last.temp, 1),
                whole(last.clock * MAX_MHZ),
                whole(self.peer[self.peer.len() - 1].clock * MAX_MHZ)
            ),
            format!("T: temperature alert fires {}.", Self::when(f.temp)),
            format!(
                "C: clock under 90% of the peer's fires {}.",
                Self::when(f.clock)
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 262.0 + 17.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "fan",
                "fan speed",
                (0.0, 100.0, 5.0),
                f64::from(self.fan),
                format!("{}%", self.fan),
            ),
            toggle("fail", "fan fails at 5 min", self.fail),
            slider(
                "left",
                "failed fan's speed",
                (0.0, 100.0, 5.0),
                f64::from(self.left),
                format!("{}%", self.left),
            ),
            slider(
                "alert",
                "temperature alert",
                (80.0, 95.0, 1.0),
                f64::from(self.alert),
                format!("> {} \u{b0}C", self.alert),
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        let before = (self.fan, self.fail, self.left);
        for (id, slot) in [("fan", &mut self.fan), ("left", &mut self.left)] {
            if let Some(v) = action.set(id)
                && v.is_finite()
            {
                *slot = ((v / 5.0).round() * 5.0).clamp(0.0, 100.0) as u32;
            }
        }
        if let Some(v) = action.set("alert")
            && v.is_finite()
        {
            self.alert = v.round().clamp(80.0, 95.0) as u32;
        }
        if action.pressed() == Some("fail") {
            self.fail = !self.fail;
        }
        if before != (self.fan, self.fail, self.left) {
            self.run();
        }
    }

    fn readout(&self) -> String {
        let last = self.me[self.me.len() - 1];
        let f = self.fired();
        format!(
            "With the fan at {}%{}, the GPU reaches at most {} \u{b0}C and ends at {} \u{b0}C and {} MHz against a healthy peer's {} MHz; the temperature alert above {} \u{b0}C fires {} and the clock alert fires {}.",
            self.fan,
            if self.failing() {
                format!(" failing to {}% at 5 minutes", self.left)
            } else {
                String::new()
            },
            num(self.hottest(), 1),
            num(last.temp, 1),
            whole(last.clock * MAX_MHZ),
            whole(self.peer[self.peer.len() - 1].clock * MAX_MHZ),
            self.alert,
            Self::when(f.temp),
            Self::when(f.clock)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "belowbase" => flag(want, self.below_base()),
            "missed" => flag(want, self.missed()),
            _ => false,
        })
    }
}

// The Xid lines.

/// The catalogue's immediate actions the figure offers, after "?".
const ACTIONS: [&str; 8] = [
    "?",
    "RESTART_APP",
    "IGNORE",
    "RESET_GPU_DEFERRED",
    "RESET_GPU",
    "CONTACT_SUPPORT",
    "WORKFLOW_XID_DBE",
    "XID_154",
];

/// One kernel log line: time, bus, Xid, the model's data, the catalogue's
/// immediate action (an index of `ACTIONS`) and description.
#[derive(Clone, Copy, Debug)]
struct Line {
    time: &'static str,
    bus: &'static str,
    xid: u32,
    data: &'static str,
    action: usize,
    what: &'static str,
}

const LINES: [Line; 15] = [
    Line {
        time: "01:02:11",
        bus: "0000:1b:00",
        xid: 13,
        data: "pid 4101",
        action: 1,
        what: "Graphics Engine Exception",
    },
    Line {
        time: "01:02:11",
        bus: "0000:1b:00",
        xid: 31,
        data: "pid 4101",
        action: 1,
        what: "GPU memory page fault",
    },
    Line {
        time: "01:40:55",
        bus: "0000:86:00",
        xid: 43,
        data: "pid 5230",
        action: 2,
        what: "GPU stopped processing",
    },
    Line {
        time: "02:05:30",
        bus: "0000:3b:00",
        xid: 92,
        data: "no pid",
        action: 2,
        what: "High single-bit ECC error rate",
    },
    Line {
        time: "02:31:02",
        bus: "0000:af:00",
        xid: 13,
        data: "pid 6017",
        action: 1,
        what: "Graphics Engine Exception",
    },
    Line {
        time: "02:58:44",
        bus: "0000:3b:00",
        xid: 94,
        data: "pid 6120",
        action: 1,
        what: "Contained memory error",
    },
    Line {
        time: "03:10:09",
        bus: "0000:86:00",
        xid: 31,
        data: "pid 6233",
        action: 1,
        what: "GPU memory page fault",
    },
    Line {
        time: "03:26:51",
        bus: "0000:3b:00",
        xid: 95,
        data: "pid 6120",
        action: 4,
        what: "Uncontained memory error",
    },
    Line {
        time: "03:26:51",
        bus: "0000:3b:00",
        xid: 63,
        data: "no pid",
        action: 3,
        what: "GPU memory remapping event",
    },
    Line {
        time: "03:40:12",
        bus: "0000:1b:00",
        xid: 43,
        data: "pid 6310",
        action: 2,
        what: "GPU stopped processing",
    },
    Line {
        time: "04:02:37",
        bus: "0000:af:00",
        xid: 119,
        data: "no pid",
        action: 4,
        what: "GSP RPC Timeout",
    },
    Line {
        time: "04:02:38",
        bus: "0000:af:00",
        xid: 120,
        data: "no pid",
        action: 4,
        what: "GSP Error",
    },
    Line {
        time: "04:02:38",
        bus: "0000:af:00",
        xid: 48,
        data: "no pid",
        action: 6,
        what: "Double Bit ECC Error",
    },
    Line {
        time: "04:02:40",
        bus: "0000:af:00",
        xid: 79,
        data: "no pid",
        action: 5,
        what: "GPU has fallen off the bus",
    },
    Line {
        time: "04:02:40",
        bus: "0000:af:00",
        xid: 154,
        data: "GPU recovery action changed from 0x0 (none) to 0x2 (node Reboot Required)",
        action: 7,
        what: "GPU Recovery Action Changed",
    },
];

/// Whether the model's site drains the node for a line's action: a reset
/// now, a call to support, or an Xid 154 asking for more than none.
fn drains(action: usize) -> bool {
    matches!(action, 4 | 5 | 7)
}

/// The first line (counted from 1) after which the node must be drained.
fn drain_line() -> usize {
    LINES.iter().position(|l| drains(l.action)).unwrap_or(0) + 1
}

/// What the node needs, from the strongest of the given actions.
fn needs(actions: impl Iterator<Item = usize>) -> &'static str {
    let mut worst = 0;
    for a in actions {
        let rank = match a {
            2 => 1,
            1 => 2,
            3 => 3,
            6 => 4,
            4 => 5,
            5 => 6,
            7 => 7,
            _ => 0,
        };
        worst = worst.max(rank);
    }
    match worst {
        0 => "nothing yet",
        1 => "nothing",
        2 => "jobs restarted, node in service",
        3 => "a GPU reset when the node is empty",
        4 => "NVIDIA's DBE workflow",
        5 => "drain now, then a GPU reset",
        6 => "drain, then support",
        _ => "what Xid 154 says: drain and reboot",
    }
}

/// Fifteen lines to classify, and where to drain.
#[derive(Clone, Debug)]
struct Xids {
    chosen: [usize; 15],
    at: usize,
    drain: Option<usize>,
}

impl Xids {
    fn new(_spec: &FigureSpec) -> Self {
        Self {
            chosen: [0; 15],
            at: 0,
            drain: None,
        }
    }

    fn right(&self) -> usize {
        self.chosen
            .iter()
            .zip(&LINES)
            .filter(|(c, l)| **c == l.action)
            .count()
    }

    fn classified(&self) -> usize {
        self.chosen.iter().filter(|c| **c != 0).count()
    }

    fn full(line: &Line) -> String {
        format!("NVRM: Xid ({}): {}, {}", line.bus, line.xid, line.data)
    }
}

impl Figure for Xids {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold", "Kernel log, one node");
        svg.text(
            (392.0, 14.0),
            "lf-small lf-bold lf-end",
            "your immediate action",
        );
        for (i, line) in LINES.iter().enumerate() {
            let y = 22.0 + 16.0 * i as f64;
            let chosen = self.chosen[i];
            let class = if i == self.at {
                "lf-chosen lf-box"
            } else {
                "lf-clear"
            };
            svg.hit(
                &format!("l:{i}"),
                &format!(
                    "Line {}: {}. Classified as {}. Press to select.",
                    i + 1,
                    Self::full(line),
                    ACTIONS[chosen]
                ),
                |s| {
                    s.rect((4.0, y, 392.0, 15.0), 2.0, class);
                },
            );
            svg.text(
                (8.0, y + 11.0),
                "lf-small lf-mono",
                &format!(
                    "{:02} {} {} Xid {}",
                    i + 1,
                    line.time,
                    &line.bus[5..],
                    line.xid
                ),
            );
            let mark = if chosen == 0 {
                "lf-small lf-end lf-muted"
            } else if chosen == line.action {
                "lf-small lf-end lf-good"
            } else {
                "lf-small lf-end lf-bad"
            };
            svg.text((392.0, y + 11.0), mark, ACTIONS[chosen]);
            if self.drain == Some(i) {
                svg.line((4.0, y + 15.5), (396.0, y + 15.5), "lf-bad-line");
                svg.text((200.0, y + 11.0), "lf-small lf-bad", "drain");
            }
        }
        let lines = [
            format!(
                "{} classified, {} as the catalogue does.",
                self.classified(),
                self.right()
            ),
            format!(
                "Your actions say the node needs: {}.",
                needs(self.chosen.iter().copied())
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 284.0 + 17.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "action",
                "immediate action for the selected line",
                &ACTIONS,
                self.chosen[self.at],
            ),
            button("drain", "drain after the selected line", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("l:").and_then(|i| i.parse::<usize>().ok())
            && i < LINES.len()
        {
            self.at = i;
        }
        if let Some(o) = action.picked("action") {
            self.chosen[self.at] = o.min(ACTIONS.len() - 1);
        }
        if action.pressed() == Some("drain") {
            self.drain = if self.drain == Some(self.at) {
                None
            } else {
                Some(self.at)
            };
        }
    }

    fn readout(&self) -> String {
        let line = &LINES[self.at];
        format!(
            "Line {} of 15 is selected, {} at {}, which the catalogue describes as {}; you have classified {} of the 15 lines, {} as the catalogue does, and {}.",
            self.at + 1,
            Self::full(line),
            line.time,
            line.what,
            self.classified(),
            self.right(),
            match self.drain {
                Some(d) => format!("marked the node for draining after line {}", d + 1),
                None => "marked no line for draining".to_owned(),
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "right" => want.parse::<usize>().is_ok_and(|n| n == self.right()),
            "drain" => want
                .parse::<usize>()
                .is_ok_and(|n| self.drain.is_some_and(|d| d + 1 == n)),
            _ => false,
        })
    }
}

// The synchronous step.

/// Seconds a step computes at full clock, and its all-reduce.
const COMPUTE_S: f64 = 0.9;
const COMM_S: f64 = 0.1;
/// The job sizes the step figure offers.
const SIZES: [u32; 4] = [8, 64, 512, 4000];

/// A step's seconds with the slowest GPU at clock share `share`.
fn step_s(share: f64) -> f64 {
    COMPUTE_S / share + COMM_S
}

/// The share of the job's speed lost.
fn loss(share: f64) -> f64 {
    1.0 - step_s(1.0) / step_s(share)
}

/// GPU-hours a day the job loses on `n` GPUs.
fn gpu_hours_lost(n: u32, share: f64) -> f64 {
    f64::from(n) * 24.0 * loss(share)
}

/// The highest whole-percent share at which the job loses a tenth or more.
fn tenth_share() -> u32 {
    (50..=100)
        .filter(|p| loss(f64::from(*p) / 100.0) >= 0.1)
        .max()
        .unwrap_or(50)
}

/// One synchronous step of a data-parallel job.
#[derive(Clone, Debug)]
struct Step {
    share: u32,
    size: usize,
}

impl Step {
    /// `share` (the slow GPU's clock, 50 to 100%; 100), `gpus` (8, 64,
    /// 512 or 4000; 64).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let want = spec.whole("gpus", 64);
        Self {
            share: spec.whole("share", 100).clamp(50, 100) as u32,
            size: SIZES
                .iter()
                .position(|n| i64::from(*n) == want)
                .unwrap_or(1),
        }
    }

    fn s(&self) -> f64 {
        f64::from(self.share) / 100.0
    }

    fn n(&self) -> u32 {
        SIZES[self.size]
    }
}

/// The step figure's x for a second.
fn step_x(t: f64) -> f64 {
    70.0 + t * 160.0
}

impl Figure for Step {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let step = step_s(self.s());
        let slow_end = COMPUTE_S / self.s();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "One step of a job on {} GPUs",
                grouped(u128::from(self.n()))
            ),
        );
        for g in 0..8 {
            let y = 26.0 + 20.0 * f64::from(g);
            let slow = g == 7;
            svg.text(
                (64.0, y + 12.0),
                "lf-small lf-end",
                &if slow {
                    "slow GPU".to_owned()
                } else {
                    format!("GPU {g}")
                },
            );
            let busy = if slow { slow_end } else { COMPUTE_S };
            svg.rect(
                (step_x(0.0), y, step_x(busy) - step_x(0.0), 15.0),
                2.0,
                if slow { "lf-c2" } else { "lf-c1" },
            );
            if busy < slow_end {
                svg.rect(
                    (step_x(busy), y, step_x(slow_end) - step_x(busy), 15.0),
                    2.0,
                    "lf-soft",
                );
            }
            svg.rect(
                (step_x(slow_end), y, step_x(step) - step_x(slow_end), 15.0),
                2.0,
                "lf-c3",
            );
        }
        if self.n() > 8 {
            svg.text(
                (step_x(0.0), 196.0),
                "lf-small",
                &format!("and {} more like GPU 0", grouped(u128::from(self.n() - 8))),
            );
        }
        svg.line((step_x(0.0), 204.0), (step_x(2.0), 204.0), "lf-line");
        for t in [0.0, 0.5, 1.0, 1.5, 2.0] {
            svg.text(
                (step_x(t), 216.0),
                "lf-small lf-mid lf-muted",
                &format!("{} s", num(t, 1)),
            );
        }
        let lines = [
            "Each bar: compute, wait for the slow GPU, all-reduce.".to_owned(),
            format!(
                "Slow GPU at {}% clock: step {} s against {} s.",
                self.share,
                num(step, 4),
                num(step_s(1.0), 1)
            ),
            format!(
                "The job runs {}% slower than it could.",
                num(loss(self.s()) * 100.0, 2)
            ),
            format!(
                "Lost: {} GPU-hours a day on {} GPUs.",
                num(gpu_hours_lost(self.n(), self.s()), 1),
                grouped(u128::from(self.n()))
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 236.0 + 17.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "share",
                "slow GPU's clock",
                (50.0, 100.0, 1.0),
                f64::from(self.share),
                format!("{}%", self.share),
            ),
            pick(
                "gpus",
                "GPUs in the job",
                &["8", "64", "512", "4000"],
                self.size,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("share")
            && v.is_finite()
        {
            self.share = v.round().clamp(50.0, 100.0) as u32;
        }
        if let Some(o) = action.picked("gpus") {
            self.size = o.min(SIZES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With one of {} GPUs at {}% of its clock, every step takes {} s instead of {} s, so the job runs {}% slower and loses {} GPU-hours a day.",
            grouped(u128::from(self.n())),
            self.share,
            num(step_s(self.s()), 4),
            num(step_s(1.0), 1),
            num(loss(self.s()) * 100.0, 2),
            num(gpu_hours_lost(self.n(), self.s()), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "tenth" => flag(want, self.share == tenth_share()),
            _ => false,
        })
    }
}

// The site's decision table.

/// The rows of the table: an Xid kind, and NVIDIA's immediate action.
const KINDS: [(&str, &str); 8] = [
    ("Xid 13, 31", "RESTART_APP"),
    ("Xid 43", "IGNORE"),
    ("Xid 92", "IGNORE"),
    ("Xid 94", "RESTART_APP"),
    ("Xid 63", "RESET_GPU_DEFERRED"),
    ("Xid 95", "RESET_GPU"),
    ("Xid 64", "RESET_GPU"),
    ("Xid 79", "CONTACT_SUPPORT"),
];

/// The responses a row can hold, with the hours a node is out for each.
const RESPONSES: [(&str, f64); 5] = [
    ("nothing", 0.0),
    ("requeue the job", 0.0),
    ("drain, reset GPU", 2.0),
    ("drain, reboot", 4.0),
    ("drain, hold for support", 72.0),
];

/// The least response each row's NVIDIA action needs, in the model.
const NEEDED: [usize; 8] = [1, 0, 0, 1, 0, 2, 2, 4];

/// The scripted week: (hour, node, kind).
const WEEK: [(u32, usize, usize); 23] = [
    (3, 4, 0),
    (9, 11, 0),
    (14, 2, 1),
    (20, 7, 0),
    (26, 4, 3),
    (31, 15, 2),
    (38, 9, 0),
    (44, 1, 0),
    (50, 13, 1),
    (57, 6, 5),
    (57, 6, 4),
    (63, 10, 0),
    (70, 3, 3),
    (78, 12, 0),
    (85, 8, 6),
    (92, 14, 2),
    (99, 5, 0),
    (106, 16, 1),
    (113, 2, 3),
    (121, 11, 7),
    (130, 9, 5),
    (130, 9, 4),
    (147, 7, 0),
];

/// What a table does to the week.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Outcome {
    /// Node-hours out of service.
    hours: f64,
    /// Jobs that died and were not requeued.
    lost: usize,
    /// Events that needed a drain and did not get one.
    through: usize,
    /// Drains for an application's own fault (Xid 13, 31, 43).
    app: usize,
    /// Xid 63s with no reset in their burst.
    owed: usize,
}

/// The strongest response a table gives the burst of event `i`: every
/// event on the same node in the same hour, which the site handles once.
fn burst_response(table: &[usize; 8], i: usize) -> usize {
    let (hour, node, _) = WEEK[i];
    WEEK.iter()
        .filter(|e| e.0 == hour && e.1 == node)
        .map(|e| table[e.2])
        .max()
        .unwrap_or(0)
}

/// Whether event `i` is the first of its burst (where its hours are paid).
fn opens_burst(i: usize) -> bool {
    let (hour, node, _) = WEEK[i];
    WEEK[..i].iter().all(|e| e.0 != hour || e.1 != node)
}

fn outcome(table: &[usize; 8]) -> Outcome {
    let mut o = Outcome {
        hours: 0.0,
        lost: 0,
        through: 0,
        app: 0,
        owed: 0,
    };
    for (i, (_, _, kind)) in WEEK.into_iter().enumerate() {
        let r = table[kind];
        let burst = burst_response(table, i);
        if opens_burst(i) {
            o.hours += RESPONSES[burst].1;
        }
        let need = NEEDED[kind];
        if need == 1 && r == 0 {
            o.lost += 1;
        }
        if need >= 2 && r < need {
            o.through += 1;
        }
        if kind <= 1 && r >= 2 {
            o.app += 1;
        }
        if kind == 4 && burst < 2 {
            o.owed += 1;
        }
    }
    o
}

/// Node-hours out of service for each of the 16 nodes.
fn per_node(table: &[usize; 8]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for (i, (_, node, _)) in WEEK.into_iter().enumerate() {
        if opens_burst(i) {
            out[node - 1] += RESPONSES[burst_response(table, i)].1;
        }
    }
    out
}

fn safe(o: &Outcome) -> bool {
    o.through == 0 && o.app == 0 && o.lost == 0
}

/// A decision table to fill, and the week it runs.
#[derive(Clone, Debug)]
struct Policy {
    table: [usize; 8],
    at: usize,
}

impl Policy {
    fn new(_spec: &FigureSpec) -> Self {
        Self {
            table: [0; 8],
            at: 0,
        }
    }
}

impl Figure for Policy {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((8.0, 14.0), "lf-small lf-bold", "Kind");
        svg.text((86.0, 14.0), "lf-small lf-bold", "NVIDIA says");
        svg.text((218.0, 14.0), "lf-small lf-bold", "n");
        svg.text((392.0, 14.0), "lf-small lf-bold lf-end", "your response");
        for (i, (kind, nvidia)) in KINDS.iter().enumerate() {
            let y = 20.0 + 19.0 * i as f64;
            let class = if i == self.at {
                "lf-chosen lf-box"
            } else {
                "lf-clear"
            };
            let n = WEEK.iter().filter(|e| e.2 == i).count();
            svg.hit(
                &format!("k:{i}"),
                &format!(
                    "{kind}, NVIDIA's immediate action {nvidia}, {n} this week: {}. Press to select.",
                    RESPONSES[self.table[i]].0
                ),
                |s| {
                    s.rect((4.0, y, 392.0, 17.0), 2.0, class);
                },
            );
            svg.text((8.0, y + 12.5), "lf-small", kind);
            svg.text((86.0, y + 12.5), "lf-small lf-mono", nvidia);
            svg.text((218.0, y + 12.5), "lf-small", &n.to_string());
            svg.text(
                (392.0, y + 12.5),
                "lf-small lf-end",
                RESPONSES[self.table[i]].0,
            );
        }
        svg.text(
            (8.0, 188.0),
            "lf-small lf-bold",
            "Hours out of service, nodes 1 to 16",
        );
        let hours = per_node(&self.table);
        for (k, h) in hours.iter().enumerate() {
            let x = 6.0 + 24.2 * k as f64;
            let class = if *h > 0.0 { "lf-fill-warn" } else { "lf-box" };
            svg.rect((x, 194.0, 22.0, 22.0), 2.0, class);
            svg.text(
                (x + 11.0, 209.0),
                "lf-tiny lf-mid",
                &if *h > 0.0 { num(*h, 0) } else { "0".to_owned() },
            );
        }
        let o = outcome(&self.table);
        let lines = [
            format!("{} node-hours out of service this week.", num(o.hours, 0)),
            format!(
                "Jobs left dead: {}. Faults let through: {}.",
                o.lost, o.through
            ),
            format!("Drains for an application's own fault: {}.", o.app),
            format!("Xid 63 resets still owed: {}.", o.owed),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 238.0 + 17.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = RESPONSES.iter().map(|r| r.0).collect();
        vec![pick(
            "response",
            "response for the selected row",
            &names,
            self.table[self.at],
        )]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("k:").and_then(|i| i.parse::<usize>().ok())
            && i < KINDS.len()
        {
            self.at = i;
        }
        if let Some(o) = action.picked("response") {
            self.table[self.at] = o.min(RESPONSES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let o = outcome(&self.table);
        format!(
            "Over the scripted week of {} on 16 nodes, this table keeps nodes out of service for {} node-hours, leaves {} dead, lets {} through, drains {} for an application's own fault and owes {} after Xid 63.",
            counted(WEEK.len(), "event", "events"),
            num(o.hours, 0),
            counted(o.lost, "job", "jobs"),
            counted(o.through, "fault", "faults"),
            counted(o.app, "time", "times"),
            counted(o.owed, "reset", "resets")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let o = outcome(&self.table);
        all_wanted(goal, |key, want| match key {
            "safe" => flag(want, safe(&o)),
            "cheap" => flag(want, safe(&o) && o.hours <= CHEAPEST),
            _ => false,
        })
    }
}

/// The fewest node-hours of any safe table, as a sweep of every table finds
/// it (each burst paid once, at its strongest response).
const CHEAPEST: f64 = 78.0;

/// Every table of the 5⁸, with what it does to the week.
#[cfg(test)]
fn every_table() -> Vec<([usize; 8], Outcome)> {
    let mut out = Vec::with_capacity(5usize.pow(8));
    let mut table = [0usize; 8];
    for code in 0..5usize.pow(8) {
        let mut c = code;
        for slot in &mut table {
            *slot = c % 5;
            c /= 5;
        }
        out.push((table, outcome(&table)));
    }
    out
}

// The lesson.

/// The run's sampled seconds flagged 0x4 on laptopone (Run 19).
const CAPPED_SAMPLES: usize = 20;

#[allow(clippy::too_many_lines)]
fn gpuhealth() -> Lesson {
    let base_fan = highest_below_base();
    let at_base = settled(&trace(base_fan, false, 0));
    let above = settled(&trace(base_fan + 5, false, 0));
    let g20 = conductance(f64::from(base_fan) / 100.0);
    let out20 = g20 * (TARGET - INLET);
    let total = Heat::new(&fig("gpuh-heat").set("fail", 1));
    let partial = Heat::new(&fig("gpuh-heat").set("fail", 1).set("left", 20));
    let (tf, pf) = (total.fired(), partial.fired());
    let after = |t: Option<i32>| t.map_or(0, |t| t - FAIL_AT);
    let hidden = hidden_failures();
    let slow = step_s(0.75);
    let lost75 = gpu_hours_lost(64, 0.75);
    let tenth = tenth_share();
    let tenth_s = f64::from(tenth) / 100.0;
    let mean_share = (63.0 + 0.75) / 64.0;
    let cheap = CHEAPEST;
    Lesson::new(
        "operations",
        "gpuhealth",
        "GPU health: errors, temperatures, throttling",
        40,
    )
    .summary("Tell a sick GPU from a healthy one and decide what to do with its node: read Xid lines by NVIDIA's catalogue and its actions, row remapping and contained errors, the clock event reasons and their counters, the slowdown and shutdown temperatures; alert on a GPU's clock against its peers rather than on its temperature; compute what one slow GPU costs a synchronous job; and turn it all into a decision table that Slurm's health check or Kubernetes' device plugin carries out.")
    .text(
        r##"
*Metrics, logs and alerts* ended on the part that fails most in an ML cluster: the GPU. A GPU reports in three places, and an operator reads all three:

- the driver's lines in the **kernel log**, `NVRM: Xid …`, one per error the driver handled;
- **NVML**, the driver's management library (`libnvidia-ml.so`), which `nvidia-smi` and every exporter read: temperatures, clocks, power, error counters, and why the clock is not higher;
- **DCGM**, NVIDIA's Data Center GPU Manager on top of NVML: field watches, health watches (`dcgmi health`), active diagnostics (`dcgmi diag`) and the Prometheus exporter `dcgm-exporter`.

This lesson decides what to *do* with a node once one of them speaks: leave it, restart a job, drain it, reset a GPU, reboot, or send a part back. Decoding the records themselves, from the GPU's and the BMC's side, is *Reading hardware errors: memory, disks, GPUs* in the next course.

**Why the clock is not higher.** NVML answers with a bit mask, `nvmlDeviceGetCurrentClocksEventReasons` (`nvml.h` of NVML 13.5.37, as vendored in NVIDIA's go-nvml at tag v0.13.5-0). Its bits, among others:

- `0x1` GPU idle: "Nothing is running on the GPU and the clocks are dropping to Idle state";
- `0x4` SW power cap: "The clocks have been optimized to ensure not to exceed currently set power limits";
- `0x8` HW slowdown: "reducing the core clocks by a factor of 2 or more", for "temperature being too high", an "External Power Brake Assertion" or power "too high";
- `0x10` sync boost, `0x20` SW thermal slowdown (keeping the GPU under its "GPU Max Operating Temperature"), `0x40` HW thermal slowdown, `0x80` HW power brake slowdown, `0x100` display clock setting, `0x200` board limit, `0x400` reliability; `0x0`: "No clock throttling".

The old name was *throttle* reasons: `nvmlDeviceGetCurrentClocksThrottleReasons` is marked `DEPRECATED(13.0)` in that header. `nvidia-smi --help-query-gpu` on both laptops (drivers 595.112.07 and 580.196.07) accepts either name, for example `"clocks_event_reasons.active" or "clocks_throttle_reasons.active"`, and prints the new one in its header whichever you asked for.
"##,
    )
    .task(
        &r##"
Read-only, on the learner's laptops (Run 19, 10 December 2026; nothing installed, no setting changed). No GPU load tool is installed, so the load was a short Python script, standard library only, that loaded a hand-written PTX kernel of chained FMAs through the driver's own `libcuda.so.1` (`cuModuleLoadData`, `cuLaunchKernel`) and relaunched it for 20 s, while a sampler ran beside it. laptopone, RTX 3050 Ti Laptop GPU, idle and then the sampler (lines cut where marked):

```
$ nvidia-smi --query-gpu=temperature.gpu,power.draw,clocks_throttle_reasons.active,utilization.gpu,clocks.current.graphics --format=csv
temperature.gpu, power.draw [W], clocks_event_reasons.active, utilization.gpu [%], clocks.current.graphics [MHz]
37, 6.24 W, 0x0000000000000001, 0 %, 210 MHz
$ timeout 27 nvidia-smi --query-gpu=timestamp,temperature.gpu,power.draw,clocks_throttle_reasons.active,utilization.gpu,clocks.current.graphics --format=csv -l 1
timestamp, temperature.gpu, power.draw [W], clocks_event_reasons.active, utilization.gpu [%], clocks.current.graphics [MHz]
...
2026/12/10 03:40:05.775, 38, 6.29 W, 0x0000000000000001, 0 %, 210 MHz
2026/12/10 03:40:06.775, 48, 18.53 W, 0x0000000000000004, 100 %, 1717 MHz
2026/12/10 03:40:07.775, 53, 60.00 W, 0x0000000000000004, 100 %, 1717 MHz
...
2026/12/10 03:40:25.779, 63, 59.91 W, 0x0000000000000004, 100 %, 1695 MHz
2026/12/10 03:40:26.779, 56, 48.83 W, 0x0000000000000000, 0 %, 1965 MHz
2026/12/10 03:40:27.779, 53, 26.53 W, 0x0000000000000000, 0 %, 1972 MHz
2026/12/10 03:40:28.779, 49, 21.53 W, 0x0000000000000001, 0 %, 367 MHz
```

{capped} samples in a row carry the same reason. *Inside a GPU server*, in the next course, reads this GPU's `Current Power Limit` as `60.00 W`. And from `nvidia-smi -q` after the load:

```
    Clocks Event Reasons Counters
        SW Power Capping                               : 0 us
        Sync Boost                                     : 0 us
        SW Thermal Slowdown                            : 0 us
        HW Thermal Slowdown                            : 0 us
        HW Power Braking                               : 0 us
```

Zero, after 20 s at the cap. Persistence mode is `Disabled` on this laptop, and between `nvidia-smi` calls the driver may let go of the GPU's state; whether that reset the counters, or whether this GPU does not count, the output does not say (my guess is the first; not checked). On a server, persistence is kept on precisely so that state like this survives.
"##
        .replace("{capped}", &CAPPED_SAMPLES.to_string()),
    )
    .word(
        "reason",
        "In laptopone's run, `clocks_event_reasons.active` reads `0x0000000000000004` while the load runs. Which reason is that? Name it as `nvidia-smi -q` prints it.",
        &[
            "SW Power Cap",
            "sw power cap",
            "sw_power_cap",
            "SwPowerCap",
            "software power cap",
            "power cap",
        ],
        "**SW Power Cap**, bit `0x4`, `nvmlClocksEventReasonSwPowerCap`: \"The clocks have been optimized to ensure not to exceed currently set power limits\". The power column agrees: from the second loaded sample on, 59.84 to 60.01 W against a 60 W limit, at 1 695 to 1 717 MHz. The two samples after the load stopped, still at a high clock, read `0x0` at 1 965 and 1 972 MHz; my reading of those two samples is that the cap, not the silicon, held the clock some 250 to 280 MHz down.
\nThe tempting answers misread the mask. `0x1` is the idle bit the GPU showed before and after. `0x8` is HW Slowdown, the hardware's cut by \"a factor of 2 or more\", and the clock here sat 12.6 to 13.7% under 1 965 MHz, not half. A power cap is not a fault: a GPU working at its limit is doing what it was set to do, and on a server the same bit is what a lowered power limit shows.",
    )
    .hint("Write the mask in binary: which bit is set? nvml.h lists them from 0x1 upwards.")
    .text(
        r##"
**Heat.** NVML names the temperatures that matter (`nvmlTemperatureThresholds_enum` in the same header): `SHUTDOWN`, "Temperature at which the GPU will shut down for HW protection"; `SLOWDOWN`, "Temperature at which the GPU will begin HW slowdown"; `GPU_MAX`, "GPU Temperature at which the GPU can be throttled below base clock". `nvidia-smi -q` on laptopone (RTX 3050 Ti) and then laptoptwo (MX150), Run 19, lines cut from the `Temperature` section:

```
        GPU Shutdown Temp                              : 100 C
        GPU Slowdown Temp                              : 97 C
        GPU Max Operating Temp                         : 105 C
        GPU Target Temperature                         : 87 C
```

```
        GPU Shutdown Temp                              : 102 C
        GPU Slowdown Temp                              : 97 C
        GPU Max Operating Temp                         : N/A
        GPU Target Temperature                         : 94 C
```

DCGM has the same as fields, `DCGM_FI_DEV_GPU_TEMP_SLOWDOWN_CELSIUS` and `DCGM_FI_DEV_GPU_TEMP_SHUTDOWN_CELSIUS`, both commented out in dcgm-exporter 4.10.0's default counters, so a site that wants them must switch them on.

So a GPU defends itself in steps. In the model, software lowers the clock to hold a target temperature (NVML's SW thermal slowdown holds the GPU under its "GPU Max Operating Temperature"; laptopone reports that as 105 C, above its shutdown at 100 C, so on this part the readings do not order the steps), hardware cuts the clock by half or more at the slowdown temperature, and the GPU turns off at shutdown. The MX150 went from 43 °C to 87 °C in 20 s of the same kind of load, and its clock from 1 746 to 1 695 MHz, 2.9% down, while `clocks_event_reasons.active` read `0x0000000000000000` the whole time: a clock that falls as the chip warms, with no reason named. My reading is that the GPU's boost picks a lower clock when hot and NVML does not call that a limit; the documentation quoted here does not say.
"##,
    )
    .figure(
        fig("gpuh-heat"),
        "A GPU as a thermal model, every number the model's: 30 °C inlet air; a thermal mass of 1 500 J/K; heat carried away at 2 + 15.5 × fan W per kelvin (fan from 0 to 1); power 80 + 620 × s³ W at clock share s of 2 000 MHz (base 1 400). Each second a software controller lowers the clock by 1% of the maximum while the GPU is above 85 °C, and raises it while below 84, never under 25%; at 90 °C the hardware halves it; at 95 °C the GPU would shut down, which no setting here reaches. The window is 40 minutes after 20 minutes of warming up; the fan can fail at 5 minutes. Top: this GPU's temperature; bottom: its clock (solid) and the clock of a peer whose fan stays healthy (dashed). T and C mark when each alert fires: temperature above the threshold, and the clock under 90% of the peer's, each for a full minute.",
    )
    .goal(
        "belowbase",
        "With the fan healthy, find the **highest** fan speed at which the GPU settles below its base clock of 1 400 MHz.",
        fig("gpuh-heat"),
        "belowbase=1",
        &format!(
            "{base_fan}%. There the fan carries away {} W per kelvin, so at the 85 °C target, 55 K over the inlet, {} W leave the GPU, and the controller settles where power matches it: 80 + 620 × s³ = {} gives s = {}, {} MHz, under the base. The model averages {} MHz over its last ten minutes, stepping by whole percent. At {}% it settles at {} MHz, above the base.
\nThe tempting answer is 65%, the highest speed at which the clock leaves its maximum: everything from there down is throttled, but only from {base_fan}% down is it below base. The model's 85 °C target plays the role of NVML's `GPU_MAX` threshold, the temperature at which the GPU \"can be throttled below base clock\". Note what the temperature does all along: it sits at the target. A throttled GPU is not a hot GPU.",
            num(g20, 3),
            num(out20, 1),
            num(out20, 1),
            num(((out20 - 80.0) / 620.0).cbrt(), 4),
            whole(((out20 - 80.0) / 620.0).cbrt() * MAX_MHZ),
            whole(at_base * MAX_MHZ),
            base_fan + 5,
            whole(above * MAX_MHZ)
        ),
    )
    .hint("Lower the fan in 5% steps and read the clock at 40 minutes against the base line.")
    .goal(
        "missed",
        "Make the fan fail so that the temperature alert stays silent for ten minutes after the failure while the clock alert fires within two.",
        fig("gpuh-heat").set("fail", 1),
        "missed=1",
        &format!(
            "Fail the fan partly, for example to 20% instead of 0%, with the alert at 88 °C (from 80%, anything from {}% to {}% does it). The controller then holds the GPU at about 85 °C, the hottest it gets is {} °C, and the temperature alert never fires; the clock sinks under 90% of the peer's and the clock alert fires {} s after the failure. A total failure, as the figure starts, is easier to see: the GPU overshoots to {} °C before the controller and the hardware slowdown catch it, and both alerts fire ({} s and {} s after the failure). Raising the threshold to 90 °C also hides it, for the hardware slowdown keeps the temperature from staying above 90 for a minute.
\nA partly failed fan, a clogged filter or a hot spot in the rack is the common case, and it is the one a temperature alert misses: the GPU turns heat into lost clock, by design. So alert on what the job feels, the clock against the clock of GPUs doing the same work, and keep the temperature for the dashboard.",
            hidden.first().copied().unwrap_or(0),
            hidden.last().copied().unwrap_or(0),
            num(partial.hottest(), 1),
            after(pf.clock),
            num(total.hottest(), 1),
            after(tf.temp),
            after(tf.clock)
        ),
    )
    .hint("A total failure is loud. What does the controller do when the fan only slows?")
    .text(
        r##"
**Counters of seconds.** dcgm-exporter 4.10.0 (30 November 2026, "ships with DCGM 4.8.0") reads its fields from `etc/default-counters.csv`; at that tag, switched on by default are `DCGM_FI_DEV_SM_CLOCK_HERTZ`, `DCGM_FI_DEV_GPU_TEMP_CELSIUS`, `DCGM_FI_DEV_BOARD_POWER_WATTS`, the row-remapping counters and `DCGM_FI_DEV_XID_ERROR`, a gauge: "Value of the last XID error encountered". Commented out, among others:

```
# DCGM_FI_DEV_GPU_POWER_THROTTLE_SECONDS_TOTAL,     counter, Time below application clocks due to power policy in seconds.
# DCGM_FI_DEV_GPU_THERMAL_THROTTLE_SECONDS_TOTAL,   counter, Time below application clocks due to thermal policy in seconds.
# DCGM_EXP_XID_ERRORS_TOTAL,   counter, Total XID errors observed since the counter was last reset.
```

A gauge that holds the *last* Xid cannot tell one Xid 79 from three; the counter can, and `increase()` over it is a count you can alert on. The throttle counters are the clock event reasons turned into seconds, so `rate()` of one, from the last lesson, is the share of time the GPU spent held down for that reason.

An alert on clock against peers, as a Prometheus rule (written for this lesson; not run here):

```
- alert: GpuSlowerThanPeers
  expr: DCGM_FI_DEV_SM_CLOCK_HERTZ < 0.9 * scalar(quantile(0.5, DCGM_FI_DEV_SM_CLOCK_HERTZ))
  for: 1m
```

`quantile(0.5, …)` is the median over every GPU it selects, so select only GPUs doing the same work (one job's, or only busy ones): an idle GPU drops its clock by design, reason `0x1`.
"##,
    )
    .about(
        "seconds",
        "On one GPU of a training job, `increase(DCGM_FI_DEV_GPU_POWER_THROTTLE_SECONDS_TOTAL[1h])` returns 1 260. For what percentage of that hour was it held below its application clocks by power?",
        1260.0 / 3600.0 * 100.0,
        0.5,
        "%",
        "35%. The counter grows by one second for every second the GPU is held down for that reason, so 1 260 s in 3 600 s is 0.35, which is also what `rate(…[1h])` returns. Where the counter is a share of time, `rate` is that share directly.
\nThe tempting 21 divides by 60, reading the counter in minutes; the help line says \"in seconds\". And note what the share does not say: how far the clock fell in those seconds. A GPU held 35% of the time at 2% below its clock loses less than one held 5% of the time at half; pair the counter with the clock itself.",
    )
    .hint("The counter's unit is seconds; the window is 3 600 of them.")
    .text(
        r##"
**Xids.** NVIDIA's "Working with Xid Errors" (Docs Hub, "Xid Errors", last updated 4 December 2026): "Under Linux, the Xid error messages are logged in the kernel log buffer", with this example:

```
NVRM: Xid (0000:03:00): 14, Channel 00000001
```

In NVIDIA's reading of it, `0000:03:00` is the GPU's PCI bus, device and function, `14` the Xid, and what follows is data particular to that Xid. NVIDIA's pages show the bus id both bare and as `PCI:0000:…` (the catalogue's decode worksheet writes `Xid (PCI:0000:BB:DF): <Xid Number> …`); matching `NVRM: Xid` catches either. `sudo dmesg | grep -i -E 'NVRM|Xid'` found no Xid on either laptop; on laptopone it printed (Run 19; the MAC address replaced):

```
[    0.967660] r8169 0000:03:00.0 eth0: RTL8168h/8111h, (removed), XID 541, IRQ 57
[    2.442706] NVRM: loading NVIDIA UNIX Open Kernel Module for x86_64  595.112.07  Release Build  (dvs-builder@U22-I3-AL23-31-2)  Tue Oct 20 09:16:38 UTC 2026
```

The first line is the Realtek network driver naming its chip's version, `XID 541`: a health check that matches `xid` regardless of case, as the `grep -i` above did, would have drained this laptop. Match `NVRM: Xid`, as NVIDIA's page says: "Grep for “NVRM: Xid” to find all the Xid messages."

**The catalogue** ("Analyzing Xid Errors with the Xid Catalog", same date; it names no single driver branch, and its Xid 154 column cites R565 to R575) gives each Xid a mnemonic, the products it applies to (A100, H-x00, B-x00, GB-x00, Rubin), a **Tenant In-Operation Action** (what to do now) and a **Tenant Investigatory Action** (what to do next), from a fixed list: `RESTART_APP`, "The application should be restarted"; `IGNORE`, "No Action required"; `RESET_GPU_DEFERRED`, "Reset the GPU at the next available opportunity"; `RESET_GPU` (with prerequisites in NVIDIA's reset documentation); `RESTART_BM`, "Restart bare metal, system should be restarted"; `CONTACT_SUPPORT`, "Please contact your support organization for further investigation"; `XID_154`, "Follow XID 154 reported guidance"; and workflows. The rows this lesson uses, as code, description, in-operation and investigatory action:

- 13 "Graphics Engine Exception", `RESTART_APP`, `WORKFLOW_XID_13`; 31 "GPU memory page fault", `RESTART_APP`, `WORKFLOW_XID_31`; 43 "GPU stopped processing", `IGNORE`, `REPORT_ISSUE`. Of 43: "The GPU remains in a healthy state."
- 48 "Double Bit ECC Error", `WORKFLOW_XID_DBE` for both; 92 "High single-bit ECC error rate", `IGNORE`, `CONTACT_SUPPORT`.
- 63 "GPU memory remapping event", `RESET_GPU_DEFERRED` for both; 64 "GPU memory remapping failure", `RESET_GPU`, `CONTACT_SUPPORT`.
- 94 "Contained memory error", `RESTART_APP`, `IGNORE`; 95 "Uncontained memory error", `RESET_GPU`, `IGNORE`.
- 79 "GPU has fallen off the bus", `CONTACT_SUPPORT` for both: the driver "finds that the GPU is not accessible".
- 119 "GSP RPC Timeout", `RESET_GPU`, `REPORT_ISSUE`; 120 "GSP Error", `RESET_GPU`, `INVESTIGATE_SW`; both "may be logged when an error occurs in code running on the GSP core of the GPU".
- 74, NVLink, `WORKFLOW_NVLINK_ERR`: marked as applying to A100 and H-x00 only.
"##,
    )
    .text(
        r##"
**Memory: containment, remapping, retirement.** Of 94 and 95 the catalogue says they are "logged when GPU drivers handle errors in GPUs that support error containment," … "starting with NVIDIA A100 GPUs." With 94, "these errors are contained to one application, and the application that encountered this error must be restarted. All other applications running at the time of the Xid are unaffected. It is recommended to reset the GPU when convenient." With 95, "these errors affect multiple applications, and the affected GPU must be reset before applications can restart." That is what **containment** means: the hardware knows which process the bad data reached, and only that process dies.

NVIDIA's "GPU Memory Error Management" (last updated 11 November 2026) explains the repair. A row of DRAM with errors is replaced by a spare row: **row remapping**, a "replacement for … the page retirement scheme used in prior generation GPUs". The older **page retirement**, which hides a bad page from allocation, "Supported a maximum of 64 retirements for the frame buffer"; remapping "Supports up to 512". And "The process of row-remapping requires a GPU reset to take effect": hence 63's `RESET_GPU_DEFERRED`. Its "RMA Policy": "the RMA criteria is met when the row-remapping failure flag is set and validated by the field diagnostic", which is set, among other cases, "After 512 total remappings for an uncorrectable memory error have occurred". Its table of supported GPUs gives error containment to GA100, GH100 and GB10x, and row remapping to those and to GA10x and Ada AD10x.

The laptops have none of it: `ECC Mode` `N/A`, `Retired Pages` `N/A` and `Remapped Rows : N/A` on both (Run 19), though laptopone's chip is a GA10x. My reading: the guide's table names chip families, and this GeForce product has no ECC to drive a remapping. On GPUs like these, what can be watched is temperature, clocks, power and Xids.

**Xid 154** "will be seen in conjunction with other Xids and summarizes the recovery action required for other Xids", as in the catalogue's example "Xid 154 GPU recovery action changed from 0x0 (none) to 0x2 (node Reboot Required)". Its values: "none", "Drain P2P", "Drain and Reset", "GPU Reset Required", "node Reboot Required". The catalogue's parsing policy: "If XID 154 is seen in this burst, the guidance from that message should override these actions." The same state is in `nvidia-smi -q`, as `GPU Recovery Action : None` on both laptops.
"##,
    )
    .figure(
        fig("gpuh-xid"),
        "A night of one node's kernel log, as a model: fifteen Xid lines on four GPUs, written in the shape of NVIDIA's example (bus id, Xid, then data); the data after the comma (`pid 4101`, or `no pid`) is the model's, except line 15's, which is the catalogue's own Xid 154 message. The drawing shows each line's time, bus and Xid; the readout gives the selected line in full with the catalogue's description. Press a line, then pick its **immediate action** (the catalogue's Tenant In-Operation Action); the tally below counts how many you classified as the catalogue does. Mark the line after which the node must be drained. The model's site drains for `RESET_GPU`, `CONTACT_SUPPORT`, and an Xid 154 that asks for more than none; that rule is the site's, not NVIDIA's.",
    )
    .goal(
        "classify",
        "Classify all fifteen lines as the catalogue does, and mark the line after which the node must be drained.",
        fig("gpuh-xid"),
        &format!("right=15&drain={}", drain_line()),
        &format!(
            "Line {}, the Xid 95 on 0000:3b:00: \"the affected GPU must be reset before applications can restart\", and a reset needs the GPU empty, so no new job goes there. Everything before it leaves the node in service: 13 and 31 are the application's (`RESTART_APP`), 43 and 92 are `IGNORE` now (92's investigatory action is `CONTACT_SUPPORT`: worth a ticket, not a drain), and 94 on the same GPU was contained (`RESTART_APP`). The 63 that follows the 95 asks only for a deferred reset, which the drain already brings.
\nThe burst at 04:02 on 0000:af:00 shows why Xid 154 exists: a GSP timeout and error (`RESET_GPU`), a double-bit error (`WORKFLOW_XID_DBE`), the GPU off the bus (`CONTACT_SUPPORT`), and then 154, \"node Reboot Required\". Read one by one they disagree; the catalogue says the 154's guidance overrides them. The tempting drain line is 6, the first uncorrectable memory error; but 94 is contained, and draining on it takes a whole node out for one process's misfortune.",
            drain_line()
        ),
    )
    .hint("Find the first line whose immediate action needs the GPU empty or the node down.")
    .text(
        r##"
**Who acts.** Slurm 26.11 (`slurm.conf.5` at tag slurm-26-11-0-1): `HealthCheckProgram` is a "Fully qualified pathname of a script to execute as user root periodically on all compute nodes that are **not** in the NOT_RESPONDING state"; "Any action to be taken must be explicitly performed by the program (e.g. execute "scontrol update NodeName=foo State=drain Reason=tmp_file_system_full" to drain a node)". `HealthCheckInterval`: "The default value is zero, which disables execution." It also runs "when the slurmd daemon is first started and before it registers", so a node the program drains takes no job from its first registration. The same page says the program "will be killed if it does not terminate normally within 60 seconds", and defines `HealthCheckTimeout`, "The default value is 60": the first sentence holds only for the default. `scontrol.1` at the tag: `DRAIN` "Indicates that no new jobs may be started on this node. Existing jobs are allowed to run to completion"; `DOWN` will "Stop all running and suspended jobs". New in 26.11, one GPU can be drained and the rest of the node kept, the node then `DEGRADED`; its own example:

```
scontrol update TresName=gres/gpu NodeName=tux1 Index=3 Action=Drain Reason=bad_gpu
```

A ready-made program is LBNL Node Health Check (github.com/mej/nhc, 1.5.1 of 19 November 2026), configured in its README with `HealthCheckProgram=/usr/sbin/nhc` and `HealthCheckInterval=300`. Its `scripts/csc_nvidia_smi.nhc` was written at CSC in Finland (its header, 2015): it turns `nvidia-smi`'s exit codes into reasons, 15 into "The GPU has fallen off the bus or has otherwise become inaccessible".

**Kubernetes 1.37.** *GPUs in Kubernetes* showed the kubelet lowering a node's allocatable GPUs when the device plugin reports one unhealthy. What makes it unhealthy, in NVIDIA's k8s-device-plugin at v0.20.2 (`internal/rm/health.go`): it registers for NVML's Xid, double-bit and single-bit ECC events, then logs "Skipping non-nvmlEventTypeXidCriticalError event" for all but Xids; it ignores Xids 13, 31, 43, 45, 68 and 109 as "Application errors: the GPU should still be healthy" (more with `DP_DISABLE_HEALTHCHECKS`); every other Xid marks the GPU unhealthy. Where `internal/plugin/server.go` marks it, the code says "FIXME: there is no way to recover from the Unhealthy state."; devices start healthy again only when the plugin restarts. Its list differs from the catalogue both ways: 109 is ignored, though the catalogue's action for it is `XID_154_EVAL`, not an application's restart. node-problem-detector (v1.37.0) watches the kernel log, but its shipped `kernel-monitor.json` has no `NVRM` rule; you write one, and it only reports a condition: its README leaves acting to "remedy systems".
"##,
    )
    .choice(
        "plugin",
        "A pod's process on GPU 2 hits a contained memory error, Xid 94. What does NVIDIA's device plugin v0.20.2 do with GPU 2?",
        &[
            "Marks it unhealthy, so no new pod is given it, though the catalogue's action is RESTART_APP and other applications are unaffected",
            "Ignores it, as it ignores Xids 13 and 31, because 94 is the application's own fault",
            "Resets GPU 2 as soon as the pod has exited, as the catalogue recommends",
            "Drains the whole node through the kubelet, so that all its pods are moved",
        ],
        0,
        "It marks GPU 2 unhealthy. 94 is not in the plugin's list of ignored Xids (13, 31, 43, 45, 68, 109), and any Xid not in it marks the device unhealthy; the kubelet then lowers the node's allocatable count, and the GPU stays out of new pods while the plugin runs. NVIDIA's catalogue says of 94: \"All other applications running at the time of the Xid are unaffected\", and asks for the restart of one application and a reset \"when convenient\". For 94 the plugin is stricter than the catalogue, which costs a GPU, not a wrong answer (for 109, which it ignores, it is laxer).
\nIt is not ignored: the list is in the code, and 94 is a memory error, not the application's bug. The plugin resets nothing and drains nothing: it only reports. Resets, drains and returns are the operator's, or a remedy system's, to do.",
    )
    .hint("The plugin's ignore list is short and fixed in health.go; is 94 on it?")
    .text(
        r##"
**Throttling is training's silent failure.** A data-parallel job, *All-reduce and the network under it*, ends every step with an all-reduce, and no GPU can start the next step before the slowest has finished: the step is a maximum, not an average, the tail of *Measuring a network* in another form. A GPU at 80% of its clock is a job at 80% of its compute, whatever the other thousand do. Meta's Llama 3 paper (arXiv 2407.21783) saw it in the weather: "we noted a diurnal 1-2% throughput variation based on time-of-day", from "higher mid-day temperatures impacting GPU dynamic voltage and frequency scaling".

The model for the next figure: a step computes for 0.9 s on a GPU at full clock and then all-reduces for 0.1 s, with nothing overlapped (both the model's). With the slowest GPU at clock share s, a step takes 0.9 ÷ s + 0.1 seconds.
"##,
    )
    .number(
        "slowstep",
        "A 64-GPU job, the model above. One GPU is held at 75% of its clock. How many seconds does a step take?",
        slow,
        "s",
        &format!(
            "{} s: 0.9 ÷ 0.75 = 1.2 s of compute on the slow GPU, then the 0.1 s all-reduce, which no GPU can start before it. The job runs {}% slower than at 1.0 s.
\nThe tempting {} s averages the clocks, (63 + 0.75) ÷ 64 = {} of full speed; a synchronous step does not average, it waits. Each of the other 63 GPUs idles 0.3 s a step, busy and reporting nothing wrong.",
            num(slow, 2),
            num(loss(0.75) * 100.0, 1),
            num(COMPUTE_S / mean_share + COMM_S, 4),
            num(mean_share, 4)
        ),
    )
    .hint("The step ends when the slowest GPU ends its compute, then the all-reduce runs.")
    .figure(
        fig("gpuh-step"),
        "One step of a synchronous job, as the model above: 0.9 s of compute at full clock and a 0.1 s all-reduce, not overlapped (the model's). Eight GPUs are drawn; the bottom one is held at the clock share you set, and the others wait for it (faint) before the all-reduce. The loss is 1 − (step at full clock ÷ step now); GPU-hours lost a day are that share of the job's GPUs × 24 h.",
    )
    .goal(
        "tenth",
        "Find the **highest** clock share of the slow GPU (whole percent) at which the job loses a tenth of its speed or more.",
        fig("gpuh-step"),
        "tenth=1",
        &format!(
            "{tenth}%. A step then takes 0.9 ÷ {} + 0.1 = {} s, and 1 − 1 ÷ {} = {}%: just over a tenth. At {}% it is {} s and {}%.
\nThe tempting 90% reasons that a tenth less clock loses a tenth; but the all-reduce does not slow with the clock, so the loss is always less than the clock's. Solve 0.9 ÷ s + 0.1 = 1 ÷ 0.9: s = 0.9 ÷ (1.111… − 0.1) ≈ 0.890, and 89% is the highest whole percent at or under it. The job size does not change the share lost, only the GPU-hours: try 8 and 4 000.",
            num(tenth_s, 2),
            num(step_s(tenth_s), 4),
            num(step_s(tenth_s), 4),
            num(loss(tenth_s) * 100.0, 2),
            tenth + 1,
            num(step_s(tenth_s + 0.01), 4),
            num(loss(tenth_s + 0.01) * 100.0, 2)
        ),
    )
    .hint("Move the slider down from 100% and watch the loss cross 10%.")
    .about(
        "gpuhours",
        "The job of the earlier question, 64 GPUs with one held at 75%, runs for a day. How many GPU-hours does that one GPU cost the job?",
        lost75,
        0.5,
        "GPU-hours",
        &format!(
            "About {}. The job runs at 1.0 ÷ 1.3 of its speed, losing 1 − 1 ÷ 1.3 = {}% of every GPU's day: 64 × 24 × {} = {} GPU-hours, the work of almost 15 GPUs for a day thrown away by one.
\nThe tempting {} uses the 30% longer step as the share lost: a step 30% longer loses 23%, not 30%, of the work. The tempting 6 counts only the slow GPU's own lost quarter of a day and forgets the 63 that wait for it. On the course's model site of 1 000 nodes of 4 GPUs, one such GPU in a 4 000-GPU job costs {} GPU-hours a day.",
            num(lost75, 1),
            num(loss(0.75) * 100.0, 2),
            num(loss(0.75), 4),
            num(lost75, 1),
            num(64.0 * 24.0 * 0.3, 1),
            whole(gpu_hours_lost(4000, 0.75))
        ),
    )
    .hint("Share of speed lost × GPUs × 24 hours.")
    .text(
        r##"
**From signals to a table.** A site writes down, per signal, what it does, and its health check carries it out: per Xid by the catalogue's immediate action; per counter (remapping pending, remapping failed, a clock under its peers for a minute) by a threshold the site chooses. DCGM gives a check two tools. Health watches run in the background while jobs do: `dcgmi health --set pmi --group 1`, the documentation's example, picks the systems to watch by letter (`t` is "Thermal and power health."), and `dcgmi health --check` will "Evaluate watched systems and report incidents." Diagnostics, `dcgmi diag -r 1` to `-r 4`, are active tests, "invasive, requiring exclusive access to the target GPUs", from "< 2.5 Seconds" at level 1 to "< 2.25 hours on 8 GPU systems" at level 4: a check for a drained node, never for a busy one. DCGM's installation page supports "All NVIDIA Maxwell™ and newer non-datacenter GPUs", but "On non-datacenter GPUs, some DCGM functionality is unavailable": diagnostics at level 1, higher levels only where explicitly supported, and "Policy registration and notification are restricted to datacenter GPUs". Not run here: no DCGM is installed on the laptops.

How often the table fires, in published numbers: in the Llama 3 paper's table of 419 unexpected interruptions in a 54-day snapshot on "up to 16K H100 GPUs", the rows the paper files under GPU (faulty GPU 148, HBM3 memory 72, SRAM memory 19, GPU system processor 17, silent data corruption 6, thermal interface and sensor 6) add up to 268, 64.0% by my sum. The paper's text says 58.7%, which is the sum of its percentage column, whose first entry, 30.1%, does not match 148 of 419 (35.3%); the counts sum to 419 and every other row's percentage down to 1.4% matches its count, so the 30.1% looks like the slip (my inference); the paper does not say. A study of the Delta system's 1 056 A100s and H100s (arXiv 2503.11901; 11.7 million GPU hours over 2.5 years) found its H100s' memory with "3.2x lower per-GPU MTBE for memory errors" than its A100s' (MTBE, mean time between errors). *Failure*, next, turns such counts into rates.
"##,
    )
    .figure(
        fig("gpuh-policy"),
        "A site's decision table, run against a scripted week of 23 events on 16 nodes (all the model's). Press a row, then pick its response. Each response keeps the node out for the model's hours: a GPU reset 2, a reboot 4, holding the node for support 72. The model scores a response against NVIDIA's immediate action: `RESTART_APP` needs at least the job requeued (or the job is left dead); `RESET_GPU` needs at least a drain and a reset, and `CONTACT_SUPPORT` holding the node (or the fault is let through, and the next job there fails); a drain for Xid 13, 31 or 43 is a drain for the application's own fault. Events on the same node in the same hour are one burst, handled once, as the catalogue's parsing policy reads a burst: the node is out for the strongest response among them, not for each. An Xid 63 whose burst has no reset is counted as owed, not let through: its action is deferred.",
    )
    .goal(
        "safe",
        "Fill the table so that no fault is let through, no job is left dead, and no node is drained for an application's own fault.",
        fig("gpuh-policy"),
        "safe=1",
        &format!(
            "Requeue the job for Xid 13 and 31 (no less, or jobs are left dead; no more, or a node is drained for the application's fault); at least a requeue for 94; anything short of a drain for 43; at least a reset for 95 and 64; and holding the node for support on 79. 92 and 63 may take anything. The cheapest such table keeps nodes out for {} node-hours: two 95s and one 64 at 2 hours each and the one 79 at 72. Twelve tables cost that, differing only in the rows that may take anything, and none owes a reset: each 63 this week came with a 95 on the same node in the same hour, and the reset done for the 95 is the one the 63 asks for \"at the next available opportunity\". Giving the 63 row its own reset changes nothing here; a 63 on its own, with no drain coming, is where a site chooses between a reset now and waiting for the node's next drain.
\nThe tempting table drains on every memory error, 94 and 92 included: safe, but it takes nodes out for faults the catalogue says leave other work \"unaffected\" or need no action now. The other tempting one requeues on 95: the job restarts on a GPU that \"must be reset before applications can restart\", and fails again.",
            num(cheap, 0)
        ),
    )
    .hint("Go down NVIDIA's column: which actions need the GPU empty, and which only a job restarted?")
    .text(
        "**What you can do now**

- Read a GPU's clock event reasons as a bit mask, under either of their names, and its slowdown and shutdown temperatures.
- Find Xids in the kernel log by their exact prefix, and give each its immediate and investigatory action from NVIDIA's catalogue, with Xid 154 overriding a burst.
- Tell a contained memory error from an uncontained one, row remapping from page retirement, and know which needs a reset now and which later.
- Alert on a GPU's clock against its peers', and use the throttle counters' `rate` as a share of time.
- Compute what one slow GPU costs a synchronous job, as a step time and in GPU-hours a day.
- Write a decision table and have Slurm's `HealthCheckProgram` or a Kubernetes remedy carry it out; know what NVIDIA's device plugin does by itself.

Next: failure as a rate.",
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("operations.gpuhealth.{key}");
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

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = gpuhealth();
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
            ["gpuh-heat", "gpuh-xid", "gpuh-step", "gpuh-policy"]
        );
        let Some(Stage::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: failure as a rate."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        let all = texts(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(!all.contains("{capped}"));
    }

    #[test]
    fn the_thermal_model_settles_where_the_text_says() {
        // Full clock needs 700 W out at 85 °C: G ≥ 700 / 55, fan ≥ 70%.
        assert!((power(1.0) - 700.0).abs() < 1e-9);
        assert!(settled(&trace(70, false, 0)) > 0.999);
        assert!(settled(&trace(65, false, 0)) < 0.99);
        // Below base from 20% down; 25% settles above.
        assert_eq!(highest_below_base(), 20);
        let at20 = settled(&trace(20, false, 0));
        assert!((at20 - 0.68).abs() < 0.005, "{at20}");
        assert!((settled(&trace(25, false, 0)) - 0.73).abs() < 0.005);
        // The analytic answer: 80 + 620 s³ = 5.1 × 55.
        let s = ((5.1 * 55.0 - 80.0) / 620.0_f64).cbrt();
        assert!((s * MAX_MHZ - 1372.79).abs() < 0.01);
        // No setting reaches shutdown, as the caption says.
        for fan in (0..=100).step_by(5) {
            for left in (0..fan).step_by(5) {
                assert!(trace(fan, true, left).iter().all(|k| !k.off));
            }
        }
        // A healthy GPU at 80% runs cool and at full clock.
        let h = Heat::new(&fig("gpuh-heat"));
        assert!(
            h.hottest() < 80.0
                && h.fired()
                    == Fired {
                        temp: None,
                        clock: None
                    }
        );
    }

    #[test]
    fn the_fan_failures_fire_as_the_text_says() {
        let total = Heat::new(&fig("gpuh-heat").set("fail", 1));
        let f = total.fired();
        assert_eq!(f.temp.map(|t| t - FAIL_AT), Some(83));
        assert_eq!(f.clock.map(|t| t - FAIL_AT), Some(85));
        assert!((total.hottest() - 90.1).abs() < 0.05, "{}", total.hottest());
        assert!(!total.missed());
        let partial = Heat::new(&fig("gpuh-heat").set("fail", 1).set("left", 20));
        let f = partial.fired();
        assert_eq!(f.temp, None);
        assert_eq!(f.clock.map(|t| t - FAIL_AT), Some(90));
        assert!(partial.hottest() < 88.5 && partial.hottest() > 88.0);
        assert!(partial.missed());
        // At 90 °C the total failure is missed too.
        let high = Heat::new(&fig("gpuh-heat").set("fail", 1).set("alert", 90));
        assert!(high.missed());
        assert_eq!(hidden_failures(), [15, 20, 25, 30, 35]);
        // Every state that meets the goal has the alert above the hottest
        // temperature held for a minute, and the clock alert within 2 min.
        for fan in (0..=100).step_by(10) {
            for left in (0..fan).step_by(10) {
                for alert in [85, 88, 90] {
                    let h = Heat::new(
                        &fig("gpuh-heat")
                            .set("fan", fan)
                            .set("fail", 1)
                            .set("left", left)
                            .set("alert", alert),
                    );
                    if h.missed() {
                        let f = h.fired();
                        assert!(f.temp.is_none());
                        assert!(f.clock.is_some_and(|t| t - FAIL_AT <= 120));
                    }
                }
            }
        }
    }

    #[test]
    fn the_heat_figure_reaches_its_goals() {
        let lesson = gpuhealth();
        let (mut f, g) = goal(&lesson, "belowbase");
        assert!(!f.reached(&g));
        f.act(&set("fan", 25.0));
        assert!(!f.reached(&g), "25% settles above base");
        f.act(&set("fan", 15.0));
        assert!(!f.reached(&g), "15% is below base but not the highest");
        f.act(&set("fan", 20.0));
        assert!(f.reached(&g), "{}", f.readout());
        let (mut f, g) = goal(&lesson, "missed");
        assert!(!f.reached(&g));
        f.act(&set("left", 20.0));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("90 s after the failure"));
    }

    #[test]
    fn the_xid_lines_are_the_catalogues() {
        // Immediate actions as the catalogue gives them.
        let want = [
            (13, "RESTART_APP"),
            (31, "RESTART_APP"),
            (43, "IGNORE"),
            (92, "IGNORE"),
            (94, "RESTART_APP"),
            (95, "RESET_GPU"),
            (63, "RESET_GPU_DEFERRED"),
            (119, "RESET_GPU"),
            (120, "RESET_GPU"),
            (48, "WORKFLOW_XID_DBE"),
            (79, "CONTACT_SUPPORT"),
            (154, "XID_154"),
        ];
        for line in LINES {
            let (_, action) = want
                .iter()
                .find(|(x, _)| *x == line.xid)
                .expect("every Xid is listed");
            assert_eq!(ACTIONS[line.action], *action, "Xid {}", line.xid);
        }
        assert_eq!(drain_line(), 8);
        assert_eq!(LINES[7].xid, 95);
        assert_eq!(
            needs(LINES.iter().map(|l| l.action)),
            "what Xid 154 says: drain and reboot"
        );
        // Kinds of the policy table agree with the lines.
        for (kind, action) in KINDS {
            assert!(ACTIONS.contains(&action), "{kind}");
        }
    }

    #[test]
    fn the_xid_figure_reaches_its_goal() {
        let lesson = gpuhealth();
        let (mut f, g) = goal(&lesson, "classify");
        assert_eq!(g, "right=15&drain=8");
        for (i, line) in LINES.iter().enumerate() {
            f.act(&hit(&format!("l:{i}")));
            f.act(&choose("action", line.action));
        }
        assert!(!f.reached(&g), "no drain line yet");
        f.act(&hit("l:5"));
        f.act(&press("drain"));
        assert!(!f.reached(&g), "line 6 is too early");
        f.act(&hit("l:7"));
        f.act(&press("drain"));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.readout().contains("draining after line 8"));
        assert!(f.draw().contains("drain"));
    }

    #[test]
    fn the_step_arithmetic_holds() {
        assert!((step_s(1.0) - 1.0).abs() < 1e-12);
        assert!((step_s(0.75) - 1.3).abs() < 1e-12);
        assert!((gpu_hours_lost(64, 0.75) - 354.461_538).abs() < 1e-5);
        assert_eq!(tenth_share(), 89);
        assert!(loss(0.89) >= 0.1 && loss(0.90) < 0.1);
        let lesson = gpuhealth();
        let (v, t) = asked(&lesson, "slowstep");
        assert!((v - 1.3).abs() <= t + 1e-12);
        let (v, t) = asked(&lesson, "gpuhours");
        assert!((v - 354.46).abs() <= t);
        let (v, t) = asked(&lesson, "seconds");
        assert!((v - 35.0).abs() <= t);
    }

    #[test]
    fn the_step_figure_reaches_its_goal() {
        let lesson = gpuhealth();
        let (mut f, g) = goal(&lesson, "tenth");
        assert!(!f.reached(&g));
        f.act(&set("share", 90.0));
        assert!(!f.reached(&g));
        f.act(&set("share", 88.0));
        assert!(!f.reached(&g), "88 loses more, but is not the highest");
        f.act(&set("share", 89.0));
        assert!(f.reached(&g), "{}", f.readout());
        f.act(&choose("gpus", 3));
        assert!(f.reached(&g), "the size does not change the share");
        assert!(f.readout().contains("4\u{202f}000"));
    }

    #[test]
    fn the_policy_scores_as_the_caption_says() {
        let none = outcome(&[0; 8]);
        assert_eq!(none.through, 4);
        assert_eq!(none.lost, 12);
        assert_eq!(none.app, 0);
        assert_eq!(none.owed, 2);
        let best = [1, 0, 0, 1, 0, 2, 2, 4];
        let o = outcome(&best);
        assert!(safe(&o) && (o.hours - 78.0).abs() < 1e-9);
        // Draining on every memory error is safe but dearer.
        let wide = [1, 0, 2, 2, 2, 2, 2, 4];
        let o = outcome(&wide);
        assert!(safe(&o) && (o.hours - 88.0).abs() < 1e-9 && o.owed == 0);
        // A reset on the 63 row adds nothing: its burst's 95 pays it.
        let mut both = best;
        both[4] = 2;
        assert_eq!(outcome(&both), outcome(&best));
        assert_eq!(outcome(&best).owed, 0);
        // The sweep: no table pays twice for one burst, no safe table owes
        // a reset, and twelve safe tables cost the least.
        let all = every_table();
        for (table, o) in &all {
            let mut once = 0.0;
            let mut seen: Vec<(u32, usize)> = Vec::new();
            for (hour, node, _) in WEEK {
                if !seen.contains(&(hour, node)) {
                    seen.push((hour, node));
                    once += WEEK
                        .iter()
                        .filter(|e| e.0 == hour && e.1 == node)
                        .map(|e| RESPONSES[table[e.2]].1)
                        .fold(0.0, f64::max);
                }
            }
            assert!((o.hours - once).abs() < 1e-9, "{table:?}");
            if safe(o) {
                assert_eq!(o.owed, 0, "{table:?}");
                assert!((per_node(table).iter().sum::<f64>() - o.hours).abs() < 1e-9);
            }
        }
        assert_eq!(all.iter().filter(|(_, o)| safe(o)).count(), 1800);
        let cheapest = all
            .iter()
            .filter(|(_, o)| safe(o))
            .map(|(_, o)| o.hours)
            .fold(f64::INFINITY, f64::min);
        assert!((cheapest - CHEAPEST).abs() < 1e-9);
        let least = all
            .iter()
            .filter(|(_, o)| safe(o) && (o.hours - CHEAPEST).abs() < 1e-9)
            .count();
        assert_eq!(least, 12);
        // Requeueing on 95 lets it through.
        let mut soft = best;
        soft[5] = 1;
        assert_eq!(outcome(&soft).through, 2);
        assert_eq!(WEEK.iter().filter(|e| e.2 == 0).count(), 9);
        assert!(WEEK.iter().all(|e| (1..=16).contains(&e.1) && e.0 < 168));
    }

    #[test]
    fn the_policy_figure_reaches_its_goal() {
        let lesson = gpuhealth();
        let (mut f, g) = goal(&lesson, "safe");
        assert!(!f.reached(&g));
        for (row, r) in [(0, 1), (3, 1), (5, 2), (6, 2)] {
            f.act(&hit(&format!("k:{row}")));
            f.act(&choose("response", r));
        }
        assert!(!f.reached(&g), "79 still let through");
        f.act(&hit("k:7"));
        f.act(&choose("response", 4));
        assert!(f.reached(&g), "{}", f.readout());
        assert!(f.reached("cheap=1"));
        assert!(f.readout().contains("78 node-hours"));
    }

    #[test]
    fn the_numbers_in_the_text_are_computed() {
        let lesson = gpuhealth();
        let all = texts(&lesson);
        assert!(all.contains("20 samples in a row"));
        assert!(all.contains("1\u{202f}373 MHz, under the base"));
        assert!(all.contains("averages 1\u{202f}360 MHz"));
        assert!(all.contains("settles at 1\u{202f}460 MHz"));
        assert!(all.contains("90 s after the failure"));
        assert!(all.contains("1.3 s"));
        assert!(all.contains("354.5 GPU-hours"));
        assert!(all.contains("78 node-hours"));
        // Llama 3's table: the counts against the percentages.
        let gpu = 148 + 72 + 19 + 17 + 6 + 6;
        assert_eq!(gpu, 268);
        assert!((f64::from(gpu) / 419.0 * 100.0 - 64.0).abs() < 0.05);
        assert!((148.0 / 419.0 * 100.0_f64 - 35.3).abs() < 0.05);
        assert!(((30.1_f64 + 17.2 + 4.5 + 4.1 + 1.4 + 1.4) - 58.7).abs() < 1e-9);
        // The MX150's clock: 1 746 to 1 695 MHz.
        assert!(((1746.0 - 1695.0) / 1746.0 * 100.0_f64 - 2.9).abs() < 0.05);
    }

    #[test]
    fn drawings_hold_what_they_should() {
        let h = Heat::new(&fig("gpuh-heat").set("fail", 1));
        let d = h.draw();
        assert!(d.contains("fan fails") && d.contains("slowdown 90"));
        assert!(h.readout().contains("83 s after the failure"));
        let x = Xids::new(&fig("gpuh-xid"));
        let d = x.draw();
        assert!(d.contains("data-hit=\"l:14\"") && d.contains("Xid 154"));
        assert!(x.readout().contains("NVRM: Xid (0000:1b:00): 13, pid 4101"));
        let s = Step::new(&fig("gpuh-step"));
        assert!(s.draw().contains("and 56 more like GPU 0"));
        let p = Policy::new(&fig("gpuh-policy"));
        let d = p.draw();
        assert!(d.contains("RESET_GPU_DEFERRED") && d.contains("Faults let through: 4"));
    }
}
