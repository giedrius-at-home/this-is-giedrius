//! Lesson 2: images and configuration as code.
//!
//! Its figures: a stateless node as an image and its overlays, with the
//! memory the image takes and what each kind of change costs; three
//! laptops kept alike by a five-task playbook, edited by hand and
//! converged again; the same playbook in check mode with a diff, to find a
//! hand edit from the report alone; and a change rolled over 1 000 nodes
//! in batches under `serial` and `max_fail_percentage`.
//!
//! Rules and values are from ansible-core at tag v2.22.1
//! (`lib/ansible/executor/playbook_executor.py`, `task_queue_manager.py`,
//! `play_iterator.py`, `plugins/strategy/linear.py`, `utils/helpers.py`,
//! `config/base.yml`, `modules/command.py`, `plugins/action/copy.py`) and
//! the `stable-2.22` branch of its documentation (glossary, handlers,
//! check mode, strategies, error handling, roles, vault); Warewulf's
//! v4.7.x documentation (v4.7.2); and Linux v7.0's
//! `ramfs-rootfs-initramfs.rst`, all read on 10 December 2026. The
//! playbooks of the text ran with Ubuntu 26.04's ansible-core 2.20.1 on
//! `laptopthree`; nothing of Warewulf ran anywhere, and the figures run
//! those rules as models.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![config()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "iac-image" => Box::new(Image::new(spec)),
        "iac-drift" => Box::new(Drift::new(spec)),
        "iac-check" => Box::new(Check::new(spec)),
        "iac-roll" => Box::new(Roll::new(spec)),
        _ => return None,
    })
}

// What the figures share.

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// A count with thin spaces between its thousands.
fn num(n: u64) -> String {
    grouped(u128::from(n))
}

/// Minutes as people say them: "45 min", "3 h 20 min".
fn mins(secs: u64) -> String {
    let m = (secs + 30) / 60;
    if m < 60 {
        format!("{m} min")
    } else if m.is_multiple_of(60) {
        format!("{} h", m / 60)
    } else {
        format!("{} h {} min", m / 60, m % 60)
    }
}

/// A size in GiB: "6 GiB", "4.5 GiB".
fn gib(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{x:.0} GiB")
    } else {
        format!("{x:.1} GiB")
    }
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

// The node as an image and its overlays.

/// The node memories the image figure offers, GiB.
const MEMS: [u32; 3] = [16, 64, 256];
/// The model's memory for the kernel, the daemons and the overlays, GiB.
const OS_GIB: f64 = 2.0;
/// The nodes of the course's second example, the model's site.
const SITE: u32 = 1000;

/// GiB left for jobs on a node of `mem` GiB booted from an image of
/// `image` GiB held in memory, with `tmp` GiB written to `/tmp`.
fn jobs_gib(mem: f64, image: f64, tmp: f64) -> f64 {
    mem - image - OS_GIB - tmp
}

/// One kind of change to a stateless node, by Warewulf's rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    what: &'static str,
    lives: &'static str,
    redo: &'static str,
    reboots: u32,
    when: &'static str,
}

const CHANGES: [Change; 5] = [
    Change {
        what: "Add a library",
        lives: "the image",
        redo: "the image (wwctl image build)",
        reboots: SITE,
        when: "at each node's next boot",
    },
    Change {
        what: "New site time server",
        lives: "a system overlay of the profile",
        redo: "the overlays of all 1 000 nodes",
        reboots: SITE,
        when: "at each node's next boot",
    },
    Change {
        what: "Add an admin's SSH key",
        lives: "the runtime overlay ssh.authorized_keys",
        redo: "the overlays of all 1 000 nodes",
        reboots: 0,
        when: "within 60 s, fetched by wwclient",
    },
    Change {
        what: "New address, one node",
        lives: "that node's own network overlays",
        redo: "that node's overlays",
        reboots: 1,
        when: "at that node's next boot",
    },
    Change {
        what: "Hand edit on one node",
        lives: "that node's memory only",
        redo: "nothing",
        reboots: 0,
        when: "at once, and lost at its next boot",
    },
];

/// A stateless node: its memory, and what a change costs.
#[derive(Clone, Debug)]
pub struct Image {
    mem: usize,
    /// The unpacked image in half GiB.
    half: u32,
    tmp: u32,
    change: Option<usize>,
}

impl Image {
    /// `mem` (16, 64 or 256 GiB; 256), `image` (0.5 to 16 GiB; 6), `tmp`
    /// (0 to 32 GiB written to `/tmp`; 0).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        let mem = spec.whole("mem", 256);
        Self {
            mem: MEMS.iter().position(|m| i64::from(*m) == mem).unwrap_or(2),
            half: (spec.number("image", 6.0) * 2.0).round().clamp(1.0, 32.0) as u32,
            tmp: spec.whole("tmp", 0).clamp(0, 32) as u32,
            change: None,
        }
    }

    fn mem_gib(&self) -> f64 {
        f64::from(MEMS[self.mem])
    }

    fn image(&self) -> f64 {
        f64::from(self.half) / 2.0
    }

    fn jobs(&self) -> f64 {
        jobs_gib(self.mem_gib(), self.image(), f64::from(self.tmp))
    }

    fn share(&self) -> f64 {
        self.jobs() / self.mem_gib() * 100.0
    }
}

fn reboot_words(n: u32) -> String {
    match n {
        0 => "no node".to_owned(),
        1 => "1 node".to_owned(),
        _ => format!("all {} nodes", num(u64::from(n))),
    }
}

impl Figure for Image {
    fn size(&self) -> (u32, u32) {
        (400, 284)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let mem = self.mem_gib();
        let jobs = self.jobs();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!("The memory of one {} node, as the model fills it", gib(mem)),
        );
        let parts = [
            (self.image(), "lf-c1", "image"),
            (OS_GIB, "lf-c2", "system"),
            (f64::from(self.tmp), "lf-c3", "/tmp"),
            (jobs.max(0.0), "lf-fill-good", "jobs"),
        ];
        let used = self.image() + OS_GIB + f64::from(self.tmp);
        let scale = 384.0 / mem.max(used);
        svg.rect((8.0, 24.0, 384.0, 24.0), 3.0, "lf-box");
        let mut x = 8.0;
        for (value, class, _) in parts {
            let w = value * scale;
            if w > 0.0 {
                svg.rect((x, 24.0, w, 24.0), 0.0, class);
            }
            x += w;
        }
        for (i, (value, class, name)) in parts.iter().enumerate() {
            let at = 8.0 + 96.0 * i as f64;
            svg.rect((at, 56.0, 10.0, 10.0), 2.0, class);
            let shown = if *name == "jobs" && jobs < 0.0 {
                "jobs: none".to_owned()
            } else {
                format!("{name} {}", gib(*value))
            };
            svg.text((at + 14.0, 65.0), "lf-small", &shown);
        }
        let (class, line) = if jobs < 0.0 {
            (
                "lf-small lf-bad",
                format!("Over by {}: the node cannot boot this.", gib(-jobs)),
            )
        } else if self.share() >= 90.0 {
            (
                "lf-small lf-good",
                format!("Jobs keep {}, {:.1}% of the node.", gib(jobs), self.share()),
            )
        } else {
            (
                "lf-small lf-warn",
                format!("Jobs keep {}, {:.1}% of the node.", gib(jobs), self.share()),
            )
        };
        svg.text((8.0, 86.0), class, &line);
        for (i, c) in CHANGES.iter().enumerate() {
            let y = 100.0 + 34.0 * i as f64;
            let chosen = self.change == Some(i);
            svg.hit(
                &format!("change:{i}"),
                &format!("Make the change: {}", c.what),
                |s| {
                    s.rect(
                        (8.0, y, 178.0, 28.0),
                        4.0,
                        if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                    );
                    s.text((16.0, y + 18.0), "lf-small", c.what);
                },
            );
        }
        let x = 198.0;
        match self.change.map(|i| CHANGES[i]) {
            Some(c) => {
                let mut y = 112.0;
                let reboots = reboot_words(c.reboots);
                for (label, value) in [
                    ("Lives in:", c.lives),
                    ("Rebuild:", c.redo),
                    ("Reboots:", reboots.as_str()),
                    ("Takes effect:", c.when),
                ] {
                    svg.text((x, y), "lf-small lf-muted", label);
                    y += 14.0;
                    for part in wrap(value, 30) {
                        svg.text((x, y), "lf-small", &part);
                        y += 14.0;
                    }
                    y += 4.0;
                }
            }
            None => {
                for (k, part) in wrap(
                    "Press a change to see where it lives, what is rebuilt and how many nodes reboot.",
                    30,
                )
                .iter()
                .enumerate()
                {
                    svg.text((x, 112.0 + 14.0 * k as f64), "lf-small lf-muted", part);
                }
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "image",
                "Image, unpacked",
                (0.5, 16.0, 0.5),
                self.image(),
                gib(self.image()),
            ),
            slider(
                "tmp",
                "Written to /tmp",
                (0.0, 32.0, 1.0),
                f64::from(self.tmp),
                gib(f64::from(self.tmp)),
            ),
            pick(
                "mem",
                "Node memory",
                &["16 GiB", "64 GiB", "256 GiB"],
                self.mem,
            ),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("image")
            && v.is_finite()
        {
            self.half = (v * 2.0).round().clamp(1.0, 32.0) as u32;
        }
        if let Some(v) = action.set("tmp")
            && v.is_finite()
        {
            self.tmp = v.round().clamp(0.0, 32.0) as u32;
        }
        if let Some(o) = action.picked("mem") {
            self.mem = o.min(MEMS.len() - 1);
        }
        if let Some(i) = action.hit("change:").and_then(|i| i.parse::<usize>().ok())
            && i < CHANGES.len()
        {
            self.change = Some(i);
        }
    }

    fn readout(&self) -> String {
        let change = match self.change.map(|i| CHANGES[i]) {
            Some(c) => format!(
                "the change \"{}\" lives in {}, rebuilds {} and reboots {}, taking effect {}",
                c.what,
                c.lives,
                c.redo,
                reboot_words(c.reboots),
                c.when
            ),
            None => "no change is pressed yet".to_owned(),
        };
        let jobs = if self.jobs() < 0.0 {
            format!("is over its memory by {}", gib(-self.jobs()))
        } else {
            format!(
                "leaves {} for jobs, {:.1}% of its memory",
                gib(self.jobs()),
                self.share()
            )
        };
        format!(
            "A {} node with a {} image, {} for the system and {} in /tmp {jobs}; {change}.",
            gib(self.mem_gib()),
            gib(self.image()),
            gib(OS_GIB),
            gib(f64::from(self.tmp)),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "reboots" => self
                .change
                .is_some_and(|i| want.parse::<u32>().ok() == Some(CHANGES[i].reboots)),
            "change" => want.parse::<usize>().ok() == self.change,
            "mem" => want.parse::<u32>().ok() == Some(MEMS[self.mem]),
            "tmp" => want.parse::<u32>().ok() == Some(self.tmp),
            "jobs90" => flag(want, self.share() >= 90.0),
            _ => false,
        })
    }
}

// The playbook of the text, as a model.

