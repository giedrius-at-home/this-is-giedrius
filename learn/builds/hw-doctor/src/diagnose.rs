//! Milestone 6: from evidence to a named part in a named slot.
//!
//! [`diagnose`] reads everything collected from one server with the
//! decoders of milestones 1 to 5 and names each failing part. The rules
//! are the course's, and each one is written so that a healthy server's
//! ordinary noise does not trip it:
//!
//! - **DIMM.** Any uncorrectable error: replace (the DRAM study in
//!   *Failure*: "a single uncorrectable error is considered serious enough
//!   to replace"). Corrected errors: replace at 100 or more in the log's
//!   day *spread over at least 10 distinct pages*; a weak cell, however
//!   many errors it makes, makes them in one page, and the kernel can
//!   retire that page instead. Also a DIMM whose Redfish `Health` is not
//!   `OK`. The slot comes from the error's place (controller, row,
//!   channel), never from its label, and must be a Device Locator in the
//!   server's own SMBIOS table; a place the table does not list is
//!   reported as unreadable, not accused.
//! - **Fan.** Its SDR reading at or past its lower critical threshold, or
//!   its Redfish `Health` not `OK`. A reading the BMC could not take is
//!   unreadable, not failed.
//! - **Power supply.** Its Redfish `LineInputStatus` not `Normal`, or its
//!   last "Power Supply AC lost" event in the SEL asserted and never
//!   deasserted after.
//! - **Drive.** Its critical warning has bit 0 (spare), 2 (reliability)
//!   or 3 (read-only) set, its spare is below its threshold, or it has 10
//!   or more media and data integrity errors. Entries in its error log
//!   are failed commands, not a failing drive.
//! - **GPU.** An Xid 79, or its slot's device gone from the PCIe tree, or
//!   its PCIeDevice's `State` `Absent`. Other Xids are an application's.
//! - **Link.** Narrower than its maximum, or slower when the GPU is not
//!   idle (performance state P8 or a higher number, which is less
//!   power). Slower, or with 100 or more corrected AER errors, suspects
//!   the riser (the errors lesson's damaged riser trains at 16 GT/s x8
//!   and logs them); narrower at full speed with fewer errors, the card's
//!   seating.

use std::collections::{BTreeMap, BTreeSet};

use crate::fleet::Server;
use crate::ipmi::{self, Level, SelRecord};
use crate::kernel;
use crate::model::{self, CardKind};
use crate::nvme;
use crate::redfish::{self, Crawl};
use crate::smbios;

/// A part, by the name on the hardware.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    /// A DIMM slot's silkscreen name, `CPU1_DIMM_A1`.
    Dimm(String),
    /// Fan number, 1 to 6.
    Fan(u8),
    /// Power supply number, 1 to 4.
    Psu(u8),
    /// A drive bay's label, `Bay 2`.
    Drive(String),
    /// A GPU slot's label, `GPU3`.
    Gpu(String),
    /// A card's slot label, `NIC2` or `GPU1`, for its link.
    Card(String),
}

/// What is wrong with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Problem {
    UncorrectableErrors,
    CorrectableErrorsSpreading,
    FanStopped,
    NoInput,
    DriveWearing,
    OffTheBus,
    RiserSuspect,
    NotSeated,
}

/// One finding: a part, its problem, and the evidence for it in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub part: Part,
    pub problem: Problem,
    pub evidence: Vec<String>,
}

/// Everything found on one server.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Diagnosis {
    pub server: String,
    /// One finding a part, in part order.
    pub findings: Vec<Finding>,
    /// What could not be read, in words.
    pub unreadable: Vec<String>,
    /// Each firmware's `Id` and `Version`, from Redfish.
    pub firmware: Vec<(String, String)>,
}

/// Corrected errors in the log's day that make a DIMM a replacement…
pub const CE_LIMIT: u32 = 100;
/// …when spread over at least this many pages.
pub const CE_PAGES: usize = 10;
/// Media errors that make a drive a replacement.
pub const MEDIA_LIMIT: u128 = 10;
/// Corrected AER errors that point at the riser.
pub const AER_LIMIT: u64 = 100;

/// Diagnoses one server, crawling its Redfish tree itself.
pub fn diagnose(server: &Server) -> Diagnosis {
    todo!()
}

/// Diagnoses one server from its collected data and a crawl of its
/// Redfish tree.
pub fn diagnose_with(server: &Server, crawl: &Crawl) -> Diagnosis {
    todo!()
}
