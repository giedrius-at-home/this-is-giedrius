//! Milestone 3: scrapes into the store, `up`, staleness, and selectors with
//! their lookback, left-open ranges and `offset`.

mod common;

use common::*;
use watch::cluster::{Cluster, NODES, ScrapeFailure};
use watch::labels::is_stale;
use watch::query::{self, LOOKBACK_MS, instant_vector, range_vector};
use watch::{Labels, Scraper, Store};

fn target() -> Labels {
    labels(&[("job", "lab"), ("instance", "127.0.0.1:19464")])
}

const PAGE: &str = "# TYPE lab_temperature_celsius gauge
lab_temperature_celsius{sensor=\"cpu\"} 45
lab_temperature_celsius{sensor=\"gpu\"} 61
# TYPE lab_requests_total counter
lab_requests_total 78
";

#[test]
fn a_scrape_stores_the_page_with_the_targets_labels_and_up() {
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    let r = scraper.ingest(&mut store, 15_000, Ok(PAGE), 12);
    assert!(r.up);
    assert_eq!((r.samples, r.stale_markers, r.refused), (3, 0, 0));
    assert_eq!(
        vector(&store, "lab_temperature_celsius", 15_000),
        [
            (
                "lab_temperature_celsius{instance=\"127.0.0.1:19464\", job=\"lab\", sensor=\"cpu\"}".to_owned(),
                45.0
            ),
            (
                "lab_temperature_celsius{instance=\"127.0.0.1:19464\", job=\"lab\", sensor=\"gpu\"}".to_owned(),
                61.0
            ),
        ]
    );
    assert_eq!(
        vector(&store, "up", 15_000),
        [(
            "up{instance=\"127.0.0.1:19464\", job=\"lab\"}".to_owned(),
            1.0
        )]
    );
    assert_eq!(one(&store, "scrape_duration_seconds", 15_000), 0.012);
}

#[test]
fn a_page_label_the_target_also_sets_is_renamed_exported() {
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    scraper.ingest(&mut store, 0, Ok("x{job=\"other\",a=\"1\"} 1\n"), 1);
    let v = vector(&store, "x", 0);
    assert_eq!(
        v[0].0,
        "x{a=\"1\", exported_job=\"other\", instance=\"127.0.0.1:19464\", job=\"lab\"}"
    );
}

#[test]
fn every_target_label_is_renamed_on_a_clash_instance_too() {
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    scraper.ingest(&mut store, 0, Ok("x{instance=\"pushed\"} 1\n"), 1);
    let v = vector(&store, "x", 0);
    assert_eq!(
        v[0].0,
        "x{exported_instance=\"pushed\", instance=\"127.0.0.1:19464\", job=\"lab\"}"
    );
}

#[test]
fn page_timestamps_are_ignored_and_the_scrape_time_used() {
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    scraper.ingest(&mut store, 60_000, Ok("x 1 5000\n"), 1);
    let id = store
        .lookup(&series(
            "x",
            &[("job", "lab"), ("instance", "127.0.0.1:19464")],
        ))
        .unwrap();
    assert_eq!(store.samples(id, 0, 100_000), [(60_000, 1.0)]);
}

#[test]
fn a_series_that_goes_away_is_marked_stale_at_once() {
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    scraper.ingest(&mut store, 0, Ok(PAGE), 1);
    let page2 = "lab_temperature_celsius{sensor=\"cpu\"} 46\nlab_requests_total 93\n";
    let r = scraper.ingest(&mut store, 15_000, Ok(page2), 1);
    assert_eq!(r.stale_markers, 1, "the gpu sensor went away");
    // The gpu series has gone, though its last sample is 15 s old: the
    // marker hides it, the lookback does not keep it alive.
    let v = vector(&store, "lab_temperature_celsius", 20_000);
    assert_eq!(v.len(), 1);
    assert!(v[0].0.contains("cpu"));
    let id = store
        .lookup(&series(
            "lab_temperature_celsius",
            &[
                ("job", "lab"),
                ("instance", "127.0.0.1:19464"),
                ("sensor", "gpu"),
            ],
        ))
        .unwrap();
    let raw = store.samples(id, -1, 15_000);
    assert_eq!(raw.len(), 2);
    assert!(
        is_stale(raw[1].1),
        "a stale marker is a sample with the StaleNaN bits"
    );
    // It comes back if the page has it again.
    scraper.ingest(&mut store, 30_000, Ok(PAGE), 1);
    assert_eq!(vector(&store, "lab_temperature_celsius", 30_000).len(), 2);
}

#[test]
fn the_lessons_laptop_observation() {
    // On laptopthree, 20 s after the exporter stopped serving the
    // temperature, the instant selector returned nothing while the 1m range
    // still listed its last two samples, about 50 s and 35 s old.
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    let page = "lab_temperature_celsius 95\nlab_requests_total 1\n";
    for k in 0..6 {
        scraper.ingest(&mut store, k * 15_000, Ok(page), 1);
    }
    // At 90 s the temperature is gone.
    scraper.ingest(&mut store, 90_000, Ok("lab_requests_total 1\n"), 1);
    let t = 110_000;
    assert!(vector(&store, "lab_temperature_celsius", t).is_empty());
    let m = range_vector(&store, &selector("lab_temperature_celsius[1m]"), 60_000, t);
    assert_eq!(m.len(), 1);
    assert_eq!(
        m[0].samples,
        [(60_000, 95.0), (75_000, 95.0)],
        "50 s and 35 s old; no stale marker in a range"
    );
}

#[test]
fn a_failed_scrape_writes_up_zero_and_stales_everything() {
    let mut store = Store::new();
    let mut scraper = Scraper::new(target());
    scraper.ingest(&mut store, 0, Ok(PAGE), 3);
    let r = scraper.ingest(&mut store, 15_000, Err(ScrapeFailure::Timeout), 10_000);
    assert!(!r.up);
    assert_eq!(r.stale_markers, 3);
    assert!(r.error.is_some());
    assert_eq!(one(&store, "up", 15_000), 0.0);
    assert_eq!(one(&store, "scrape_duration_seconds", 15_000), 10.0);
    assert!(vector(&store, "lab_requests_total", 15_000).is_empty());
    // A second failure has nothing more to stale.
    let r = scraper.ingest(
        &mut store,
        30_000,
        Err(ScrapeFailure::Connection("refused".into())),
        1,
    );
    assert_eq!(r.stale_markers, 0);
    // A page that does not parse is a failed scrape too.
    scraper.ingest(&mut store, 45_000, Ok(PAGE), 3);
    let r = scraper.ingest(&mut store, 60_000, Ok("x{ 1\n"), 3);
    assert!(!r.up);
    assert_eq!(r.stale_markers, 3);
    assert_eq!(one(&store, "up", 60_000), 0.0);
}

fn store_with(samples: &[(i64, f64)]) -> Store {
    let mut store = Store::new();
    for (t, v) in samples {
        store.append(&series("x", &[]), *t, *v).unwrap();
    }
    store
}

#[test]
fn the_lookback_is_left_open_five_minutes() {
    let store = store_with(&[(100_000, 1.0)]);
    let sel = selector("x");
    assert_eq!(instant_vector(&store, &sel, 100_000).len(), 1);
    assert_eq!(
        instant_vector(&store, &sel, 100_000 + LOOKBACK_MS - 1).len(),
        1
    );
    assert!(
        instant_vector(&store, &sel, 100_000 + LOOKBACK_MS).is_empty(),
        "a sample exactly 5 minutes old is out: 'less than the lookback period ago'"
    );
    assert!(
        instant_vector(&store, &sel, 99_999).is_empty(),
        "nothing from the future"
    );
}

#[test]
fn the_newest_sample_wins_and_a_stale_one_hides_the_series() {
    let mut store = store_with(&[(0, 1.0), (15_000, 2.0)]);
    assert_eq!(one(&store, "x", 20_000), 2.0);
    store
        .append(&series("x", &[]), 30_000, watch::labels::stale_nan())
        .unwrap();
    assert!(
        vector(&store, "x", 40_000).is_empty(),
        "the newest sample is a stale marker: no value, not the sample before it"
    );
    assert_eq!(
        one(&store, "x", 29_999),
        2.0,
        "before the marker the series is there"
    );
    // A real NaN is a value.
    store.append(&series("x", &[]), 45_000, f64::NAN).unwrap();
    assert!(one(&store, "x", 45_000).is_nan());
}

#[test]
fn a_range_is_left_open_and_right_closed() {
    let store = store_with(&[(0, 0.0), (60_000, 1.0), (120_000, 2.0), (180_000, 3.0)]);
    let m = range_vector(&store, &selector("x[2m]"), 120_000, 180_000);
    assert_eq!(
        m[0].samples,
        [(120_000, 2.0), (180_000, 3.0)],
        "(60 s, 180 s]: the sample at 60 s is out, the one at 180 s in"
    );
    let m = range_vector(&store, &selector("x[2m]"), 120_000, 179_999);
    assert_eq!(m[0].samples, [(60_000, 1.0), (120_000, 2.0)]);
    assert!(range_vector(&store, &selector("x[1m]"), 60_000, 300_000).is_empty());
}

#[test]
fn ranges_leave_out_stale_markers_and_empty_series() {
    let mut store = store_with(&[(0, 1.0), (15_000, 2.0)]);
    store
        .append(&series("x", &[]), 30_000, watch::labels::stale_nan())
        .unwrap();
    store.append(&series("y", &[]), 0, 5.0).unwrap();
    let m = range_vector(&store, &selector("{__name__=~\"x|y\"}[1m]"), 60_000, 45_000);
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].samples, [(0, 1.0), (15_000, 2.0)]);
    let m = range_vector(&store, &selector("x[10s]"), 10_000, 35_000);
    assert!(m.is_empty(), "only a stale marker in the window: no series");
}

