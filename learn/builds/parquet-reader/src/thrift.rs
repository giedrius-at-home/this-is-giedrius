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
        todo!()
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
    todo!()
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
        todo!()
    }

    /// How many bytes have been read so far.
    pub fn position(&self) -> usize {
        todo!()
    }

    /// The next byte.
    pub fn byte(&mut self) -> Result<u8> {
        todo!()
    }

    /// The next `count` bytes, borrowed from the input. A `count` beyond
    /// what is left is an error, however large it is.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        todo!()
    }

    /// An unsigned varint of up to 64 bits.
    ///
    /// 64 bits take ten bytes, the tenth holding one bit. A varint that
    /// goes on past ten bytes, or whose tenth byte holds more than that
    /// bit, is an error, and so is one that the end of the bytes cuts
    /// short. A varint padded with groups of zeros is legal: `80 00` is 0.
    pub fn varint(&mut self) -> Result<u64> {
        todo!()
    }

    /// An `i64`: a zigzag varint.
    pub fn i64(&mut self) -> Result<i64> {
        todo!()
    }

    /// An `i32`: a zigzag varint whose value must fit 32 bits.
    pub fn i32(&mut self) -> Result<i32> {
        todo!()
    }

    /// An `i16`: a zigzag varint whose value must fit 16 bits.
    pub fn i16(&mut self) -> Result<i16> {
        todo!()
    }

    /// An `i8`: one byte, as a signed number.
    pub fn i8(&mut self) -> Result<i8> {
        todo!()
    }

    /// A double: 8 bytes, little-endian.
    pub fn double(&mut self) -> Result<f64> {
        todo!()
    }

    /// A binary: its length as a varint, then that many bytes.
    pub fn binary(&mut self) -> Result<&'a [u8]> {
        todo!()
    }

    /// A string: a binary that must be UTF-8.
    pub fn string(&mut self) -> Result<&'a str> {
        todo!()
    }

    /// A bool that is an element of a list, a set or a map: one byte, 1
    /// for true and 2 for false, as the specification has it; 0 is also
    /// read as false. Any other byte is an error.
    pub fn bool_element(&mut self) -> Result<bool> {
        todo!()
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
        todo!()
    }

    /// The header of a list or a set.
    ///
    /// An element takes at least one byte, except a struct, which takes
    /// at least its stop byte, so a header that promises more elements
    /// than there are bytes left is lying, and an error, before anyone
    /// reserves room for the list.
    pub fn list(&mut self) -> Result<List> {
        todo!()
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
        todo!()
    }
}
