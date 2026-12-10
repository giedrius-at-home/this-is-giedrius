//! Milestone 4: what the kernel says about the hardware.
//!
//! Four sources, as Linux v7.0 writes them, and NVIDIA's driver:
//!
//! **The log.** `dmesg` prints each line as `[seconds.micros] text`.
//!
//! **EDAC lines** (`drivers/edac/edac_mc.c`): a memory controller's
//! corrected (CE) or uncorrected (UE) errors. The source's format strings
//! are
//!
//! ```text
//! "%d CE %s%son %s (%s page:0x%lx offset:0x%lx grain:%ld syndrome:0x%lx%s%s)\n"
//! "%d UE %s%son %s (%s page:0x%lx offset:0x%lx grain:%ld%s%s)\n"
//! ```
//!
//! each printed after the prefix `EDAC MC%d: ` that `edac_mc_printk`
//! (`drivers/edac/edac_mc.h`) puts first. Filled in:
//!
//! ```text
//! EDAC MC0: 1 CE on CPU1_DIMM_A1 (csrow:0 channel:0 page:0x283 offset:0xce0 grain:8 syndrome:0x6ec3)
//! EDAC MC1: 1 UE memory read error on CPU2_DIMM_C1 (csrow:2 channel:2 page:0x91 offset:0x40 grain:8)
//! ```
//!
//! that is: the controller, the count, CE or UE, an optional message,
//! `on`, the label (which may be `unknown memory`, `any memory`, or
//! several joined by ` or `), then in parentheses the place, one
//! `layer:number` for each of the driver's layers (here `csrow` and
//! `channel`; drivers may also give `branch`, `slot` or `memory`), and the
//! page, offset, grain and, for a CE only, syndrome; any driver detail
//! follows ` - ` before the closing parenthesis. With no place known the
//! parenthesis opens on a space: `( page:...`. **The label is not the
//! hardware's**: it is whatever was written into the driver's
//! `dimm_label`, and a labels file can be wrong. The place is the
//! hardware's. On the model server (the errors lesson's map), `MC0` is
//! socket 1 and `MC1` socket 2; channel 0 is letter A; rows 0 and 1 are
//! slot 1's two ranks and rows 2 and 3 slot 2's; the slot's name is
//! `CPU<socket>_DIMM_<letter><slot>`.
//!
//! **Machine checks** (`arch/x86/kernel/cpu/mce/core.c`): the kernel's
//! summary of one is three lines after `mce: [Hardware Error]: `:
//! `CPU n: Machine Check: <mcgstatus> Bank b: <status as 16 hex digits>`,
//! then `TSC ...` with `ADDR a` and `MISC m` when those are valid, then
//! `PROCESSOR v:id TIME t SOCKET s APIC a microcode m`. The status word's
//! bits (`arch/x86/include/asm/mce.h`): 63 VAL, 62 OVER, 61 UC, 60 EN,
//! 59 MISCV, 58 ADDRV, 57 PCC; bits 52:38 the corrected error count;
//! bits 15:0 the MCA error code, which for a memory controller is the
//! compound code `000F 0000 1MMM CCCC`: MMM the transaction (100 is
//! memory scrubbing) and CCCC the channel. A real log seldom shows both
//! for one corrected memory error: `mce/core.c` prints these lines only
//! `if (mca_cfg.print_all || !(err->m.kflags))`, and an error that EDAC
//! or the kernel's corrected-error collector has handled is flagged. The
//! fleet prints both, to teach them side by side; a real machine would
//! with `mce=print_all`.
//!
//! **Xid lines**, from NVIDIA's driver: `NVRM: Xid (0000:9c:00): 79, ...`,
//! the GPU's PCI address without its function, then the code. NVIDIA's
//! pages show the address both bare and as `PCI:0000:9c:00` (the
//! operations course's *GPU health* lesson); the address kept is the
//! bare one. The prefix is case-sensitive: other drivers print "XID" for
//! other things.
//!
//! **PCIe links in sysfs** (`drivers/pci/pci-sysfs.c`): each device's
//! `current_link_speed` and `max_link_speed` read like `32.0 GT/s PCIe`
//! (2.5, 5.0, 8.0, 16.0, 32.0 or 64.0, or `Unknown`), its
//! `current_link_width` and `max_link_width` a number, each ending in a
//! newline; `aer_dev_correctable` (`drivers/pci/pcie/aer.c`) is one
//! `name count` line for each correctable error kind, then
//! `TOTAL_ERR_COR n`.

