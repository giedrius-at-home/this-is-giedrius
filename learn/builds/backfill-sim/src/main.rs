//! GIVEN: the program. You do not write this file; it works once the
//! milestones it uses pass.
//!
//! ```text
//! backfill-sim gen [--seed 42] [--jobs 2000] [--nodes 32] [--cores 64] [--gap 2400]
//! backfill-sim run --trace FILE [--policy replan] [--nodes 32] [--cores 64]
//!                  [--limits given|honest|doubled] [--interval 30] [--window 1440]
//!                  [--resolution 60] [--depth 500] [--start-at SECONDS] [--origin UNIX]
//! backfill-sim measure [--seed 42] [--jobs 2000]
//! backfill-sim share [--half-life-days 7] [--days 30] [--seed 42]
//! ```
//!
//! `gen` writes a generated workload as SWF to standard output. `run` reads
//! a trace onto a uniform cluster with one partition, `batch`, runs it, and
//! prints a summary; with `--start-at` it first prints the plan at that
//! second in the shape of `squeue --start`. `measure` and `share` take the
//! build's measurements (see `README.md`).

use std::collections::BTreeMap;
use std::process::ExitCode;

use backfill::workload::{self, Limits, Workload};
use backfill::{
    Account, Cluster, Config, Job, Policy, PriorityConfig, Sim, Summary, Weights, summarise, swf,
};

const USAGE: &str = "usage:
  backfill-sim gen [--seed 42] [--jobs 2000] [--nodes 32] [--cores 64] [--gap 2400]
  backfill-sim run --trace FILE [--policy replan] [--nodes 32] [--cores 64]
                   [--limits given|honest|doubled] [--interval 30] [--window 1440]
                   [--resolution 60] [--depth 500] [--start-at SECONDS] [--origin UNIX]
  backfill-sim measure [--seed 42] [--jobs 2000]
  backfill-sim share [--half-life-days 7] [--days 30] [--seed 42]";

/// The options after the command, as `--name value` pairs.
struct Options(BTreeMap<String, String>);

impl Options {
    fn parse(args: &[String]) -> Result<Options, String> {
        let mut map = BTreeMap::new();
        let mut it = args.iter();
        while let Some(name) = it.next() {
            let key = name
                .strip_prefix("--")
                .ok_or_else(|| format!("expected an option, found {name:?}"))?;
            let value = it.next().ok_or_else(|| format!("{name} needs a value"))?;
            map.insert(key.to_owned(), value.clone());
        }
        Ok(Options(map))
    }

    fn text(&self, name: &str, default: &str) -> String {
        self.0
            .get(name)
            .cloned()
            .unwrap_or_else(|| default.to_owned())
    }

    fn number(&self, name: &str, default: u64) -> Result<u64, String> {
        match self.0.get(name) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .map_err(|_| format!("--{name} {v:?} is not a number")),
        }
    }
}

fn limits(name: &str) -> Result<Limits, String> {
    match name {
        "given" => Ok(Limits::Given),
        "honest" => Ok(Limits::Honest),
        "doubled" => Ok(Limits::Doubled),
        _ => Err(format!("--limits {name:?}: given, honest or doubled")),
    }
}

/// Runs `jobs` on `cluster` under `config`; refused jobs are counted.
fn simulate(cluster: &Cluster, config: &Config, jobs: &[Job]) -> (Sim, usize) {
    let mut sim = Sim::new(cluster.clone(), config.clone());
    let refused = jobs
        .iter()
        .filter(|job| sim.submit((*job).clone()).is_err())
        .count();
    sim.run();
    (sim, refused)
}

fn summary_line(s: &Summary) -> String {
    format!(
        "{} jobs ({} timeouts, {} unfinished); mean wait {:.0} s, max wait {} s; mean response {:.0} s; mean bounded slowdown {:.2}; utilisation {:.1}%; makespan {} s",
        s.jobs,
        s.timeouts,
        s.unfinished,
        s.mean_wait,
        s.max_wait,
        s.mean_response,
        s.mean_bsld,
        100.0 * s.utilisation,
        s.makespan
    )
}

