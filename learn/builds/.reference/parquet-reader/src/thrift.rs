//! Milestone 1: Thrift's compact protocol, read.
//!
//! Parquet writes its footer and every page header in this protocol. This
//! module knows nothing of Parquet: it reads the protocol's values one at
//! a time, and [`crate::meta`] and [`crate::page`] decide what they mean.
//! The specification is `doc/specs/thrift-compact-protocol.md` in the
//! `apache/thrift` repository; the lesson *Parquet from the footer up*
//! reads a footer with it by hand.
//!
//! ```text
//! varint     7 bits a byte, the lowest group first; the top bit of a byte
//!            says that another byte follows. 300 is AC 02.
//! zigzag     a signed n is written as the varint of (n << 1) ^ (n >> 63):
//!            0, -1, 1, -2, 2 become 0, 1, 2, 3, 4.
//!
//! i8         one byte
//! i16 i32 i64  a zigzag varint; an enum travels as an i32
//! double     8 bytes, IEEE 754, little-endian
//! binary     a varint length (not zigzag), then that many bytes; a
//!            string is a binary that holds UTF-8
//! uuid       16 bytes
//!
//! struct     its fields, then the stop byte 00
//! field      dddd tttt          dddd = this id - the previous id, 1 to 15
//!            0000 tttt  id      any other step: the id, an i16 as a
//!                               zigzag varint, follows the byte
//!            then the value. A bool field has no value: tttt is 1 for
//!            true and 2 for false.
//! list, set  ssss tttt          ssss elements of type tttt, 0 to 14
//!            1111 tttt  size    15 or more: the size as a varint
//!            then the elements, one after another, with no headers.
//!            A bool element is one byte: 1 for true, 2 for false
//!            (this reader also takes 0 for false).
//! map        00                 an empty map
//!            size  kkkk vvvv    a varint size, then the key type and the
//!                               value type, then the pairs
//! ```
//!
//! The first field of a struct counts its step from 0. A struct inside a
//! struct starts again from 0, and when it ends the outer struct goes on
//! from its own last id. The type numbers `tttt` are [`Wire`].
//!
//! # Bytes from a stranger
//!
//! Every read either succeeds and moves past what it read, or fails with
//! [`Error::Corrupt`]: bytes that end too soon, a varint that never ends,
//! a type number that does not exist. Nothing here panics, whatever the
//! bytes are, and nothing reserves memory on the word of a count that the
//! bytes left cannot back. After a failure the position is not specified:
//! a caller gives up on the whole structure.

use crate::{Error, Result};

/// How deep [`Reader::skip`] follows containers inside containers.
pub const MAX_DEPTH: usize = 64;

/// The type of a value on the wire: the low four bits of a field header,
/// of a list header, or of a map's key and value types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    /// A bool that is true, in a field header. As the element type of a
    /// list, a set or a map it means "bool", and so does
    /// [`Wire::False`].
    True = 1,
    False = 2,
    I8 = 3,
    I16 = 4,
    I32 = 5,
    I64 = 6,
    Double = 7,
    Binary = 8,
    List = 9,
    Set = 10,
    Map = 11,
    Struct = 12,
    Uuid = 13,
}

impl Wire {
    /// The type that the number `nibble` names: 1 to 13. Any other
    /// number, 0 included, is [`Error::Corrupt`].
    pub fn from_nibble(nibble: u8) -> Result<Wire> {
        Ok(match nibble {
            1 => Wire::True,
            2 => Wire::False,
            3 => Wire::I8,
            4 => Wire::I16,
            5 => Wire::I32,
            6 => Wire::I64,
            7 => Wire::Double,
            8 => Wire::Binary,
            9 => Wire::List,
            10 => Wire::Set,
            11 => Wire::Map,
            12 => Wire::Struct,
            13 => Wire::Uuid,
            other => return Err(Error::Corrupt(format!("{other} is no Thrift type"))),
        })
    }
}

/// The header of one field of a struct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// The field's id in the definition of its struct.
    pub id: i16,
    /// The type of the value that follows. For a bool it is the value
    /// itself: [`Wire::True`] or [`Wire::False`], and no byte follows.
    pub wire: Wire,
}