const HOSTS: [&str; 3] = ["laptopone", "laptoptwo", "laptopthree"];
/// What `ansible_facts['processor_vcpus']` gives on each: its threads.
const VCPUS: [u32; 3] = [16, 8, 8];
const LIMIT: &str = "* soft memlock unlimited";
const EDIT_MARK: &str = "# hand edit";
const TASKS: [&str; 5] = [
    "1 directory",
    "2 template",
    "3 lineinfile",
    "4 copy",
    "5 shell",
];

/// The lines `node.conf.j2` renders for `host`.
fn wanted_conf(host: usize) -> Vec<String> {
    vec![
        "# managed by Ansible: edits here are overwritten".to_owned(),
        format!("NodeName={}", HOSTS[host]),
        format!("CPUs={}", VCPUS[host]),
        "SlurmctldHost=laptopthree".to_owned(),
    ]
}

fn wanted_prolog() -> Vec<String> {
    [
        "#!/bin/sh",
        "# job prolog: clear the node's scratch space",
        "exit 0",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

/// What the playbook manages on one host.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Node {
    dir: bool,
    conf: Option<Vec<String>>,
    limits: Option<Vec<String>>,
    prolog: Option<Vec<String>>,
    stamp: bool,
    /// Lines in `restarts.log`: times the handler ran.
    restarts: u32,
}

impl Node {
    fn empty() -> Self {
        Self {
            dir: false,
            conf: None,
            limits: None,
            prolog: None,
            stamp: false,
            restarts: 0,
        }
    }

    /// As one run of the playbook left it.
    fn converged(host: usize) -> Self {
        Self {
            dir: true,
            conf: Some(wanted_conf(host)),
            limits: Some(vec![LIMIT.to_owned()]),
            prolog: Some(wanted_prolog()),
            stamp: true,
            restarts: 1,
        }
    }

    /// A hand edit of `row` (1 halves `CPUs` in node.conf, 2 deletes the
    /// limits line, 3 appends to the prolog, 4 deletes the stamp); false
    /// when there is nothing to edit.
    fn edit(&mut self, host: usize, row: usize) -> bool {
        match row {
            1 => {
                let half = format!("CPUs={}", VCPUS[host] / 2);
                let Some(lines) = &mut self.conf else {
                    return false;
                };
                let mut done = false;
                for line in lines.iter_mut() {
                    if line.starts_with("CPUs=") && *line != half {
                        line.clone_from(&half);
                        done = true;
                    }
                }
                done
            }
            2 => match &mut self.limits {
                Some(lines) if lines.iter().any(|l| l == LIMIT) => {
                    lines.retain(|l| l != LIMIT);
                    true
                }
                _ => false,
            },
            3 => match &mut self.prolog {
                Some(lines) if !lines.iter().any(|l| l == EDIT_MARK) => {
                    lines.push(EDIT_MARK.to_owned());
                    true
                }
                _ => false,
            },
            4 => std::mem::replace(&mut self.stamp, false),
            _ => false,
        }
    }
}

/// What a task reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Res {
    Ok,
    Changed,
    Skipped,
}

impl Res {
    fn word(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Changed => "changed",
            Self::Skipped => "skipping",
        }
    }
}

/// One host's part of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Report {
    tasks: [Res; 5],
    /// `None` when nothing notified it.
    handler: Option<Res>,
    notified: usize,
    /// The diffs of the tasks that changed, as `--diff` prints them.
    diff: Vec<String>,
}

impl Report {
    fn all(&self) -> impl Iterator<Item = Res> + '_ {
        self.tasks.iter().copied().chain(self.handler)
    }

    /// The recap's `ok`: Gathering Facts and every task that did not
    /// skip, changed or not (the real recaps of the text count so).
    fn ok(&self) -> usize {
        1 + self.all().filter(|r| *r != Res::Skipped).count()
    }

    fn changed(&self) -> usize {
        self.all().filter(|r| *r == Res::Changed).count()
    }

    fn skipped(&self) -> usize {
        self.all().filter(|r| *r == Res::Skipped).count()
    }

    fn recap(&self) -> String {
        format!(
            "ok={} changed={} failed=0 skipped={}",
            self.ok(),
            self.changed(),
            self.skipped()
        )
    }
}

/// A unified diff of `before` and `after`, in the form `ansible-playbook
/// --diff` printed for the template on `laptopthree`.
fn file_diff(
    before_name: &str,
    after_name: &str,
    before: &[String],
    after: &[String],
) -> Vec<String> {
    let range = |n: usize| match n {
        0 => "0,0".to_owned(),
        1 => "1".to_owned(),
        _ => format!("1,{n}"),
    };
    let mut out = vec![
        format!("--- before: {before_name}"),
        format!("+++ after: {after_name}"),
        format!("@@ -{} +{} @@", range(before.len()), range(after.len())),
    ];
    let common = before.len().min(after.len());
    for (b, a) in before.iter().zip(after) {
        if b == a {
            out.push(format!(" {b}"));
        } else {
            out.push(format!("-{b}"));
            out.push(format!("+{a}"));
        }
    }
    out.extend(before[common..].iter().map(|l| format!("-{l}")));
    out.extend(after[common..].iter().map(|l| format!("+{l}")));
    out
}

/// Whether a diff line is a line of the file (not a header).
fn body(line: &str) -> bool {
    !line.starts_with("---") && !line.starts_with("+++") && !line.starts_with("@@")
}

/// One run of the playbook on `host`: each module by its documented rule,
/// then the handler once if any task notified it. In check mode nothing
/// changes, and the handler, a `shell` task, is skipped, as on
/// `laptopthree`.
fn converge(node: &mut Node, host: usize, creates: bool, check: bool) -> Report {
    let mut next = node.clone();
    let mut tasks = [Res::Ok; 5];
    let mut notified = 0;
    let mut diff = Vec::new();
    let name = HOSTS[host];
    if !next.dir {
        tasks[0] = Res::Changed;
        next.dir = true;
    }
    let want = wanted_conf(host);
    if next.conf.as_ref() != Some(&want) {
        tasks[1] = Res::Changed;
        notified += 1;
        let before = next.conf.clone().unwrap_or_default();
        diff.extend(file_diff(
            &format!("{name}/etc/node.conf"),
            "node.conf.j2",
            &before,
            &want,
        ));
        next.conf = Some(want);
    }
    let lines = next.limits.clone().unwrap_or_default();
    if !lines.iter().any(|l| l == LIMIT) {
        tasks[2] = Res::Changed;
        notified += 1;
        let mut after = lines.clone();
        after.push(LIMIT.to_owned());
        let file = format!("{name}/etc/limits.conf (content)");
        diff.extend(file_diff(&file, &file, &lines, &after));
        next.limits = Some(after);
    }
    let prolog = wanted_prolog();
    if next.prolog.as_ref() != Some(&prolog) {
        tasks[3] = Res::Changed;
        notified += 1;
        let before = next.prolog.clone().unwrap_or_default();
        diff.extend(file_diff(
            &format!("{name}/etc/prolog.sh"),
            "prolog.sh",
            &before,
            &prolog,
        ));
        next.prolog = Some(prolog);
    }
    tasks[4] = if creates && next.stamp {
        Res::Ok
    } else if check && !creates {
        Res::Skipped
    } else {
        next.stamp = true;
        Res::Changed
    };
    let handler = (notified > 0).then(|| {
        if check {
            Res::Skipped
        } else {
            next.restarts += 1;
            Res::Changed
        }
    });
    if !check {
        *node = next;
    }
    Report {
        tasks,
        handler,
        notified,
        diff,
    }
}

// Three laptops kept alike.

/// The playbook against three laptops, edited by hand between runs.
#[derive(Clone, Debug)]
pub struct Drift {
    fresh: bool,
    nodes: Vec<Node>,
    creates: bool,
    last: Option<Vec<Report>>,
    runs: u32,
}

fn start(fresh: bool) -> Vec<Node> {
    (0..HOSTS.len())
        .map(|h| {
            if fresh {
                Node::empty()
            } else {
                Node::converged(h)
            }
        })
        .collect()
}

const ROWS: [(&str, &str); 6] = [
    ("1 directory", "etc/"),
    ("2 template", "node.conf"),
    ("3 lineinfile", "limits.conf"),
    ("4 copy", "prolog.sh"),
    ("5 shell", "stamp"),
    ("handler", "restarts.log"),
];

/// What a row of a node holds, in a few words.
fn state(node: &Node, host: usize, row: usize) -> String {
    let missing = "missing".to_owned();
    match row {
        0 => if node.dir { "present" } else { "missing" }.to_owned(),
        1 => node.conf.as_ref().map_or(missing, |lines| {
            let cpus = lines
                .iter()
                .find(|l| l.starts_with("CPUs="))
                .cloned()
                .unwrap_or_default();
            if *lines == wanted_conf(host) {
                cpus
            } else {
                format!("{cpus} edited")
            }
        }),
        2 => node.limits.as_ref().map_or(missing, |lines| {
            if lines.iter().any(|l| l == LIMIT) {
                "line present".to_owned()
            } else {
                "line gone".to_owned()
            }
        }),
        3 => node.prolog.as_ref().map_or(missing, |lines| {
            if *lines == wanted_prolog() {
                "as shipped".to_owned()
            } else {
                "edited".to_owned()
            }
        }),
        4 => if node.stamp { "present" } else { "absent" }.to_owned(),
        _ => match node.restarts {
            1 => "1 line".to_owned(),
            n => format!("{n} lines"),
        },
    }
}

impl Drift {
    /// `fresh` (empty nodes; otherwise as one earlier run left them),
    /// `creates` (on the shell task; off).
    pub fn new(spec: &FigureSpec) -> Self {
        let fresh = spec.flag("fresh");
        Self {
            fresh,
            nodes: start(fresh),
            creates: spec.flag("creates"),
            last: None,
            runs: 0,
        }
    }

    fn run(&mut self) {
        let creates = self.creates;
        let reports = self
            .nodes
            .iter_mut()
            .enumerate()
            .map(|(h, n)| converge(n, h, creates, false))
            .collect();
        self.last = Some(reports);
        self.runs += 1;
    }

    /// The host whose last run notified the handler from three tasks or
    /// more, if any.
    fn three_notified(&self) -> Option<usize> {
        self.last.as_ref().and_then(|last| {
            last.iter()
                .position(|r| r.notified >= 3 && r.handler == Some(Res::Changed))
        })
    }

    fn all_zero(&self) -> bool {
        self.last
            .as_ref()
            .is_some_and(|last| last.iter().all(|r| r.changed() == 0))
    }
}

