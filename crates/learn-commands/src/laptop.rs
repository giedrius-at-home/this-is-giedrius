//! The desktop app's Learn in local mode: the commands against Learn's
//! file on the Mac, the tutor on the model chosen in Settings, and the
//! tutor's tools that run the owner's code.
//!
//! What may run is narrow, and none of it is the model's to choose. A tool
//! call is placed at the spot the owner has open (a build and one of its
//! milestones); what the model wrote with it is not read. The spot names
//! the milestone's fixed check in the course content ("cargo test --test
//! m1_decode"), which is turned into an argument vector only when it has
//! exactly that shape. It runs:
//! - only in the owner's own crate for that build: the folder named like
//!   the build's starter (`riscv-emu`) inside the builds folder the owner
//!   set (no default), a real folder with that build's `Cargo.toml`, and
//!   no symbolic link in it that leads out;
//! - as cargo itself, with no shell, in a process group of its own, killed
//!   whole past [`RUN_LIMIT`];
//! - with a clean environment: only what cargo needs, and cargo told to
//!   stay offline;
//! - one at a time, keeping the last [`OUTPUT_KEPT`] bytes of its output.
//!
//! The run is shown to the owner as it is kept ([`ToolRun`]): the command,
//! the folder, how it ended. The tutor then filters what the model says
//! about it as it filters any hint.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError, TryLockError, mpsc};
use std::time::{Duration, Instant};

use learn_core::Service;
use learn_core::tutor::tools::{NOT_THE_REFERENCE, Tools};
use learn_types::Build;
use learn_types::tutor::{Provider, Spot, Tool, ToolRun, ToolState};
use serde_json::Value;
use this_is_giedrius_ai::Assistant;

use crate::{
    ASKS_A_MODEL, Limiter, MistralTutor, arg, db_path, ok, provider, run_tutor_with, run_with,
};

/// A run longer than this is stopped: the tutor answers within a minute,
/// and the model is asked again after the run.
pub const RUN_LIMIT: Duration = Duration::from_secs(30);
/// Bytes of a run's output kept while it runs: the end, where cargo says
/// what failed.
pub const OUTPUT_KEPT: usize = 16 * 1024;
/// Characters of a run's output kept with the answer (the end).
const SHOWN: usize = 4_000;
/// Files and folders looked at for links out of a build's folder, at most.
const MAX_ENTRIES: usize = 20_000;
/// The largest `Cargo.toml` read.
const MAX_MANIFEST: u64 = 64 * 1024;
/// Waiting for the model, as the server waits.
const TEXT_TIMEOUT: Duration = Duration::from_secs(30);

/// Said while the owner has not set the builds folder.
pub const SET_THE_FOLDER: &str =
    "Set the folder that holds your builds first: Tutor options, on a build's page.";
/// Said for the tools no fixed check stands behind.
pub const NO_FIXED_CHECK: &str =
    "Not offered in the desktop app: only a milestone's own check is run here.";
/// Said when a run is asked for outside a build.
pub const ONLY_A_MILESTONE: &str = "Only a build's milestone has a check to run.";
/// Said while another run is under way.
pub const BUSY: &str = "Another run is under way. Ask again when it has finished.";
/// Said when there is no cargo where rustup puts it.
pub const NO_CARGO: &str = "cargo was not found in ~/.cargo/bin, where rustup puts it.";

/// Learn in the desktop app's local mode.
#[derive(Debug)]
pub struct Local {
    learn: Result<Service, String>,
    limit: Limiter,
    runner: Runner,
}

impl Local {
    /// Learn's file beside the app's other local data
    /// ([`crate::db_path`]), and cargo where rustup puts it.
    pub fn open() -> Self {
        Self::with(
            db_path().and_then(|path| Service::open(&path)),
            Runner::cargo(),
        )
    }

    fn with(learn: Result<Service, String>, runner: Runner) -> Self {
        Self {
            learn,
            limit: Limiter::default(),
            runner,
        }
    }

