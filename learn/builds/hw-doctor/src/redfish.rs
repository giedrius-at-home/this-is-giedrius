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
    todo!()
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
    todo!()
}

/// A schema version: major, minor, errata.
pub type Version = (u32, u32, u32);

/// `#Memory.v1_24_0.Memory` as `("Memory", Some((1, 24, 0)))`; a
/// collection's `#MemoryCollection.MemoryCollection` has no version.
pub fn schema(odata_type: &str) -> Option<(String, Option<Version>)> {
    todo!()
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
    todo!()
}


impl Crawl {
    /// Every resource of schema `kind` (`Memory`, `Fan`, `PowerSupply`,
    /// `PCIeDevice`, `Drive`, `SoftwareInventory`, ...), in path order.
    pub fn of_kind(&self, kind: &str) -> Vec<(&str, &Value)> {
        todo!()
    }

    /// Every resource of schema `kind` as a [`Component`].
    pub fn components(&self, kind: &str) -> Vec<Component> {
        todo!()
    }

    /// Every resource, of any schema, whose own `Status.Health` is there
    /// and is not `OK`, in path order. Rollups are not counted.
    pub fn unhealthy(&self) -> Vec<Component> {
        todo!()
    }

    /// Each power supply's `Id` and `LineInputStatus`.
    pub fn power_inputs(&self) -> Vec<(String, Option<String>)> {
        todo!()
    }

    /// Each firmware's `Id` and `Version`, from the SoftwareInventory
    /// resources.
    pub fn firmware(&self) -> Vec<(String, String)> {
        todo!()
    }
}
