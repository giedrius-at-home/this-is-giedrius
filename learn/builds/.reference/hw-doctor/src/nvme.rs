//! Milestone 3: an NVMe drive's health, from its own log page.
//!
//! Every NVMe controller keeps the *SMART / Health Information* log page,
//! log identifier 02h, 512 bytes. The layout below is Linux's
//! `struct nvme_smart_log` in `include/linux/nvme.h` at v7.0 (the NVM
//! Express Base Specification defines it; this build checked Linux's
//! header, and nvme-cli 2.16's printing of it, not the specification).
//! Every number is little-endian.
//!
//! ```text
//! offset  size  field
//!      0     1  critical warning (bits below)
//!      1     2  composite temperature, in kelvins
//!      3     1  available spare, percent
//!      4     1  available spare threshold, percent
//!      5     1  percentage used (may pass 100)
//!      6     1  endurance group critical warning summary
//!     32    16  data units read
//!     48    16  data units written
//!     64    16  host read commands
//!     80    16  host write commands
//!     96    16  controller busy time, minutes
//!    112    16  power cycles
//!    128    16  power on hours
//!    144    16  unsafe shutdowns
//!    160    16  media and data integrity errors
//!    176    16  number of error information log entries
//! ```
//!
//! The 16-byte counters are 128-bit numbers; real ones do not fit in 64
//! bits in theory, and a decoder must not lose their high half. A *data
//! unit* is 1 000 units of 512 bytes (nvme-cli prints data units read
//! with that scale), so one unit is 512 000 bytes.
//!
//! Critical warning bits (Linux's `NVME_SMART_CRIT_*`): bit 0 available
//! spare below its threshold, bit 1 a temperature past a threshold, bit 2
//! reliability degraded by media or internal errors, bit 3 the media
//! placed in read-only mode, bit 4 the volatile memory backup failed.

/// The log page's length.
pub const PAGE_LEN: usize = 512;
/// Bytes in a data unit.
pub const DATA_UNIT_BYTES: u128 = 512_000;

/// The critical warning bits.
pub const WARN_SPARE: u8 = 1 << 0;
pub const WARN_TEMPERATURE: u8 = 1 << 1;
pub const WARN_RELIABILITY: u8 = 1 << 2;
pub const WARN_READ_ONLY: u8 = 1 << 3;
pub const WARN_VOLATILE_BACKUP: u8 = 1 << 4;

/// The page decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartLog {
    pub critical_warning: u8,
    pub temperature_kelvin: u16,
    pub available_spare: u8,
    pub spare_threshold: u8,
    pub percentage_used: u8,
    pub data_units_read: u128,
    pub data_units_written: u128,
    pub host_read_commands: u128,
    pub host_write_commands: u128,
    pub controller_busy_minutes: u128,
    pub power_cycles: u128,
    pub power_on_hours: u128,
    pub unsafe_shutdowns: u128,
    pub media_errors: u128,
    pub error_log_entries: u128,
}

/// What is wrong with the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NvmeError {
    /// Not 512 bytes.
    WrongLength(usize),
}

impl std::fmt::Display for NvmeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for NvmeError {}

/// Decodes a log page.
///
/// # Errors
///
/// [`NvmeError::WrongLength`] unless `page` is exactly 512 bytes.
pub fn parse(page: &[u8]) -> Result<SmartLog, NvmeError> {
    if page.len() != PAGE_LEN {
        return Err(NvmeError::WrongLength(page.len()));
    }
    let wide = |at: usize| {
        let mut b = [0u8; 16];
        b.copy_from_slice(&page[at..at + 16]);
        u128::from_le_bytes(b)
    };
    Ok(SmartLog {
        critical_warning: page[0],
        temperature_kelvin: u16::from_le_bytes([page[1], page[2]]),
        available_spare: page[3],
        spare_threshold: page[4],
        percentage_used: page[5],
        data_units_read: wide(32),
        data_units_written: wide(48),
        host_read_commands: wide(64),
        host_write_commands: wide(80),
        controller_busy_minutes: wide(96),
        power_cycles: wide(112),
        power_on_hours: wide(128),
        unsafe_shutdowns: wide(144),
        media_errors: wide(160),
        error_log_entries: wide(176),
    })
}

impl SmartLog {
    /// The composite temperature in degrees Celsius (K − 273).
    pub fn temperature_celsius(&self) -> i32 {
        i32::from(self.temperature_kelvin) - 273
    }

    /// Bytes written: data units × 512 000.
    pub fn bytes_written(&self) -> u128 {
        self.data_units_written * DATA_UNIT_BYTES
    }

    pub fn bytes_read(&self) -> u128 {
        self.data_units_read * DATA_UNIT_BYTES
    }

    /// The spare is below its threshold (strictly: at the threshold is
    /// still enough).
    pub fn spare_low(&self) -> bool {
        self.available_spare < self.spare_threshold
    }

    /// The names of the critical warning bits set, in bit order:
    /// "spare", "temperature", "reliability", "read-only",
    /// "volatile backup".
    pub fn warnings(&self) -> Vec<&'static str> {
        let names = [
            "spare",
            "temperature",
            "reliability",
            "read-only",
            "volatile backup",
        ];
        names
            .iter()
            .enumerate()
            .filter(|(bit, _)| self.critical_warning & (1 << bit) != 0)
            .map(|(_, name)| *name)
            .collect()
    }
}
