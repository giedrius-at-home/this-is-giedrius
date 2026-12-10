//! Milestone 3: what a scrape writes into the store.
//!
//! Prometheus at v3.16.0 (`scrape/scrape.go` and the "Staleness" section of
//! `docs/querying/basics.md`), as far as this build follows it:
//!
//! - Every sample on the page is stored at the scrape's time, with the
//!   target's labels added (`job`, `instance` and any others the target
//!   has). A label on the page that the target also sets is renamed
//!   `exported_<name>`, as `honor_labels: false` (the default) does. A
//!   timestamp on the page is ignored: this build always stores the
//!   scrape's time (Prometheus honours page timestamps by default,
//!   `honor_timestamps: true`; that is a difference).
//! - With each scrape the target's `up` is written, 1 or 0, and
//!   `scrape_duration_seconds`, both with the target's labels only.
//! - A series the previous successful scrape returned and this one does
//!   not gets a stale marker ([`crate::labels::STALE_NAN`]) at this
//!   scrape's time: "If a target scrape … no longer returns a sample for a
//!   time series that was previously present, this time series will be
//!   marked as stale."
//! - A failed scrape (a timeout, a refused connection, or a page that does
//!   not parse) writes `up` 0 and is "the same as an empty scrape"
//!   (`scrape.go`): every series of the previous scrape gets a stale
//!   marker.
//!
//! A sample the store refuses (out of order) is counted, not fatal.

use std::collections::BTreeSet;

use crate::cluster::ScrapeFailure;
use crate::labels::{METRIC_NAME, stale_nan};
use crate::{Labels, Store, exposition};

/// What one scrape did.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrapeReport {
    /// Whether it succeeded (the `up` written).
    pub up: bool,
    /// Samples from the page stored.
    pub samples: usize,
    /// Stale markers written.
    pub stale_markers: usize,
    /// Samples the store refused.
    pub refused: usize,
    /// Why it failed, if it did.
    pub error: Option<String>,
}

/// One target's scrape loop: its labels and the series its last scrape
/// returned.
#[derive(Clone, Debug)]
pub struct Scraper {
    target: Labels,
    previous: BTreeSet<Labels>,
}

impl Scraper {
    /// A scraper for a target with these labels (`job` and `instance` at
    /// least).
    pub fn new(target: Labels) -> Scraper {
        Scraper {
            target,
            previous: BTreeSet::new(),
        }
    }

    /// The target's labels.
    pub fn target(&self) -> &Labels {
        &self.target
    }

    /// Stores what a scrape at `t` got: a page (its text) or a failure, and
    /// how long it took.
    pub fn ingest(
        &mut self,
        store: &mut Store,
        t: i64,
        body: Result<&str, ScrapeFailure>,
        duration_ms: i64,
    ) -> ScrapeReport {
        let mut report = ScrapeReport {
            up: false,
            samples: 0,
            stale_markers: 0,
            refused: 0,
            error: None,
        };
        let page = match body {
            Ok(text) => exposition::parse(text).map_err(|e| format!("parse: {e}")),
            Err(failure) => Err(failure.to_string()),
        };
        let mut current = BTreeSet::new();
        match page {
            Ok(page) => {
                report.up = true;
                for s in page.samples() {
                    let labels = self.series_labels(&s.name, &s.labels);
                    match store.append(&labels, t, s.value) {
                        Ok(_) => report.samples += 1,
                        Err(_) => report.refused += 1,
                    }
                    current.insert(labels);
                }
            }
            Err(e) => report.error = Some(e),
        }
        for gone in self.previous.difference(&current) {
            if store.append(gone, t, stale_nan()).is_ok() {
                report.stale_markers += 1;
            }
        }
        self.previous = current;
        for (name, value) in [
            ("up", if report.up { 1.0 } else { 0.0 }),
            ("scrape_duration_seconds", duration_ms as f64 / 1_000.0),
        ] {
            let mut labels = self.target.clone();
            labels.set(METRIC_NAME, name);
            if store.append(&labels, t, value).is_err() {
                report.refused += 1;
            }
        }
        report
    }

    fn series_labels(&self, name: &str, page_labels: &Labels) -> Labels {
        let mut labels = Labels::new();
        for (n, v) in page_labels.iter() {
            if self.target.get(n).is_empty() {
                labels.set(n, v);
            } else {
                labels.set(&format!("exported_{n}"), v);
            }
        }
        for (n, v) in self.target.iter() {
            labels.set(n, v);
        }
        labels.set(METRIC_NAME, name);
        labels
    }
}