    /// Answer `cmd` as the server would, with the model the owner chose
    /// in Settings: the choice and the model's name from `finance`, the
    /// key from `assistant`'s secret store.
    pub fn answer_in_app(
        &self,
        cmd: &str,
        args: Value,
        finance: &this_is_giedrius_core::service::Service,
        assistant: &Assistant,
    ) -> Result<Value, String> {
        if let Ok(learn) = &self.learn {
            crate::follow_events(learn, finance);
        }
        if !ASKS_A_MODEL.contains(&cmd) {
            return self.answer(cmd, args, Provider::default(), || {
                Err("This command asks no model.".to_owned())
            });
        }
        let settings = finance.ai_settings();
        let chosen = provider(settings.as_ref().map(|s| s.tutor).unwrap_or_default());
        let model = settings
            .map(|s| s.mistral_model)
            .unwrap_or_else(|_| this_is_giedrius_types::ai::DEFAULT_MISTRAL_MODEL.to_owned());
        self.answer(cmd, args, chosen, || {
            let client = assistant
                .mistral(TEXT_TIMEOUT)
                .map_err(|_| "Save the Mistral key first (Settings → General → AI).".to_owned())?;
            Ok(MistralTutor {
                client: client.attempts(1),
                model,
            })
        })
    }

    /// Answer `cmd`, one of Learn's commands, with the tools of this
    /// laptop; `mistral` makes the tutor's model when one is asked.
    pub fn answer(
        &self,
        cmd: &str,
        args: Value,
        provider: Provider,
        mistral: impl FnOnce() -> Result<MistralTutor, String>,
    ) -> Result<Value, String> {
        let learn = self
            .learn
            .as_ref()
            .map_err(|e| format!("Learn's data could not be opened: {e}"))?;
        if cmd == "learn_builds_folder" {
            return arg::<String>(args, "folder").and_then(|f| ok(save_folder(learn, &f)));
        }
        // Only the tutor's commands use the tools; a folder that cannot
        // be read is no folder.
        let folder = if cmd == "learn_tutor_panel" || ASKS_A_MODEL.contains(&cmd) {
            learn.builds_folder().unwrap_or_default()
        } else {
            String::new()
        };
        let tools = Laptop::new(&self.runner, folder);
        if let Some(done) = run_tutor_with(
            learn,
            cmd,
            args.clone(),
            provider,
            &self.limit,
            mistral,
            &tools,
        ) {
            return done;
        }
        run_with(learn, cmd, args, &tools).unwrap_or_else(|| Err(format!("unknown command {cmd}")))
    }
}

/// The owner's home folder, from the environment.
fn home() -> Option<PathBuf> {
    home_from(std::env::var_os("HOME"))
}

/// The home folder `raw` names, without a trailing `/`; none for a
/// relative path or `/` itself.
fn home_from(raw: Option<OsString>) -> Option<PathBuf> {
    let raw = raw?;
    let text = raw.to_str()?.trim_end_matches('/');
    let home = PathBuf::from(text);
    (home.is_absolute() && home.parent().is_some()).then_some(home)
}

/// `path` as the owner reads it: the home folder as `~`.
fn shown(path: &Path) -> String {
    shown_from(path, home().as_deref())
}

fn shown_from(path: &Path, home: Option<&Path>) -> String {
    let text = path.display().to_string();
    match home {
        Some(home) => match path.strip_prefix(home) {
            Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => text,
        },
        None => text,
    }
}

