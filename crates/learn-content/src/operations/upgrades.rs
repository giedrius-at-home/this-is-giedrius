//! Lesson 6: upgrades without stopping the cluster.
//!
//! Its figures: Slurm's daemons and Kubernetes' components as version
//! chips, raised one at a time and checked pair by pair against the
//! documented rules; sixteen busy nodes upgraded in a rolling reboot under
//! a budget, drained and rebooted in batches or one by one as soon as each
//! is idle; a node drained by `kubectl drain` against three Deployments and
//! the PodDisruptionBudgets you give them, eviction by eviction; and a
//! change rolled over a thousand nodes in waves after a canary, against a
//! defect that hits only the newer boards.
//!
//! Rules and values are from SchedMD's documentation of Slurm 25.11.2
//! (`upgrades.html`, `scontrol.html`, `sinfo.html`, `reservations.html`,
//! read in the archive at `slurm.schedmd.com/archive/slurm-25.11.2/`),
//! the Kubernetes documentation for 1.37 (the pages "Version Skew Policy",
//! "Safely Drain a Node", "kubectl drain", "API-initiated Eviction",
//! "Disruptions", "Specifying a Disruption Budget for your Application",
//! "Upgrading kubeadm clusters"), Linux v7.0's
//! `Documentation/livepatch/livepatch.rst`, Canonical's Livepatch page,
//! NVIDIA's GPU Operator page "GPU Driver Upgrades" (its documentation at
//! 26.7.3), Prometheus's long-term support page and LUMI's service status
//! pages, all read on 10 December 2026. Nothing of Slurm or Kubernetes
//! was changed anywhere: the laptops' Slurm 25.11.2 was only read, and the
//! figures run those rules as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![upgrades()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "upg-skew" => Box::new(Skew::new(spec)),
        "upg-roll" => Box::new(Roll::new(spec)),
        "upg-pdb" => Box::new(Drain::new(spec)),
        "upg-canary" => Box::new(Canary::new(spec)),
        _ => return None,
    })
}

// What the figures share.

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// Minutes as people say them: "45 min", "3 h", "38 h 48 min".
fn hm(minutes: u32) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    if h == 0 {
        format!("{m} min")
    } else if m == 0 {
        format!("{h} h")
    } else {
        format!("{h} h {m} min")
    }
}

/// Node-minutes as node-hours with one decimal: "8.0".
fn node_hours(minutes: u32) -> String {
    format!("{:.1}", f64::from(minutes) / 60.0)
}

/// `text` cut into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The widest line the drawings write, in characters of `lf-small`.
const LINE: usize = 60;

// Versions that may talk: Slurm's window and Kubernetes' skew.

/// Slurm's major releases on the figure, oldest first.
const SLURM: [&str; 5] = ["24.05", "24.11", "25.05", "25.11", "26.05"];

/// The "Compatible Prior Version" column of the table in `upgrades.html`
/// (Slurm 25.11.2), row by row for the releases of [`SLURM`], as indices
/// into it. The rows also name 23.11 and 23.02, which the figure does not
/// offer: 24.05's row is "23.11, 23.02", so none of the figure's releases.
const PRIOR: [&[usize]; 5] = [&[], &[0], &[1, 0], &[2, 1, 0], &[3, 2, 1]];

/// Whether a part at release `newer` takes messages from one at `older`:
/// the same release, or one its row names.
fn accepts(newer: usize, older: usize) -> bool {
    newer == older || PRIOR[newer].contains(&older)
}

/// The parts of the model's Slurm cluster.
const SLURM_PARTS: [&str; 6] = [
    "slurmdbd",
    "slurmctld",
    "slurmd n1",
    "slurmd n2",
    "slurmd n3",
    "commands",
];

/// The pairs that talk, the side that may be newer first: slurmdbd
/// towards slurmctld and the commands, slurmctld towards the commands and
/// the three slurmd.
const SLURM_LINKS: [(usize, usize); 6] = [(0, 1), (0, 5), (1, 5), (1, 2), (1, 3), (1, 4)];

/// Slurm's daemons at releases (indices into [`SLURM`]), the job running
/// on each node at the release of the slurmstepd that started it, and what
/// the upgrade has cost so far.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SlurmCluster {
    parts: [usize; 6],
    jobs: [Option<usize>; 3],
    steps: u32,
    broke: bool,
    killed: u32,
}

impl SlurmCluster {
    fn start() -> Self {
        Self {
            parts: [0; 6],
            jobs: [Some(0); 3],
            steps: 0,
            broke: false,
            killed: 0,
        }
    }

    /// The links whose newer side does not accept the older one.
    fn broken(&self) -> Vec<(usize, usize)> {
        SLURM_LINKS
            .iter()
            .filter(|(a, b)| !accepts(self.parts[*a], self.parts[*b]))
            .copied()
            .collect()
    }

    /// Whether node `n`'s job, started at release `job`, still talks to
    /// its slurmd and to slurmctld: "Compatibility requirements apply to
    /// running jobs".
    fn job_ok(&self, n: usize, job: usize) -> bool {
        accepts(self.parts[1], job) && accepts(self.parts[2 + n], job)
    }

    /// The job a node starts now: one under its own slurmd, if that slurmd
    /// may talk to slurmctld.
    fn fresh(&self, n: usize) -> Option<usize> {
        let d = self.parts[2 + n];
        accepts(self.parts[1], d).then_some(d)
    }

    /// Sets `part` to release `to`, and says what happened.
    fn raise(&mut self, part: usize, to: usize) -> String {
        let from = self.parts[part];
        let name = SLURM_PARTS[part];
        if to < from {
            return format!(
                "{name} is at {}: going back to {} is a downgrade, which is not supported.",
                SLURM[from], SLURM[to]
            );
        }
        if to == from {
            return format!("{name} is already at {}.", SLURM[to]);
        }
        self.parts[part] = to;
        self.steps += 1;
        if !self.broken().is_empty() {
            self.broke = true;
        }
        let mut lost = Vec::new();
        for n in 0..3 {
            if let Some(job) = self.jobs[n]
                && !self.job_ok(n, job)
            {
                self.killed += 1;
                lost.push(format!("n{}", n + 1));
                self.jobs[n] = self.fresh(n);
            }
        }
        match lost.len() {
            0 => format!("{name} upgraded to {}.", SLURM[to]),
            1 => format!(
                "{name} upgraded to {}; the job on {} was outside the window and was killed.",
                SLURM[to], lost[0]
            ),
            _ => format!(
                "{name} upgraded to {}; the jobs on {} were outside the window and were killed.",
                SLURM[to],
                lost.join(", ")
            ),
        }
    }

    /// Every running job ends, and each node starts a new one under its
    /// own slurmd.
    fn end_jobs(&mut self) {
        for n in 0..3 {
            self.jobs[n] = self.fresh(n);
        }
    }

    fn done(&self) -> bool {
        self.parts.iter().all(|p| *p == SLURM.len() - 1)
    }
}

/// The parts of the model's Kubernetes cluster.
const KUBE_PARTS: [&str; 7] = [
    "API server A",
    "API server B",
    "controller manager",
    "scheduler",
    "kubelet n1",
    "kubelet n2",
    "kubectl",
];

/// Where the Kubernetes model starts: everything at 1.36 except the
/// kubelet of n2, left at 1.33.
const KUBE_START: [u32; 7] = [36, 36, 36, 36, 36, 33, 36];
/// The newest minor the model offers (kubectl may be one ahead).
const KUBE_MAX: u32 = 38;
/// The minor the Kubernetes goal upgrades to.
const KUBE_TO: u32 = 37;

/// Whether a kubelet at minor `v` is supported against API servers at
/// `api`: "kubelet must not be newer than kube-apiserver", "may be up to
/// three minor versions older", and HA skew "narrows the allowed kubelet
/// versions", so against every API server.
fn kubelet_ok(api: [u32; 2], v: u32) -> bool {
    api.iter().all(|a| v <= *a && v + 3 >= *a)
}

/// What the skew policy finds wrong with part `i`, if anything.
fn kube_fault(v: &[u32; 7], i: usize) -> Option<&'static str> {
    let api = [v[0], v[1]];
    match i {
        0 | 1 => (v[0].abs_diff(v[1]) > 1).then_some("API servers over one minor apart"),
        2 | 3 => {
            if api.iter().any(|a| v[i] > *a) {
                Some("newer than an API server")
            } else if api.iter().any(|a| v[i] + 1 < *a) {
                Some("over one minor older than an API server")
            } else {
                None
            }
        }
        4 | 5 => {
            if kubelet_ok(api, v[i]) {
                None
            } else if api.iter().any(|a| v[i] > *a) {
                Some("newer than an API server")
            } else {
                Some("over three minors older than an API server")
            }
        }
        _ => api
            .iter()
            .any(|a| v[6].abs_diff(*a) > 1)
            .then_some("over one minor from an API server"),
    }
}

/// Kubernetes' parts at minor versions of 1.x, and what the upgrade has
/// cost so far.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KubeCluster {
    v: [u32; 7],
    steps: u32,
    broke: bool,
}

impl KubeCluster {
    fn start() -> Self {
        Self {
            v: KUBE_START,
            steps: 0,
            broke: false,
        }
    }

    fn faults(&self) -> Vec<(usize, &'static str)> {
        (0..7)
            .filter_map(|i| kube_fault(&self.v, i).map(|f| (i, f)))
            .collect()
    }

    /// Raises part `i` by one minor ("require kube-apiserver to not skip
    /// minor versions"; the model raises everything one at a time).
    fn raise(&mut self, i: usize) -> String {
        if self.v[i] >= KUBE_MAX {
            return format!("{} is at 1.{}, the newest here.", KUBE_PARTS[i], self.v[i]);
        }
        self.v[i] += 1;
        self.steps += 1;
        if !self.faults().is_empty() {
            self.broke = true;
        }
        let drained = if i == 4 || i == 5 {
            " (its node drained first, as the policy asks)"
        } else {
            ""
        };
        format!("{} raised to 1.{}{drained}.", KUBE_PARTS[i], self.v[i])
    }

    fn done(&self) -> bool {
        self.v[..6].iter().all(|v| *v == KUBE_TO) && (KUBE_TO..=KUBE_TO + 1).contains(&self.v[6])
    }
}

/// The version chips of Slurm or Kubernetes, raised one at a time.
#[derive(Clone, Debug)]
struct Skew {
    k8s: bool,
    to: usize,
    slurm: SlurmCluster,
    kube: KubeCluster,
    note: String,
}

