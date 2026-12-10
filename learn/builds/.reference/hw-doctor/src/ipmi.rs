//! Milestone 2: IPMI's sensor records and event log.
//!
//! A BMC keeps two byte formats this module reads. Intel's IPMI v2.0
//! specification defines them; its site refuses automated readers, so
//! the layouts below are as ipmitool 1.8.19 (tag `IPMITOOL_1_8_19`,
//! `include/ipmitool/ipmi_sdr.h` and `ipmi_sel.h`) declares and decodes
//! them, offsets counted from the first byte of the record.
//!
//! **A sensor data record (SDR)** starts with a 5-byte header: record ID
//! (word), SDR version (51h), record type, and the length of the rest
//! (byte). The next record starts `5 + length` bytes on. Type 01h, the
//! *full sensor record*, describes one analog sensor:
//!
//! ```text
//!  7      sensor number
//! 12      sensor type (01h temperature, 02h voltage, 04h fan, ...)
//! 13      event/reading type (01h threshold)
//! 18      readable threshold mask: bit 0 lower non-critical, 1 lower
//!         critical, 2 lower non-recoverable, 3 upper non-critical,
//!         4 upper critical, 5 upper non-recoverable
//! 20      bits 7:6 analog data format: 0 unsigned, 1 one's complement,
//!         2 two's complement, 3 no analog reading
//! 21      base unit (01h degrees C, 04h volts, 12h RPM ...)
//! 23      linearization (00h linear)
//! 24      M, bits 7:0        25 bits 7:6: M, bits 9:8
//! 26      B, bits 7:0        27 bits 7:6: B, bits 9:8
//! 29      bits 7:4 R (result) exponent, bits 3:0 B exponent
//! 36..41  thresholds, raw: upper non-recoverable, upper critical,
//!         upper non-critical, lower non-recoverable, lower critical,
//!         lower non-critical
//! 47      ID string type/length: bits 4:0 the length
//! 48..    ID string
//! ```
//!
//! M and B are 10-bit two's complement numbers and the two exponents
//! 4-bit two's complement. A raw reading `x` (read as the analog data
//! format says) becomes a value in the sensor's unit by
//!
//! ```text
//! y = (M·x + B·10^Bexp) · 10^Rexp
//! ```
//!
//! **A system event log (SEL) record** is 16 bytes: record ID (word),
//! record type (byte), then by type. Type 02h, a *system event*: 3..6
//! time stamp (seconds since 1970, little-endian), 7..8 generator ID,
//! 9 event message format version, 10 sensor type, 11 sensor number,
//! 12 event direction (bit 7, 1 = deassertion) and event type (bits
//! 6:0: 01h threshold, 6Fh sensor-specific), 13..15 event data 1 to 3,
//! the offset in bits 3:0 of event data 1. Types C0h to DFh are OEM
//! records with a time stamp (3..6), a 3-byte manufacturer ID (7..9) and
//! 6 bytes of data (10..15); types E0h to FFh are OEM records of 13
//! bytes of data (3..15) and no time stamp. ipmitool prints a time stamp
//! below 20000000h as "Pre-Init": the BMC wrote it before its clock was
//! set, and it counts from the BMC's start, not from 1970.

use std::fmt;

/// What is wrong with the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IpmiError {
    /// A record at `offset` runs past the end of the bytes.
    Truncated { offset: usize },
    /// The SEL's length is not a whole number of 16-byte records.
    Ragged { len: usize },
}

impl fmt::Display for IpmiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for IpmiError {}

/// How a raw reading is to be read as a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnalogFormat {
    Unsigned,
    OnesComplement,
    TwosComplement,
    /// The sensor gives no analog reading.
    None,
}

/// The six thresholds, raw, each present when the readable mask says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Thresholds {
    pub lower_non_critical: Option<u8>,
    pub lower_critical: Option<u8>,
    pub lower_non_recoverable: Option<u8>,
    pub upper_non_critical: Option<u8>,
    pub upper_critical: Option<u8>,
    pub upper_non_recoverable: Option<u8>,
}

/// One full sensor record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sensor {
    pub record_id: u16,
    pub number: u8,
    pub name: String,
    pub sensor_type: u8,
    pub event_type: u8,
    pub unit: u8,
    pub format: AnalogFormat,
    pub linearization: u8,
    pub m: i16,
    pub b: i16,
    pub b_exp: i8,
    pub r_exp: i8,
    pub thresholds: Thresholds,
}

