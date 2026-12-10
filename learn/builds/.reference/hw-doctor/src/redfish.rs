//! Milestone 5: a Redfish client that follows the service's own links.
//!
//! A Redfish service (DMTF's DSP0266, schemas from the 2026.2 bundle) is
//! a tree of JSON resources. Each has its own path in `@odata.id` and its
//! schema in `@odata.type`, as `#Memory.v1_24_0.Memory`: the type, its
//! version (`v1_24_0`, major, minor, errata) and the type again. A
//! resource names every other resource it links to by an object holding
//! just `@odata.id`, anywhere in its body: `"Memory": {"@odata.id":
//! "/redfish/v1/Systems/node07/Memory"}`, a collection's `Members` array,
//! `Links`. Start at `/redfish/v1/` and follow those, and the next pages
//! of a long collection (below), and you reach everything; build paths
//! yourself and you reach only what this vendor happened to name your
//! way.
//!
//! An `@odata.id` with a fragment (`.../Power#/PowerSupplies/0`) points
//! into a resource, not at one: the resource is the part before `#`.
//!
//! Two more rules of DSP0266 1.25.0, the version read for this build:
//!
//! - **Paging** (clause 7.2.2): a service "might not be able to return all
//!   of the contents of a resource collection request in a single response
//!   body"; then the page carries `Members@odata.nextLink`, "the URI to the
//!   next set of members", a string, not an object with `@odata.id`. Its
//!   value is opaque (clause 9.6.12: "Clients shall not interpret or
//!   construct `$skiptoken`"): follow it as given, query and all, to the
//!   last page, which has none.
//! - **The root without its slash** (clause 6.7, Table 5): a service shall
//!   treat `/redfish/v1` as `/redfish/v1/` (or redirect it). Other paths
//!   are taken as given.
//!
//! What this client reads from the resources it finds, by schema:
//!
//! - `Status` (Resource v1_25_0): `State` (`Enabled`, `Absent`: "not
//!   currently present or detected", ...) and `Health` (`OK`, `Warning`,
//!   `Critical`) of this resource alone. `HealthRollup` is this resource
//!   *and everything under it*: a chassis whose fan failed has
//!   `HealthRollup` `Critical` and `Health` `OK`. Counting rollups counts
//!   one fault many times.
//! - The part's name on the hardware: `Location.PartLocation.ServiceLabel`
//!   (Memory; "The label of the part location, such as a silk-screened
//!   name or a printed label"; Memory's old `DeviceLocator` is deprecated
//!   for it) or `PhysicalLocation.PartLocation.ServiceLabel` (Drive;
//!   `Location` is deprecated there), else its `Id`.
//! - `LineInputStatus` (PowerSupply), `PCIeInterface` with `PCIeType`,
//!   `MaxPCIeType`, `LanesInUse` and `MaxLanes` (PCIeDevice), `Version`
//!   (SoftwareInventory, under the UpdateService's `FirmwareInventory`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::json::{self, Value};
use crate::transport::{Transport, TransportError};

/// The service root.
pub const ROOT: &str = "/redfish/v1/";

/// What a crawl found.
#[derive(Clone, Debug, Default)]
pub struct Crawl {
    /// Every resource read, by its path.
    pub resources: BTreeMap<String, Value>,
    /// Every link that could not be read, with why: a status other than
    /// 200, or a body that is not JSON.
    pub failed: Vec<(String, String)>,
}

/// The path of every resource `body` links to, in the order they appear:
/// each `@odata.id` below the top, and a page's `Members@odata.nextLink`;
/// fragments cut off, `/redfish/v1` as `/redfish/v1/`, its own path left
/// out; only paths under `/redfish/v1`.
pub fn links(body: &Value) -> Vec<String> {
    let own = body.get("@odata.id").and_then(Value::as_str).map(root);
    let mut out = Vec::new();
    collect(body, true, &mut out);
    out.retain(|p| Some(p.as_str()) != own && p.starts_with("/redfish/v1"));
    let mut seen = BTreeSet::new();
    out.retain(|p| seen.insert(p.clone()));
    out
}

/// `/redfish/v1` is the root, `/redfish/v1/` (DSP0266 Table 5).
fn root(path: &str) -> &str {
    if path == "/redfish/v1" { ROOT } else { path }
}

fn collect(value: &Value, top: bool, out: &mut Vec<String>) {
    match value {
        Value::Object(members) => {
            for (key, v) in members {
                if key == "@odata.id" {
                    if !top && let Some(p) = v.as_str() {
                        let base = p.split('#').next().unwrap_or(p);
                        out.push(root(base).to_owned());
                    }
                } else if key == "Members@odata.nextLink" {
                    if top && let Some(p) = v.as_str() {
                        out.push(p.to_owned());
                    }
                } else {
                    collect(v, false, out);
                }
            }
        }
        Value::Array(items) => {
            for v in items {
                collect(v, false, out);
            }
        }
        _ => {}
    }
}

