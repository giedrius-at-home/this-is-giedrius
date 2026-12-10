//! Lesson 7: security on a shared machine.
//!
//! Its figures: a project directory whose bits and umask you set, with
//! four users trying six operations and the kernel's permission check
//! played step by step; a victim's job writing to a fixed name in a shared
//! directory while another user plants that name first, under each value
//! of the four `fs.protected_*` sysctls, with `mktemp` or a private `/tmp`;
//! an SSH user certificate signed, waited on and revoked against four
//! servers that trust its CA; and the 2020 intrusions as accounts at four
//! sites joined by keys, with passphrases and reuse to set.
//!
//! Sources, read on 10 December 2026: Linux v7.0's
//! `Documentation/admin-guide/sysctl/fs.rst`, `Documentation/filesystems/
//! proc.rst` (chapter 4), `Documentation/process/cve.rst` and `fs/namei.c`
//! (`acl_permission_check`, `may_follow_link`, `may_linkat`,
//! `may_create_in_sticky`, `__check_sticky`, `may_delete_dentry`,
//! `may_create_dentry`, `do_open`), and the commit that added `cve.rst`;
//! OpenSSH 10.2p1's `ssh-keygen.1`, `sshd_config.5` and `sshkey.c` at the
//! tag `V_10_2_P1`; Slurm 25.11.2's `pam_slurm_adopt.html`,
//! `namespace.html` and `authentication.html` (the archive at
//! `slurm.schedmd.com/archive/slurm-25.11.2/`); man7.org's `mkstemp(3)`
//! and `open(2)` (man-pages 6.19), `mktemp(1)` (GNU coreutils 9.11),
//! `pam_namespace(8)` and `namespace.conf(5)` (Linux-PAM), `setfacl(1)`
//! and `systemd.exec(5)`; Canonical's "Restricted unprivileged user
//! namespaces are coming to Ubuntu 23.10"; EGI CSIRT's "Attacks on
//! multiple HPC sites" (last update 2020-05-18); ARCHER's service status
//! page as the Internet Archive kept it on 15 May and 2 June 2020; and ARCHER2's
//! "Connecting to ARCHER2". Every command shown as run ran on the course's
//! server as an ordinary user; nothing of Slurm, PAM, sshd or
//! Apptainer ran. The figures run the kernel's and OpenSSH's rules as
//! models, and their users, sites and keys are the model's.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![security()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sec-modes" => Box::new(Modes::new(spec)),
        "sec-tmp" => Box::new(TmpRace::new(spec)),
        "sec-cert" => Box::new(Cert::new(spec)),
        "sec-spread" => Box::new(Spread::new(spec)),
        _ => return None,
    })
}

// What the figures share.

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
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

/// Three permission bits as `ls -l` writes them ("r-x").
fn rwx(bits: u16) -> String {
    let mut out = String::new();
    out.push(if bits & 4 != 0 { 'r' } else { '-' });
    out.push(if bits & 2 != 0 { 'w' } else { '-' });
    out.push(if bits & 1 != 0 { 'x' } else { '-' });
    out
}

/// A mode as `ls -l` writes it, with the setgid and sticky bits ("drwxrws--T").
fn ls_mode(mode: u16, dir: bool) -> String {
    let mut out: Vec<char> = format!(
        "{}{}{}{}",
        if dir { 'd' } else { '-' },
        rwx(mode >> 6),
        rwx(mode >> 3),
        rwx(mode)
    )
    .chars()
    .collect();
    if mode & 0o2000 != 0 {
        out[6] = if out[6] == 'x' { 's' } else { 'S' };
    }
    if mode & 0o1000 != 0 {
        out[9] = if out[9] == 'x' { 't' } else { 'T' };
    }
    out.into_iter().collect()
}

// The project directory: users, groups, modes and the kernel's check.

/// The four users of the model.
const USERS: [&str; 4] = ["anna", "bram", "chen", "dirk"];

/// What each is, in the drawing.
const ROLES: [&str; 4] = ["member", "member", "mobility", "guest"];

/// Each user's groups: a private group of the same name first (the
/// primary group), then the others. dirk is a guest account outside hpc.
const GROUPS: [&[&str]; 4] = [
    &["anna", "vision", "hpc"],
    &["bram", "vision", "hpc"],
    &["chen", "mobility", "hpc"],
    &["dirk"],
];

/// The umasks the control offers.
const UMASKS: [u16; 4] = [0o022, 0o002, 0o007, 0o077];

/// The operations tried, in the grid's order.
const OPS: [&str; 6] = ["list", "read", "write", "create", "delete", "rename"];

/// The two files: data.csv is anna's, notes.txt bram's.
const FILES: [&str; 2] = ["data.csv", "notes.txt"];

/// A file or directory as the check sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Node {
    name: &'static str,
    owner: &'static str,
    group: &'static str,
    mode: u16,
}

/// The class that applies to `user` and its three bits, tried as
/// `acl_permission_check` tries them: owner first and alone, then group,
/// then other.
fn class(node: &Node, user: usize) -> (String, u16) {
    if node.owner == USERS[user] {
        ("owner".to_owned(), (node.mode >> 6) & 7)
    } else if GROUPS[user].contains(&node.group) {
        (format!("group {}", node.group), (node.mode >> 3) & 7)
    } else {
        ("other".to_owned(), node.mode & 7)
    }
}

/// The bits named by `want` in words ("w and x").
fn wanted_words(want: u16) -> String {
    let names: Vec<&str> = [(4, "r"), (2, "w"), (1, "x")]
        .iter()
        .filter(|(b, _)| want & b != 0)
        .map(|(_, n)| *n)
        .collect();
    names.join(" and ")
}

/// Whether `user` has `want` on `node`, with the step written to `lines`.
fn need(node: &Node, user: usize, want: u16, lines: &mut Vec<String>) -> bool {
    let (class, bits) = class(node, user);
    let ok = bits & want == want;
    lines.push(format!(
        "{}: {class} {}, needs {}: {}.",
        node.name,
        rwx(bits),
        wanted_words(want),
        if ok { "yes" } else { "no, Permission denied" }
    ));
    ok
}

/// The figure: /proj/vision's bits and the umask, four users, six tries.
#[derive(Clone, Debug)]
struct Modes {
    dir: u16,
    umask: usize,
    file: usize,
    chosen: Option<(usize, usize)>,
}

/// `/` and `/proj`, which the figure does not change.
const ABOVE: [Node; 2] = [
    Node {
        name: "/",
        owner: "root",
        group: "root",
        mode: 0o755,
    },
    Node {
        name: "/proj",
        owner: "root",
        group: "hpc",
        mode: 0o750,
    },
];

/// The bits pressed in the drawing: setgid, sticky, then rwx three times.
const BITS: [u16; 11] = [
    0o2000, 0o1000, 0o400, 0o200, 0o100, 0o040, 0o020, 0o010, 0o004, 0o002, 0o001,
];

impl Modes {
    /// `mode` (octal, "775"), `umask` (octal, "022"), `file` (0 or 1).
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    fn new(spec: &FigureSpec) -> Self {
        let dir = u16::from_str_radix(spec.text("mode", "775"), 8).unwrap_or(0o775) & 0o3777;
        let asked = u16::from_str_radix(spec.text("umask", "022"), 8).unwrap_or(0o022);
        Self {
            dir,
            umask: UMASKS.iter().position(|u| *u == asked).unwrap_or(0),
            file: spec.whole("file", 1).clamp(0, 1) as usize,
            chosen: None,
        }
    }

    fn vision(&self) -> Node {
        Node {
            name: "vision",
            owner: "root",
            group: "vision",
            mode: self.dir,
        }
    }

    /// The files as their owners create them now: 666 under the umask,
    /// with the directory's group if it is setgid, else the creator's own.
    fn files(&self) -> [Node; 2] {
        let mode = 0o666 & !UMASKS[self.umask];
        let made = |name: &'static str, owner: usize| Node {
            name,
            owner: USERS[owner],
            group: if self.dir & 0o2000 != 0 {
                "vision"
            } else {
                GROUPS[owner][0]
            },
            mode,
        };
        [made(FILES[0], 0), made(FILES[1], 1)]
    }

    /// The kernel's check for `user` doing `op` (to `file` where it
    /// applies), step by step.
    fn check(&self, user: usize, op: usize, file: usize) -> (bool, Vec<String>) {
        let mut lines = Vec::new();
        for node in &ABOVE {
            if !need(node, user, 1, &mut lines) {
                return (false, lines);
            }
        }
        let vision = self.vision();
        let target = self.files()[file];
        let ok = match OPS[op] {
            "list" => need(&vision, user, 4, &mut lines),
            "read" => need(&vision, user, 1, &mut lines) && need(&target, user, 4, &mut lines),
            "write" => need(&vision, user, 1, &mut lines) && need(&target, user, 2, &mut lines),
            "create" => need(&vision, user, 3, &mut lines),
            _ => {
                if !need(&vision, user, 3, &mut lines) {
                    false
                } else if self.dir & 0o1000 != 0
                    && target.owner != USERS[user]
                    && vision.owner != USERS[user]
                {
                    lines.push(format!(
                        "sticky: {} owns neither {} ({}'s) nor vision (root's): refused.",
                        USERS[user], target.name, target.owner
                    ));
                    false
                } else {
                    if self.dir & 0o1000 != 0 {
                        lines.push(format!(
                            "sticky: {} owns {}: allowed.",
                            USERS[user], target.name
                        ));
                    }
                    true
                }
            }
        };
        (ok, lines)
    }

    fn allowed(&self, user: usize, op: usize, file: usize) -> bool {
        self.check(user, op, file).0
    }

    /// anna and bram read and write each other's files.
    fn cross_edit(&self) -> bool {
        [(0, 1), (1, 0)]
            .iter()
            .all(|&(u, f)| self.allowed(u, 1, f) && self.allowed(u, 2, f))
    }

    /// chen and dirk can neither list vision nor read either file.
    fn outsiders_shut(&self) -> bool {
        [2, 3]
            .iter()
            .all(|&u| !self.allowed(u, 0, 0) && (0..2).all(|f| !self.allowed(u, 1, f)))
    }

    fn team_edit(&self) -> bool {
        self.cross_edit() && self.outsiders_shut()
    }

    /// Whether a member may delete or rename the other's file.
    fn cross_delete(&self) -> bool {
        [(0, 1), (1, 0)]
            .iter()
            .any(|&(u, f)| self.allowed(u, 4, f) || self.allowed(u, 5, f))
    }

    fn members_create(&self) -> bool {
        self.allowed(0, 3, 0) && self.allowed(1, 3, 0)
    }

    fn file_mode(&self) -> u16 {
        0o666 & !UMASKS[self.umask]
    }

    fn draw_bits(&self, svg: &mut Svg) {
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            &format!(
                "/proj/vision: owner root, group vision, mode {:04o} ({})",
                self.dir,
                ls_mode(self.dir, true)
            ),
        );
        for (i, (label, x, w)) in [("setgid", 8.0, 54.0), ("sticky", 66.0, 54.0)]
            .iter()
            .enumerate()
        {
            let on = self.dir & BITS[i] != 0;
            svg.hit(
                &format!("bit:{i}"),
                &format!(
                    "{label} bit, {}: press to flip",
                    if on { "on" } else { "off" }
                ),
                |s| {
                    s.rect(
                        (*x, 22.0, *w, 26.0),
                        4.0,
                        if on { "lf-on" } else { "lf-bit" },
                    );
                    s.text(
                        (x + w / 2.0, 39.0),
                        if on {
                            "lf-small lf-mid lf-on-ink"
                        } else {
                            "lf-small lf-mid"
                        },
                        label,
                    );
                },
            );
        }
        let letters = ['r', 'w', 'x'];
        for (t, name) in ["owner root", "group vision", "other"].iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let x0 = 128.0 + 90.0 * t as f64;
            for (b, letter) in letters.iter().enumerate() {
                let i = 2 + 3 * t + b;
                let on = self.dir & BITS[i] != 0;
                #[allow(clippy::cast_precision_loss)]
                let x = x0 + 28.0 * b as f64;
                svg.hit(
                    &format!("bit:{i}"),
                    &format!(
                        "{name} {letter}, {}: press to flip",
                        if on { "on" } else { "off" }
                    ),
                    |s| {
                        s.rect(
                            (x, 22.0, 26.0, 26.0),
                            4.0,
                            if on { "lf-on" } else { "lf-bit" },
                        );
                        s.text(
                            (x + 13.0, 40.0),
                            if on {
                                "lf-mid lf-mono lf-on-ink"
                            } else {
                                "lf-mid lf-mono lf-muted"
                            },
                            &if on {
                                letter.to_string()
                            } else {
                                "-".to_owned()
                            },
                        );
                    },
                );
            }
            svg.text((x0 + 40.0, 62.0), "lf-small lf-mid lf-muted", name);
        }
        let fmode = self.file_mode();
        svg.text(
            (8.0, 82.0),
            "lf-small",
            &format!(
                "umask {:03o}: new files {:03o} ({})",
                UMASKS[self.umask],
                fmode,
                ls_mode(fmode, false)
            ),
        );
        for (i, f) in self.files().iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 98.0 + 15.0 * i as f64;
            svg.text(
                (8.0, y),
                "lf-small lf-mono",
                &format!("{:<9} {}:{}  {:03o}", f.name, f.owner, f.group, f.mode),
            );
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_grid(&self, svg: &mut Svg) {
        svg.text(
            (8.0, 138.0),
            "lf-small lf-muted",
            &format!("on {}", FILES[self.file]),
        );
        for (j, op) in OPS.iter().enumerate() {
            svg.text(
                (126.0 + 49.0 * j as f64, 138.0),
                "lf-small lf-mid lf-bold",
                op,
            );
        }
        for (u, name) in USERS.iter().enumerate() {
            let y = 146.0 + 24.0 * u as f64;
            svg.text(
                (8.0, y + 14.0),
                "lf-small",
                &format!("{name} ({})", ROLES[u]),
            );
            for (j, op) in OPS.iter().enumerate() {
                let ok = self.allowed(u, j, self.file);
                let x = 104.0 + 49.0 * j as f64;
                let chosen = self.chosen == Some((u, j));
                let label = format!(
                    "{name} {op} {}: {}",
                    if j == 0 || j == 3 {
                        "in vision".to_owned()
                    } else {
                        FILES[self.file].to_owned()
                    },
                    if ok { "allowed" } else { "refused" }
                );
                svg.hit(&format!("cell:{u}:{j}"), &label, |s| {
                    let class = match (ok, chosen) {
                        (true, false) => "lf-fill-good",
                        (true, true) => "lf-fill-good lf-chosen",
                        (false, false) => "lf-fill-bad",
                        (false, true) => "lf-fill-bad lf-chosen",
                    };
                    s.rect((x, y, 45.0, 20.0), 3.0, class);
                    s.text(
                        (x + 22.5, y + 14.0),
                        "lf-small lf-mid",
                        if ok { "yes" } else { "no" },
                    );
                });
            }
        }
    }

    fn draw_trace(&self, svg: &mut Svg) {
        let mut y = 260.0;
        let Some((u, j)) = self.chosen else {
            svg.text(
                (8.0, y),
                "lf-small lf-muted",
                "Press a cell to play the kernel's check for it.",
            );
            return;
        };
        let (ok, steps) = self.check(u, j, self.file);
        let what = if j == 0 || j == 3 {
            "in vision".to_owned()
        } else {
            FILES[self.file].to_owned()
        };
        svg.text(
            (8.0, y),
            "lf-small lf-bold",
            &format!(
                "{} {} {what}: {}",
                USERS[u],
                OPS[j],
                if ok { "allowed" } else { "refused" }
            ),
        );
        y += 15.0;
        for line in steps.iter().flat_map(|l| wrap(l, LINE)).take(5) {
            svg.text((8.0, y), "lf-small", &line);
            y += 15.0;
        }
    }
}