use crate::fleet::PcieDevice;
use crate::smbios::MemoryDevice;

/// One line of the log: seconds since boot, and its text.
pub fn split_line(line: &str) -> Option<(f64, &str)> {
    let rest = line.strip_prefix('[')?;
    let (time, text) = rest.split_once(']')?;
    let at = time.trim().parse().ok()?;
    Some((at, text.strip_prefix(' ').unwrap_or(text)))
}

/// One EDAC error line.
#[derive(Clone, Debug, PartialEq)]
pub struct EdacError {
    pub at: f64,
    pub mc: u8,
    pub count: u32,
    pub uncorrectable: bool,
    /// The driver's message, if any (`memory read error`).
    pub message: Option<String>,
    pub label: String,
    /// Every `layer:number` of the place, in order.
    pub layers: Vec<(String, u32)>,
    pub page: u64,
    pub offset: u64,
    pub grain: u64,
    pub syndrome: Option<u64>,
    pub detail: Option<String>,
}

/// Parses one EDAC error line's text (after the time stamp), or `None` if
/// it is not one.
pub fn parse_edac(text: &str) -> Option<EdacError> {
    let rest = text.strip_prefix("EDAC MC")?;
    let (mc, rest) = rest.split_once(": ")?;
    let mc = mc.parse().ok()?;
    let (count, rest) = rest.split_once(' ')?;
    let count = count.parse().ok()?;
    let (kind, rest) = rest.split_once(' ')?;
    let uncorrectable = match kind {
        "CE" => false,
        "UE" => true,
        _ => return None,
    };
    // An optional message, then "on ", the label, " (".
    let (message, rest) = if let Some(r) = rest.strip_prefix("on ") {
        (None, r)
    } else {
        let (m, r) = rest.split_once(" on ")?;
        (Some(m.to_owned()), r)
    };
    let (label, rest) = rest.split_once(" (")?;
    let inner = rest.strip_suffix(')')?;
    let (inner, detail) = match inner.split_once(" - ") {
        Some((i, d)) => (i, Some(d.to_owned())),
        None => (inner, None),
    };
    let mut e = EdacError {
        at: 0.0,
        mc,
        count,
        uncorrectable,
        message,
        label: label.to_owned(),
        layers: Vec::new(),
        page: 0,
        offset: 0,
        grain: 0,
        syndrome: None,
        detail,
    };
    for field in inner.split_whitespace() {
        let (key, value) = field.split_once(':')?;
        match key {
            "page" => e.page = hex(value)?,
            "offset" => e.offset = hex(value)?,
            "grain" => e.grain = value.parse().ok()?,
            "syndrome" => e.syndrome = Some(hex(value)?),
            layer => e.layers.push((layer.to_owned(), value.parse().ok()?)),
        }
    }
    Some(e)
}

fn hex(s: &str) -> Option<u64> {
    u64::from_str_radix(s.strip_prefix("0x")?, 16).ok()
}

impl EdacError {
    fn layer(&self, name: &str) -> Option<u32> {
        self.layers.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    /// The DIMM slot the error is in, by its place on the model server,
    /// never by its label: `None` when the line gives no row (or slot)
    /// and channel.
    pub fn slot(&self) -> Option<String> {
        let channel = self.layer("channel")?;
        let slot = match self.layer("slot") {
            Some(s) => s + 1,
            None => self.layer("csrow")? / 2 + 1,
        };
        if channel > 25 {
            return None;
        }
        let letter = char::from(b'A' + channel as u8);
        Some(format!("CPU{}_DIMM_{letter}{slot}", u32::from(self.mc) + 1))
    }
}

/// The memory device (SMBIOS type 17, milestone 1) the error is in: the
/// one whose Device Locator is the error's [`EdacError::slot`]. `None`
/// when the line has no place or the tables have no such slot.
pub fn locate<'a>(error: &EdacError, memory: &'a [MemoryDevice]) -> Option<&'a MemoryDevice> {
    let slot = error.slot()?;
    memory
        .iter()
        .find(|m| m.device_locator.as_deref() == Some(slot.as_str()))
}

