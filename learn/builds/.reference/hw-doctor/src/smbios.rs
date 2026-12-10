//! Milestone 1: SMBIOS, the tables a machine describes itself in.
//!
//! The firmware leaves two things for the operating system (DMTF's
//! DSP0134 3.10.0; Linux shows them as
//! `/sys/firmware/dmi/tables/smbios_entry_point` and `.../DMI`):
//!
//! **The entry point** (5.2.2, Table 2, the 64-bit one): 18h bytes.
//!
//! ```text
//! offset  size  field
//!    00h     5  anchor "_SM3_" (5F 53 4D 33 5F)
//!    05h     1  checksum: all Entry Point Length bytes sum to 00h
//!    06h     1  Entry Point Length, currently 18h
//!    07h     1  SMBIOS major version
//!    08h     1  SMBIOS minor version
//!    09h     1  docrev
//!    0Ah     1  entry point revision (01h: the SMBIOS 3.0 layout)
//!    0Bh     1  reserved
//!    0Ch     4  structure table maximum size, in bytes
//!    10h     8  structure table address
//! ```
//!
//! Multi-byte numbers in SMBIOS are little-endian. The checksum covers
//! *Entry Point Length* bytes, whatever that length is: "Values in the
//! EPS are summed starting at offset 00h, for Entry Point Length bytes."
//!
//! **The structure table**: structures "fully packed together". Each has
//! a 4-byte header (6.1.2, Table 3): Type (byte), Length (byte, "the
//! length of the formatted area of the structure, starting at the Type
//! field"; the strings are not counted) and Handle (word). After the
//! formatted area comes its string-set: strings, each ending in 00h, and
//! one more 00h after the last; a structure with no strings ends in two
//! 00h. "Each structure shall be terminated by a double-null (0000h)."
//! A string field holds a string *number*: 1 is the first string of the
//! set, and 0 means no string (6.1.3). The table ends with type 127,
//! End-of-Table.
//!
//! The types this decodes, with the fields read (offsets from the start
//! of the structure):
//!
//! - **0, Platform Firmware Information** (Table 6; "BIOS Information"
//!   in older versions): 04h Vendor (string), 05h Firmware Version
//!   (string), 08h Firmware Release Date (string), 14h and 15h the major
//!   and minor release (bytes, from version 2.4; FFh when unused).
//! - **1, System Information** (Table 10): 04h Manufacturer, 05h Product
//!   Name, 06h Version, 07h Serial Number (strings), 08h UUID (16 bytes),
//!   19h SKU Number and 1Ah Family (strings, from 2.4).
//! - **4, Processor Information** (Table 21): 04h Socket Designation
//!   (string), 07h Processor Manufacturer (string), 10h Processor
//!   Version (string), 14h Max Speed in MHz (word), 16h Current Speed
//!   (word), 18h Status (byte: bit 6 socket populated), 23h Core Count
//!   and 25h Thread Count (bytes, from 2.5), 2Ah Core Count 2 and 2Eh
//!   Thread Count 2 (words, from 3.0): when the byte is FFh the count is
//!   256 or more and the word holds it.
//! - **17, Memory Device** (Table 75): 08h Total Width and 0Ah Data Width
//!   (words, bits; FFFFh unknown), 0Ch Size (word, below), 10h Device
//!   Locator ("the physically-labeled socket or board position"), 11h
//!   Bank Locator, 17h Manufacturer, 18h Serial Number, 1Ah Part Number
//!   (strings), 15h Speed in MT/s (word), 1Ch Extended Size (dword).
//!
//! **Size** (0Ch): 0 means no device in the socket and FFFFh unknown.
//! Otherwise bit 15 gives the unit, 0 megabytes and 1 kilobytes, and
//! bits 14:0 the amount: 8100h is 256 KiB and 0100h 256 MiB. 7FFFh means
//! the size is 32 GiB − 1 MiB or more, and is in **Extended Size**
//! (7.18.5): "Bits 30:0 represent the size of the memory device in
//! megabytes"; bit 31 is reserved.
//!
//! A field the structure is too short to hold (an older version's
//! structure) is absent: `None`, never an error. Bytes that break the
//! rules above are a [`SmbiosError`], never a panic.

use std::fmt;

/// The anchor of the 64-bit entry point.
pub const ANCHOR: [u8; 5] = *b"_SM3_";
/// The structure type that ends the table.
pub const END_OF_TABLE: u8 = 127;

