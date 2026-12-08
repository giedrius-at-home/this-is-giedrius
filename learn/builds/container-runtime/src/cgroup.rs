//! Milestone 2: a control group and its limits.
//!
//! A cgroup (version 2) is a directory under `/sys/fs/cgroup`. The kernel
//! fills it with files; a limit is set by writing text to one of them, a
//! process is put in the group by writing its number to `cgroup.procs`,
//! and the group is removed with `rmdir` once no process is left in it.
//! So this whole module is file operations, and all of it works just as
//! well on a plain directory, which is how most of its tests run.
//!
//! The reference is the kernel's own page, *Control Group v2*
//! (`Documentation/admin-guide/cgroup-v2.rst`).

use std::io;
use std::path::{Path, PathBuf};

use crate::spec::Limits;

/// The period of the CPU limit, in microseconds: the kernel's default,
/// and the one Docker uses. A group may run for its quota in each period.
pub const CPU_PERIOD_US: u64 = 100_000;

/// The text of `cpu.max` for `millis` thousandths of a core: the quota
/// and the period in microseconds with one space between, and no line
/// ending. One and a half cores is `150000 100000`.
pub fn cpu_max(millis: u32) -> String {
    todo!("milestone 2: the quota and the period")
}

/// The files to write for `limits`, with the exact text of each, in this
/// order and leaving out what has no limit:
///
/// - `memory.max`: the bytes in decimal;
/// - `memory.swap.max`: `0`, whenever there is a memory limit. Without
///   it a group over its limit is first pushed out to swap, and a limit
///   on memory would only be a limit on speed;
/// - `cpu.max`: see [`cpu_max`];
/// - `pids.max`: the count in decimal.
pub fn limit_files(limits: &Limits) -> Vec<(&'static str, String)> {
    todo!("milestone 2: the files of the limits and their texts")
}

/// The controllers `limits` needs, in the order `cpu`, `memory`, `pids`.
/// A group has the file `memory.max` only if its parent hands the memory
/// controller down.
pub fn controllers(limits: &Limits) -> Vec<&'static str> {
    todo!("milestone 2: the controllers the limits need")
}

/// The counters of a group's `memory.events` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MemoryEvents {
    /// Times the group was reclaimed from although under its `memory.low`.
    pub low: u64,
    /// Times the group was throttled for passing `memory.high`.
    pub high: u64,
    /// Times the group reached `memory.max` and had to give memory back.
    pub max: u64,
    /// Times that giving back was not enough: the group was out of memory.
    pub oom: u64,
    /// Processes of the group the out-of-memory killer has killed.
    pub oom_kill: u64,
}

/// Read the text of `memory.events`: lines of a name, a space and a
/// number. A counter the text does not have is 0. A line with a name
/// this struct has no field for is skipped (newer kernels add some), and
/// so is a line that is not a name and a number.
pub fn parse_memory_events(text: &str) -> MemoryEvents {
    todo!("milestone 2: read the counters of memory.events")
}

/// Make sure the cgroup `parent` hands each of `wanted` down to its
/// children.
///
/// `parent/cgroup.subtree_control` lists the controllers handed down
/// already, separated by spaces. If one or more of `wanted` are not in
/// it, write them to that file in one write, each with a `+` before it
/// and a space between, in the order they have in `wanted`:
/// `+cpu +pids`. If all are there, write nothing.
///
/// The kernel refuses the write (with "device or resource busy") when
/// `parent` itself has processes in it and is not the root of the tree:
/// a cgroup either holds processes or hands controllers to children, not
/// both. Pass every error on.
pub fn enable_controllers(parent: &Path, wanted: &[&str]) -> io::Result<()> {
    todo!("milestone 2: hand the missing controllers down")
}

/// One cgroup: a directory this runtime made, and removes again.
#[derive(Debug)]
pub struct Cgroup {
    path: PathBuf,
}

impl Cgroup {
    /// Make the cgroup `name` in the directory `parent`.
    ///
    /// `name` must be one plain component of a path: not empty, not `.`
    /// or `..`, and with no `/` in it. Anything else is an error of kind
    /// [`io::ErrorKind::InvalidInput`], and nothing is made.
    ///
    /// Only the one directory is made. A `parent` that is not there is an
    /// error, and so is a `name` that is there already: two containers
    /// must never share a cgroup.
    pub fn create(parent: &Path, name: &str) -> io::Result<Cgroup> {
        todo!("milestone 2: make the cgroup's directory")
    }

    /// The cgroup's directory.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Write every file of [`limit_files`] into the cgroup, each with one
    /// write.
    pub fn apply(&self, limits: &Limits) -> io::Result<()> {
        todo!("milestone 2: write the limits")
    }

    /// Move the process `pid` into the cgroup: write its number, in
    /// decimal, to `cgroup.procs`. Its threads come with it, and so will
    /// every child it has from then on.
    pub fn add(&self, pid: u32) -> io::Result<()> {
        todo!("milestone 2: put a process in the cgroup")
    }

    /// The processes in the cgroup: the numbers in `cgroup.procs`, one on
    /// each line, in the file's order.
    pub fn pids(&self) -> io::Result<Vec<u32>> {
        todo!("milestone 2: the processes in the cgroup")
    }

    /// The counters of the cgroup's `memory.events`.
    pub fn memory_events(&self) -> io::Result<MemoryEvents> {
        todo!("milestone 2: read the cgroup's memory.events")
    }

    /// Kill every process in the cgroup: write `1` to `cgroup.kill`
    /// (Linux 5.14 and later).
    pub fn kill(&self) -> io::Result<()> {
        todo!("milestone 2: kill what is in the cgroup")
    }

    /// Remove the cgroup: `rmdir` on its directory, and nothing more.
    ///
    /// The kernel refuses while a process is still in the group. Never
    /// delete what is inside the directory: in a real cgroup the files
    /// are the kernel's and go with it, and anywhere else they are not
    /// yours to delete.
    pub fn remove(&self) -> io::Result<()> {
        todo!("milestone 2: remove the cgroup")
    }
}
