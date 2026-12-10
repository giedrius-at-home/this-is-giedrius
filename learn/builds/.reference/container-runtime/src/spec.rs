//! Milestone 1: the command line, parsed into a specification.
//!
//! Everything here is pure: text goes in, a value or an error comes out,
//! and nothing touches the machine. The rest of the runtime trusts a
//! [`Spec`] completely, so every doubtful input is refused here.
//!
//! ```text
//! box run [OPTIONS] -- COMMAND [ARGS…]
//! box init -- COMMAND [ARGS…]
//! box unpack DIR LAYER.tar…
//! box help
//! ```

use std::fmt;
use std::path::PathBuf;

/// The hostname of a container that was given none.
pub const DEFAULT_HOSTNAME: &str = "box";

/// Where a container's cgroup is made unless `--cgroup-parent` says
/// otherwise: the root of the cgroup v2 tree.
pub const DEFAULT_CGROUP_PARENT: &str = "/sys/fs/cgroup";

/// The exit status of `box` when its own command line is wrong.
pub const EXIT_USAGE: i32 = 2;
/// The exit status of `box` when the container could not be set up. The
/// numbers 125, 126 and 127 are the ones Docker and the shells use.
pub const EXIT_RUNTIME: i32 = 125;
/// The command was found but could not be executed.
pub const EXIT_NOT_EXECUTABLE: i32 = 126;
/// The command was not found.
pub const EXIT_NOT_FOUND: i32 = 127;

/// What `box help` prints, and what follows the message of a usage error.
pub const USAGE: &str = "\
usage: box run [OPTIONS] -- COMMAND [ARGS…]
       box init -- COMMAND [ARGS…]
       box unpack DIR LAYER.tar…
       box help

Options of run:
  --rootfs DIR         the directory that becomes the container's /
  --overlay DIR        leave --rootfs untouched: what the container writes
                       goes to DIR/upper
  --bind SRC:DST       show the host's directory SRC at DST in the container
                       (may be given several times)
  --bind-ro SRC:DST    the same, read-only
  --hostname NAME      the container's hostname (default: box)
  --memory SIZE        the most memory it may use, in bytes or with K, M or G
                       (256M)
  --cpus N             the most processor time: 1.5 is one and a half cores
  --pids N             the most processes and threads
  --cgroup-parent DIR  where its cgroup is made (default: /sys/fs/cgroup)
  --init               run box's own init as PID 1, the command as its child
  --userns             also make a user namespace: root inside it only
";

/// The limits a container's cgroup enforces. `None` is no limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    /// The most memory, in bytes.
    pub memory: Option<u64>,
    /// The most processor time, in thousandths of a core: 1500 is one and
    /// a half cores.
    pub cpu_millis: Option<u32>,
    /// The most processes and threads.
    pub pids: Option<u32>,
}

impl Limits {
    /// Whether no limit is set at all (and so no cgroup is needed).
    pub fn is_empty(&self) -> bool {
        self.memory.is_none() && self.cpu_millis.is_none() && self.pids.is_none()
    }
}

/// A directory of the host shown inside the container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bind {
    /// The directory on the host. Absolute.
    pub source: PathBuf,
    /// Where it appears in the container. Absolute, with no `..` in it.
    pub target: PathBuf,
    /// Whether the container may only read it.
    pub read_only: bool,
}

/// Everything `box run` needs to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    /// The directory that becomes `/`. Without one the container keeps
    /// the host's files and is isolated in every other way.
    pub rootfs: Option<PathBuf>,
    /// The scratch directory of an overlay over `rootfs`.
    pub overlay: Option<PathBuf>,
    /// The host's directories shown inside, in the order given.
    pub binds: Vec<Bind>,
    pub hostname: String,
    pub limits: Limits,
    /// The directory the container's cgroup is made in.
    pub cgroup_parent: PathBuf,
    /// Whether box's init is PID 1 (otherwise the command is).
    pub init: bool,
    /// Whether a user namespace is made as well.
    pub userns: bool,
    /// The command and its arguments. Never empty.
    pub command: Vec<String>,
}