/// `text` with the home folder written `~`: only where the path is the
/// home folder itself, not a longer name that starts like it.
fn masked(text: &str, home: Option<&Path>) -> String {
    let Some(home) = home.and_then(Path::to_str) else {
        return text.to_owned();
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        out.push_str(&rest[..at]);
        if after.is_empty() || after.starts_with(['/', ' ', '\n', ')', ':', '\'', '"']) {
            out.push('~');
        } else {
            out.push_str(home);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The folder that holds the reference solutions, by its exact name.
const REFERENCE: &str = ".reference";

/// Whether a part of `path` is the reference solutions' folder (in any
/// case of letters); `~/.reflex` is not.
fn names_reference(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str().to_string_lossy().to_lowercase() == REFERENCE)
}

/// The builds folder as the owner typed it: a full path (`~/` is the home
/// folder) to a folder that exists. Empty unsets it.
fn save_folder(learn: &Service, typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return learn.save_builds_folder("");
    }
    let path = match (typed.strip_prefix("~/"), home()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(typed),
    };
    if !path.is_absolute() {
        return Err("Give the builds folder's full path, from / or ~/.".to_owned());
    }
    let real = path
        .canonicalize()
        .map_err(|_| format!("There is no folder {}.", shown(&path)))?;
    if !real.is_dir() {
        return Err(format!("{} is not a folder.", shown(&path)));
    }
    if names_reference(&real) {
        return Err(NOT_THE_REFERENCE.to_owned());
    }
    learn.save_builds_folder(&path.to_string_lossy())
}

/// The arguments of `milestone`'s check in `build`, when the check is
/// exactly `cargo test --test <the milestone's id>`. Built from the
/// course content alone.
fn check_args(build: &Build, milestone: &str) -> Option<Vec<String>> {
    let found = build.milestones.iter().find(|m| m.id == milestone)?;
    let plain = !found.id.is_empty()
        && found
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    let words: Vec<&str> = found.check.split_whitespace().collect();
    match words.as_slice() {
        ["cargo", "test", "--test", name] if plain && *name == found.id => Some(vec![
            "test".to_owned(),
            "--test".to_owned(),
            found.id.clone(),
        ]),
        _ => None,
    }
}

/// The `[package]` name in a `Cargo.toml`.
fn package_name(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some(value) = line
            .strip_prefix("name")
            .map(str::trim_start)
            .and_then(|r| r.strip_prefix('='))
        {
            return Some(value.trim().trim_matches('"').to_owned());
        }
    }
    None
}

/// No symbolic link under `root` (but its `target` and `.git`) leads out
/// of it, or nowhere.
fn no_link_out(root: &Path) -> Result<(), String> {
    let mut folders = vec![root.to_path_buf()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        let entries = std::fs::read_dir(&folder)
            .map_err(|_| format!("{} could not be read.", shown(&folder)))?;
        for entry in entries {
            let entry = entry.map_err(|_| format!("{} could not be read.", shown(&folder)))?;
            seen += 1;
            if seen > MAX_ENTRIES {
                return Err(format!(
                    "{} holds too many files to check before a run.",
                    shown(root)
                ));
            }
            let path = entry.path();
            let kind = entry
                .file_type()
                .map_err(|_| format!("{} could not be read.", shown(&path)))?;
            if kind.is_symlink() {
                let inside = path.canonicalize().is_ok_and(|real| real.starts_with(root));
                if !inside {
                    return Err(format!(
                        "{} is a link out of the build's folder: nothing is run there.",
                        shown(&path)
                    ));
                }
            } else if kind.is_dir() {
                let skipped =
                    folder == root && matches!(entry.file_name().to_str(), Some("target" | ".git"));
                if !skipped {
                    folders.push(path);
                }
            }
        }
    }
    Ok(())
}

