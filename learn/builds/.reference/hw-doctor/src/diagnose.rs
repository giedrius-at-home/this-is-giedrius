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
    let mut transport = &server.redfish;
    let crawl = redfish::crawl(&mut transport).unwrap_or_default();
    diagnose_with(server, &crawl)
}

/// Diagnoses one server from its collected data and a crawl of its
/// Redfish tree.
pub fn diagnose_with(server: &Server, crawl: &Crawl) -> Diagnosis {
    let mut found: BTreeMap<Part, (Problem, Vec<String>)> = BTreeMap::new();
    let mut unreadable = Vec::new();
    let mut add = |part: Part, problem: Problem, evidence: String| {
        let entry = found.entry(part).or_insert((problem, Vec::new()));
        // The more serious problem wins (the enum is in that order).
        entry.0 = entry.0.min(problem);
        entry.1.push(evidence);
    };

    // DIMMs, by place, each found among the SMBIOS Device Locators.
    let memory = match smbios::decode(&server.smbios_entry_point, &server.dmi_table) {
        Ok(inventory) => inventory.memory,
        Err(e) => {
            unreadable.push(format!("SMBIOS: {e}"));
            Vec::new()
        }
    };
    let mut by_slot: BTreeMap<String, (u32, u32, BTreeSet<u64>)> = BTreeMap::new();
    for e in kernel::edac_errors(&server.kernel_log) {
        let Some(slot) = e.slot() else { continue };
        let Some(device) = kernel::locate(&e, &memory) else {
            let why = format!("EDAC names {slot}, which SMBIOS does not list");
            if !unreadable.contains(&why) {
                unreadable.push(why);
            }
            continue;
        };
        let slot = device.device_locator.clone().unwrap_or(slot);
        let entry = by_slot.entry(slot).or_default();
        if e.uncorrectable {
            entry.1 += e.count;
        } else {
            entry.0 += e.count;
            entry.2.insert(e.page);
        }
    }
    for (slot, (ce, ue, pages)) in by_slot {
        if ue > 0 {
            add(
                Part::Dimm(slot),
                Problem::UncorrectableErrors,
                format!("{ue} uncorrectable error(s) in the kernel log"),
            );
        } else if ce >= CE_LIMIT && pages.len() >= CE_PAGES {
            add(
                Part::Dimm(slot),
                Problem::CorrectableErrorsSpreading,
                format!("{ce} corrected errors over {} pages", pages.len()),
            );
        }
    }
    for c in crawl.components("Memory") {
        if let Some(h) = c.health.as_deref().filter(|h| *h != "OK") {
            let problem = if h == "Critical" {
                Problem::UncorrectableErrors
            } else {
                Problem::CorrectableErrorsSpreading
            };
            add(Part::Dimm(c.label), problem, format!("Redfish Health {h}"));
        }
    }

    // Fans, from the SDR and Redfish.
    let sensors = ipmi::parse_sdr(&server.sdr).unwrap_or_else(|e| {
        unreadable.push(format!("SDR: {e}"));
        Vec::new()
    });
    for s in sensors.iter().filter(|s| s.sensor_type == 0x04) {
        let fan = s.number.wrapping_sub(model::fan_sensor(0));
        match server.readings.iter().find(|(n, _)| *n == s.number) {
            Some((_, Some(raw))) => {
                if s.level(*raw) >= Level::Critical {
                    let rpm = s.convert(*raw).unwrap_or(0.0);
                    add(
                        Part::Fan(fan),
                        Problem::FanStopped,
                        format!("{} reads {rpm:.0} RPM, past its lower critical", s.name),
                    );
                }
            }
            _ => unreadable.push(format!("{} has no reading", s.name)),
        }
    }
    for c in crawl.components("Fan") {
        if let Some(h) = c.health.as_deref().filter(|h| *h != "OK")
            && let Some(n) = c.id.strip_prefix("Fan").and_then(|n| n.parse().ok())
        {
            add(
                Part::Fan(n),
                Problem::FanStopped,
                format!("Redfish Health {h}"),
            );
        }
    }

    // Power supplies.
    for (id, input) in crawl.power_inputs() {
        if let Some(input) = input.filter(|i| i != "Normal")
            && let Some(n) = id.strip_prefix("PSU").and_then(|n| n.parse().ok())
        {
            add(
                Part::Psu(n),
                Problem::NoInput,
                format!("Redfish LineInputStatus {input}"),
            );
        }
    }
    match ipmi::parse_sel(&server.sel) {
        Ok(records) => {
            let mut last: BTreeMap<u8, bool> = BTreeMap::new();
            for r in &records {
                if let SelRecord::System(e) = r
                    && e.description() == Some("Power Supply AC lost")
                {
                    last.insert(e.sensor, !e.deasserted);
                }
            }
            for (sensor, asserted) in last {
                if asserted {
                    let n = sensor.wrapping_sub(model::psu_sensor(0));
                    add(
                        Part::Psu(n),
                        Problem::NoInput,
                        "SEL: Power Supply AC lost, never deasserted".to_owned(),
                    );
                }
            }
        }
        Err(e) => unreadable.push(format!("SEL: {e}")),
    }

    // Drives.
    for d in &server.nvme {
        let bay = model::slot_at(&d.address).map_or(d.device.clone(), |s| s.label.to_owned());
        match nvme::parse(&d.page) {
            Ok(log) => {
                let bad = nvme::WARN_SPARE | nvme::WARN_RELIABILITY | nvme::WARN_READ_ONLY;
                let mut why = Vec::new();
                if log.critical_warning & bad != 0 {
                    why.push(format!("critical warning {}", log.warnings().join(", ")));
                }
                if log.spare_low() {
                    why.push(format!(
                        "spare {}% under its threshold {}%",
                        log.available_spare, log.spare_threshold
                    ));
                }
                if log.media_errors >= MEDIA_LIMIT {
                    why.push(format!("{} media errors", log.media_errors));
                }
                if !why.is_empty() {
                    add(Part::Drive(bay), Problem::DriveWearing, why.join("; "));
                }
            }
            Err(e) => unreadable.push(format!("{bay}: {e}")),
        }
    }

    // GPUs.
    for x in kernel::xids(&server.kernel_log) {
        if x.code == 79
            && let Some(slot) = model::slot_at(&x.address)
        {
            add(
                Part::Gpu(slot.label.to_owned()),
                Problem::OffTheBus,
                "Xid 79".to_owned(),
            );
        }
    }
    for slot in model::SLOTS.iter().filter(|s| s.kind == CardKind::Gpu) {
        if !server.pcie.iter().any(|d| d.address == slot.address) {
            add(
                Part::Gpu(slot.label.to_owned()),
                Problem::OffTheBus,
                "gone from the PCIe tree".to_owned(),
            );
        }
    }
    for c in crawl.components("PCIeDevice") {
        if c.state.as_deref() == Some("Absent")
            && let Some(slot) = model::slot_named(&c.id)
            && slot.kind == CardKind::Gpu
        {
            add(
                Part::Gpu(slot.label.to_owned()),
                Problem::OffTheBus,
                "Redfish State Absent".to_owned(),
            );
        }
    }

    // Links.
    let idle: BTreeSet<String> = kernel::gpu_states(&server.nvidia_smi)
        .into_iter()
        .filter(|(_, p)| *p >= 8)
        .map(|(bus, _)| kernel::sysfs_address(&bus))
        .collect();
    for device in &server.pcie {
        let Some(link) = kernel::link(device) else {
            unreadable.push(format!("{}: link files", device.address));
            continue;
        };
        let Some(slot) = model::slot_at(&device.address) else {
            continue;
        };
        let is_idle = idle.contains(&device.address);
        if !link.degraded(is_idle) {
            continue;
        }
        let slow = !is_idle && matches!((link.speed, link.max_speed), (Some(s), Some(m)) if s < m);
        let problem = if slow || link.aer_total >= AER_LIMIT {
            Problem::RiserSuspect
        } else {
            Problem::NotSeated
        };
        add(
            Part::Card(slot.label.to_owned()),
            problem,
            format!(
                "x{} of x{}, {} of {} tenths of GT/s, {} corrected errors",
                link.width,
                link.max_width,
                link.speed.unwrap_or(0),
                link.max_speed.unwrap_or(0),
                link.aer_total
            ),
        );
    }

    for (path, why) in &crawl.failed {
        unreadable.push(format!("{path}: {why}"));
    }
    Diagnosis {
        server: server.name.clone(),
        findings: found
            .into_iter()
            .map(|(part, (problem, evidence))| Finding {
                part,
                problem,
                evidence,
            })
            .collect(),
        unreadable,
        firmware: crawl.firmware(),
    }
}
