//! Milestone 7: the fleet's report, a list a technician can work down.
//!
//! [`report`] takes every server's [`Diagnosis`] and gives one action a
//! finding, plus one for each firmware that is behind the fleet's, sorted
//! by urgency, then server, then part. Each prints on one line:
//!
//! ```text
//! [NOW] node07: drain and return GPU in slot GPU3
//! ```
//!
//! Urgency: `NOW` for what has lost data or redundancy or is off the bus
//! (an uncorrectable DIMM, a GPU off the bus, a stopped fan, a supply
//! without input); `SOON` for what is failing but working (a DIMM's
//! spreading corrected errors, a wearing drive, a degraded link);
//! `PLAN` for firmware behind the fleet.
//!
//! **Firmware.** The fleet's version of a component is the one most
//! servers run; on a tie, the newest. Versions compare as dotted numbers,
//! field by field (2.10.0 is newer than 2.9.4), never as text. A server
//! behind its fleet is reported; a server *ahead* (a canary trying the
//! next release) is not.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fmt;

use crate::diagnose::{Diagnosis, Part, Problem};
use crate::fleet::Fleet;

/// How soon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Urgency {
    Now,
    Soon,
    Plan,
}

/// One line of work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub urgency: Urgency,
    pub server: String,
    /// What to do, as printed after the server's name.
    pub text: String,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// The report.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Report {
    pub actions: Vec<Action>,
    /// Each component's fleet version.
    pub fleet_firmware: Vec<(String, String)>,
    /// What could not be read, by server.
    pub unreadable: Vec<(String, String)>,
}

impl fmt::Display for Report {
    /// The actions, one a line, then the unreadable, each as
    /// `[UNREAD] server: what`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!()
    }
}

/// Compares two dotted versions as numbers, field by field; a missing
/// field counts as 0 (`1.2` equals `1.2.0`), and a field that is not a
/// number compares as text after every number.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    todo!()
}

/// The version most of `versions` are; on a tie, the newest of those.
/// `None` for none.
pub fn fleet_version<'a>(versions: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    todo!()
}

/// What to do about one finding, and how soon.
pub fn action_for(part: &Part, problem: Problem) -> (Urgency, String) {
    todo!()
}

/// The fleet's report from every server's diagnosis.
pub fn report(diagnoses: &[Diagnosis]) -> Report {
    todo!()
}

/// Diagnoses every server of a fleet and reports.
pub fn report_fleet(fleet: &Fleet) -> Report {
    todo!()
}
