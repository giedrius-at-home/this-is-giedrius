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
    blocks: Vec<usize>,
    len: usize,
}

impl BlockTable {
    /// A table of no blocks and no positions.
    pub fn new() -> BlockTable {
        BlockTable::default()
    }

    /// The blocks, position 0's first.
    pub fn blocks(&self) -> &[usize] {
        &self.blocks
    }

    /// The positions the sequence has.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// Blocks of token slots, each slot holding a key and a value for every
/// layer, with a reference count for each block.
#[derive(Clone, Debug)]
pub struct BlockPool {
    block_size: usize,
    refs: Vec<usize>,
    free: BTreeSet<usize>,
    slots: Vec<[(Vector, Vector); LAYERS]>,
    copies: u64,
}

impl BlockPool {
    /// A pool of `blocks` free blocks of `block_size` slots each.
    ///
    /// # Panics
    ///
    /// When either is 0.
    pub fn new(blocks: usize, block_size: usize) -> BlockPool {
        assert!(
            blocks > 0 && block_size > 0,
            "a pool needs blocks and slots"
        );
        let zero = ([0.0; crate::model::D], [0.0; crate::model::D]);
        BlockPool {
            block_size,
            refs: vec![0; blocks],
            free: (0..blocks).collect(),
            slots: vec![[zero; LAYERS]; blocks * block_size],
            copies: 0,
        }
    }

    /// The slots of a block.
    pub fn block_size(&self) -> usize {
        self.block_size
    }

    /// The blocks in the pool, free or not.
    pub fn capacity(&self) -> usize {
        self.refs.len()
    }

    /// The blocks no table points at.
    pub fn free_blocks(&self) -> usize {
        self.free.len()
    }

    /// The blocks some table points at.
    pub fn used_blocks(&self) -> usize {
        self.capacity() - self.free_blocks()
    }

    /// The tables pointing at `block`: 0 for a free block.
    pub fn refs(&self, block: usize) -> usize {
        self.refs[block]
    }

    /// The copies made by copy-on-write so far.
    pub fn copies(&self) -> u64 {
        self.copies
    }

    /// The blocks `tokens` positions fill: ⌈tokens ÷ block size⌉.
    pub fn blocks_for(&self, tokens: usize) -> usize {
        tokens.div_ceil(self.block_size)
    }

    /// The free blocks that appending `tokens` positions to `table` would
    /// take, a copy-on-write included.
    pub fn blocks_to_grow(&self, table: &BlockTable, tokens: usize) -> usize {
        if tokens == 0 {
            return 0;
        }
        let new = (table.len + tokens).div_ceil(self.block_size) - table.blocks.len();
        let copy = match table.blocks.last() {
            Some(last) if !table.len.is_multiple_of(self.block_size) && self.refs[*last] > 1 => 1,
            _ => 0,
        };
        new + copy
    }

    /// Makes room for one more position at the end of `table`, by the
    /// rules above, and returns that position.
    pub fn append(&mut self, table: &mut BlockTable) -> Result<usize, OutOfBlocks> {
        let used = table.len % self.block_size;
        if used == 0 {
            let block = self.allocate()?;
            table.blocks.push(block);
        } else {
            let last = table.blocks.len() - 1;
            let old = table.blocks[last];
            if self.refs[old] > 1 {
                let new = self.allocate()?;
                let (from, to) = (old * self.block_size, new * self.block_size);
                self.slots.copy_within(from..from + used, to);
                self.refs[old] -= 1;
                table.blocks[last] = new;
                self.copies += 1;
            }
        }
        table.len += 1;
        Ok(table.len - 1)
    }

    /// A second table with the same positions, sharing every block of
    /// `table`: each gains a reference. Nothing is copied.
    pub fn fork(&mut self, table: &BlockTable) -> BlockTable {
        for block in &table.blocks {
            self.refs[*block] += 1;
        }
        table.clone()
    }

    /// Gives up `table`'s reference to each of its blocks, and leaves it
    /// empty.
    pub fn free(&mut self, table: &mut BlockTable) {
        for block in table.blocks.drain(..) {
            self.refs[block] -= 1;
            if self.refs[block] == 0 {
                self.free.insert(block);
            }
        }
        table.len = 0;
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
        assert!(pos < table.len, "position {pos} is past the table's end");
        let block = table.blocks[pos / self.block_size];
        assert!(
            self.refs[block] == 1,
            "a write into block {block}, which is shared"
        );
        self.slots[block * self.block_size + pos % self.block_size][layer] = (*k, *v);
    }

    /// The key and value of position `pos` of `table` in `layer`.
    ///
    /// # Panics
    ///
    /// When `pos` is not below the table's length.
    pub fn kv(&self, table: &BlockTable, pos: usize, layer: usize) -> (&Vector, &Vector) {
        assert!(pos < table.len, "position {pos} is past the table's end");
        let block = table.blocks[pos / self.block_size];
        let (k, v) = &self.slots[block * self.block_size + pos % self.block_size][layer];
        (k, v)
    }

    /// The lowest-numbered free block, now with one reference.
    fn allocate(&mut self) -> Result<usize, OutOfBlocks> {
        let block = self.free.pop_first().ok_or(OutOfBlocks)?;
        self.refs[block] = 1;
        Ok(block)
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
    assert!(!tokens.is_empty(), "a prefill of no tokens");
    if pool.blocks_to_grow(table, tokens.len()) > pool.free_blocks() {
        return Err(OutOfBlocks);
    }
    let mut h = [0.0; crate::model::D];
    for token in tokens {
        let pos = pool.append(table)?;
        h = model.embed(*token, pos);
        for layer in 0..LAYERS {
            let (q, k, v) = model.qkv(layer, &h, macs);
            pool.write(table, pos, layer, &k, &v);
            let pool = &*pool;
            let a = model.attend(&q, (0..=pos).map(|p| pool.kv(table, p, layer)), macs);
            h = model.output(layer, &h, &a, macs);
        }
    }
    Ok(model.logits(&h, macs))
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
    prefill_paged(model, pool, table, &[token], macs)
}
