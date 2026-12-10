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
        let u = match self.urgency {
            Urgency::Now => "NOW",
            Urgency::Soon => "SOON",
            Urgency::Plan => "PLAN",
        };
        write!(f, "[{u}] {}: {}", self.server, self.text)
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
        for a in &self.actions {
            writeln!(f, "{a}")?;
        }
        for (server, what) in &self.unreadable {
            writeln!(f, "[UNREAD] {server}: {what}")?;
        }
        Ok(())
    }
}

/// Compares two dotted versions as numbers, field by field; a missing
/// field counts as 0 (`1.2` equals `1.2.0`), and a field that is not a
/// number compares as text after every number.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let fields = |v: &str| -> Vec<String> { v.split('.').map(str::to_owned).collect() };
    let (fa, fb) = (fields(a), fields(b));
    for i in 0..fa.len().max(fb.len()) {
        let x = fa.get(i).map_or("0", String::as_str);
        let y = fb.get(i).map_or("0", String::as_str);
        let order = match (x.parse::<u64>(), y.parse::<u64>()) {
            (Ok(x), Ok(y)) => x.cmp(&y),
            (Ok(_), Err(_)) => Ordering::Less,
            (Err(_), Ok(_)) => Ordering::Greater,
            (Err(_), Err(_)) => x.cmp(y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

/// The version most of `versions` are; on a tie, the newest of those.
/// `None` for none.
pub fn fleet_version<'a>(versions: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for v in versions {
        *counts.entry(v).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|(va, na), (vb, nb)| na.cmp(nb).then_with(|| compare_versions(va, vb)))
        .map(|(v, _)| v)
}

/// What to do about one finding, and how soon.
pub fn action_for(part: &Part, problem: Problem) -> (Urgency, String) {
    match (part, problem) {
        (Part::Dimm(slot), Problem::UncorrectableErrors) => {
            (Urgency::Now, format!("replace DIMM in slot {slot}"))
        }
        (Part::Dimm(slot), _) => (Urgency::Soon, format!("replace DIMM in slot {slot}")),
        (Part::Fan(n), _) => (Urgency::Now, format!("replace fan Fan{n}")),
        (Part::Psu(n), _) => (
            Urgency::Now,
            format!("restore input to PSU{n}: check its feed, then the supply"),
        ),
        (Part::Drive(bay), _) => (
            Urgency::Soon,
            format!("copy off and replace drive in {bay}"),
        ),
        (Part::Gpu(slot), _) => (Urgency::Now, format!("drain and return GPU in slot {slot}")),
        (Part::Card(slot), Problem::RiserSuspect) => {
            (Urgency::Soon, format!("swap the riser of slot {slot}"))
        }
        (Part::Card(slot), _) => (Urgency::Soon, format!("reseat card in slot {slot}")),
    }
}

/// The fleet's report from every server's diagnosis.
pub fn report(diagnoses: &[Diagnosis]) -> Report {
    let mut out = Report::default();
    let mut keyed = Vec::new();
    for d in diagnoses {
        for f in &d.findings {
            let (urgency, text) = action_for(&f.part, f.problem);
            keyed.push((urgency, d.server.clone(), Some(f.part.clone()), text));
        }
        for u in &d.unreadable {
            out.unreadable.push((d.server.clone(), u.clone()));
        }
    }
    let mut components: Vec<&str> = Vec::new();
    for d in diagnoses {
        for (c, _) in &d.firmware {
            if !components.contains(&c.as_str()) {
                components.push(c);
            }
        }
    }
    for component in components {
        let running = |d: &Diagnosis| {
            d.firmware
                .iter()
                .find(|(c, _)| c == component)
                .map(|(_, v)| v.clone())
        };
        let versions: Vec<String> = diagnoses.iter().filter_map(running).collect();
        let Some(fleet) = fleet_version(versions.iter().map(String::as_str)) else {
            continue;
        };
        let fleet = fleet.to_owned();
        for d in diagnoses {
            if let Some(v) = running(d)
                && compare_versions(&v, &fleet) == Ordering::Less
            {
                keyed.push((
                    Urgency::Plan,
                    d.server.clone(),
                    None,
                    format!("update {component} from {v} to {fleet}"),
                ));
            }
        }
        out.fleet_firmware.push((component.to_owned(), fleet));
    }
    keyed.sort();
    out.actions = keyed
        .into_iter()
        .map(|(urgency, server, _, text)| Action {
            urgency,
            server,
            text,
        })
        .collect();
    out
}

/// Diagnoses every server of a fleet and reports.
pub fn report_fleet(fleet: &Fleet) -> Report {
    let diagnoses: Vec<Diagnosis> = fleet
        .servers
        .iter()
        .map(crate::diagnose::diagnose)
        .collect();
    report(&diagnoses)
}
