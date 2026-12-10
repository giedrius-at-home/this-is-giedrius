//! GIVEN: the fault planter. You do not write this module, and your
//! diagnosis must never read what it did (a test checks your sources).
//!
//! In every fleet [`Fleet::generate`](crate::fleet::Fleet::generate)
//! makes, the planter breaks seven parts, one of each kind, on six
//! servers: one server always gets two. What each fault leaves behind,
//! and where, is listed with its kind; the diagnosis has to find it from
//! those traces alone.

use crate::diagnose::{Diagnosis, Part};
use crate::fleet::{self, Fleet, LogLine, SelEntry, State, UPTIME};
use crate::model::{self, CardKind};
use crate::report::Report;
use crate::rng::Rng;

/// One broken part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A DIMM whose correctable errors climb over the day, spread over
    /// many pages, by its Device Locator. When `uncorrectable`, it ends
    /// with an uncorrectable error. Traces: EDAC lines (whose label may
    /// be wrong, when the labels file is), machine-check summaries,
    /// SEL memory events, and the DIMM's `Health` in Redfish (`Warning`,
    /// or `Critical` after a UE).
    FailingDimm {
        locator: String,
        uncorrectable: bool,
    },
    /// Fan `fan` (1 to 6) has stopped. Traces: its SDR reading at 0, below
    /// its lower non-recoverable threshold; SEL threshold events; its
    /// `Health` `Critical` in Redfish; the other fans faster and the
    /// exhaust hotter.
    FailedFan { fan: u8 },
    /// Supply `psu` (1 to 4) has no input, so the node has lost its N+N
    /// redundancy. Traces: `LineInputStatus` `LossOfInput` and `Health`
    /// `Warning` in Redfish; a SEL "Power Supply AC lost" event, never
    /// deasserted.
    PsuNoInput { psu: u8 },
    /// The NVMe drive in bay `bay` (1 to 4) is wearing out. Traces: media
    /// and data integrity errors, Available Spare below its threshold and
    /// the critical warning bits in its SMART / Health log; its `Health`
    /// `Warning` in Redfish.
    WornDrive { bay: u8 },
    /// GPU `gpu` (1 to 4) has fallen off the bus. Traces: an Xid 79 line;
    /// gone from the PCIe tree and from `nvidia-smi`; its PCIeDevice's
    /// `State` `Absent` in Redfish.
    GpuOffBus { gpu: u8 },
    /// The firmware `component` runs `version`, older than the fleet's.
    /// Traces: its SoftwareInventory in Redfish (and, for the BIOS, SMBIOS
    /// type 0).
    FirmwareBehind { component: String, version: String },
    /// The card in slot `slot` (a GPU or NIC slot's label) trained below
    /// its capability: with `riser` (GPUs only, each on its own riser), at
    /// 16 GT/s x8 with corrected AER errors (a damaged riser); without, at
    /// full speed and x8 with no errors (not fully seated). Traces: its sysfs link files
    /// and AER counts, a kernel line, its PCIeDevice in Redfish, and for
    /// a GPU, `nvidia-smi`.
    DegradedLink { slot: String, riser: bool },
}

/// A fault and the server it was planted on (an index into
/// `Fleet::servers`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planted {
    pub server: usize,
    pub fault: Fault,
}

/// The versions a server behind the fleet runs.
const BEHIND: [&str; 4] = ["2.8.12", "5.9.3", "22.39.1002", "1.2.4"];

/// Plants the seven faults in `states`, never the firmware one on the
/// canary (whose BIOS is ahead).
pub(crate) fn plant(rng: &mut Rng, states: &mut [State], canary: usize) -> Vec<Planted> {
    // Six distinct servers; the seventh fault shares one of them.
    let mut servers: Vec<usize> = Vec::new();
    while servers.len() < 6 {
        let s = rng.below(states.len() as u64) as usize;
        if !servers.contains(&s) {
            servers.push(s);
        }
    }
    let doubled = servers[rng.below(6) as usize];
    servers.push(doubled);
    // Seven kinds in a random order.
    let mut kinds: Vec<u8> = (0..7).collect();
    for i in (1..kinds.len()).rev() {
        let j = rng.below(i as u64 + 1) as usize;
        kinds.swap(i, j);
    }
    // The firmware fault never lands on the canary: move it if it would.
    if let Some(at) = kinds.iter().position(|&k| k == 5)
        && servers[at] == canary
    {
        let other = (0..7).find(|&i| servers[i] != canary).unwrap_or(0);
        kinds.swap(at, other);
    }
    let mut planted = Vec::new();
    for (&kind, &server) in kinds.iter().zip(&servers) {
        let fault = apply(rng, &mut states[server], kind);
        planted.push(Planted { server, fault });
    }
    planted
}