impl Spec {
    /// The specification of `box run -- COMMAND…` with no option given:
    /// no root filesystem, no overlay, no binds, the hostname
    /// [`DEFAULT_HOSTNAME`], no limits, the cgroup parent
    /// [`DEFAULT_CGROUP_PARENT`], no init and no user namespace.
    pub fn new(command: Vec<String>) -> Spec {
        Spec {
            rootfs: None,
            overlay: None,
            binds: Vec::new(),
            hostname: DEFAULT_HOSTNAME.to_owned(),
            limits: Limits::default(),
            cgroup_parent: PathBuf::from(DEFAULT_CGROUP_PARENT),
            init: false,
            userns: false,
            command,
        }
    }
}

/// What a command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invocation {
    /// `box run [OPTIONS] -- COMMAND [ARGS…]`
    Run(Spec),
    /// `box init -- COMMAND [ARGS…]`: the command and its arguments.
    Init(Vec<String>),
    /// `box unpack DIR LAYER.tar…`
    Unpack { root: PathBuf, layers: Vec<PathBuf> },
    /// `box help`, `box --help` or `box -h`.
    Help,
}

/// Why a command line was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageError {
    /// Nothing at all was given.
    NoSubcommand,
    /// The first argument is not `run`, `init`, `unpack` or a help flag.
    UnknownSubcommand(String),
    /// An argument before `--` that is not an option of the subcommand.
    /// Holds the argument as it was typed.
    UnknownOption(String),
    /// An option that takes a value was last, or was followed by an
    /// argument that starts with `--`. Holds the option.
    MissingValue(String),
    /// An option's value does not mean anything.
    BadValue { option: String, value: String },
    /// An option that may be given once was given again. Holds the option.
    Repeated(String),
    /// `--overlay`, `--bind` or `--bind-ro` without `--rootfs`. Holds the
    /// option.
    NeedsRootfs(String),
    /// There is no `--`, or nothing after it.
    NoCommand,
    /// `box unpack` with too few arguments. Holds the name of the first
    /// missing one: `"DIR"` or `"LAYER"`.
    MissingArgument(String),
}

impl fmt::Display for UsageError {
    /// One line that names what was wrong, with the offending option or
    /// value in it as it was typed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UsageError::NoSubcommand => write!(f, "nothing to do"),
            UsageError::UnknownSubcommand(name) => write!(f, "there is no command {name}"),
            UsageError::UnknownOption(option) => write!(f, "{option} is not an option here"),
            UsageError::MissingValue(option) => write!(f, "{option} needs a value"),
            UsageError::BadValue { option, value } => {
                write!(f, "{value:?} is not a value {option} can take")
            }
            UsageError::Repeated(option) => write!(f, "{option} is given more than once"),
            UsageError::NeedsRootfs(option) => write!(f, "{option} needs --rootfs"),
            UsageError::NoCommand => write!(f, "no command: put it after --"),
            UsageError::MissingArgument(name) => write!(f, "{name} is missing"),
        }
    }
}

impl std::error::Error for UsageError {}

/// A size in bytes: decimal digits, then at most one of `K`, `M`, `G` in
/// either case, which multiply by 2¹⁰, 2²⁰ and 2³⁰ as Docker's `--memory`
/// does.
///
/// `None` for anything else: an empty text, a sign, a space, a fraction,
/// a longer suffix (`256MB`, `1Gi`), zero, or a size that does not fit in
/// a `u64`.
pub fn parse_size(text: &str) -> Option<u64> {
    let (digits, shift) = match text.as_bytes().last()? {
        b'k' | b'K' => (&text[..text.len() - 1], 10),
        b'm' | b'M' => (&text[..text.len() - 1], 20),
        b'g' | b'G' => (&text[..text.len() - 1], 30),
        _ => (text, 0),
    };
    let bytes = digits_only(digits)?.checked_mul(1 << shift)?;
    (bytes > 0).then_some(bytes)
}

