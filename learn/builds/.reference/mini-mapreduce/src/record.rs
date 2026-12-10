//! Milestone 1: a record, and how one is written as bytes.
//!
//! Everything this map-reduce moves is a [`Record`]: a key and a value,
//! both plain bytes. A record is written as its key and its value, each
//! after its length:
//!
//! ```text
//! key length   u32, big-endian
//! key          that many bytes
//! value length u32, big-endian
//! value        that many bytes
//! ```
//!
//! So `Record::new("ab", "xyz")` is the 13 bytes
//! `00 00 00 02 61 62 00 00 00 03 78 79 7a`. The same layout is used
//! everywhere: in the shuffle's data files, in its spill files, and
//! inside the messages of [`crate::wire`]. Big-endian is the byte order of
//! the network and of the index files Spark writes (Java writes its longs
//! big-endian).

use std::fmt;
use std::io::{self, ErrorKind, Read, Write};

/// The largest frame of [`crate::wire`], and the largest key or value of
/// a record, in bytes: 16 MiB.
///
/// A length read from a stream is checked against this before anything
/// is allocated for it, so four bad bytes cannot ask for 4 GiB.
pub const MAX_FRAME: usize = 16 << 20;

/// A key and a value.
///
/// Records order by key and then by value, byte by byte, the way
/// [`slice::cmp`] orders them: `b"Z" < b"a"`, and `b"ab" < b"abc"`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Record {
    pub key: Vec<u8>,
    pub value: Vec<u8>,
}

impl Record {
    /// A record of this key and value: `Record::new("cat", "1")`.
    pub fn new(key: impl Into<Vec<u8>>, value: impl Into<Vec<u8>>) -> Record {
        Record {
            key: key.into(),
            value: value.into(),
        }
    }

    /// The number of bytes the record takes when it is written: 8 for the
    /// two lengths, and the key and the value. This is also its size
    /// wherever a budget of memory is counted.
    pub fn size(&self) -> u64 {
        8 + self.key.len() as u64 + self.value.len() as u64
    }
}

/// What can go wrong when a record or a message is written or read.
#[derive(Debug)]
pub enum WireError {
    /// The stream ended cleanly before the first byte of a message: the
    /// other side closed the connection.
    Closed,
    /// The stream ended in the middle of a record or a message.
    Truncated,
    /// A length of `len` bytes, more than `max` allows. Nothing was
    /// written, and nothing was read past the length.
    Oversized { len: u64, max: u64 },
    /// The bytes are not a valid message: the reason says which part.
    Malformed(String),
    /// The stream itself failed (a reset connection, a deadline, a full
    /// disk).
    Io(io::Error),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::Closed => write!(f, "the connection was closed"),
            WireError::Truncated => write!(f, "the stream ended in the middle of a record"),
            WireError::Oversized { len, max } => {
                write!(f, "a length of {len} bytes is over the limit of {max}")
            }
            WireError::Malformed(why) => write!(f, "malformed: {why}"),
            WireError::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for WireError {}

impl From<io::Error> for WireError {
    fn from(error: io::Error) -> WireError {
        if error.kind() == ErrorKind::UnexpectedEof {
            WireError::Truncated
        } else {
            WireError::Io(error)
        }
    }
}

/// Writes `record` to `out` in the layout of this module.
///
/// # Errors
///
/// [`WireError::Oversized`] when the key or the value is longer than
/// [`MAX_FRAME`], before anything is written; [`WireError::Io`] when
/// `out` fails.
pub fn write_record<W: Write + ?Sized>(out: &mut W, record: &Record) -> Result<(), WireError> {
    for field in [&record.key, &record.value] {
        if field.len() > MAX_FRAME {
            return Err(WireError::Oversized {
                len: field.len() as u64,
                max: MAX_FRAME as u64,
            });
        }
    }
    let mut bytes = Vec::with_capacity(record.size() as usize);
    for field in [&record.key, &record.value] {
        bytes.extend_from_slice(&(field.len() as u32).to_be_bytes());
        bytes.extend_from_slice(field);
    }
    out.write_all(&bytes)?;
    Ok(())
}

/// Reads the next record from `input`.
///
/// Answers `Ok(None)` when the stream ends cleanly before the first byte
/// of a record, which is how a file of records ends.
///
/// # Errors
///
/// [`WireError::Truncated`] when the stream ends inside a record,
/// [`WireError::Oversized`] when a length is over [`MAX_FRAME`] (checked
/// before the field is read), and [`WireError::Io`] when `input` fails.
pub fn read_record<R: Read + ?Sized>(input: &mut R) -> Result<Option<Record>, WireError> {
    let mut length = [0; 4];
    if !read_or_end(input, &mut length)? {
        return Ok(None);
    }
    let key = read_field(input, length)?;
    input.read_exact(&mut length)?;
    let value = read_field(input, length)?;
    Ok(Some(Record { key, value }))
}

/// Fills `buf`, or answers `false` when the stream ends before its first
/// byte. An end after the first byte is [`WireError::Truncated`].
pub(crate) fn read_or_end<R: Read + ?Sized>(
    input: &mut R,
    buf: &mut [u8],
) -> Result<bool, WireError> {
    let mut filled = 0;
    while filled < buf.len() {
        match input.read(&mut buf[filled..]) {
            Ok(0) if filled == 0 => return Ok(false),
            Ok(0) => return Err(WireError::Truncated),
            Ok(n) => filled += n,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(true)
}

/// Reads a field whose length has just been read.
fn read_field<R: Read + ?Sized>(input: &mut R, length: [u8; 4]) -> Result<Vec<u8>, WireError> {
    let len = u32::from_be_bytes(length) as usize;
    if len > MAX_FRAME {
        return Err(WireError::Oversized {
            len: len as u64,
            max: MAX_FRAME as u64,
        });
    }
    let mut field = vec![0; len];
    input.read_exact(&mut field)?;
    Ok(field)
}
