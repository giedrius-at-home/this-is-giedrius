//! Milestone 3: a paged cache.
//!
//! A contiguous cache reserves room for a sequence's longest possible
//! answer, and most of that room is never used. PagedAttention, in the
//! lesson *The key-value cache in text generation*, cuts the cache into
//! **blocks** of a fixed number of token slots, all in one **pool**. A
//! sequence has a **block table**: its blocks in the order of its
//! positions, so position p lives in slot p mod B of block
//! `table[p / B]`. It gets a new block only when its last one is full,
//! and gives its blocks back when it finishes.
//!
//! Blocks can be **shared**. A fork copies a table, not the data: every
//! block gains a reference, and the pool counts each block's
//! references. A sequence about to write into a block that another
//! still points at copies it first, **copy-on-write**: it takes a free
//! block, copies the slots in use, gives up one reference to the old
//! block and puts the new one in its table. A full block is never written
//! again, so it stays shared for good.
//!
//! The rules the tests fix:
//!
//! - A new block is the **lowest-numbered** free block.
//! - [`BlockPool::append`] makes room for one more position at the end of
//!   a table: a new block when the table has none or its last is full, a
//!   copy when its last block is partly full and shared, nothing
//!   otherwise. When it needs a block and none is free it fails with
//!   [`OutOfBlocks`] and changes nothing.
//! - A block whose last reference is given up is free again.
//!
//! [`prefill_paged`] and [`decode_paged`] are [`crate::kv::prefill`] and
//! [`crate::kv::decode`] over the pool, and give the same tokens to the
//! bit.

use std::collections::BTreeSet;

use crate::model::{LAYERS, Logits, Macs, Model, Token, Vector};

/// The pool has no free block for what was asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfBlocks;

impl std::fmt::Display for OutOfBlocks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no free block in the pool")
    }
}

impl std::error::Error for OutOfBlocks {}

/// A sequence's blocks, in the order of its positions, and its length.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockTable {
    // What it holds is yours to choose: the block numbers, and how many
    // positions the sequence has.
}

impl BlockTable {
    /// A table of no blocks and no positions.
    pub fn new() -> BlockTable {
        todo!()
    }

    /// The blocks, position 0's first.
    pub fn blocks(&self) -> &[usize] {
        todo!()
    }

    /// The positions the sequence has.
    pub fn len(&self) -> usize {
        todo!()
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        todo!()
    }
}

/// Blocks of token slots, each slot holding a key and a value for every
/// layer, with a reference count for each block.
#[derive(Clone, Debug)]
pub struct BlockPool {
    // What it holds is yours to choose: the block size, a count of
    // references for each block, which blocks are free, the slots' keys
    // and values, and the number of copies made.
}

impl BlockPool {
    /// A pool of `blocks` free blocks of `block_size` slots each.
    ///
    /// # Panics
    ///
    /// When either is 0.
    pub fn new(blocks: usize, block_size: usize) -> BlockPool {
        todo!()
    }

    /// The slots of a block.
    pub fn block_size(&self) -> usize {
        todo!()
    }

    /// The blocks in the pool, free or not.
    pub fn capacity(&self) -> usize {
        todo!()
    }

    /// The blocks no table points at.
    pub fn free_blocks(&self) -> usize {
        todo!()
    }

    /// The blocks some table points at.
    pub fn used_blocks(&self) -> usize {
        todo!()
    }

    /// The tables pointing at `block`: 0 for a free block.
    pub fn refs(&self, block: usize) -> usize {
        todo!()
    }

    /// The copies made by copy-on-write so far.
    pub fn copies(&self) -> u64 {
        todo!()
    }

    /// The blocks `tokens` positions fill: ⌈tokens ÷ block size⌉.
    pub fn blocks_for(&self, tokens: usize) -> usize {
        todo!()
    }

    /// The free blocks that appending `tokens` positions to `table` would
    /// take, a copy-on-write included.
    pub fn blocks_to_grow(&self, table: &BlockTable, tokens: usize) -> usize {
        todo!()
    }

    /// Makes room for one more position at the end of `table`, by the
    /// rules above, and returns that position.
    pub fn append(&mut self, table: &mut BlockTable) -> Result<usize, OutOfBlocks> {
        todo!()
    }

    /// A second table with the same positions, sharing every block of
    /// `table`: each gains a reference. Nothing is copied.
    pub fn fork(&mut self, table: &BlockTable) -> BlockTable {
        todo!()
    }

    /// Gives up `table`'s reference to each of its blocks, and leaves it
    /// empty.
    pub fn free(&mut self, table: &mut BlockTable) {
        todo!()
    }

    /// Stores the key `k` and value `v` of position `pos` of `table` in
    /// `layer`.
    ///
    /// # Panics
    ///
    /// When `pos` is not below the table's length, or when its block is
    /// shared, with a message that contains `shared`: writing there would
    /// change another sequence's cache.
    pub fn write(&mut self, table: &BlockTable, pos: usize, layer: usize, k: &Vector, v: &Vector) {
        todo!()
    }

    /// The key and value of position `pos` of `table` in `layer`.
    ///
    /// # Panics
    ///
    /// When `pos` is not below the table's length.
    pub fn kv(&self, table: &BlockTable, pos: usize, layer: usize) -> (&Vector, &Vector) {
        todo!()
    }
}

/// [`crate::kv::prefill`] over the pool: runs `tokens` at the next
/// positions of `table` and returns the logits after the last.
///
/// All or nothing: when the pool cannot take all of `tokens`, it fails
/// with [`OutOfBlocks`] before computing anything, and `table` and the
/// pool are as they were.
///
/// # Panics
///
/// When `tokens` is empty.
pub fn prefill_paged(
    model: &Model,
    pool: &mut BlockPool,
    table: &mut BlockTable,
    tokens: &[Token],
    macs: &mut Macs,
) -> Result<Logits, OutOfBlocks> {
    todo!()
}

/// [`crate::kv::decode`] over the pool: `token` at the next position of
/// `table`, and the logits after it.
pub fn decode_paged(
    model: &Model,
    pool: &mut BlockPool,
    table: &mut BlockTable,
    token: Token,
    macs: &mut Macs,
) -> Result<Logits, OutOfBlocks> {
    todo!()
}