impl Skew {
    /// `sys` ("slurm" or "k8s"; "slurm"), `to` (the release a pressed
    /// Slurm part is raised to, 0 to 4; 3, 25.11).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        Self {
            k8s: spec.text("sys", "slurm") == "k8s",
            to: spec.whole("to", 3).clamp(0, 4) as usize,
            slurm: SlurmCluster::start(),
            kube: KubeCluster::start(),
            note: String::new(),
        }
    }

    fn slurm_words(&self) -> Vec<String> {
        let s = &self.slurm;
        let broken = s.broken();
        let mut out = vec![format!(
            "{}, {} so far.",
            counted(s.steps as usize, "upgrade", "upgrades"),
            counted(s.killed as usize, "job killed", "jobs killed")
        )];
        if broken.is_empty() {
            out.push("Every pair is inside the window.".to_owned());
        } else {
            for (a, b) in broken {
                out.push(format!(
                    "{} at {} does not accept {} at {}.",
                    SLURM_PARTS[a], SLURM[s.parts[a]], SLURM_PARTS[b], SLURM[s.parts[b]]
                ));
            }
        }
        out
    }

    fn kube_words(&self) -> Vec<String> {
        let k = &self.kube;
        let faults = k.faults();
        let mut out = vec![format!(
            "{} so far.",
            counted(k.steps as usize, "raise", "raises")
        )];
        if faults.is_empty() {
            out.push("Every part is within the skew policy.".to_owned());
        } else {
            for (i, f) in faults {
                out.push(format!("{} at 1.{}: {f}.", KUBE_PARTS[i], k.v[i]));
            }
        }
        out
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_slurm(&self, svg: &mut Svg) {
        let s = &self.slurm;
        let broken = s.broken();
        let xs = [8.0, 145.0, 282.0];
        let w = 110.0;
        let top = [(0, xs[0]), (1, xs[1]), (5, xs[2])];
        let low = [(2, xs[0]), (3, xs[1]), (4, xs[2])];
        let line_class = |a: usize, b: usize| {
            if broken.contains(&(a, b)) {
                "lf-bad-line"
            } else {
                "lf-line"
            }
        };
        svg.line((xs[0] + w, 46.0), (xs[1], 46.0), line_class(0, 1));
        svg.line((xs[1] + w, 46.0), (xs[2], 46.0), line_class(1, 5));
        svg.path(
            &format!("M{} 29 V16 H{} V29", xs[0] + w / 2.0, xs[2] + w / 2.0),
            &format!("lf-none {}", line_class(0, 5)),
        );
        for (part, x) in low {
            svg.line(
                (xs[1] + w / 2.0, 63.0),
                (x + w / 2.0, 112.0),
                line_class(1, part),
            );
        }
        for (part, x) in top.iter().chain(low.iter()) {
            let y = if *part >= 2 && *part <= 4 {
                112.0
            } else {
                29.0
            };
            let bad = broken.iter().any(|(a, b)| a == part || b == part);
            let label = format!(
                "{} at {}: raise to {}",
                SLURM_PARTS[*part], SLURM[s.parts[*part]], SLURM[self.to]
            );
            chip(
                svg,
                (*x, y, w, 34.0),
                SLURM_PARTS[*part],
                SLURM[s.parts[*part]],
                bad,
                &format!("part:{part}"),
                &label,
            );
        }
        for (n, x) in xs.iter().enumerate() {
            svg.line(
                (x + w / 2.0, 146.0),
                (x + w / 2.0, 166.0),
                "lf-line lf-dash",
            );
            svg.rect((*x, 166.0, w, 22.0), 4.0, "lf-box");
            let words = match s.jobs[n] {
                Some(j) => format!("job: stepd {}", SLURM[j]),
                None => "no job".to_owned(),
            };
            svg.text((x + w / 2.0, 181.0), "lf-small lf-mid", &words);
        }
        svg.text(
            (8.0, 206.0),
            "lf-small lf-muted",
            "Press a part to raise it to the release picked below.",
        );
        let mut y = 224.0;
        for line in self
            .slurm_words()
            .iter()
            .flat_map(|l| wrap(l, LINE))
            .take(5)
        {
            svg.text((8.0, y), "lf-small", &line);
            y += 15.0;
        }
        self.draw_note(svg);
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_kube(&self, svg: &mut Svg) {
        let k = &self.kube;
        let faults = k.faults();
        let bad = |i: usize| faults.iter().any(|(j, _)| *j == i);
        svg.rect((60.0, 8.0, 280.0, 68.0), 6.0, "lf-box");
        svg.text(
            (200.0, 22.0),
            "lf-small lf-mid lf-muted",
            "API servers (HA)",
        );
        svg.line(
            (190.0, 51.0),
            (210.0, 51.0),
            if bad(0) { "lf-bad-line" } else { "lf-line" },
        );
        let names: [(&str, &str); 7] = [
            ("API server", "A"),
            ("API server", "B"),
            ("controller", "manager"),
            ("scheduler", ""),
            ("kubelet", "n1"),
            ("kubelet", "n2"),
            ("kubectl", ""),
        ];
        for (i, x) in [(0usize, 80.0), (1, 210.0)] {
            chip(
                svg,
                (x, 34.0, 110.0, 34.0),
                &format!("{} {}", names[i].0, names[i].1),
                &format!("1.{}", k.v[i]),
                bad(i),
                &format!("part:{i}"),
                &format!("{} at 1.{}: raise by one minor", KUBE_PARTS[i], k.v[i]),
            );
        }
        for (slot, i) in [2usize, 3, 4, 5, 6].iter().enumerate() {
            let x = 8.0 + 78.0 * slot as f64;
            let cx = x + 36.0;
            svg.line(
                (cx, 128.0),
                (cx.clamp(70.0, 330.0), 76.0),
                if bad(*i) { "lf-bad-line" } else { "lf-line" },
            );
            svg.hit(
                &format!("part:{i}"),
                &format!("{} at 1.{}: raise by one minor", KUBE_PARTS[*i], k.v[*i]),
                |s| {
                    s.rect(
                        (x, 128.0, 72.0, 48.0),
                        4.0,
                        if bad(*i) { "lf-fill-bad" } else { "lf-bit" },
                    );
                    s.text((cx, 142.0), "lf-small lf-mid", names[*i].0);
                    s.text((cx, 155.0), "lf-small lf-mid", names[*i].1);
                    s.text(
                        (cx, 170.0),
                        "lf-small lf-mid lf-mono lf-bold",
                        &format!("1.{}", k.v[*i]),
                    );
                },
            );
        }
        svg.text(
            (8.0, 200.0),
            "lf-small lf-muted",
            "Press a part to raise it by one minor version.",
        );
        let mut y = 220.0;
        for line in self.kube_words().iter().flat_map(|l| wrap(l, LINE)).take(5) {
            svg.text((8.0, y), "lf-small", &line);
            y += 15.0;
        }
        self.draw_note(svg);
    }

    /// What the last press did, in up to two lines at the foot.
    fn draw_note(&self, svg: &mut Svg) {
        let mut y = 304.0;
        for line in wrap(&self.note, LINE).iter().take(2) {
            svg.text((8.0, y), "lf-small lf-muted", line);
            y += 15.0;
        }
    }
}

/// A part as a chip to press: its name, its version under it.
fn chip(
    svg: &mut Svg,
    (x, y, w, h): (f64, f64, f64, f64),
    name: &str,
    version: &str,
    bad: bool,
    id: &str,
    label: &str,
) {
    svg.hit(id, label, |s| {
        s.rect(
            (x, y, w, h),
            4.0,
            if bad { "lf-fill-bad" } else { "lf-bit" },
        );
        s.text((x + w / 2.0, y + 14.0), "lf-small lf-mid", name);
        s.text(
            (x + w / 2.0, y + 28.0),
            "lf-small lf-mid lf-mono lf-bold",
            version,
        );
    });
}

impl Figure for Skew {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        if self.k8s {
            self.draw_kube(&mut svg);
        } else {
            self.draw_slurm(&mut svg);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "sys",
                "Cluster",
                &["Slurm 25.11 rules", "Kubernetes 1.37 rules"],
                usize::from(self.k8s),
            ),
            pick(
                "to",
                if self.k8s {
                    "Raise a Slurm part to (Slurm only)"
                } else {
                    "Raise a pressed part to"
                },
                &SLURM,
                self.to,
            ),
            button("end", "Let running jobs end", !self.k8s),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("sys") {
            self.k8s = o == 1;
            self.note.clear();
        }
        if let Some(o) = action.picked("to") {
            self.to = o.min(SLURM.len() - 1);
        }
        match action.pressed() {
            Some("end") if !self.k8s => {
                self.slurm.end_jobs();
                "The old jobs ended; each node runs a new job under its own slurmd."
                    .clone_into(&mut self.note);
            }
            Some("reset") => {
                if self.k8s {
                    self.kube = KubeCluster::start();
                } else {
                    self.slurm = SlurmCluster::start();
                }
                self.note.clear();
            }
            _ => {}
        }
        if let Some(part) = action.hit("part:").and_then(|p| p.parse::<usize>().ok()) {
            if self.k8s {
                if part < KUBE_PARTS.len() {
                    self.note = self.kube.raise(part);
                }
            } else if part < SLURM_PARTS.len() {
                self.note = self.slurm.raise(part, self.to);
            }
        }
    }

    fn readout(&self) -> String {
        if self.k8s {
            let k = &self.kube;
            let parts: Vec<String> = (0..7)
                .map(|i| format!("{} 1.{}", KUBE_PARTS[i], k.v[i]))
                .collect();
            let faults = k.faults();
            format!(
                "Kubernetes after {}: {}; {}.",
                counted(k.steps as usize, "raise", "raises"),
                parts.join(", "),
                if faults.is_empty() {
                    "every part within the skew policy".to_owned()
                } else {
                    format!(
                        "{} out of the policy",
                        counted(faults.len(), "part", "parts")
                    )
                }
            )
        } else {
            let s = &self.slurm;
            let parts: Vec<String> = (0..6)
                .map(|i| format!("{} {}", SLURM_PARTS[i], SLURM[s.parts[i]]))
                .collect();
            let jobs: Vec<&str> = s
                .jobs
                .iter()
                .map(|j| j.map_or("none", |j| SLURM[j]))
                .collect();
            let broken = s.broken().len();
            format!(
                "Slurm after {}: {}; jobs' slurmstepd at {}; {}, and {}.",
                counted(s.steps as usize, "upgrade", "upgrades"),
                parts.join(", "),
                jobs.join(", "),
                if broken == 0 {
                    "every pair inside the window".to_owned()
                } else {
                    format!("{} outside the window", counted(broken, "pair", "pairs"))
                },
                counted(s.killed as usize, "job killed", "jobs killed")
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "sys" => want == if self.k8s { "k8s" } else { "slurm" },
            "done" => flag(
                want,
                if self.k8s {
                    self.kube.done()
                } else {
                    self.slurm.done()
                },
            ),
            "clean" => flag(
                want,
                if self.k8s {
                    !self.kube.broke
                } else {
                    !self.slurm.broke
                },
            ),
            "killed" => want.parse::<u32>().ok() == Some(self.slurm.killed),
            "steps" => {
                let steps = if self.k8s {
                    self.kube.steps
                } else {
                    self.slurm.steps
                };
                want.parse::<u32>().ok() == Some(steps)
            }
            _ => false,
        })
    }
}

// A rolling reboot of sixteen busy nodes.

/// Nodes in the rolling-upgrade model.
const NODES: usize = 16;
/// The model's minutes for a reboot and the node's checks.
const REBOOT: u32 = 30;
/// The partition time limits the figure offers, hours.
const LIMITS: [u32; 3] = [12, 24, 48];
/// The wide job's nodes.
const WIDE: usize = 12;
/// A day, minutes.
const DAY: u32 = 24 * 60;

/// A fixed pseudo-random whole number from 1 to 1000 for node `i`'s job
/// `j` (a SplitMix64 finaliser over the two).
fn draw_unit(i: u64, j: u64) -> u64 {
    let mut x = i
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(j.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(0x94D0_49BB_1331_11EB);
    x ^= x >> 30;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 11) % 1000 + 1
}

/// Minutes that node `i`'s job `j` runs under a time limit of `limit_h`
/// hours: spread evenly between nothing and the limit (job 0 is the
/// remaining time of the job running when the roll starts).
#[allow(clippy::cast_possible_truncation)]
fn job_minutes(i: usize, j: u64, limit_h: u32) -> u32 {
    let n = draw_unit(i as u64, j);
    let m = (u64::from(limit_h) * 60 * n + 500) / 1000;
    (m as u32).max(1)
}

/// What a node is doing in a minute of the roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Running jobs, not yet upgraded.
    Old,
    /// Drained, its last job still running.
    Draining,
    /// Drained and idle, waiting for its reboot.
    Idle,
    Reboot,
    /// Upgraded and running jobs again.
    New,
}

/// A node's state in the rolling-upgrade model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Node {
    Run,
    Drain,
    Boot(u32),
    Done,
}

/// How a rolling upgrade went.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RollRun {
    /// Minutes from the first drain until the last node is back.
    finish: u32,
    /// Node-minutes drained and idle, or rebooting.
    lost: u32,
    /// The fewest nodes in service (neither drained nor rebooting).
    fewest: usize,
    /// Each node's phases, as runs from minute to minute.
    bars: Vec<Vec<(u32, u32, Phase)>>,
}

impl RollRun {
    /// Within a day, losing under 10% of the roll's node-hours.
    fn day(&self) -> bool {
        self.finish <= DAY && u64::from(self.lost) * 10 < u64::from(self.finish) * NODES as u64
    }

    /// Never fewer than [`WIDE`] nodes in service.
    fn wide(&self) -> bool {
        self.fewest >= WIDE
    }

    /// The lost node-hours as a share of the roll's, in percent.
    #[allow(clippy::cast_precision_loss)]
    fn share(&self) -> f64 {
        f64::from(self.lost) * 100.0 / (f64::from(self.finish) * NODES as f64)
    }
}

