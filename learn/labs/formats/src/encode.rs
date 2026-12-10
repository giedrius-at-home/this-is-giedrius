//! Parquet's encodings, written from its specification (`Encodings.md` in
//! the `parquet-format` repository): varints, bit-packing, the hybrid of
//! run-length and bit-packed runs, and DELTA_BINARY_PACKED.

use std::collections::HashMap;
use std::hash::Hash;

/// `value` as a ULEB128 varint: seven bits a byte, the lowest first, the
/// top bit of a byte set when another byte follows.
pub fn varint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
    out
}

/// A signed number folded onto the unsigned ones: 0, −1, 1, −2 become
/// 0, 1, 2, 3.
pub fn zigzag(n: i64) -> u64 {
    ((n << 1) ^ (n >> 63)) as u64
}

/// The bits it takes to write `max`: 0 for 0, 2 for 3, 9 for 299.
pub fn width_of(max: u64) -> u32 {
    64 - max.leading_zeros()
}

/// `values` at `width` bits each with nothing between them, each byte
/// filled from its least significant bit.
pub fn pack(values: &[u64], width: u32) -> Vec<u8> {
    let width = width as usize;
    let mut out = vec![0_u8; (values.len() * width).div_ceil(8)];
    for (i, value) in values.iter().enumerate() {
        for k in 0..width {
            if value >> k & 1 == 1 {
                let bit = i * width + k;
                out[bit / 8] |= 1 << (bit % 8);
            }
        }
    }
    out
}

/// A column's distinct values in the order they first appear, and for
/// each row the index of its value among them.
pub fn dictionary<T: Eq + Hash + Clone>(column: &[T]) -> (Vec<T>, Vec<u64>) {
    let mut entries: Vec<T> = Vec::new();
    let mut seen: HashMap<&T, u64> = HashMap::new();
    let mut indices = Vec::with_capacity(column.len());
    for value in column {
        let index = *seen.entry(value).or_insert_with(|| {
            entries.push(value.clone());
            entries.len() as u64 - 1
        });
        indices.push(index);
    }
    (entries, indices)
}

/// One run of the hybrid encoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// True for a run-length run, false for a bit-packed one.
    pub repeated: bool,
    /// The values the run stands for, without any padding.
    pub values: usize,
    /// The header varint.
    pub header: Vec<u8>,
    /// The repeated value, or the packed groups.
    pub body: Vec<u8>,
}

/// `values` as the runs of Parquet's `RLE` encoding at `width` bits.
///
/// The specification says what a reader must accept, not which runs a
/// writer chooses. This writer chooses as parquet-java's does: it takes
/// the values in groups of eight, makes a run-length run of eight or more
/// equal values that begin where a group begins, bit-packs everything
/// else, and ends a bit-packed run at 63 groups, so that its header
/// stays one byte.
pub fn hybrid(values: &[u64], width: u32) -> Vec<Run> {
    let run_at = |i: usize| values[i..].iter().take_while(|v| **v == values[i]).count();
    let mut runs = Vec::new();
    let mut i = 0;
    while i < values.len() {
        let run = run_at(i);
        if run >= 8 {
            // header = count << 1, then the value in ⌈width / 8⌉ bytes.
            runs.push(Run {
                repeated: true,
                values: run,
                header: varint((run as u64) << 1),
                body: values[i].to_le_bytes()[..width.div_ceil(8) as usize].to_vec(),
            });
            i += run;
            continue;
        }
        // Take groups of eight until the data ends, a long run begins or
        // the run holds 63 groups.
        let mut end = i;
        loop {
            end = (end + 8).min(values.len());
            if end == values.len() || run_at(end) >= 8 || end - i == 8 * 63 {
                break;
            }
        }
        // header = (groups << 1) | 1, then groups × 8 values, the last
        // group filled up with zeros.
        let groups = (end - i).div_ceil(8);
        let mut group = values[i..end].to_vec();
        group.resize(groups * 8, 0);
        runs.push(Run {
            repeated: false,
            values: end - i,
            header: varint((groups as u64) << 1 | 1),
            body: pack(&group, width),
        });
        i = end;
    }
    runs
}

/// The bytes of [`hybrid`], run after run.
pub fn hybrid_bytes(values: &[u64], width: u32) -> Vec<u8> {
    let runs = hybrid(values, width);
    runs.iter()
        .flat_map(|run| run.header.iter().chain(&run.body).copied())
        .collect()
}

/// The deltas of one block of DELTA_BINARY_PACKED.
pub const BLOCK: usize = 128;
/// The miniblocks of a block: 4 of 32 deltas each.
pub const MINIBLOCKS: usize = 4;

/// One block of deltas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub min_delta: i64,
    /// The bit width of each miniblock.
    pub widths: Vec<u32>,
    /// The miniblocks that hold a delta, bit-packed, each written whole.
    pub miniblocks: Vec<Vec<u8>>,
}

/// A column of integers as DELTA_BINARY_PACKED.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Delta {
    /// Four varints: the deltas in a block, the miniblocks in a block,
    /// the number of values, and the first value (zigzag).
    pub header: Vec<u8>,
    pub blocks: Vec<Block>,
}