impl Figure for Modes {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_bits(&mut svg);
        self.draw_grid(&mut svg);
        self.draw_trace(&mut svg);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "umask",
                "Owners' umask",
                &["022", "002", "007", "077"],
                self.umask,
            ),
            pick(
                "file",
                "Try on",
                &["data.csv (anna's)", "notes.txt (bram's)"],
                self.file,
            ),
            button("reset", "Back to 775 and 022", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("umask") {
            self.umask = o.min(UMASKS.len() - 1);
        }
        if let Some(o) = action.picked("file") {
            self.file = o.min(1);
        }
        if action.pressed() == Some("reset") {
            self.dir = 0o775;
            self.umask = 0;
            self.chosen = None;
        }
        if let Some(i) = action.hit("bit:").and_then(|b| b.parse::<usize>().ok())
            && i < BITS.len()
        {
            self.dir ^= BITS[i];
        }
        if let Some((u, j)) = action.hit("cell:").and_then(|c| c.split_once(':'))
            && let (Ok(u), Ok(j)) = (u.parse::<usize>(), j.parse::<usize>())
            && u < USERS.len()
            && j < OPS.len()
        {
            self.chosen = Some((u, j));
        }
    }

    fn readout(&self) -> String {
        let yes = (0..USERS.len())
            .flat_map(|u| (0..OPS.len()).map(move |j| (u, j)))
            .filter(|&(u, j)| self.allowed(u, j, self.file))
            .count();
        format!(
            "With /proj/vision at {:04o} ({}) and umask {:03o}, new files are {:03o}; {} of the 24 tries on {} succeed, the members {} edit each other's files, a member {} delete or rename the other's, and chen and dirk {}.",
            self.dir,
            ls_mode(self.dir, true),
            UMASKS[self.umask],
            self.file_mode(),
            yes,
            FILES[self.file],
            if self.cross_edit() { "can" } else { "cannot" },
            if self.cross_delete() { "can" } else { "cannot" },
            if self.outsiders_shut() {
                "see nothing"
            } else {
                "can see some of it"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "teamedit" => flag(want, self.team_edit()),
            "crossdelete" => flag(want, self.cross_delete()),
            "create" => flag(want, self.members_create()),
            "mode" => u16::from_str_radix(want, 8).ok() == Some(self.dir),
            _ => false,
        })
    }
}

// The /tmp race.

/// The four sysctls, without their `protected_` prefix.
const SYSCTLS: [&str; 4] = ["symlinks", "hardlinks", "regular", "fifos"];

/// The largest value each takes.
const SYS_MAX: [u8; 4] = [1, 1, 2, 2];

/// This server's values, read on 10 December 2026.
const SERVER: [u8; 4] = [1, 1, 0, 0];

/// What the attacker plants first, as the control names it.
const ATTACKS: [&str; 6] = [
    "Nothing",
    "His own file",
    "A FIFO",
    "Link to his file",
    "Link to anna's file",
    "Hard link to anna's",
];

/// The same, as the readout says them.
const ATTACK_WORDS: [&str; 6] = [
    "nothing",
    "a file of his own",
    "a FIFO",
    "a link to a file of his own",
    "a link to anna's file",
    "a hard link to anna's file",
];

/// What became of the victim's output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    /// Written where only the victim reads it.
    Private,
    /// Read by the attacker.
    Leak,
    /// The victim's open was refused: the job fails.
    Refused,
    /// The victim truncated a file of its own.
    Clobber,
}

/// The victim's write under the kernel's rules (`do_open`,
/// `may_create_in_sticky`, `may_follow_link`, `may_linkat` at v7.0), with
/// the reason. `proj` is the group-writable sticky project directory
/// (3770, the attacker a member); otherwise `/tmp` (1777, root's).
fn outcome(
    sys: [u8; 4],
    proj: bool,
    attack: usize,
    mktemp: bool,
    private: bool,
) -> (Outcome, String) {
    let place = if proj {
        "a sticky directory that is group-writable but not world-writable"
    } else {
        "a sticky world-writable directory"
    };
    if mktemp {
        return (
            Outcome::Private,
            "mktemp made a name nobody could know in advance and opened it with O_CREAT and O_EXCL, mode 600: whatever bram planted, anna's job writes a file only she can read.".to_owned(),
        );
    }
    if private && !proj {
        return (
            Outcome::Private,
            "The job has its own /tmp: bram planted his name in another one, so anna's job creates a new file of mode 600.".to_owned(),
        );
    }
    match attack {
        1 | 2 => {
            let (kind, level) = if attack == 1 {
                ("regular file", sys[2])
            } else {
                ("FIFO", sys[3])
            };
            let name = SYSCTLS[if attack == 1 { 2 } else { 3 }];
            let refused = (level >= 1 && !proj) || (level >= 2 && proj);
            if refused {
                (
                    Outcome::Refused,
                    format!(
                        "protected_{name}={level} refuses anna's O_CREAT open of a {kind} bram owns in {place}: the job fails with Permission denied, and bram reads nothing."
                    ),
                )
            } else {
                let why = if level == 1 {
                    format!(" (protected_{name}=1 covers only world-writable sticky directories)")
                } else {
                    format!(" (protected_{name}={level})")
                };
                let how = if attack == 1 {
                    "anna's job opens bram's file of mode 666, truncates it and writes the output into it; bram owns the file and reads it"
                } else {
                    "anna's job opens bram's FIFO for writing, and bram reads the output from its other end as it is written"
                };
                (Outcome::Leak, format!("{how}{why}."))
            }
        }
        3 | 4 => {
            if sys[0] == 1 && !proj {
                (
                    Outcome::Refused,
                    "protected_symlinks=1 refuses to follow bram's link: it lies in a sticky world-writable directory, and neither anna nor the directory's owner, root, owns it. The job fails with Permission denied.".to_owned(),
                )
            } else {
                let why = if proj {
                    "protected_symlinks guards only sticky world-writable directories"
                } else {
                    "protected_symlinks=0"
                };
                if attack == 3 {
                    (
                        Outcome::Leak,
                        format!("anna's job follows bram's link to his own file of mode 666, in his own directory, and writes the output there for him to read ({why})."),
                    )
                } else {
                    (
                        Outcome::Clobber,
                        format!("anna's job follows bram's link to her own ~/results.csv and truncates it: bram reads nothing, but her results are gone ({why})."),
                    )
                }
            }
        }
        5 => {
            if sys[1] == 1 {
                (
                    Outcome::Private,
                    "protected_hardlinks=1 refused bram's link: he does not own anna's ~/results.csv and may not read and write it. With no name planted, anna's job creates its own file of mode 600.".to_owned(),
                )
            } else {
                (
                    Outcome::Clobber,
                    "bram's hard link makes out.txt a second name of anna's ~/results.csv. She owns that inode, so no protection applies, and her job truncates her own results (protected_hardlinks=0).".to_owned(),
                )
            }
        }
        _ => (
            Outcome::Private,
            "Nothing is planted: anna's job creates the file, mode 600 under umask 077, and only she can read it.".to_owned(),
        ),
    }
}

/// How many of the 36 settings let some attack read the output.
fn leaking_settings(proj: bool, mktemp: bool, private: bool) -> usize {
    let mut n = 0;
    for a in 0..=1 {
        for b in 0..=1 {
            for c in 0..=2 {
                for d in 0..=2 {
                    let sys = [a, b, c, d];
                    if (0..ATTACKS.len())
                        .any(|k| outcome(sys, proj, k, mktemp, private).0 == Outcome::Leak)
                    {
                        n += 1;
                    }
                }
            }
        }
    }
    n
}

/// The figure: a victim's fixed name, an attacker who plants it first.
#[derive(Clone, Debug)]
struct TmpRace {
    sys: [u8; 4],
    proj: bool,
    attack: usize,
    mktemp: bool,
    private: bool,
}