/// Upgrades all [`NODES`] nodes, at most `k` out at once, under a time
/// limit of `limit_h` hours. `asap`: each node is set to reboot as soon as
/// it is idle (`scontrol reboot ASAP nextstate=RESUME`), the next one as
/// soon as a slot is free; otherwise batches of `k` are drained, rebooted
/// together once all of the batch is idle, and the next batch drained
/// when they are back. Nodes are taken in order; a node in service is
/// never idle (the queue is full of one-node jobs).
fn roll(k: usize, asap: bool, limit_h: u32) -> RollRun {
    let k = k.clamp(1, NODES);
    let mut end: [Option<u32>; NODES] = [None; NODES];
    let mut seq = [1u64; NODES];
    for (i, e) in end.iter_mut().enumerate() {
        *e = Some(job_minutes(i, 0, limit_h));
    }
    let mut state = [Node::Run; NODES];
    let mut next = 0;
    let mut batch: Vec<usize> = Vec::new();
    let mut lost = 0;
    let mut fewest = NODES;
    let mut bars: Vec<Vec<(u32, u32, Phase)>> = vec![Vec::new(); NODES];
    let mut t = 0u32;
    loop {
        for i in 0..NODES {
            if end[i] == Some(t) {
                end[i] = None;
            }
            if state[i] == Node::Boot(t) {
                state[i] = Node::Done;
            }
        }
        if asap {
            let mut out = state
                .iter()
                .filter(|s| matches!(s, Node::Drain | Node::Boot(_)))
                .count();
            while out < k && next < NODES {
                state[next] = Node::Drain;
                next += 1;
                out += 1;
            }
            for i in 0..NODES {
                if state[i] == Node::Drain && end[i].is_none() {
                    state[i] = Node::Boot(t + REBOOT);
                }
            }
        } else {
            if batch.iter().all(|i| state[*i] == Node::Done) && next < NODES {
                batch = (next..(next + k).min(NODES)).collect();
                next += batch.len();
                for i in &batch {
                    state[*i] = Node::Drain;
                }
            }
            if !batch.is_empty()
                && batch
                    .iter()
                    .all(|i| state[*i] == Node::Drain && end[*i].is_none())
            {
                for i in &batch {
                    state[*i] = Node::Boot(t + REBOOT);
                }
            }
        }
        for i in 0..NODES {
            if matches!(state[i], Node::Run | Node::Done) && end[i].is_none() {
                end[i] = Some(t + job_minutes(i, seq[i], limit_h));
                seq[i] += 1;
            }
        }
        if state.iter().all(|s| *s == Node::Done) {
            return RollRun {
                finish: t,
                lost,
                fewest,
                bars,
            };
        }
        let serving = state
            .iter()
            .filter(|s| matches!(s, Node::Run | Node::Done))
            .count();
        fewest = fewest.min(serving);
        for i in 0..NODES {
            let phase = match state[i] {
                Node::Run => Phase::Old,
                Node::Done => Phase::New,
                Node::Boot(_) => Phase::Reboot,
                Node::Drain if end[i].is_some() => Phase::Draining,
                Node::Drain => Phase::Idle,
            };
            if matches!(phase, Phase::Reboot | Phase::Idle) {
                lost += 1;
            }
            match bars[i].last_mut() {
                Some(last) if last.2 == phase && last.1 == t => last.1 = t + 1,
                _ => bars[i].push((t, t + 1, phase)),
            }
        }
        t += 1;
    }
}

/// Node-minutes lost by one batch drained together and rebooted when its
/// last job ends: each node idle from its own job's end to the batch's
/// reboot, then [`REBOOT`] minutes each.
fn batch_lost(ends: &[u32]) -> u32 {
    let last = ends.iter().copied().max().unwrap_or(0);
    ends.iter().map(|e| last - e + REBOOT).sum()
}

/// Sixteen nodes upgraded in a rolling reboot.
#[derive(Clone, Debug)]
struct Roll {
    k: usize,
    asap: bool,
    limit: usize,
}

impl Roll {
    /// `k` (1 to 16; 2), `asap` (0 or 1; 0), `limit` (12, 24 or 48 hours;
    /// 24).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let limit = spec.whole("limit", 24);
        Self {
            k: spec.whole("k", 2).clamp(1, 16) as usize,
            asap: spec.flag("asap"),
            limit: LIMITS
                .iter()
                .position(|l| i64::from(*l) == limit)
                .unwrap_or(1),
        }
    }

    fn run(&self) -> RollRun {
        roll(self.k, self.asap, LIMITS[self.limit])
    }

    /// The policy in the drawing's first line.
    fn short(&self) -> &'static str {
        if self.asap {
            "Reboot ASAP"
        } else {
            "Drain, then reboot"
        }
    }

    fn policy(&self) -> &'static str {
        if self.asap {
            "Reboot ASAP"
        } else {
            "Drain a batch, then reboot it"
        }
    }
}

impl Figure for Roll {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let run = self.run();
        let mut svg = Svg::new();
        let legend = [
            ("lf-c1", "job"),
            ("lf-fill-warn", "draining"),
            ("lf-fill-bad", "drained, idle"),
            ("lf-fill-accent", "rebooting"),
            ("lf-fill-good", "upgraded"),
        ];
        let mut x = 8.0;
        for (class, word) in legend {
            svg.rect((x, 5.0, 10.0, 9.0), 1.0, class);
            svg.text((x + 13.0, 13.0), "lf-small", word);
            x += 18.0 + 6.2 * word.chars().count() as f64;
        }
        let (x0, x1) = (38.0, 392.0);
        let span = run.finish.max(DAY);
        let scale = (x1 - x0) / f64::from(span);
        for (i, bar) in run.bars.iter().enumerate() {
            let y = 24.0 + 11.0 * i as f64;
            if matches!(i, 0 | 3 | 7 | 11 | 15) {
                svg.text((32.0, y + 8.5), "lf-small lf-end", &format!("n{}", i + 1));
            }
            for (a, b, phase) in bar {
                let class = match phase {
                    Phase::Old => "lf-c1",
                    Phase::Draining => "lf-fill-warn",
                    Phase::Idle => "lf-fill-bad",
                    Phase::Reboot => "lf-fill-accent",
                    Phase::New => "lf-fill-good",
                };
                let w = (f64::from(b - a) * scale).max(0.6);
                svg.rect((x0 + f64::from(*a) * scale, y, w, 9.0), 0.0, class);
            }
        }
        let xd = x0 + f64::from(DAY) * scale;
        svg.line((xd, 21.0), (xd, 202.0), "lf-accent-line lf-dash");
        svg.text(
            (8.0, 218.0),
            "lf-small lf-muted",
            &format!("Time from 0 to {}; the dashed line is 24 h.", hm(span)),
        );
        let lines = [
            (
                format!(
                    "{}, {} out, {} h limits: takes {}.",
                    self.short(),
                    self.k,
                    LIMITS[self.limit],
                    hm(run.finish)
                ),
                run.finish <= DAY,
            ),
            (
                format!(
                    "Lost {} node-hours, {:.1}% of the roll's node-hours.",
                    node_hours(run.lost),
                    run.share()
                ),
                run.share() < 10.0,
            ),
            (
                format!(
                    "Fewest in service: {} of 16; the 12-node job {}.",
                    run.fewest,
                    if run.wide() { "fits" } else { "does not fit" }
                ),
                run.wide(),
            ),
        ];
        let mut y = 238.0;
        for (text, good) in lines {
            svg.text(
                (8.0, y),
                if good {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                &text,
            );
            y += 17.0;
        }
        let both = run.day() && run.wide();
        svg.text(
            (8.0, 292.0),
            if both {
                "lf-small lf-good"
            } else {
                "lf-small lf-muted"
            },
            if both {
                "All three: within a day, under 10%, 12 in service."
            } else {
                "Goal: within a day, under 10% lost, 12 in service."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "k",
                "Budget: nodes out at once",
                (1.0, 16.0, 1.0),
                self.k as f64,
                counted(self.k, "node", "nodes"),
            ),
            pick(
                "policy",
                "Policy",
                &["Drain, then reboot", "Reboot ASAP"],
                usize::from(self.asap),
            ),
            pick("limit", "Time limit", &["12 h", "24 h", "48 h"], self.limit),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("k")
            && v.is_finite()
        {
            self.k = v.round().clamp(1.0, 16.0) as usize;
        }
        if let Some(o) = action.picked("policy") {
            self.asap = o == 1;
        }
        if let Some(o) = action.picked("limit") {
            self.limit = o.min(LIMITS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        let run = self.run();
        format!(
            "{} with at most {} out and {} h time limits: the roll takes {}, loses {} node-hours ({:.1}% of the roll's), and leaves as few as {} of 16 nodes in service.",
            self.policy(),
            counted(self.k, "node", "nodes"),
            LIMITS[self.limit],
            hm(run.finish),
            node_hours(run.lost),
            run.share(),
            run.fewest
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let run = self.run();
        all_wanted(goal, |key, want| match key {
            "day" => flag(want, run.day()),
            "wide" => flag(want, run.wide()),
            "asap" => flag(want, self.asap),
            "k" => want.parse::<usize>().ok() == Some(self.k),
            "limit" => want.parse::<u32>().ok() == Some(LIMITS[self.limit]),
            _ => false,
        })
    }
}

// A node drained against PodDisruptionBudgets.

/// A PodDisruptionBudget's one rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Budget {
    None,
    Min(u32),
    MinPct(u32),
    Max(u32),
    MaxPct(u32),
}

impl Budget {
    /// How many pods must stay healthy out of `replicas`: an integer as it
    /// is; a percentage of the desired replicas, rounded up for
    /// `minAvailable` ("Kubernetes rounds up to the nearest integer"),
    /// and for `maxUnavailable` the pods that may be disrupted rounded up
    /// ("Kubernetes rounds up the number of Pods that may be disrupted").
    fn desired(self, replicas: u32) -> Option<u32> {
        match self {
            Self::None => None,
            Self::Min(n) => Some(n),
            Self::MinPct(p) => Some((p * replicas).div_ceil(100)),
            Self::Max(m) => Some(replicas.saturating_sub(m)),
            Self::MaxPct(p) => Some(replicas.saturating_sub((p * replicas).div_ceil(100))),
        }
    }

    /// Evictions allowed now with `healthy` pods Ready of `replicas`: the
    /// PDB's `disruptionsAllowed`; without a PDB, any number.
    fn allowed(self, replicas: u32, healthy: u32) -> Option<u32> {
        self.desired(replicas).map(|d| healthy.saturating_sub(d))
    }
}

/// The budgets the figure offers.
const BUDGETS: [(&str, Budget); 7] = [
    ("none", Budget::None),
    ("minAvailable: 1", Budget::Min(1)),
    ("minAvailable: 2", Budget::Min(2)),
    ("minAvailable: 3", Budget::Min(3)),
    ("maxUnavailable: 0", Budget::Max(0)),
    ("maxUnavailable: 1", Budget::Max(1)),
    ("minAvailable: 100%", Budget::MinPct(100)),
];

/// The figure's Deployments.
const DEPS: [&str; 3] = ["web", "kv", "api"];
/// Ready pods each needs to do its work: the model's (web serves its load
/// on 3, kv keeps a quorum of 2 of 3, api needs 1).
const NEEDS: [u32; 3] = [3, 2, 1];
/// The nodes; `n1` is drained.
const KNODES: usize = 4;

/// A pod: its Deployment, name, node and whether it is Ready.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pod {
    dep: usize,
    name: String,
    node: usize,
    ready: bool,
}

/// How a drain ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Drained,
    /// No eviction was allowed and no pod is starting: nothing will ever
    /// change.
    Blocked,
}

/// `kubectl drain n1` against three Deployments, round by round.
#[derive(Clone, Debug)]
struct Drain {
    budget: [usize; 3],
    api2: bool,
    dep: usize,
    pods: Vec<Pod>,
    made: [u32; 3],
    round: u32,
    verdicts: Vec<(String, bool)>,
    worst: [u32; 3],
    ended: Option<Ended>,
}

impl Drain {
    /// `web`, `kv`, `api` (indices into [`BUDGETS`]; 0, none), `api2` (0
    /// or 1; 0: api runs one replica).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let chosen = |key: &str| spec.whole(key, 0).clamp(0, 6) as usize;
        let mut d = Self {
            budget: [chosen("web"), chosen("kv"), chosen("api")],
            api2: spec.flag("api2"),
            dep: 0,
            pods: Vec::new(),
            made: [0; 3],
            round: 0,
            verdicts: Vec::new(),
            worst: [0; 3],
            ended: None,
        };
        d.restart();
        d
    }

    fn replicas(&self, dep: usize) -> u32 {
        match dep {
            0 => 4,
            1 => 3,
            _ => {
                if self.api2 {
                    2
                } else {
                    1
                }
            }
        }
    }

    fn add(&mut self, dep: usize, node: usize, ready: bool) {
        self.made[dep] += 1;
        self.pods.push(Pod {
            dep,
            name: format!("{}-{}", DEPS[dep], self.made[dep]),
            node,
            ready,
        });
    }

    /// Back to before the drain: web-1, web-2, kv-1, kv-2 and api-1 on n1,
    /// web-3 and kv-3 on n2, web-4 on n3, and api-2 on n2 with two api
    /// replicas.
    fn restart(&mut self) {
        self.pods.clear();
        self.made = [0; 3];
        for (dep, node) in [
            (0, 0),
            (0, 0),
            (1, 0),
            (1, 0),
            (2, 0),
            (0, 1),
            (1, 1),
            (0, 2),
        ] {
            self.add(dep, node, true);
        }
        if self.api2 {
            self.add(2, 1, true);
        }
        self.round = 0;
        self.verdicts.clear();
        self.worst = [0, 1, 2].map(|d| self.replicas(d));
        self.ended = None;
    }

    fn healthy(&self, dep: usize) -> u32 {
        let n = self.pods.iter().filter(|p| p.dep == dep && p.ready).count();
        u32::try_from(n).unwrap_or(u32::MAX)
    }

