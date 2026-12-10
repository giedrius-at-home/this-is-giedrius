//! Milestone 3: layouts. Where every byte of a file lives.
//!
//! A file's **layout** is chosen by the metadata server when the file is
//! created and never changes. It has a **stripe size** S and a **stripe
//! count** C, the number of **data objects**: byte `o` of the file is in
//!
//! - stripe `o / S`,
//! - data object `(o / S) % C`,
//! - at offset `((o / S) / C) × S + o % S` inside that object,
//!
//! the arithmetic of the lesson *Striping and I/O patterns*, which is
//! Lustre's `lov_stripe_number` and `lov_stripe_offset`. An object holds
//! every C-th stripe of the file, packed end to end. The layout's
//! **targets** say which storage server holds each object:
//!
//! - [`Redundancy::None`]: C targets; object `j` on `targets[j]`.
//! - [`Redundancy::Mirror`]: 2 × C targets; object `j` on `targets[2j]`
//!   and, an identical copy, on `targets[2j + 1]`.
//! - [`Redundancy::Erasure`] `{ k, m }`: C = k data objects and m parity
//!   objects, k + m targets; object (or **shard**) `s` on `targets[s]`,
//!   shards 0 to k − 1 holding data as above and k to k + m − 1 parity.
//!   **Row** `r` of the code is stripe unit `r` of every shard: the k data
//!   units of the file's bytes `r × k × S` to `(r + 1) × k × S` and the m
//!   parity units computed from them (milestone 6).
//!
//! # The round-robin rule
//!
//! The metadata server keeps a cursor, starting at target 0. A new file
//! whose layout needs `w` targets (its **width**: C, 2 × C or k + m) gets
//! the targets `cursor, cursor + 1, …, cursor + w − 1`, each modulo the
//! number of targets in the cluster, and the cursor moves on by `w`. A
//! layout wider than the cluster is refused. ([`Layout::choose`] computes
//! the targets; the metadata server keeps the cursor.)
//!
//! Given, marked GIVEN: [`LayoutSpec::check`], with the constructors and
//! `width` before it. Yours: all of [`Layout`]'s arithmetic.

use crate::wire::FsError;

/// Stripe sizes are whole multiples of this, as `lfs setstripe` asks.
pub const STRIPE_UNIT: u64 = 64 * 1024;

/// The largest stripe size here, 16 MiB, so that a stripe unit always fits
/// in one frame ([`crate::wire::MAX_BODY`] is 64 MiB). Lustre's limit is
/// 4 GiB.
pub const MAX_STRIPE_SIZE: u64 = 16 << 20;

/// The build's default stripe size: 1 MiB.
pub const DEFAULT_STRIPE_SIZE: u64 = 1 << 20;

/// The build's default stripe count: 4.
pub const DEFAULT_COUNT: u16 = 4;

/// How a file survives the loss of a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Redundancy {
    /// It does not: RAID 0 over objects.
    None,
    /// Every object twice, on two targets.
    Mirror,
    /// Reed-Solomon over GF(2⁸): k data objects, m parity objects.
    Erasure { k: u8, m: u8 },
}

/// What a client asks for when it creates a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayoutSpec {
    pub stripe_size: u64,
    /// The data objects. For an erasure code, `k`.
    pub count: u16,
    pub redundancy: Redundancy,
}

impl LayoutSpec {
    /// `count` objects of stripes of `stripe_size`, no redundancy.
    pub fn striped(stripe_size: u64, count: u16) -> LayoutSpec {
        LayoutSpec {
            stripe_size,
            count,
            redundancy: Redundancy::None,
        }
    }

    /// The same, every object mirrored.
    pub fn mirrored(stripe_size: u64, count: u16) -> LayoutSpec {
        LayoutSpec {
            redundancy: Redundancy::Mirror,
            ..LayoutSpec::striped(stripe_size, count)
        }
    }

    /// A k + m erasure code with stripe units of `stripe_size`.
    pub fn erasure(stripe_size: u64, k: u8, m: u8) -> LayoutSpec {
        LayoutSpec {
            stripe_size,
            count: u16::from(k),
            redundancy: Redundancy::Erasure { k, m },
        }
    }

