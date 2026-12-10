//! Thrift's compact protocol, the form a Parquet footer and every page
//! header are written in. First a reader that knows nothing of Parquet:
//! it turns bytes into a tree of numbered fields. Then the writer.
//!
//! The rules, all of them:
//!
//! - a struct is fields, then a zero byte;
//! - a field starts with a byte `dddd tttt`: the field's id less the id
//!   before it, and the type of the value (when `dddd` is 0 the id
//!   follows as a zigzag varint);
//! - type 1 and 2 are the booleans true and false, with no value byte;
//!   3 is a byte; 4, 5 and 6 are integers, written as zigzag varints;
//!   7 is a double, 8 bytes; 8 is binary, a varint length and the bytes;
//!   9 and 10 are a list and a set; 11 is a map; 12 is a struct;
//! - a list starts with a byte `ssss tttt`: its size and the type of its
//!   elements (when `ssss` is 15 the size follows as a varint).

use super::encode::{varint, zigzag};

/// A value read from the bytes.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i64),
    Double(f64),
    Binary(Vec<u8>),
    List(Vec<Value>),
    Struct(Vec<Field>),
}

/// One field of a struct: where its header byte is, its id, its value,
/// and where the value ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub at: usize,
    pub id: i16,
    pub value: Value,
    pub end: usize,
}

impl Value {
    /// The fields of a struct; nothing for any other value.
    pub fn fields(&self) -> &[Field] {
        match self {
            Self::Struct(fields) => fields,
            _ => &[],
        }
    }

    /// The value of field `id` of a struct.
    pub fn get(&self, id: i16) -> Option<&Value> {
        self.fields().iter().find(|f| f.id == id).map(|f| &f.value)
    }

    /// Field `id` as a number.
    pub fn int(&self, id: i16) -> Option<i64> {
        match self.get(id)? {
            Self::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// Field `id` as text.
    pub fn text(&self, id: i16) -> Option<String> {
        match self.get(id)? {
            Self::Binary(bytes) => String::from_utf8(bytes.clone()).ok(),
            _ => None,
        }
    }

    /// The elements of field `id`, a list; nothing when it is absent.
    pub fn list(&self, id: i16) -> &[Value] {
        match self.get(id) {
            Some(Self::List(items)) => items,
            _ => &[],
        }
    }
}

/// A place in some bytes. Every read is `None` when the bytes run out.
#[derive(Debug)]
pub struct Reader<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8], at: usize) -> Self {
        Self { bytes, at }
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let slice = self.bytes.get(self.at..self.at.checked_add(count)?)?;
        self.at += count;
        Some(slice)
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn zigzag(&mut self) -> Option<i64> {
        let raw = self.varint()?;
        Some((raw >> 1) as i64 ^ -((raw & 1) as i64))
    }

    /// A value of type `kind` that is not a boolean field.
    fn value(&mut self, kind: u8, depth: u32) -> Option<Value> {
        // A footer nests five or six deep; hostile bytes might not stop.
        if depth > 32 {
            return None;
        }
        Some(match kind {
            // In a list a boolean is a byte: 1 for true.
            1 | 2 => Value::Bool(self.byte()? == 1),
            3 => Value::Int(i64::from(self.byte()? as i8)),
            4..=6 => Value::Int(self.zigzag()?),
            7 => Value::Double(f64::from_le_bytes(self.take(8)?.try_into().ok()?)),
            8 => {
                let length = usize::try_from(self.varint()?).ok()?;
                Value::Binary(self.take(length)?.to_vec())
            }
            9 | 10 => {
                let head = self.byte()?;
                let count = match head >> 4 {
                    15 => usize::try_from(self.varint()?).ok()?,
                    small => usize::from(small),
                };
                let mut items = Vec::new();
                for _ in 0..count {
                    items.push(self.value(head & 0x0F, depth + 1)?);
                }
                Value::List(items)
            }
            12 => self.fields(depth + 1)?,
            // A map (type 11) does not occur in a Parquet footer.
            _ => return None,
        })
    }