impl Delta {
    /// Everything, as the bytes of a page.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = self.header.clone();
        for block in &self.blocks {
            out.extend(varint(zigzag(block.min_delta)));
            out.extend(block.widths.iter().map(|w| *w as u8));
            out.extend(block.miniblocks.iter().flatten());
        }
        out
    }
}

/// `values` as DELTA_BINARY_PACKED, in blocks of 128 deltas and 4
/// miniblocks, as parquet-java writes them.
pub fn delta(values: &[i64]) -> Delta {
    let mut header = varint(BLOCK as u64);
    header.extend(varint(MINIBLOCKS as u64));
    header.extend(varint(values.len() as u64));
    header.extend(varint(zigzag(values.first().copied().unwrap_or(0))));
    let deltas: Vec<i64> = values.windows(2).map(|w| w[1].wrapping_sub(w[0])).collect();
    let per_miniblock = BLOCK / MINIBLOCKS;
    let blocks = deltas
        .chunks(BLOCK)
        .map(|chunk| {
            // The minimum is taken off every delta, so that what is left
            // is never negative.
            let min_delta = chunk.iter().copied().min().unwrap_or(0);
            let left: Vec<u64> = chunk
                .iter()
                .map(|d| d.wrapping_sub(min_delta) as u64)
                .collect();
            // A miniblock that the last block does not need keeps the
            // width 0 and has no bytes.
            let mut widths = vec![0; MINIBLOCKS];
            let mut miniblocks = Vec::new();
            for (at, part) in left.chunks(per_miniblock).enumerate() {
                widths[at] = width_of(part.iter().copied().max().unwrap_or(0));
                let mut whole = part.to_vec();
                whole.resize(per_miniblock, 0);
                miniblocks.push(pack(&whole, widths[at]));
            }
            Block {
                min_delta,
                widths,
                miniblocks,
            }
        })
        .collect();
    Delta { header, blocks }
}

/// Bytes as hex, two digits a byte, with a space between bytes.
pub fn hex(bytes: &[u8]) -> String {
    let digits: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    digits.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The worked examples of the specification.
    #[test]
    fn the_encodings_follow_the_specification() {
        assert_eq!(hex(&varint(300)), "ac 02");
        assert_eq!(hex(&varint(16_384)), "80 80 01");
        assert_eq!([0, -1, 1, -2, 2].map(zigzag), [0, 1, 2, 3, 4]);
        assert_eq!(hex(&varint(zigzag(-150))), "ab 02");
        // The numbers 0 to 7 at 3 bits.
        let eight: Vec<u64> = (0..8).collect();
        assert_eq!(hex(&pack(&eight, 3)), "88 c6 fa");
        assert_eq!(hex(&hybrid_bytes(&eight, 3)), "03 88 c6 fa");
        // A run of 28 zeros at 2 bits.
        assert_eq!(hex(&hybrid_bytes(&[0; 28], 2)), "38 00");
        // A value wider than a byte takes two.
        assert_eq!(hex(&hybrid_bytes(&[300; 9], 9)), "12 2c 01");
        // 7, 5, 3, 1, 2, 3, 4, 5: a minimum delta of −2, and 2 bits each.
        let example = delta(&[7, 5, 3, 1, 2, 3, 4, 5]);
        assert_eq!(hex(&example.header), "80 01 04 08 0e");
        assert_eq!(example.blocks[0].min_delta, -2);
        assert_eq!(example.blocks[0].widths, [2, 0, 0, 0]);
        // The seven deltas less the minimum: 0 0 0 3 3 3 3, then padding.
        assert_eq!(
            hex(&example.blocks[0].miniblocks[0]),
            "c0 3f 00 00 00 00 00 00"
        );
        // 1, 2, 3, 4, 5: every delta is the minimum, so nothing is packed.
        let ones = delta(&[1, 2, 3, 4, 5]);
        assert_eq!(hex(&ones.bytes()), "80 01 04 05 02 02 00 00 00 00");
    }

    #[test]
    fn a_long_run_ends_a_packed_run() {
        // Three loose values, padded to a group, then a run of ten.
        let mut values = vec![1, 2, 3];
        values.extend([0; 5]);
        values.extend([2; 10]);
        let runs = hybrid(&values, 2);
        assert_eq!(runs.len(), 2);
        assert!(!runs[0].repeated && runs[0].values == 8);
        assert!(runs[1].repeated && runs[1].values == 10);
        assert_eq!(hex(&hybrid_bytes(&values, 2)), "03 39 00 14 02");
        // 600 values with no repeat: 75 groups, cut after 63.
        let changing: Vec<u64> = (0..600).map(|i| i % 2).collect();
        let runs = hybrid(&changing, 1);
        assert_eq!(runs.len(), 2);
        assert_eq!((runs[0].header.clone(), runs[0].values), (vec![0x7f], 504));
        assert_eq!((runs[1].header.clone(), runs[1].values), (vec![0x19], 96));
        let (entries, indices) = dictionary(&["a", "b", "a", "c"]);
        assert_eq!((entries, indices), (vec!["a", "b", "c"], vec![0, 1, 0, 2]));
    }
}