    /// The targets a layout of this spec needs: C, 2 × C or k + m.
    pub fn width(&self) -> u32 {
        let count = u32::from(self.count);
        match self.redundancy {
            Redundancy::None => count,
            Redundancy::Mirror => 2 * count,
            Redundancy::Erasure { k, m } => u32::from(k) + u32::from(m),
        }
    }

    // GIVEN
    /// Whether the spec makes sense on its own: a stripe size that is a
    /// positive multiple of [`STRIPE_UNIT`] and at most
    /// [`MAX_STRIPE_SIZE`]; a count of at least 1; for an erasure code,
    /// `k` and `m` at least 1, `count == k`, `k + m` at most 256, the
    /// distinct elements of GF(2⁸) the code's matrix needs, and `m` below
    /// `k`, so that the m shards a write may miss can never decode a row
    /// alone (milestone 6). Otherwise [`FsError::Invalid`].
    pub fn check(&self) -> Result<(), FsError> {
        let size_ok = self.stripe_size >= STRIPE_UNIT
            && self.stripe_size.is_multiple_of(STRIPE_UNIT)
            && self.stripe_size <= MAX_STRIPE_SIZE;
        let code_ok = match self.redundancy {
            Redundancy::Erasure { k, m } => {
                k >= 1 && m >= 1 && m < k && self.count == u16::from(k) && self.width() <= 256
            }
            _ => true,
        };
        if size_ok && self.count >= 1 && code_ok {
            Ok(())
        } else {
            Err(FsError::Invalid)
        }
    }
}

impl Default for LayoutSpec {
    /// 1 MiB stripes over 4 objects, no redundancy: the lesson's worked
    /// example, and what BeeGFS's documentation shows as `RAID0 (4x1M)`.
    fn default() -> LayoutSpec {
        LayoutSpec::striped(DEFAULT_STRIPE_SIZE, DEFAULT_COUNT)
    }
}

/// A file's layout: its spec and the targets the metadata server chose.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Layout {
    pub spec: LayoutSpec,
    pub targets: Vec<u16>,
}

/// The part of a byte range that lies in one data object: one contiguous
/// range of the object, which in the file is one or more stripe units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    /// The data object.
    pub object: u16,
    /// The target holding it (the first copy, for a mirror).
    pub target: u16,
    /// Where the piece starts in the object.
    pub object_offset: u64,
    /// Its length.
    pub len: u64,
    /// Where its first byte is in the file.
    pub file_offset: u64,
}

impl Layout {
    /// The layout of a new file: `spec`, checked, on the `spec.width()`
    /// targets from `start` on, round robin over `targets` targets (see the
    /// module's documentation). [`FsError::Invalid`] if the spec is not
    /// valid, if `start` is not a target, or if it is wider than the
    /// cluster.
    pub fn choose(spec: LayoutSpec, start: u16, targets: u16) -> Result<Layout, FsError> {
        spec.check()?;
        let width = spec.width();
        if start >= targets || width > u32::from(targets) {
            return Err(FsError::Invalid);
        }
        let chosen = (0..width)
            .map(|i| ((u32::from(start) + i) % u32::from(targets)) as u16)
            .collect();
        Ok(Layout {
            spec,
            targets: chosen,
        })
    }

    pub fn stripe_size(&self) -> u64 {
        self.spec.stripe_size
    }

    /// The data objects, C.
    pub fn count(&self) -> u16 {
        self.spec.count
    }

    /// The bytes of one stripe of every data object: S × C (for an erasure
    /// code, one row of data, S × k).
    pub fn row(&self) -> u64 {
        self.spec.stripe_size * u64::from(self.spec.count)
    }

    /// Where byte `offset` of the file lies: its stripe, its data object
    /// and its offset in that object.
    pub fn place(&self, offset: u64) -> (u64, u16, u64) {
        let s = self.spec.stripe_size;
        let c = u64::from(self.spec.count);
        let stripe = offset / s;
        (stripe, (stripe % c) as u16, (stripe / c) * s + offset % s)
    }

