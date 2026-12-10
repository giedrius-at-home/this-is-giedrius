//! GIVEN: the `watch` program. You do not write this file.
//!
//! ```text
//! watch scrape <url>                 one scrape over HTTP, the page parsed and written back
//! watch run --config <file> [--minutes <n>]
//!                                    scrape, evaluate and notify in real time,
//!                                    printing what each recording rule wrote
//! watch measure bytes                bytes per sample in the store
//! watch measure speed                appends and queries per second
//! watch measure detect [seeds]       how soon each fault pages, your rules
//! watch measure false [days]         pages on healthy days, your rules and the naive ones
//! ```
//!
//! `scrape` and `run` read the clock and the network; everything else runs
//! in the library's virtual time.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use watch::alertmanager::{Alertmanager, Route};
use watch::cluster::{Cluster, Fault, FaultPlan, NODES, node_name};
use watch::rules::{Rule, parse_rules, parse_run_config};
use watch::{Labels, Ruler, Scraper, Store, drill, exposition, http};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["scrape", url] => scrape(url),
        ["run", "--config", file] => run(file, None),
        ["run", "--config", file, "--minutes", n] => match n.parse() {
            Ok(n) => run(file, Some(n)),
            Err(_) => Err(format!("--minutes {n}: not a number")),
        },
        ["measure", "bytes"] => measure_bytes(),
        ["measure", "speed"] => measure_speed(),
        ["measure", "detect"] => measure_detect(10),
        ["measure", "detect", n] => n
            .parse()
            .map_err(|_| "seeds: a number".to_owned())
            .and_then(measure_detect),
        ["measure", "false"] => measure_false(100),
        ["measure", "false", n] => n
            .parse()
            .map_err(|_| "days: a number".to_owned())
            .and_then(measure_false),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("watch: {e}");
            ExitCode::FAILURE
        }
    }
}

const USAGE: &str = "usage:
  watch scrape <url>
  watch run --config <file> [--minutes <n>]
  watch measure bytes | speed | detect [seeds] | false [days]";

