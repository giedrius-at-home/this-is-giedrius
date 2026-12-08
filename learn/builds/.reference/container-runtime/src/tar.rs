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
    fn new(path: &str, kind: Kind, mode: u32) -> Entry {
        Entry {
            path: path.to_owned(),
            kind,
            mode,
            uid: 0,
            gid: 0,
            mtime: 0,
            link: String::new(),
            data: Vec::new(),
        }
    }

    /// A regular file with this data and no link name. Owner 0, group 0
    /// and time 0, like the three below.
    pub fn file(path: &str, mode: u32, data: &[u8]) -> Entry {
        Entry {
            data: data.to_vec(),
            ..Entry::new(path, Kind::File, mode)
        }
    }

    /// A directory: no data, no link name.
    pub fn dir(path: &str, mode: u32) -> Entry {
        Entry::new(path, Kind::Directory, mode)
    }

    /// A symbolic link at `path` that points to `target`: the link name
    /// is `target`. Mode `0o777`, no data.
    pub fn symlink(path: &str, target: &str) -> Entry {
        Entry {
            link: target.to_owned(),
            ..Entry::new(path, Kind::SymLink, 0o777)
        }
    }

    /// A hard link at `path` to the member `target`: the link name is
    /// `target`. Mode `0o644`, no data.
    pub fn hardlink(path: &str, target: &str) -> Entry {
        Entry {
            link: target.to_owned(),
            ..Entry::new(path, Kind::HardLink, 0o644)
        }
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
    let mut value: u64 = 0;
    let digits = field.iter().skip_while(|byte| **byte == b' ');
    for &byte in digits {
        match byte {
            b' ' | 0 => break,
            b'0'..=b'7' => {
                value = value
                    .checked_mul(8)
                    .and_then(|v| v.checked_add(u64::from(byte - b'0')))
                    .ok_or(TarError::BadNumber)?;
            }
            _ => return Err(TarError::BadNumber),
        }
    }
    Ok(value)
}

/// The checksum of a header block: the sum of its bytes as unsigned
/// numbers, with bytes 148 to 155 counted as spaces whatever they hold.
pub fn checksum(block: &[u8; BLOCK]) -> u32 {
    block
        .iter()
        .enumerate()
        .map(|(at, byte)| {
            if (148..156).contains(&at) {
                u32::from(b' ')
            } else {
                u32::from(*byte)
            }
        })
        .sum()
}

/// The text of a field: up to its first zero byte, or all of it.
fn text(field: &[u8]) -> Result<String, TarError> {
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    String::from_utf8(field[..end].to_vec()).map_err(|_| TarError::NotUtf8)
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
    if block.iter().all(|byte| *byte == 0) {
        return Ok(None);
    }
    if &block[257..262] != b"ustar" {
        return Err(TarError::NotUstar);
    }
    if parse_octal(&block[148..156])? != u64::from(checksum(block)) {
        return Err(TarError::BadChecksum);
    }

    let name = text(&block[0..100])?;
    let prefix = text(&block[345..500])?;
    let path = if prefix.is_empty() {
        name
    } else {
        format!("{prefix}/{name}")
    };
    let small = |field: &[u8]| {
        parse_octal(field).and_then(|n| u32::try_from(n).map_err(|_| TarError::BadNumber))
    };
    let typeflag = block[156];
    let kind = match typeflag {
        b'0' | 0 => Kind::File,
        b'1' => Kind::HardLink,
        b'2' => Kind::SymLink,
        b'5' => Kind::Directory,
        other => Kind::Other(other),
    };
    let size = if (b'1'..=b'6').contains(&typeflag) {
        0
    } else {
        parse_octal(&block[124..136])?
    };
    let entry = Entry {
        path,
        kind,
        mode: small(&block[100..108])?,
        uid: small(&block[108..116])?,
        gid: small(&block[116..124])?,
        mtime: parse_octal(&block[136..148])?,
        link: text(&block[157..257])?,
        data: Vec::new(),
    };
    Ok(Some((entry, size)))
}