impl Figure for Drift {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, w) = (113.0, 93.0);
        for (i, host) in HOSTS.iter().enumerate() {
            svg.text(
                (x0 + w * i as f64 + w / 2.0, 14.0),
                "lf-mid lf-small lf-bold",
                host,
            );
        }
        for (r, (task, file)) in ROWS.iter().enumerate() {
            let y = 22.0 + 30.0 * r as f64;
            svg.text((8.0, y + 12.0), "lf-small", task);
            svg.text((8.0, y + 24.0), "lf-small lf-muted", file);
            for (h, node) in self.nodes.iter().enumerate() {
                let x = x0 + w * h as f64;
                let now = state(node, h, r);
                let result = self.last.as_ref().map(|last| {
                    let report = &last[h];
                    if r < 5 {
                        report.tasks[r].word()
                    } else {
                        match report.handler {
                            Some(Res::Changed) => "ran once",
                            Some(_) => "skipping",
                            None => "not notified",
                        }
                    }
                });
                let mut edited = node.clone();
                let editable = (1..=4).contains(&r) && edited.edit(h, r);
                let cell = |s: &mut Svg| {
                    s.rect(
                        (x + 1.0, y, w - 2.0, 27.0),
                        4.0,
                        if editable { "lf-bit" } else { "lf-box" },
                    );
                    s.text((x + 6.0, y + 12.0), "lf-small", &now);
                    if let Some(result) = result {
                        s.text(
                            (x + 6.0, y + 24.0),
                            if result == "changed" || result == "ran once" {
                                "lf-small lf-warn"
                            } else {
                                "lf-small lf-muted"
                            },
                            result,
                        );
                    }
                };
                if editable {
                    let what = match r {
                        1 => "Halve CPUs in node.conf",
                        2 => "Delete the limits line",
                        3 => "Append a line to prolog.sh",
                        _ => "Delete the stamp",
                    };
                    svg.hit(
                        &format!("edit:{h}:{r}"),
                        &format!("{what} on {} by hand", HOSTS[h]),
                        cell,
                    );
                } else {
                    cell(&mut svg);
                }
            }
        }
        match &self.last {
            Some(last) => {
                for (h, report) in last.iter().enumerate() {
                    svg.text(
                        (8.0, 220.0 + 15.0 * h as f64),
                        "lf-small lf-mono",
                        &format!("{:<11} {}", HOSTS[h], report.recap()),
                    );
                }
                let total: usize = last.iter().map(Report::changed).sum();
                svg.text(
                    (8.0, 272.0),
                    if total == 0 {
                        "lf-small lf-good"
                    } else {
                        "lf-small"
                    },
                    &format!(
                        "Run {}: {} in all",
                        self.runs,
                        match total {
                            1 => "1 task changed".to_owned(),
                            n => format!("{n} tasks changed"),
                        }
                    ),
                );
            }
            None => {
                svg.text(
                    (8.0, 220.0),
                    "lf-small lf-muted",
                    "Press a cell to edit a node by hand,",
                );
                svg.text((8.0, 235.0), "lf-small lf-muted", "then run the playbook.");
            }
        }
        svg.text(
            (8.0, 292.0),
            "lf-small lf-muted",
            if self.creates {
                "shell task: creates: stamp (skips if it exists)"
            } else {
                "shell task: no creates (runs every time)"
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("run", "Run the playbook", true),
            toggle("creates", "creates: on the shell task", self.creates),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("run") => self.run(),
            Some("creates") => self.creates = !self.creates,
            Some("reset") => {
                self.nodes = start(self.fresh);
                self.last = None;
                self.runs = 0;
            }
            _ => {}
        }
        if let Some(rest) = action.hit("edit:")
            && let Some((h, r)) = rest.split_once(':')
            && let (Ok(h), Ok(r)) = (h.parse::<usize>(), r.parse::<usize>())
            && h < self.nodes.len()
            && self.nodes[h].edit(h, r)
        {
            self.last = None;
        }
    }

    fn readout(&self) -> String {
        let Some(last) = &self.last else {
            return format!(
                "No run since the last change: the nodes are {}, and the shell task has {}; press Run the playbook.",
                if self.runs == 0 && self.fresh {
                    "empty"
                } else {
                    "as they are drawn"
                },
                if self.creates {
                    "creates"
                } else {
                    "no creates"
                }
            );
        };
        let recaps: Vec<String> = last
            .iter()
            .enumerate()
            .map(|(h, r)| format!("{} ok={} changed={}", HOSTS[h], r.ok(), r.changed()))
            .collect();
        let ran: Vec<String> = last
            .iter()
            .enumerate()
            .filter(|(_, r)| r.handler == Some(Res::Changed))
            .map(|(h, r)| {
                format!(
                    "on {} ({} notified it)",
                    HOSTS[h],
                    match r.notified {
                        1 => "1 task".to_owned(),
                        n => format!("{n} tasks"),
                    }
                )
            })
            .collect();
        let handler = if ran.is_empty() {
            "the handler was not notified".to_owned()
        } else {
            format!("the handler ran once {}", ran.join(" and "))
        };
        format!("Run {}: {}; {handler}.", self.runs, recaps.join(", "))
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "zero" => flag(want, self.all_zero()),
            "once" => flag(want, self.three_notified().is_some()),
            "creates" => flag(want, self.creates),
            "runs" => want.parse::<u32>().ok() == Some(self.runs),
            _ => false,
        })
    }
}

// The same playbook in check mode.

/// Three laptops after an incident: `laptoptwo`'s node.conf edited by
/// hand, `laptopthree`'s limits line deleted.
fn drifted() -> Vec<Node> {
    let mut nodes: Vec<Node> = (0..HOSTS.len()).map(Node::converged).collect();
    nodes[1].edit(1, 1);
    nodes[2].edit(2, 2);
    nodes
}

/// The hand edit the check question looks for: what is on `laptoptwo`.
const HAND_LINE: &str = "-CPUs=4";

/// The playbook run with `--check`, and with `--diff` if asked.
#[derive(Clone, Debug)]
pub struct Check {
    nodes: Vec<Node>,
    show: usize,
    diff: bool,
    /// The reports of the last check, and whether it ran with `--diff`.
    report: Option<(Vec<Report>, bool)>,
    applied: bool,
    accused: Option<(usize, String)>,
}

impl Check {
    /// `host` (0 to 2: the host shown; 0), `diff` (off).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            nodes: drifted(),
            show: spec.whole("host", 0).clamp(0, 2) as usize,
            diff: spec.flag("diff"),
            report: None,
            applied: false,
            accused: None,
        }
    }

    fn check(&mut self) {
        let reports = self
            .nodes
            .iter_mut()
            .enumerate()
            .map(|(h, n)| converge(n, h, true, true))
            .collect();
        self.report = Some((reports, self.diff));
        self.accused = None;
    }

    /// The diff lines shown for the host on screen.
    fn shown_diff(&self) -> &[String] {
        match &self.report {
            Some((reports, true)) => reports[self.show].diff.as_slice(),
            _ => &[],
        }
    }

    fn found(&self) -> bool {
        self.accused
            .as_ref()
            .is_some_and(|(h, line)| *h == 1 && line == HAND_LINE)
    }

    fn verdict(&self) -> Option<&'static str> {
        let (_, line) = self.accused.as_ref()?;
        Some(if self.found() {
            "found: CPUs=4 is on laptoptwo now, typed by hand"
        } else if line.starts_with('+') {
            "a + line is what the playbook would write, not what is there"
        } else if line.starts_with(' ') {
            "that line is the same on the node and in the playbook"
        } else {
            "that is not the hand edit to node.conf"
        })
    }
}