#[test]
fn offset_moves_the_reference_time() {
    let store = store_with(&[(0, 1.0), (60_000, 2.0), (120_000, 3.0)]);
    assert_eq!(one(&store, "x offset 1m", 120_000), 2.0);
    assert_eq!(one(&store, "x offset 2m", 120_000), 1.0);
    let m = range_vector(&store, &selector("x[1m] offset 1m"), 60_000, 120_000);
    assert_eq!(m[0].samples, [(60_000, 2.0)]);
}

#[test]
fn matchers_and_the_order_of_results() {
    let mut store = Store::new();
    for (node, v) in [("node03", 3.0), ("node01", 1.0), ("node02", 2.0)] {
        store
            .append(&series("load", &[("node", node), ("job", "node")]), 0, v)
            .unwrap();
    }
    store
        .append(
            &series("load", &[("node", "ctl"), ("job", "slurm")]),
            0,
            9.0,
        )
        .unwrap();
    let v = vector(&store, "load{job=\"node\"}", 0);
    let values: Vec<f64> = v.iter().map(|(_, v)| *v).collect();
    assert_eq!(values, [1.0, 2.0, 3.0], "sorted by labels");
    assert!(
        v[0].0.starts_with("load{"),
        "an instant selector keeps the metric name"
    );
    assert_eq!(vector(&store, "load{node=~\"node01|node02\"}", 0).len(), 2);
    assert_eq!(
        vector(&store, "load{node=~\"node0\"}", 0).len(),
        0,
        "an alternative is anchored: node0 is not node01"
    );
    assert_eq!(vector(&store, "load{job!=\"node\"}", 0).len(), 1);
    assert_eq!(
        vector(&store, "{__name__=\"load\", node=~\"node01|ctl\"}", 0).len(),
        2
    );
}