impl TmpRace {
    /// `sys` (four digits, "0000"), `attack` (0 to 5; 1), `where`
    /// ("tmp" or "proj").
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    fn new(spec: &FigureSpec) -> Self {
        let mut sys = [0; 4];
        for (i, c) in spec.text("sys", "0000").chars().take(4).enumerate() {
            sys[i] = c.to_digit(10).map_or(0, |d| (d as u8).min(SYS_MAX[i]));
        }
        Self {
            sys,
            proj: spec.text("where", "tmp") == "proj",
            attack: spec.whole("attack", 1).clamp(0, 5) as usize,
            mktemp: false,
            private: false,
        }
    }

    fn now(&self) -> (Outcome, String) {
        outcome(self.sys, self.proj, self.attack, self.mktemp, self.private)
    }

    fn server(&self) -> bool {
        self.sys == SERVER
    }

    fn settings(&self) -> String {
        SYSCTLS
            .iter()
            .zip(self.sys)
            .map(|(n, v)| format!("protected_{n}={v}"))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn file_name(&self) -> &'static str {
        if self.proj {
            "/proj/vision/scratch/out.txt"
        } else {
            "/tmp/out.txt"
        }
    }

    fn plant(&self) -> [&'static str; 2] {
        match self.attack {
            1 => ["a regular file he owns,", "mode 666"],
            2 => ["a FIFO he owns, mode 666,", "and he reads its other end"],
            3 => ["a symbolic link to a file", "of his own, mode 666"],
            4 => ["a symbolic link to", "anna's ~/results.csv"],
            5 => ["a hard link to", "anna's ~/results.csv"],
            _ => ["nothing", ""],
        }
    }
}

impl Figure for TmpRace {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "fs.protected_*: press a value to change it",
        );
        svg.text(
            (392.0, 14.0),
            "lf-small lf-end lf-muted",
            "this server: 1 1 0 0",
        );
        for (i, name) in SYSCTLS.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let x = 8.0 + 97.0 * i as f64;
            let v = self.sys[i];
            svg.hit(
                &format!("sys:{i}"),
                &format!("protected_{name} is {v}: press for the next value"),
                |s| {
                    s.rect(
                        (x, 22.0, 92.0, 42.0),
                        4.0,
                        if v > 0 { "lf-fill-good" } else { "lf-bit" },
                    );
                    s.text((x + 46.0, 37.0), "lf-small lf-mid", name);
                    s.text(
                        (x + 46.0, 57.0),
                        "lf-mid lf-mono lf-bold",
                        &format!("= {v}"),
                    );
                },
            );
        }
        svg.text(
            (8.0, 84.0),
            "lf-small",
            &if self.proj {
                "In /proj/vision/scratch: root:vision 3770, group-writable, sticky".to_owned()
            } else {
                "In /tmp: root:root 1777, world-writable, sticky".to_owned()
            },
        );
        svg.rect((8.0, 92.0, 186.0, 58.0), 6.0, "lf-c5");
        svg.text(
            (16.0, 108.0),
            "lf-small lf-bold",
            "bram plants out.txt first:",
        );
        let plant = self.plant();
        svg.text((16.0, 124.0), "lf-small", plant[0]);
        svg.text((16.0, 140.0), "lf-small", plant[1]);
        svg.arrow((194.0, 121.0), (204.0, 121.0), "lf-line");
        svg.rect((206.0, 92.0, 186.0, 58.0), 6.0, "lf-c2");
        svg.text((214.0, 108.0), "lf-small lf-bold", "anna's job, umask 077:");
        svg.text(
            (214.0, 124.0),
            "lf-small lf-mono",
            if self.mktemp {
                "out=$(mktemp)"
            } else {
                "train.py > out.txt"
            },
        );
        svg.text(
            (214.0, 140.0),
            "lf-small",
            if self.private {
                "private /tmp: on"
            } else {
                "private /tmp: off"
            },
        );
        let (out, why) = self.now();
        let (words, class) = match out {
            Outcome::Private => ("The output stays anna's", "lf-big lf-mid lf-good"),
            Outcome::Leak => ("bram reads the output", "lf-big lf-mid lf-bad"),
            Outcome::Refused => ("The job fails: refused", "lf-big lf-mid lf-warn"),
            Outcome::Clobber => ("anna's own file destroyed", "lf-big lf-mid lf-bad"),
        };
        svg.text((200.0, 178.0), class, words);
        let mut y = 200.0;
        for line in wrap(&why, LINE).iter().take(5) {
            svg.text((8.0, y), "lf-small", line);
            y += 15.0;
        }
        svg.text(
            (8.0, 282.0),
            "lf-small lf-muted",
            &format!("Victim's name: {}", self.file_name()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "where",
                "Shared directory",
                &["/tmp", "Project scratch"],
                usize::from(self.proj),
            ),
            pick("attack", "bram plants", &ATTACKS, self.attack),
            pick(
                "code",
                "anna's job writes to",
                &["A fixed name", "mktemp"],
                usize::from(self.mktemp),
            ),
            toggle("private", "Private /tmp per job", self.private),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("where") {
            self.proj = o == 1;
        }
        if let Some(o) = action.picked("attack") {
            self.attack = o.min(ATTACKS.len() - 1);
        }
        if let Some(o) = action.picked("code") {
            self.mktemp = o == 1;
        }
        if action.pressed() == Some("private") {
            self.private = !self.private;
        }
        if let Some(i) = action.hit("sys:").and_then(|s| s.parse::<usize>().ok())
            && i < 4
        {
            self.sys[i] = if self.sys[i] >= SYS_MAX[i] {
                0
            } else {
                self.sys[i] + 1
            };
        }
    }

    fn readout(&self) -> String {
        let (out, _) = self.now();
        format!(
            "In {} with {}, bram planting {} and anna's job writing to {}{}: {}.",
            if self.proj {
                "the project scratch directory"
            } else {
                "/tmp"
            },
            self.settings(),
            ATTACK_WORDS[self.attack],
            if self.mktemp {
                "a name from mktemp"
            } else {
                "the fixed name out.txt"
            },
            if self.private {
                " in a private /tmp"
            } else {
                ""
            },
            match out {
                Outcome::Private => "the output stays private",
                Outcome::Leak => "bram reads the output",
                Outcome::Refused => "the open is refused and the job fails",
                Outcome::Clobber => "anna's own results file is truncated",
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "where" => want == if self.proj { "proj" } else { "tmp" },
            "server" => flag(want, self.server()),
            "leak" => flag(want, self.now().0 == Outcome::Leak),
            "code" => want == if self.mktemp { "mktemp" } else { "fixed" },
            "private" => flag(want, self.private),
            _ => false,
        })
    }
}

// SSH user certificates.

/// The principals offered when signing (`-n`).
const PRINCIPALS: [&str; 4] = ["anna", "compute", "anna,compute", "compute,login"];

/// The validity intervals offered (`-V`), with their start and end in
/// minutes from the moment of signing.
const VALIDITY: [(&str, i64, i64); 4] = [
    ("+52w", 0, 52 * 7 * 24 * 60),
    ("+1d", 0, 24 * 60),
    ("+8h", 0, 8 * 60),
    ("-5m:+8h", -5, 8 * 60),
];

/// The servers: each trusts the CA (`TrustedUserCAKeys`) and reads the
/// same KRL (`RevokedKeys`); the name its `AuthorizedPrincipalsFile` lists
/// for anna, or none (then her user name must be a principal).
const SERVERS: [(&str, Option<&str>); 4] = [
    ("login1", Some("login")),
    ("cn01", Some("compute")),
    ("cn02", Some("compute")),
    ("dtn1", None),
];

/// Minutes added by one press of "wait".
const WAIT: i64 = 4 * 60;

/// A span of minutes as `-V` would read it: "+8 h", "-5 min", "+52 w".
fn span(minutes: i64) -> String {
    let sign = if minutes < 0 { '\u{2212}' } else { '+' };
    let m = minutes.abs();
    if m != 0 && m % (7 * 24 * 60) == 0 {
        format!("{sign}{} w", m / (7 * 24 * 60))
    } else if m != 0 && m % (24 * 60) == 0 {
        format!("{sign}{} d", m / (24 * 60))
    } else if m % 60 == 0 {
        format!("{sign}{} h", m / 60)
    } else {
        format!("{sign}{m} min")
    }
}

/// The figure: one user certificate and four servers.
#[derive(Clone, Debug)]
struct Cert {
    princ: usize,
    valid: usize,
    now: i64,
    serial: u32,
    revoked: Vec<u32>,
}

impl Cert {
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    fn new(spec: &FigureSpec) -> Self {
        Self {
            princ: spec.whole("princ", 0).clamp(0, 3) as usize,
            valid: spec.whole("valid", 0).clamp(0, 3) as usize,
            now: 0,
            serial: 1,
            revoked: Vec::new(),
        }
    }

    fn principals(&self) -> Vec<&'static str> {
        PRINCIPALS[self.princ].split(',').collect()
    }

    /// sshd's decision for anna on `server`, in the order of OpenSSH
    /// 10.2p1's checks: the KRL (`user_key_allowed`); with a principals
    /// file, its names (`user_cert_trusted_ca`); then the validity
    /// (`valid_after <= now < valid_before`) and, without a file, the user
    /// name (`sshkey_cert_check_authority`).
    fn verdict(&self, server: usize) -> Result<(), String> {
        let (_, file) = SERVERS[server];
        let (_, start, end) = VALIDITY[self.valid];
        let names = self.principals();
        if self.revoked.contains(&self.serial) {
            return Err("revoked".to_owned());
        }
        if let Some(p) = file
            && !names.contains(&p)
        {
            return Err(format!("no {p} principal"));
        }
        if self.now < start {
            return Err("not yet valid".to_owned());
        }
        if self.now >= end {
            return Err("expired".to_owned());
        }
        if file.is_none() && !names.contains(&"anna") {
            return Err("anna not a principal".to_owned());
        }
        Ok(())
    }

    fn accepted(&self) -> Vec<&'static str> {
        (0..SERVERS.len())
            .filter(|&s| self.verdict(s).is_ok())
            .map(|s| SERVERS[s].0)
            .collect()
    }

    fn sign(&mut self) {
        self.serial += 1;
        self.now = 0;
    }
}