/// A number of cores in thousandths: decimal digits, then optionally a
/// point and one to three more digits. `1.5` is 1500, `2` is 2000, `0.25`
/// is 250.
///
/// The answer is exact, so do not go through floating point: `0.29`
/// is 290, and 0.29 × 1000 in an `f64` is a little less than 290.
///
/// `None` for anything else (`.5`, `1.`, `1e3`, a sign, four decimals),
/// for less than 0.01 of a core, which is below the smallest quota the
/// kernel accepts, and for what does not fit in a `u32`.
pub fn parse_cpus(text: &str) -> Option<u32> {
    let (whole, fraction) = match text.split_once('.') {
        Some((_, "")) => return None,
        Some((whole, fraction)) => (whole, fraction),
        None => (text, ""),
    };
    if fraction.len() > 3 {
        return None;
    }
    let whole = u32::try_from(digits_only(whole)?).ok()?;
    let thousandths = match fraction {
        "" => 0,
        // "5" is five tenths: pad to three digits on the right.
        _ => u32::try_from(digits_only(&format!("{fraction:0<3}"))?).ok()?,
    };
    let millis = whole.checked_mul(1000)?.checked_add(thousandths)?;
    (millis >= 10).then_some(millis)
}

/// The number `text` spells, if it is one or more decimal digits and
/// nothing else. (`str::parse` alone would also take a leading `+`.)
fn digits_only(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// Whether `name` can be a hostname here: 1 to 64 bytes (the kernel's
/// limit), each an ASCII letter, a digit, `-` or `.`.
fn is_hostname(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

/// `SRC:DST` as a bind: exactly one colon, both sides absolute paths, and
/// no `..` in the target.
fn parse_bind(value: &str, read_only: bool) -> Option<Bind> {
    let (source, target) = value.split_once(':')?;
    if target.contains(':') || !source.starts_with('/') || !target.starts_with('/') {
        return None;
    }
    if target.split('/').any(|part| part == "..") {
        return None;
    }
    Some(Bind {
        source: PathBuf::from(source),
        target: PathBuf::from(target),
        read_only,
    })
}

/// Parse a command line: the arguments after the program's name.
///
/// The first argument chooses the subcommand.
///
/// **`run`**. Options come first, in any order, then `--`, then the
/// command. Everything after the first `--` belongs to the command, even
/// if it looks like an option or is another `--`.
///
/// - `--rootfs DIR`, `--overlay DIR`, `--hostname NAME`, `--memory SIZE`,
///   `--cpus N`, `--pids N`, `--cgroup-parent DIR` take the next argument
///   as their value, and may be given once.
/// - `--bind SRC:DST` and `--bind-ro SRC:DST` take a value and may be
///   given any number of times; the binds keep their order.
/// - `--init` and `--userns` take no value, and may be given once.
///
/// Errors, checked from left to right:
///
/// - an argument before `--` that is none of these:
///   [`UsageError::UnknownOption`] (so `--memory=1G` is one: only the
///   two-argument form is understood);
/// - a value that is missing because the option is last or the next
///   argument starts with `--`: [`UsageError::MissingValue`];
/// - an option given a second time: [`UsageError::Repeated`];
/// - a value that means nothing: [`UsageError::BadValue`]. That is a size
///   [`parse_size`] refuses, a count of cores [`parse_cpus`] refuses, a
///   `--pids` that is not decimal digits spelling 1 to 2³² − 1, a
///   hostname that is not 1 to 64 bytes of ASCII letters, digits, `-`
///   and `.`, an empty directory, or a bind that is not `SRC:DST` with
///   exactly one colon, two absolute paths and no `..` component in
///   `DST`.
///
/// Then, once the options are read:
///
/// - no `--`, or nothing after it: [`UsageError::NoCommand`];
/// - `--overlay`, or else the first bind, without `--rootfs`:
///   [`UsageError::NeedsRootfs`].
///
/// **`init`**. `init -- COMMAND [ARGS…]`. It has no options, so anything
/// before `--` is an [`UsageError::UnknownOption`], and a missing command
/// is [`UsageError::NoCommand`].
///
/// **`unpack`**. `unpack DIR LAYER…`: a directory and one or more
/// archives. An argument that starts with `--` is an
/// [`UsageError::UnknownOption`]; too few are
/// [`UsageError::MissingArgument`] of `"DIR"` or `"LAYER"`.
///
/// **`help`**, `--help` or `-h`: [`Invocation::Help`], whatever follows.
///
/// No argument at all is [`UsageError::NoSubcommand`]; any other first
/// argument is [`UsageError::UnknownSubcommand`].
pub fn parse_args<S: AsRef<str>>(args: &[S]) -> Result<Invocation, UsageError> {
    let args: Vec<&str> = args.iter().map(AsRef::as_ref).collect();
    let Some((&subcommand, rest)) = args.split_first() else {
        return Err(UsageError::NoSubcommand);
    };
    match subcommand {
        "run" => parse_run(rest).map(Invocation::Run),
        "init" => match rest.split_first() {
            Some((&"--", command)) if !command.is_empty() => Ok(Invocation::Init(owned(command))),
            Some((&"--", _)) | None => Err(UsageError::NoCommand),
            Some((other, _)) => Err(UsageError::UnknownOption((*other).to_owned())),
        },
        "unpack" => {
            if let Some(option) = rest.iter().find(|arg| arg.starts_with("--")) {
                return Err(UsageError::UnknownOption((*option).to_owned()));
            }
            match rest.split_first() {
                None => Err(UsageError::MissingArgument("DIR".to_owned())),
                Some((_, [])) => Err(UsageError::MissingArgument("LAYER".to_owned())),
                Some((root, layers)) => Ok(Invocation::Unpack {
                    root: PathBuf::from(root),
                    layers: layers.iter().map(PathBuf::from).collect(),
                }),
            }
        }
        "help" | "--help" | "-h" => Ok(Invocation::Help),
        other => Err(UsageError::UnknownSubcommand(other.to_owned())),
    }
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

/// The arguments of `run`, after the word itself.
fn parse_run(args: &[&str]) -> Result<Spec, UsageError> {
    let mut spec = Spec::new(Vec::new());
    // The options seen so far that may be given once.
    let mut seen: Vec<&str> = Vec::new();
    // The option of the first bind, for the error that needs it.
    let mut first_bind: Option<&str> = None;
    let mut command: Option<&[&str]> = None;

    let mut at = 0;
    while at < args.len() {
        let option = args[at];
        at += 1;
        if option == "--" {
            command = Some(&args[at..]);
            break;
        }
        let takes_value = match option {
            "--rootfs" | "--overlay" | "--hostname" | "--memory" | "--cpus" | "--pids"
            | "--cgroup-parent" | "--bind" | "--bind-ro" => true,
            "--init" | "--userns" => false,
            _ => return Err(UsageError::UnknownOption(option.to_owned())),
        };
        let value = if takes_value {
            match args.get(at) {
                Some(value) if !value.starts_with("--") => {
                    at += 1;
                    *value
                }
                _ => return Err(UsageError::MissingValue(option.to_owned())),
            }
        } else {
            ""
        };
        if option != "--bind" && option != "--bind-ro" {
            if seen.contains(&option) {
                return Err(UsageError::Repeated(option.to_owned()));
            }
            seen.push(option);
        }

        let bad = || UsageError::BadValue {
            option: option.to_owned(),
            value: value.to_owned(),
        };
        let directory = || (!value.is_empty()).then(|| PathBuf::from(value));
        match option {
            "--rootfs" => spec.rootfs = Some(directory().ok_or_else(bad)?),
            "--overlay" => spec.overlay = Some(directory().ok_or_else(bad)?),
            "--cgroup-parent" => spec.cgroup_parent = directory().ok_or_else(bad)?,
            "--hostname" if is_hostname(value) => value.clone_into(&mut spec.hostname),
            "--hostname" => return Err(bad()),
            "--memory" => spec.limits.memory = Some(parse_size(value).ok_or_else(bad)?),
            "--cpus" => spec.limits.cpu_millis = Some(parse_cpus(value).ok_or_else(bad)?),
            "--pids" => {
                let pids = digits_only(value)
                    .and_then(|n| u32::try_from(n).ok())
                    .filter(|n| *n > 0);
                spec.limits.pids = Some(pids.ok_or_else(bad)?);
            }
            "--bind" | "--bind-ro" => {
                let bind = parse_bind(value, option == "--bind-ro").ok_or_else(bad)?;
                spec.binds.push(bind);
                first_bind.get_or_insert(option);
            }
            "--init" => spec.init = true,
            "--userns" => spec.userns = true,
            _ => unreachable!("every option was matched above"),
        }
    }

    match command {
        Some(command) if !command.is_empty() => spec.command = owned(command),
        _ => return Err(UsageError::NoCommand),
    }
    if spec.rootfs.is_none() {
        let needs = spec.overlay.as_ref().map(|_| "--overlay").or(first_bind);
        if let Some(option) = needs {
            return Err(UsageError::NeedsRootfs(option.to_owned()));
        }
    }
    Ok(spec)
}