fn apply(rng: &mut Rng, s: &mut State, kind: u8) -> Fault {
    match kind {
        0 => failing_dimm(rng, s),
        1 => {
            let fan = rng.range(1, 6) as u8;
            let i = usize::from(fan - 1);
            s.fans[i] = Some(0);
            s.fan_health[i] = "Critical";
            for (j, reading) in s.fans.iter_mut().enumerate() {
                if j != i && reading.is_some() {
                    *reading = Some(rng.range(84, 92) as u8);
                }
            }
            s.delta_c = rng.range(29, 33) as u8;
            let at = fleet::SEL_START + rng.range(20_000, 60_000) as u32;
            let sensor = model::fan_sensor(fan);
            // Lower critical going low, then lower non-recoverable going
            // low: data 1 says bytes 2 and 3 hold the reading and the
            // threshold.
            for (offset, threshold, after) in [(0x02u8, 5u8, 0u32), (0x04, 3, 2)] {
                s.sel.push(SelEntry::System {
                    at: at + after,
                    sensor_type: 0x04,
                    sensor,
                    dir_type: 0x01,
                    data: [0x50 | offset, 0, threshold],
                });
            }
            Fault::FailedFan { fan }
        }
        2 => {
            let psu = rng.range(1, 4) as u8;
            s.psu_input[usize::from(psu - 1)] = false;
            // After any passing loss of input the noise put in the SEL.
            s.sel.push(SelEntry::System {
                at: fleet::SEL_START + rng.range(81_000, 85_000) as u32,
                sensor_type: 0x08,
                sensor: model::psu_sensor(psu),
                dir_type: 0x6F,
                data: [0x03, 0xFF, 0xFF],
            });
            Fault::PsuNoInput { psu }
        }
        3 => {
            let bay = rng.range(1, 4) as u8;
            let d = &mut s.drives[usize::from(bay - 1)];
            d.media_errors = u128::from(rng.range(20, 400));
            d.spare_threshold = 10;
            d.spare = rng.range(2, 9) as u8;
            d.critical_warning = 0x01 | if d.media_errors > 100 { 0x04 } else { 0 };
            d.used = d.used.max(rng.range(60, 95) as u8);
            d.health = "Warning";
            Fault::WornDrive { bay }
        }
        4 => {
            // A GPU whose link is whole, so that a degraded link planted
            // on the same server stays visible.
            let whole: Vec<usize> = (0..4)
                .filter(|&i| {
                    s.links
                        .get(model::SLOTS[i].address)
                        .is_some_and(|l| l.width == model::SLOTS[i].max_width)
                })
                .collect();
            let i = *rng.pick(&whole);
            let gpu = i as u8 + 1;
            s.gpus[i] = (false, 0);
            let bus = &model::SLOTS[i].address[..10];
            let at = rng.unit() * UPTIME;
            let pci = fleet::xid_prefix(s.index);
            s.log.push(LogLine {
                at,
                text: format!("NVRM: Xid ({pci}{bus}): 79, no pid"),
            });
            Fault::GpuOffBus { gpu }
        }
        5 => {
            let c = rng.below(4) as usize;
            s.firmware[c] = BEHIND[c].to_owned();
            Fault::FirmwareBehind {
                component: model::FIRMWARE[c].to_owned(),
                version: BEHIND[c].to_owned(),
            }
        }
        _ => degraded_link(rng, s),
    }
}