/// Where a reading stands against its sensor's thresholds: the most
/// severe one it has reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    NonCritical,
    Critical,
    NonRecoverable,
}

/// One SEL record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelRecord {
    System(SystemEvent),
    OemTimestamped {
        id: u16,
        kind: u8,
        timestamp: u32,
        manufacturer: [u8; 3],
        data: [u8; 6],
    },
    OemRaw {
        id: u16,
        kind: u8,
        data: [u8; 13],
    },
}

/// A record of type 02h.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemEvent {
    pub id: u16,
    pub timestamp: u32,
    pub generator: u16,
    pub sensor_type: u8,
    pub sensor: u8,
    /// Bits 6:0 of byte 12.
    pub event_type: u8,
    /// Bit 7 of byte 12.
    pub deasserted: bool,
    /// Bits 3:0 of event data 1.
    pub offset: u8,
    pub data: [u8; 3],
}

/// Sign-extends the low `bits` bits of `value` as two's complement.
pub fn twos(value: u16, bits: u32) -> i16 {
    let shift = 16 - bits;
    ((value << shift) as i16) >> shift
}

/// Reads every record of an SDR repository and returns the full sensor
/// records (type 01h), in order; other record types are skipped by their
/// length.
///
/// # Errors
///
/// [`IpmiError::Truncated`] when a record, or a full record's ID string,
/// runs past the end of `bytes`.
pub fn parse_sdr(bytes: &[u8]) -> Result<Vec<Sensor>, IpmiError> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let header = bytes
            .get(at..at + 5)
            .ok_or(IpmiError::Truncated { offset: at })?;
        let end = at + 5 + usize::from(header[4]);
        let r = bytes
            .get(at..end)
            .ok_or(IpmiError::Truncated { offset: at })?;
        if header[3] == 0x01 {
            out.push(full_record(r).ok_or(IpmiError::Truncated { offset: at })?);
        }
        at = end;
    }
    Ok(out)
}

fn full_record(r: &[u8]) -> Option<Sensor> {
    if r.len() < 48 {
        return None;
    }
    let name_len = usize::from(r[47] & 0x1F);
    let name = r.get(48..48 + name_len)?;
    let mask = r[18];
    let at = |bit: u8, offset: usize| (mask & (1 << bit) != 0).then_some(r[offset]);
    Some(Sensor {
        record_id: u16::from_le_bytes([r[0], r[1]]),
        number: r[7],
        name: String::from_utf8_lossy(name).into_owned(),
        sensor_type: r[12],
        event_type: r[13],
        unit: r[21],
        format: match r[20] >> 6 {
            0 => AnalogFormat::Unsigned,
            1 => AnalogFormat::OnesComplement,
            2 => AnalogFormat::TwosComplement,
            _ => AnalogFormat::None,
        },
        linearization: r[23] & 0x7F,
        m: twos(u16::from(r[24]) | (u16::from(r[25] >> 6) << 8), 10),
        b: twos(u16::from(r[26]) | (u16::from(r[27] >> 6) << 8), 10),
        b_exp: twos(u16::from(r[29] & 0x0F), 4) as i8,
        r_exp: twos(u16::from(r[29] >> 4), 4) as i8,
        thresholds: Thresholds {
            upper_non_recoverable: at(5, 36),
            upper_critical: at(4, 37),
            upper_non_critical: at(3, 38),
            lower_non_recoverable: at(2, 39),
            lower_critical: at(1, 40),
            lower_non_critical: at(0, 41),
        },
    })
}

impl Sensor {
    /// The raw byte as the number `x` of the formula: unsigned, one's
    /// complement or two's complement. `None` for a sensor with no
    /// analog reading.
    pub fn raw_value(&self, raw: u8) -> Option<i32> {
        match self.format {
            AnalogFormat::Unsigned => Some(i32::from(raw)),
            AnalogFormat::TwosComplement => Some(i32::from(raw as i8)),
            AnalogFormat::OnesComplement => {
                if raw & 0x80 == 0 {
                    Some(i32::from(raw))
                } else {
                    Some(-i32::from(!raw))
                }
            }
            AnalogFormat::None => None,
        }
    }

    /// The reading in the sensor's unit. `None` when the sensor gives no
    /// analog reading or is not linear (linearization other than 00h).
    pub fn convert(&self, raw: u8) -> Option<f64> {
        if self.linearization != 0 {
            return None;
        }
        let x = f64::from(self.raw_value(raw)?);
        let b = f64::from(self.b) * 10f64.powi(i32::from(self.b_exp));
        Some((f64::from(self.m) * x + b) * 10f64.powi(i32::from(self.r_exp)))
    }