/// The owner's crate for `build` in the builds folder `folder`: the
/// folder named like the build's starter, a real folder (not a link) with
/// that build's `Cargo.toml` and no link out of it.
fn crate_dir(folder: &str, build: &Build) -> Result<PathBuf, String> {
    if folder.trim().is_empty() {
        return Err(SET_THE_FOLDER.to_owned());
    }
    let base = Path::new(folder.trim());
    if !base.is_absolute() {
        return Err(SET_THE_FOLDER.to_owned());
    }
    let name = Path::new(&build.path)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| {
            !n.is_empty()
                && n.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
        .ok_or_else(|| "This build has no folder name to look for.".to_owned())?;
    let base = base
        .canonicalize()
        .map_err(|_| format!("The builds folder {} is not there.", shown(base)))?;
    let wanted = base.join(name);
    let meta = wanted.symlink_metadata().map_err(|_| {
        format!(
            "There is no folder {name} in your builds folder {}: copy the build's starter there first.",
            shown(&base)
        )
    })?;
    if meta.file_type().is_symlink() {
        return Err(format!(
            "{} is a link: the tutor runs only in a real folder.",
            shown(&wanted)
        ));
    }
    if !meta.is_dir() {
        return Err(format!("{} is not a folder.", shown(&wanted)));
    }
    let real = wanted
        .canonicalize()
        .map_err(|_| format!("{} could not be read.", shown(&wanted)))?;
    let under = real.parent() == Some(base.as_path())
        && real
            .strip_prefix(&base)
            .is_ok_and(|rel| rel.components().all(|c| matches!(c, Component::Normal(_))));
    if !under {
        return Err(format!("{} is not in your builds folder.", shown(&wanted)));
    }
    if names_reference(&real) {
        return Err(NOT_THE_REFERENCE.to_owned());
    }
    let manifest = real.join("Cargo.toml");
    let meta = manifest
        .symlink_metadata()
        .ok()
        .filter(|m| m.is_file())
        .ok_or_else(|| format!("{} has no Cargo.toml.", shown(&real)))?;
    if meta.len() > MAX_MANIFEST {
        return Err(format!("The Cargo.toml in {} is too large.", shown(&real)));
    }
    let text = std::fs::read_to_string(&manifest)
        .map_err(|_| format!("The Cargo.toml in {} could not be read.", shown(&real)))?;
    if package_name(&text).as_deref() != Some(name) {
        return Err(format!(
            "The Cargo.toml in {} is not the {name} build's.",
            shown(&real)
        ));
    }
    no_link_out(&real)?;
    Ok(real)
}

/// The end of a run's output, at most `kept` bytes.
#[derive(Debug)]
struct Tail {
    kept: usize,
    bytes: VecDeque<u8>,
    cut: bool,
}

impl Tail {
    fn push(&mut self, chunk: &[u8]) {
        self.bytes.extend(chunk);
        if self.bytes.len() > self.kept {
            let over = self.bytes.len() - self.kept;
            self.bytes.drain(..over);
            self.cut = true;
        }
    }

    /// What was kept, and whether anything before it was cut.
    fn text(&mut self) -> (String, bool) {
        (
            String::from_utf8_lossy(self.bytes.make_contiguous()).into_owned(),
            self.cut,
        )
    }
}

/// The end of `output` as it is shown: at most [`SHOWN`] characters, from
/// a whole line, said to be cut when it is.
fn ending(output: &str, cut: bool) -> String {
    let output = output.trim_end();
    let end = last_chars(output, SHOWN);
    if !cut && end.len() == output.len() {
        return end.to_owned();
    }
    let from = end.find('\n').map_or(0, |at| at + 1);
    format!("(earlier output cut)\n{}", &end[from..])
}

/// How a run ended.
#[derive(Debug)]
enum Ended {
    Status(ExitStatus),
    TimedOut,
    Lost,
}

/// One run, as it came back.
#[derive(Debug)]
struct Done {
    ended: Ended,
    /// The end of what it wrote, and whether anything before was cut.
    output: String,
    cut: bool,
    /// Something it started still held its output after it ended: left
    /// running, not waited for.
    left_running: bool,
    /// Stopping its whole process group failed: only cargo was killed.
    not_all_stopped: bool,
}

/// How long the output is waited for once cargo has ended.
const GRACE: Duration = Duration::from_secs(2);

/// Runs cargo for the tools, one run at a time.
#[derive(Debug)]
pub struct Runner {
    program: PathBuf,
    /// What stops a process group (`/bin/kill`).
    kill: PathBuf,
    limit: Duration,
    kept: usize,
    busy: Mutex<()>,
}

impl Runner {
    /// cargo where rustup puts it: `$CARGO_HOME/bin`, or `~/.cargo/bin`.
    /// Never looked for on `PATH`.
    pub fn cargo() -> Self {
        let cargo_home = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|h| h.join(".cargo")));
        Self {
            program: cargo_home
                .map(|c| c.join("bin").join("cargo"))
                .unwrap_or_default(),
            kill: PathBuf::from("/bin/kill"),
            limit: RUN_LIMIT,
            kept: OUTPUT_KEPT,
            busy: Mutex::new(()),
        }
    }

    /// What the run's environment holds: nothing of the app's but what
    /// cargo and rustup need to find themselves, and the word to stay
    /// offline.
    fn env(&self) -> Vec<(OsString, OsString)> {
        let mut path: Vec<PathBuf> = Vec::new();
        if let Some(bin) = self.program.parent() {
            path.push(bin.to_path_buf());
        }
        path.extend(["/usr/bin", "/bin", "/usr/sbin", "/sbin"].map(PathBuf::from));
        let mut env = vec![
            ("CARGO_NET_OFFLINE".into(), "true".into()),
            ("CARGO_TERM_COLOR".into(), "never".into()),
            ("RUSTUP_AUTO_INSTALL".into(), "0".into()),
        ];
        if let Ok(joined) = std::env::join_paths(path) {
            env.push(("PATH".into(), joined));
        }
        for name in ["HOME", "CARGO_HOME", "RUSTUP_HOME", "TMPDIR"] {
            if let Some(value) = std::env::var_os(name) {
                env.push((name.into(), value));
            }
        }
        env
    }

    /// Kill the run's whole process group, then the run itself; whether
    /// the group was stopped. Called only while the run has not been
    /// waited for: its id is still taken, so the group is still its own.
    fn stop(&self, child: &mut Child) -> bool {
        #[cfg(unix)]
        let group = Command::new(&self.kill)
            .args(["-s", "KILL", "--", &format!("-{}", child.id())])
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        #[cfg(not(unix))]
        let group = false;
        let _ = child.kill();
        group
    }

    /// Run cargo with `args` in `dir`. Refused while another run is under
    /// way.
    fn run(&self, dir: &Path, args: &[String]) -> Result<Done, String> {
        let _one = match self.busy.try_lock() {
            Ok(guard) => guard,
            Err(TryLockError::WouldBlock) => return Err(BUSY.to_owned()),
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
        };
        let mut command = Command::new(&self.program);
        command
            .args(args)
            .current_dir(dir)
            .env_clear()
            .envs(self.env())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "cargo could not be started.".to_owned())?;
        let tail = Arc::new(Mutex::new(Tail {
            kept: self.kept,
            bytes: VecDeque::new(),
            cut: false,
        }));
        // The readers are never joined: each says when it is done, and
        // one still reading after the grace is left to end by itself.
        let (done, finished) = mpsc::channel::<()>();
        let mut readers = 0;
        let streams: [Option<Box<dyn Read + Send>>; 2] = [
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        ];
        for mut stream in streams.into_iter().flatten() {
            let (tail, done) = (Arc::clone(&tail), done.clone());
            readers += 1;
            std::thread::spawn(move || {
                let mut chunk = [0_u8; 8192];
                while let Ok(n) = stream.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    tail.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(&chunk[..n]);
                }
                let _ = done.send(());
            });
        }
        drop(done);
        let start = Instant::now();
        let mut not_all_stopped = false;
        let ended = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ended::Status(status),
                Ok(None) => {}
                Err(_) => {
                    not_all_stopped = !self.stop(&mut child);
                    let _ = child.wait();
                    break Ended::Lost;
                }
            }
            if start.elapsed() >= self.limit {
                not_all_stopped = !self.stop(&mut child);
                let _ = child.wait();
                break Ended::TimedOut;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        // What it wrote last. Something it started may still hold the
        // output after it ended: it is waited for a little, then left.
        // It is not killed then: cargo has been waited for, so its id,
        // and with it the group's, may already belong to another process
        // group of the owner's; signalling it could hit that one.
        let until = Instant::now() + GRACE;
        let mut ended_reading = 0;
        while ended_reading < readers {
            let left = until.saturating_duration_since(Instant::now());
            if finished.recv_timeout(left).is_err() {
                break;
            }
            ended_reading += 1;
        }
        let (output, cut) = tail.lock().unwrap_or_else(PoisonError::into_inner).text();
        Ok(Done {
            ended,
            output,
            cut,
            left_running: ended_reading < readers,
            not_all_stopped,
        })
    }
}

