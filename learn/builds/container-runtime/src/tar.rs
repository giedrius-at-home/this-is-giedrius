//! Milestone 3: a tar archive, read and written by hand.
//!
//! A container image is a stack of layers, and each layer is a tar
//! archive. The format here is **ustar**, the one POSIX.1-1988 fixed: a
//! row of 512-byte blocks. Each member is one header block followed by
//! its data, padded with zero bytes to a whole number of blocks. Two
//! blocks of zeros end the archive.
//!
//! # The header block
//!
//! ```text
//! offset  length  field
//!      0     100  name
//!    100       8  mode       octal
//!    108       8  uid        octal
//!    116       8  gid        octal
//!    124      12  size       octal: the bytes of data that follow
//!    136      12  mtime      octal: seconds since 1970
//!    148       8  chksum     octal
//!    156       1  typeflag
//!    157     100  linkname
//!    257       6  magic      "ustar" and a zero byte
//!    263       2  version    "00"
//!    265      32  uname
//!    297      32  gname
//!    329       8  devmajor
//!    337       8  devminor
//!    345     155  prefix
//!    500      12  (unused)
//! ```
//!
//! A text field (name, linkname, prefix) ends at its first zero byte, or
//! fills the field with no zero byte at all. When the prefix is not
//! empty, the member's path is the prefix, a `/`, and the name.
//!
//! A number is ASCII octal digits, ended by a space or a zero byte. This
//! writer fills the field with leading zeros and ends it with one zero
//! byte: a mode of `0o644` is `0000644\0`.
//!
//! The checksum is the sum of all 512 bytes of the header, each taken as
//! an unsigned number, with the eight bytes of the checksum field itself
//! counted as spaces. It is written as six octal digits, a zero byte and
//! a space.

/// The size of every block of an archive.
pub const BLOCK: usize = 512;

/// Why an archive could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TarError {
    /// The bytes end in the middle of a block, or before the data a
    /// header announced (with its padding).
    Truncated,
    /// A header whose magic is not `ustar`.
    NotUstar,
    /// A header whose stored checksum is not the one its bytes give.
    BadChecksum,
    /// A number field that is not octal.
    BadNumber,
    /// A path or link name that is not UTF-8. (Linux allows any bytes;
    /// this reader does not.)
    NotUtf8,
    /// A path that cannot be stored in a header: too long, or with no
    /// `/` in a place that lets it be split. Holds the path.
    TooLong(String),
    /// A number too large for its field. Holds the number.
    TooBig(u64),
}

/// What kind of thing a member is, from its `typeflag`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `'0'`, or a zero byte as older archives have it: a regular file.
    File,
    /// `'1'`: another name for a member stored earlier; `link` is that
    /// member's path.
    HardLink,
    /// `'2'`: a symbolic link; `link` is its target.
    SymLink,
    /// `'5'`: a directory.
    Directory,
    /// Anything else, with the byte: devices and FIFOs (`'3'`, `'4'`,
    /// `'6'`), the extended headers of the pax format (`'x'`, `'g'`),
    /// GNU's long names (`'L'`, `'K'`).
    Other(u8),
}

/// One member of an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The path exactly as stored: prefix and name joined. A reader of
    /// layers cleans it up later (see `layer::clean_path`).
    pub path: String,
    pub kind: Kind,
    /// The permission bits, and set-user-ID and its neighbours above
    /// them: at most `0o7777`.
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    /// Seconds since 1970.
    pub mtime: u64,
    /// The link name; empty unless the member is a link.
    pub link: String,
    /// The member's data; empty unless it is a file (or an
    /// [`Kind::Other`] that carries data).
    pub data: Vec<u8>,
}

impl Entry {
    /// A regular file with this data and no link name. Owner 0, group 0
    /// and time 0, like the three below.
    pub fn file(path: &str, mode: u32, data: &[u8]) -> Entry {
        todo!("milestone 3: an entry for a file")
    }

    /// A directory: no data, no link name.
    pub fn dir(path: &str, mode: u32) -> Entry {
        todo!("milestone 3: an entry for a directory")
    }

    /// A symbolic link at `path` that points to `target`: the link name
    /// is `target`. Mode `0o777`, no data.
    pub fn symlink(path: &str, target: &str) -> Entry {
        todo!("milestone 3: an entry for a symbolic link")
    }

    /// A hard link at `path` to the member `target`: the link name is
    /// `target`. Mode `0o644`, no data.
    pub fn hardlink(path: &str, target: &str) -> Entry {
        todo!("milestone 3: an entry for a hard link")
    }
}

/// Read a number field.
///
/// Leading spaces are skipped. Then come octal digits, up to the first
/// space or zero byte or the end of the field; what follows that is not
/// looked at. No digit at all is 0 (some archives leave a field empty).
/// Any other byte among the digits, and a number that does not fit in a
/// `u64`, is [`TarError::BadNumber`]. That refuses GNU's binary sizes,
/// whose first byte has its top bit set.
pub fn parse_octal(field: &[u8]) -> Result<u64, TarError> {
    todo!("milestone 3: read an octal field")
}

/// The checksum of a header block: the sum of its bytes as unsigned
/// numbers, with bytes 148 to 155 counted as spaces whatever they hold.
pub fn checksum(block: &[u8; BLOCK]) -> u32 {
    todo!("milestone 3: sum the bytes of a header")
}

/// Read one header block.
///
/// A block of 512 zero bytes is the end of the archive: `Ok(None)`.
/// Otherwise the answer is the member, with its `data` still empty, and
/// the number of bytes of data that follow the header.
///
/// The checks, in this order: the magic (the five bytes at 257 must be
/// `ustar`; what follows them differs between POSIX and GNU archives and
/// is not checked), then the checksum, then the numbers.
///
/// Data follows a header unless its typeflag is `'1'` to `'6'`: links,
/// devices, directories and FIFOs have none, whatever their size field
/// says, and the answer's count is 0 for them.
pub fn parse_header(block: &[u8; BLOCK]) -> Result<Option<(Entry, u64)>, TarError> {
    todo!("milestone 3: read a header block")
}

/// The header block of `entry`.
///
/// The size field is the length of `entry.data` for a [`Kind::File`] and
/// a [`Kind::Other`], and 0 for the rest. The magic is `ustar` and a
/// zero byte, the version `00`; the user and group names and the device
/// numbers stay zero bytes.
///
/// A path of at most 100 bytes goes into the name. A longer one is cut
/// at a `/`: what is before it goes into the prefix (at most 155 bytes),
/// what is after it into the name (1 to 100 bytes); the `/` itself is
/// not stored. If no `/` allows that, the answer is [`TarError::TooLong`]
/// with the path, as it is for a link name over 100 bytes. A number that
/// does not fit its field is [`TarError::TooBig`].
pub fn header_block(entry: &Entry) -> Result<[u8; BLOCK], TarError> {
    todo!("milestone 3: build a header block")
}

/// Read a whole archive into its members, in order.
///
/// Reading stops at the first block of zeros, or where the bytes end on
/// a block boundary (an archive cut off cleanly after a member is
/// accepted). Bytes that end inside a block, or before all the data and
/// padding a header announced, are [`TarError::Truncated`].
pub fn read_archive(bytes: &[u8]) -> Result<Vec<Entry>, TarError> {
    todo!("milestone 3: read an archive")
}

/// Write an archive: for each member its header and, if the header's
/// size is not 0, its data padded with zero bytes to whole blocks; then
/// two blocks of zeros.
pub fn write_archive(entries: &[Entry]) -> Result<Vec<u8>, TarError> {
    todo!("milestone 3: write an archive")
}