impl Figure for Check {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let with_diff = self.report.as_ref().map_or(self.diff, |(_, d)| *d);
        svg.text(
            (8.0, 14.0),
            "lf-small lf-mono",
            &format!(
                "$ ansible-playbook site.yml --check{}",
                if with_diff { " --diff" } else { "" }
            ),
        );
        let Some((reports, _)) = &self.report else {
            let lines: &[&str] = if self.applied {
                &[
                    "Ran for real: every file now matches the playbook.",
                    "A new check finds nothing; the hand edit is gone.",
                ]
            } else {
                &["Press Run with --check: it compares and changes nothing."]
            };
            for (k, line) in lines.iter().enumerate() {
                svg.text((8.0, 40.0 + 16.0 * k as f64), "lf-small lf-muted", line);
            }
            return svg.done();
        };
        for (h, report) in reports.iter().enumerate() {
            svg.text(
                (8.0, 34.0 + 14.0 * h as f64),
                if report.changed() > 0 {
                    "lf-small lf-mono lf-warn"
                } else {
                    "lf-small lf-mono"
                },
                &format!("{:<11} {}", HOSTS[h], report.recap()),
            );
        }
        let report = &reports[self.show];
        svg.text(
            (8.0, 84.0),
            "lf-small lf-bold",
            &format!("{}, task by task:", HOSTS[self.show]),
        );
        for (t, res) in report.tasks.iter().enumerate() {
            svg.text(
                (8.0, 99.0 + 14.0 * t as f64),
                "lf-small lf-mono",
                &format!("{:<13}{}", TASKS[t], res.word()),
            );
        }
        svg.text(
            (8.0, 99.0 + 14.0 * 5.0),
            "lf-small lf-mono",
            &format!(
                "{:<13}{}",
                "handler",
                report.handler.map_or("not notified", Res::word)
            ),
        );
        let diff = self.shown_diff();
        if !with_diff {
            svg.text(
                (8.0, 190.0),
                "lf-small lf-muted",
                "No --diff: the report says what, not which line.",
            );
        } else if diff.is_empty() {
            svg.text(
                (8.0, 190.0),
                "lf-small lf-muted",
                "No differences on this host.",
            );
        }
        for (k, line) in diff.iter().enumerate() {
            let y = 190.0 + 16.0 * k as f64;
            if body(line) {
                let chosen = self
                    .accused
                    .as_ref()
                    .is_some_and(|(h, l)| *h == self.show && l == line);
                svg.hit(
                    &format!("line:{k}"),
                    &format!("Mark the diff line {line}"),
                    |s| {
                        s.rect(
                            (6.0, y - 11.0, 388.0, 15.0),
                            2.0,
                            if chosen {
                                "lf-clear lf-chosen"
                            } else {
                                "lf-clear"
                            },
                        );
                        s.text((10.0, y), "lf-small lf-mono", line);
                    },
                );
            } else {
                svg.text((10.0, y), "lf-small lf-mono lf-muted", line);
            }
        }
        if let Some(v) = self.verdict() {
            svg.text(
                (8.0, 322.0),
                if self.found() {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                v,
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("host", "Show", &HOSTS, self.show),
            toggle("diff", "--diff", self.diff),
            button("check", "Run with --check", true),
            button(
                "apply",
                if self.applied {
                    "Start again"
                } else {
                    "Run for real"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("host") {
            self.show = o.min(HOSTS.len() - 1);
        }
        match action.pressed() {
            Some("diff") => self.diff = !self.diff,
            Some("check") => self.check(),
            Some("apply") => {
                if self.applied {
                    self.nodes = drifted();
                    self.applied = false;
                } else {
                    for (h, n) in self.nodes.iter_mut().enumerate() {
                        converge(n, h, true, false);
                    }
                    self.applied = true;
                }
                self.report = None;
                self.accused = None;
            }
            _ => {}
        }
        if let Some(k) = action.hit("line:").and_then(|k| k.parse::<usize>().ok())
            && let Some(line) = self.shown_diff().get(k).cloned()
            && body(&line)
        {
            self.accused = Some((self.show, line));
        }
    }

    fn readout(&self) -> String {
        let Some((reports, with_diff)) = &self.report else {
            return if self.applied {
                "The playbook ran for real and corrected laptoptwo's node.conf and laptopthree's limits line; a new check would find nothing, so the evidence of the hand edit is gone.".to_owned()
            } else {
                "Nothing run yet: Run with --check compares the three laptops with the playbook and changes nothing.".to_owned()
            };
        };
        let changed: Vec<String> = reports
            .iter()
            .enumerate()
            .map(|(h, r)| format!("{} changed={}", HOSTS[h], r.changed()))
            .collect();
        let shown = if *with_diff {
            format!(
                "{} diff lines are shown for {}",
                self.shown_diff().len(),
                HOSTS[self.show]
            )
        } else {
            "without --diff no lines are shown".to_owned()
        };
        let verdict = self
            .verdict()
            .map(|v| format!("; the line you marked: {v}"))
            .unwrap_or_default();
        format!(
            "The check reports {} and changes nothing; {shown}{verdict}.",
            changed.join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "found" => flag(want, self.found()),
            "checked" => flag(want, self.report.is_some()),
            "applied" => flag(want, self.applied),
            _ => false,
        })
    }
}

// A change rolled over the site in batches.

const NODES: u32 = 1000;
/// The model's time for the change on one node.
const TASK_SECS: u64 = 60;
const FORKS: [u32; 3] = [5, 20, 50];

/// The good change fails on one node in 200, for reasons of its own.
fn good_fails(i: u32) -> bool {
    i % 200 == 150
}

/// The bad change fails on 3 nodes in every 10: the last three of each
/// group of ten, the model's newer hardware.
fn bad_fails(i: u32) -> bool {
    i % 10 >= 7
}

/// Whether a batch of `size` hosts of which `failed` failed ends the play:
/// "if (len(self._tqm._failed_hosts) / iterator.batch_size) > percentage"
/// in `linear.py`, with the failures counted per batch (the task queue
/// manager clears them before each), or the whole batch failed
/// (`playbook_executor.py`). 100 behaves as if it were not set.
fn stops(failed: u32, size: u32, pct: u32) -> bool {
    u64::from(failed) * 100 > u64::from(pct) * u64::from(size) || (size > 0 && failed == size)
}

/// The batch sizes of `serial: n` over [`NODES`] hosts: "the final pass
/// contains the remainder".
fn batches(serial: u32) -> Vec<u32> {
    let mut out = Vec::new();
    let mut left = NODES;
    while left > 0 {
        let size = serial.clamp(1, left);
        out.push(size);
        left -= size;
    }
    out
}

/// Seconds for one task over all [`NODES`] hosts in batches of `serial`:
/// in each batch `min(forks, batch)` workers, so rounds of `forks` hosts
/// each taking [`TASK_SECS`] (the model's reading of the linear strategy).
fn run_secs(serial: u32, forks: u32) -> u64 {
    batches(serial)
        .iter()
        .map(|b| u64::from(b.div_ceil(forks)) * TASK_SECS)
        .sum()
}

/// How a rolled change ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RollRun {
    /// Hosts the change was run on.
    reached: u32,
    failed: u32,
    stopped: bool,
    batches: u32,
    secs: u64,
}

fn roll(serial: u32, pct: u32, forks: u32, fails: fn(u32) -> bool) -> RollRun {
    let mut run = RollRun {
        reached: 0,
        failed: 0,
        stopped: false,
        batches: 0,
        secs: 0,
    };
    for size in batches(serial) {
        let first = run.reached;
        let failed = (first..first + size).filter(|i| fails(*i)).count();
        let failed = u32::try_from(failed).unwrap_or(u32::MAX);
        run.reached += size;
        run.failed += failed;
        run.batches += 1;
        run.secs += u64::from(size.div_ceil(forks)) * TASK_SECS;
        if stops(failed, size, pct) {
            run.stopped = true;
            break;
        }
    }
    run
}

/// The goal: the bad change stopped with at most 1% of the nodes broken,
/// and the good change not stopped.
fn safe(serial: u32, pct: u32) -> bool {
    roll(serial, pct, 5, bad_fails).failed <= NODES / 100
        && !roll(serial, pct, 5, good_fails).stopped
}

/// The `max_fail_percentage` values at which `serial` is safe, as a range
/// (they form one in this model; a test checks it).
fn safe_pcts(serial: u32) -> Option<(u32, u32)> {
    let ok: Vec<u32> = (0..=100).filter(|p| safe(serial, *p)).collect();
    Some((*ok.first()?, *ok.last()?))
}

/// One change's part of the roll drawing: its title, which nodes it fails
/// on, how it ended, and that in words.
type Block = (&'static str, fn(u32) -> bool, RollRun, String);

/// A change rolled over the site.
#[derive(Clone, Debug)]
pub struct Roll {
    serial: u32,
    pct: u32,
    forks: usize,
}

impl Roll {
    /// `serial` (1 to 100; 100), `pct` (0 to 100; 100, as if unset),
    /// `forks` (5, 20 or 50; 5).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn new(spec: &FigureSpec) -> Self {
        let forks = spec.whole("forks", 5);
        Self {
            serial: spec.whole("serial", 100).clamp(1, 100) as u32,
            pct: spec.whole("pct", 100).clamp(0, 100) as u32,
            forks: FORKS
                .iter()
                .position(|f| i64::from(*f) == forks)
                .unwrap_or(0),
        }
    }

    fn good(&self) -> RollRun {
        roll(self.serial, self.pct, FORKS[self.forks], good_fails)
    }

    fn bad(&self) -> RollRun {
        roll(self.serial, self.pct, FORKS[self.forks], bad_fails)
    }

    fn good_words(&self) -> String {
        let run = self.good();
        if run.stopped {
            format!(
                "stops after {} nodes, at batch {}",
                num(u64::from(run.reached)),
                run.batches
            )
        } else {
            format!(
                "reaches all 1 000 nodes in {} ({} failed and left out)",
                mins(run.secs),
                run.failed
            )
        }
    }

    fn bad_words(&self) -> String {
        let run = self.bad();
        if run.stopped {
            format!(
                "stops after {} nodes with {} broken",
                num(u64::from(run.reached)),
                run.failed
            )
        } else {
            format!("is never stopped and breaks {} of 1 000 nodes", run.failed)
        }
    }
}

impl Figure for Roll {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let blocks: [Block; 2] = [
            (
                "Good change: fails on 1 node in 200",
                good_fails,
                self.good(),
                format!("It {}", self.good_words()),
            ),
            (
                "Bad change: fails on 3 nodes in 10",
                bad_fails,
                self.bad(),
                format!("It {}", self.bad_words()),
            ),
        ];
        let sizes = batches(self.serial);
        for (k, (title, fails, run, words)) in blocks.iter().enumerate() {
            let y0 = 6.0 + 132.0 * k as f64;
            svg.text((8.0, y0 + 10.0), "lf-small lf-bold", title);
            let ok = if k == 0 {
                !run.stopped
            } else {
                run.stopped && run.failed <= NODES / 100
            };
            svg.text(
                (8.0, y0 + 25.0),
                if ok {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
                words,
            );
            let cell = 376.0 / 40.0;
            for i in 0..40u32 {
                let class = if i >= run.reached {
                    "lf-box"
                } else if fails(i) {
                    "lf-fill-bad"
                } else {
                    "lf-fill-good"
                };
                svg.rect(
                    (8.0 + cell * f64::from(i), y0 + 34.0, cell - 1.0, 14.0),
                    1.0,
                    class,
                );
            }
            let mut edge = 0;
            for size in &sizes {
                edge += size;
                if edge >= 40 {
                    break;
                }
                let x = 8.0 + cell * f64::from(edge) - 0.5;
                svg.line((x, y0 + 31.0), (x, y0 + 51.0), "lf-accent-line");
            }
            svg.text(
                (8.0, y0 + 63.0),
                "lf-small lf-muted",
                "The first 40 nodes; accent lines are batch edges.",
            );
            let (bx, bw) = (8.0, 376.0);
            svg.rect((bx, y0 + 71.0, bw, 14.0), 2.0, "lf-box");
            svg.rect(
                (bx, y0 + 71.0, bw * f64::from(run.reached) / 1000.0, 14.0),
                2.0,
                "lf-fill-good",
            );
            for i in (0..run.reached).filter(|i| fails(*i)) {
                let x = bx + bw * (f64::from(i) + 0.5) / 1000.0;
                svg.line((x, y0 + 71.0), (x, y0 + 85.0), "lf-bad-line");
            }
            svg.text(
                (8.0, y0 + 99.0),
                "lf-small lf-muted",
                "All 1 000 nodes: filled, run; marks, failed.",
            );
        }
        let pct = if self.pct == 100 {
            "100 (as if unset)".to_owned()
        } else {
            self.pct.to_string()
        };
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "serial: {}, max_fail_percentage: {pct}, forks: {}",
                self.serial, FORKS[self.forks]
            ),
        );
        let ok = safe(self.serial, self.pct);
        svg.text(
            (8.0, 290.0),
            if ok {
                "lf-small lf-good"
            } else {
                "lf-small lf-muted"
            },
            if ok {
                "Both: the bad change stopped at 1%, the good one done."
            } else {
                "Not yet: bad change over 1% broken, or good change stopped."
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "serial",
                "serial",
                (1.0, 100.0, 1.0),
                f64::from(self.serial),
                match self.serial {
                    1 => "1 host a batch".to_owned(),
                    n => format!("{n} hosts a batch"),
                },
            ),
            slider(
                "pct",
                "max_fail_percentage",
                (0.0, 100.0, 1.0),
                f64::from(self.pct),
                if self.pct == 100 {
                    "100 % (as if unset)".to_owned()
                } else {
                    format!("{} %", self.pct)
                },
            ),
            pick("forks", "forks", &["5", "20", "50"], self.forks),
        ]
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("serial")
            && v.is_finite()
        {
            self.serial = v.round().clamp(1.0, 100.0) as u32;
        }
        if let Some(v) = action.set("pct")
            && v.is_finite()
        {
            self.pct = v.round().clamp(0.0, 100.0) as u32;
        }
        if let Some(o) = action.picked("forks") {
            self.forks = o.min(FORKS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "With serial {} and max_fail_percentage {}, the good change {}, and the bad change {}.",
            self.serial,
            self.pct,
            self.good_words(),
            self.bad_words()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "safe" => flag(want, safe(self.serial, self.pct)),
            "serial" => want.parse::<u32>().ok() == Some(self.serial),
            "pct" => want.parse::<u32>().ok() == Some(self.pct),
            "forks" => want.parse::<u32>().ok() == Some(FORKS[self.forks]),
            _ => false,
        })
    }
}

// The lesson.

/// Tasks changed for one host on a second run of the text's playbook,
/// straight after the first, with no `creates`.
fn second_run_changed() -> usize {
    let mut node = Node::empty();
    converge(&mut node, 0, false, false);
    converge(&mut node, 0, false, false).changed()
}

