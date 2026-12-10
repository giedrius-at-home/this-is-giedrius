//! budget: an objective's indicator, error budget and burn rate between
//! two scrapes of `serve`'s `/metrics`.
//!
//! Counters only grow, so what happened between the scrapes is the second
//! value minus the first. Good requests are, by default, those answered
//! without a 5xx code (availability); with `--within S`, those answered
//! with 200 within S seconds, which must be one of the histogram's bounds
//! (latency). The budget is the share of requests the objective lets be
//! bad; the burn rate is the error ratio divided by that share.

use std::collections::BTreeMap;

use capstone_lab::arg;

/// Every sample of a scrape, by its name and labels.
fn read(path: &str) -> BTreeMap<String, f64> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("cannot read {path}: {e}");
        std::process::exit(1);
    });
    text.lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.rsplit_once(' '))
        .filter_map(|(series, value)| Some((series.to_owned(), value.parse().ok()?)))
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 || args[0].starts_with("--") || args[1].starts_with("--") {
        eprintln!(
            "usage: budget BEFORE AFTER [--objective PERCENT] [--within SECONDS] [--period REQUESTS]"
        );
        std::process::exit(2);
    }
    let (before, after) = (read(&args[0]), read(&args[1]));
    let objective = arg(&args, "--objective", 99.5f64) / 100.0;
    let within = arg(&args, "--within", 0.0f64);
    let period = arg(&args, "--period", 0.0f64);

    // What each counter grew by between the scrapes.
    let grew = |series: &str| -> f64 {
        let (a, b) = (
            before.get(series).copied().unwrap_or(0.0),
            after.get(series).copied(),
        );
        let Some(b) = b else { return 0.0 };
        if b < a {
            eprintln!("{series} went down: the server restarted between the scrapes");
            std::process::exit(1);
        }
        b - a
    };
    let mut by_code = Vec::new();
    for series in after.keys() {
        if let Some(code) = series
            .strip_prefix("drukte_requests_total{code=\"")
            .and_then(|rest| rest.strip_suffix("\"}"))
        {
            by_code.push((code.to_owned(), grew(series)));
        }
    }
    let all: f64 = by_code.iter().map(|c| c.1).sum();
    let listed: Vec<String> = by_code.iter().map(|(c, n)| format!("{c}: {n}")).collect();
    println!(
        "between the scrapes: {all} forecast requests ({})",
        listed.join(", ")
    );
    if all == 0.0 {
        return;
    }

    let good = if within > 0.0 {
        let series =
            format!("drukte_request_duration_seconds_bucket{{code=\"200\",le=\"{within}\"}}");
        if !after.contains_key(&series) {
            eprintln!(
                "{within} s is not a bound of the histogram: it cannot say how many were within it"
            );
            std::process::exit(1);
        }
        println!(
            "objective: {}% answered with 200 within {within} s",
            objective * 100.0
        );
        grew(&series)
    } else {
        println!(
            "objective: {}% answered without a 5xx code",
            objective * 100.0
        );
        let failed: f64 = by_code
            .iter()
            .filter(|c| c.0.starts_with('5'))
            .map(|c| c.1)
            .sum();
        all - failed
    };
    let bad = all - good;
    let allowed = (1.0 - objective) * all;
    println!(
        "good {good}, bad {bad}: indicator {:.2}%",
        100.0 * good / all
    );
    println!(
        "error budget of these {all} requests: {:.1}% of them, {allowed:.2}; spent {:.1}% of it",
        (1.0 - objective) * 100.0,
        100.0 * bad / allowed
    );
    println!(
        "burn rate: {:.2} (an error ratio of {:.2}% against {:.1}% allowed)",
        bad / all / (1.0 - objective),
        100.0 * bad / all,
        (1.0 - objective) * 100.0
    );
    if period > 0.0 {
        let budget = (1.0 - objective) * period;
        println!(
            "against the budget of a period of {period} requests ({budget:.0}): spent {:.4}%",
            100.0 * bad / budget
        );
    }
}
