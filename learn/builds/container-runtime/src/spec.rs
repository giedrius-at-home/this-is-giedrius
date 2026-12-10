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
        todo!("milestone 1: whether no limit is set")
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
        todo!("milestone 1: the specification with every default")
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
        todo!("milestone 1: one line for each kind of usage error")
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
    todo!("milestone 1: a size in bytes, with K, M or G")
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
    todo!("milestone 1: a number of cores, in thousandths")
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
    todo!("milestone 1: parse the command line")
}