#[allow(clippy::too_many_lines)]
fn config() -> Lesson {
    let left = jobs_gib(256.0, 6.0, 20.0);
    let second = second_run_changed();
    let f8 = run_secs(8, 5);
    let f_all = run_secs(NODES, 5);
    let f10 = run_secs(10, 5);
    let f7 = run_secs(7, 5);
    let (s10_lo, s10_hi) = safe_pcts(10).unwrap_or_default();
    let (s5_lo, s5_hi) = safe_pcts(5).unwrap_or_default();
    let (s20_lo, s20_hi) = safe_pcts(20).unwrap_or_default();
    let at30 = roll(10, 30, 5, bad_fails);
    let big = roll(40, 20, 5, bad_fails);
    let one = roll(1, 100, 5, good_fails);
    Lesson::new("operations", "config", "Images and configuration as code", 30)
        .summary("Keep a fleet of nodes identical: say what belongs in a stateless image and what in an overlay or a playbook, compute the memory an in-memory image takes, write idempotent Ansible tasks and read a recap, find a hand edit with check mode and a diff, and roll a change over a thousand nodes in batches that stop before they break more than one in a hundred.")
        .text(
            r"
*Booting over the network* ended with a node that fetches its operating system at every boot. This lesson is about what that image holds, and about keeping a fleet of running machines the same.

Left alone, a cluster drifts. After a year no two nodes are alike: a library updated by hand on three nodes to rescue one user's job, a file edited on another during a night's incident and never written down. *Slurm from the inside* insisted that `slurm.conf` be identical on every host (or fetched from the controller, in configless mode); the same holds, less loudly, for everything else on a node, and a job that ran yesterday fails today on the neighbouring node with the same script.

Two answers, which sites use together:

- **the stateless image**: every node boots one read-only image into memory, so a reboot puts each node back exactly as built;
- **configuration management**: the wanted state written down as code and applied, again and again, to running machines, so that a difference is found and undone.

Both rest on one habit: the description is the truth, not the machine. You know the idea from Databricks, where, by its documentation, an init script is a shell script that runs during startup of each cluster node: a node is set up by its runtime and its scripts at every start, not by what someone typed on it last week.
",
        )
        .text(
            r#"
**The image, Warewulf's way.** Warewulf v4.7.2, the provisioner of the last lesson, keeps images on its server. After the examples of its v4.7.x documentation (**not run**: nothing of Warewulf runs on these machines):

```
wwctl image import docker://ghcr.io/warewulf/warewulf-rockylinux:8 rockylinux-8
wwctl image exec rockylinux-8 -- /usr/bin/dnf -y install apptainer
wwctl image build rockylinux-8
wwctl profile set default --image=rockylinux-8
wwctl node set n1 --profile="default,net,image"
```

`import` "will pull and import an image into Warewulf from SOURCE", here a container image from a registry (most Docker Hub images "are not “bootable”": no kernel, no init). The imported image "remains mutable, and can be modified on the Warewulf server": `exec` runs a command inside it. `build` "(Re)build a bootable image", a compressed file under `/var/lib/warewulf/provision/images/`. A **profile** groups settings for many nodes; a node may have several, and "the right-most profile in the node’s profile list takes precedence". The documented default profile reads `Root initramfs`, `SystemOverlay wwinit,wwclient,fstab,hostname,ssh.host_keys,…` and `RuntimeOverlay hosts,ssh.authorized_keys`.

**Overlays** are the per-node part: directories of files laid over the image, in which a file ending in `.ww` is a template, "rendered and built per-node". A **system overlay** applies "only during boot, along with the node image"; a **runtime overlay** also applies "periodically while the system is running": the client on the node, `wwclient`, fetches it every `update interval` seconds, 60 in the documented `warewulf.conf`. So, in the provisioning page's words, "Every reboot makes it exactly the same as its neighbors."

`Root initramfs` has a price. The kernel unpacks its initial root file system into **rootfs**, "a special instance of ramfs (or tmpfs, if that's enabled)", and "With ramfs, there is no backing store" (Linux v7.0, `ramfs-rootfs-initramfs.rst`). So the whole unpacked image sits in RAM for as long as the node runs, and so does everything written to it, `/tmp` and the logs included, unless a disk is mounted there. Warewulf's own disks page says it plainly: "Warewulf images run entirely in memory." With the default single-stage boot the root is `initramfs`, a ramfs whose pages are "pinned in memory: the kernel will never swap them out"; a two-stage dracut boot uses `tmpfs`, which could swap only to a local disk, and a diskless node has none.
"#,
        )
        .figure(
            fig("iac-image"),
            "One node of the course's second example (1 000 GPU nodes, the model's site), booted from a Warewulf image with `Root initramfs`, as a model. The bar is its memory: the unpacked image, 2 GiB for the kernel, daemons and overlays (the model's figure), what jobs have written to `/tmp`, and what is left for jobs; on a diskless node all of it is RAM. Press a change to see where it lives, what must be rebuilt and how many nodes must reboot before it takes effect, by Warewulf's documented rules: the image and system overlays are applied at boot, runtime overlays every 60 s, and the whole site shares one profile.",
        )
        .goal(
            "reboot",
            "Find a change that cannot take effect until every one of the site's 1 000 nodes has rebooted.",
            fig("iac-image"),
            "reboots=1000",
            "Two of the five do: a library added to the image, and a new time server written into a system overlay of the profile that every node shares. The image is what each node unpacked at boot, and a system overlay is applied \"only during boot, along with the node image\", so a running node sees neither change until it boots again.
\nThe administrator's SSH key rides the runtime overlay `ssh.authorized_keys`, which `wwclient` fetches every 60 s: no reboot. A new address for one node reboots that node only. The hand edit reboots nobody, which is what makes it tempting during an incident, and it is undone at the node's next boot without a trace: on a stateless node that is the cure for drift, and the reason the edit must also be written where it lives. A file that changes often belongs in a runtime overlay (a daemon that reads it must still be told to read it again), and image changes are gathered into one planned rolling reboot.",
        )
        .hint("Which of Warewulf's parts are applied only while a node boots?")
        .about(
            "ramleft",
            "A site node has 256 GiB of memory and boots a 6 GiB image (unpacked) into RAM; the kernel, daemons and overlays take 2 GiB, as in the figure. A job on it writes 20 GiB of intermediate files to `/tmp`. How many GiB are left for the job's processes?",
            left,
            0.0,
            "GiB",
            &format!(
                "{}: 256 − 6 − 2 − 20, which is {:.1}% of the node. On a diskless node `/tmp` is part of the root file system in memory, so the job's files there take the same RAM as its arrays.
\nThe tempting {} forgets `/tmp`: on a node with a disk those files would cost disk, not memory. Spark's `spark.local.dir`, its \"scratch\" space \"including map output files\", defaults to `/tmp` (Spark 4.3.0's configuration page), so a PySpark job left at that default would spill its shuffle files into RAM on such a node, which is why stateless sites give jobs a local disk or a parallel file system for scratch.",
                gib(left),
                left / 256.0 * 100.0,
                gib(jobs_gib(256.0, 6.0, 0.0))
            ),
        )
        .with(fig("iac-image").set("mem", 256).set("image", 6))
        .hint("Everything on the node's root file system is in RAM: the image, and what is written to it.")
        .text(
            r#"
**What an image costs.** Memory, first: every GiB of image is a GiB no job can have, on every node. Then a reboot for each change to the image or a system overlay, so image changes are batched into a planned rolling reboot (*Upgrades without stopping the cluster*). And whatever the node writes is lost at its next boot, its logs included: they must leave the node as they are written, the subject of the next lesson. Against that, a node that misbehaves is repaired by a reboot, and a new node is a new entry in `nodes.conf`.

**What belongs where.** The image carries what changes rarely and must be the same everywhere: the kernel and its modules, the GPU driver, the libraries (CUDA, MPI), Slurm's programs. A kernel module is built for one kernel, so the GPU driver travels with its kernel. On `laptopone` (read on 10 December 2026) there is no DKMS, the framework that (as I remember it; not checked here) rebuilds such a module for each new kernel; Ubuntu ships the driver's modules prebuilt instead, one package per installed kernel:

```
$ dpkg -l | grep -E "nvidia-dkms|linux-modules-nvidia" | awk "{print \$1, \$2, \$3}"
rc linux-modules-nvidia-595-open-6.8.0-139-generic 6.8.0-139.139+1
ii linux-modules-nvidia-595-open-6.8.0-155-generic 6.8.0-155.155
ii linux-modules-nvidia-595-open-7.0.0-48-generic 7.0.0-48.48
ii linux-modules-nvidia-595-open-generic 7.0.0-48.48
rc nvidia-dkms-595-open 595.91.07-0ubuntu0.24.04.1
```

`ii` is installed, `rc` removed with its configuration kept: a module package for each kernel, 6.8 and 7.0, and the DKMS package gone. Either way the module matches one kernel exactly, so in an image the two are installed together, and a new kernel is a new image.

Identity and site settings go in overlays or a playbook: host name, addresses, host keys (Warewulf's `ssh.host_keys` system overlay, which by default gives every node the same set, one for the whole cluster), the time server, `slurm.conf`. Secrets never go in the image: it is one file served to every node that boots, and a key in it is in every copy.
"#,
        )
        .multi(
            "where",
            "Which of these belong in the image itself?",
            &[
                "The kernel and the GPU driver's kernel module",
                "The CUDA and MPI libraries",
                "Each node's host name and address",
                "The MUNGE key",
                "The address of the site's time server",
                "An administrator's SSH public key",
            ],
            &[0, 1],
            "The kernel with its modules and the libraries: they must be the same on every node, change rarely, and a module must match its kernel exactly, so they are built together into the image.
\nA host name and an address differ per node: Warewulf renders them into each node's system overlays from its own entry. The time server is a site setting that may change: an overlay or a playbook. An administrator's key is what the default runtime overlay `ssh.authorized_keys` is for, so it changes without a reboot. The MUNGE key is a secret every node needs, and the tempting place for it is the image, which every node has anyway; but the image is one file served to anything that boots from the server, so a secret in it is as public as the image. It is delivered to each node separately, never baked in.",
        )
        .hint("Two are the same on every node and change rarely; the rest differ per node, change often, or are secret.")
        .text(
            r#"
**Configuration management with Ansible** (ansible-core 2.22.1). A **control node** connects over SSH to the machines of an **inventory**, a file that names hosts and puts them in **groups**. A **playbook** is a list of **plays**; a play maps a group to a list of **tasks**; each task calls one **module** with arguments, and the module, run on the host, compares what is with what you asked for. **Facts** are "things that are discovered about remote nodes", gathered at the start of each play (`gathering` is `implicit` by default). `become: true` runs tasks as another user, `root` through `sudo` by default (`config/base.yml`). **Handlers** are tasks that "only run when notified"; **templates** are files written through Jinja2 with each host's variables and facts; a **role** packs tasks, handlers, templates, files and defaults into a directory tree that plays reuse.

For the three laptops, written from the module pages (**not run**: the run below manages no packages and no services):

```
# inventory.ini
[compute]
laptopone
laptoptwo
laptopthree

[gpu]
laptopone
laptoptwo
```

```
- name: One clock for the cluster
  hosts: compute
  become: true
  tasks:
    - name: chrony installed
      ansible.builtin.package:
        name: chrony
        state: present
    - name: chrony.conf from the site's template
      ansible.builtin.template:
        src: chrony.conf.j2
        dest: /etc/chrony/chrony.conf
        mode: "0644"
      notify: Restart chrony
    - name: chrony running, and started at boot
      ansible.builtin.systemd_service:
        name: chrony
        state: started
        enabled: true
  handlers:
    - name: Restart chrony
      ansible.builtin.systemd_service:
        name: chrony
        state: restarted
```

The clock is not an idle example: MUNGE, *Slurm from the inside* quoted, "does require clocks to be synchronized throughout the cluster".
"#,
        )
        .text(
            r#"
**A real run.** Ansible was installed on `laptopthree` from Ubuntu 26.04's own package, which is ansible-core **2.20.1**, not the 2.22.1 this lesson is written against (`ansible [core 2.20.1]`; `ansible-config dump` printed `DEFAULT_FORKS(default) = 5` and `DEFAULT_STRATEGY(default) = linear`). `laptopthree` cannot open SSH to the other two without a new key, and none was made, so the inventory named three hosts, `n1`, `n2` and `n3`, all with `ansible_connection=local`, each converging its own folder on `laptopthree` (10 December 2026). The playbook, `site.yml`, touches only files under that folder; its handler stands in for restarting a daemon by adding a line to a log (blank lines between tasks left out):

```
- name: Keep the nodes alike
  hosts: nodes
  vars:
    root: "{{ playbook_dir }}/{{ inventory_hostname }}"
  tasks:
    - name: Configuration directory
      ansible.builtin.file:
        path: "{{ root }}/etc"
        state: directory
        mode: "0755"
    - name: Node configuration from a template
      ansible.builtin.template:
        src: node.conf.j2
        dest: "{{ root }}/etc/node.conf"
        mode: "0644"
      notify: Restart the daemon
    - name: Memory lock limit
      ansible.builtin.lineinfile:
        path: "{{ root }}/etc/limits.conf"
        line: "* soft memlock unlimited"
        create: true
        mode: "0644"
      notify: Restart the daemon
    - name: Job prolog
      ansible.builtin.copy:
        src: prolog.sh
        dest: "{{ root }}/etc/prolog.sh"
        mode: "0755"
      notify: Restart the daemon
    - name: Stamp the node
      ansible.builtin.shell: date +%s > "{{ root }}/stamp"
  handlers:
    - name: Restart the daemon
      ansible.builtin.shell: echo restarted >> "{{ root }}/restarts.log"
```

The template, `node.conf.j2`, writes a comment line, `NodeName={{ inventory_hostname }}`, `CPUs={{ ansible_facts['processor_vcpus'] }}` and `SlurmctldHost=laptopthree`. The first run, on empty folders (its end):

```
$ ansible-playbook -i inventory.ini site.yml
...
TASK [Stamp the node] **********************************************************
changed: [n2]
changed: [n1]
changed: [n3]

RUNNING HANDLER [Restart the daemon] *******************************************
changed: [n1]
changed: [n2]
changed: [n3]

PLAY RECAP *********************************************************************
n1                         : ok=7    changed=6    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n2                         : ok=7    changed=6    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n3                         : ok=7    changed=6    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
```

Each task ran on all three hosts before the next began (the `linear` strategy), and each changed something. Three tasks notified the handler, and `wc -l` then counted 1 line in each `restarts.log`: it ran once per host, after the play's tasks (after each section where a play has `pre_tasks`, roles or `post_tasks`, and at `meta: flush_handlers`), as the handlers page says ("Notifying the same handler multiple times will result in executing the handler only once"). One exception: "If a task notifies a handler but another task fails later in the play, by default the handler does *not* run on that host", so the file is new and the daemon still runs the old one; `--force-handlers` (or `force_handlers: true`) runs them anyway. In the **recap**, `ok` counted 7, the facts, the five tasks and the handler, so it counts every task that succeeded, changed or not; `changed` counted the 6 that changed something.

What makes this work is **idempotence**, in Ansible's glossary: "An operation is idempotent if the result of performing it once is exactly the same as the result of performing it repeatedly without any intervening actions."
"#,
        )
        .number(
            "second",
            "Predict before the next step shows it. The same command runs again at once, with nothing changed in between. How many tasks will report `changed` for `n1`?",
            second as f64,
            "",
            &format!(
                "{second}: `Stamp the node`. The directory, the template, the limits line and the prolog already match, so their modules report `ok`; nothing notifies the handler, so it does not run at all. The `shell` task cannot know that its work was done: it runs `date +%s > stamp` again and reports `changed`, as it will on every run.
\n0 is the tempting answer if every task were idempotent, and 6 if Ansible simply did everything again. Ansible gives no such promise for a command: idempotence belongs to each module, and `shell` and `command` have none of their own."
            ),
        )
        .hint("Which of the five modules has no way to see that its work is already done?")
        .text(
            r#"
The second run, its last task and recap:

```
TASK [Stamp the node] **********************************************************
changed: [n1]
changed: [n3]
changed: [n2]

PLAY RECAP *********************************************************************
n1                         : ok=6    changed=1    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n2                         : ok=6    changed=1    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n3                         : ok=6    changed=1    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
```

`file`, `template`, `lineinfile` and `copy` look before they act: `copy`, which `template` also uses after rendering, transfers only `if local_checksum != dest_status['checksum']` (`plugins/action/copy.py` at v2.22.1). `command` and `shell` run what they are given, and `command.py` sets `r['changed'] = True` before running it, unless you tell it more: `creates` ("If a matching file already exists, this step will not be run"), `removes`, or `changed_when`, a condition on the result ("the task only reports a change when all conditions are met"). With `creates` (the playbook edited with `sed`, then printed):

```
    - name: Stamp the node
      ansible.builtin.shell:
        cmd: date +%s > "{{ root }}/stamp"
        creates: "{{ root }}/stamp"
```

the third run ended:

```
PLAY RECAP *********************************************************************
n1                         : ok=6    changed=0    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n2                         : ok=6    changed=0    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n3                         : ok=6    changed=0    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
```

A task that reports `changed` on every run is worse than noise: it hides the one run in which something did change, and a handler it notified would run every time.
"#,
        )
        .figure(
            fig("iac-drift"),
            "The playbook above as a model, run against the three laptops by name. Each holds the playbook's files, and the template writes its own `CPUs` from its facts (16, 8 and 8, their hardware threads). They start as one earlier run left them. Press a cell to edit a node by hand (halve `CPUs`, delete the limits line, add a line to the prolog, delete the stamp), then **Run the playbook**. Each module follows its documented rule: `file`, `template`, `lineinfile` and `copy` change only what differs; `shell` changes every time unless `creates` names a file that exists; the handler runs once, after the play's tasks, on each host where a task notified it (no task fails in the model). Under each cell, the last run's result; at the foot, the recap in short (the real one also counts `unreachable`, `rescued` and `ignored`).",
        )
        .goal(
            "zero",
            "Make one run of the playbook report `changed=0` on all three laptops.",
            fig("iac-drift"),
            "zero=1",
            "Switch on `creates` and run: every module now finds its work done, and the recap reads `ok=6 changed=0` on each host. Without `creates` the `shell` task keeps every recap at `changed=1` at least, however often you run.
\nIf you edited a node first, the first run repairs it and reports the change; the run after it reports 0. That second run is the test of a playbook: a run straight after a run must change nothing. A site that runs its playbook every night and still sees `changed` on every node has a non-idempotent task, and can no longer see real drift in its reports.",
        )
        .hint("One task changes something on every run, whatever the node holds. What tells it that its work is done?")
        .goal(
            "once",
            "Make the handler run once on one laptop although three of its tasks notified it in the same run.",
            fig("iac-drift"),
            "once=1",
            "Edit three things the notifying tasks manage on the same laptop (halve `CPUs`, delete the limits line, add a line to the prolog), then run. The template, `lineinfile` and `copy` each report `changed` and each notifies `Restart the daemon`; the handler runs once, after the last task (this play has only `tasks`, and none fails), and `restarts.log` gains one line, not three. \"Notifying the same handler multiple times will result in executing the handler only once\", and handlers run \"after all the tasks in a particular play have been completed\", \"in the order they are defined in the `handlers` section\", not in the order they were notified.
\nThat is what a handler is for: three changes to a daemon's files cost one restart. The real run did the same on `n3` (`ok=7 changed=4`, one new line in `restarts.log`). Deleting the stamp does not count: the `shell` task notifies nothing.",
        )
        .hint("Which tasks have notify: Restart the daemon? Make three of them change on one node.")
        .text(
            r#"
**Seeing drift without touching it.** `--check`: "In check mode, Ansible runs without making any changes on remote systems. Modules that support check mode report the changes they would have made." `--diff` shows how files would change; "Diff mode produces a large amount of output, so it is best used when checking a single host at a time." On `laptopthree`, after `sed -i 's/^CPUs=.*/CPUs=4/' n2/etc/node.conf`:

```
$ ansible-playbook -i inventory.ini site.yml --check --diff
...
TASK [Node configuration from a template] **************************************
ok: [n1]
ok: [n3]
--- before: /home/rafael/learn-infra/operations.config/n2/etc/node.conf
+++ after: /home/rafael/.ansible/tmp/ansible-local-277300aoeadtd/tmpky0j7dyl/node.conf.j2
@@ -1,4 +1,4 @@
 # managed by Ansible: edits here are overwritten
 NodeName=n2
-CPUs=4
+CPUs=8
 SlurmctldHost=laptopthree

changed: [n2]
...
RUNNING HANDLER [Restart the daemon] *******************************************
skipping: [n2]

PLAY RECAP *********************************************************************
n1                         : ok=6    changed=0    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n2                         : ok=6    changed=1    unreachable=0    failed=0    skipped=1    rescued=0    ignored=0   
n3                         : ok=6    changed=0    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
```

`before` is the file on the node, `after` the rendered template. `cat n2/etc/node.conf` still printed `CPUs=4`: nothing was changed. The handler was notified and skipped, because a `shell` task in check mode without `creates` or `removes` does not run (`command.py` returns `skipped`, a return value marked deprecated at v2.22.1, to be removed in 2.25). The `creates` task reported `ok`: it can check for its file. The real run that followed reported `n2 ... ok=7 changed=2` (the template and the handler) and `restarts.log` on `n2` grew to 2 lines.
"#,
        )
        .figure(
            fig("iac-check"),
            "The model's three laptops after an incident: some files were edited by hand, and one more edit was made to a file the playbook does not manage, which no check can see. **Run with --check** compares each laptop with the playbook and changes nothing; pick which laptop's tasks to show, as the documentation advises, and switch **--diff** on before the check to see lines. The template's diff is in the form `ansible-playbook` printed on `laptopthree` (the paths shortened); `lineinfile`'s headers end in ` (content)`, as its source writes them, and the rest of its diff is the model's, in the same form. Press a line of a diff to mark it. **Run for real** converges the laptops.",
        )
        .goal(
            "found",
            "Someone halved a laptop's `CPUs` by hand during the incident. From the check's report alone, mark the line that was typed by hand.",
            fig("iac-check"),
            "found=1",
            "Run with `--diff` on, show `laptoptwo`, and mark `-CPUs=4`. The recaps show two laptops with `changed=1`: `laptoptwo` (the template) and `laptopthree` (`lineinfile`, whose diff only adds `* soft memlock unlimited`: a line was deleted there, a different edit). In `laptoptwo`'s diff, `before` is the file on the node, so the `-` line is what is there now, typed by hand, and the `+` line, `CPUs=8`, is what the template wants from the facts.
\nThe `+` line is the tempting one, because it looks like the new thing; in a check it is the playbook's wish. And the order of work matters: **Run for real** first and the evidence is gone, since a check afterwards finds nothing. Check, keep the report, then converge. `laptopone` shows `changed=0` although it was edited too: a playbook sees only what it describes.",
        )
        .hint("Without --diff the report says what would change, not which line. And in a diff, which side is the node?")
        .text(
            r#"
**Push or pull, and drift as a number.** Ansible's default is **push**: the control node connects out, "the default mode of Ansible". `ansible-pull` turns it round: "Pull mode is provided for when you would rather have nodes check in every N minutes on a particular schedule"; each node, from a timer, clones a git repository and applies a playbook to itself (`ansible-pull -U <repository URL>`, with `-o`, `--only-if-changed`, to skip the run when nothing new was pulled). Other tools put a daemon on every node; Salt has both ways, a minion on each node and `salt-ssh`, to "Execute salt commands and states over ssh without installing a salt-minion". Either way, run the playbook on a schedule in check mode and count: the number of `changed` tasks per node is a measure of drift, 0 on a healthy cluster, and a metric to collect and alert on, as the next lesson shows.

**Secrets** stay out of the image and out of plain text: "Ansible vault provides a way to encrypt and manage sensitive data such as passwords", so an encrypted file can live in the same repository as the playbook.

**Everything in git.** Inventory, playbooks, templates and the image's definition live in one repository, so a change to 1 000 nodes is a pull request: reviewed, tested on a few nodes, merged, rolled out, and reverted the same way. **GitOps** is the schedulers course's control loop applied to configuration: the repository holds the wanted state, an agent compares it with the running state and converges the difference, again and again. A hand edit is then not just undone; it shows up as drift.
"#,
        )
        .text(
            r#"
**Rolling a change.** By default a play runs on every host of its pattern, each task on all of them before the next ("the linear strategy"), with at most `forks` hosts at once: 5 by default (`DEFAULT_FORKS` in `config/base.yml`, and `self._forks = forks or 5` in the task queue manager). `serial` splits the hosts into batches and runs the whole play on one batch before the next: "a number, a percentage, or a list of numbers" (a percentage is truncated, at least 1 host, `pct_to_int`), and "the final pass contains the remainder". It "changes the scope of the Ansible failures to the batch size". `max_fail_percentage` stops the play when too many of a batch fail; the strategy's test at v2.22.1 is

```
if (len(self._tqm._failed_hosts) / iterator.batch_size) > percentage:
```

with the failed hosts cleared before each batch, so a batch is judged by its own failures, and "The percentage set must be exceeded, not equaled." Apart from it, `playbook_executor.py` will "break out if the entire batch failed": it subtracts the failures of earlier batches, which the iterator carries forward, so this too is counted per batch. That is my reading of the source; the documentation does not describe the rule, so set `max_fail_percentage` rather than lean on it. On `laptopthree` (ansible-core 2.20.1: at v2.22.1 the `msg` reads "The command exited with a non-zero return code."), `roll.yml` (`serial: 2`, a check that `etc/node.conf` exists, then a new file) after deleting `n2`'s `node.conf`, with `-e pct=49`:

```
TASK [Check the node's configuration is there] *********************************
[ERROR]: Task failed: Module failed: non-zero return code
Origin: /home/rafael/learn-infra/operations.config/roll.yml:9:7

7     root: "{{ playbook_dir }}/{{ inventory_hostname }}"
8   tasks:
9     - name: Check the node's configuration is there
        ^ column 7

fatal: [n2]: FAILED! => {"changed": false, "cmd": ["test", "-f", "/home/rafael/learn-infra/operations.config/n2/etc/node.conf"], "delta": "0:00:00.011410", "end": "2026-12-10 02:15:51.870032", "msg": "non-zero return code", "rc": 1, "start": "2026-12-10 02:15:51.858622", "stderr": "", "stderr_lines": [], "stdout": "", "stdout_lines": []}
ok: [n1]

NO MORE HOSTS LEFT *************************************************************

NO MORE HOSTS LEFT *************************************************************

PLAY RECAP *********************************************************************
n1                         : ok=1    changed=0    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   
n2                         : ok=0    changed=0    unreachable=0    failed=1    skipped=0    rescued=0    ignored=0   
```

1 of 2 is 50%, more than 49: the play stopped, `n1` never got its second task and `n3` was never touched. With `-e pct=50`, 50% does not exceed 50: `n1` and then `n3` got the new file and only `n2` failed (`n1 ... ok=2 changed=1`, `n3 ... ok=2 changed=1`).
"#,
        )
        .number(
            "forks",
            "One task takes 60 s on each node, and nothing fails. It is rolled over 1 000 nodes with the default `forks` and `serial: 8`. How many minutes does it take, under the model of the next figure (each batch runs in rounds of at most `forks` hosts)?",
            (f8 / 60) as f64,
            "min",
            &format!(
                "{} min ({}). 1 000 / 8 = 125 batches; each batch of 8 runs on at most 5 hosts at a time, so in 2 rounds of 60 s: 125 × 2 × 60 s = {} s.
\nThe tempting {} min is 1 000 / 5 rounds of 60 s, right without `serial` or with a batch that is a multiple of 5 (`serial: 10` also takes {} min), but a batch of 8 leaves 2 of its 5 workers idle in its second round. `serial: 7` is worse still, {} min. Batch sizes and `forks` are chosen together. The glossary: \"The default is a very conservative five (5) forks,\" \"though if you have a lot of RAM, you can easily set this to a value like 50 for increased parallelism.\"",
                f8 / 60,
                mins(f8),
                num(f8),
                f_all / 60,
                f10 / 60,
                f7 / 60
            ),
        )
        .hint("Count batches, then rounds of 5 within each batch.")
        .figure(
            fig("iac-roll"),
            "A change to the site's 1 000 nodes rolled with `serial` and `max_fail_percentage` by the source's rules: batches in inventory order, the last holding the remainder; a batch stops the play when its failures exceed the percentage, or when all of it failed. Two changes are rolled with the same settings: a good one that fails on 1 node in 200 for reasons of its own, and a bad one that fails on 3 nodes in every 10 (the last three of each ten, the model's newer hardware). A failed node is broken; the rest are changed. Rates and the 60 s a node are the model's; time is counted in rounds of `forks` hosts.",
        )
        .goal(
            "safe",
            "Choose `serial` and `max_fail_percentage` so that the bad change is stopped with at most 10 nodes (1%) broken, and the good change still reaches all 1 000 nodes.",
            fig("iac-roll"),
            "safe=1",
            &format!(
                "Two conditions pull against each other. The good change must not stop: a batch holding one of its failures must not exceed the percentage, so `max_fail_percentage` ≥ 100 / `serial`, and `serial: 1` can never work, since a batch of one that fails has failed entirely (here the good change stops at node {} of 1 000). The bad change must stop early: its failure rate per batch, 3 in 10, must exceed the percentage in a batch that comes before 10 nodes are broken.
\nWith `serial: 10`, any percentage from {s10_lo} to {s10_hi} works; at 30 the bad change's 3 of 10 only equal it, nothing stops, and {} nodes break. With `serial: 5`, {s5_lo} to {s5_hi} (the first batch has no bad node, the second 3 of 5); with `serial: 20`, {s20_lo} to {s20_hi}. With `serial: 40` the first batch already holds {} bad nodes, too many whatever the percentage. Small batches judge on few nodes, large ones pay for the verdict in broken nodes.",
                one.reached,
                at30.failed,
                big.failed
            ),
        )
        .hint("First make the good change finish; then lower the percentage, or the batch, until the bad one stops in time.")
        .multi(
            "pct",
            "A play has `serial: 10`. You want it to stop when 3 hosts of a batch fail, but to go on when 2 fail. Which values of `max_fail_percentage` do that?",
            &["2", "20", "25", "29", "30", "33"],
            &[1, 2, 3],
            "Any value from 20 to 29. The rule is failed / batch size > percentage: 2 of 10 is 20%, which must not exceed the value, so it is at least 20; 3 of 10 is 30%, which must exceed it, so it is below 30.
\n30 is the tempting one, since 3 is 30% of 10, but \"The percentage set must be exceeded, not equaled\": at 30 three failures go on, as 1 of 2 went on at 50 on `laptopthree`. 33 lets 3 go on as well. 2 confuses a count with a percentage: at 2, a single failure (10%) stops the play.",
        )
        .hint("Write the test as failed × 100 > percentage × 10 and try 2 and 3 failures.")
        .text(
            "**What you can do now**

- Say what belongs in a stateless image, a system overlay, a runtime overlay or a playbook, and how many nodes each kind of change reboots.
- Compute the memory left for jobs on a node whose image and `/tmp` live in RAM.
- Write Ansible tasks with modules that are idempotent, and make `shell` and `command` idempotent with `creates`, `removes` or `changed_when`.
- Read a recap: what `ok`, `changed` and `skipped` count, and why a second run must change nothing.
- Find a hand edit with `--check --diff`, and read which side of the diff is the node.
- Roll a change with `serial`, `max_fail_percentage` and `forks`, and compute how long it takes and how much it can break.

Next: watching what the nodes do.",
        )
}

