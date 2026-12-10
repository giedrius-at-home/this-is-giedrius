//! Milestone 1: the wire. Every message between machines is a frame of
//! bytes, made by [`encode`] and read by [`decode`].
//!
//! # A frame
//!
//! ```text
//! offset  size  field
//!      0     4  length: the bytes after the first 8, big-endian
//!      4     4  CRC-32 (crate::crc) of those bytes, big-endian
//!      8     1  kind: which message, the number in Msg's list below
//!      9     …  the message's fields, in the order the list gives
//! ```
//!
//! Every integer is big-endian, at its full width, with no padding:
//! `u8`, `u16`, `u32`, `u64`. Composite fields are:
//!
//! - **str**: a `u16` length, then that many bytes of UTF-8;
//! - **bytes**: a `u32` length, then the bytes;
//! - **list of T**: a `u32` count, then each T;
//! - **spec** (a [`LayoutSpec`]): `stripe_size` `u64`, `count` `u16`, then
//!   the redundancy as one byte, `0` none, `1` mirror, `2` erasure; after
//!   a `2`, `k` `u8` and `m` `u8`;
//! - **layout** (a [`Layout`]): its spec, then its targets as a `u16`
//!   count and a `u16` each;
//! - **attr** (an [`Attr`]): `inode` `u64`, kind `u8` (`1` file, `2`
//!   directory), `size` `u64`, then `0`, or `1` followed by a layout;
//! - **error** (an [`FsError`]): one byte, [`FsError::code`].
//!
//! # Decoding
//!
//! [`decode`] takes bytes from the network, which may be anything. It
//! checks, in this order, and answers the first failure with its
//! [`DecodeError`]: at least 8 bytes ([`DecodeError::Short`]); the length
//! at most [`MAX_BODY`] ([`DecodeError::TooLarge`]); the length equal to
//! the bytes that follow the first 8 ([`DecodeError::Length`]); the CRC
//! ([`DecodeError::Checksum`]); then the body: a known kind, every field
//! within the body ([`DecodeError::Truncated`]), every enumerated byte one
//! of its listed values and every str valid UTF-8, and no byte left over
//! ([`DecodeError::Trailing`]). It never panics, and it never allocates
//! more than the frame could hold: a count of four billion names in a
//! frame of 20 bytes is [`DecodeError::Truncated`], not an out-of-memory.
//!
//! Given, marked GIVEN: `Out` and `In`, a body being written and being
//! read, field by field, with every refusal of a field (a field past the
//! end, a count larger than the bytes left, an enumerated byte out of its
//! values, a str that is not UTF-8). Yours: the frame around the body,
//! the checks of [`decode`] in their order, and the fields of each
//! message.

use std::fmt;

use crate::crc::crc32;
use crate::layout::{Layout, LayoutSpec, Redundancy};
use crate::namespace::{Attr, Kind};

/// The bytes before the body: the length and the CRC.
pub const HEADER_LEN: usize = 8;

/// The largest body a frame may declare: 64 MiB.
pub const MAX_BODY: u32 = 64 << 20;

/// What can go wrong with a request, as the servers answer it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FsError {
    /// No such file or directory (code 1).
    NotFound,
    /// The name is taken (code 2).
    Exists,
    /// A path goes through a file, or a directory was wanted (code 3).
    NotDir,
    /// A directory where a file was wanted (code 4).
    IsDir,
    /// A directory that still has entries (code 5).
    NotEmpty,
    /// A request that makes no sense: a malformed path, a layout no
    /// cluster can hold, a directory renamed under itself, a file used
    /// before it was opened (code 6).
    Invalid,
    /// Too many of the targets a request needs are down (code 7).
    Unavailable,
    /// A block failed its CRC (code 8).
    Corrupt,
    /// A write to an erasure-coded file that does not start on a row of
    /// the code (code 9).
    Misaligned,
}

impl FsError {
    /// Every error, in the order of its code.
    pub const ALL: [FsError; 9] = [
        FsError::NotFound,
        FsError::Exists,
        FsError::NotDir,
        FsError::IsDir,
        FsError::NotEmpty,
        FsError::Invalid,
        FsError::Unavailable,
        FsError::Corrupt,
        FsError::Misaligned,
    ];

    /// The error's byte on the wire, 1 to 9.
    pub fn code(self) -> u8 {
        match self {
            FsError::NotFound => 1,
            FsError::Exists => 2,
            FsError::NotDir => 3,
            FsError::IsDir => 4,
            FsError::NotEmpty => 5,
            FsError::Invalid => 6,
            FsError::Unavailable => 7,
            FsError::Corrupt => 8,
            FsError::Misaligned => 9,
        }
    }