    /// The byte at `object_offset` in data object `object`: where it is in
    /// the file. The inverse of [`Layout::place`].
    pub fn file_offset(&self, object: u16, object_offset: u64) -> u64 {
        let s = self.spec.stripe_size;
        let stripe = (object_offset / s) * u64::from(self.spec.count) + u64::from(object);
        stripe * s + object_offset % s
    }

    /// The bytes `offset` to `offset + len` of the file, as one piece for
    /// each data object they touch (at most C), in the order of their
    /// first byte in the file: the first piece holds byte `offset`. No
    /// pieces for `len == 0`.
    pub fn map(&self, offset: u64, len: u64) -> Vec<Piece> {
        if len == 0 {
            return Vec::new();
        }
        let s = self.spec.stripe_size;
        let c = u64::from(self.spec.count);
        let end = offset + len;
        let first = offset / s;
        let last = (end - 1) / s;
        // The first min(C, stripes) stripes each start a different object's
        // piece, in file order.
        (first..=last.min(first + c - 1))
            .map(|start_stripe| {
                let object = (start_stripe % c) as u16;
                let from = if start_stripe == first {
                    offset
                } else {
                    start_stripe * s
                };
                // The object's last stripe in the range.
                let last_stripe = start_stripe + (last - start_stripe) / c * c;
                let to = if last_stripe == last {
                    end
                } else {
                    (last_stripe + 1) * s
                };
                let (_, _, object_offset) = self.place(from);
                let (_, _, object_end) = self.place(to - 1);
                Piece {
                    object,
                    target: self.copies(object)[0],
                    object_offset,
                    len: object_end + 1 - object_offset,
                    file_offset: from,
                }
            })
            .collect()
    }

    /// The ranges of the file, `(file offset, length)`, that a piece's bytes
    /// hold, in the order they lie in the object. Their lengths add up to
    /// the piece's; each lies in one stripe.
    pub fn file_ranges(&self, piece: &Piece) -> Vec<(u64, u64)> {
        let s = self.spec.stripe_size;
        let mut ranges = Vec::new();
        let mut at = piece.object_offset;
        let end = piece.object_offset + piece.len;
        while at < end {
            let unit_end = ((at / s) + 1) * s;
            let n = unit_end.min(end) - at;
            ranges.push((self.file_offset(piece.object, at), n));
            at += n;
        }
        ranges
    }

    /// The targets that hold object `object`: for a data object, one
    /// target, or two for a mirror; for an erasure code, `object` may also
    /// be a parity shard, k to k + m − 1.
    pub fn copies(&self, object: u16) -> Vec<u16> {
        let j = usize::from(object);
        match self.spec.redundancy {
            Redundancy::Mirror => vec![self.targets[2 * j], self.targets[2 * j + 1]],
            _ => vec![self.targets[j]],
        }
    }

    /// The length of object `object` in a file of `size` bytes. For an
    /// erasure code every shard holds whole rows: `ceil(size / row) × S`.
    pub fn object_len(&self, object: u16, size: u64) -> u64 {
        let s = self.spec.stripe_size;
        if let Redundancy::Erasure { .. } = self.spec.redundancy {
            return size.div_ceil(self.row()) * s;
        }
        let c = u64::from(self.spec.count);
        let j = u64::from(object);
        let stripes = size.div_ceil(s);
        if stripes <= j {
            return 0;
        }
        let units = (stripes - 1 - j) / c + 1;
        let last_stripe = j + (units - 1) * c;
        let last_len = if last_stripe == stripes - 1 {
            size - last_stripe * s
        } else {
            s
        };
        (units - 1) * s + last_len
    }

    /// The file's size from the sizes of its data objects, `sizes[j]` the
    /// size of object `j`: one past the furthest byte any object holds, or
    /// 0. Lustre's glimpse.
    pub fn size_from_objects(&self, sizes: &[u64]) -> u64 {
        sizes
            .iter()
            .zip(0u16..)
            .filter(|(size, _)| **size > 0)
            .map(|(size, object)| self.file_offset(object, size - 1) + 1)
            .max()
            .unwrap_or(0)
    }
}