    /// The fields of a struct, up to and including its stop byte.
    fn fields(&mut self, depth: u32) -> Option<Value> {
        let mut fields = Vec::new();
        let mut last = 0_i16;
        loop {
            let at = self.at;
            let head = self.byte()?;
            if head == 0 {
                return Some(Value::Struct(fields));
            }
            let (delta, kind) = (head >> 4, head & 0x0F);
            let id = match delta {
                0 => i16::try_from(self.zigzag()?).ok()?,
                _ => last.checked_add(i16::from(delta))?,
            };
            let value = match kind {
                1 => Value::Bool(true),
                2 => Value::Bool(false),
                _ => self.value(kind, depth)?,
            };
            fields.push(Field {
                at,
                id,
                value,
                end: self.at,
            });
            last = id;
        }
    }

    /// One struct, starting here.
    pub fn read_struct(&mut self) -> Option<Value> {
        self.fields(0)
    }
}

/// The compact protocol, written.
#[derive(Debug)]
pub struct Wire {
    pub out: Vec<u8>,
    /// The last field id written in each struct that is open.
    last: Vec<i16>,
}

impl Default for Wire {
    fn default() -> Self {
        Self {
            out: Vec::new(),
            last: vec![0],
        }
    }
}

impl Wire {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn varint(&mut self, value: u64) {
        self.out.extend(varint(value));
    }

    pub fn zigzag(&mut self, value: i64) {
        self.varint(zigzag(value));
    }

    fn header(&mut self, id: i16, kind: u8) {
        let last = self.last.last_mut().expect("a struct is open");
        let delta = id - *last;
        *last = id;
        if (1..=15).contains(&delta) {
            self.out.push((delta as u8) << 4 | kind);
        } else {
            self.out.push(kind);
            self.zigzag(id.into());
        }
    }

    pub fn i16(&mut self, id: i16, value: i16) {
        self.header(id, 4);
        self.zigzag(value.into());
    }

    pub fn i32(&mut self, id: i16, value: i32) {
        self.header(id, 5);
        self.zigzag(value.into());
    }

    pub fn i64(&mut self, id: i16, value: i64) {
        self.header(id, 6);
        self.zigzag(value);
    }

    pub fn flag(&mut self, id: i16, value: bool) {
        self.header(id, if value { 1 } else { 2 });
    }

    pub fn binary(&mut self, id: i16, value: &[u8]) {
        self.header(id, 8);
        self.varint(value.len() as u64);
        self.out.extend_from_slice(value);
    }

    /// The header of a list of `count` elements of type `kind`.
    pub fn list(&mut self, id: i16, kind: u8, count: usize) {
        self.header(id, 9);
        if count <= 14 {
            self.out.push((count as u8) << 4 | kind);
        } else {
            self.out.push(0xF0 | kind);
            self.varint(count as u64);
        }
    }

    /// A field that is a struct: its fields follow, then [`Wire::close`].
    pub fn open(&mut self, id: i16) {
        self.header(id, 12);
        self.last.push(0);
    }

    /// A struct that is an element of a list.
    pub fn element(&mut self) {
        self.last.push(0);
    }

    /// The stop byte of the struct that is open.
    pub fn close(&mut self) {
        self.out.push(0);
        self.last.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let mut wire = Wire::new();
        wire.i32(1, 1);
        wire.list(2, 12, 2);
        for name in ["trips", "trip_id"] {
            wire.element();
            wire.binary(4, name.as_bytes());
            wire.close();
        }
        wire.i64(3, 16);
        wire.flag(4, true);
        wire.i16(40, -3);
        wire.list(41, 5, 20);
        for n in 0..20 {
            wire.zigzag(n);
        }
        wire.close();
        assert_eq!(wire.out[..4], [0x15, 0x02, 0x19, 0x2c]);

        let mut reader = Reader::new(&wire.out, 0);
        let read = reader.read_struct().expect("it reads");
        assert_eq!(reader.at, wire.out.len());
        assert_eq!(read.int(1), Some(1));
        assert_eq!(read.list(2)[1].text(4).as_deref(), Some("trip_id"));
        assert_eq!(read.int(3), Some(16));
        assert_eq!(read.get(4), Some(&Value::Bool(true)));
        // A gap of more than 15 writes the id in full.
        assert_eq!(read.int(40), Some(-3));
        // A list of 15 or more writes its size as a varint.
        assert_eq!(read.list(41).len(), 20);
        assert_eq!(read.fields()[0].at, 0);
        assert_eq!(read.fields()[0].end, 2);
        // Bytes that stop early are refused, not read past.
        for cut in 0..wire.out.len() {
            assert!(Reader::new(&wire.out[..cut], 0).read_struct().is_none());
        }
    }
}
