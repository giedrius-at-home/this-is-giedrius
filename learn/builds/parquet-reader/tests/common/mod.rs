//! What the milestones' tests share: the files in `tests/data` and what
//! pyarrow says is in them, the lesson's own file, a writer of Thrift and
//! of the hybrid for bytes made by hand, and a source that writes down
//! every range it is asked for.
//!
//! Every test file uses some of this and none uses all of it.
#![allow(dead_code)]

mod json;

use std::path::PathBuf;
use std::sync::Mutex;

pub use json::{Json, hex};
use parquet_reader::{Array, PhysicalType, Result, Source, Value, Values};

/// The folder of the test files.
pub fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("data")
}

/// The bytes of `tests/data/{name}.parquet`.
pub fn file(name: &str) -> Vec<u8> {
    let path = data_dir().join(format!("{name}.parquet"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// What `tools/make_files.py` wrote down about `tests/data/{name}.parquet`
/// from pyarrow's reading of it.
pub fn dump(name: &str) -> Json {
    let path = data_dir().join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Json::parse(&text)
}

/// The names of the test files, without `.parquet`.
pub const FILES: [&str; 8] = [
    "plain",
    "dict",
    "snappy",
    "types",
    "types_dict",
    "sorted",
    "v2",
    "v2_plain",
];

/// The file of the lesson *Parquet from the footer up*, 1 496 bytes:
/// 16 trips in two row groups of 12 and 4.
pub fn lesson_file() -> Vec<u8> {
    hex(LESSON_HEX)
}

const LESSON_HEX: &str = "\
    50415231150015c00115c0012c1518150015061506000081bb00000000000082\
    bb00000000000083bb00000000000084bb00000000000085bb00000000000086\
    bb00000000000087bb00000000000088bb00000000000089bb0000000000008a\
    bb0000000000008bbb0000000000008cbb000000000000150015c00115c0012c\
    1518150015061506000000f8780d196206000001b60d19620600404c020e1962\
    0600c0c7e30d19620600c0d95d0e196206004067b90e1962060080bb420f1962\
    06000037240f196206004094ea0f19620600005b181019620600006d92101962\
    060080faed1019620600150415a40115a4014c15081500000010000000557472\
    656368742043656e747261616c0e000000416d7374657264616d205a75696412\
    00000045696e64686f76656e2043656e747261616c12000000526f7474657264\
    616d2043656e747261616c1500150c150c2c1518151015061506000002058434\
    49001500156015602c1518150015061506000021010000e20400003601000021\
    0100005c080000c003000021010000db010000e20400003601000021010000da\
    0200001504153c153c4c1504150000000a0000006761746520737475636b0c00\
    000067726f7570207469636b65741500151615162c1518151015061506000004\
    0000001000030d0103021500154015402c150815001506150600008dbb000000\
    0000008ebb0000000000008fbb00000000000090bb0000000000001500154015\
    402c15081500150615060000c0453a111962060040c11b11196206008015a511\
    1962060040e50f12196206001504154c154c4c15041500000010000000557472\
    656368742043656e747261616c0e000000416d7374657264616d205a75696415\
    00150615062c150815101506150600000103061500152015202c150815001506\
    1506000021010000c0030000db010000360100001500150c150c2c1508150015\
    06150600000200000003001502196c48057472697073150a0015042500180774\
    7269705f69640015042500180a737461727465645f617425144c8c111c2c0000\
    000000150c2500180773746174696f6e25004c1c00000015022500180a666172\
    655f63656e747300150c250218046e6f746525004c1c0000001620192c195c26\
    001c1504191500191807747269705f69641500161816e60116e60126083c3600\
    28088cbb000000000000180881bb00000000000000000026001c150419150019\
    180a737461727465645f61741500161816e60116e60126ee013c3600280880fa\
    ed1019620600180800f8780d1962060000000026001c150c1925001019180773\
    746174696f6e1500161816f00116f00126960526d4031c360028105574726563\
    68742043656e747261616c180e416d7374657264616d205a7569640000002600\
    1c150219150019180a666172655f63656e74731500161816820116820126c405\
    3c360028045c08000018042101000000000026001c150c19350010061918046e\
    6f746515001618168e01168e01269c0726c6061c3612280c67726f7570207469\
    636b6574180a6761746520737475636b00000016cc071618260816cc07140000\
    195c26001c1504191500191807747269705f6964150016081662166226d4073c\
    3600280890bb00000000000018088dbb00000000000000000026001c15041915\
    0019180a737461727465645f6174150016081662166226b6083c3600280840e5\
    0f1219620600180840c11b111962060000000026001c150c1925001019180773\
    746174696f6e15001608168e01168e0126fe092698091c360028105574726563\
    68742043656e747261616c180e416d7374657264616d205a7569640000002600\
    1c150219150019180a666172655f63656e7473150016081642164226a60a3c36\
    002804c003000018042101000000000026001c150c192500061918046e6f7465\
    15001608162e162e26e80a3c360800000016c203160826d40716c20314020028\
    1d6c6561726e2076657273696f6e20312e302e3020286275696c64203029195c\
    1c00001c00001c00001c00001c0000000503000050415231";

// Thrift's compact protocol, written: for footers and page headers made
// by hand. Field ids go up by 1 to 15 in the short form and jump in the
// long one, as the protocol says.

/// A writer of the compact protocol.
#[derive(Default)]
pub struct Thrift {
    pub bytes: Vec<u8>,
    last: Vec<i16>,
}

pub const BOOL_TRUE: u8 = 1;
pub const BOOL_FALSE: u8 = 2;
pub const I8: u8 = 3;
pub const I16: u8 = 4;
pub const I32: u8 = 5;
pub const I64: u8 = 6;
pub const DOUBLE: u8 = 7;
pub const BINARY: u8 = 8;
pub const LIST: u8 = 9;
pub const SET: u8 = 10;
pub const MAP: u8 = 11;
pub const STRUCT: u8 = 12;
pub const UUID: u8 = 13;

pub fn varint(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

pub fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

impl Thrift {
    pub fn new() -> Thrift {
        Thrift {
            bytes: Vec::new(),
            last: vec![0],
        }
    }

    /// A field header for field `id` of type `wire`.
    pub fn field(&mut self, id: i16, wire: u8) -> &mut Thrift {
        let last = self.last.last_mut().expect("inside a struct");
        let delta = id - *last;
        *last = id;
        if (1..=15).contains(&delta) {
            self.bytes.push((delta as u8) << 4 | wire);
        } else {
            self.bytes.push(wire);
            self.bytes.extend(varint(zigzag(i64::from(id))));
        }
        self
    }

    pub fn i32(&mut self, id: i16, n: i32) -> &mut Thrift {
        self.field(id, I32).int(i64::from(n))
    }

    pub fn i64(&mut self, id: i16, n: i64) -> &mut Thrift {
        self.field(id, I64).int(n)
    }

    pub fn bool(&mut self, id: i16, b: bool) -> &mut Thrift {
        self.field(id, if b { BOOL_TRUE } else { BOOL_FALSE })
    }

    pub fn binary(&mut self, id: i16, b: &[u8]) -> &mut Thrift {
        self.field(id, BINARY).raw_binary(b)
    }

    /// A zigzag varint with no header: a value in a list.
    pub fn int(&mut self, n: i64) -> &mut Thrift {
        self.bytes.extend(varint(zigzag(n)));
        self
    }

    pub fn raw_binary(&mut self, b: &[u8]) -> &mut Thrift {
        self.bytes.extend(varint(b.len() as u64));
        self.bytes.extend(b);
        self
    }

    /// A list header with no field header: `len` elements of `wire`.
    pub fn list_header(&mut self, len: usize, wire: u8) -> &mut Thrift {
        if len < 15 {
            self.bytes.push((len as u8) << 4 | wire);
        } else {
            self.bytes.push(0xf0 | wire);
            self.bytes.extend(varint(len as u64));
        }
        self
    }

    pub fn list(&mut self, id: i16, len: usize, wire: u8) -> &mut Thrift {
        self.field(id, LIST).list_header(len, wire)
    }

    /// Opens a struct as field `id`; [`Thrift::end`] closes it.
    pub fn begin(&mut self, id: i16) -> &mut Thrift {
        self.field(id, STRUCT);
        self.last.push(0);
        self
    }

    /// Opens a struct that is an element of a list.
    pub fn element(&mut self) -> &mut Thrift {
        self.last.push(0);
        self
    }

    /// A stop byte, closing the innermost struct.
    pub fn end(&mut self) -> &mut Thrift {
        self.bytes.push(0);
        self.last.pop();
        self
    }

    pub fn raw(&mut self, b: &[u8]) -> &mut Thrift {
        self.bytes.extend(b);
        self
    }

    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.bytes)
    }
}

// The values, written: bit-packing and the hybrid, for pages by hand.

/// `values` bit-packed at `width` bits, the first in the lowest bits.
pub fn pack(values: &[u64], width: u32) -> Vec<u8> {
    let mut out = vec![0u8; (values.len() * width as usize).div_ceil(8)];
    for (i, &v) in values.iter().enumerate() {
        for b in 0..width as usize {
            if v >> b & 1 == 1 {
                let bit = i * width as usize + b;
                out[bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    out
}

/// A run-length run of `count` times `value` at `width` bits.
pub fn rle_run(count: u64, value: u32, width: u32) -> Vec<u8> {
    let mut out = varint(count << 1);
    out.extend(&value.to_le_bytes()[..width.div_ceil(8) as usize]);
    out
}

/// A bit-packed run of `values`, padded with zeros to a multiple of 8.
pub fn packed_run(values: &[u32], width: u32) -> Vec<u8> {
    let groups = values.len().div_ceil(8);
    let mut padded: Vec<u64> = values.iter().map(|&v| u64::from(v)).collect();
    padded.resize(groups * 8, 0);
    let mut out = varint((groups as u64) << 1 | 1);
    out.extend(pack(&padded, width));
    out
}

/// `bytes` with their length before them in 4 bytes, little-endian.
pub fn with_length(bytes: &[u8]) -> Vec<u8> {
    let mut out = (bytes.len() as u32).to_le_bytes().to_vec();
    out.extend(bytes);
    out
}

/// `bytes` as a Snappy block of literals only.
pub fn snappy_literals(bytes: &[u8]) -> Vec<u8> {
    let mut out = varint(bytes.len() as u64);
    for part in bytes.chunks(60) {
        out.push(((part.len() - 1) as u8) << 2);
        out.extend(part);
    }
    out
}

// A source that writes down what it is asked for.

/// Bytes in memory that keep every `(offset, len)` asked of them.
pub struct Logged {
    pub bytes: Vec<u8>,
    pub reads: Mutex<Vec<(u64, usize)>>,
}

impl Logged {
    pub fn new(bytes: Vec<u8>) -> Logged {
        Logged {
            bytes,
            reads: Mutex::new(Vec::new()),
        }
    }

    /// The reads so far, sorted by offset.
    pub fn sorted(&self) -> Vec<(u64, usize)> {
        let mut reads = self.reads.lock().unwrap().clone();
        reads.sort();
        reads
    }

    pub fn total(&self) -> u64 {
        self.reads.lock().unwrap().iter().map(|r| r.1 as u64).sum()
    }

    pub fn clear(&self) {
        self.reads.lock().unwrap().clear();
    }
}

impl Source for Logged {
    fn size(&self) -> Result<u64> {
        self.bytes.size()
    }

    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        self.reads.lock().unwrap().push((offset, len));
        self.bytes.read_at(offset, len)
    }
}

// Comparing an array with what pyarrow read.

/// The column of a dump named `name`.
pub fn dumped<'a>(dump: &'a Json, name: &str) -> &'a Json {
    dump.get("columns")
        .items()
        .iter()
        .find(|c| c.get("name").str() == name)
        .unwrap_or_else(|| panic!("no column {name} in the dump"))
}

/// Checks `array`, rows `from..` of it, against `expected`, a dumped
/// column's values, row for row.
pub fn assert_values(what: &str, array: &Array, column: &Json, from: usize) {
    let expected = &column.get("values").items()[from..];
    let string = column.get("string") == &Json::Bool(true);
    assert_eq!(array.len(), expected.len(), "{what}: the number of rows");
    for (i, want) in expected.iter().enumerate() {
        let got = array.get(i);
        let ok = match (got, want) {
            (Value::Null, Json::Null) => true,
            (Value::Boolean(b), Json::Bool(w)) => b == *w,
            (Value::Int32(n), Json::Number(_)) => i64::from(n) == want.int(),
            (Value::Int64(n), Json::Number(_)) => n == want.int(),
            (Value::Float(x), _) => same_float(f64::from(x), want),
            (Value::Double(x), _) => same_float(x, want),
            (Value::Bytes(b), Json::Str(s)) if string => b == s.as_bytes(),
            (Value::Bytes(b), Json::Str(s)) => b == hex(s),
            _ => false,
        };
        assert!(
            ok,
            "{what}: row {} is {got:?}, and pyarrow read {want:?}",
            from + i
        );
    }
}

fn same_float(x: f64, want: &Json) -> bool {
    match want {
        Json::Str(s) if s == "nan" => x.is_nan(),
        Json::Str(s) if s == "inf" => x == f64::INFINITY,
        Json::Str(s) if s == "-inf" => x == f64::NEG_INFINITY,
        // The same bits, so that -0.0 and 0.0 are told apart.
        Json::Number(n) => x.to_bits() == n.parse::<f64>().expect("a float").to_bits(),
        _ => false,
    }
}

/// Checks the three rules of an [`Array`]'s layout.
pub fn assert_layout(what: &str, array: &Array) {
    let len = array.len();
    match &array.validity {
        None => {}
        Some(bitmap) => {
            assert_eq!(bitmap.len(), len.div_ceil(8), "{what}: the bitmap's length");
            assert!(
                (0..len).any(|i| bitmap[i / 8] >> (i % 8) & 1 == 0),
                "{what}: a bitmap with no null in it should be None"
            );
            if len % 8 != 0 {
                assert_eq!(bitmap[len / 8] >> (len % 8), 0, "{what}: bits past the end");
            }
        }
    }
    for i in 0..len {
        if array.is_valid(i) {
            continue;
        }
        let zero = match &array.values {
            Values::Boolean(v) => !v[i],
            Values::Int32(v) => v[i] == 0,
            Values::Int64(v) => v[i] == 0,
            Values::Float(v) => v[i].to_bits() == 0,
            Values::Double(v) => v[i].to_bits() == 0,
            Values::Bytes { offsets, .. } => offsets[i] == offsets[i + 1],
            Values::Fixed { width, data } => {
                data[i * width..(i + 1) * width].iter().all(|&b| b == 0)
            }
        };
        assert!(zero, "{what}: null row {i} should hold zero");
    }
    if let Values::Bytes { offsets, data } = &array.values {
        assert_eq!(offsets.len(), len + 1, "{what}: one offset more than rows");
        assert_eq!(offsets[0], 0, "{what}: the first offset");
        assert_eq!(
            *offsets.last().unwrap() as usize,
            data.len(),
            "{what}: the last offset"
        );
    }
}

/// The physical type a dump names.
pub fn physical(name: &str) -> PhysicalType {
    match name {
        "BOOLEAN" => PhysicalType::Boolean,
        "INT32" => PhysicalType::Int32,
        "INT64" => PhysicalType::Int64,
        "INT96" => PhysicalType::Int96,
        "FLOAT" => PhysicalType::Float,
        "DOUBLE" => PhysicalType::Double,
        "BYTE_ARRAY" => PhysicalType::ByteArray,
        "FIXED_LEN_BYTE_ARRAY" => PhysicalType::FixedLenByteArray,
        other => panic!("no physical type {other}"),
    }
}