fn gen_command(o: &Options) -> Result<(), String> {
    let spec = Workload {
        jobs: o.number("jobs", 2000)? as usize,
        nodes: o.number("nodes", 32)? as u32,
        cores: o.number("cores", 64)? as u32,
        mean_gap: o.number("gap", 2400)?,
        ..Workload::default()
    };
    let seed = o.number("seed", 42)?;
    let jobs = workload::generate(&spec, seed);
    print!(
        "{}",
        workload::to_swf(&jobs, &format!("seed {seed}, {spec:?}"))
    );
    Ok(())
}

fn run_command(o: &Options) -> Result<(), String> {
    let path = o.0.get("trace").ok_or("run needs --trace FILE")?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let trace = swf::parse(&text).map_err(|e| format!("{path}: line {}: {:?}", e.line, e.kind))?;
    let cores = o.number("cores", 64)? as u32;
    let (jobs, skipped) = swf::to_jobs(&trace, cores);
    let jobs = workload::with_limits(&jobs, limits(&o.text("limits", "given"))?);
    let cluster = Cluster::uniform(o.number("nodes", 32)? as usize, cores, 0, 0);
    let policy = o.text("policy", "replan");
    let config = Config {
        policy: Policy::parse(&policy).ok_or_else(|| format!("--policy {policy:?}"))?,
        bf_interval: o.number("interval", 30)?,
        bf_window: o.number("window", 1440)?,
        bf_resolution: o.number("resolution", 60)?,
        bf_max_job_test: o.number("depth", 500)? as usize,
        ..Config::default()
    };
    let mut sim = Sim::new(cluster.clone(), config);
    let mut refused = 0;
    for job in jobs {
        if sim.submit(job).is_err() {
            refused += 1;
        }
    }
    if let Some(at) = o.0.get("start-at") {
        let at = at.parse().map_err(|_| "--start-at needs seconds")?;
        sim.run_until(at);
        let origin = o.number("origin", 0)? as i64;
        print!("{}", backfill::squeue::start_table(&sim, origin));
    }
    sim.run();
    println!("{policy}: {skipped} records skipped, {refused} refused");
    println!("{}", summary_line(&summarise(&sim.records(), &cluster)));
    Ok(())
}

fn measure_command(o: &Options) -> Result<(), String> {
    let spec = Workload {
        jobs: o.number("jobs", 2000)? as usize,
        ..Workload::default()
    };
    let seed = o.number("seed", 42)?;
    let jobs = workload::generate(&spec, seed);
    let cluster = Cluster::uniform(spec.nodes as usize, spec.cores, 0, 0);
    println!(
        "seed {seed}, {} jobs, {} nodes of {} cores, mean gap {} s; passes at events only (bf_interval=0), bf_resolution=60, bf_window=1440, bf_max_job_test=500",
        spec.jobs, spec.nodes, spec.cores, spec.mean_gap
    );
    // The work offered: the jobs' core-seconds over the cluster's, from
    // the first submission to the last.
    let work: u64 = jobs
        .iter()
        .map(|j| u64::from(j.nodes) * u64::from(j.cores) * j.run)
        .sum();
    let first = jobs.iter().map(|j| j.submit).min().unwrap_or(0);
    let last = jobs.iter().map(|j| j.submit).max().unwrap_or(0);
    let span = (last - first).max(1) * cluster.total_cores();
    println!(
        "the jobs offer {:.1}% of the cores' time from the first submission to the last",
        100.0 * work as f64 / span as f64
    );
    println!(
        "{:>8} {:>13} {:>12} {:>10} {:>12} {:>11}",
        "limits", "policy", "mean wait s", "mean bsld", "utilisation", "makespan s"
    );
    for (name, l) in [
        ("honest", Limits::Honest),
        ("given", Limits::Given),
        ("doubled", Limits::Doubled),
    ] {
        let jobs = workload::with_limits(&jobs, l);
        for policy in [
            Policy::Fcfs,
            Policy::Easy,
            Policy::Conservative,
            Policy::Replan,
        ] {
            let config = Config {
                policy,
                bf_interval: 0,
                ..Config::default()
            };
            let (sim, _) = simulate(&cluster, &config, &jobs);
            let s = summarise(&sim.records(), &cluster);
            println!(
                "{name:>8} {:>13} {:>12.0} {:>10.2} {:>11.1}% {:>11}",
                policy.name(),
                s.mean_wait,
                s.mean_bsld,
                100.0 * s.utilisation,
                s.makespan
            );
        }
    }
    Ok(())
}