    /// The error of a byte, if it is one.
    pub fn from_code(code: u8) -> Option<FsError> {
        FsError::ALL.iter().copied().find(|e| e.code() == code)
    }
}

impl fmt::Display for FsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            FsError::NotFound => "no such file or directory",
            FsError::Exists => "the name is taken",
            FsError::NotDir => "not a directory",
            FsError::IsDir => "is a directory",
            FsError::NotEmpty => "the directory is not empty",
            FsError::Invalid => "invalid request",
            FsError::Unavailable => "too many targets are down",
            FsError::Corrupt => "a block failed its checksum",
            FsError::Misaligned => "an erasure-coded write must start on a row",
        };
        f.write_str(text)
    }
}

impl std::error::Error for FsError {}

/// Every message of the protocol. The number before each is its kind byte;
/// the fields after it are encoded in that order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    // Requests to the metadata server.
    /// 1, str. Answered by `Attr`.
    Mkdir { path: String },
    /// 2, str, spec. Answered by `Attr`, whose layout the server chose.
    Create { path: String, spec: LayoutSpec },
    /// 3, str. Answered by `Attr`: `stat` and `open` both.
    Lookup { path: String },
    /// 4, str. Answered by `Names`.
    Readdir { path: String },
    /// 5, str, str. Answered by `Ok`.
    Rename { from: String, to: String },
    /// 6, str. Answered by `Ok`.
    Unlink { path: String },
    /// 7, `u64`, `u64`. The size a client learnt, sent at close. Answered
    /// by `Ok`.
    SetSize { inode: u64, size: u64 },
    /// 8, `u16`. Every file with an object on the target. Answered by
    /// `Files`.
    FilesOn { target: u16 },

    // Requests to a storage server.
    /// 9, `u64`, `u16`, `u64`, bytes. Writes `data` into the object at
    /// `offset`. Answered by `Ok` once it is durable.
    Write {
        inode: u64,
        object: u16,
        offset: u64,
        data: Vec<u8>,
    },
    /// 10, `u64`, `u16`, `u64`, `u32`. Answered by `Data` of exactly
    /// `len` bytes.
    Read {
        inode: u64,
        object: u16,
        offset: u64,
        len: u32,
    },
    /// 11, `u64`, `u16`. Answered by `Size`: the glimpse.
    ObjectSize { inode: u64, object: u16 },

    // Replies.
    /// 12.
    Ok,
    /// 13, attr.
    Attr(Attr),
    /// 14, list of str.
    Names(Vec<String>),
    /// 15, bytes.
    Data(Vec<u8>),
    /// 16, `u64`.
    Size(u64),
    /// 17, list of attr.
    Files(Vec<Attr>),
    /// 18, error.
    Error(FsError),
}

impl Msg {
    /// The message's kind byte, 1 to 18.
    pub fn kind(&self) -> u8 {
        match self {
            Msg::Mkdir { .. } => 1,
            Msg::Create { .. } => 2,
            Msg::Lookup { .. } => 3,
            Msg::Readdir { .. } => 4,
            Msg::Rename { .. } => 5,
            Msg::Unlink { .. } => 6,
            Msg::SetSize { .. } => 7,
            Msg::FilesOn { .. } => 8,
            Msg::Write { .. } => 9,
            Msg::Read { .. } => 10,
            Msg::ObjectSize { .. } => 11,
            Msg::Ok => 12,
            Msg::Attr(_) => 13,
            Msg::Names(_) => 14,
            Msg::Data(_) => 15,
            Msg::Size(_) => 16,
            Msg::Files(_) => 17,
            Msg::Error(_) => 18,
        }
    }

    /// The message's name, for counts and reports.
    pub fn name(&self) -> &'static str {
        match self {
            Msg::Mkdir { .. } => "mkdir",
            Msg::Create { .. } => "create",
            Msg::Lookup { .. } => "lookup",
            Msg::Readdir { .. } => "readdir",
            Msg::Rename { .. } => "rename",
            Msg::Unlink { .. } => "unlink",
            Msg::SetSize { .. } => "setsize",
            Msg::FilesOn { .. } => "fileson",
            Msg::Write { .. } => "write",
            Msg::Read { .. } => "read",
            Msg::ObjectSize { .. } => "objectsize",
            Msg::Ok => "ok",
            Msg::Attr(_) => "attr",
            Msg::Names(_) => "names",
            Msg::Data(_) => "data",
            Msg::Size(_) => "size",
            Msg::Files(_) => "files",
            Msg::Error(_) => "error",
        }
    }
}