fn failing_dimm(rng: &mut Rng, s: &mut State) -> Fault {
    let place = fleet::random_dimm(rng);
    let locator = fleet::locator(place);
    // The labels file got this slot wrong four times in ten.
    let label = if rng.chance(0.4) {
        fleet::neighbour(place)
    } else {
        locator.clone()
    };
    let uncorrectable = rng.chance(0.3);
    let lines = rng.range(30, 60);
    let start = rng.unit() * UPTIME / 3.0;
    let step = (UPTIME - start) / (lines as f64 + 2.0);
    let mut at = start;
    for k in 0..lines {
        // Climbing: a few at first, dozens a line by the end.
        let count = 1 + (k * k / 40) as u32 + rng.below(3) as u32;
        let page = rng.range(0x1000, 0xfffff);
        s.edac_line(at, place, count, false, &label, page, rng);
        if k % 10 == 9 {
            // The machine check behind it: valid, corrected, with an
            // address and more in MISC; memory scrubbing on its channel.
            let status: u64 = (1 << 63)
                | (1 << 59)
                | (1 << 58)
                | (u64::from(count.min(0x7FFF)) << 38)
                | 0x00C0
                | u64::from(place.1);
            mce(s, at + 0.000_1, place, status, page, rng);
        }
        at += step;
    }
    if uncorrectable {
        let page = rng.range(0x1000, 0xfffff);
        s.edac_line(at, place, 1, true, &label, page, rng);
        // Valid, uncorrected, enabled, MISC and ADDR valid; a memory read
        // error on its channel.
        let status: u64 =
            (1 << 63) | (1 << 61) | (1 << 60) | (1 << 59) | (1 << 58) | 0x0090 | u64::from(place.1);
        mce(s, at + 0.000_1, place, status, page, rng);
    }
    s.dimm_health.insert(
        locator.clone(),
        if uncorrectable { "Critical" } else { "Warning" },
    );
    // The BMC saw it too: Correctable ECC, then the logging limit.
    let at = fleet::SEL_START + rng.range(40_000, 60_000) as u32;
    for (offset, after) in [(0x00u8, 0u32), (0x05, 600)] {
        s.sel.push(SelEntry::System {
            at: at + after,
            sensor_type: 0x0C,
            sensor: 0x00,
            dir_type: 0x6F,
            data: [0x20 | offset, 0xFF, (place.1 << 4) | place.0],
        });
    }
    Fault::FailingDimm {
        locator,
        uncorrectable,
    }
}

/// The three lines `__print_mce()` prints for one machine check.
fn mce(s: &mut State, at: f64, place: (u8, u8, u8), status: u64, page: u64, rng: &mut Rng) {
    let cpu = u64::from(place.0 - 1) * 64 + rng.below(64);
    s.log.push(LogLine {
        at,
        text: format!("mce: [Hardware Error]: CPU {cpu}: Machine Check: 0 Bank 13: {status:016x}"),
    });
    let addr = page << 12 | (rng.below(0x1000) & !0x3F);
    s.log.push(LogLine {
        at,
        text: format!(
            "mce: [Hardware Error]: TSC 0 ADDR {addr:x} MISC {:x} ",
            0x8c_u64
        ),
    });
    s.log.push(LogLine {
        at,
        text: format!(
            "mce: [Hardware Error]: PROCESSOR 2:a10f11 TIME {} SOCKET {} APIC {:x} microcode aa000123",
            u64::from(fleet::SEL_START) + at as u64,
            place.0 - 1,
            cpu * 2
        ),
    });
}