/// Reads the whole tree from the root, breadth first, each resource
/// exactly once. A link that fails is recorded in [`Crawl::failed`] and
/// the crawl goes on.
///
/// # Errors
///
/// A [`TransportError`] (the connection failed, timed out, or was
/// refused for authentication) ends the crawl.
pub fn crawl<T: Transport>(transport: &mut T) -> Result<Crawl, TransportError> {
    let mut found = Crawl::default();
    let mut queued = BTreeSet::from([ROOT.to_owned()]);
    let mut queue = VecDeque::from([ROOT.to_owned()]);
    while let Some(path) = queue.pop_front() {
        let response = transport.get(&path)?;
        if response.status == 401 {
            return Err(TransportError::Unauthorized);
        }
        if response.status != 200 {
            found
                .failed
                .push((path, format!("status {}", response.status)));
            continue;
        }
        let body = match json::parse(&response.body) {
            Ok(body) => body,
            Err(e) => {
                found.failed.push((path, format!("not JSON: {e}")));
                continue;
            }
        };
        for link in links(&body) {
            if queued.insert(link.clone()) {
                queue.push_back(link);
            }
        }
        found.resources.insert(path, body);
    }
    Ok(found)
}

/// A schema version: major, minor, errata.
pub type Version = (u32, u32, u32);

/// `#Memory.v1_24_0.Memory` as `("Memory", Some((1, 24, 0)))`; a
/// collection's `#MemoryCollection.MemoryCollection` has no version.
pub fn schema(odata_type: &str) -> Option<(String, Option<Version>)> {
    let rest = odata_type.strip_prefix('#')?;
    let mut parts = rest.split('.');
    let kind = parts.next()?.to_owned();
    let second = parts.next()?;
    let version = second.strip_prefix('v').and_then(|v| {
        let mut n = v.split('_').map(|x| x.parse::<u32>().ok());
        Some((n.next()??, n.next()??, n.next()??))
    });
    Some((kind, version))
}

/// One part as the service describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Component {
    pub path: String,
    pub id: String,
    /// Its label on the hardware, else its `Id`.
    pub label: String,
    pub state: Option<String>,
    /// `Status.Health`: this part alone.
    pub health: Option<String>,
}

/// Follows `keys` into `value`.
pub fn property<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().try_fold(value, |v, k| v.get(k))
}

fn text(value: &Value, keys: &[&str]) -> Option<String> {
    property(value, keys)
        .and_then(Value::as_str)
        .map(str::to_owned)
}

impl Crawl {
    /// Every resource of schema `kind` (`Memory`, `Fan`, `PowerSupply`,
    /// `PCIeDevice`, `Drive`, `SoftwareInventory`, ...), in path order.
    pub fn of_kind(&self, kind: &str) -> Vec<(&str, &Value)> {
        self.resources
            .iter()
            .filter(|(_, v)| {
                v.get("@odata.type")
                    .and_then(Value::as_str)
                    .and_then(schema)
                    .is_some_and(|(k, _)| k == kind)
            })
            .map(|(p, v)| (p.as_str(), v))
            .collect()
    }

    /// Every resource of schema `kind` as a [`Component`].
    pub fn components(&self, kind: &str) -> Vec<Component> {
        self.of_kind(kind)
            .into_iter()
            .map(|(path, v)| {
                let id = text(v, &["Id"]).unwrap_or_default();
                let label = text(v, &["Location", "PartLocation", "ServiceLabel"])
                    .or_else(|| text(v, &["PhysicalLocation", "PartLocation", "ServiceLabel"]))
                    .unwrap_or_else(|| id.clone());
                Component {
                    path: path.to_owned(),
                    id,
                    label,
                    state: text(v, &["Status", "State"]),
                    health: text(v, &["Status", "Health"]),
                }
            })
            .collect()
    }

    /// Every resource, of any schema, whose own `Status.Health` is there
    /// and is not `OK`, in path order. Rollups are not counted.
    pub fn unhealthy(&self) -> Vec<Component> {
        let mut kinds: Vec<String> = self
            .resources
            .values()
            .filter_map(|v| v.get("@odata.type")?.as_str())
            .filter_map(|t| schema(t).map(|(k, _)| k))
            .collect();
        kinds.sort();
        kinds.dedup();
        let mut out: Vec<Component> = kinds
            .iter()
            .flat_map(|k| self.components(k))
            .filter(|c| c.health.as_deref().is_some_and(|h| h != "OK"))
            .collect();
        out.sort_by(|a, b| a.path.cmp(&b.path));
        out
    }

    /// Each power supply's `Id` and `LineInputStatus`.
    pub fn power_inputs(&self) -> Vec<(String, Option<String>)> {
        self.of_kind("PowerSupply")
            .into_iter()
            .map(|(_, v)| {
                (
                    text(v, &["Id"]).unwrap_or_default(),
                    text(v, &["LineInputStatus"]),
                )
            })
            .collect()
    }

    /// Each firmware's `Id` and `Version`, from the SoftwareInventory
    /// resources.
    pub fn firmware(&self) -> Vec<(String, String)> {
        self.of_kind("SoftwareInventory")
            .into_iter()
            .filter_map(|(_, v)| Some((text(v, &["Id"])?, text(v, &["Version"])?)))
            .collect()
    }
}