/// What is wrong with the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SmbiosError {
    /// Fewer bytes than the entry point needs (`needed`), or no anchor
    /// found where one was searched for.
    NoEntryPoint,
    /// The entry point's bytes do not sum to zero; `sum` is what they
    /// summed to.
    BadChecksum { sum: u8 },
    /// The Entry Point Length is under 18h, or longer than the bytes.
    BadEntryLength(u8),
    /// The table is longer than the entry point's maximum size.
    TableTooLong { max: u32, len: usize },
    /// A structure at `offset` says it is shorter than its own header
    /// (Length under 4) or runs past the end of the table.
    BadLength { offset: usize },
    /// The string-set of the structure at `offset` is not ended by a
    /// double null before the table ends.
    Unterminated { offset: usize },
    /// A string is not UTF-8 (the specification asks for UTF-8).
    NotUtf8 { offset: usize },
    /// The table ends without a type 127 structure.
    NoEndOfTable,
}

impl fmt::Display for SmbiosError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for SmbiosError {}

/// The fields of the 64-bit entry point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryPoint {
    pub length: u8,
    pub major: u8,
    pub minor: u8,
    pub docrev: u8,
    pub revision: u8,
    pub table_max_size: u32,
    pub table_address: u64,
}

/// One structure of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Structure {
    pub kind: u8,
    pub handle: u16,
    /// The formatted area, header included: byte `n` of it is the field at
    /// offset `n` of the specification's tables.
    pub formatted: Vec<u8>,
    /// The string-set, in order: string number 1 is `strings[0]`.
    pub strings: Vec<String>,
    /// Where the structure starts in the table.
    pub offset: usize,
}

/// A memory device's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemorySize {
    /// Size 0: the socket is empty.
    NotInstalled,
    /// Size FFFFh.
    Unknown,
    Bytes(u64),
}

/// Type 0.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Firmware {
    pub vendor: Option<String>,
    pub version: Option<String>,
    pub release_date: Option<String>,
    /// Major and minor release, when the structure has them and they are
    /// not FFh.
    pub release: Option<(u8, u8)>,
}

/// Type 1.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct System {
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub version: Option<String>,
    pub serial: Option<String>,
    pub uuid: Option<[u8; 16]>,
    pub sku: Option<String>,
    pub family: Option<String>,
}

/// Type 4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Processor {
    pub socket: Option<String>,
    pub manufacturer: Option<String>,
    pub version: Option<String>,
    /// MHz; 0 when unknown.
    pub max_speed_mhz: u16,
    pub current_speed_mhz: u16,
    pub populated: bool,
    /// Cores and threads of the socket, from the byte or, when the byte
    /// is FFh, the word; `None` when the structure is too short.
    pub cores: Option<u16>,
    pub threads: Option<u16>,
}

/// Type 17.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryDevice {
    pub handle: u16,
    pub device_locator: Option<String>,
    pub bank_locator: Option<String>,
    /// Bits; `None` when FFFFh (unknown).
    pub total_width: Option<u16>,
    pub data_width: Option<u16>,
    pub size: MemorySize,
    /// MT/s; `None` when 0 (unknown) or absent. A Speed of FFFFh means
    /// 65 535 MT/s or more, in the Extended Speed at 54h (bits 30:0;
    /// clause 7.18.14).
    pub speed_mts: Option<u32>,
    pub manufacturer: Option<String>,
    pub serial: Option<String>,
    pub part_number: Option<String>,
}

/// What a machine's tables say about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inventory {
    pub entry: EntryPoint,
    pub firmware: Option<Firmware>,
    pub system: Option<System>,
    pub processors: Vec<Processor>,
    pub memory: Vec<MemoryDevice>,
}

