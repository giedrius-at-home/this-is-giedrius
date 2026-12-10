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
    todo!()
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
    todo!()
}


impl EdacError {

    /// The DIMM slot the error is in, by its place on the model server,
    /// never by its label: `None` when the line gives no row (or slot)
    /// and channel.
    pub fn slot(&self) -> Option<String> {
        todo!()
    }
}

/// The memory device (SMBIOS type 17, milestone 1) the error is in: the
/// one whose Device Locator is the error's [`EdacError::slot`]. `None`
/// when the line has no place or the tables have no such slot.
pub fn locate<'a>(error: &EdacError, memory: &'a [MemoryDevice]) -> Option<&'a MemoryDevice> {
    todo!()
}

/// Every EDAC error line in a log, with its time.
pub fn edac_errors(log: &str) -> Vec<EdacError> {
    todo!()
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
    todo!()
}

impl McaStatus {
    /// For a memory controller's compound code `000F 0000 1MMM CCCC`, the
    /// transaction MMM and the channel CCCC; `None` for any other code.
    pub fn memory(&self) -> Option<(u8, u8)> {
        todo!()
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
    todo!()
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
    todo!()
}

/// A link speed in tenths of a GT/s (`32.0 GT/s PCIe` is 320), or `None`
/// for `Unknown` or anything else.
pub fn parse_speed(text: &str) -> Option<u32> {
    todo!()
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
    todo!()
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
        todo!()
    }
}

/// From `nvidia-smi -q`: each GPU's bus ID (as printed) and its
/// performance state number (`P8` is 8).
pub fn gpu_states(nvidia_smi: &str) -> Vec<(String, u8)> {
    todo!()
}

/// A bus ID as nvidia-smi prints it (`00000000:9C:00.0`) as a sysfs
/// address (`0000:9c:00.0`).
pub fn sysfs_address(bus_id: &str) -> String {
    todo!()
}