impl Figure for Cert {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.rect((8.0, 8.0, 186.0, 216.0), 6.0, "lf-c4");
        let (vname, start, end) = VALIDITY[self.valid];
        let fields = [
            ("Type", "user certificate".to_owned()),
            ("Key ID", "anna-2026-12-11".to_owned()),
            ("Serial", self.serial.to_string()),
            ("Valid", format!("{} to {}", span(start), span(end))),
            ("Principals", PRINCIPALS[self.princ].to_owned()),
            ("Critical Options", "(none)".to_owned()),
            (
                "In the KRL",
                if self.revoked.contains(&self.serial) {
                    "yes".to_owned()
                } else {
                    "no".to_owned()
                },
            ),
        ];
        svg.text((16.0, 26.0), "lf-small lf-bold", &format!("-V {vname}"));
        for (i, (k, v)) in fields.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 48.0 + 25.0 * i as f64;
            svg.text((16.0, y), "lf-small lf-muted", k);
            svg.text((16.0, y + 12.0), "lf-small lf-mono", v);
        }
        for (s, (name, file)) in SERVERS.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 8.0 + 55.0 * s as f64;
            let verdict = self.verdict(s);
            svg.rect(
                (206.0, y, 186.0, 50.0),
                6.0,
                if verdict.is_ok() {
                    "lf-fill-good"
                } else {
                    "lf-fill-bad"
                },
            );
            svg.text((214.0, y + 15.0), "lf-small lf-bold", name);
            svg.text(
                (214.0, y + 29.0),
                "lf-small lf-muted",
                &match file {
                    Some(p) => format!("principals file: {p}"),
                    None => "no principals file".to_owned(),
                },
            );
            svg.text(
                (214.0, y + 43.0),
                "lf-small",
                &match verdict {
                    Ok(()) => "anna accepted".to_owned(),
                    Err(why) => format!("refused: {why}"),
                },
            );
        }
        svg.text(
            (8.0, 246.0),
            "lf-small lf-bold",
            &format!("Now: {} after signing", span(self.now)),
        );
        svg.text(
            (8.0, 264.0),
            "lf-small lf-muted",
            "Every server trusts the CA and reads one KRL.",
        );
        svg.text(
            (8.0, 282.0),
            "lf-small lf-muted",
            "New principals or validity: a new certificate, next serial.",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("princ", "Principals (-n)", &PRINCIPALS, self.princ),
            pick(
                "valid",
                "Validity (-V)",
                &VALIDITY.map(|(n, _, _)| n),
                self.valid,
            ),
            button("wait", "Wait 4 hours", self.now < 7 * 24 * 60),
            button(
                "revoke",
                "Revoke its serial",
                !self.revoked.contains(&self.serial),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(o) = action.picked("princ") {
            self.princ = o.min(PRINCIPALS.len() - 1);
            self.sign();
        }
        if let Some(o) = action.picked("valid") {
            self.valid = o.min(VALIDITY.len() - 1);
            self.sign();
        }
        match action.pressed() {
            Some("wait") if self.now < 7 * 24 * 60 => self.now += WAIT,
            Some("revoke") if !self.revoked.contains(&self.serial) => {
                self.revoked.push(self.serial);
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (vname, _, _) = VALIDITY[self.valid];
        let ok = self.accepted();
        format!(
            "Certificate serial {} for {} with -V {}, {} after signing: {}.",
            self.serial,
            PRINCIPALS[self.princ],
            vname,
            span(self.now),
            if ok.is_empty() {
                "every server refuses it".to_owned()
            } else {
                format!("accepted on {} of 4 servers ({})", ok.len(), ok.join(", "))
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "princ" => want == PRINCIPALS[self.princ],
            "end" => want.parse::<i64>().ok() == Some(VALIDITY[self.valid].2 / 60),
            "accepted" => want.parse::<usize>().ok() == Some(self.accepted().len()),
            _ => false,
        })
    }
}

// The spread of 2020, as a model.

/// The model's users and sites.
const PEOPLE: [&str; 4] = ["ines", "jan", "kim", "lars"];
const SITES: [&str; 4] = ["A", "B", "C", "D"];

/// Who has an account where: `HAS[user][site]`.
const HAS: [[bool; 4]; 4] = [
    [true, true, true, false],
    [true, false, true, true],
    [false, true, true, true],
    [false, true, true, true],
];

/// Who may read the project directory at each site.
const PROJECTS: [[usize; 2]; 4] = [[0, 1], [0, 2], [1, 3], [2, 3]];

/// A private key the attacker may find.
struct Key {
    owner: usize,
    site: usize,
    /// In a project directory (else in the owner's home).
    shared: bool,
    /// The accounts it opens when made for one site.
    single: &'static [(usize, usize)],
    /// The accounts it opens when reused.
    reused: &'static [(usize, usize)],
}

const KEYS: [Key; 4] = [
    Key {
        owner: 0,
        site: 0,
        shared: false,
        single: &[(0, 1)],
        reused: &[(0, 1), (0, 2)],
    },
    Key {
        owner: 1,
        site: 0,
        shared: true,
        single: &[(1, 2)],
        reused: &[(1, 2), (1, 3)],
    },
    Key {
        owner: 2,
        site: 1,
        shared: true,
        single: &[(2, 2)],
        reused: &[(2, 2), (2, 3)],
    },
    Key {
        owner: 3,
        site: 2,
        shared: true,
        single: &[(3, 3)],
        reused: &[(3, 1), (3, 3)],
    },
];

/// The figure: accounts at four sites, keys between them.
#[derive(Clone, Debug)]
struct Spread {
    pass: [bool; 4],
    reused: [bool; 4],
    held: [[bool; 4]; 4],
    steps: u32,
    done: bool,
}

impl Spread {
    fn new(_spec: &FigureSpec) -> Self {
        let mut s = Self {
            pass: [false; 4],
            reused: [true; 4],
            held: [[false; 4]; 4],
            steps: 0,
            done: false,
        };
        s.restart();
        s
    }

    fn restart(&mut self) {
        self.held = [[false; 4]; 4];
        self.held[0][0] = true;
        self.steps = 0;
        self.done = false;
    }

    fn readable(&self, k: &Key) -> bool {
        if k.shared {
            PROJECTS[k.site].iter().any(|&m| self.held[m][k.site])
        } else {
            self.held[k.owner][k.site]
        }
    }

    fn targets(&self, i: usize) -> &'static [(usize, usize)] {
        if self.reused[i] {
            KEYS[i].reused
        } else {
            KEYS[i].single
        }
    }

    /// One step: every passphrase-less key the attacker can read opens
    /// what it opens. Returns whether anything new was taken.
    fn step(&mut self) -> bool {
        let mut new = Vec::new();
        for (i, k) in KEYS.iter().enumerate() {
            if self.readable(k) && !self.pass[i] {
                for &(u, s) in self.targets(i) {
                    if !self.held[u][s] {
                        new.push((u, s));
                    }
                }
            }
        }
        if new.is_empty() {
            self.done = true;
            return false;
        }
        for (u, s) in new {
            self.held[u][s] = true;
        }
        self.steps += 1;
        true
    }

    fn held_count(&self) -> usize {
        self.held.iter().flatten().filter(|h| **h).count()
    }

    fn sites(&self) -> usize {
        (0..4).filter(|&s| (0..4).any(|u| self.held[u][s])).count()
    }

    fn changes(&self) -> usize {
        self.pass.iter().filter(|p| **p).count() + self.reused.iter().filter(|r| !**r).count()
    }

    fn key_words(&self, i: usize) -> String {
        let k = &KEYS[i];
        let sites: Vec<&str> = self.targets(i).iter().map(|&(_, s)| SITES[s]).collect();
        format!(
            "K{} {}, {} on {} \u{2192} {}",
            i + 1,
            PEOPLE[k.owner],
            if k.shared { "project dir" } else { "home" },
            SITES[k.site],
            sites.join(", ")
        )
    }
}

impl Figure for Spread {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-bold",
            "Accounts at four sites; the attacker starts as ines on A",
        );
        for (s, name) in SITES.iter().enumerate() {
            svg.text(
                (126.0 + 76.0 * s as f64, 34.0),
                "lf-small lf-mid lf-bold",
                &format!("site {name}"),
            );
        }
        for (u, person) in PEOPLE.iter().enumerate() {
            let y = 42.0 + 24.0 * u as f64;
            svg.text((8.0, y + 14.0), "lf-small", person);
            for (s, &has) in HAS[u].iter().enumerate() {
                let x = 90.0 + 76.0 * s as f64;
                if !has {
                    svg.text(
                        (x + 36.0, y + 14.0),
                        "lf-small lf-mid lf-muted",
                        "no account",
                    );
                    continue;
                }
                let held = self.held[u][s];
                svg.rect(
                    (x, y, 72.0, 20.0),
                    3.0,
                    if held { "lf-fill-bad" } else { "lf-box" },
                );
                svg.text(
                    (x + 36.0, y + 14.0),
                    "lf-small lf-mid",
                    if held { "held" } else { "safe" },
                );
            }
        }
        svg.text(
            (8.0, 160.0),
            "lf-small lf-bold",
            "Private keys the attacker can find (press to change)",
        );
        for (i, &p) in self.pass.iter().enumerate() {
            let y = 168.0 + 30.0 * i as f64;
            svg.text((8.0, y + 16.0), "lf-small", &self.key_words(i));
            svg.hit(
                &format!("pass:{i}"),
                &format!(
                    "K{} {}: press to change",
                    i + 1,
                    if p {
                        "has a passphrase"
                    } else {
                        "has no passphrase"
                    }
                ),
                |sv| {
                    sv.rect(
                        (214.0, y, 88.0, 24.0),
                        4.0,
                        if p { "lf-on" } else { "lf-bit" },
                    );
                    sv.text(
                        (258.0, y + 16.0),
                        if p {
                            "lf-small lf-mid lf-on-ink"
                        } else {
                            "lf-small lf-mid"
                        },
                        if p { "passphrase" } else { "no passphrase" },
                    );
                },
            );
            let r = self.reused[i];
            svg.hit(
                &format!("reuse:{i}"),
                &format!(
                    "K{} {}: press to change",
                    i + 1,
                    if r { "is reused" } else { "is for one site" }
                ),
                |sv| {
                    sv.rect(
                        (306.0, y, 86.0, 24.0),
                        4.0,
                        if r { "lf-bit" } else { "lf-on" },
                    );
                    sv.text(
                        (349.0, y + 16.0),
                        if r {
                            "lf-small lf-mid"
                        } else {
                            "lf-small lf-mid lf-on-ink"
                        },
                        if r { "reused" } else { "one site" },
                    );
                },
            );
        }
        svg.text(
            (8.0, 304.0),
            "lf-small lf-bold",
            &format!(
                "Step {}: {} of 12 accounts held, at {}{}",
                self.steps,
                self.held_count(),
                counted(self.sites(), "site", "sites"),
                if self.done { ", no further" } else { "" }
            ),
        );
        svg.text(
            (8.0, 322.0),
            "lf-small lf-muted",
            &format!(
                "{} made to the keys",
                counted(self.changes(), "change", "changes")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("step", "Step the attacker", !self.done),
            button("restart", "Start the attack again", true),
            button("undo", "Undo every change", self.changes() > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("step") if !self.done => {
                self.step();
            }
            Some("restart") => self.restart(),
            Some("undo") => {
                self.pass = [false; 4];
                self.reused = [true; 4];
                self.restart();
            }
            _ => {}
        }
        if let Some(i) = action.hit("pass:").and_then(|s| s.parse::<usize>().ok())
            && i < 4
        {
            self.pass[i] = !self.pass[i];
            self.restart();
        }
        if let Some(i) = action.hit("reuse:").and_then(|s| s.parse::<usize>().ok())
            && i < 4
        {
            self.reused[i] = !self.reused[i];
            self.restart();
        }
    }

    fn readout(&self) -> String {
        format!(
            "After {} the attacker holds {} of 12 accounts, at {}{}; {} of 4 keys have passphrases and {} are reused ({}).",
            counted(self.steps as usize, "step", "steps"),
            self.held_count(),
            counted(self.sites(), "site", "sites"),
            if self.done {
                ", and can go no further"
            } else {
                ""
            },
            self.pass.iter().filter(|p| **p).count(),
            self.reused.iter().filter(|r| **r).count(),
            counted(self.changes(), "change", "changes")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => flag(want, self.done),
            "sites" => want.parse::<usize>().ok() == Some(self.sites()),
            "changes" => want.parse::<usize>().ok() == Some(self.changes()),
            "held" => want.parse::<usize>().ok() == Some(self.held_count()),
            _ => false,
        })
    }
}

// The lesson.