    /// One round of the drain: pods started last round become Ready, then
    /// every pod left on n1 is evicted if its budget allows, and each
    /// evicted pod is replaced on the node of n2 to n4 with fewest pods.
    fn step(&mut self) {
        if self.ended.is_some() {
            return;
        }
        self.round += 1;
        for p in &mut self.pods {
            p.ready = true;
        }
        self.verdicts.clear();
        let on_n1: Vec<String> = self
            .pods
            .iter()
            .filter(|p| p.node == 0)
            .map(|p| p.name.clone())
            .collect();
        let mut evicted = 0;
        for name in on_n1 {
            let Some(at) = self.pods.iter().position(|p| p.name == name) else {
                continue;
            };
            let dep = self.pods[at].dep;
            let budget = BUDGETS[self.budget[dep]].1;
            let ok = budget
                .allowed(self.replicas(dep), self.healthy(dep))
                .is_none_or(|a| a >= 1);
            self.verdicts.push((name, ok));
            if ok {
                self.pods.remove(at);
                evicted += 1;
                let node = (1..KNODES)
                    .min_by_key(|n| (self.pods.iter().filter(|p| p.node == *n).count(), *n))
                    .unwrap_or(1);
                self.add(dep, node, false);
            }
        }
        for dep in 0..3 {
            self.worst[dep] = self.worst[dep].min(self.healthy(dep));
        }
        if self.pods.iter().all(|p| p.node != 0) {
            self.ended = Some(Ended::Drained);
        } else if evicted == 0 && self.pods.iter().all(|p| p.ready) {
            self.ended = Some(Ended::Blocked);
        }
    }

    /// Whether some Deployment fell below its need at some round.
    fn outage(&self) -> bool {
        (0..3).any(|d| self.worst[d] < NEEDS[d])
    }

    fn end_words(&self) -> String {
        match self.ended {
            Some(Ended::Drained) => format!(
                "n1 drained in {}; {}.",
                counted(self.round as usize, "round", "rounds"),
                if self.outage() {
                    "a Deployment fell below its need on the way"
                } else {
                    "no Deployment ever fell below its need"
                }
            ),
            Some(Ended::Blocked) => {
                "Blocked for ever: no eviction allowed and nothing starting.".to_owned()
            }
            None if self.round == 0 => "n1 is cordoned; press Next round to evict.".to_owned(),
            None => format!(
                "After {}, {} left on n1.",
                counted(self.round as usize, "round", "rounds"),
                counted(
                    self.pods.iter().filter(|p| p.node == 0).count(),
                    "pod",
                    "pods"
                )
            ),
        }
    }
}