#[cfg(test)]
mod tests {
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
        let id = format!("operations.config.{key}");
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
            .filter_map(|s| match s {
                Step::Text { body } => Some(body.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = config();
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
        assert_eq!(figures, ["iac-image", "iac-drift", "iac-check", "iac-roll"]);
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: watching what the nodes do."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
    }

    #[test]
    fn the_text_has_no_em_dash_and_no_private_numbers() {
        let lesson = config();
        let all = format!(
            "{}\n{}",
            texts(&lesson),
            lesson
                .steps
                .iter()
                .filter_map(|s| match s {
                    Step::Question(q) => Some(format!("{} {} {}", q.prompt, q.explain, q.hint)),
                    Step::Figure { caption, .. } => Some(caption.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        );
        assert!(!all.contains('\u{2014}'));
        // No tailnet or home addresses of the laptops.
        for private in ["100.69.", "100.109.", "100.72.", "192.168.", "10.42."] {
            assert!(!all.contains(private), "{private}");
        }
    }

    #[test]
    fn the_model_gives_the_real_recaps() {
        // The first run on empty folders: ok=7 changed=6.
        let mut n = Node::empty();
        let first = converge(&mut n, 1, false, false);
        assert_eq!((first.ok(), first.changed(), first.skipped()), (7, 6, 0));
        assert_eq!(first.notified, 3);
        assert_eq!(n.restarts, 1);
        // The second: ok=6 changed=1.
        let second = converge(&mut n, 1, false, false);
        assert_eq!((second.ok(), second.changed()), (6, 1));
        assert_eq!(second.handler, None);
        assert_eq!(second_run_changed(), 1);
        // With creates: ok=6 changed=0.
        let third = converge(&mut n, 1, true, false);
        assert_eq!((third.ok(), third.changed()), (6, 0));
        // A hand edit, checked: ok=6 changed=1 skipped=1, nothing changed.
        assert!(n.edit(1, 1));
        let before = n.clone();
        let check = converge(&mut n, 1, true, true);
        assert_eq!((check.ok(), check.changed(), check.skipped()), (6, 1, 1));
        assert_eq!(n, before);
        let body: Vec<&str> = check
            .diff
            .iter()
            .map(String::as_str)
            .filter(|l| body(l))
            .collect();
        assert_eq!(
            body,
            [
                " # managed by Ansible: edits here are overwritten",
                " NodeName=laptoptwo",
                "-CPUs=4",
                "+CPUs=8",
                " SlurmctldHost=laptopthree",
            ]
        );
        assert_eq!(check.diff[2], "@@ -1,4 +1,4 @@");
        // The real run: ok=7 changed=2, the handler once more.
        let fix = converge(&mut n, 1, true, false);
        assert_eq!((fix.ok(), fix.changed()), (7, 2));
        assert_eq!(n.restarts, 2);
        // Three edits on one node: ok=7 changed=4, one restart.
        let mut m = Node::converged(2);
        assert!(m.edit(2, 1) && m.edit(2, 2) && m.edit(2, 3));
        let three = converge(&mut m, 2, true, false);
        assert_eq!((three.ok(), three.changed(), three.notified), (7, 4, 3));
        assert_eq!(m.restarts, 2);
        // The lesson quotes those recaps.
        let lesson = config();
        let text = texts(&lesson);
        for line in [
            "n1                         : ok=7    changed=6    unreachable=0    failed=0    skipped=0    rescued=0    ignored=0   ",
            "n2                         : ok=6    changed=1    unreachable=0    failed=0    skipped=1    rescued=0    ignored=0   ",
            "-CPUs=4\n+CPUs=8",
        ] {
            assert!(text.contains(line), "{line}");
        }
        assert_eq!(asked(&lesson, "second").0, 1.0);
    }

    #[test]
    fn the_image_figure_and_its_numbers() {
        assert_eq!(jobs_gib(256.0, 6.0, 20.0), 228.0);
        let lesson = config();
        assert_eq!(asked(&lesson, "ramleft").0, 228.0);
        let mut f = Image::new(&fig("iac-image").set("mem", 256).set("image", 6));
        assert!(f.readout().contains("leaves 248 GiB for jobs"));
        f.act(&Action::Set("tmp".to_owned(), 20.0));
        assert!(f.readout().contains("leaves 228 GiB for jobs, 89.1%"));
        assert!(f.reached("jobs90=0"));
        f.act(&Action::Set("image".to_owned(), 16.0));
        f.act(&Action::Set("tmp".to_owned(), 32.0));
        f.act(&choose("mem", 0));
        assert!(f.readout().contains("over its memory by 34 GiB"));
        assert!(f.draw().contains("cannot boot"));
    }

    #[test]
    fn only_the_image_and_a_system_overlay_reboot_every_node() {
        let lesson = config();
        let (mut f, g) = goal(&lesson, "reboot");
        assert!(!f.reached(&g));
        let mut found = Vec::new();
        for i in 0..CHANGES.len() {
            f.act(&hit(&format!("change:{i}")));
            if f.reached(&g) {
                found.push(i);
            }
            assert!(f.draw().contains("Lives in:"));
        }
        assert_eq!(found, [0, 1]);
        assert_eq!(CHANGES[2].reboots, 0);
        assert_eq!(CHANGES[3].reboots, 1);
        assert_eq!(CHANGES[4].reboots, 0);
        for c in CHANGES {
            for v in [c.lives, c.redo, c.when] {
                assert!(wrap(v, 30).len() <= 2, "{v}");
            }
        }
    }

    #[test]
    fn the_zero_goal_needs_creates() {
        let lesson = config();
        let (mut f, g) = goal(&lesson, "zero");
        for _ in 0..3 {
            f.act(&press("run"));
            assert!(!f.reached(&g), "the shell task changes every run");
        }
        assert!(f.readout().contains("laptopone ok=6 changed=1"));
        f.act(&press("creates"));
        f.act(&press("run"));
        assert!(f.reached(&g));
        // An edit, then the first run repairs it and the second is quiet.
        f.act(&hit("edit:0:4"));
        assert!(!f.reached(&g));
        f.act(&press("run"));
        assert!(!f.reached(&g));
        f.act(&press("run"));
        assert!(f.reached(&g));
    }

    #[test]
    fn the_handler_runs_once_for_three_notifications() {
        let lesson = config();
        let (mut f, g) = goal(&lesson, "once");
        // Two edits are not enough.
        f.act(&hit("edit:1:1"));
        f.act(&hit("edit:1:2"));
        f.act(&press("run"));
        assert!(!f.reached(&g));
        assert!(
            f.readout()
                .contains("the handler ran once on laptoptwo (2 tasks notified it)")
        );
        // The stamp notifies nothing.
        f.act(&hit("edit:1:1"));
        f.act(&hit("edit:1:2"));
        f.act(&hit("edit:1:4"));
        f.act(&press("run"));
        assert!(!f.reached(&g));
        f.act(&hit("edit:1:1"));
        f.act(&hit("edit:1:2"));
        f.act(&hit("edit:1:3"));
        f.act(&press("run"));
        assert!(f.reached(&g));
        assert!(f.readout().contains("(3 tasks notified it)"));
        assert!(f.draw().contains("ran once"));
        // A fresh start runs the first real run's recap.
        let mut fresh = Drift::new(&fig("iac-drift").set("fresh", 1));
        fresh.act(&press("run"));
        assert!(fresh.readout().contains("laptopthree ok=7 changed=6"));
        assert!(fresh.reached("once=1"));
    }

    #[test]
    fn the_hand_edit_is_found_only_on_the_minus_line() {
        let lesson = config();
        let (mut f, g) = goal(&lesson, "found");
        // Without --diff there are no lines to mark.
        f.act(&press("check"));
        assert!(!f.draw().contains("data-hit=\"line:"));
        f.act(&press("diff"));
        f.act(&press("check"));
        // laptopone: an edit outside the playbook, invisible.
        assert!(f.draw().contains("No differences on this host."));
        f.act(&choose("host", 1));
        let draw = f.draw();
        assert!(draw.contains("-CPUs=4") && draw.contains("+CPUs=8"));
        let k = |line: &str| {
            drifted_check(1)
                .iter()
                .position(|l| l == line)
                .expect("the line is in the diff")
        };
        f.act(&hit(&format!("line:{}", k("+CPUs=8"))));
        assert!(!f.reached(&g));
        assert!(f.readout().contains("what the playbook would write"));
        f.act(&hit(&format!("line:{}", k("@@ -1,4 +1,4 @@"))));
        assert!(!f.reached(&g), "a header is not a line to mark");
        f.act(&hit(&format!("line:{}", k("-CPUs=4"))));
        assert!(f.reached(&g));
        // laptopthree's change is the deleted limits line.
        let three = drifted_check(2);
        assert_eq!(
            three.last().map(String::as_str),
            Some("+* soft memlock unlimited")
        );
        // After a real run the evidence is gone.
        f.act(&press("apply"));
        assert!(!f.reached(&g));
        f.act(&press("check"));
        assert!(f.readout().contains("laptoptwo changed=0"));
        assert!(f.draw().contains("No differences"));
        f.act(&press("apply"));
        f.act(&press("check"));
        assert!(f.readout().contains("laptoptwo changed=1"));
    }

    fn drifted_check(host: usize) -> Vec<String> {
        let mut nodes = drifted();
        converge(&mut nodes[host], host, true, true).diff
    }

    #[test]
    fn the_roll_rules_follow_the_source() {
        // Exceeded, not equalled.
        assert!(stops(1, 2, 49));
        assert!(!stops(1, 2, 50));
        assert!(stops(1, 1, 100), "a whole batch failed");
        assert!(!stops(0, 4, 0));
        assert_eq!(batches(8).len(), 125);
        assert_eq!(batches(7).len(), 143);
        assert_eq!(*batches(7).last().unwrap_or(&0), 6);
        assert_eq!(run_secs(8, 5), 15_000);
        assert_eq!(run_secs(NODES, 5), 12_000);
        assert_eq!(run_secs(10, 5), 12_000);
        assert_eq!(run_secs(7, 5), 143 * 2 * 60);
        let lesson = config();
        assert_eq!(asked(&lesson, "forks").0, 250.0);
        // The pct question: 20, 25 and 29, by the same rule.
        let Asked::Multi { options, correct } = &question(&lesson, "pct").answer else {
            panic!("pct is a multi");
        };
        let right: Vec<usize> = options
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                let p: u32 = o.parse().expect("a number");
                stops(3, 10, p) && !stops(2, 10, p)
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(&right, correct);
    }

    #[test]
    fn the_safe_goal_and_its_explanation() {
        assert_eq!(safe_pcts(10), Some((10, 29)));
        assert_eq!(safe_pcts(5), Some((20, 59)));
        assert_eq!(safe_pcts(20), Some((5, 29)));
        assert_eq!(safe_pcts(1), None);
        assert_eq!(safe_pcts(40), None);
        assert_eq!(roll(40, 20, 5, bad_fails).failed, 12);
        let at30 = roll(10, 30, 5, bad_fails);
        assert!(!at30.stopped);
        assert_eq!(at30.failed, 300);
        let one = roll(1, 100, 5, good_fails);
        assert!(one.stopped);
        assert_eq!(one.reached, 151);
        // Every serial's safe percentages form one range.
        for s in 1..=100 {
            let ok: Vec<u32> = (0..=100).filter(|p| safe(s, *p)).collect();
            if let (Some(a), Some(b)) = (ok.first(), ok.last()) {
                assert_eq!(ok.len() as u32, b - a + 1, "serial {s}");
                // The good change needs pct >= 100 / serial.
                assert!(u64::from(*a) * u64::from(s) >= 100, "serial {s}");
            }
        }
        let lesson = config();
        let (mut f, g) = goal(&lesson, "safe");
        assert!(!f.reached(&g));
        assert!(f.readout().contains("breaks 300 of 1 000 nodes"));
        f.act(&Action::Set("serial".to_owned(), 10.0));
        f.act(&Action::Set("pct".to_owned(), 20.0));
        assert!(f.reached(&g));
        assert!(f.readout().contains("stops after 10 nodes with 3 broken"));
        assert!(
            f.readout()
                .contains("reaches all 1 000 nodes in 3 h 20 min")
        );
        f.act(&Action::Set("pct".to_owned(), 30.0));
        assert!(!f.reached(&g));
        f.act(&choose("forks", 2));
        f.act(&Action::Set("pct".to_owned(), 25.0));
        assert!(f.reached(&g));
        assert!(f.readout().contains("in 1 h 40 min"));
        assert!(f.draw().contains("Both: the bad change"));
    }

    #[test]
    fn every_figure_draws_within_its_box() {
        for id in ["iac-image", "iac-drift", "iac-check", "iac-roll"] {
            let f = figure(&fig(id)).expect("a figure");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id}");
            assert!(!f.readout().is_empty());
            assert!(f.controls().len() <= 4);
        }
        // The longest lines of the drawings stay inside the width.
        let mut d = Drift::new(&fig("iac-drift").set("fresh", 1));
        d.act(&press("run"));
        assert!(
            d.draw()
                .contains("laptopthree ok=7 changed=6 failed=0 skipped=0")
        );
        for r in 0..ROWS.len() {
            for h in 0..HOSTS.len() {
                let mut n = Node::converged(h);
                n.edit(h, r);
                assert!(state(&n, h, r).chars().count() <= 14, "{r}");
            }
        }
        let mut c = Check::new(&fig("iac-check").set("diff", 1));
        c.act(&press("check"));
        for h in 0..3 {
            c.act(&choose("host", h));
            for line in c.shown_diff() {
                assert!(line.chars().count() <= 52, "{line}");
            }
        }
    }
}
