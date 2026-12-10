//! Milestone 1: a reader of the Standard Workload Format.
//!
//! The format is the Parallel Workloads Archive's, version 2.2
//! (<https://www.cs.huji.ac.il/labs/parallel/workload/swf.html>): one job
//! a line, 18 fields separated by whitespace, `-1` for a field the log
//! does not know, and comment lines that start with `;`. The first
//! comments are a header of `;Label: Value` lines.
//!
//! The rules this reader keeps, which the tests check:
//!
//! - a line that is empty or only whitespace is skipped;
//! - a line whose first character other than whitespace is `;` is a
//!   comment; if the rest, trimmed, is `Label: Value` with a label that is
//!   not empty and holds no whitespace, the pair (label, value trimmed)
//!   goes into [`Trace::header`], in order; other comments are ignored;
//! - any other line must have exactly 18 fields, else
//!   [`SwfErrorKind::Fields`] with the number found;
//! - a field is a number: an optional `-`, one or more ASCII digits, and
//!   optionally a `.` followed by zero or more digits. Anything else
//!   (`1e3`, `nan`, `+5`, `.5`, `0x10`) is [`SwfErrorKind::NotANumber`],
//!   and so is a whole part too large for a `u64`;
//! - the format allows fractions in time fields; every field is rounded to
//!   the nearest whole number, a half rounding up (`12.5` is 13, `12.49`
//!   is 12), from its first decimal digit only;
//! - a field that rounds to -1 is unknown (`None`); any other negative
//!   field, `-0` included, is [`SwfErrorKind::Negative`];
//! - the job number (field 1) must be known: else
//!   [`SwfErrorKind::MissingJobNumber`];
//! - errors name the line, counted from 1, and the field, counted from 1
//!   as the format numbers them; the reader stops at the first error and
//!   never panics.

use crate::Time;
use crate::model::Job;

/// One line of a trace: the 18 fields of SWF version 2.2, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    /// 1. Job number.
    pub job: u64,
    /// 2. Submit time, in seconds from the start of the log.
    pub submit: Option<u64>,
    /// 3. Wait time.
    pub wait: Option<u64>,
    /// 4. Run time.
    pub run: Option<u64>,
    /// 5. Number of allocated processors.
    pub alloc_procs: Option<u64>,
    /// 6. Average CPU time used.
    pub cpu: Option<u64>,
    /// 7. Used memory, KB a processor.
    pub used_mem: Option<u64>,
    /// 8. Requested number of processors.
    pub req_procs: Option<u64>,
    /// 9. Requested time: the user's estimate, the limit backfill uses.
    pub req_time: Option<u64>,
    /// 10. Requested memory, KB a processor.
    pub req_mem: Option<u64>,
    /// 11. Status: 1 completed, 0 failed, 5 cancelled, 2 to 4 partial runs.
    pub status: Option<u64>,
    /// 12. User id.
    pub user: Option<u64>,
    /// 13. Group id.
    pub group: Option<u64>,
    /// 14. Executable (application) number.
    pub executable: Option<u64>,
    /// 15. Queue number.
    pub queue: Option<u64>,
    /// 16. Partition number.
    pub partition: Option<u64>,
    /// 17. Preceding job number.
    pub preceding: Option<u64>,
    /// 18. Think time from the preceding job.
    pub think: Option<u64>,
}

/// A whole trace.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Trace {
    /// The `;Label: Value` header comments, in order.
    pub header: Vec<(String, String)>,
    pub records: Vec<Record>,
}

/// What is wrong with a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwfErrorKind {
    /// Not 18 fields: the number found.
    Fields(usize),
    /// The field (from 1) is not a number.
    NotANumber(usize),
    /// The field (from 1) is negative and not -1.
    Negative(usize),
    /// The job number is -1.
    MissingJobNumber,
}

/// An error, and the line (from 1) where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwfError {
    pub line: usize,
    pub kind: SwfErrorKind,
}

/// A field's value: `Ok(Some(n))`, `Ok(None)` for -1, or what is wrong.
fn field(text: &str, at: usize) -> Result<Option<u64>, SwfErrorKind> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, fraction) = match digits.split_once('.') {
        Some((w, f)) => (w, f),
        None => (digits, ""),
    };
    let all_digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !all_digits(whole) || !all_digits(fraction) {
        return Err(SwfErrorKind::NotANumber(at));
    }
    let mut value: u64 = whole.parse().map_err(|_| SwfErrorKind::NotANumber(at))?;
    if fraction.as_bytes().first().is_some_and(|&b| b >= b'5') {
        value = value.checked_add(1).ok_or(SwfErrorKind::NotANumber(at))?;
    }
    match (negative, value) {
        (false, v) => Ok(Some(v)),
        (true, 1) => Ok(None),
        (true, _) => Err(SwfErrorKind::Negative(at)),
    }
}