    /// The most severe threshold `raw` has reached. A threshold is
    /// reached when the converted reading is at or past it (at or above
    /// an upper one, at or below a lower one); readings and thresholds
    /// are compared as converted values, never as raw bytes.
    pub fn level(&self, raw: u8) -> Level {
        let Some(value) = self.convert(raw) else {
            return Level::Ok;
        };
        let t = &self.thresholds;
        let upper = [
            (t.upper_non_recoverable, Level::NonRecoverable),
            (t.upper_critical, Level::Critical),
            (t.upper_non_critical, Level::NonCritical),
        ];
        let lower = [
            (t.lower_non_recoverable, Level::NonRecoverable),
            (t.lower_critical, Level::Critical),
            (t.lower_non_critical, Level::NonCritical),
        ];
        let mut level = Level::Ok;
        for (threshold, l) in upper {
            if let Some(limit) = threshold.and_then(|r| self.convert(r))
                && value >= limit
            {
                level = level.max(l);
            }
        }
        for (threshold, l) in lower {
            if let Some(limit) = threshold.and_then(|r| self.convert(r))
                && value <= limit
            {
                level = level.max(l);
            }
        }
        level
    }
}

/// Reads a SEL of 16-byte records.
///
/// # Errors
///
/// [`IpmiError::Ragged`] when the length is not a multiple of 16.
pub fn parse_sel(bytes: &[u8]) -> Result<Vec<SelRecord>, IpmiError> {
    if !bytes.len().is_multiple_of(16) {
        return Err(IpmiError::Ragged { len: bytes.len() });
    }
    Ok(bytes.as_chunks::<16>().0.iter().map(sel_record).collect())
}

fn sel_record(r: &[u8; 16]) -> SelRecord {
    let id = u16::from_le_bytes([r[0], r[1]]);
    let kind = r[2];
    let timestamp = u32::from_le_bytes([r[3], r[4], r[5], r[6]]);
    match kind {
        0xC0..=0xDF => SelRecord::OemTimestamped {
            id,
            kind,
            timestamp,
            manufacturer: [r[7], r[8], r[9]],
            data: [r[10], r[11], r[12], r[13], r[14], r[15]],
        },
        0xE0..=0xFF => {
            let mut data = [0; 13];
            data.copy_from_slice(&r[3..16]);
            SelRecord::OemRaw { id, kind, data }
        }
        _ => SelRecord::System(SystemEvent {
            id,
            timestamp,
            generator: u16::from_le_bytes([r[7], r[8]]),
            sensor_type: r[10],
            sensor: r[11],
            event_type: r[12] & 0x7F,
            deasserted: r[12] & 0x80 != 0,
            offset: r[13] & 0x0F,
            data: [r[13], r[14], r[15]],
        }),
    }
}

/// The names ipmitool gives the twelve threshold event offsets.
pub const THRESHOLD_EVENTS: [&str; 12] = [
    "Lower Non-critical going low",
    "Lower Non-critical going high",
    "Lower Critical going low",
    "Lower Critical going high",
    "Lower Non-recoverable going low",
    "Lower Non-recoverable going high",
    "Upper Non-critical going low",
    "Upper Non-critical going high",
    "Upper Critical going low",
    "Upper Critical going high",
    "Upper Non-recoverable going low",
    "Upper Non-recoverable going high",
];

impl SystemEvent {
    /// The BMC wrote this before its clock was set.
    pub fn pre_init(&self) -> bool {
        self.timestamp < 0x2000_0000
    }

    /// What the event says, for the events this build reads: every
    /// threshold event, and of the sensor-specific ones, a power supply's
    /// "Power Supply AC lost" (type 08h, offset 03h) and memory's
    /// "Correctable ECC" and "Uncorrectable ECC" (type 0Ch, offsets 00h
    /// and 01h). `None` for any other.
    pub fn description(&self) -> Option<&'static str> {
        match (self.event_type, self.sensor_type, self.offset) {
            (0x01, _, offset) => THRESHOLD_EVENTS.get(usize::from(offset)).copied(),
            (0x6F, 0x08, 0x03) => Some("Power Supply AC lost"),
            (0x6F, 0x0C, 0x00) => Some("Correctable ECC"),
            (0x6F, 0x0C, 0x01) => Some("Uncorrectable ECC"),
            _ => None,
        }
    }
}
