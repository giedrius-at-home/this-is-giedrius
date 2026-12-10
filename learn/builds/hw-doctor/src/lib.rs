//! hw-doctor: a hardware diagnosis toolkit, from the specifications.
//!
//! Given (complete, tested, yours to read): `json`, `rng`, `model`,
//! `transport`, `fleet`, `faults` and `server`. Yours to write, one
//! milestone each: `smbios` (1), `ipmi` (2), `nvme` (3), `kernel` (4),
//! `redfish` (5), `diagnose` (6), `report` (7) and `http` (8).

// Until your milestones are written, their parts are unused.
#![allow(unused_variables, unused_imports, unused_mut, dead_code)]

pub mod json;
pub mod model;
pub mod rng;
pub mod transport;

pub mod faults;
pub mod fleet;
pub mod server;

pub mod diagnose;
pub mod http;
pub mod ipmi;
pub mod kernel;
pub mod nvme;
pub mod redfish;
pub mod report;
pub mod smbios;