/// Reads the entry point at the start of `bytes` (the whole of
/// `smbios_entry_point`, or more).
///
/// # Errors
///
/// [`SmbiosError::NoEntryPoint`] without the anchor or with fewer than
/// 18h bytes; `BadEntryLength` when its length is under 18h or past the
/// bytes; `BadChecksum` when the bytes of its length do not sum to zero.
pub fn parse_entry_point(bytes: &[u8]) -> Result<EntryPoint, SmbiosError> {
    if bytes.len() < 0x18 || bytes[..5] != ANCHOR {
        return Err(SmbiosError::NoEntryPoint);
    }
    let length = bytes[6];
    if length < 0x18 || usize::from(length) > bytes.len() {
        return Err(SmbiosError::BadEntryLength(length));
    }
    let sum = bytes[..usize::from(length)]
        .iter()
        .fold(0u8, |s, b| s.wrapping_add(*b));
    if sum != 0 {
        return Err(SmbiosError::BadChecksum { sum });
    }
    Ok(EntryPoint {
        length,
        major: bytes[7],
        minor: bytes[8],
        docrev: bytes[9],
        revision: bytes[0x0A],
        table_max_size: u32::from_le_bytes(take(&bytes[0x0C..0x10])),
        table_address: u64::from_le_bytes(take(&bytes[0x10..0x18])),
    })
}

/// Finds the entry point in a region of memory, as firmware without UEFI
/// leaves it (in F0000h to FFFFFh, "on paragraph (16-byte) boundaries":
/// DSP0134 3.10.0 clause 5.2.2). Looks at every 16-byte boundary for the
/// anchor, and takes the first whose entry point is valid; an anchor
/// whose checksum fails is passed over. Returns its offset in `region`.
///
/// # Errors
///
/// [`SmbiosError::NoEntryPoint`] when no valid one is there.
pub fn find_entry_point(region: &[u8]) -> Result<(usize, EntryPoint), SmbiosError> {
    (0..region.len())
        .step_by(16)
        .filter(|&at| region[at..].starts_with(&ANCHOR))
        .find_map(|at| parse_entry_point(&region[at..]).ok().map(|e| (at, e)))
        .ok_or(SmbiosError::NoEntryPoint)
}

/// Walks the table: each structure by its Length, then its string-set to
/// the double null, up to and including the End-of-Table structure.
/// Bytes after End-of-Table are ignored.
///
/// # Errors
///
/// See [`SmbiosError`]; the first problem met, with its offset.
pub fn structures(table: &[u8]) -> Result<Vec<Structure>, SmbiosError> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < table.len() {
        let rest = &table[at..];
        if rest.len() < 4 {
            return Err(SmbiosError::BadLength { offset: at });
        }
        let length = usize::from(rest[1]);
        if length < 4 || length > rest.len() {
            return Err(SmbiosError::BadLength { offset: at });
        }
        let formatted = rest[..length].to_vec();
        // The string-set ends at the first 00 00 at or after the end of
        // the formatted area.
        let set = &rest[length..];
        let end = set
            .windows(2)
            .position(|w| w == [0, 0])
            .ok_or(SmbiosError::Unterminated { offset: at })?;
        let mut strings = Vec::new();
        if end > 0 {
            for piece in set[..end].split(|b| *b == 0) {
                let s =
                    std::str::from_utf8(piece).map_err(|_| SmbiosError::NotUtf8 { offset: at })?;
                strings.push(s.to_owned());
            }
        }
        let kind = rest[0];
        out.push(Structure {
            kind,
            handle: u16::from_le_bytes([rest[2], rest[3]]),
            formatted,
            strings,
            offset: at,
        });
        at += length + end + 2;
        if kind == END_OF_TABLE {
            return Ok(out);
        }
    }
    Err(SmbiosError::NoEndOfTable)
}

impl Structure {
    /// The byte at `offset`, if the formatted area holds it.
    pub fn byte(&self, offset: usize) -> Option<u8> {
        self.formatted.get(offset).copied()
    }

    /// The little-endian word at `offset`, if the formatted area holds
    /// both its bytes.
    pub fn word(&self, offset: usize) -> Option<u16> {
        self.formatted
            .get(offset..offset + 2)
            .map(|b| u16::from_le_bytes(take(b)))
    }

    pub fn dword(&self, offset: usize) -> Option<u32> {
        self.formatted
            .get(offset..offset + 4)
            .map(|b| u32::from_le_bytes(take(b)))
    }

    /// The string the string number at `offset` names: `None` when the
    /// field is absent, holds 0, or names a string the set does not have.
    pub fn string(&self, offset: usize) -> Option<&str> {
        let number = usize::from(self.byte(offset)?);
        if number == 0 {
            return None;
        }
        self.strings.get(number - 1).map(String::as_str)
    }
}