/// Why bytes are not a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// Fewer than [`HEADER_LEN`] bytes.
    Short,
    /// The length field is over [`MAX_BODY`].
    TooLarge(u32),
    /// The length field says one thing, the bytes after the header another.
    Length { declared: u32, actual: usize },
    /// The CRC in the frame is not the CRC of its body.
    Checksum { stored: u32, computed: u32 },
    /// The body is empty, or its kind byte is none of the 18.
    UnknownKind(u8),
    /// A field runs past the end of the body.
    Truncated,
    /// An enumerated byte (a kind of entry, a redundancy, an option, an
    /// error code) that is none of its values.
    BadValue(u8),
    /// A str that is not UTF-8.
    BadUtf8,
    /// Bytes left after the last field: how many.
    Trailing(usize),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for DecodeError {}

/// The frame of a message.
pub fn encode(msg: &Msg) -> Vec<u8> {
    let mut body = Out(vec![msg.kind()]);
    match msg {
        Msg::Mkdir { path }
        | Msg::Lookup { path }
        | Msg::Readdir { path }
        | Msg::Unlink { path } => {
            body.str(path);
        }
        Msg::Create { path, spec } => {
            body.str(path);
            body.spec(spec);
        }
        Msg::Rename { from, to } => {
            body.str(from);
            body.str(to);
        }
        Msg::SetSize { inode, size } => {
            body.u64(*inode);
            body.u64(*size);
        }
        Msg::FilesOn { target } => body.u16(*target),
        Msg::Write {
            inode,
            object,
            offset,
            data,
        } => {
            body.u64(*inode);
            body.u16(*object);
            body.u64(*offset);
            body.bytes(data);
        }
        Msg::Read {
            inode,
            object,
            offset,
            len,
        } => {
            body.u64(*inode);
            body.u16(*object);
            body.u64(*offset);
            body.u32(*len);
        }
        Msg::ObjectSize { inode, object } => {
            body.u64(*inode);
            body.u16(*object);
        }
        Msg::Ok => {}
        Msg::Attr(attr) => body.attr(attr),
        Msg::Names(names) => {
            body.count(names.len());
            for name in names {
                body.str(name);
            }
        }
        Msg::Data(data) => body.bytes(data),
        Msg::Size(size) => body.u64(*size),
        Msg::Files(files) => {
            body.count(files.len());
            for attr in files {
                body.attr(attr);
            }
        }
        Msg::Error(e) => body.u8(e.code()),
    }
    let body = body.0;
    let len = u32::try_from(body.len()).expect("a message larger than 4 GiB");
    let mut frame = Vec::with_capacity(HEADER_LEN + body.len());
    frame.extend_from_slice(&len.to_be_bytes());
    frame.extend_from_slice(&crc32(&body).to_be_bytes());
    frame.extend_from_slice(&body);
    frame
}

/// The message in a frame, or why there is none.
pub fn decode(frame: &[u8]) -> Result<Msg, DecodeError> {
    if frame.len() < HEADER_LEN {
        return Err(DecodeError::Short);
    }
    let declared = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]);
    if declared > MAX_BODY {
        return Err(DecodeError::TooLarge(declared));
    }
    let body = &frame[HEADER_LEN..];
    if declared as usize != body.len() {
        return Err(DecodeError::Length {
            declared,
            actual: body.len(),
        });
    }
    let stored = u32::from_be_bytes([frame[4], frame[5], frame[6], frame[7]]);
    let computed = crc32(body);
    if stored != computed {
        return Err(DecodeError::Checksum { stored, computed });
    }
    let Some((&kind, fields)) = body.split_first() else {
        return Err(DecodeError::UnknownKind(0));
    };
    let mut r = In(fields);
    let msg = match kind {
        1 => Msg::Mkdir { path: r.str()? },
        2 => Msg::Create {
            path: r.str()?,
            spec: r.spec()?,
        },
        3 => Msg::Lookup { path: r.str()? },
        4 => Msg::Readdir { path: r.str()? },
        5 => Msg::Rename {
            from: r.str()?,
            to: r.str()?,
        },
        6 => Msg::Unlink { path: r.str()? },
        7 => Msg::SetSize {
            inode: r.u64()?,
            size: r.u64()?,
        },
        8 => Msg::FilesOn { target: r.u16()? },
        9 => Msg::Write {
            inode: r.u64()?,
            object: r.u16()?,
            offset: r.u64()?,
            data: r.bytes()?,
        },
        10 => Msg::Read {
            inode: r.u64()?,
            object: r.u16()?,
            offset: r.u64()?,
            len: r.u32()?,
        },
        11 => Msg::ObjectSize {
            inode: r.u64()?,
            object: r.u16()?,
        },
        12 => Msg::Ok,
        13 => Msg::Attr(r.attr()?),
        14 => {
            let n = r.count()?;
            let mut names = Vec::new();
            for _ in 0..n {
                names.push(r.str()?);
            }
            Msg::Names(names)
        }
        15 => Msg::Data(r.bytes()?),
        16 => Msg::Size(r.u64()?),
        17 => {
            let n = r.count()?;
            let mut files = Vec::new();
            for _ in 0..n {
                files.push(r.attr()?);
            }
            Msg::Files(files)
        }
        18 => {
            let code = r.u8()?;
            Msg::Error(FsError::from_code(code).ok_or(DecodeError::BadValue(code))?)
        }
        other => return Err(DecodeError::UnknownKind(other)),
    };
    if r.0.is_empty() {
        Ok(msg)
    } else {
        Err(DecodeError::Trailing(r.0.len()))
    }
}

