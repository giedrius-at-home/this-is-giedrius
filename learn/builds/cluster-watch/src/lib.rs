//! A small monitoring system in the manner of Prometheus and Alertmanager.
//!
//! Exporters serve pages in the text format; a scrape parses a page and
//! stores its samples, compressed, in a time-series store; PromQL
//! expressions select, rate, aggregate and compare them; rules record new
//! series and raise alerts that wait out their `for`; an Alertmanager
//! routes, groups, inhibits and silences them into notifications. Time is
//! virtual, integer milliseconds, everywhere but in the program's
//! `run` and `scrape`: every test is the same on every machine.
//!
//! The modules are the whole public interface, and the tests in `tests/`
//! are its specification. Work through the milestones in order (see
//! `README.md`):
//!
//! 1. [`exposition`]: the text format, parsed and written.
//! 2. [`chunk`] and [`store`]: Gorilla's compression as Prometheus's XOR
//!    chunk has it, and series found by an inverted index.
//! 3. [`scrape`] and the selectors of [`query`]: `up`, staleness, the
//!    lookback, left-open ranges, `offset`.
//! 4. [`functions`]: `rate` and its family as `extrapolatedRate`,
//!    `deriv`, `predict_linear`, `histogram_quantile`.
//! 5. The aggregations and operators of [`query`], and recording rules in
//!    [`ruler`].
//! 6. Alerting rules in [`ruler`], and [`alertmanager`].
//! 7. Your rules for the simulated cluster, in `rules/cluster.rules`,
//!    run by the drill.
//! 8. [`http`]: scraping a real exporter.
//!
//! Six modules come finished, marked GIVEN at their top: [`labels`]
//! (label sets and the stale marker), [`rng`] (a seeded generator),
//! [`promql`] (the parser of the PromQL subset, to an AST), [`rules`] (the
//! rules format and the configuration of `watch run`), [`cluster`] (the
//! simulated cluster and its faults) and [`drill`] (milestone 7's harness),
//! and `src/main.rs`. Read them; do not change them.
//!
//! # No `unsafe`
//!
//! The crate forbids it (`Cargo.toml`).

// The starter: unfinished code is not an error yet.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod alertmanager;
pub mod chunk;
pub mod cluster;
pub mod drill;
pub mod exposition;
pub mod functions;
pub mod http;
pub mod labels;
pub mod promql;
pub mod query;
pub mod rng;
pub mod ruler;
pub mod rules;
pub mod scrape;
pub mod store;

pub use alertmanager::{Alertmanager, InhibitRule, Notification, Route, Silence};
pub use chunk::Chunk;
pub use cluster::{Cluster, Fault, FaultPlan, ScrapeFailure};
pub use labels::Labels;
pub use query::{EvalError, Value, eval, query};
pub use ruler::{Alert, AlertState, Ruler};
pub use rules::{Rule, parse_rules};
pub use scrape::Scraper;
pub use store::Store;