/// Type 0's fields.
pub fn firmware(s: &Structure) -> Firmware {
    let release = match (s.byte(0x14), s.byte(0x15)) {
        (Some(0xFF), Some(0xFF)) | (None, _) | (_, None) => None,
        (Some(major), Some(minor)) => Some((major, minor)),
    };
    Firmware {
        vendor: owned(s.string(0x04)),
        version: owned(s.string(0x05)),
        release_date: owned(s.string(0x08)),
        release,
    }
}

/// Type 1's fields.
pub fn system(s: &Structure) -> System {
    System {
        manufacturer: owned(s.string(0x04)),
        product: owned(s.string(0x05)),
        version: owned(s.string(0x06)),
        serial: owned(s.string(0x07)),
        uuid: s.formatted.get(0x08..0x18).map(take),
        sku: owned(s.string(0x19)),
        family: owned(s.string(0x1A)),
    }
}

/// Type 4's fields.
pub fn processor(s: &Structure) -> Processor {
    let count = |byte: usize, word: usize| match s.byte(byte)? {
        0xFF => s.word(word),
        n => Some(u16::from(n)),
    };
    Processor {
        socket: owned(s.string(0x04)),
        manufacturer: owned(s.string(0x07)),
        version: owned(s.string(0x10)),
        max_speed_mhz: s.word(0x14).unwrap_or(0),
        current_speed_mhz: s.word(0x16).unwrap_or(0),
        populated: s.byte(0x18).is_some_and(|b| b & 0x40 != 0),
        cores: count(0x23, 0x2A),
        threads: count(0x25, 0x2E),
    }
}

/// Type 17's fields.
pub fn memory_device(s: &Structure) -> MemoryDevice {
    let width = |offset| s.word(offset).filter(|w| *w != 0xFFFF);
    let size = match s.word(0x0C) {
        None | Some(0xFFFF) => MemorySize::Unknown,
        Some(0) => MemorySize::NotInstalled,
        Some(0x7FFF) => match s.dword(0x1C) {
            Some(ext) => MemorySize::Bytes(u64::from(ext & 0x7FFF_FFFF) << 20),
            None => MemorySize::Unknown,
        },
        Some(n) if n & 0x8000 != 0 => MemorySize::Bytes(u64::from(n & 0x7FFF) << 10),
        Some(n) => MemorySize::Bytes(u64::from(n) << 20),
    };
    MemoryDevice {
        handle: s.handle,
        device_locator: owned(s.string(0x10)),
        bank_locator: owned(s.string(0x11)),
        total_width: width(0x08),
        data_width: width(0x0A),
        size,
        speed_mts: match s.word(0x15) {
            None | Some(0) => None,
            Some(0xFFFF) => s
                .dword(0x54)
                .map(|ext| ext & 0x7FFF_FFFF)
                .filter(|n| *n != 0),
            Some(n) => Some(u32::from(n)),
        },
        manufacturer: owned(s.string(0x17)),
        serial: owned(s.string(0x18)),
        part_number: owned(s.string(0x1A)),
    }
}

/// Decodes an entry point and its table into an inventory: the first
/// type 0 and type 1, every type 4 and every type 17, in table order.
///
/// # Errors
///
/// Any error of [`parse_entry_point`] or [`structures`], and
/// [`SmbiosError::TableTooLong`] when `table` is longer than the entry
/// point's maximum size.
pub fn decode(entry_point: &[u8], table: &[u8]) -> Result<Inventory, SmbiosError> {
    let entry = parse_entry_point(entry_point)?;
    if table.len() > entry.table_max_size as usize {
        return Err(SmbiosError::TableTooLong {
            max: entry.table_max_size,
            len: table.len(),
        });
    }
    let all = structures(table)?;
    Ok(Inventory {
        entry,
        firmware: all.iter().find(|s| s.kind == 0).map(firmware),
        system: all.iter().find(|s| s.kind == 1).map(system),
        processors: all.iter().filter(|s| s.kind == 4).map(processor).collect(),
        memory: all
            .iter()
            .filter(|s| s.kind == 17)
            .map(memory_device)
            .collect(),
    })
}

// The reference's own helpers.

fn owned(s: Option<&str>) -> Option<String> {
    s.map(str::to_owned)
}

/// The first N bytes of a slice as an array (callers pass exactly N).
fn take<const N: usize>(bytes: &[u8]) -> [u8; N] {
    let mut out = [0; N];
    out.copy_from_slice(&bytes[..N]);
    out
}