/// The header of a list or a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    /// How many elements follow.
    pub len: usize,
    /// The type of every element.
    pub wire: Wire,
}

/// A number from its zigzag form: 0, 1, 2, 3, 4 are 0, −1, 1, −2, 2, and
/// `u64::MAX` is `i64::MIN`.
pub fn unzigzag(n: u64) -> i64 {
    (n >> 1) as i64 ^ -((n & 1) as i64)
}

/// A place in some bytes, and the reads that move it forward.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    /// A reader at the first of `bytes`.
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    /// How many bytes have been read so far.
    pub fn position(&self) -> usize {
        self.at
    }

    /// The next byte.
    pub fn byte(&mut self) -> Result<u8> {
        let byte = *self
            .bytes
            .get(self.at)
            .ok_or_else(|| Error::Corrupt(format!("the bytes end at {}", self.at)))?;
        self.at += 1;
        Ok(byte)
    }

    /// The next `count` bytes, borrowed from the input. A `count` beyond
    /// what is left is an error, however large it is.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let left = self.bytes.len() - self.at;
        if count > left {
            return Err(Error::Corrupt(format!(
                "{count} bytes wanted at {} and {left} left",
                self.at
            )));
        }
        let taken = &self.bytes[self.at..self.at + count];
        self.at += count;
        Ok(taken)
    }

    /// An unsigned varint of up to 64 bits.
    ///
    /// 64 bits take ten bytes, the tenth holding one bit. A varint that
    /// goes on past ten bytes, or whose tenth byte holds more than that
    /// bit, is an error, and so is one that the end of the bytes cuts
    /// short. A varint padded with groups of zeros is legal: `80 00` is 0.
    pub fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = self.byte()?;
            let bits = u64::from(byte & 0x7f);
            if shift == 63 && bits > 1 {
                return Err(Error::Corrupt("a varint passes 64 bits".to_owned()));
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::Corrupt("a varint longer than ten bytes".to_owned()))
    }

    /// An `i64`: a zigzag varint.
    pub fn i64(&mut self) -> Result<i64> {
        Ok(unzigzag(self.varint()?))
    }

    /// An `i32`: a zigzag varint whose value must fit 32 bits.
    pub fn i32(&mut self) -> Result<i32> {
        let value = self.i64()?;
        i32::try_from(value).map_err(|_| Error::Corrupt(format!("{value} is no i32")))
    }

    /// An `i16`: a zigzag varint whose value must fit 16 bits.
    pub fn i16(&mut self) -> Result<i16> {
        let value = self.i64()?;
        i16::try_from(value).map_err(|_| Error::Corrupt(format!("{value} is no i16")))
    }

    /// An `i8`: one byte, as a signed number.
    pub fn i8(&mut self) -> Result<i8> {
        Ok(self.byte()? as i8)
    }

    /// A double: 8 bytes, little-endian.
    pub fn double(&mut self) -> Result<f64> {
        let mut bytes = [0u8; 8];
        bytes.copy_from_slice(self.take(8)?);
        Ok(f64::from_le_bytes(bytes))
    }

    /// A binary: its length as a varint, then that many bytes.
    pub fn binary(&mut self) -> Result<&'a [u8]> {
        let len = self.varint()?;
        let len =
            usize::try_from(len).map_err(|_| Error::Corrupt(format!("a binary of {len} bytes")))?;
        self.take(len)
    }

    /// A string: a binary that must be UTF-8.
    pub fn string(&mut self) -> Result<&'a str> {
        std::str::from_utf8(self.binary()?)
            .map_err(|_| Error::Corrupt("a string that is not UTF-8".to_owned()))
    }

    /// A bool that is an element of a list, a set or a map: one byte, 1
    /// for true and 2 for false, as the specification has it; 0 is also
    /// read as false. Any other byte is an error.
    pub fn bool_element(&mut self) -> Result<bool> {
        match self.byte()? {
            1 => Ok(true),
            0 | 2 => Ok(false),
            other => Err(Error::Corrupt(format!("{other} is no bool"))),
        }
    }

    /// The header of the next field of a struct, or `None` at the stop
    /// byte, which is read too.
    ///
    /// `previous` is the id of the field read before it in the same
    /// struct, and 0 before the first. The short form adds its step to
    /// it, and a sum past `i16::MAX` is an error. The long form gives the
    /// id itself, which may be below `previous` or negative: the fields of
    /// a struct need not come in order.
    ///
    /// The value is not read: the caller reads it with the method for its
    /// [`Wire`], or steps over it with [`Reader::skip`].
    pub fn field(&mut self, previous: i16) -> Result<Option<Field>> {
        let header = self.byte()?;
        if header == 0 {
            return Ok(None);
        }
        let wire = Wire::from_nibble(header & 0x0f)?;
        let step = i16::from(header >> 4);
        let id = if step == 0 {
            self.i16()?
        } else {
            previous
                .checked_add(step)
                .ok_or_else(|| Error::Corrupt("a field id past 32 767".to_owned()))?
        };
        Ok(Some(Field { id, wire }))
    }

    /// The header of a list or a set.
    ///
    /// An element takes at least one byte, except a struct, which takes
    /// at least its stop byte, so a header that promises more elements
    /// than there are bytes left is lying, and an error, before anyone
    /// reserves room for the list.
    pub fn list(&mut self) -> Result<List> {
        let header = self.byte()?;
        let wire = Wire::from_nibble(header & 0x0f)?;
        let len = match header >> 4 {
            15 => self.varint()?,
            short => u64::from(short),
        };
        let left = (self.bytes.len() - self.at) as u64;
        if len > left {
            return Err(Error::Corrupt(format!(
                "a list of {len} elements with {left} bytes left"
            )));
        }
        Ok(List {
            len: len as usize,
            wire,
        })
    }

    /// Steps over a value of type `wire` without keeping it. This is what
    /// lets an old reader open a newer file: a field it has never heard of
    /// still says how to pass it.
    ///
    /// Every type is passed rightly, whatever it holds: a struct up to and
    /// including its stop byte, a list or a set element by element, a map
    /// pair by pair. A bool takes no bytes when it is a field, and one
    /// when it is an element.
    ///
    /// A hostile footer can nest a struct in a struct a million deep in a
    /// megabyte. `skip` follows containers at most [`MAX_DEPTH`] deep, the
    /// value it is called on counting as the first, and answers
    /// [`Error::Corrupt`] at the next, long before the call stack ends.
    pub fn skip(&mut self, wire: Wire) -> Result<()> {
        self.skip_value(wire, false, 1)
    }
}