/// The header pair a comment line holds, if it holds one.
fn header(comment: &str) -> Option<(String, String)> {
    let (label, value) = comment.trim().split_once(':')?;
    let label = label.trim();
    if label.is_empty() || label.chars().any(char::is_whitespace) {
        return None;
    }
    Some((label.to_owned(), value.trim().to_owned()))
}

/// Reads a whole trace.
pub fn parse(text: &str) -> Result<Trace, SwfError> {
    let mut trace = Trace::default();
    for (at, line) in text.lines().enumerate() {
        let error = |kind| SwfError { line: at + 1, kind };
        let trimmed = line.trim_start();
        if trimmed.trim().is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix(';') {
            trace.header.extend(header(comment));
            continue;
        }
        let words: Vec<&str> = trimmed.split_whitespace().collect();
        if words.len() != 18 {
            return Err(error(SwfErrorKind::Fields(words.len())));
        }
        let mut f = [None; 18];
        for (k, word) in words.iter().enumerate() {
            f[k] = field(word, k + 1).map_err(error)?;
        }
        let job = f[0].ok_or_else(|| error(SwfErrorKind::MissingJobNumber))?;
        trace.records.push(Record {
            job,
            submit: f[1],
            wait: f[2],
            run: f[3],
            alloc_procs: f[4],
            cpu: f[5],
            used_mem: f[6],
            req_procs: f[7],
            req_time: f[8],
            req_mem: f[9],
            status: f[10],
            user: f[11],
            group: f[12],
            executable: f[13],
            queue: f[14],
            partition: f[15],
            preceding: f[16],
            think: f[17],
        });
    }
    Ok(trace)
}

/// The jobs of a trace, for a cluster whose nodes have `cores_per_node`
/// cores, and the number of records skipped.
///
/// A record becomes a job of the partition `batch`, named `j<number>`,
/// with id = its job number, submit = its submit time, run = its run time,
/// user `u<user id>` and account `g<group id>` (`u0` and `g0` when they are
/// unknown), and no memory or GPUs. Its processors P are the requested
/// number, or the allocated number when that is unknown; it takes
/// ceil(P / `cores_per_node`) nodes and ceil(P / nodes) cores on each. Its
/// limit is the requested time if that is known and above 0, else none
/// (the partition decides). A record is skipped when its submit time, run
/// time or processors are unknown, when it has 0 processors, when it was
/// cancelled (status 5) with a run time of 0, or when it is one partial
/// execution of a job (status 2, 3 or 4): the format's page says that "for
/// workload studies, only the single-line summary of the job should be
/// used, as identified by a code of 0 or 1".
pub fn to_jobs(trace: &Trace, cores_per_node: u32) -> (Vec<Job>, usize) {
    let per_node = u64::from(cores_per_node.max(1));
    let mut jobs = Vec::new();
    let mut skipped = 0;
    for r in &trace.records {
        let procs = r.req_procs.or(r.alloc_procs);
        let (Some(submit), Some(run), Some(procs)) = (r.submit, r.run, procs) else {
            skipped += 1;
            continue;
        };
        let partial = matches!(r.status, Some(2..=4));
        if procs == 0 || partial || (r.status == Some(5) && run == 0) {
            skipped += 1;
            continue;
        }
        let nodes = procs.div_ceil(per_node);
        let cores = procs.div_ceil(nodes);
        let (Ok(nodes), Ok(cores)) = (u32::try_from(nodes), u32::try_from(cores)) else {
            skipped += 1;
            continue;
        };
        let limit: Option<Time> = r.req_time.filter(|&t| t > 0);
        let mut job = Job::new(r.job, submit, nodes, 1, run)
            .cores(cores)
            .by(
                &format!("g{}", r.group.unwrap_or(0)),
                &format!("u{}", r.user.unwrap_or(0)),
            )
            .named(&format!("j{}", r.job));
        job.limit = limit;
        jobs.push(job);
    }
    (jobs, skipped)
}