fn degraded_link(rng: &mut Rng, s: &mut State) -> Fault {
    // A GPU or NIC slot whose card is there and not idle.
    let candidates: Vec<usize> = (0..8)
        .filter(|&i| i >= 4 || (s.gpus[i].0 && s.gpus[i].1 == 0))
        .collect();
    let i = *rng.pick(&candidates);
    let slot = &model::SLOTS[i];
    // Each GPU sits on its own riser; a NIC has none to break.
    let riser = slot.kind == CardKind::Gpu && rng.chance(0.5);
    let link = s
        .links
        .get_mut(slot.address)
        .expect("every slot has a link");
    link.width = 8;
    if riser {
        link.speed = "16.0 GT/s PCIe";
        link.aer.push(("BadTLP", rng.range(300, 2_000)));
        link.aer.push(("BadDLLP", rng.range(50, 300)));
    }
    // pcie_report_downtraining(): available against capable, in the
    // kernel's integer Mb/s a lane (PCIE_SPEED2MBS_ENC). The device the
    // line names after "link at" is the one pcie_bandwidth_available()
    // finds limiting, walking up from the card: the farthest upstream
    // with as little bandwidth, which for a card on a narrow link is the
    // port above it (as in the errors lesson's line).
    let lane = if riser { 15_753u32 } else { 31_507 };
    let avail = lane * 8;
    let capable = 31_507u32 * 16;
    let speed = if riser {
        "16.0 GT/s PCIe"
    } else {
        "32.0 GT/s PCIe"
    };
    s.log.push(LogLine {
        at: 4.0 + rng.unit(),
        text: format!(
            "pci {}: {}.{:03} Gb/s available PCIe bandwidth, limited by {speed} x8 link at {} (capable of {}.{:03} Gb/s with 32.0 GT/s PCIe x16 link)",
            slot.address,
            avail / 1000,
            avail % 1000,
            fleet::root_port(slot.address),
            capable / 1000,
            capable % 1000
        ),
    });
    Fault::DegradedLink {
        slot: slot.label.to_owned(),
        riser,
    }
}

impl Fault {
    /// The part a diagnosis should name for this fault; `None` for
    /// firmware, which is the report's to find.
    pub fn part(&self) -> Option<Part> {
        match self {
            Fault::FailingDimm { locator, .. } => Some(Part::Dimm(locator.clone())),
            Fault::FailedFan { fan } => Some(Part::Fan(*fan)),
            Fault::PsuNoInput { psu } => Some(Part::Psu(*psu)),
            Fault::WornDrive { bay } => Some(Part::Drive(format!("Bay {bay}"))),
            Fault::GpuOffBus { gpu } => Some(Part::Gpu(format!("GPU{gpu}"))),
            Fault::DegradedLink { slot, .. } => Some(Part::Card(slot.clone())),
            Fault::FirmwareBehind { .. } => None,
        }
    }
}

/// How a diagnosis of a fleet compares with what was planted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    /// Planted faults named, at the right server and part.
    pub found: u32,
    /// Planted faults not named.
    pub missed: u32,
    /// Parts named, or firmware called behind, where nothing was
    /// planted: a healthy part accused.
    pub false_accusations: u32,
}

impl std::ops::AddAssign for Score {
    fn add_assign(&mut self, other: Score) {
        self.found += other.found;
        self.missed += other.missed;
        self.false_accusations += other.false_accusations;
    }
}

fn firmware_action(fleet: &Fleet, p: &Planted, server: &str, text: &str) -> bool {
    match &p.fault {
        Fault::FirmwareBehind { component, version } => {
            fleet.servers[p.server].name == server
                && text.starts_with(&format!("update {component} from {version} to "))
        }
        _ => false,
    }
}

/// Scores each server's findings, and the report's firmware actions,
/// against what was planted. `diagnoses` is in the fleet's server order.
pub fn score(fleet: &Fleet, diagnoses: &[Diagnosis], report: &Report) -> Score {
    let mut s = Score::default();
    let planted = fleet.planted();
    for p in planted {
        let named = match p.fault.part() {
            Some(part) => diagnoses
                .get(p.server)
                .is_some_and(|d| d.findings.iter().any(|f| f.part == part)),
            None => report
                .actions
                .iter()
                .any(|a| firmware_action(fleet, p, &a.server, &a.text)),
        };
        if named {
            s.found += 1;
        } else {
            s.missed += 1;
        }
    }
    for (i, d) in diagnoses.iter().enumerate() {
        for f in &d.findings {
            let real = planted
                .iter()
                .any(|p| p.server == i && p.fault.part().as_ref() == Some(&f.part));
            if !real {
                s.false_accusations += 1;
            }
        }
    }
    for a in report
        .actions
        .iter()
        .filter(|a| a.text.starts_with("update "))
    {
        if !planted
            .iter()
            .any(|p| firmware_action(fleet, p, &a.server, &a.text))
        {
            s.false_accusations += 1;
        }
    }
    s
}