fn share_command(o: &Options) -> Result<(), String> {
    let days = o.number("days", 30)?;
    let half_life = o.number("half-life-days", 7)? * 86_400;
    let seed = o.number("seed", 42)?;
    // Account g1 offers twice the work of g2: at the generator's mean job
    // of about 2.3 million core-seconds, a gap of 2 900 s is about 0.8 of
    // what 16 nodes of 64 cores can do, and 5 800 s about 0.4.
    let stream = |seed: u64, gap: u64, account: &str, user: &str| -> Vec<Job> {
        let w = Workload {
            jobs: 100_000,
            nodes: 16,
            mean_gap: gap,
            ..Workload::default()
        };
        workload::generate(&w, seed)
            .into_iter()
            .take_while(|j| j.submit < days * 86_400)
            .map(|j| j.by(account, user))
            .collect()
    };
    let mut jobs = stream(seed, 2900, "g1", "u1");
    jobs.extend(stream(seed + 1, 5800, "g2", "u2"));
    jobs.sort_by_key(|j| (j.submit, j.id, j.account.clone()));
    for (k, job) in jobs.iter_mut().enumerate() {
        job.id = k as u64 + 1;
    }
    let cluster = Cluster::uniform(16, 64, 0, 0);
    println!(
        "{} jobs over {days} days on 16 nodes of 64 cores: g1 offers twice g2's work; shares 50/50; Fair Tree",
        jobs.len()
    );
    for (label, weight) in [("no fair share", 0), ("fair share", 10_000)] {
        let config = Config {
            policy: Policy::Replan,
            bf_interval: 0,
            priority: PriorityConfig {
                weights: Weights {
                    age: 1000,
                    fairshare: weight,
                    ..Weights::default()
                },
                half_life,
                accounts: vec![
                    Account::new("g1", 50).user("u1", 1),
                    Account::new("g2", 50).user("u2", 1),
                ],
                ..PriorityConfig::default()
            },
            ..Config::default()
        };
        // The month, and not the backlog after it.
        let end = days * 86_400;
        let mut sim = Sim::new(cluster.clone(), config);
        for job in &jobs {
            sim.submit(job.clone())
                .map_err(|e| format!("job {}: {e:?}", job.id))?;
        }
        sim.run_until(end);
        // Core-seconds each account held within the month; a job still
        // running at its end counts up to it.
        let mut held: BTreeMap<String, f64> = BTreeMap::new();
        for r in sim.records() {
            if let Some(s) = r.start {
                let inside = r.end.unwrap_or(end).min(end).saturating_sub(s.min(end));
                *held.entry(r.job.account.clone()).or_insert(0.0) += r.cores as f64 * inside as f64;
            }
        }
        let total: f64 = held.values().sum();
        let share = |a: &str| 100.0 * held.get(a).copied().unwrap_or(0.0) / total.max(1.0);
        let busy = 100.0 * total / (cluster.total_cores() as f64 * end as f64);
        println!(
            "half-life {} d, {label}: g1 {:.1}%, g2 {:.1}% of the core-seconds used; the cores {busy:.1}% busy",
            half_life / 86_400,
            share("g1"),
            share("g2")
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let result = Options::parse(rest).and_then(|o| match command.as_str() {
        "gen" => gen_command(&o),
        "run" => run_command(&o),
        "measure" => measure_command(&o),
        "share" => share_command(&o),
        _ => Err(USAGE.to_owned()),
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