/// Every EDAC error line in a log, with its time.
pub fn edac_errors(log: &str) -> Vec<EdacError> {
    log.lines()
        .filter_map(|line| {
            let (at, text) = split_line(line)?;
            let mut e = parse_edac(text)?;
            e.at = at;
            Some(e)
        })
        .collect()
}

/// A machine check's status word, decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct McaStatus {
    pub valid: bool,
    pub overflow: bool,
    pub uncorrected: bool,
    pub enabled: bool,
    pub misc_valid: bool,
    pub addr_valid: bool,
    pub context_corrupt: bool,
    /// Bits 52:38.
    pub corrected_count: u16,
    /// Bits 15:0.
    pub code: u16,
}

pub fn decode_status(status: u64) -> McaStatus {
    let bit = |n: u32| status >> n & 1 == 1;
    McaStatus {
        valid: bit(63),
        overflow: bit(62),
        uncorrected: bit(61),
        enabled: bit(60),
        misc_valid: bit(59),
        addr_valid: bit(58),
        context_corrupt: bit(57),
        corrected_count: (status >> 38 & 0x7FFF) as u16,
        code: (status & 0xFFFF) as u16,
    }
}

impl McaStatus {
    /// For a memory controller's compound code `000F 0000 1MMM CCCC`, the
    /// transaction MMM and the channel CCCC; `None` for any other code.
    pub fn memory(&self) -> Option<(u8, u8)> {
        (self.code & 0xEF80 == 0x0080)
            .then_some((((self.code >> 4) & 0x7) as u8, (self.code & 0xF) as u8))
    }
}

/// One machine check from the log.
#[derive(Clone, Debug, PartialEq)]
pub struct MachineCheck {
    pub at: f64,
    pub cpu: u32,
    pub bank: u32,
    pub status: McaStatus,
    pub addr: Option<u64>,
    pub socket: Option<u32>,
}

/// Every machine check in a log: each `Machine Check` line, with the
/// `ADDR` and `SOCKET` of the lines that follow it.
pub fn machine_checks(log: &str) -> Vec<MachineCheck> {
    let mut out: Vec<MachineCheck> = Vec::new();
    for line in log.lines() {
        let Some((at, text)) = split_line(line) else {
            continue;
        };
        let Some(text) = text.strip_prefix("mce: [Hardware Error]: ") else {
            continue;
        };
        let words: Vec<&str> = text.split_whitespace().collect();
        if let Some(rest) = text.strip_prefix("CPU ")
            && text.contains("Machine Check")
        {
            let cpu = rest.split(':').next().and_then(|c| c.parse().ok());
            let bank = words
                .iter()
                .position(|w| *w == "Bank")
                .and_then(|i| words.get(i + 1))
                .and_then(|b| b.trim_end_matches(':').parse().ok());
            let status = words.last().and_then(|s| u64::from_str_radix(s, 16).ok());
            if let (Some(cpu), Some(bank), Some(status)) = (cpu, bank, status) {
                out.push(MachineCheck {
                    at,
                    cpu,
                    bank,
                    status: decode_status(status),
                    addr: None,
                    socket: None,
                });
            }
        } else if let Some(last) = out.last_mut() {
            let after = |key: &str| {
                words
                    .iter()
                    .position(|w| *w == key)
                    .and_then(|i| words.get(i + 1))
                    .copied()
            };
            if let Some(a) = after("ADDR") {
                last.addr = u64::from_str_radix(a, 16).ok();
            }
            if let Some(s) = after("SOCKET") {
                last.socket = s.parse().ok();
            }
        }
    }
    out
}

/// One Xid line.
#[derive(Clone, Debug, PartialEq)]
pub struct Xid {
    pub at: f64,
    /// The address as printed, without its function and without a
    /// `PCI:` in front.
    pub address: String,
    pub code: u32,
}