#[allow(clippy::too_many_lines)]
fn security() -> Lesson {
    let deleters = {
        let m = Modes::new(&fig("sec-modes").set("mode", "2770").set("umask", "002"));
        (0..USERS.len()).filter(|&u| m.allowed(u, 4, 1)).count()
    };
    let sticky_deleters = {
        let m = Modes::new(&fig("sec-modes").set("mode", "3770").set("umask", "002"));
        (0..USERS.len()).filter(|&u| m.allowed(u, 4, 1)).count()
    };
    let leaky = leaking_settings(false, false, false);
    let leaky_proj = leaking_settings(true, false, false);
    let valid_s: u32 = (5 + 8 * 60) * 60;
    let (valid, hour, day) = (
        grouped(u128::from(valid_s)),
        grouped(3600),
        grouped(8 * 3600),
    );
    let early = grouped(8 * 3600 - 5 * 60);
    Lesson::new("operations", "security", "Security on a shared machine", 40)
        .summary("Find the holes in a shared login node and close them: set a project directory's mode, setgid and sticky bits and predict who may read, write and delete, explain the /tmp race and what each fs.protected sysctl refuses, hide other users' command lines, keep compute nodes to users with a job there, guard the cluster's key, issue SSH certificates that expire by themselves, and read an intrusion for what it teaches.")
        .text(
            r#"
The last lesson ended on the people on the machine. A cluster is shared by hundreds of users who are not administrators: they log in to the same login nodes, write to the same file systems and run on the same compute nodes. One of them may be careless, one curious, and one may be someone else who has their password. In the intrusions at the end of this lesson the attackers did not need a hole in the software to get in: they logged in with users' stolen SSH credentials, and only then looked for a way to root.

This lesson walks the boundaries such a machine has, from the inside out: the modes of the file system, the shared `/tmp`, the process table, the compute nodes, the cluster's own key, SSH access that expires by itself, and the credentials at the edge. Then one real intrusion, read for what it teaches. The kernel facts are from Linux v7.0's documentation and source; SSH is OpenSSH 10.2p1, the release on the course's server:

```
$ ssh -V
OpenSSH_10.2p1 Ubuntu-2ubuntu3.8, OpenSSL 3.5.5 27 Jan 2026
```

Slurm is 25.11.2, the release on your laptops. What ran, ran on the server as an ordinary user; nothing of Slurm, PAM or `sshd` ran, and an account here cannot make users or groups, so what happens between two users is taught from the kernel's source and played in the figures.
"#,
        )
        .text(
            r#"
**The file system is the first boundary.** *Names, inodes and permissions* gave you the nine bits, the umask and the setgid and sticky bits. Here is the check as the kernel makes it, in `acl_permission_check` (`fs/namei.c`, v7.0): if you own the inode, the owner bits decide, and only they ("Are we the owner? If so, ACL's don't matter"); otherwise, if the inode's group is one of yours, the group bits; otherwise the other bits. The classes are exclusive and tried in that order, so a file at 044 can be read by its group and by everyone else, but not by its owner. A path is walked a directory at a time, each needing x in your class. Creating a name needs w and x on the directory (`may_create_dentry`), and so does deleting one (`may_delete_dentry`); neither looks at the file's own bits.

A project directory, made in a scratch folder on the server (the account there is in no group but its own, so the group stays its own; what shows is the s, and that a new directory inherits it). The account name and uid in the output are replaced with `you` and 1000:

```
$ id
uid=1000(you) gid=1000(you) groups=1000(you)
$ umask
0022
$ mkdir project
$ stat -c '%a %A %U %G %n' project
755 drwxr-xr-x you you project
$ chmod 2770 project
$ touch project/a.csv
$ mkdir project/sub
$ stat -c '%a %A %U %G %n' project project/a.csv project/sub
2770 drwxrws--- you you project
644 -rw-r--r-- you you project/a.csv
2755 drwxr-sr-x you you project/sub
$ umask 007
$ touch project/b.csv
$ stat -c '%a %A %U %G %n' project/b.csv
660 -rw-rw---- you you project/b.csv
$ chmod +t project
$ stat -c '%a %A %U %G %n' project
3770 drwxrws--T you you project
```

Under umask 022, `a.csv` is 644: the group may read it, not change it. The capital `T` is the sticky bit over an other-class without x. Where groups are too coarse, **ACLs** add named users and groups to a file: `setfacl -m u:lisa:r file` is the first example of `setfacl(1)`, `-d` makes an operation apply to a directory's Default ACL, the one new files in it start from, and in the kernel's check an ACL, when the file has one, decides for everyone but the owner (named users, then the groups, then other), the named users and groups each limited by a mask entry that `ls -l` shows in the group bits (acl(5)). (`setfacl` is not installed on the server, so none of it ran.) And a home directory is a project directory nobody planned: at 755 every user may list it, and under umask 022 read every file in it.
"#,
        )
        .number(
            "octal",
            "`/proj/vision` belongs to `root`, group `vision`. Give its mode as one octal number, owner `rwx` as usual, for this policy: members may create files and edit each other's, every new file gets the group `vision`, nobody outside the group may even list it, and no member may delete or rename a file another member owns.",
            3770.0,
            "",
            "3770. The group needs `rwx`: w and x to create a name, r to list; other gets `---`. The setgid bit, 2000, gives every new file the directory's group instead of the creator's own; the sticky bit, 1000, limits deleting and renaming to a file's owner and the directory's. 1000 + 2000 + 770 = 3770, `drwxrws--T`.\n\nThe tempting 2770 is the usual recipe, and under it any member deletes any member's file: deleting asks only for w and x on the directory. 3775 lets users outside the group list the names. And the members still need a umask of 002 or 007, or their files arrive without the group's w.",
        )
        .hint("Add up the special bits as thousands: setgid is 2000, sticky 1000.")
        .figure(
            fig("sec-modes"),
            "A project directory as a model. `/` is `root:root` 755 and `/proj` is `root:hpc` 750; `/proj/vision` is `root:vision` with the bits you press. anna and bram are in `vision`, chen in another project (`mobility`), and all three in `hpc`; dirk is a guest account in no group but his own. anna owns `data.csv`, bram `notes.txt`; each is made again by its owner whenever you change something: mode 666 under the umask you pick, group `vision` if the directory is setgid, else the owner's own group. The grid tries six operations for each user, the file ones on the file you pick: list (r on vision), read, write, create (w and x on vision), delete and rename (w and x on vision, then the sticky rule). Each check is the kernel's: x on every directory of the path, one class per inode, owner first. Press a cell to see it played; root, who skips the checks, is not one of the four.",
        )
        .goal(
            "teamedit",
            "Make anna and bram able to read and write each other's file, while chen and dirk can neither list `/proj/vision` nor read either file.",
            fig("sec-modes"),
            "teamedit=1",
            "Three changes at least: the setgid bit, a umask of 002 or 007, and other's r off on vision; with umask 002, other's x must go too. Without setgid each file keeps its owner's private group; anna is not in bram's group, so for `notes.txt` she falls into other, which has no w under any of these umasks. With setgid the file's group is `vision`, and the umask decides whether that group may write. 2770 with umask 002 or 007 does it; 2771 does it only with 007, since other's x lets chen reach the files and umask 002 leaves them readable by other. The model's sweep finds setgid in every answer.\n\ndirk never gets in at all: `/proj` is 750 and he is not in `hpc`. A path is only as open as its most closed directory.",
        )
        .hint("Which group does a new file get without the setgid bit, and which class does anna fall into for bram's file then?")
        .number(
            "deleters",
            "`/proj/vision` is 2770 and the umask 002. Of anna, bram, chen and dirk, how many can delete bram's `notes.txt`?",
            deleters as f64,
            "",
            &format!(
                "{deleters}: anna and bram. Deleting a name changes the directory, not the file, so the kernel asks for w and x on `vision` and nothing on `notes.txt`: both members have them through the group. chen stops at `vision` (other `---`), dirk at `/proj`.\n\nThe tempting 1 assumes a file's owner or mode protects it; neither is asked. Add the sticky bit, 3770, and the answer is {sticky_deleters}: bram alone."
            ),
        )
        .with(fig("sec-modes").set("mode", "2770").set("umask", "002"))
        .hint("Which inode does an unlink change?")
        .text(
            r#"
**The sticky bit.** `__check_sticky` in `fs/namei.c` lets a name in a sticky directory be removed or renamed only by a caller who owns the file, owns the directory, or has `CAP_FOWNER`. That is how `/tmp` lets everyone create and nobody delete another's file. On the server:

```
$ stat /tmp
  File: /tmp
  Size: 1420      	Blocks: 0          IO Block: 4096   directory
Device: 0,37	Inode: 1           Links: 19
Access: (1777/drwxrwxrwt)  Uid: (    0/    root)   Gid: (    0/    root)
...
```

The sticky bit says nothing about who may create a name. That is the next hole.
"#,
        )
        .goal(
            "nodelete",
            "The directory is 2770 and the umask 002: members edit each other's files, and each can delete the other's. Keep everything they can do, and make it impossible for a member to delete or rename a file the other owns.",
            fig("sec-modes").set("mode", "2770").set("umask", "002"),
            "teamedit=1&create=1&crossdelete=0",
            "One bit: sticky, 3770. Now a delete or rename in `vision` also needs you to own the file or the directory, and the directory is root's, so each member deletes only their own. Taking group w away would stop the deleting too, and the creating with it.\n\nEditing still works under the sticky bit: writing a file's contents is the file's w, which the group has. An editor that saves by writing a new file and renaming it over the old one would now fail on a colleague's file, since that rename removes the colleague's name.",
        )
        .hint("Which of the eleven bits adds a rule about who owns what?")
        .text(
            r#"
**The race in `/tmp`.** Anyone may create a name in `/tmp`, so a predictable name, `/tmp/out.txt` in a job script, can be created first by someone else. The victim's program then opens what the other user prepared: a file the other user owns and reads, a FIFO they read from, or a symbolic link to a file elsewhere. Linux v7.0's `Documentation/admin-guide/sysctl/fs.rst` calls the link forms "A long-standing class of security issues": a "time-of-check-time-of-use race, most commonly seen in world-writable directories like /tmp". It offers four sysctls:

- `protected_symlinks`: at 1 "symlinks are permitted to be followed only when outside a sticky world-writable directory, or when the uid of the symlink and follower match, or when the directory owner matches the symlink's owner".
- `protected_hardlinks`: at 1 "hardlinks cannot be created by users if they do not already own the source file, or do not have read/write access to it".
- `protected_regular`: at 1 "don't allow `O_CREAT` open on regular files that we don't own in world writable sticky directories, unless they are owned by the owner of the directory"; at 2 "it also applies to group writable sticky directories".
- `protected_fifos`: the same for FIFOs, "to avoid unintentional writes to an attacker-controlled FIFO, where a program expected to create a regular file".

The source adds the edges (`may_create_in_sticky`, called from `do_open`): the regular and FIFO checks apply only when the file already exists, and an `O_CREAT|O_EXCL` open of an existing name fails with `EEXIST` before them. On the server:

```
$ cat /proc/sys/fs/protected_symlinks /proc/sys/fs/protected_hardlinks /proc/sys/fs/protected_regular /proc/sys/fs/protected_fifos
1
1
0
0
```
"#,
        )
        .figure(
            fig("sec-tmp"),
            "The race as a model, played by the kernel's rules (`do_open`, `may_create_in_sticky`, `may_follow_link`, `may_linkat` at v7.0). anna's job writes its results to a fixed name with umask 077, as a shell's `>` or Python's `open(path, 'w')` does: create if missing, truncate if present. bram plants that name first; in the model he always wins the race. The shared directory is `/tmp` (`root:root` 1777) or a project scratch directory (`root:vision` 3770, bram a member). His file and FIFO are mode 666; his own link target sits in his own directory, mode 666; anna's `~/results.csv` is hers, mode 600, in a directory he can search (the model puts `~` and `/tmp` on one file system; on most clusters they are different file systems and a hard link between them fails anyway). **mktemp** gives a name nobody can know, opened with `O_EXCL` (the model assumes it is never guessed); **Private /tmp** gives the job its own `/tmp`, and does nothing for the project directory.",
        )
        .goal(
            "tmpleak",
            "Set the four values to this server's (1, 1, 0, 0) and find what bram can plant in `/tmp` that still lets him read anna's output.",
            fig("sec-tmp"),
            "where=tmp&server=1&leak=1&code=fixed",
            "His own regular file, or a FIFO. With `protected_regular` and `protected_fifos` at 0, anna's open of an existing name in `/tmp` is not checked for who owns the file: her job truncates bram's file of mode 666 and writes into it, or writes into his FIFO while he reads. The links fail on this server: `protected_symlinks=1` refuses to follow his symbolic link (the job fails with Permission denied), and `protected_hardlinks=1` refuses to let him make the hard link at all.\n\nSo the server stops the attacks that destroy files and leaves open the ones that read them. Set `protected_regular` to 1 and the same attack turns into a failed job, which is better but still bram's to cause.",
        )
        .hint("The two zeros on this server: which plants do they leave unchecked?")
        .number(
            "leaky",
            "The four sysctls have 2 × 2 × 3 × 3 = 36 combinations of values. Under how many of them can at least one of bram's plants still give him anna's output in `/tmp`, with her fixed name?",
            leaky as f64,
            "",
            &format!(
                "{leaky}. Each kind of leak has one guard: his file needs `protected_regular` ≥ 1, his FIFO `protected_fifos` ≥ 1, the link to his own file `protected_symlinks` = 1. All three hold in 1 × 2 × 2 = 4 combinations, times 2 for `protected_hardlinks`, which only stops the attack that destroys anna's file: 8 safe, 36 − 8 = {leaky}.\n\nIn the project scratch directory, 3770, the answer is {leaky_proj} of 36: `protected_symlinks` acts only in a sticky *world*-writable directory, so a member's link is always followed. The tempting 32 also demands `protected_hardlinks=1`, which keeps anna's file from being destroyed, not from being read; 35 demands the highest value of everything, but in `/tmp`, which is world-writable, 1 already does what 2 does."
            ),
        )
        .with(fig("sec-tmp"))
        .hint("Which value of which sysctl does each reading attack need to fail? Hard links do not read.")
        .text(
            r#"
**The fix is in the code first.** Never use a predictable name in a shared directory. `mkstemp(3)` (man-pages 6.19): it "generates a unique temporary filename from template, creates and opens the file"; "The file is created with permissions 0600"; "The file is opened with the open(2) `O_EXCL` flag, guaranteeing that the caller is the process that creates the file". And `open(2)` on that flag: "When these two flags are specified, symbolic links are not followed". In a shell, `mktemp`: "Create a temporary file or directory, safely, and print its name" (GNU coreutils 9.11's page; the server's `mktemp` is uutils coreutils 0.10.0, the Rust one Ubuntu ships). On the server, in a scratch folder:

```
$ mktemp -p . out.XXXXXXXXXX
./out.GGZzKmzGEL
$ stat -c '%a %A %n' ./out.GGZzKmzGEL
600 -rw------- ./out.GGZzKmzGEL
```

**Then in the site: a `/tmp` per job, per login, per service.** Slurm 25.11's `namespace.html`: "When enabled on the cluster, a filesystem namespace will be created for each job with a unique, private instance of /tmp and /dev/shm for the job to use", whose contents "will be removed at job termination". It takes `PrologFlags=contain` and `NamespaceType=namespace/linux` in `slurm.conf`, configured in `namespace.yaml`; the plugin was "added 25.11", and the older one is now `namespace/tmpfs` ("formerly job_container/tmpfs"). On a login node, `pam_namespace(8)` "sets up a private namespace for a session with polyinstantiated directories": a line of `namespace.conf` such as `/tmp /tmp-inst/ user root,adm` gives each user except root and adm an instance of `/tmp` (`/tmp-inst` must exist, mode 000; the fourth field lists the users for whom polyinstantiation is not performed; the line is written from `namespace.conf(5)`'s field description). For a service, systemd's `PrivateTmp=`: "/tmp/ and /var/tmp/ directories inside it are not shared with processes outside of the namespace". None of these ran here.
"#,
        )
        .text(
            r#"
**The process table is shared too.** `ps` shows every user's command line, and with it any password passed as an argument. Linux v7.0's `proc.rst` (chapter 4) lists the `hidepid=` mount option of `/proc`:

- `hidepid=off` or `0`: "classic mode - everybody may access all /proc/<pid>/ directories (default)";
- `hidepid=noaccess` or `1`: "users may not access any /proc/<pid>/ directories but their own. Sensitive files like cmdline, sched*, status are now protected against other users";
- `hidepid=invisible` or `2`: "hidepid=1 plus all /proc/<pid>/ will be fully invisible to other users";
- `hidepid=ptraceable` or `4`: "procfs should only contain /proc/<pid>/ directories that the caller can ptrace".

`gid=` "defines a group authorized to learn processes information otherwise prohibited by hidepid=", for a daemon that must see every process. On the server, `/proc` is classic:

```
$ findmnt -no OPTIONS /proc
rw,nosuid,nodev,noexec,relatime
```

Even under `hidepid=2` the page warns that whether a PID exists "can be learned by other means". The better habit is a secret that never reaches the command line: read it from a file of mode 600.
"#,
        )
        .choice(
            "hidepid",
            "A login node mounts `/proc` with `hidepid=noaccess`. bram runs `python train.py --token=…`. What can anna learn of it with `ps` or by reading `/proc`?",
            &[
                "Nothing at all: bram's processes are invisible to her",
                "That a directory `/proc/<pid>` exists, but not its `cmdline` or `status`",
                "Everything, as before: the option only hides processes from users without a shell",
                "The command line, but not the environment",
            ],
            1,
            "`noaccess` (1) refuses other users' `/proc/<pid>/` directories, \"Sensitive files like cmdline, sched*, status\" among them, but leaves the directories listed. Invisibility is the next value, `invisible` (2), which also hides the directories and with them who owns each process; even then a PID's existence \"can be learned by other means, e.g. by \"kill -0 $PID\"\".\n\nThe tempting first answer is `hidepid=2`'s; the third is classic mode, `hidepid=0`, which the server runs.",
        )
        .hint("Which of the four values makes the directories invisible?")
        .text(
            r#"
**Compute nodes are for users with a job there.** Slurm 25.11's `pam_slurm_adopt` exists "to prevent users from sshing into nodes that they do not have a running job on"; a session it lets in "is "adopted" into the "external" step of the job", so it is counted and cleaned up with the job. It needs `PrologFlags=contain`; `action_no_jobs` defaults to `deny`; `pam_systemd` "will conflict with pam_slurm_adopt"; "pam_slurm_adopt will always allow the root user access"; and keyboard-interactive login "is explicitly unsupported" on the compute nodes. Its defaults are for testing: `action_adopt_failure` defaults to `allow`, and the page warns that this "could allow users complete access to a node", recommending `deny` for both failure actions in production.

**The cluster's own key.** *Slurm from the inside: daemons and their state* showed that every Slurm message carries a credential made with a key every host shares. Slurm 25.11's `authentication.html`: MUNGE "allows Slurm to authenticate the UID and GID of a request", with `/etc/munge/munge.key` owned by `munge` and `chmod 400`; for `auth/slurm`, `slurm.key` (or `slurm.jwks`) "should be owned by SlurmUser and should not be readable or writable by other users", `chmod 600`. My reading of what that means: the key is what vouches for a UID, so whoever can read it can make a credential for any UID, root's included. Its mode is the cluster's security, and *Images and configuration as code* kept it out of the image for the same reason.
"#,
        )
        .text(
            r#"
**SSH access that expires by itself.** A key in `~/.ssh/authorized_keys` works until someone removes it. A **certificate** is a public key signed by a certification authority with "some identity information, zero or more principal (user or host) names and a set of options" (`ssh-keygen(1)`, OpenSSH 10.2p1, CERTIFICATES). `-I` sets the key identity that "is logged by the server", `-n` the principals, `-V` "a validity interval", `-z` a serial "to distinguish this certificate from others from the same CA", `-O` options such as `no-port-forwarding`. With a throwaway CA and key in a scratch folder on the server, deleted afterwards (fingerprints removed):

```
$ ssh-keygen -q -t ed25519 -N '' -C throwaway-lab-ca -f ca
$ ssh-keygen -q -t ed25519 -N '' -C throwaway-lab-user -f user
$ ssh-keygen -s ca -I anna-2026-12-11 -n compute -V 202612110800Z:202612111600Z -z 42 -O no-port-forwarding user.pub
Signed user key user-cert.pub: id "anna-2026-12-11" serial 42 for compute valid from 2026-12-11T08:00:00 to 2026-12-11T16:00:00
$ ssh-keygen -L -f user-cert.pub
user-cert.pub:
        Type: ssh-ed25519-cert-v01@openssh.com user certificate
        Public key: ED25519-CERT (removed)
        Signing CA: ED25519 (removed) (using ssh-ed25519)
        Key ID: "anna-2026-12-11"
        Serial: 42
        Valid: from 2026-12-11T08:00:00 to 2026-12-11T16:00:00
        Principals: 
                compute
        Critical Options: (none)
        Extensions: 
                permit-X11-forwarding
                permit-agent-forwarding
                permit-pty
                permit-user-rc
$ printf 'serial: 42\n' > revoke.txt
$ ssh-keygen -k -f krl -s ca.pub revoke.txt
Revoking from revoke.txt
$ ssh-keygen -Q -f krl user-cert.pub
user-cert.pub (throwaway-lab-user): REVOKED
$ ssh-keygen -Q -f krl user.pub
user.pub (throwaway-lab-user): ok
```

`ssh-keygen` prints times in the system's local time; the server's clock is UTC, so `Valid` is 08:00 to 16:00 UTC, a working day of eight hours; `no-port-forwarding` shows as `permit-port-forwarding` missing from the extensions. The KRL revoked the certificate by serial and not the key under it, which a CA could sign again. On a server, `sshd_config(5)`: `TrustedUserCAKeys` names the CAs, and a certificate signed by one "may be used for authentication for any user listed in the certificate's principals list"; with `AuthorizedPrincipalsFile` it must instead carry one of the names in that file, and without one, "the username of the user must appear in a certificate's principals list"; "certificates that lack a list of principals will not be permitted"; `RevokedKeys` names the KRL, and "if this file is not readable, then public key authentication will be refused for all users". In `sshkey.c` a certificate is valid from `valid_after` up to, not including, `valid_before`.
"#,
        )
        .number(
            "validity",
            "Signed with `-V -5m:+8h`, for how many seconds is a certificate valid? (`sshd_config(5)`'s TIME FORMATS: `m` is minutes, `h` hours.)",
            f64::from(valid_s),
            "s",
            &format!(
                "{valid}: from five minutes before signing to eight hours after, 5 × 60 + 8 × {hour} = 300 + {day} = {valid}. The run above, `202612110800Z:202612111600Z`, is {day} s exactly; a `-5m` start allows for a server whose clock is a little behind the CA's (my reason for it; the page gives none).\n\nThe tempting {day} counts from signing; the tempting {early} subtracts the five minutes. A leading minus moves the *start* back: the man page's own example, `-4w:+4w`, is \"Valid from four weeks ago to four weeks from now\"."
            ),
        )
        .hint("The interval runs from start to end; how far before signing does it start?")
        .figure(
            fig("sec-cert"),
            "A user certificate for anna and four servers, as a model of OpenSSH 10.2p1's rules. Every server lists the CA in `TrustedUserCAKeys` and reads the same KRL in `RevokedKeys`. `login1` has an `AuthorizedPrincipalsFile` listing `login` for anna, `cn01` and `cn02` list `compute`, and `dtn1`, a data-transfer node, has none, so there anna's user name must be a principal. Picking principals or a validity signs a new certificate with the next serial, at time 0. **Wait** moves the clock 4 hours; **Revoke** adds the current serial to the KRL. A server checks as `sshd` 10.2p1 does: the KRL first; with a principals file, the principals and then the validity; without one, the validity and then the user name.",
        )
        .goal(
            "oneday",
            "Issue anna a certificate that opens the compute nodes for one working day of eight hours, and nothing else.",
            fig("sec-cert"),
            "princ=compute&end=8",
            "Principals `compute`, validity `+8h` or `-5m:+8h`. Then `cn01` and `cn02` accept it and `login1` and `dtn1` refuse it; wait twice and at 8 hours every server refuses it as expired, with nobody removing anything.\n\nThe traps: `anna,compute` also opens `dtn1`, which has no principals file and so accepts any certificate naming the user; and the starting `+52w` is a key in `authorized_keys` with extra steps. If anna's laptop is stolen at noon, revoke the serial: the KRL protects every server that reads it.",
        )
        .hint("Which server accepts a certificate just because it names anna?")
        .text(
            r#"
**At the edge: the credentials.** Sites ask for a second factor at the login node. ARCHER2's documentation, "Connecting to ARCHER2": "To access ARCHER2, you need to use two sets of credentials: your SSH key pair protected by a passphrase and a Time-based one-time password." In OpenSSH that is `AuthenticationMethods`, which "must be followed by one or more lists of comma-separated authentication method names"; `sshd_config(5)`'s example includes the list `publickey,keyboard-interactive`, a key first and then keyboard-interactive, through which PAM can ask for a one-time code (my gloss: the page names no PAM module). The compute nodes behind cannot ask: `pam_slurm_adopt` does not support keyboard-interactive, so the second factor belongs at the login node.

**Unprivileged user namespaces** let an ordinary user become root inside a namespace, which *Containers on a cluster: Apptainer* used and found refused on the server. Canonical's post introducing the restriction for Ubuntu 23.10: they "expose kernel interfaces that are normally restricted to processes with privileged capabilities (root)", and "In a report from Google, 44% of the exploits they saw required unprivileged user namespaces as part of their exploit chain". The server still restricts them: `/proc/sys/kernel/apparmor_restrict_unprivileged_userns` reads `1`.

**CVE triage.** The kernel assigns its own CVE numbers: the commit that added `Documentation/process/cve.rst` (17 February 2024) says "The Linux kernel project now has the ability to assign CVEs to fixed issues", and the page says the team will "assign CVE numbers to any bugfix that they identify", which "explains the seemingly large number of CVEs". It also says "the applicability of any specific CVE is up to the user of Linux to determine", and advises "it is best to take all released kernel changes". So triage on a cluster asks two questions of each CVE: is the code in the kernels you run, and can an ordinary user reach it? On a machine with hundreds of local users, a local privilege escalation is urgent.
"#,
        )
        .text(
            r#"
**May 2020.** EGI CSIRT's page "Attacks on multiple HPC sites" (last updated 2020-05-18) covers "TWO security incidents that may or may not be correlated". In incident #EGI20200421 "A malicious group is currently targeting academic data centers for CPU mining purposes. The attacker is hopping from one victim to another using compromised SSH credentials." Compromised hosts became XMR mining hosts, XMR proxies, SOCKS proxy hosts ("running a microSOCKS instance on a high port") and SSH tunnel hosts. The attackers hid their activity with tools "including a malicious Linux Kernel Module" (the page links Diamorphine); "It is not fully understood how SSH credentials are stolen, although some (but not all) victims have discovered compromised SSH binaries"; and "At least in one case, the malicious XMR activity is configured (CRON) to operate only during night times to avoid detection." There were "victims in China, Europe and North America". Incident #EGI2020512, "for unknown purpose", again hopped "from one victim to another using compromised SSH credentials", and among its files the page lists a "suid binary for privileged escalation" and a "Log cleaner, capable of removing logs and entries matching specific users (during some time period) in most log files".

ARCHER, since superseded by ARCHER2, was down at the same time. Its status page, on Thursday 14 May (as archived on 15 May 2020): "the ARCHER incident is part of a much broader issue involving many other sites in the UK and internationally." It came back on 21 May 2020 (the page as archived on 2 June 2020): "ARCHER users will be required to use two credentials to access the service: an SSH key with a passphrase and their ARCHER password. It is imperative that you do not reuse a previously used password or SSH key with a passphrase." The day before: "The ARCHER login nodes have been rebuilt".

The lessons, as an operator takes them: credentials are the perimeter; a key without a passphrase on a shared file system is a credential lying in the open (EGI does not say how the keys were taken); a miner shows in *Metrics, logs and alerts* as CPU busy at night on a node with no job; and authentication logs must leave the node as they are written, because what the attacker cleans is the node's own copy.
"#,
        )
        .figure(
            fig("sec-spread"),
            "The spread as a model, not the 2020 sites: four sites, four users, 12 accounts, and four private keys the attacker might find. A key sits in its owner's home, readable only through that account, or in a project directory, readable through any member's account at that site (A: ines and jan; B: ines and kim; C: jan and lars; D: kim and lars). A key opens its owner's account at one site, or, reused, at two. The attacker starts with ines's password on site A. Each **Step**, every key without a passphrase that the attacker can read is used on every account it opens; a key with a passphrase is useless to the model's attacker, who has no trojaned `ssh` to catch it as it is typed. Changes are counted against the start: no passphrases, every key reused.",
        )
        .goal(
            "spread",
            "Stop the attacker at site A with the fewest changes to the keys.",
            fig("sec-spread"),
            "done=1&sites=1&changes=2",
            "Two changes: passphrases on K1 and K2, the two keys readable from ines's account on A. K1 is in her own home; K2 is jan's, in a project directory she can read. Unreused, either still opens one account elsewhere, so reuse cannot stop the spread; it only sets how far one key goes. Left alone, the attacker holds 9 of the 12 accounts at all four sites after 2 steps.\n\nThe project key is the one people miss: the attacker never had jan's password, and jan never knew ines could read it. And the model is kind: with a trojaned `ssh`, as some 2020 victims found, a passphrase is caught when typed. ARCHER came back requiring a password as well as the key, and ARCHER2 asks for a one-time code on top of it (neither page gives its reasons; the link to trojaned binaries is mine).",
        )
        .hint("Which keys can the attacker read before leaving site A?")
        .text(
            "**What you can do now**

- Give a project directory the mode its policy needs, setgid and sticky included, and predict from the kernel's check who may list, read, write, create, delete and rename.
- Explain the `/tmp` race, say what each `fs.protected_*` value refuses, and read a machine's values for what they leave open.
- Fix it in the code with `mktemp` or `mkstemp`, and in the site with a private `/tmp` per job, login or service.
- Hide other users' command lines with `hidepid`, keep compute nodes to users with a job there, and guard the cluster's key by its mode.
- Sign an SSH certificate with principals, validity, serial and options, compute its validity, and revoke it with a KRL.
- Read an intrusion report for what it teaches: where credentials lay, and where the logs should have been.

Next: counting what was used.",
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
        let id = format!("operations.security.{key}");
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
        let lesson = security();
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
        assert_eq!(figures, ["sec-modes", "sec-tmp", "sec-cert", "sec-spread"]);
        let Some(Step::Text { body }) = steps.last() else {
            panic!("it ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: counting what was used."));
        let Some(Step::Text { body }) = steps.first() else {
            panic!("it opens with text");
        };
        assert!(body.starts_with("The last lesson ended on the people on the machine."));
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        let all = format!("{lesson:?}");
        assert!(!all.contains('\u{2014}'));
        assert!(!all.contains("\\u{3"));
        // No fingerprint or key blob from the certificate run.
        assert!(!all.contains("SHA256:") && !all.contains("AAAA"));
        // Nor the server's account name or uid.
        assert!(!all.contains("(dev)") && !all.contains("1002") && !all.contains(" dev dev "));
    }

    #[test]
    fn the_numbers_are_the_models() {
        let lesson = security();
        assert_eq!(asked(&lesson, "octal"), 3770.0);
        assert_eq!(asked(&lesson, "deleters"), 2.0);
        assert_eq!(asked(&lesson, "leaky"), 28.0);
        assert_eq!(asked(&lesson, "validity"), 29_100.0);
        // The octal answer is the mode the nodelete goal reaches with.
        let mut m = Modes::new(&fig("sec-modes").set("mode", "3770").set("umask", "002"));
        assert!(m.reached("teamedit=1&create=1&crossdelete=0&mode=3770"));
        m.act(&hit("bit:1"));
        assert!(m.reached("crossdelete=1&mode=2770"));
    }

    // The permission check.

    /// `acl_permission_check` of fs/namei.c at v7.0, line for line,
    /// without ACLs.
    fn kernel_check(mode: u16, owner: bool, in_group: bool, mask: u16) -> bool {
        if ((mask & 7) * 0o111) & !mode & 0o777 == 0 {
            return true;
        }
        if owner {
            let m = mode >> 6;
            return mask & 7 & !m == 0;
        }
        let mask = mask & 7;
        let mut m = mode;
        if mask & (m ^ (m >> 3)) != 0 && in_group {
            m >>= 3;
        }
        mask & !m == 0
    }

    #[test]
    fn the_class_rule_is_the_kernels() {
        for mode in 0..0o1000u16 {
            for (u, (user, groups)) in USERS.iter().zip(GROUPS).enumerate() {
                for (owner, group) in [("anna", "vision"), ("bram", "bram"), ("root", "hpc")] {
                    let node = Node {
                        name: "f",
                        owner,
                        group,
                        mode,
                    };
                    for mask in 1..8u16 {
                        let (_, bits) = class(&node, u);
                        let mine = bits & mask == mask;
                        let kernel =
                            kernel_check(mode, owner == *user, groups.contains(&group), mask);
                        assert_eq!(mine, kernel, "mode {mode:o} user {u} mask {mask}");
                    }
                }
            }
        }
        // The owner class is exclusive: 044 is unreadable by its owner.
        let f = Node {
            name: "f",
            owner: "anna",
            group: "vision",
            mode: 0o044,
        };
        assert_eq!(class(&f, 0).1 & 4, 0);
        assert_eq!(class(&f, 2).1 & 4, 4);
    }

    #[test]
    fn every_operation_follows_the_directory_rules() {
        // Sweep every directory mode, umask, user, operation and file.
        for dir in 0..0o4000u16 {
            for umask in 0..UMASKS.len() {
                let m = Modes {
                    dir,
                    umask,
                    file: 0,
                    chosen: None,
                };
                let vision = m.vision();
                for (u, user) in USERS.iter().enumerate() {
                    let walk = ABOVE.iter().all(|n| class(n, u).1 & 1 == 1);
                    let v = class(&vision, u).1;
                    for (f, file) in m.files().iter().enumerate() {
                        let fb = class(file, u).1;
                        assert_eq!(m.allowed(u, 0, f), walk && v & 4 == 4);
                        assert_eq!(m.allowed(u, 1, f), walk && v & 1 == 1 && fb & 4 == 4);
                        assert_eq!(m.allowed(u, 2, f), walk && v & 1 == 1 && fb & 2 == 2);
                        assert_eq!(m.allowed(u, 3, f), walk && v & 3 == 3);
                        let sticky_ok =
                            dir & 0o1000 == 0 || file.owner == *user || vision.owner == *user;
                        assert_eq!(m.allowed(u, 4, f), walk && v & 3 == 3 && sticky_ok);
                        // Rename within the directory is the same check.
                        assert_eq!(m.allowed(u, 5, f), m.allowed(u, 4, f));
                        // Setgid gives the directory's group.
                        let group = if dir & 0o2000 != 0 {
                            "vision"
                        } else {
                            GROUPS[f][0]
                        };
                        assert_eq!(file.group, group);
                    }
                }
                // dirk never passes /proj.
                assert!((0..OPS.len()).all(|j| !m.allowed(3, j, 0)));
            }
        }
    }

    #[test]
    fn the_modes_goals_and_their_claims() {
        let mut solutions = Vec::new();
        for dir in 0..0o4000u16 {
            for (umask, &value) in UMASKS.iter().enumerate() {
                let m = Modes {
                    dir,
                    umask,
                    file: 0,
                    chosen: None,
                };
                if m.team_edit() {
                    solutions.push((dir, value, m.cross_delete(), m.members_create()));
                }
            }
        }
        assert!(!solutions.is_empty());
        // Setgid in every answer, and only umask 002 or 007.
        assert!(solutions.iter().all(|(d, ..)| d & 0o2000 != 0));
        assert!(
            solutions
                .iter()
                .all(|(_, u, ..)| *u == 0o002 || *u == 0o007)
        );
        let has = |d: u16, u: u16| solutions.iter().any(|s| s.0 == d && s.1 == u);
        assert!(has(0o2770, 0o002) && has(0o2770, 0o007));
        assert!(has(0o2771, 0o007) && !has(0o2771, 0o002));
        // Every answer to nodelete has the sticky bit.
        assert!(
            solutions
                .iter()
                .filter(|s| !s.2 && s.3)
                .all(|(d, ..)| d & 0o1000 != 0)
        );

        let lesson = security();
        let (mut f, want) = goal(&lesson, "teamedit");
        assert!(!f.reached(&want));
        f.act(&hit("bit:0")); // setgid
        f.act(&choose("umask", 1)); // 002
        f.act(&hit("bit:8")); // other r off
        assert!(!f.reached(&want));
        f.act(&hit("bit:10")); // other x off
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.reached("mode=2770"));

        let (mut f, want) = goal(&lesson, "nodelete");
        assert!(!f.reached(&want));
        f.act(&hit("bit:1"));
        assert!(f.reached(&want), "{}", f.readout());
    }

    #[test]
    fn the_modes_figure_plays_and_draws() {
        let mut f = Modes::new(&fig("sec-modes"));
        assert_eq!(f.dir, 0o775);
        assert_eq!(ls_mode(0o3770, true), "drwxrws--T");
        assert_eq!(ls_mode(0o1777, true), "drwxrwxrwt");
        assert_eq!(ls_mode(0o2755, true), "drwxr-sr-x");
        let start = f.draw();
        assert!(start.contains("Press a cell"));
        assert!(start.contains("data-hit=\"bit:0\"") && start.contains("data-hit=\"cell:3:5\""));
        assert!(start.contains("/proj/vision: owner root, group vision, mode 0775"));
        // chen reads both files at the start, through other.
        assert!(f.allowed(2, 1, 0) && f.allowed(2, 1, 1));
        f.act(&hit("cell:2:4"));
        let d = f.draw();
        assert!(d.contains("chen delete notes.txt: refused"), "{d}");
        assert!(d.contains("vision: other r-x, needs w and x: no"));
        f.act(&hit("bit:1"));
        f.act(&hit("cell:0:4"));
        let d = f.draw();
        assert!(d.contains("sticky: anna owns neither notes.txt"), "{d}");
        assert!(f.readout().contains("1775"));
        f.act(&press("reset"));
        assert_eq!(f.dir, 0o775);
        assert!(f.readout().starts_with("With /proj/vision at 0775"));
    }

    // The /tmp race.

    #[test]
    fn the_tmp_rules_and_counts() {
        assert_eq!(leaking_settings(false, false, false), 28);
        assert_eq!(leaking_settings(true, false, false), 36);
        assert_eq!(leaking_settings(false, true, false), 0);
        assert_eq!(leaking_settings(true, true, false), 0);
        assert_eq!(leaking_settings(false, false, true), 0);
        // A private /tmp does nothing for the project directory.
        assert_eq!(leaking_settings(true, false, true), 36);
        // The server: own file and FIFO leak, links refused, the hard link
        // refused at planting.
        let got: Vec<Outcome> = (0..6)
            .map(|a| outcome(SERVER, false, a, false, false).0)
            .collect();
        assert_eq!(
            got,
            [
                Outcome::Private,
                Outcome::Leak,
                Outcome::Leak,
                Outcome::Refused,
                Outcome::Refused,
                Outcome::Private
            ]
        );
        // Level 1 guards only the world-writable directory; 2 also the
        // group-writable one.
        assert_eq!(
            outcome([0, 0, 1, 0], true, 1, false, false).0,
            Outcome::Leak
        );
        assert_eq!(
            outcome([0, 0, 2, 0], true, 1, false, false).0,
            Outcome::Refused
        );
        assert_eq!(
            outcome([0, 0, 0, 2], true, 2, false, false).0,
            Outcome::Refused
        );
        assert_eq!(
            outcome([1, 0, 0, 0], true, 3, false, false).0,
            Outcome::Leak
        );
        assert_eq!(
            outcome([0, 0, 0, 0], false, 4, false, false).0,
            Outcome::Clobber
        );
        assert_eq!(
            outcome([0, 0, 2, 2], false, 5, false, false).0,
            Outcome::Clobber
        );
        // Every reason fits the drawing's five lines.
        for bits in 0..36u8 {
            let sys = [bits % 2, bits / 2 % 2, bits / 4 % 3, bits / 12];
            for proj in [false, true] {
                for a in 0..ATTACKS.len() {
                    for (mk, private) in [(false, false), (true, false), (false, true)] {
                        let why = outcome(sys, proj, a, mk, private).1;
                        assert!(wrap(&why, LINE).len() <= 5, "{why}");
                    }
                }
            }
        }
        // protected_hardlinks never decides a leak.
        for c in 0..=2 {
            for d in 0..=2 {
                for s in 0..=1 {
                    for a in 0..6 {
                        assert_eq!(
                            outcome([s, 0, c, d], false, a, false, false).0 == Outcome::Leak,
                            outcome([s, 1, c, d], false, a, false, false).0 == Outcome::Leak
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_tmp_goal_is_reached_by_pressing() {
        let lesson = security();
        let (mut f, want) = goal(&lesson, "tmpleak");
        assert!(!f.reached(&want));
        f.act(&hit("sys:0"));
        f.act(&hit("sys:1"));
        assert!(f.reached(&want), "{}", f.readout());
        f.act(&choose("attack", 3));
        assert!(!f.reached(&want));
        f.act(&choose("attack", 2));
        assert!(f.reached(&want));
        f.act(&choose("code", 1));
        assert!(!f.reached(&want));
        let mut t = TmpRace::new(&fig("sec-tmp"));
        for _ in 0..3 {
            t.act(&hit("sys:2"));
        }
        assert_eq!(t.sys[2], 0, "the value cycles 0, 1, 2, 0");
        let d = t.draw();
        assert!(d.contains("bram reads the output") && d.contains("data-hit=\"sys:3\""));
        assert!(d.contains("In /tmp: root:root 1777"));
        t.act(&press("private"));
        assert!(t.draw().contains("The output stays anna"));
        assert!(t.readout().contains("in a private /tmp"));
        t.act(&choose("where", 1));
        assert!(t.draw().contains("bram reads the output"));
    }

    // Certificates.

    #[test]
    fn the_certificate_rules() {
        let mut c = Cert::new(&fig("sec-cert"));
        assert_eq!(c.accepted(), ["dtn1"]);
        c.act(&choose("princ", 1));
        c.act(&choose("valid", 2));
        assert_eq!(c.serial, 3);
        assert_eq!(c.accepted(), ["cn01", "cn02"]);
        c.act(&press("wait"));
        assert_eq!(c.accepted().len(), 2);
        c.act(&press("wait"));
        // valid_before is excluded: at exactly 8 h it has expired.
        assert!(c.accepted().is_empty());
        assert_eq!(c.verdict(1), Err("expired".to_owned()));
        c.act(&choose("princ", 2));
        assert_eq!(c.accepted(), ["cn01", "cn02", "dtn1"]);
        c.act(&press("revoke"));
        assert!(c.accepted().is_empty());
        assert_eq!(c.verdict(0), Err("revoked".to_owned()));
        c.act(&choose("valid", 3));
        assert_eq!(c.accepted().len(), 3, "a new serial is not in the KRL");
        // sshd's order: with a principals file the principals come before
        // the validity; without one the validity comes before the name.
        let mut c = Cert::new(&fig("sec-cert"));
        c.act(&choose("valid", 2));
        c.act(&press("wait"));
        c.act(&press("wait"));
        assert_eq!(c.verdict(0), Err("no login principal".to_owned()));
        assert_eq!(c.verdict(3), Err("expired".to_owned()));
        c.act(&choose("princ", 1));
        c.act(&press("wait"));
        c.act(&press("wait"));
        assert_eq!(c.verdict(1), Err("expired".to_owned()));
        assert_eq!(c.verdict(3), Err("expired".to_owned()));
        assert_eq!(span(-5), "\u{2212}5 min");
        assert_eq!(span(52 * 7 * 24 * 60), "+52 w");
        let (_, start, end) = VALIDITY[3];
        assert_eq!((end - start) * 60, 29_100);
    }

    #[test]
    fn the_certificate_goal_and_drawing() {
        let lesson = security();
        let (mut f, want) = goal(&lesson, "oneday");
        assert!(!f.reached(&want));
        f.act(&choose("princ", 1));
        assert!(!f.reached(&want));
        f.act(&choose("valid", 3));
        assert!(f.reached(&want), "{}", f.readout());
        assert!(f.reached("accepted=2"));
        let d = f.draw();
        assert!(d.contains("Key ID") && d.contains("anna-2026-12-11"));
        assert!(d.contains("refused: no login principal"));
        assert!(d.contains("refused: anna not a principal"));
        assert!(
            f.readout()
                .contains("accepted on 2 of 4 servers (cn01, cn02)")
        );
    }

    // The spread.

    /// Run the attack to its end.
    fn finish(s: &mut Spread) {
        s.restart();
        while s.step() {}
    }

    #[test]
    fn the_spread_model() {
        let mut s = Spread::new(&fig("sec-spread"));
        for k in &KEYS {
            for &(u, site) in k.single.iter().chain(k.reused) {
                assert!(HAS[u][site]);
            }
        }
        for (site, members) in PROJECTS.iter().enumerate() {
            assert!(members.iter().all(|&m| HAS[m][site]));
        }
        assert_eq!(HAS.iter().flatten().filter(|h| **h).count(), 12);
        finish(&mut s);
        assert_eq!((s.held_count(), s.steps, s.sites()), (9, 2, 4));
        // The fewest changes that keep the attacker on site A, by sweep.
        let mut stopped = Vec::new();
        for bits in 0..256u32 {
            let mut t = Spread::new(&fig("sec-spread"));
            t.pass = std::array::from_fn(|i| bits & (1 << i) != 0);
            t.reused = std::array::from_fn(|i| bits & (1 << (i + 4)) == 0);
            finish(&mut t);
            if t.sites() == 1 {
                stopped.push((t.changes(), t.pass, t.reused));
            }
        }
        let fewest = stopped
            .iter()
            .map(|s| s.0)
            .min()
            .expect("some setting stops it");
        assert_eq!(fewest, 2);
        let ways: Vec<_> = stopped.iter().filter(|s| s.0 == fewest).collect();
        assert_eq!(ways, [&(2, [true, true, false, false], [true; 4])]);
        // Unreusing every key still lets it reach every site.
        let mut t = Spread::new(&fig("sec-spread"));
        t.reused = [false; 4];
        finish(&mut t);
        assert_eq!((t.held_count(), t.steps, t.sites()), (5, 2, 4));
    }

    #[test]
    fn the_spread_goal_and_drawing() {
        let lesson = security();
        let (mut f, want) = goal(&lesson, "spread");
        assert!(!f.reached(&want));
        f.act(&hit("pass:0"));
        f.act(&hit("pass:1"));
        assert!(!f.reached(&want), "the attacker must be stepped");
        f.act(&press("step"));
        assert!(f.reached(&want), "{}", f.readout());
        let mut s = Spread::new(&fig("sec-spread"));
        let d = s.draw();
        assert!(d.contains("K2 jan, project dir on A \u{2192} C, D"));
        assert!(d.contains("data-hit=\"reuse:3\"") && d.contains("no account"));
        s.act(&press("step"));
        s.act(&press("step"));
        s.act(&press("step"));
        assert!(s.readout().contains("holds 9 of 12 accounts, at 4 sites"));
        s.act(&hit("reuse:0"));
        assert_eq!(s.held_count(), 1, "a change starts the attack again");
        s.act(&press("undo"));
        assert_eq!(s.changes(), 0);
    }
}