/// Tests cargo's summaries say were ignored, all told ("…; 2 ignored;").
fn ignored(output: &str) -> u64 {
    output
        .lines()
        .filter(|l| l.trim_start().starts_with("test result:"))
        .filter_map(|l| {
            l.split(';')
                .find_map(|part| part.trim().strip_suffix(" ignored"))
                .and_then(|n| n.trim().parse::<u64>().ok())
        })
        .sum()
}

/// The last `max` characters of `text`.
fn last_chars(text: &str, max: usize) -> &str {
    let count = text.chars().count();
    if count <= max {
        return text;
    }
    let skip = count - max;
    let at = text.char_indices().nth(skip).map_or(0, |(at, _)| at);
    &text[at..]
}

/// The tools on the owner's laptop: a milestone's check, in the owner's
/// own crate for the build.
#[derive(Debug)]
pub struct Laptop<'a> {
    runner: &'a Runner,
    folder: String,
}

impl<'a> Laptop<'a> {
    /// The tools of `runner`, in the builds folder `folder` (empty: unset).
    pub fn new(runner: &'a Runner, folder: String) -> Self {
        Self { runner, folder }
    }
}

impl Tools for Laptop<'_> {
    fn state(&self, tool: Tool) -> ToolState {
        let why = match tool {
            Tool::LookupLesson => "",
            Tool::RunTests | Tool::Compile if self.folder.trim().is_empty() => SET_THE_FOLDER,
            Tool::RunTests | Tool::Compile if !self.runner.program.is_file() => NO_CARGO,
            Tool::RunTests | Tool::Compile => "",
            Tool::Miri | Tool::Sanitizer => NO_FIXED_CHECK,
        };
        ToolState {
            tool,
            available: why.is_empty(),
            why: why.to_owned(),
        }
    }

    /// What the model asked (`_asked`) is not read: what runs is the
    /// check of the milestone open at `spot`.
    fn run(&self, tool: Tool, spot: &Spot, _asked: &str) -> ToolRun {
        let not_run = |why: String| ToolRun {
            tool,
            asked: String::new(),
            ran: false,
            passed: false,
            output: why,
        };
        let state = self.state(tool);
        if !state.available {
            return not_run(state.why);
        }
        let Spot::Build { build, milestone } = spot else {
            return not_run(ONLY_A_MILESTONE.to_owned());
        };
        let Some(found) = learn_content::build(build) else {
            return not_run(format!("There is no build \"{build}\"."));
        };
        let Some(mut args) = check_args(&found, milestone) else {
            return not_run("This milestone has no check the tutor can run.".to_owned());
        };
        if tool == Tool::Compile {
            args.push("--no-run".to_owned());
        }
        let dir = match crate_dir(&self.folder, &found) {
            Ok(dir) => dir,
            Err(why) => return not_run(why),
        };
        let command = format!("cargo {}", args.join(" "));
        let done = match self.runner.run(&dir, &args) {
            Ok(done) => done,
            Err(why) => return not_run(why),
        };
        let (passed, how) = match done.ended {
            Ended::Status(status) if status.success() => (true, "exit status 0".to_owned()),
            Ended::Status(status) => (
                false,
                status.code().map_or_else(
                    || "ended by a signal".to_owned(),
                    |code| format!("exit status {code}"),
                ),
            ),
            Ended::TimedOut => (
                false,
                format!(
                    "stopped after {} s, the time limit",
                    self.runner.limit.as_secs()
                ),
            ),
            Ended::Lost => (false, "lost while it ran".to_owned()),
        };
        let mut header = format!("Ran in {}: {how}.", shown(&dir));
        let skipped = ignored(&done.output);
        if skipped > 0 {
            header.push_str(&format!(
                " {skipped} ignored test{} in the check did not run.",
                if skipped == 1 { "" } else { "s" }
            ));
        }
        if done.not_all_stopped {
            header.push_str(" It could not stop everything the run started.");
        }
        if done.left_running {
            header.push_str(
                " Something the tests started is still running: it was left, not waited for.",
            );
        }
        let output = masked(&ending(&done.output, done.cut), home().as_deref());
        ToolRun {
            tool,
            asked: command,
            ran: true,
            passed,
            output: format!("{header}\n{output}"),
        }
    }

    fn folder(&self) -> Option<String> {
        Some(self.folder.clone())
    }

    fn limit(&self) -> Duration {
        self.runner.limit
    }
}

#[cfg(test)]
mod tests;