// GIVEN
/// A body being written.
struct Out(Vec<u8>);

// GIVEN
impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    fn count(&mut self, n: usize) {
        self.u32(u32::try_from(n).expect("more than 4 billion entries"));
    }

    fn str(&mut self, s: &str) {
        self.u16(u16::try_from(s.len()).expect("a str of more than 65 535 bytes"));
        self.0.extend_from_slice(s.as_bytes());
    }

    fn bytes(&mut self, b: &[u8]) {
        self.count(b.len());
        self.0.extend_from_slice(b);
    }

    fn spec(&mut self, spec: &LayoutSpec) {
        self.u64(spec.stripe_size);
        self.u16(spec.count);
        match spec.redundancy {
            Redundancy::None => self.u8(0),
            Redundancy::Mirror => self.u8(1),
            Redundancy::Erasure { k, m } => {
                self.u8(2);
                self.u8(k);
                self.u8(m);
            }
        }
    }

    fn attr(&mut self, attr: &Attr) {
        self.u64(attr.inode);
        self.u8(match attr.kind {
            Kind::File => 1,
            Kind::Dir => 2,
        });
        self.u64(attr.size);
        match &attr.layout {
            None => self.u8(0),
            Some(layout) => {
                self.u8(1);
                self.spec(&layout.spec);
                self.u16(u16::try_from(layout.targets.len()).expect("more than 65 535 targets"));
                for &t in &layout.targets {
                    self.u16(t);
                }
            }
        }
    }
}

// GIVEN
/// A body being read: what is left of it.
struct In<'a>(&'a [u8]);

// GIVEN
impl In<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], DecodeError> {
        if self.0.len() < n {
            return Err(DecodeError::Truncated);
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, DecodeError> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, DecodeError> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, DecodeError> {
        let mut b = [0u8; 8];
        b.copy_from_slice(self.take(8)?);
        Ok(u64::from_be_bytes(b))
    }

    /// A count of entries, each of which takes at least one byte: more
    /// than the bytes left cannot be right.
    fn count(&mut self) -> Result<usize, DecodeError> {
        let n = self.u32()? as usize;
        if n > self.0.len() {
            return Err(DecodeError::Truncated);
        }
        Ok(n)
    }

    fn str(&mut self) -> Result<String, DecodeError> {
        let n = self.u16()? as usize;
        let bytes = self.take(n)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| DecodeError::BadUtf8)
    }

    fn bytes(&mut self) -> Result<Vec<u8>, DecodeError> {
        let n = self.u32()? as usize;
        Ok(self.take(n)?.to_vec())
    }

    fn spec(&mut self) -> Result<LayoutSpec, DecodeError> {
        let stripe_size = self.u64()?;
        let count = self.u16()?;
        let redundancy = match self.u8()? {
            0 => Redundancy::None,
            1 => Redundancy::Mirror,
            2 => Redundancy::Erasure {
                k: self.u8()?,
                m: self.u8()?,
            },
            other => return Err(DecodeError::BadValue(other)),
        };
        Ok(LayoutSpec {
            stripe_size,
            count,
            redundancy,
        })
    }

    fn attr(&mut self) -> Result<Attr, DecodeError> {
        let inode = self.u64()?;
        let kind = match self.u8()? {
            1 => Kind::File,
            2 => Kind::Dir,
            other => return Err(DecodeError::BadValue(other)),
        };
        let size = self.u64()?;
        let layout = match self.u8()? {
            0 => None,
            1 => {
                let spec = self.spec()?;
                let n = self.u16()? as usize;
                let mut targets = Vec::new();
                for _ in 0..n {
                    targets.push(self.u16()?);
                }
                Some(Layout { spec, targets })
            }
            other => return Err(DecodeError::BadValue(other)),
        };
        Ok(Attr {
            inode,
            kind,
            size,
            layout,
        })
    }
}