fn scrape(url: &str) -> Result<(), String> {
    let text = http::scrape(url, Duration::from_secs(10)).map_err(|e| e.to_string())?;
    let page = exposition::parse(&text).map_err(|e| format!("the page does not parse: {e}"))?;
    print!("{}", exposition::write(&page));
    eprintln!(
        "{} families, {} samples",
        page.families.len(),
        page.samples().count()
    );
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn rules_file(path: &Path) -> Result<Vec<Rule>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_rules(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn run(config_file: &str, minutes: Option<u64>) -> Result<(), String> {
    let path = Path::new(config_file);
    let text = std::fs::read_to_string(path).map_err(|e| format!("{config_file}: {e}"))?;
    let config = parse_run_config(&text).map_err(|e| format!("{config_file}: {e}"))?;
    let rules = match &config.rules {
        Some(file) => rules_file(&path.parent().unwrap_or(Path::new(".")).join(file))?,
        None => Vec::new(),
    };
    let recorded: Vec<String> = rules
        .iter()
        .filter_map(|r| match r {
            Rule::Recording(r) => Some(r.record.clone()),
            Rule::Alerting(_) => None,
        })
        .collect();
    let mut scrapers: Vec<(String, Scraper)> = config
        .targets
        .iter()
        .map(|(job, url)| {
            let instance = http::parse_url(url)
                .map(|u| format!("{}:{}", u.host, u.port))
                .unwrap_or_else(|_| url.clone());
            let labels =
                Labels::from_pairs(&[("job", job.as_str()), ("instance", instance.as_str())]);
            (url.clone(), Scraper::new(labels))
        })
        .collect();
    let mut store = Store::new();
    let mut ruler = Ruler::new(rules);
    let route = Route {
        receiver: Some("stdout".to_owned()),
        group_by: Some(vec!["alertname".to_owned()]),
        ..Route::default()
    };
    let mut am = Alertmanager::new(route, Vec::new());
    let start = Instant::now();
    let mut next_scrape = now_ms();
    let mut next_eval = next_scrape;
    let mut printed = 0;
    loop {
        let now = now_ms();
        if now >= next_scrape {
            for (url, scraper) in &mut scrapers {
                let began = Instant::now();
                let got = http::scrape(url, Duration::from_millis(config.scrape_timeout_ms as u64));
                let took = began.elapsed().as_millis() as i64;
                let r = scraper.ingest(&mut store, now, got.as_deref().map_err(Clone::clone), took);
                eprintln!(
                    "scrape {url}: up {} samples {} stale {}{}",
                    u8::from(r.up),
                    r.samples,
                    r.stale_markers,
                    r.error.map(|e| format!(" ({e})")).unwrap_or_default()
                );
            }
            next_scrape += config.scrape_interval_ms;
        }
        if now >= next_eval {
            am.advance(now);
            let e = ruler.eval(&mut store, now);
            for err in &e.errors {
                eprintln!("rule {}: {}", err.rule, err.message);
            }
            for a in ruler.alerts() {
                eprintln!("alert {:?} {}", a.state, a.labels);
            }
            // What each recording rule wrote, to compare with Prometheus.
            for name in &recorded {
                if let Ok(watch::Value::Vector(v)) = watch::query(&store, name, now) {
                    for s in v {
                        println!("record {} = {} at {now}", s.labels, s.value);
                    }
                }
            }
            am.receive(now, &e.to_send);
            next_eval += config.evaluation_interval_ms;
        }
        am.advance(now_ms());
        for n in &am.notifications()[printed..] {
            println!(
                "notify {} at {}: firing {} resolved {}",
                n.receiver,
                n.at_ms,
                n.firing
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" "),
                n.resolved
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        printed = am.notifications().len();
        if minutes.is_some_and(|m| start.elapsed() >= Duration::from_secs(m * 60)) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn crate_rules(name: &str) -> Result<Vec<Rule>, String> {
    rules_file(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("rules")
            .join(name),
    )
}

/// Scrapes a healthy cluster for `minutes` into a store, as the drill does
/// without rules.
fn scraped(seed: u64, minutes: i64) -> Store {
    let mut cluster = Cluster::new(seed);
    let mut scrapers: Vec<Scraper> = cluster
        .targets()
        .iter()
        .map(|t| {
            Scraper::new(Labels::from_pairs(&[
                ("job", t.job.as_str()),
                ("instance", t.instance.as_str()),
            ]))
        })
        .collect();
    let mut store = Store::new();
    for m in 0..minutes {
        for (i, s) in scrapers.iter_mut().enumerate() {
            let (page, took) = cluster.scrape(i, m * 60_000);
            s.ingest(
                &mut store,
                m * 60_000,
                page.as_deref().map_err(Clone::clone),
                took,
            );
        }
    }
    store
}

/// The constant series first: it needs only milestone 2. The simulated
/// cluster needs scrapes too (milestones 1 and 3).
fn measure_bytes() -> Result<(), String> {
    let mut constant = Store::new();
    let l = Labels::from_pairs(&[("__name__", "x")]);
    for k in 0..120 * 100 {
        constant
            .append(&l, k * 15_000, 42.0)
            .map_err(|e| format!("{e:?}"))?;
    }
    let st = constant.stats();
    println!(
        "a constant series at 15 s: {} samples, {} bytes: {:.3} bytes a sample",
        st.samples,
        st.chunk_bytes,
        st.chunk_bytes as f64 / st.samples as f64
    );
    println!("Gorilla's paper: 1.37 bytes a sample on Facebook's data; uncompressed: 16");
    let store = scraped(1, 24 * 60);
    let st = store.stats();
    println!(
        "simulated cluster, 1 day at 1m: {} series, {} samples, {} chunks, {} bytes: {:.2} bytes a sample",
        st.series,
        st.samples,
        st.chunks,
        st.chunk_bytes,
        st.chunk_bytes as f64 / st.samples as f64
    );
    Ok(())
}

fn measure_speed() -> Result<(), String> {
    let mut store = Store::new();
    let series: Vec<Labels> = (0..1_000)
        .map(|i| {
            Labels::from_pairs(&[
                ("__name__", "x_total"),
                ("node", format!("node{:03}", i / 10).as_str()),
                ("cpu", format!("{}", i % 10).as_str()),
            ])
        })
        .collect();
    let steps = 6 * 3_600 / 15;
    let began = Instant::now();
    for k in 0..steps {
        for (i, l) in series.iter().enumerate() {
            let v = (k * (1 + i as i64 % 7)) as f64;
            store
                .append(l, k * 15_000, v)
                .map_err(|e| format!("{e:?}"))?;
        }
    }
    let took = began.elapsed().as_secs_f64();
    let samples = steps * series.len() as i64;
    println!(
        "appended {samples} samples (1 000 series, 6 h at 15 s) in {took:.2} s: {:.0} samples a second",
        samples as f64 / took
    );
    let expr =
        watch::promql::parse("sum by (node) (rate(x_total[5m]))").map_err(|e| e.to_string())?;
    let began = Instant::now();
    let mut n: i64 = 0;
    while began.elapsed() < Duration::from_secs(3) {
        // Evaluation times spread over hours 1 to 6.
        let t = 3_600_000 + (n * 61_000) % (5 * 3_600_000);
        let v = watch::eval(&store, &expr, t).map_err(|e| e.to_string())?;
        if v.as_vector().map(<[_]>::len) != Some(100) {
            return Err(format!("the query at {t} did not give 100 nodes"));
        }
        n += 1;
    }
    let took = began.elapsed().as_secs_f64();
    println!(
        "sum by (node) (rate(x_total[5m])) over 1 000 series: {n} queries in {took:.2} s: {:.1} a second",
        n as f64 / took
    );
    Ok(())
}

fn measure_detect(seeds: u64) -> Result<(), String> {
    let rules = crate_rules("cluster.rules")?;
    let for_of = |alert: &str| {
        rules.iter().find_map(|r| match r {
            Rule::Alerting(a) if a.alert == alert => Some(a.for_ms as f64 / 60_000.0),
            _ => None,
        })
    };
    println!(
        "minutes from the fault's start to the page, over {seeds} seeds; `for` is your rule's"
    );
    println!("fault            alert                  for  deadline    min  median    max");
    for fault in Fault::ALL {
        let mut delays = Vec::new();
        let mut missed = 0;
        for seed in 1..=seeds {
            let plan = FaultPlan::seeded(fault, seed);
            let end = plan.start_ms + fault.deadline_ms() + 3_600_000;
            let report = drill::run(&rules, seed, Some(plan), end);
            let node = node_name(plan.node);
            match report.pages().find(|n| {
                n.firing
                    .iter()
                    .any(|l| l.get("alertname") == fault.alert() && l.get("node") == node)
            }) {
                Some(n) => delays.push((n.at_ms - plan.start_ms) as f64 / 60_000.0),
                None => missed += 1,
            }
        }
        delays.sort_by(f64::total_cmp);
        let at = |q: f64| {
            delays
                .get(((delays.len() as f64 - 1.0) * q).round() as usize)
                .copied()
                .unwrap_or(f64::NAN)
        };
        println!(
            "{:<16} {:<22} {:>3} {:>9} {:>6.1} {:>7.1} {:>6.1}{}",
            format!("{fault:?}"),
            fault.alert(),
            for_of(fault.alert()).map_or("-".to_owned(), |f| format!("{f}")),
            fault.deadline_ms() / 60_000,
            at(0.0),
            at(0.5),
            at(1.0),
            if missed > 0 {
                format!("  missed {missed}")
            } else {
                String::new()
            }
        );
    }
    Ok(())
}

fn measure_false(days: i64) -> Result<(), String> {
    for name in ["cluster.rules", "naive.rules"] {
        let rules = crate_rules(name)?;
        // Every notification counts, to `oncall` (pages) and to `tickets`.
        let mut by_alert: BTreeMap<String, usize> = BTreeMap::new();
        let mut pages = 0;
        // Ten-day runs with their own seeds, so a long measure is many
        // clusters, not one.
        let mut done = 0;
        let mut seed = 1_000;
        while done < days {
            let span = (days - done).min(10);
            let report = drill::run(&rules, seed, None, span * 24 * 3_600_000);
            for n in report.pages() {
                pages += 1;
                for l in &n.firing {
                    *by_alert.entry(l.get("alertname").to_owned()).or_default() += 1;
                }
            }
            done += span;
            seed += 1;
        }
        println!(
            "{name}: {pages} notifications (pages and tickets) over {days} healthy days of {NODES} nodes ({:.2} a day); by alert: {by_alert:?}",
            pages as f64 / days as f64
        );
    }
    Ok(())
}