/// Write `value` into `field` as octal digits with leading zeros and one
/// zero byte at the end.
fn put_octal(field: &mut [u8], value: u64) -> Result<(), TarError> {
    let digits = field.len() - 1;
    let text = format!("{value:0digits$o}");
    if text.len() > digits {
        return Err(TarError::TooBig(value));
    }
    field[..digits].copy_from_slice(text.as_bytes());
    field[digits] = 0;
    Ok(())
}

/// Where to cut `path` into a prefix and a name, if it needs cutting:
/// at a `/` that leaves at most 155 bytes before it and 1 to 100 after.
fn split_path(path: &str) -> Result<(&str, &str), TarError> {
    if path.len() <= 100 {
        return Ok(("", path));
    }
    path.match_indices('/')
        .map(|(at, _)| (&path[..at], &path[at + 1..]))
        .find(|(prefix, name)| prefix.len() <= 155 && (1..=100).contains(&name.len()))
        .ok_or_else(|| TarError::TooLong(path.to_owned()))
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
    let mut block = [0u8; BLOCK];
    let (prefix, name) = split_path(&entry.path)?;
    if entry.link.len() > 100 {
        return Err(TarError::TooLong(entry.link.clone()));
    }
    let (typeflag, size) = match entry.kind {
        Kind::File => (b'0', entry.data.len() as u64),
        Kind::HardLink => (b'1', 0),
        Kind::SymLink => (b'2', 0),
        Kind::Directory => (b'5', 0),
        Kind::Other(flag) => (flag, entry.data.len() as u64),
    };

    block[..name.len()].copy_from_slice(name.as_bytes());
    put_octal(&mut block[100..108], u64::from(entry.mode))?;
    put_octal(&mut block[108..116], u64::from(entry.uid))?;
    put_octal(&mut block[116..124], u64::from(entry.gid))?;
    put_octal(&mut block[124..136], size)?;
    put_octal(&mut block[136..148], entry.mtime)?;
    block[156] = typeflag;
    block[157..157 + entry.link.len()].copy_from_slice(entry.link.as_bytes());
    block[257..263].copy_from_slice(b"ustar\0");
    block[263..265].copy_from_slice(b"00");
    block[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());

    // Six digits, a zero byte, a space.
    let sum = checksum(&block);
    put_octal(&mut block[148..155], u64::from(sum))?;
    block[155] = b' ';
    Ok(block)
}

/// Read a whole archive into its members, in order.
///
/// Reading stops at the first block of zeros, or where the bytes end on
/// a block boundary (an archive cut off cleanly after a member is
/// accepted). Bytes that end inside a block, or before all the data and
/// padding a header announced, are [`TarError::Truncated`].
pub fn read_archive(bytes: &[u8]) -> Result<Vec<Entry>, TarError> {
    let mut entries = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let block: &[u8; BLOCK] = bytes
            .get(at..at + BLOCK)
            .and_then(|block| block.try_into().ok())
            .ok_or(TarError::Truncated)?;
        at += BLOCK;
        let Some((mut entry, size)) = parse_header(block)? else {
            break;
        };
        let size = usize::try_from(size).map_err(|_| TarError::Truncated)?;
        let padded = size
            .checked_next_multiple_of(BLOCK)
            .ok_or(TarError::Truncated)?;
        let end = at.checked_add(padded).ok_or(TarError::Truncated)?;
        if end > bytes.len() {
            return Err(TarError::Truncated);
        }
        entry.data = bytes[at..at + size].to_vec();
        at = end;
        entries.push(entry);
    }
    Ok(entries)
}

/// Write an archive: for each member its header and, if the header's
/// size is not 0, its data padded with zero bytes to whole blocks; then
/// two blocks of zeros.
pub fn write_archive(entries: &[Entry]) -> Result<Vec<u8>, TarError> {
    let mut bytes = Vec::new();
    for entry in entries {
        bytes.extend_from_slice(&header_block(entry)?);
        if matches!(entry.kind, Kind::File | Kind::Other(_)) {
            bytes.extend_from_slice(&entry.data);
            bytes.resize(bytes.len().next_multiple_of(BLOCK), 0);
        }
    }
    bytes.resize(bytes.len() + 2 * BLOCK, 0);
    Ok(bytes)
}