impl Figure for Drain {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let w = 92.0;
        for node in 0..KNODES {
            let x = 8.0 + 98.0 * node as f64;
            let title = if node == 0 {
                if self.ended == Some(Ended::Drained) {
                    "n1: drained"
                } else {
                    "n1: cordoned"
                }
            } else {
                ["", "n2", "n3", "n4"][node]
            };
            svg.text((x + w / 2.0, 14.0), "lf-small lf-mid lf-bold", title);
            svg.rect((x, 20.0, w, 122.0), 4.0, "lf-box");
            for (row, pod) in self.pods.iter().filter(|p| p.node == node).enumerate() {
                let y = 26.0 + 19.0 * row as f64;
                if y > 124.0 {
                    break;
                }
                let class = ["lf-c1", "lf-c2", "lf-c3"][pod.dep];
                svg.rect((x + 4.0, y, w - 8.0, 16.0), 3.0, class);
                if pod.ready {
                    svg.text((x + w / 2.0, y + 12.0), "lf-small lf-mid", &pod.name);
                } else {
                    svg.text(
                        (x + w / 2.0, y + 12.0),
                        "lf-tiny lf-mid",
                        &format!("{} starting", pod.name),
                    );
                }
            }
        }
        let mut y = 162.0;
        for dep in 0..3 {
            let (label, budget) = BUDGETS[self.budget[dep]];
            let healthy = self.healthy(dep);
            let allows = match budget.allowed(self.replicas(dep), healthy) {
                Some(a) => format!("allows {a}"),
                None => "no limit".to_owned(),
            };
            let text = format!(
                "{}: {} of {} Ready (needs {}); {label}, {allows}",
                DEPS[dep],
                healthy,
                self.replicas(dep),
                NEEDS[dep]
            );
            svg.text(
                (8.0, y),
                if healthy < NEEDS[dep] {
                    "lf-small lf-bad"
                } else {
                    "lf-small"
                },
                &text,
            );
            y += 16.0;
        }
        let verdicts: Vec<String> = self
            .verdicts
            .iter()
            .map(|(name, ok)| {
                if *ok {
                    format!("{name} evicted (200)")
                } else {
                    format!("{name} refused (429)")
                }
            })
            .collect();
        let said = if verdicts.is_empty() {
            "No eviction asked yet.".to_owned()
        } else {
            format!("Round {}: {}.", self.round, verdicts.join(", "))
        };
        y += 6.0;
        for line in wrap(&said, LINE).iter().take(3) {
            svg.text((8.0, y), "lf-small", line);
            y += 15.0;
        }
        let good = self.ended == Some(Ended::Drained) && !self.outage();
        svg.text(
            (8.0, 310.0),
            if good {
                "lf-small lf-good"
            } else if self.ended.is_some() {
                "lf-small lf-bad"
            } else {
                "lf-small lf-muted"
            },
            &self.end_words(),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let labels: Vec<&str> = BUDGETS.iter().map(|(l, _)| *l).collect();
        vec![
            pick("dep", "Budget of", &DEPS, self.dep),
            pick(
                "budget",
                "PodDisruptionBudget",
                &labels,
                self.budget[self.dep],
            ),
            toggle("api2", "api runs 2 replicas", self.api2),
            button("next", "Next round", self.ended.is_none()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("dep") {
            self.dep = o.min(2);
        }
        if let Some(o) = action.picked("budget") {
            self.budget[self.dep] = o.min(BUDGETS.len() - 1);
            self.restart();
        }
        match action.pressed() {
            Some("api2") => {
                self.api2 = !self.api2;
                self.restart();
            }
            Some("next") => self.step(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let budgets: Vec<String> = (0..3)
            .map(|d| format!("{} {}", DEPS[d], BUDGETS[self.budget[d]].0))
            .collect();
        format!(
            "With budgets {} and {} of api: {}",
            budgets.join(", "),
            counted(self.replicas(2) as usize, "replica", "replicas"),
            self.end_words()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "drained" => flag(want, self.ended == Some(Ended::Drained)),
            "blocked" => flag(want, self.ended == Some(Ended::Blocked)),
            "outage" => flag(want, self.outage()),
            _ => false,
        })
    }
}

// Canaries and waves.

/// The site's nodes: the course's second example, the model's.
const SITE: u32 = 1000;
/// In rack order, the newer boards are nodes 700 to 999.
const NEWER: u32 = 700;
/// Growth from one wave to the next.
const GROWTH: [u32; 3] = [2, 4, 10];
/// The most hit nodes the goal allows: 2% of the site.
const HARM_MAX: u32 = 20;
/// The most waves the goal allows: a wave a day for a week.
const WAVES_MAX: usize = 7;

/// Whether the `p`-th node updated has a newer board. In rack order the
/// newer boards come last; drawn across all racks, each wave takes 3 of
/// every 10 nodes from them (the `p`-th is one whenever 30% of the count
/// so far passes a whole number).
fn newer_at(p: u32, spread: bool) -> bool {
    if spread {
        (3 * (p + 1)) / 10 > (3 * p) / 10
    } else {
        p >= NEWER
    }
}

/// The waves after a canary of `c`, each `g` times the last, as ranges of
/// update positions.
fn waves(c: u32, g: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let (mut done, mut size) = (0, c.max(1));
    while done < SITE {
        let s = size.min(SITE - done);
        out.push((done, done + s));
        done += s;
        size = size.saturating_mul(g);
    }
    out
}

/// A rollout of a bad change: the nodes hit before it is found, the wave
/// it is found in (1 for the canary), and how many waves a good change
/// takes.
fn canary_run(c: u32, g: u32, spread: bool) -> (u32, usize, usize) {
    let ws = waves(c, g);
    let mut harm = 0;
    for (n, (a, b)) in ws.iter().enumerate() {
        let hit = u32::try_from((*a..*b).filter(|p| newer_at(*p, spread)).count()).unwrap_or(0);
        harm += hit;
        if hit > 0 {
            return (harm, n + 1, ws.len());
        }
    }
    (harm, ws.len(), ws.len())
}

/// A change rolled over the site in waves after a canary.
#[derive(Clone, Debug)]
struct Canary {
    c: u32,
    g: usize,
    spread: bool,
}

impl Canary {
    /// `c` (1 to 100; 1), `g` (2, 4 or 10; 10), `spread` (0 or 1; 0).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn new(spec: &FigureSpec) -> Self {
        let g = spec.whole("g", 10);
        Self {
            c: spec.whole("c", 1).clamp(1, 100) as u32,
            g: GROWTH.iter().position(|x| i64::from(*x) == g).unwrap_or(2),
            spread: spec.flag("spread"),
        }
    }

    fn run(&self) -> (u32, usize, usize) {
        canary_run(self.c, GROWTH[self.g], self.spread)
    }

    fn safe(&self) -> bool {
        let (harm, _, n) = self.run();
        harm <= HARM_MAX && n <= WAVES_MAX
    }

    fn sizes(&self) -> String {
        let sizes: Vec<String> = waves(self.c, GROWTH[self.g])
            .iter()
            .map(|(a, b)| (b - a).to_string())
            .collect();
        sizes.join(", ")
    }
}

impl Figure for Canary {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let (harm, found, n) = self.run();
        let reached = waves(self.c, GROWTH[self.g])[found - 1].1;
        // The physical node (rack order) of each update position.
        let mut place = vec![0u32; SITE as usize];
        let (mut older, mut newer) = (0, NEWER);
        for (p, slot) in place.iter_mut().enumerate() {
            let p = u32::try_from(p).unwrap_or(0);
            if newer_at(p, self.spread) {
                *slot = newer;
                newer += 1;
            } else {
                *slot = older;
                older += 1;
            }
        }
        // 0 not reached, 1 updated, 2 updated and hit.
        let mut cell = vec![0u8; SITE as usize];
        for p in 0..reached {
            let node = place[p as usize];
            cell[node as usize] = if node >= NEWER { 2 } else { 1 };
        }
        let mut svg = Svg::new();
        for line in wrap(&format!("Waves: {}.", self.sizes()), LINE)
            .iter()
            .take(2)
            .enumerate()
        {
            svg.text((8.0, 14.0 + 14.0 * line.0 as f64), "lf-small", line.1);
        }
        let (x0, y0, cw, rh) = (12.0, 40.0, 9.4, 7.0);
        for row in 0..25u32 {
            let mut col = 0u32;
            while col < 40 {
                let state = cell[(row * 40 + col) as usize];
                let mut end = col;
                while end < 40 && cell[(row * 40 + end) as usize] == state {
                    end += 1;
                }
                let class = ["lf-box", "lf-fill-good", "lf-fill-bad"][state as usize];
                svg.rect(
                    (
                        x0 + cw * f64::from(col),
                        y0 + rh * f64::from(row),
                        cw * f64::from(end - col) - 1.0,
                        rh - 1.0,
                    ),
                    0.0,
                    class,
                );
                col = end;
            }
        }
        svg.text(
            (8.0, 230.0),
            "lf-small lf-muted",
            "Nodes 1 to 1 000 in rack order, 40 a row; the last 300",
        );
        svg.text(
            (8.0, 244.0),
            "lf-small lf-muted",
            "(from the middle of row 18) carry the newer boards.",
        );
        svg.text(
            (8.0, 264.0),
            if harm <= HARM_MAX {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "Bad change found in wave {found}, after it hit {}.",
                counted(harm as usize, "node", "nodes")
            ),
        );
        svg.text(
            (8.0, 280.0),
            if n <= WAVES_MAX {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            &format!(
                "A good change reaches all 1 000 nodes in {} ({}).",
                counted(n, "wave", "waves"),
                counted(n, "day", "days")
            ),
        );
        svg.text(
            (8.0, 296.0),
            if self.safe() {
                "lf-small lf-good"
            } else {
                "lf-small lf-muted"
            },
            if self.safe() {
                "Both: at most 20 hit, and done within a week."
            } else {
                "Goal: at most 20 nodes hit, and done within 7 waves."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "c",
                "Canary",
                (1.0, 100.0, 1.0),
                f64::from(self.c),
                counted(self.c as usize, "node", "nodes"),
            ),
            pick("g", "Each wave", &["×2", "×4", "×10"], self.g),
            toggle("spread", "Draw every wave across all racks", self.spread),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("c")
            && v.is_finite()
        {
            self.c = v.round().clamp(1.0, 100.0) as u32;
        }
        if let Some(o) = action.picked("g") {
            self.g = o.min(GROWTH.len() - 1);
        }
        if action.pressed() == Some("spread") {
            self.spread = !self.spread;
        }
    }

    fn readout(&self) -> String {
        let (harm, found, n) = self.run();
        format!(
            "A canary of {} then waves ×{} ({}), {}: the bad change is found in wave {found} after hitting {}, and a good change needs {}.",
            counted(self.c as usize, "node", "nodes"),
            GROWTH[self.g],
            self.sizes(),
            if self.spread {
                "each drawn across all racks"
            } else {
                "in rack order"
            },
            counted(harm as usize, "node", "nodes"),
            counted(n, "wave", "waves")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "safe" => flag(want, self.safe()),
            "spread" => flag(want, self.spread),
            _ => false,
        })
    }
}

// The lesson.

/// The goal start of the drain figure: web `maxUnavailable: 1`, kv
/// `minAvailable: 2`, api `maxUnavailable: 0` with one replica.
fn blocked_drain() -> FigureSpec {
    fig("upg-pdb").set("web", 5).set("kv", 2).set("api", 4)
}

#[allow(clippy::too_many_lines)]
fn upgrades() -> Lesson {
    let lost4 = batch_lost(&[120, 300, 540, 1200]);
    let ha_kubelets = (30..=40).filter(|v| kubelet_ok([37, 36], *v)).count();
    let pct25 = Budget::MaxPct(25).allowed(10, 10).unwrap_or(0);
    let pct25_down = 10 * 25 / 100;
    let a4 = roll(4, true, 24);
    let a6 = roll(6, true, 24);
    let b8 = roll(8, false, 24);
    let b1 = roll(1, false, 24);
    let s3 = roll(3, true, 12);
    let s4 = roll(4, true, 12);
    let (rack_harm, _, rack_waves) = canary_run(1, 10, false);
    let (lucky_harm, lucky_found, lucky_waves) = canary_run(23, 2, false);
    Lesson::new("operations", "upgrades", "Upgrades without stopping the cluster", 35)
        .summary("Plan an upgrade a cluster survives: choose a maintenance window or a rolling upgrade, keep every pair of Slurm or Kubernetes versions inside the documented rules, drain and reboot nodes under a budget and compute what it costs, set PodDisruptionBudgets that a drain can satisfy, treat the GPU driver and the kernel as one, and size a canary and its waves so a bad change hurts few nodes.")
        .text(
            r#"
The last lesson ended on changing a cluster while it works. On a real cluster that is not an event but the weather. The kernel gets security fixes, the GPU driver new branches, Slurm a major release every six months, Kubernetes a minor release whose patches stop after about a year, the firmware its own updates (the BIOS, the BMC and the cards' firmware belong to *Firmware and burn-in* in the next course, *Datacentre and hardware*). Each needs the node, and most need a reboot.

LUMI's service status page shows the rhythm (read on 10 December 2026). On Friday 30 October 2026 it announced "urgent, unplanned maintenance" for Monday 2 November, 07:00 to 21:00 CET, "to patch a Linux kernel vulnerability"; "A reservation is already in place on the compute nodes for this period, so jobs that would overlap with the maintenance window will not start until it ends." It overran: "All compute nodes will need to be rebooted a second time, and any jobs that were started while the machine was being brought back up will be requeued." On 30 November it announced another for 7 December, 07:00 to 21:00 CET, to "apply a number of Linux security updates and CVE patches, which require a full system reboot": "Login nodes will be rebooted one at a time, ensuring continuous access to the system. Compute nodes will be rebooted in larger batches, and no jobs will run during the maintenance." On 4 December it closed the system early, judging that "an immediate closure is expected to have less impact on users than it normally would". And on 27 November it announced a break from 11 to 29 January 2027 for a new base operating system, network host software and ROCm 7.2. Two security maintenances in five weeks, announced three and seven days ahead, and a three-week break announced six weeks ahead. CSCS and Jülich publish service status pages (status.cscs.ch, status.jsc.fz-juelich.de), but they need JavaScript and I could not read them; I found none for SURF, so this lesson quotes only LUMI.
"#,
        )
        .text(
            r#"
**Two ways to change a cluster.** A **maintenance window** stops it: no jobs run, every node is changed at once, and all versions agree when it reopens. A **rolling upgrade** never stops it: nodes leave a few at a time, and for hours or days old and new versions run side by side. LUMI's 7 December was a window for the compute nodes and a rolling upgrade for the login nodes.

A window in Slurm is a reservation. From `reservations.html` (Slurm 25.11.2), which shows a full-system reservation of 120 minutes:

```
scontrol create reservation starttime=2009-02-06T16:00:00 \
   duration=120 user=root flags=maint,ignore_jobs nodes=ALL
```

"The "maint" flag is used to identify the reservation for accounting purposes as system maintenance"; `ignore_jobs` lets it be created over running jobs; "As the reservation time approaches, only jobs that can complete by the reservation time will be initiated", which the scheduler, backfill included (*Priority, fair share and backfill*), enforces from time limits. `sinfo` marks such nodes `MAINT`, or with a `$` after the state.

A rolling upgrade takes nodes out one by one (**not run**: the main session owns the laptops' Slurm):

```
scontrol update nodename=laptopone state=drain reason="kernel update"
scontrol reboot ASAP nextstate=RESUME reason="kernel update" laptopone
```

`DRAIN`: "Indicates that no new jobs may be started on this node. Existing jobs are allowed to run to completion, leaving the node in a DRAINED state once all the jobs have completed." `sinfo` shows `DRAINING` while a job still runs and `DRAINED` after. `reboot` reboots nodes "when they become idle using the RebootProgram"; "The "ASAP" option adds the "DRAIN" flag to each node's state", and with `nextstate=RESUME` "the nodes will resume as normal and the node's reason and "DRAIN" state will be cleared" once slurmd registers again. `sinfo` adds `@` while a reboot is pending and `^` once it is issued; a node that "doesn't reboot within ResumeTimeout" is marked `DOWN`.
"#,
        )
        .choice(
            "asap",
            "You run `scontrol reboot nextstate=RESUME n17`, without `ASAP`, on a busy node of a busy cluster. What happens?",
            &[
                "n17 is drained at once, rebooted when its jobs end, and resumed",
                "n17 keeps taking new jobs, and is rebooted only if it happens to become idle",
                "n17 is rebooted at once and its jobs are requeued",
                "The command is refused until n17 is drained",
            ],
            1,
            "The page says it plainly: \"By default, this command does not prevent additional jobs from being scheduled on any nodes before reboot. To do this, you can either use the \"ASAP\" option or explicitly drain the nodes beforehand.\" The reboot waits for the node to \"become idle\", and on a busy cluster the scheduler refills a node the moment it frees, so that moment may never come.\n\nThe first option is what `ASAP` adds: the `DRAIN` flag, so the node empties, reboots and, with `nextstate=RESUME`, comes back by itself. Nothing in `reboot` kills or requeues jobs; that is `state=down`, which will \"Stop all running and suspended jobs\".",
        )
        .hint("Which of the two words adds the DRAIN flag?")
        .text(
            r#"
**Slurm's rules, as an operator meets them.** *Slurm from the inside* taught the order (slurmdbd, slurmctld, the slurmd daemons, then the commands) and the window. The laptops run Slurm 25.11.2, so here is 25.11's page. Its table lists, for each release, the "Compatible Prior Version": 25.11 accepts 25.05, 24.11 and 24.05; 26.05 accepts 25.11, 25.05 and 24.11. "Upgrades from incompatible versions will fail immediately upon startup", and "Compatibility requirements apply to running jobs and upgrading outside of their compatibility window will result in the jobs being killed and job accounting being lost." A job keeps the slurmstepd it started with: "Any jobs started before the slurmd system was upgraded will be running with the old version of slurmstepd".

The page's procedure is mostly about not losing anything. Back up `StateSaveLocation`, the configuration directory and the database (`mysqldump --databases slurm_acct_db`), because "Reverting an upgrade (or downgrading) is not supported once any of the Slurm daemons have been started": each daemon converts its files or its database on its first start, and restoring backups "will wipe out anything that happened after the backups were created". The new slurmdbd "may be unresponsive for tens of minutes while it updates the database to the new schema", so start it by hand (`sudo -u slurm slurmdbd -D`) rather than let systemd's timeout kill it half-way. Raise the timeouts first: "If the timeout is reached, nodes may be marked DOWN and their jobs killed." Upgrade packages together ("all packages present on each system must be upgraded together instead of piecewise"), and switch off `SlurmctldParameters=reconfig_on_restart` if set, since then "the slurmd and sackd daemons could be upgraded earlier than anticipated".

What the laptops have now, read on all three (10 December 2026, Run 24; each printed the same):

```
$ timeout 10 scontrol --version
slurm-wlm 25.11.2
$ timeout 15 scontrol show config | grep -i -E 'timeout|version'
...
MessageTimeout          = 10 sec
...
SlurmctldTimeout        = 120 sec
SlurmdTimeout           = 300 sec
SLURM_VERSION           = 25.11.2
...
```

A slurmd silent for longer than `SlurmdTimeout` (300 s here) may be marked `DOWN`, a little later than that as *Slurm from the inside* computed, and its jobs killed; so an upgrade whose slurmd restarts might take longer raises `SlurmdTimeout` first, then puts it back.
"#,
        )
        .text(
            r#"
**Kubernetes' skew policy** (the documentation of 1.37, whose project maintains "the most recent three minor releases (1.37, 1.36, 1.35)", each with "approximately 1 year of patch support"):

- kube-apiserver: "In highly-available (HA) clusters, the newest and oldest kube-apiserver instances must be within one minor version."
- kubelet: "must not be newer than kube-apiserver" and "may be up to three minor versions older".
- kube-controller-manager and kube-scheduler: "must not be newer than the kube-apiserver instances they communicate with", and "may be up to one minor version older (to allow live upgrades)".
- kubectl: "supported within one minor version (older or newer) of kube-apiserver".
- kube-proxy: as the kubelet, and within three minors of the kubelet beside it.

Skew between API servers "narrows" the others: with API servers at 1.37 and 1.36, a kubelet must satisfy both. The API server must "not skip minor versions when upgrading, even in single-instance clusters", and "Before performing a minor version kubelet upgrade, drain pods from that node. In-place minor version kubelet upgrades are not supported." One inconsistency, on the same page: its upgrade order asks for kubelets "at version 1.36 or 1.35" before the API server goes to 1.37, "within 2 minor versions", stricter than its own skew section's three. The figure follows the skew section; a careful site follows the stricter list.

With kubeadm this is `kubeadm upgrade apply v1.37.x` on the first control-plane node, `kubeadm upgrade node` on the others, then each node drained, its kubelet and kubectl upgraded by package, the kubelet restarted and the node uncordoned ("Upgrading kubeadm clusters", **not run**).
"#,
        )
        .figure(
            fig("upg-skew"),
            "Version chips as a model. **Slurm**: slurmdbd, slurmctld, three slurmd and the login node's commands, all at 24.05, and on each node a job whose slurmstepd is at the release its slurmd had when the job started. Pick a release, then press a part to upgrade it to that release. A line joins two parts that talk; the side that may be newer (slurmdbd towards slurmctld and the commands, slurmctld towards the slurmd and the commands) must be at the same release or one its row in 25.11's table names, never older. A job is killed when slurmctld or its own slurmd no longer accepts its release (my reading of \"Compatibility requirements apply to running jobs\"), and a new job starts. **Let running jobs end** replaces every job with one under its node's current slurmd. **Kubernetes**: two API servers, controller manager, scheduler, two kubelets and kubectl; a press raises a part by one minor, and every part is checked against the skew section's rules. A red line or chip breaks a rule; the readout keeps count of breaks and killed jobs.",
        )
        .goal(
            "slurmhop",
            "Upgrade the model's Slurm cluster from 24.05 to 26.05, every part, without ever breaking a pair or killing a job.",
            fig("upg-skew"),
            "sys=slurm&done=1&clean=1&killed=0",
            "Two hops, as in *Slurm from the inside* (24.11 to 26.11), and now the jobs between them. 26.05's row names 25.11, 25.05 and 24.11, not 24.05, so the cluster must first stop at one of those three, which 24.05 also reaches: slurmdbd, slurmctld, the three slurmd, the commands. Then press **Let running jobs end**: the jobs started under 24.05 still run a 24.05 slurmstepd after their slurmd moved, and the moment slurmctld reaches 26.05 they are outside its window and killed, with their accounting. Then the second hop in the same order. That is 12 upgrades, the fewest possible: no part can go straight from 24.05 to 26.05, because whatever talks to it must move first, and that cannot happen while it is at 24.05.\n\nOn a real cluster \"let running jobs end\" means waiting for the longest time limit of the jobs started before the first hop: \"Before considering the upgrade complete, wait for all jobs that were already running to finish.\" The tempting shortcut, slurmdbd straight to 26.05, breaks it against a 24.05 slurmctld at once.",
        )
        .hint("Which releases does 26.05 accept? And which release is each job's slurmstepd at after its slurmd moves?")
        .goal(
            "kubelet",
            "Now the Kubernetes cluster: everything at 1.36, except the kubelet of n2, which someone left at 1.33. Bring every part to 1.37 (kubectl may end at 1.38) without breaking a rule.",
            fig("upg-skew").set("sys", "k8s"),
            "sys=k8s&done=1&clean=1",
            "The kubelet of n2 first. At 1.33 it is three minors behind 1.36, which is allowed; raise an API server to 1.37 and it is four behind, which is not. So: kubelet n2 to 1.34 (its node drained, as the policy asks), then API server A, then B (they may differ by one minor while you do), then the controller manager and the scheduler, which must not be newer than any API server they reach and so wait for both, then the kubelets and kubectl. kubectl may also go first: 1.37 is within one minor of 1.36. The fewest raises are 10. A careful site, following the page's stricter list, takes it to 1.35 first; the count is still 10, since that kubelet makes its four raises in either order.\n\nThe page warns about exactly this node: \"Running a cluster with kubelet instances that are persistently three minor versions behind kube-apiserver means they must be upgraded before the control plane can be upgraded.\" A node left behind is not a node that can wait for ever: it is the next upgrade's first task.",
        )
        .hint("Which rule does a 1.33 kubelet break as soon as one API server reaches 1.37?")
        .number(
            "kubelets",
            "During that upgrade, API server A is at 1.37 and B still at 1.36. How many kubelet minor versions are supported at that moment?",
            ha_kubelets as f64,
            "",
            &format!(
                "{ha_kubelets}: 1.36, 1.35 and 1.34. Not newer than 1.36, the older API server, and not more than three behind 1.37, the newer. The page's own example gives the same three.\n\nThe tempting 4 counts back from 1.37 alone (1.37 to 1.34); but a 1.37 kubelet would be newer than the API server at 1.36, and in an HA cluster a kubelet may reach either."
            ),
        )
        .hint("Both API servers must accept the kubelet: the newest and the oldest each set one end.")
        .text(
            r#"
**The rolling upgrade as a budget.** Each node is out from the moment it is drained until it is back: first while its last job runs (it starts nothing new), then idle if it waits for others, then rebooting. The drain cannot last longer than the longest time limit of the jobs on it, and usually lasts less, because jobs end before their limits. That is a second reason, after backfill, for honest time limits: a partition with a 48-hour limit can need 48 hours to empty a node.

Two things limit how fast you go. A **budget**, the most nodes out at once, keeps capacity for users and for wide jobs: a job that needs 12 nodes cannot start while fewer than 12 are in service. And the **policy**. Draining a batch and rebooting it when the last of its jobs ends, by hand or by script, leaves the early finishers idle until the slowest one is done. `scontrol reboot ASAP` reboots each node the moment it is idle and returns it by itself, so a node is idle for nothing but its reboot.
"#,
        )
        .number(
            "lostbatch",
            "Predict before the figure shows it. A batch of 4 nodes is drained together and rebooted when its last job ends; the jobs on them end 2, 5, 9 and 20 hours after the drain, and the reboot with its checks takes 30 minutes. How many node-hours are lost, counting a node as lost while it is drained and idle or rebooting?",
            f64::from(lost4) / 60.0,
            "node-hours",
            &format!(
                "{}: the nodes sit idle 18, 15, 11 and 0 hours waiting for the slowest job, then all four reboot for half an hour: 44 + 4 × 0.5 = {}.\n\nThe tempting 2 is what `reboot ASAP` would lose, each node rebooting as soon as its own job ends; and 80 (4 × 20) counts the hours the nodes ran their jobs while draining, which were not lost. The batch's cost is the spread of its jobs' ends, which the time limit bounds.",
                node_hours(lost4),
                node_hours(lost4)
            ),
        )
        .hint("A node is lost from its own job's end until the batch reboots, then for the reboot.")
        .figure(
            fig("upg-roll"),
            "Sixteen nodes of a busy partition upgraded by a rolling reboot, as a model. The queue is always full of one-node jobs whose lengths are spread evenly between nothing and the time limit (a fixed pseudo-random sequence, the model's), and the job running on each node at the start has its remaining time drawn the same way; a node in service is never idle. Nodes are taken in order, n1 first; a reboot with its checks takes 30 minutes (the model's). **Drain, then reboot**: drain a batch of up to the budget, reboot it together when all of it is idle, then the next batch. **Reboot ASAP**: keep up to the budget of nodes set to reboot, each rebooting as soon as it is idle, the next one set as soon as one is back. Lost node-hours are those drained and idle or rebooting, against the 16 nodes for the length of the roll. The 12-node job needs 12 nodes in service.",
        )
        .goal(
            "day",
            "Upgrade all 16 nodes within 24 hours, losing under 10% of the roll's node-hours, and never leave fewer than 12 nodes in service, so that the queue's 12-node job could still run.",
            fig("upg-roll"),
            "day=1&wide=1",
            &format!(
                "Only one corner of the model does all three: **Reboot ASAP**, a budget of 3 or 4, and 12-hour time limits (budget 4 finishes in {}; budget 3 in {}, to the minute). The model's sweep over every budget, policy and limit says why.\n\nThe budget alone decides the third condition: with k nodes out, 16 − k serve, so a budget of 5 or more leaves the 12-node job unable to start whenever that many nodes are out. At 24-hour limits, reboot ASAP needs a budget of 6 to finish within a day ({}), and with 4 it takes {}. **Drain, then reboot** never does both at any budget or limit: at 24 hours a budget of 8 finishes in {} but loses {:.1}%, because each batch waits for its slowest job, and a budget of 1, which loses only the reboots, takes {}. Reboot ASAP always loses the same {} node-hours, 16 reboots of 30 minutes, whatever the budget: the budget only sets how long the roll takes.\n\nSo the lever that wins is not in the upgrade at all: shorter time limits drain nodes faster. That is the operator's side of honest limits.",
                hm(s4.finish),
                hm(s3.finish),
                hm(a6.finish),
                hm(a4.finish),
                hm(b8.finish),
                b8.share(),
                hm(b1.finish),
                node_hours(a4.lost)
            ),
        )
        .hint("First switch the policy; then find the budget the 12-node job allows; then ask what makes each drain shorter.")
        .text(
            r#"
**Draining a Kubernetes node.** `kubectl cordon` marks a node unschedulable; `kubectl drain` cordons it and then evicts its pods, and `kubectl uncordon` returns it. In the words of the `kubectl drain` reference: "'drain' evicts the pods if the API server supports eviction", "If there are daemon set-managed pods, drain will not proceed without --ignore-daemonsets", and bare pods with no controller need `--force`. An eviction is a request to the **Eviction API**, which answers "200 OK: the eviction is allowed", "429 Too Many Requests: the eviction is not currently allowed because of the configured PodDisruptionBudget", or "500 Internal Server Error" for "a misconfiguration, like if multiple PodDisruptionBudgets reference the same Pod". On a 429, in the words of the page "Disruptions", "the tool periodically retries all failed requests until all Pods on the target node are terminated, or until a configurable timeout is reached".

A **PodDisruptionBudget** (PDB) names pods by a selector and one of two fields: `minAvailable`, "the number of pods from that set that must still be available after the eviction", or `maxUnavailable`, "the number of pods from that set that can be unavailable after the eviction". Either may be a number or a percentage of the desired replicas, and a percentage is rounded up either way, which favours opposite sides: for `minAvailable` "Kubernetes rounds up to the nearest integer" the pods that must stay (fewer disruptions), and for `maxUnavailable` "Kubernetes rounds up the number of Pods that may be disrupted" (more). The PDB's status shows `disruptionsAllowed`; healthy means Ready. A budget of `maxUnavailable: 0`, or `minAvailable` equal to the replicas, means "you are requiring zero voluntary evictions", and "If you try to drain a Node where an unevictable Pod is running, the drain never completes. This is permitted as per the semantics of PodDisruptionBudget."

Two more rules. A pod that runs but is not Ready can by default (`IfHealthyBudget`) be evicted "only if the guarded application is not disrupted", so a crash-looping application can hold a drain; the drain page recommends `unhealthyPodEvictionPolicy: AlwaysAllow`. And a budget limits only voluntary disruptions: "Involuntary disruptions cannot be prevented by PDBs; however they do count against the budget."
"#,
        )
        .number(
            "evictpct",
            "A Deployment runs 10 replicas, all Ready, with a PDB of `maxUnavailable: \"25%\"`. How many of its pods can parallel drains evict before any replacement is Ready?",
            f64::from(pct25),
            "",
            &format!(
                "{pct25}: 25% of 10 is 2.5, and for `maxUnavailable` \"Kubernetes rounds up the number of Pods that may be disrupted\", to {pct25}. \"Thereby a disruption can exceed your defined maxUnavailable percentage\": 30% of this Deployment can be down at once.\n\nThe tempting {pct25_down} rounds 2.5 down, as integer arithmetic in your head does. `minAvailable: \"75%\"` would round the other way in effect: 7.5 pods rounded up to 8 must stay, so only 2 may go."
            ),
        )
        .hint("Which way do percentages round, and in whose favour?")
        .figure(
            fig("upg-pdb"),
            "A model of `kubectl drain n1`, round by round. Three Deployments: **web** (4 replicas; it needs 3 Ready to serve its load, the model's figure), **kv** (3 replicas holding a quorum; it needs 2) and **api** (1 replica, or 2 with the toggle; it needs 1). n1 holds two pods of web, two of kv and api's only pod (with two replicas the second runs on n2). Pick a Deployment, then its PodDisruptionBudget; a change starts the drain again. Each **Next round**: pods started in the last round become Ready, then each pod still on n1 is evicted (200) if its PDB allows one more disruption, by `disruptionsAllowed` = Ready pods − pods that must stay, or refused (429); an evicted pod's replacement starts on the node of n2 to n4 with fewest pods, Ready a round later. Every pod starts Ready.",
        )
        .goal(
            "finish",
            "Someone gave api `maxUnavailable: 0`, and the drain is stuck for ever. Change what you must so that n1 drains and no Deployment ever falls below what it needs.",
            blocked_drain(),
            "drained=1&outage=0",
            "Two changes, together: give api a second replica, and give it a budget that allows one disruption (`maxUnavailable: 1`, `minAvailable: 1`, or none at all, since its other pod then keeps it alive). With one replica, every budget that lets the drain finish lets api reach 0 Ready pods while its replacement starts; every budget that protects it blocks the drain for ever, which is what `maxUnavailable: 0` on one replica was. The page's advice for such a single instance is an agreement outside Kubernetes, or to \"tolerate occasional downtime\".\n\nweb's `maxUnavailable: 1` and kv's `minAvailable: 2` were right already: they evict one pod each, wait a round for its replacement, and evict the second, so n1 drains in 2 rounds. Without them, the first round evicts both kv pods on n1 and kv drops to 1 of 3, below its quorum. Put two of a quorum's three members on one node and only a budget saves it; a scheduler rule that spreads them would save it from involuntary failures too.",
        )
        .hint("A budget can only protect what exists twice. What must api have before any budget can let n1 go without an outage?")
        .text(
            r#"
**The GPU driver, the hard case.** The driver is a kernel module built for one kernel, and its user-space half (`libcuda.so.1`, `nvidia-smi`) must match the module. *Images and configuration as code* showed Ubuntu's packages of the module, one per kernel. On the laptops (10 December 2026, both on kernel `7.0.0-48-generic`):

```
laptopone$ cat /proc/driver/nvidia/version
NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  595.112.07  Release Build  (dvs-builder@U22-I3-AL23-31-2)  Tue Oct 20 09:16:38 UTC 2026
...
laptoptwo$ cat /proc/driver/nvidia/version
NVRM version: NVIDIA UNIX x86_64 Kernel Module  580.196.07  Wed Oct  7 19:57:28 UTC 2026
...
```

`nvidia-smi --query-gpu=driver_version --format=csv` and `modinfo -F version nvidia`, each run under `timeout`, printed the same numbers: two branches in one cluster, the open module on one and the proprietary on the other. Which images may run where is the rule of *Containers on a cluster: Apptainer*: a CUDA 13.2 image runs on both, on `laptoptwo`'s 580 only under minor version compatibility. So the driver, the kernel and the CUDA the users' images need are chosen together, and in an image-based cluster they travel together in the image: a new driver is a new image and a reboot.

Without a reboot, the module must be unloaded, and nothing may hold the GPU. NVIDIA's GPU Operator, which runs the driver as a container on Kubernetes nodes, lists the steps: "Disable all clients to the GPU driver. Unload the current GPU driver kernel modules. Start the updated GPU driver pod. Install the updated GPU driver and load the updated kernel modules. Enable the clients of the GPU driver." Its upgrade controller walks each node through labelled states, `upgrade-required`, `cordon-required`, `wait-for-jobs-required`, `pod-deletion-required`, `drain-required` (only if deleting the GPU pods failed and drain is enabled), `pod-restart-required`, `validation-required`, `uncordon-required`, `upgrade-done`, by default with `maxParallelUpgrades: 1` and `maxUnavailable: 25%`: a rolling upgrade with a budget, one node at a time.
"#,
        )
        .text(
            r#"
**Live patching defers a reboot; it does not replace one.** Linux v7.0's `livepatch.rst` begins: "There are many situations where users are reluctant to reboot a system. It may be because their system is performing complex scientific computations". A live patch is a kernel module holding new versions of functions; the kernel redirects calls to them through ftrace. Its consistency model switches each task when it is safe, "when the task is deemed safe to switch over": "Usually this transition state can complete in a few seconds", but "A patch can remain in transition indefinitely, if any of the tasks are stuck in the initial patch state." Its limits: "Only functions that can be traced could be patched", so functions marked `notrace` cannot be; and kretprobes on the same function conflict, "The first user wins." What is loaded shows under `/sys/kernel/livepatch`. On this server and on all three laptops it is empty (`ls -la` showed only `.` and `..`), and no laptop has a `/var/run/reboot-required` (Run 24, and the same names asked again one by one in Run 30):

```
laptopone$ uname -r
7.0.0-48-generic
laptopone$ ls -la /sys/kernel/livepatch
total 0
drwxr-xr-x  2 root root 0 Dec 10 05:30 .
drwxr-xr-x 20 root root 0 Dec  9 21:33 ..
...
laptopone$ ls -la /var/run/reboot-required /var/run/reboot-required.pkgs
ls: cannot access '/var/run/reboot-required': No such file or directory
ls: cannot access '/var/run/reboot-required.pkgs': No such file or directory
```

Canonical sells the service on Ubuntu (free "for up to 5 machines, for personal use"; nothing was enrolled here): Livepatch "shrinks the exploit window for critical and high severity Linux kernel vulnerabilities, by patching the Linux kernel between security maintenance windows", for vulnerabilities "practical to patch safely in-memory". It "does not patch userspace libraries like OpenSSL or glibc", and its own FAQ answers the obvious question: "Canonical Livepatch is not a replacement for rebooting." A site uses it to move the reboot from tonight to the next planned window.
"#,
        )
        .multi(
            "livepatch",
            "A node runs kernel `7.0.0-48-generic` with a live-patch service enabled. Which of these does a kernel live patch NOT take care of?",
            &[
                "A high-severity flaw in a kernel function that ftrace can trace",
                "Moving the GPU driver from the 580 branch to 595",
                "A vulnerability in OpenSSL",
                "Running the newer kernel package that the next boot would start",
                "A flaw in a function marked notrace",
            ],
            &[1, 2, 3, 4],
            "All but the first. A traceable kernel function is what a live patch can replace, and a high-severity flaw in one is what the service targets when it is \"practical to patch safely in-memory\".\n\nThe GPU driver is NVIDIA's own module and moves by unloading it, with every client stopped first, as the GPU Operator's steps say. OpenSSL is user space: Canonical's page says Livepatch \"does not patch userspace libraries like OpenSSL or glibc\"; the fix is a package and a restart of the processes that loaded the library. A function marked `notrace` cannot be patched: \"Only functions that can be traced could be patched.\" And a live patch redirects functions in the running kernel; it does not turn the running kernel into a newer package, which runs only after a reboot (my reading: the document describes patching functions, never replacing a kernel). The tempting answer leaves out the driver, because it is \"in the kernel\". A live patch can replace functions even in a loaded module (a `klp_object` is \"either vmlinux (NULL) or a module name\"), but moving from 580 to 595 is not replacing a few functions: it is a different module, whose user-space half (`libcuda.so.1`) must match it, and it moves only by unloading the old one with every client stopped.",
        )
        .hint("A live patch replaces traceable functions of the running kernel. What here is not one?")
        .text(
            r#"
**Canaries, waves and rollback.** *Images and configuration as code* rolled a change in batches that stop when too many of a batch fail. That catches a change that breaks nodes everywhere. A change that breaks only some nodes (one board revision, one firmware, one rack's network) is caught only if a batch includes them. So the first batch is a **canary**: a few nodes, chosen to cover every kind of node, that take the change first, run the site's test jobs, and are watched for a while with the metrics and alerts of *Metrics, logs and alerts* before the next wave. The waves then grow, because each one that passes is evidence.

**Rollback** is cheap only where the change was stateless: a node booted from an image goes back by booting the previous image, as Warewulf's profiles make easy. Changes with state are not: Slurm's converted database and state files cannot go back without the backups and all that happened since; kubeadm writes a backup of the local etcd data and of the changed static Pod manifests under `/etc/kubernetes/tmp`, to restore by hand if the automatic rollback does not work; the page describes no way back from an upgrade that succeeded (my reading: none is offered).

And sites choose lines that change slowly. Prometheus starts a minor release every six weeks, and "After those 6 weeks, minor releases generally no longer receive bug fixes"; its long-term-support releases "receive selected bug fixes for an extended period of one year", 3.13 until 31 July 2027, though only "fixes for selected issues with high severity, i.e. a CVSS rating of 7.0 or higher". Slurm's table gives each major release 18 months (25.11 until May 2027). A site on a long-term line upgrades once a year, on purpose; a site on the newest line upgrades every few weeks, or falls behind without noticing.
"#,
        )
        .figure(
            fig("upg-canary"),
            "A bad change rolled over the course's site of 1 000 GPU nodes (the model's), in waves: a canary, then waves each ×2, ×4 or ×10 the last. The change breaks every node with the newer board, 300 of the 1 000 (30%), which sit together in the last racks; a node it breaks fails the site's test jobs at once, and the wave's checks find it before the next wave starts (the model's: one wave a day). In rack order the waves take nodes in order, n1 first; with the toggle the newer boards are spread through the order of updates, 3 in every 10. Green: updated and fine; red: updated and broken; empty: not reached when the change is stopped. The same waves carry a good change to every node in as many days as there are waves.",
        )
        .goal(
            "canary",
            "Choose a canary and waves that stop the bad change after it has broken at most 20 nodes (2%), and still carry a good change to all 1 000 nodes within 7 waves.",
            fig("upg-canary"),
            "safe=1",
            &format!(
                "Draw the waves across all racks, and almost any canary works: with ×4 or ×10, any canary of 1 to 69 nodes; with ×2, 8 to 69, since smaller canaries need more than 7 waves. A canary of 4 or more already holds a newer board and is caught on day one; 1 to 3 nodes miss them, and a later wave finds the defect. At 70 and over the canary alone breaks 21.\n\nIn rack order the canary is n1 and its neighbours, older boards all, and passes; the defect waits for the wave that reaches node 701. The figure's start breaks {rack_harm} nodes in {rack_waves} waves. A few sizes pass by luck, because some wave happens to end just past node 700: a canary of 23 with ×2 is found in wave {lucky_found} after {lucky_harm} hits and reaches everything in {lucky_waves} waves; 34 with ×4; 47 or 48 with ×2; 64 or 65 with ×10. Luck with node numbers is not a method. A canary is worth only the kinds of node it covers.",
            ),
        )
        .hint("Where are the newer boards, and does your canary contain any?")
        .text(
            "**What you can do now**

- Choose between a maintenance window and a rolling upgrade, and write the Slurm commands for each: a `maint` reservation, `state=drain`, `reboot ASAP nextstate=RESUME`.
- Keep every pair of Slurm daemons, and the jobs they run, inside 25.11's window, and know when an upgrade takes two hops.
- Order a Kubernetes upgrade inside the skew policy, including the node left three minors behind.
- Compute what a rolling reboot costs in node-hours and in time from its budget, its policy and the jobs' time limits.
- Set PodDisruptionBudgets a drain can satisfy, compute what a percentage allows, and spot the one that blocks for ever.
- Treat the GPU driver and the kernel as one, say what a live patch can and cannot do, and size a canary that covers every kind of node.

Next: the people on the machine.",
        )
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeSet, HashSet, VecDeque};

    use learn_types::{Answer as Asked, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("operations.upgrades.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Asked::Number { value, .. } => *value,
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

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = upgrades();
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
        assert!(numbers >= 3);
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
        assert_eq!(figures, ["upg-skew", "upg-roll", "upg-pdb", "upg-canary"]);
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: the people on the machine."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        // No combining characters and no em dashes anywhere.
        // Debug writes combining characters as escapes.
        let all = format!("{lesson:?}");
        assert!(!all.contains('\u{2014}'));
        assert!(!all.contains("\\u{3"));
    }

    // Versions.

    #[test]
    fn the_slurm_table_is_the_page_s() {
        // upgrades.html, Slurm 25.11.2, "Compatible Prior Version":
        // 24.11: 24.05, 23.11, 23.02; 25.05: 24.11, 24.05, 23.11;
        // 25.11: 25.05, 24.11, 24.05; 26.05: 25.11, 25.05, 24.11.
        let named = |r: usize| -> Vec<&str> { PRIOR[r].iter().map(|i| SLURM[*i]).collect() };
        assert!(named(0).is_empty());
        assert_eq!(named(1), ["24.05"]);
        assert_eq!(named(2), ["24.11", "24.05"]);
        assert_eq!(named(3), ["25.05", "24.11", "24.05"]);
        assert_eq!(named(4), ["25.11", "25.05", "24.11"]);
        assert!(accepts(4, 1) && !accepts(4, 0) && !accepts(1, 2));
    }

    /// The fewest upgrades that take every Slurm part from 24.05 to 26.05
    /// with no pair ever broken and no job killed (letting jobs end is
    /// free).
    fn slurm_fewest() -> Option<u32> {
        let start = SlurmCluster::start();
        let mut seen = HashSet::new();
        let mut queue = VecDeque::new();
        seen.insert((start.parts, start.jobs));
        queue.push_back(start);
        while let Some(c) = queue.pop_front() {
            if c.done() {
                return Some(c.steps);
            }
            // Each upgrade may follow letting the jobs end, which is free.
            let mut ended = c.clone();
            ended.end_jobs();
            for base in [&c, &ended] {
                for part in 0..6 {
                    for to in base.parts[part] + 1..SLURM.len() {
                        let mut next = base.clone();
                        next.raise(part, to);
                        if next.broke || next.killed > 0 || !seen.insert((next.parts, next.jobs)) {
                            continue;
                        }
                        queue.push_back(next);
                    }
                }
            }
        }
        None
    }

    /// The fewest raises from [`KUBE_START`] to the goal, never breaking
    /// a rule.
    fn kube_fewest(start: [u32; 7]) -> Option<u32> {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::new();
        let first = KubeCluster {
            v: start,
            steps: 0,
            broke: false,
        };
        seen.insert(first.v);
        queue.push_back(first);
        while let Some(c) = queue.pop_front() {
            if c.done() {
                return Some(c.steps);
            }
            for i in 0..7 {
                let mut next = c.clone();
                next.raise(i);
                if next.broke || !seen.insert(next.v) {
                    continue;
                }
                queue.push_back(next);
            }
        }
        None
    }

    #[test]
    fn slurm_takes_two_hops_and_twelve_upgrades() {
        assert_eq!(slurm_fewest(), Some(12));
        // Any of 24.11, 25.05 and 25.11 serves as the first hop; 26.05
        // straight from 24.05 does not.
        for hop in 1..=3 {
            let mut c = SlurmCluster::start();
            for part in 0..6 {
                c.raise(part, hop);
            }
            c.end_jobs();
            for part in 0..6 {
                c.raise(part, 4);
            }
            assert!(c.done() && !c.broke && c.killed == 0, "{hop}");
        }
        let mut c = SlurmCluster::start();
        c.raise(0, 4);
        assert!(c.broke);
        // Forgetting to let the jobs end kills all three at slurmctld.
        let mut c = SlurmCluster::start();
        for part in 0..6 {
            c.raise(part, 3);
        }
        c.raise(0, 4);
        assert_eq!(c.killed, 0);
        c.raise(1, 4);
        assert_eq!(c.killed, 3);
        assert!(!c.broke);
    }

    #[test]
    fn the_kubernetes_rules_are_the_page_s() {
        // The page's examples.
        let ok =
            |api: [u32; 2]| -> Vec<u32> { (30..=40).filter(|v| kubelet_ok(api, *v)).collect() };
        assert_eq!(ok([37, 37]), [34, 35, 36, 37]);
        assert_eq!(ok([37, 36]), [34, 35, 36]);
        let mut v = [37, 36, 36, 36, 36, 36, 37];
        assert_eq!(kube_fault(&v, 2), None);
        v[2] = 37;
        assert!(kube_fault(&v, 2).is_some(), "newer than the 1.36 server");
        let kubectl = |api: [u32; 2]| -> Vec<u32> {
            (30..=40)
                .filter(|k| {
                    let v = [api[0], api[1], api[1], api[1], api[1], api[1], *k];
                    kube_fault(&v, 6).is_none()
                })
                .collect()
        };
        assert_eq!(kubectl([37, 37]), [36, 37, 38]);
        assert_eq!(kubectl([37, 36]), [36, 37]);
        assert!(kube_fault(&[38, 36, 36, 36, 36, 36, 37], 0).is_some());
        // The start is legal; an API server first breaks kubelet n2.
        assert!(KubeCluster::start().faults().is_empty());
        let mut c = KubeCluster::start();
        c.raise(0);
        assert!(c.broke);
        assert_eq!(
            c.faults(),
            [(5, "over three minors older than an API server")]
        );
        assert_eq!(kube_fewest(KUBE_START), Some(10));
        let lesson = upgrades();
        assert_eq!(asked(&lesson, "kubelets"), 3.0);
    }

    #[test]
    fn the_skew_goals_are_reached_by_pressing() {
        let lesson = upgrades();
        let (mut f, g) = goal(&lesson, "slurmhop");
        assert!(!f.reached(&g));
        f.act(&choose("to", 3));
        for part in 0..6 {
            f.act(&hit(&format!("part:{part}")));
        }
        assert!(f.readout().contains("every pair inside the window"));
        f.act(&press("end"));
        f.act(&choose("to", 4));
        for part in 0..6 {
            f.act(&hit(&format!("part:{part}")));
        }
        assert!(f.reached(&g));
        assert!(f.reached("steps=12"));
        assert!(f.draw().contains("Every pair is inside the window."));
        // A downgrade is refused and costs nothing.
        f.act(&choose("to", 0));
        f.act(&hit("part:0"));
        assert!(f.reached(&g));
        assert!(f.draw().contains("downgrade"));
        let (mut f, g) = goal(&lesson, "kubelet");
        assert!(!f.reached(&g));
        for part in [5, 0, 1, 2, 3, 4, 5, 5, 5, 6] {
            f.act(&hit(&format!("part:{part}")));
        }
        assert!(f.reached(&g));
        assert!(f.reached("steps=10"));
        f.act(&press("reset"));
        f.act(&hit("part:0"));
        assert!(
            f.draw()
                .contains("kubelet n2 at 1.33: over three minors older")
        );
        assert!(!f.reached("clean=1"));
    }

    // The rolling reboot.

    #[test]
    fn the_roll_model_matches_its_text() {
        // Reboot ASAP loses only the reboots, whatever the budget or limit,
        // and the budget alone sets the fewest nodes in service.
        for limit in LIMITS {
            for k in 1..=NODES {
                for asap in [false, true] {
                    let run = roll(k, asap, limit);
                    assert_eq!(run.fewest, NODES - k, "{k} {asap} {limit}");
                    if asap {
                        assert_eq!(run.lost, 16 * REBOOT, "{k} {limit}");
                    } else {
                        assert!(!run.day(), "batch {k} {limit} meets the day");
                    }
                }
            }
        }
        // Every setting that meets all three conditions.
        let mut all = Vec::new();
        for limit in LIMITS {
            for k in 1..=NODES {
                for asap in [false, true] {
                    let run = roll(k, asap, limit);
                    if run.day() && run.wide() {
                        all.push((limit, k, asap));
                    }
                }
            }
        }
        assert_eq!(all, [(12, 3, true), (12, 4, true)]);
        // At 24 h, ASAP meets the day from a budget of 6; at 48 h never.
        let days: Vec<usize> = (1..=NODES).filter(|k| roll(*k, true, 24).day()).collect();
        assert_eq!(days, (6..=16).collect::<Vec<_>>());
        assert!((1..=NODES).all(|k| !roll(k, true, 48).day()));
        // The numbers the goal's explanation quotes.
        assert_eq!(roll(4, true, 12).finish, 21 * 60 + 2);
        assert_eq!(roll(3, true, 12).finish, 24 * 60);
        assert_eq!(roll(6, true, 24).finish, 23 * 60 + 35);
        assert_eq!(roll(4, true, 24).finish, 38 * 60 + 48);
        let b8 = roll(8, false, 24);
        assert_eq!(b8.finish, 23 * 60 + 35);
        assert_eq!(format!("{:.1}", b8.share()), "19.9");
        assert_eq!(node_hours(16 * REBOOT), "8.0");
        // The batch question.
        assert_eq!(batch_lost(&[120, 300, 540, 1200]), 46 * 60);
        let lesson = upgrades();
        assert_eq!(asked(&lesson, "lostbatch"), 46.0);
        // A batch's idle time shows in the drawing.
        let f = Roll::new(&fig("upg-roll"));
        assert!(f.draw().contains("lf-fill-bad"));
        assert!(f.readout().contains("leaves as few as 14 of 16"));
    }

    #[test]
    fn the_roll_goal_is_reached_by_settings() {
        let lesson = upgrades();
        let (mut f, g) = goal(&lesson, "day");
        assert!(!f.reached(&g));
        f.act(&choose("policy", 1));
        f.act(&Action::Set("k".to_owned(), 6.0));
        assert!(f.reached("day=1") && !f.reached(&g));
        f.act(&Action::Set("k".to_owned(), 4.0));
        assert!(!f.reached("day=1"));
        f.act(&choose("limit", 0));
        assert!(f.reached(&g));
        assert!(
            f.readout()
                .contains("the roll takes 21 h 2 min, loses 8.0 node-hours")
        );
        assert!(f.draw().contains("All three"));
    }

    // The drain.

    /// Runs a drain to its end, at most 20 rounds.
    fn drained(budget: [usize; 3], api2: bool) -> Drain {
        let mut spec = fig("upg-pdb")
            .set("web", budget[0])
            .set("kv", budget[1])
            .set("api", budget[2]);
        if api2 {
            spec = spec.set("api2", 1);
        }
        let mut d = Drain::new(&spec);
        for _ in 0..20 {
            d.step();
        }
        d
    }

    #[test]
    fn the_drain_model_matches_its_text() {
        // Every setting that drains n1 without an outage.
        let mut good = Vec::new();
        for api2 in [false, true] {
            for w in 0..7 {
                for k in 0..7 {
                    for a in 0..7 {
                        let d = drained([w, k, a], api2);
                        assert!(d.ended.is_some(), "{w} {k} {a} {api2} never ends");
                        if d.ended == Some(Ended::Drained) && !d.outage() {
                            assert_eq!(d.round, 2);
                            good.push((api2, w, k, a));
                        }
                        if !api2 && d.ended == Some(Ended::Drained) {
                            assert_eq!(d.worst[2], 0, "api survives with one replica");
                        }
                    }
                }
            }
        }
        let mut want = Vec::new();
        for w in [3, 5] {
            for k in [2, 5] {
                for a in [0, 1, 5] {
                    want.push((true, w, k, a));
                }
            }
        }
        assert_eq!(good, want);
        // The goal's start blocks for ever; no budgets lose web, kv and api.
        let d = drained([5, 2, 4], false);
        assert_eq!(d.ended, Some(Ended::Blocked));
        let d = drained([0, 0, 0], false);
        assert_eq!(d.ended, Some(Ended::Drained));
        assert_eq!(d.worst, [2, 1, 0]);
        // The page's examples: 7 pods at minAvailable 50% keep 4; a
        // maxUnavailable of 30% of 10 allows 3.
        assert_eq!(Budget::MinPct(50).desired(7), Some(4));
        assert_eq!(Budget::MaxPct(30).allowed(10, 10), Some(3));
        assert_eq!(Budget::MinPct(75).allowed(10, 10), Some(2));
        let lesson = upgrades();
        assert_eq!(asked(&lesson, "evictpct"), 3.0);
    }

    #[test]
    fn the_drain_goal_is_reached_by_pressing() {
        let lesson = upgrades();
        let (mut f, g) = goal(&lesson, "finish");
        assert!(!f.reached(&g));
        f.act(&press("next"));
        f.act(&press("next"));
        assert!(!f.reached("blocked=1"));
        f.act(&press("next"));
        assert!(f.reached("blocked=1"));
        assert!(f.draw().contains("Round 3: api-1 refused (429)."));
        f.act(&press("api2"));
        f.act(&choose("dep", 2));
        f.act(&choose("budget", 5));
        f.act(&press("next"));
        assert!(f.draw().contains("web-2 refused (429)"));
        f.act(&press("next"));
        assert!(f.reached(&g));
        assert!(f.readout().contains("n1 drained in 2 rounds"));
    }

    // The canary.

    #[test]
    fn the_canary_model_matches_its_text() {
        assert_eq!((0..SITE).filter(|p| newer_at(*p, true)).count(), 300);
        assert_eq!((0..SITE).filter(|p| newer_at(*p, false)).count(), 300);
        let ok = |g: u32, spread: bool| -> Vec<u32> {
            (1..=100)
                .filter(|c| {
                    let (harm, _, n) = canary_run(*c, g, spread);
                    harm <= HARM_MAX && n <= WAVES_MAX
                })
                .collect()
        };
        assert_eq!(ok(2, true), (8..=69).collect::<Vec<_>>());
        assert_eq!(ok(4, true), (1..=69).collect::<Vec<_>>());
        assert_eq!(ok(10, true), (1..=69).collect::<Vec<_>>());
        assert_eq!(ok(2, false), [23, 47, 48]);
        assert_eq!(ok(4, false), [34]);
        assert_eq!(ok(10, false), [64, 65]);
        // Spread: a canary of 4 or more holds a newer board, 1 to 3 none.
        assert!((1..=3).all(|c| canary_run(c, 10, true).1 == 2));
        assert!((4..=100).all(|c| canary_run(c, 10, true).1 == 1));
        assert_eq!(canary_run(70, 10, true).0, 21);
        assert_eq!(canary_run(1, 10, false), (300, 4, 4));
        assert_eq!(canary_run(23, 2, false), (13, 5, 6));
    }

    #[test]
    fn the_canary_goal_is_reached_by_settings() {
        let lesson = upgrades();
        let (mut f, g) = goal(&lesson, "canary");
        assert!(!f.reached(&g));
        assert!(
            f.readout()
                .contains("found in wave 4 after hitting 300 nodes")
        );
        f.act(&press("spread"));
        f.act(&Action::Set("c".to_owned(), 10.0));
        assert!(f.reached(&g));
        assert!(
            f.draw()
                .contains("Bad change found in wave 1, after it hit 3 nodes.")
        );
        f.act(&press("spread"));
        f.act(&Action::Set("c".to_owned(), 23.0));
        f.act(&choose("g", 0));
        assert!(f.reached(&g));
    }

    #[test]
    fn every_figure_draws_within_its_box() {
        for id in ["upg-skew", "upg-roll", "upg-pdb", "upg-canary"] {
            let f = figure(&fig(id)).expect("a figure");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id}");
            assert!(!f.readout().is_empty());
            assert!(f.controls().len() <= 4);
        }
        // The longest fixed lines stay within the width.
        for line in [
            "Press a part to raise it to the release picked below.",
            "Nodes 1 to 1 000 in rack order, 40 a row; the last 300",
            "Goal: at most 20 nodes hit, and done within 7 waves.",
            "Goal: within a day, under 10% lost, 12 in service.",
        ] {
            assert!(line.chars().count() <= LINE, "{line}");
        }
        // Every Deployment line of the drain fits, whatever the budget.
        for (b, (label, _)) in BUDGETS.iter().enumerate() {
            let d = drained([b, b, b], true);
            for dep in 0..3 {
                let text = format!(
                    "{}: {} of {} Ready (needs {}); {label}, allows 9",
                    DEPS[dep],
                    d.replicas(dep),
                    d.replicas(dep),
                    NEEDS[dep]
                );
                assert!(text.chars().count() <= LINE + 2, "{text}");
            }
        }
        // The roll's lines at their longest.
        let f = Roll::new(&fig("upg-roll").set("k", 16).set("limit", 48));
        assert!(
            f.draw()
                .contains("Drain, then reboot, 16 out, 48 h limits: takes")
        );
        let longest = format!(
            "Drain, then reboot, 16 out, 48 h limits: takes {}.",
            hm(roll(1, false, 48).finish)
        );
        assert!(longest.chars().count() <= LINE, "{longest}");
        // Slurm notes and fault lines stay short enough to wrap in place.
        let mut s = SlurmCluster::start();
        let note = s.raise(1, 4);
        assert!(wrap(&note, LINE).len() <= 2, "{note}");
    }
}