#[test]
fn the_simulated_cluster_scrapes_into_the_store() {
    let mut cluster = Cluster::new(5);
    let mut store = Store::new();
    let mut scrapers: Vec<Scraper> = cluster
        .targets()
        .iter()
        .map(|t| {
            Scraper::new(labels(&[
                ("job", t.job.as_str()),
                ("instance", t.instance.as_str()),
            ]))
        })
        .collect();
    for minute in 0..30 {
        for (i, s) in scrapers.iter_mut().enumerate() {
            let (page, took) = cluster.scrape(i, minute * 60_000);
            let r = s.ingest(
                &mut store,
                minute * 60_000,
                page.as_deref().map_err(Clone::clone),
                took,
            );
            assert_eq!(r.refused, 0);
        }
    }
    let t = 29 * 60_000;
    assert_eq!(vector(&store, "up", t).len(), NODES + 1);
    assert_eq!(
        vector(&store, "node_memory_total_bytes", t).len() + vector(&store, "up == 0", t).len(),
        NODES
    );
    assert_eq!(vector(&store, "slurm_node_responding", t).len(), NODES);
    assert_eq!(vector(&store, "slurm_job_wait_seconds_bucket", t).len(), 5);
    let q = query::query(&store, "gpu_temperature_celsius", t).unwrap();
    assert!(
        q.as_vector()
            .unwrap()
            .iter()
            .all(|s| (20.0..=100.0).contains(&s.value))
    );
}
