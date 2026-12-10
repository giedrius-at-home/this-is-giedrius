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
    let mut parsed: Vec<(&str, Option<u64>, &str)> = names
        .iter()
        .map(|name| {
            let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
            let (prefix, number) = name.split_at(name.len() - digits);
            (prefix, number.parse().ok(), *name)
        })
        .collect();
    parsed.sort();
    parsed.dedup();
    let mut groups: Vec<String> = Vec::new();
    let mut i = 0;
    while i < parsed.len() {
        let (prefix, number, name) = parsed[i];
        if number.is_none() {
            groups.push(name.to_owned());
            i += 1;
            continue;
        }
        let numbers: Vec<u64> = parsed[i..]
            .iter()
            .take_while(|(p, n, _)| *p == prefix && n.is_some())
            .filter_map(|(_, n, _)| *n)
            .collect();
        i += numbers.len();
        if numbers.len() == 1 {
            groups.push(name.to_owned());
            continue;
        }
        let mut ranges: Vec<String> = Vec::new();
        let mut k = 0;
        while k < numbers.len() {
            let run = numbers[k..]
                .iter()
                .enumerate()
                .take_while(|&(j, &n)| n == numbers[k] + j as u64)
                .count();
            ranges.push(if run == 1 {
                numbers[k].to_string()
            } else {
                format!("{}-{}", numbers[k], numbers[k + run - 1])
            });
            k += run;
        }
        groups.push(format!("{prefix}[{}]", ranges.join(",")));
    }
    groups.join(",")
}

/// `text` right-justified to `width`, cut to its first `width` characters.
fn right(text: &str, width: usize) -> String {
    let cut: String = text.chars().take(width).collect();
    format!("{cut:>width$}")
}

/// `text` left-justified to `width`, cut to its first `width` characters.
fn left(text: &str, width: usize) -> String {
    let cut: String = text.chars().take(width).collect();
    format!("{cut:<width$}")
}

/// One line of the table.
fn line(fields: [&str; 9]) -> String {
    let [id, part, name, user, st, start, nodes, sched, reason] = fields;
    format!(
        "{} {} {} {} {}  {} {} {} {reason}\n",
        right(id, 18),
        right(part, 9),
        right(name, 8),
        right(user, 8),
        right(st, 2),
        right(start, 19),
        right(nodes, 6),
        left(sched, 20),
    )
}

/// The plan of `sim`, now, as `squeue --start` prints it, with the
/// simulation's time 0 at the Unix time `origin`.
pub fn start_table(sim: &Sim, origin: i64) -> String {
    let queue = sim.queue();
    let mut first_of: Vec<&str> = Vec::new();
    let mut rows: Vec<(Option<Time>, u64, [String; 9])> = Vec::new();
    for id in &queue {
        let Some(r) = sim.job(*id) else { continue };
        let job = &r.job;
        let reason = if first_of.contains(&job.partition.as_str()) {
            "(Priority)"
        } else {
            first_of.push(&job.partition);
            "(Resources)"
        };
        let start = r
            .planned
            .map_or("N/A".to_owned(), |t| dates::iso(origin + t as i64));
        let names: Vec<&str> = r
            .planned_nodes
            .iter()
            .map(|&n| sim.cluster().nodes[n].name.as_str())
            .collect();
        let sched = if names.is_empty() {
            "(null)".to_owned()
        } else {
            hostlist(&names)
        };
        rows.push((
            r.planned,
            job.id,
            [
                job.id.to_string(),
                job.partition.clone(),
                job.name.clone(),
                job.user.clone(),
                "PD".to_owned(),
                start,
                job.nodes.to_string(),
                sched,
                reason.to_owned(),
            ],
        ));
    }
    rows.sort_by_key(|(t, id, _)| (t.is_none(), *t, *id));
    let mut out = line([
        "JOBID",
        "PARTITION",
        "NAME",
        "USER",
        "ST",
        "START_TIME",
        "NODES",
        "SCHEDNODES",
        "NODELIST(REASON)",
    ]);
    for (_, _, fields) in &rows {
        out.push_str(&line(std::array::from_fn(|k| fields[k].as_str())));
    }
    out
}
