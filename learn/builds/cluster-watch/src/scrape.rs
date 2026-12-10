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
    // Your fields: the target's labels, and the series of the last scrape.
}

impl Scraper {
    /// A scraper for a target with these labels (`job` and `instance` at
    /// least).
    pub fn new(target: Labels) -> Scraper {
        todo!()
    }

    /// The target's labels.
    pub fn target(&self) -> &Labels {
        todo!()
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
        todo!()
    }
}