/// Every NVIDIA Xid in a log.
pub fn xids(log: &str) -> Vec<Xid> {
    log.lines()
        .filter_map(|line| {
            let (at, text) = split_line(line)?;
            let rest = text.strip_prefix("NVRM: Xid (")?;
            let (address, rest) = rest.split_once("): ")?;
            let address = address.strip_prefix("PCI:").unwrap_or(address);
            let code = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()?;
            Some(Xid {
                at,
                address: address.to_owned(),
                code,
            })
        })
        .collect()
}

/// A link speed in tenths of a GT/s (`32.0 GT/s PCIe` is 320), or `None`
/// for `Unknown` or anything else.
pub fn parse_speed(text: &str) -> Option<u32> {
    let number = text.trim().strip_suffix(" GT/s PCIe")?;
    let (whole, tenth) = number.split_once('.')?;
    if tenth.len() != 1 {
        return None;
    }
    Some(whole.parse::<u32>().ok()? * 10 + tenth.parse::<u32>().ok()?)
}

/// A device's link, from its sysfs files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub address: String,
    pub speed: Option<u32>,
    pub max_speed: Option<u32>,
    pub width: u32,
    pub max_width: u32,
    /// The correctable AER counts by name, without the total.
    pub aer: Vec<(String, u64)>,
    pub aer_total: u64,
}

/// Reads a device's link files; `None` when a width is missing or not a
/// number.
pub fn link(device: &PcieDevice) -> Option<Link> {
    let number = |name| device.file(name)?.trim().parse().ok();
    let mut aer = Vec::new();
    let mut aer_total = 0;
    for line in device.file("aer_dev_correctable").unwrap_or("").lines() {
        if let Some((name, n)) = line.split_once(' ')
            && let Ok(n) = n.trim().parse()
        {
            if name == "TOTAL_ERR_COR" {
                aer_total = n;
            } else {
                aer.push((name.to_owned(), n));
            }
        }
    }
    Some(Link {
        address: device.address.clone(),
        speed: device.file("current_link_speed").and_then(parse_speed),
        max_speed: device.file("max_link_speed").and_then(parse_speed),
        width: number("current_link_width")?,
        max_width: number("max_link_width")?,
        aer,
        aer_total,
    })
}

/// The width the kernel writes when it cannot read a device's link
/// capability: `PCIE_LNK_WIDTH_UNKNOWN`, FFh (`include/linux/pci.h`).
pub const WIDTH_UNKNOWN: u32 = 0xFF;

impl Link {
    /// Trained below what it can do: narrower than its maximum width, or
    /// slower than its maximum speed when the device is not idle (an idle
    /// GPU drops its link's speed by design, never its width). A maximum
    /// width of [`WIDTH_UNKNOWN`] is no maximum, and an unknown speed is
    /// no evidence.
    pub fn degraded(&self, idle: bool) -> bool {
        let slow = match (self.speed, self.max_speed) {
            (Some(s), Some(m)) => s < m,
            _ => false,
        };
        let narrow = self.max_width != WIDTH_UNKNOWN && self.width < self.max_width;
        narrow || (slow && !idle)
    }
}

/// From `nvidia-smi -q`: each GPU's bus ID (as printed) and its
/// performance state number (`P8` is 8).
pub fn gpu_states(nvidia_smi: &str) -> Vec<(String, u8)> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in nvidia_smi.lines() {
        if let Some(bus) = line.strip_prefix("GPU ") {
            current = Some(bus.trim().to_owned());
        } else if let Some((key, value)) = line.split_once(':')
            && key.trim() == "Performance State"
            && let Some(bus) = current.take()
            && let Some(p) = value.trim().strip_prefix('P').and_then(|p| p.parse().ok())
        {
            out.push((bus, p));
        }
    }
    out
}

/// A bus ID as nvidia-smi prints it (`00000000:9C:00.0`) as a sysfs
/// address (`0000:9c:00.0`).
pub fn sysfs_address(bus_id: &str) -> String {
    let lower = bus_id.to_ascii_lowercase();
    match lower.split_once(':') {
        Some((domain, rest)) if domain.len() == 8 => format!("{}:{rest}", &domain[4..]),
        _ => lower,
    }
}
