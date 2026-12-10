//! Milestone 8: the plan, printed as `squeue --start` prints it.
//!
//! The `squeue` page of Slurm 26.11: `--start` is "equivalent to the
//! following options: `--format="%.18i %.9P %.8j %.8u %.2t  %.19S %.6D
//! %20Y %R"`, `--sort=S` and `--states=PENDING`". The headers are those of
//! `src/squeue/print.c` at tag `slurm-26-11-0-1`: `JOBID`, `PARTITION`,
//! `NAME`, `USER`, `ST`, `START_TIME`, `NODES`, `SCHEDNODES`,
//! `NODELIST(REASON)`.
//!
//! How each field is written, from `_print_str` in that file: a field with
//! a dot (`%.18i`) is right-justified to its width and cut to its first
//! `width` characters if longer; `%20Y` is left-justified, cut to 20 and
//! padded with spaces to 20; `%R` is written whole. The fields are
//! separated as in the format: one space, and two before `START_TIME`.
//! Each line ends with a newline, and there are no trailing spaces except
//! the padding of `SCHEDNODES`.
//!
//! The rows, one for each job that has arrived and not started:
//!
//! - `JOBID` its id, `PARTITION`, `NAME` and `USER` its own, `ST` `PD`,
//!   `NODES` the nodes it asked for;
//! - `START_TIME` the start of the reservation it holds, as
//!   [`dates::iso`](crate::dates::iso) of `origin` + that time, or `N/A`
//!   if it holds none (as `squeue` prints a time of 0);
//! - `SCHEDNODES` the nodes of that reservation as a [`hostlist`], or
//!   `(null)` if none (what C's `printf` prints for a null string on
//!   glibc, which is what `squeue` hands it);
//! - `NODELIST(REASON)`: `(Resources)` for the first job of its partition
//!   in queue order, `(Priority)` for the others: the simulator's rule
//!   for the two reasons the `squeue` page defines as "The job is waiting
//!   for resources to become available" and "One or more higher priority
//!   jobs exist for this partition or advanced reservation".
//!
//! Sorted by start time, jobs with `N/A` last, ties by job id.

use crate::Time;
use crate::dates;
use crate::sim::Sim;

/// Node names written the way Slurm's hostlists write them: names that
/// end in a number and share the part before it are grouped, sorted by
/// that number, consecutive numbers become a range, and a group of more
/// than one name is written `prefix[a-b,c]`. Groups appear in the order
/// of their first name sorted by (prefix, number); a name with no number
/// at its end stands alone. `n1 n2 n3 n7` is `n[1-3,7]`; `n7` is `n7`;
/// `c1 g1 g2` is `c1,g[1-2]`. Numbers are assumed to have no leading
/// zeros. An empty list is the empty string.
pub fn hostlist(names: &[&str]) -> String {
    todo!()
}

/// The plan of `sim`, now, as `squeue --start` prints it, with the
/// simulation's time 0 at the Unix time `origin`.
pub fn start_table(sim: &Sim, origin: i64) -> String {
    todo!()
}