// What follows is not part of the interface: it is what the bodies above
// use.

impl Reader<'_> {
    /// Steps over one value. `element` says that it stands in a list, a
    /// set or a map, where a bool takes a byte. `depth` counts the
    /// containers entered, this value included if it is one.
    fn skip_value(&mut self, wire: Wire, element: bool, depth: usize) -> Result<()> {
        let container = matches!(wire, Wire::List | Wire::Set | Wire::Map | Wire::Struct);
        if container && depth > MAX_DEPTH {
            return Err(Error::Corrupt(format!(
                "containers nested more than {MAX_DEPTH} deep"
            )));
        }
        match wire {
            Wire::True | Wire::False => {
                if element {
                    self.bool_element()?;
                }
            }
            Wire::I8 => {
                self.byte()?;
            }
            Wire::I16 | Wire::I32 | Wire::I64 => {
                self.varint()?;
            }
            Wire::Double => {
                self.take(8)?;
            }
            Wire::Binary => {
                self.binary()?;
            }
            Wire::Uuid => {
                self.take(16)?;
            }
            Wire::List | Wire::Set => {
                let list = self.list()?;
                for _ in 0..list.len {
                    self.skip_value(list.wire, true, depth + 1)?;
                }
            }
            Wire::Map => {
                let len = self.varint()?;
                if len > 0 {
                    let types = self.byte()?;
                    let key = Wire::from_nibble(types >> 4)?;
                    let value = Wire::from_nibble(types & 0x0f)?;
                    for _ in 0..len {
                        self.skip_value(key, true, depth + 1)?;
                        self.skip_value(value, true, depth + 1)?;
                    }
                }
            }
            Wire::Struct => {
                let mut previous = 0;
                while let Some(field) = self.field(previous)? {
                    previous = field.id;
                    self.skip_value(field.wire, false, depth + 1)?;
                }
            }
        }
        Ok(())
    }
}
