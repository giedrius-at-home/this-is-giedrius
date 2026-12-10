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
    todo!()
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
    todo!()
}

/// Walks the table: each structure by its Length, then its string-set to
/// the double null, up to and including the End-of-Table structure.
/// Bytes after End-of-Table are ignored.
///
/// # Errors
///
/// See [`SmbiosError`]; the first problem met, with its offset.
pub fn structures(table: &[u8]) -> Result<Vec<Structure>, SmbiosError> {
    todo!()
}

impl Structure {
    /// The byte at `offset`, if the formatted area holds it.
    pub fn byte(&self, offset: usize) -> Option<u8> {
        todo!()
    }

    /// The little-endian word at `offset`, if the formatted area holds
    /// both its bytes.
    pub fn word(&self, offset: usize) -> Option<u16> {
        todo!()
    }

    pub fn dword(&self, offset: usize) -> Option<u32> {
        todo!()
    }

    /// The string the string number at `offset` names: `None` when the
    /// field is absent, holds 0, or names a string the set does not have.
    pub fn string(&self, offset: usize) -> Option<&str> {
        todo!()
    }
}

/// Type 0's fields.
pub fn firmware(s: &Structure) -> Firmware {
    todo!()
}

/// Type 1's fields.
pub fn system(s: &Structure) -> System {
    todo!()
}

/// Type 4's fields.
pub fn processor(s: &Structure) -> Processor {
    todo!()
}

/// Type 17's fields.
pub fn memory_device(s: &Structure) -> MemoryDevice {
    todo!()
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
    todo!()
}
