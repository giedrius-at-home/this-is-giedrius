//! Lesson 2: a filesystem on one machine.
//!
//! Its figures: a file's blocks found through ext4's old block map or
//! through its extent tree, as the file grows by appends, alone or
//! interleaved with another file's; one append of two blocks under each
//! of ext4's three data modes, written out write by write, with a crash
//! after any of them and the journal's replay; and a configuration file
//! replaced by five recipes, from an overwrite in place to the full
//! write, fsync, rename, fsync-the-directory recipe, with a crash after
//! any step and an fsync that may fail.
//!
//! Linux behaviour is from the kernel at tag v7.0, read from the GitHub
//! mirror of the tree on 9 December 2026: `Documentation/filesystems/ext4/`
//! (`blockmap.rst`, `ifork.rst`, `blocks.rst`, `blockgroup.rst`,
//! `allocators.rst`, `journal.rst`, `checksums.rst`),
//! `Documentation/admin-guide/ext4.rst`, `admin-guide/sysctl/vm.rst`,
//! `filesystems/btrfs.rst`, `filesystems/xfs/xfs-delayed-logging-design.rst`,
//! `fs/ext4/ext4.h`, `fs/ext4/ext4_extents.h`, `fs/ext4/fsync.c`,
//! `fs/jbd2/commit.c` and `include/linux/jbd2.h`. Man pages are those
//! installed on the learner's laptops, Linux man-pages 6.17 (`fsync(2)`,
//! `open(2)`, `rename(2)`); `io_uring(7)` is liburing's, read on
//! man7.org. Every ext4, `filefrag`, `debugfs`, `e2fsck` and timing run
//! shown was made on `laptopthree` (Ubuntu 26.04.1, kernel 7.0.0-48,
//! e2fsprogs 1.47.2, a Samsung NVMe drive) on 9 December 2026, on a
//! filesystem image in a file mounted through a loop device. Every time,
//! size and order inside a figure is the model's choice.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![localfs()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "jrnl-inode" => Box::new(Inode::new(spec)),
        "jrnl-crash" => Box::new(Crash::new(spec)),
        "jrnl-replace" => Box::new(Replace::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// ext4's block size here, bytes.
const BLOCK: u64 = 4096;
/// Block numbers a block of the block map holds: 4-byte pointers.
const PTRS: u64 = BLOCK / 4;
/// Direct pointers in the inode (`EXT4_NDIR_BLOCKS`).
const DIRECT: u64 = 12;
/// The longest initialised extent, blocks (`EXT_INIT_MAX_LEN`).
const EXT_MAX: u64 = 1 << 15;
/// Extents the inode's 60 bytes hold after the 12-byte header.
const IN_INODE: u64 = 4;

/// Blocks the block map can address: 12 direct, then single, double
/// and triple indirect.
fn map_capacity() -> u64 {
    DIRECT + PTRS + PTRS.pow(2) + PTRS.pow(3)
}

/// Extents (or index entries) one 4 KiB tree block holds after its
/// 12-byte header.
fn per_tree_block() -> u64 {
    (BLOCK - 12) / 12
}

/// Where inode `ino` sits: its block, counting from the inode table's
/// first block, and its byte offset in that block.
fn inode_place(ino: u64, per_group: u64, size: u64) -> (u64, u64) {
    let index = (ino - 1) % per_group;
    (index * size / BLOCK, index * size % BLOCK)
}

/// Pages, of 4 KiB, as GiB.
#[allow(clippy::cast_precision_loss)]
fn pages_gib(pages: u64) -> f64 {
    (pages * 4096) as f64 / f64::from(1u32 << 30)
}

#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
fn localfs() -> Lesson {
    let cap_blocks = map_capacity() as f64;
    let (place_block, place_offset) = inode_place(19, 8192, 256);
    let bg = pages_gib(789_081);
    let hard = pages_gib(1_580_092);
    Lesson::new("storage", "localfs", "A filesystem on one machine", 40)
        .summary("Find a file's blocks through ext4's block map and extent tree, follow an append through the journal in each data mode and predict what a crash leaves, say what fsync, fdatasync, O_SYNC and O_DIRECT promise, replace a file so that a crash leaves the old or the new version whole, and count the dirty data a crash can take.")
        .text(&format!(
            r#"
Lesson 1 ended at the device: numbered blocks, a volatile cache, Flush and FUA. A **filesystem** turns those blocks into named files that grow, shrink and survive a crash. This lesson takes apart ext4, the filesystem of his laptops' root (`findmnt -no FSTYPE /` on `laptopthree`: `ext4`): how it finds a file's blocks, what a crash does halfway through an update, how its journal repairs that, and what `fsync` really promises. *Names, inodes and permissions* showed an inode from the outside, through `stat`; this is where it lives on the disk.

You can take a filesystem apart without risking one: make it inside a file. On `laptopthree` (progress lines left out):

```
$ truncate -s 512M fs.img
$ mkfs.ext4 fs.img
mke2fs 1.47.2 (1-Jan-2025)
Creating filesystem with 131072 4k blocks and 32768 inodes
Superblock backups stored on blocks:
	32768, 98304
Creating journal (4096 blocks): done
$ dumpe2fs -h fs.img | grep -E '^(Block size|Blocks per group|Inodes per group|Inode size|Flex block group size)'
Block size:               4096
Blocks per group:         32768
Inodes per group:         8192
Flex block group size:    16
Inode size:               256
$ dumpe2fs fs.img | sed -n '/^Group 0:/,/^Group 2:/p'
Group 0: (Blocks 0-32767) csum 0x0e17 [ITABLE_ZEROED]
  Primary superblock at 0, Group descriptors at 1-1
  Reserved GDT blocks at 2-64
  Block bitmap at 65 (+65), csum 0x66fa09f8
  Inode bitmap at 69 (+69), csum 0xbb856364
  Inode table at 73-584 (+73)
  ...
Group 1: (Blocks 32768-65535) csum 0x2e1c [INODE_UNINIT, ITABLE_ZEROED]
  Backup superblock at 32768, Group descriptors at 32769-32769
  Reserved GDT blocks at 32770-32832
  Block bitmap at 66 (bg #0 + 66), csum 0x363ceb31
  Inode bitmap at 70 (bg #0 + 70), csum 0x00000000
  Inode table at 585-1096 (bg #0 + 585)
  ...
```

The **superblock**, at byte 1 024 of the filesystem, describes the whole: block size, counts, features. The blocks are cut into **block groups** of 32 768 blocks, 128 MiB, because one 4 KiB **block bitmap**, a bit for each block saying used or free, covers 4 096 × 8 = 32 768 of them (`blocks.rst`). Each group also has an **inode bitmap** and an **inode table**: 8 192 inodes of 256 bytes, 512 blocks, 73 to 584. The **group descriptors** say where each group's bitmaps and table are, and how many blocks and inodes it has free. Copies of the superblock and descriptors sit in groups 1 and 3, in case the start of the disk is lost. And `flex_bg` packs the bitmaps and tables of 16 groups together: group 1's are in group 0, at 66, 70 and 585.

An inode number is all it takes to find an inode. Inode 19 is in group (19 − 1) / 8 192 = 0, entry 18 of its table: byte 18 × 256 = 4 608 of the table, so block 73 + {place_block}, offset {place_offset}. `debugfs -R "imap /j" fs.img` printed exactly that: `located at block 74, offset 0x0200`.
"#
        ))
        .text(
            r#"
**The block map.** An inode keeps 60 bytes, `i_block`, for finding the file's data. In ext2 and ext3 they are 15 block numbers of 4 bytes (`blockmap.rst`):

- 12 **direct** pointers: file blocks 0 to 11;
- one **indirect** block: a whole block of 1 024 more pointers, file blocks 12 to 1 035;
- one **double-indirect** block: 1 024 pointers to indirect blocks;
- one **triple-indirect** block: 1 024 pointers to double-indirect blocks.

ext4 still reads such files (`fs/ext4/indirect.c`). Make an ext2 image the same way, mount it, write 5 MiB, and ask `debugfs` for the map:

```
$ debugfs -R "stat /five" fs2.img
...
BLOCKS:
(0-11):2065-2076, (IND):2577, (12-15):2077-2080, (16-63):2608-2655, (64-127):2688-2751, (128-255):2816-2943, (256-511):3072-3327, (512-1035):3584-4107, (DIND):2578, (IND):2579, (1036-1279):4108-4351
TOTAL: 1283
```

1 280 data blocks and 3 of map: the indirect block for blocks 12 to 1 035, the double-indirect block, and one indirect block under it for 1 036 to 1 279. To read block 1 100, the kernel reads the inode, then block 2578, then 2579, and only then the data: two reads of map for one of data. The map has, as `ifork.rst` says, "neither a magic number nor a checksum", and a 1 GiB file written in one piece still needs a pointer for every one of its 262 144 blocks: "it is necessary to fill out a lot of mapping data even for a large contiguous file!"
"#,
        )
        .number(
            "maxfile",
            "With 4 KiB blocks and 4-byte block numbers, how many blocks can the block map address in all: the 12 direct pointers and the single, double and triple indirect trees together?",
            cap_blocks,
            "blocks",
            "1 074 791 436. A 4 KiB block holds 1 024 pointers of 4 bytes. So: 12 direct, 1 024 through the indirect block, 1 024² = 1 048 576 through the double-indirect block, and 1 024³ = 1 073 741 824 through the triple: 12 + 1 024 + 1 048 576 + 1 073 741 824 = 1 074 791 436 blocks, the number in `blocks.rst`'s table of limits. At 4 096 bytes each that is 4 402 345 721 856 bytes, about 4 TiB, the documentation's \"File Size, Block Maps\" for 4 KiB blocks.\n\nThe triple tree is nearly all of it: the first three parts together are about a thousandth of the fourth. The tempting 1 024³ alone forgets them; 15 × 1 024 treats every slot as one block of pointers. And note the cost: a full 4 TiB file needs over a billion pointers, more than 4 GB of map. On ext2, ext3, and ext4 without its `huge_file` feature, the inode's 32-bit count of 512-byte sectors caps a file lower, at just under 2 TiB (`ext4_max_bitmap_size` in `fs/ext4/super.c`); the image above has `huge_file`.",
        )
        .hint("A block of pointers holds 4 096 / 4 of them. Each level of indirection multiplies by that.")
        .text(
            r#"
**Extents.** ext4 replaces the map by an **extent tree** (`ifork.rst`). An **extent** says: file blocks from `ee_block`, `ee_len` of them, are on the disk from block `ee_start`. "Under the old scheme, allocating a contiguous run of 1,000 blocks requires an indirect block to map all 1,000 entries; with extents, the mapping is reduced to a single `struct ext4_extent` with `ee_len = 1000`." An extent is 12 bytes, and `ee_len` is a 16-bit field whose top bit (values above 32 768) marks an extent as allocated but not yet written: "the maximum length of a initialized extent is 32768 blocks" (`EXT_INIT_MAX_LEN` is `1UL << 15` in `fs/ext4/ext4_extents.h`), 128 MiB of 4 KiB blocks.

The inode's 60 bytes hold a 12-byte header (magic `0xF30A`, entries, maximum entries, depth) and four extents. A file of at most four extents needs no other block of map. A fifth moves the extents into a **leaf block** of their own, and the inode's four slots become **index entries** pointing at leaves: the tree has depth 1. A 4 KiB tree block holds (4 096 − 12) / 12 = 340 entries, and the 4 bytes left over take a checksum.

`filefrag -v` shows a file's extents through the FIEMAP call, without root. On `laptopthree`, in the image, a file of 100 MiB written at once, and a file `a` appended 64 KiB at a time with an `fsync` after each, in turn with another file `b`:

```
$ filefrag -v mnt/big
File size of mnt/big is 104857600 (25600 blocks of 4096 bytes)
 ext:     logical_offset:        physical_offset: length:   expected: flags:
   0:        0..   24575:      34816..     59391:  24576:
   1:    24576..   25599:      33792..     34815:   1024:      59392: last,eof
mnt/big: 2 extents found
$ filefrag -v mnt/a
File size of mnt/a is 524288 (128 blocks of 4096 bytes)
 ext:     logical_offset:        physical_offset: length:   expected: flags:
   0:        0..      15:       2159..      2174:     16:
   1:       16..      31:      32848..     32863:     16:       2175:
   2:       32..      63:      32896..     32927:     32:      32864:
   3:       64..     127:      32960..     33023:     64:      32928: last,eof
mnt/a: 4 extents found
```

25 600 blocks in two extents, against 25 600 pointers and 26 blocks of map in the old scheme. The file written in turns with another is in pieces, and the pieces grow, 16, 16, 32, 64: ext4 reserves room ahead of a file that keeps growing. The figure has no such reservation, which makes the cost of interleaving plain.
"#,
        )
        .figure(
            fig("jrnl-inode"),
            "A file grows by appends of the size you set, mapped by the block map or by extents. Alone, its appends take the next free blocks one after another; interleaved, another file appends the same amount after each of its appends. The model's choices: 4 KiB blocks, free space from block 2 000, every block of map taken from the free space where the file is, and no space reserved ahead. Top: the inode's 60 bytes; then the blocks of map outside it; then where the blocks lie. Pick a scheme or a pattern to start a new file.",
        )
        .goal(
            "dind",
            "With the block map, make the file exactly as long as the smallest file that needs the double-indirect block.",
            fig("jrnl-inode"),
            "scheme=map&blocks=1037",
            "1 037 blocks, 4 247 552 bytes. The 12 direct pointers and the indirect block's 1 024 cover blocks 0 to 1 035, 1 036 blocks. Block 1 036, the 1 037th, needs the double-indirect block and one indirect block under it: the map goes from 1 block to 3 at once, and reaching the last block now reads 2 blocks of map instead of 1.\n\nAppends of 1 024, 8, 4 and 1 blocks get there. At 1 036 blocks the figure still shows the double-indirect slot empty: one block short is the tempting answer for anyone who counts 12 + 1 024 as the first block of the next tree, rather than as the number of blocks before it.",
        )
        .hint("Count the blocks the direct pointers and the single indirect block cover together. The next block is the first that needs more.")
        .goal(
            "split",
            "Now with extents: append to the file until its extent tree no longer fits in the inode.",
            fig("jrnl-inode").set("scheme", "extents"),
            "scheme=extents&depth_at_least=1",
            "Pick \"interleaved\" and append five times. Each append of this file is followed by one of the other file, so its next append cannot continue its last extent: every append is a new extent. Four fit in the inode. The fifth sends all five into a leaf block of their own, the inode keeps one index entry pointing at it, and the tree's depth is 1: every lookup now reads one block of map before the data. A leaf holds 340 extents, so the depth stays 1 until 1 360 extents.\n\nWritten alone, the file stays one extent however you append, up to 32 768 blocks; then a second, and the tree splits only past four full extents, 131 072 blocks, 512 MiB. On `laptopthree` three files appended 16 KiB at a time in turn, with an `fsync` after each, reached depth 1 by the 64th round, despite ext4's reservations:\n\n```\n$ debugfs -R \"ex /log0\" fs.img\nLevel Entries       Logical        Physical Length Flags\n 0/ 1   1/  1     0 -   255  32833             256\n 1/ 1   1/  8     0 -     3   2191 -   2194      4\n 1/ 1   2/  8     4 -     7   2203 -   2206      4\n ...\n 1/ 1   8/  8   128 -   255  33408 -  33535    128\n```\n\nThis is why a log written by many writers at once on one filesystem fragments, and why preallocating with `fallocate` helps.",
        )
        .hint("What makes an append unable to continue the file's last extent? And how many extents fit in the inode?")
        .text(
            r#"
**The crash problem.** An append of two blocks to a file changes more than the two blocks. On `laptopthree` the journal (shown below) recorded what one such append changed besides the data: block 74 of the inode table (the inode's size and extent), block 65 (the block bitmap, two bits now set) and block 1 (the group descriptors, with the group's count of free blocks). Four places on the disk, and lesson 1 showed that a device may complete writes in any order and that a power cut can come between any two. If the inode is written and the bitmap is not, two files may later be given the same block; if the bitmap is written and the inode is not, a block is lost to everyone; if the inode is written and the data is not, the file shows whatever the blocks held before.

The old answer is **fsck**: after a crash, check everything. `e2fsck` on a fresh image:

```
$ e2fsck -fn fs.img
e2fsck 1.47.2 (1-Jan-2025)
Pass 1: Checking inodes, blocks, and sizes
Pass 2: Checking directory structure
Pass 3: Checking directory connectivity
Pass 4: Checking reference counts
Pass 5: Checking group summary information
fs.img: 12/32768 files (0.0% non-contiguous), 6385/131072 blocks
```

Its passes walk the inode tables, every directory and every group, whatever the crash touched: its time grows with the size of the filesystem and the number of files in it, not with the size of the damage. On a large disk full of files that is a long wait before the machine is back.

The newer answer is a **journal**, a write-ahead log (`journal.rst`; jbd2 is ext4's). Before changing blocks in place, the filesystem writes their new contents to a reserved area, then a **commit** block; only then does it write them to their homes, the **checkpoint**. After a crash, **replay** copies every transaction that has a commit block to the homes again and drops the rest: "If there is no commit record (or the checksums don't match), the transaction will be discarded during replay." Recovery reads the journal, not the disk. A jbd2 transaction is a **descriptor** block (type 1) listing the blocks that follow, the blocks themselves, and the commit (type 2); every block of jbd2's own (the descriptor, the commit, a revoke block, the journal's superblock) starts with the magic number `0xC03B3998`; the logged copies are written verbatim, and one that happens to start with the magic has those four bytes zeroed and an "escaped" flag set in its tag. `fs/jbd2/commit.c` sends the commit block (with barriers, the default) with `REQ_PREFLUSH | REQ_FUA`, so that it reaches the medium only after everything before it, and is durable when it completes. A transaction commits at the latest every 5 seconds (`JBD2_DEFAULT_MAX_COMMIT_AGE`; the mount option `commit=` changes it), or when `fsync` asks for it.
"#,
        )
        .text(
            r#"
**Three data modes.** The journal always holds the metadata. What happens to the file's data is the mount option `data=` (`admin-guide/ext4.rst`):

- `data=journal`: "All data are committed into the journal prior to being written into the main file system." `journal.rst`: "This is slower but safest." Every data block is written twice.
- `data=ordered`, the default: "All data are forced directly out to the main file system prior to its metadata being committed to the journal." In `commit.c`, phase 2a submits the data, phase 2b writes the metadata to the log, and the commit block waits for the data to finish.
- `data=writeback`: "Data ordering is not preserved, data may be written into the main file system after its metadata has been committed to the journal." And: "A crash+recovery can cause incorrect data to appear in files which were written shortly before the crash."

Ordered mode can also take **fast commits**, if the filesystem was made with them: instead of whole metadata blocks it logs "the minimal delta needed to recreate the affected metadata", falling back to a full commit when it must.

Here is the journal after three appends of 8 KiB to one file, each with an `fsync`, in the image mounted `data=ordered` (`debugfs -R "logdump -a"` on a copy of the image, block lines only):

```
Found expected sequence 328, type 1 (descriptor block) at block 1841
  FS block 74 logged at journal block 1842 (flags 0x0)
  FS block 65 logged at journal block 1843 (flags 0x2)
  FS block 1 logged at journal block 1844 (flags 0xa)
Found expected sequence 328, type 2 (commit block) at block 1845
```

Each append: a descriptor, the three metadata blocks, a commit; five blocks, 20 KiB of journal, while the 8 KiB of data went straight to its home. The device's own counters (`/sys/block/loop0/stat`) agreed, for each of 20 such appends: 3 write requests and 56 sectors, 28 KiB: the data, the journal blocks, the commit. The same counters gave the same for `data=writeback`: `fsync` writes and waits for the data before it commits (`ext4_sync_file` in `fs/ext4/fsync.c`), so the modes differ only for data that was not synced. In `data=journal` the counters gave 4 requests and 72 sectors, 36 KiB, per fsync: the 28 KiB transaction, then the 8 KiB of data written to its home within the same fsync, because ext4's writeback in this mode commits first and then writes the pages to their places (`ext4_do_writepages` in `fs/ext4/inode.c`: "we commit transaction here and run the writeback loop to checkpoint them"). Why that took 4 requests and not 3 was not established.
"#,
        )
        .figure(
            fig("jrnl-crash"),
            "An append of two blocks to a file of one block, the new blocks taken from a deleted file whose old bytes are still in them. Each row is one write to the disk, in the order the mode sends them: the data to its place, copies into the journal, the commit block, the checkpoint to the homes, and, in writeback mode without fsync, the data last, when the flusher writes it 30 s after the append. The model allocates the blocks when the append is written, as ext4 does with `nodelalloc`, writes one block at a time, and checkpoints before the flusher runs; it models writeback mode without ext4's default protection of new blocks as unwritten, as with `nodelalloc`. Without fsync the commit comes from the 5 s timer. Slide the crash; with replay on, the right shows the disk after the journal is replayed, with it off, what the home locations hold at the crash.",
        )
        .goal(
            "foreign",
            "Make a crash leave another file's old bytes in this file, after the journal is replayed.",
            fig("jrnl-crash"),
            "mode=writeback&replay=1&verdict=foreign",
            "`data=writeback` without fsync, and a crash after the commit block (write 5) and before the flusher has written both data blocks: anywhere from 5 to 9 writes. The journal holds a committed transaction, so replay brings the inode, the bitmap and the group descriptor up to date: the file is 12 KiB and its last two blocks are the new ones. But their contents were never written: they hold what the deleted file left there. The metadata is consistent and the data is someone else's, which no fsck can see.\n\nWith fsync on, writeback sends the data first, like ordered, and no crash point shows foreign bytes. Ordered mode never shows them: the data is on the disk before the commit that points to it. On `laptopthree` this was run for real, below.",
        )
        .hint("Which mode lets the commit reach the disk before the data it points to?")
        .goal(
            "lostappend",
            "In `data=ordered`, find the latest crash after which the append is lost entirely, once the journal is replayed.",
            fig("jrnl-crash").set("mode", "ordered"),
            "mode=ordered&replay=1&verdict=old&latest=1",
            "After 6 writes: both data blocks and the three journal copies are on the disk, and only the commit block is missing. Replay finds a transaction without a commit and drops it, so the inode still says 4 KiB and the bitmap still calls the two blocks free. The data blocks were written, but nothing points to them: no harm, and the next file to get them overwrites them. One write later, the commit is there, and replay makes the append whole.\n\nThis is allowed because nobody was promised anything: without fsync the program was told nothing, and with fsync on, `fsync` has not returned. A filesystem only owes you what it has acknowledged; the journal's promise is that you get the state of one commit or the next, never a mixture. Turn replay off at 8 writes, after the first checkpoint: the bitmap is new and the inode old, the mixture fsck would have to repair, and replay is what spares it.",
        )
        .hint("Replay keeps a transaction only if its commit block is on the disk.")
        .text(
            r#"
**The same crashes, for real.** A crash can be simulated without pulling a plug: copy the image file while it is mounted. The copy holds exactly what the loop device had written, as a disk would after a power cut; `e2fsck -fy` on the copy replays its journal, and `debugfs -R "cat /new"` reads a file out of it. On `laptopthree`, mounted with `nodelalloc` so that blocks are allocated at `write`, as in the figure: write a file of 4 MiB of `S`, `sync`, delete it, `sync`, then write a new file of 4 MiB of `N` with no fsync, wait 7 seconds (past the 5 s commit, well before the 30 s flusher), copy:

```
=== data=writeback,nodelalloc: a deleted file's blocks reused by a new file, image copied 7 s later
--- data=writeback: features of the copy: needs_recovery
crash.img: recovering journal
4194304 bytes: S x 4128768, \0 x 65536
=== data=ordered,nodelalloc: a deleted file's blocks reused by a new file, image copied 7 s later
--- data=ordered: features of the copy: needs_recovery
crash.img: recovering journal
4194304 bytes: N x 4194304
```

In writeback mode the new file, after recovery, is 4 MiB long and holds the deleted file's `S` (and 64 KiB of zeros, blocks the deleted file had not used): the foreign bytes of the figure. In ordered mode the same sequence gives the new file whole. `needs_recovery` is the superblock's flag that a journal has transactions to replay.

With ext4's defaults, new blocks are recorded as unwritten until their data is on the disk, which closes this window for appends; that is why the run used `nodelalloc`. `admin-guide/ext4.rst` still warns that writeback mode "can potentially leave stale data exposed in recently written files in case of an unclean shutdown".
"#,
        )
        .number(
            "jbytes",
            "The same append of two 4 KiB blocks, with fsync, in `data=journal`. The transaction holds a descriptor, the same three metadata blocks as in ordered mode, the data, and a commit. How many KiB does one append put into the journal?",
            28.0,
            "KiB",
            "28 KiB: a descriptor, 3 metadata blocks, 2 data blocks and a commit, 7 blocks of 4 KiB. `logdump` on `laptopthree` showed exactly that: descriptor at journal block 1881, FS blocks 74, 65, 1, 2243 and 2244, commit at 1887. Ordered mode puts 20 KiB in the journal and the data at home, 28 KiB in all at fsync; journal mode puts 28 KiB in the journal and writes the data home a second time, here within the same fsync: 36 KiB, as the counters showed.\n\nThe checkpoint is cheaper than it looks for the metadata: blocks 74, 65 and 1 were logged by every one of the appends, and only their last version need go home once. For the data it is not: journal mode writes every byte twice. The tempting 8 KiB counts only the data, and 20 KiB only the metadata transaction of ordered mode.",
        )
        .hint("List the blocks of one transaction: what ordered mode logs, plus what journal mode adds.")
        .text(
            r#"
**Delayed allocation.** By default ext4 does not choose a file's blocks at `write` at all. `allocators.rst`: "when a file needs more blocks to absorb file writes, the filesystem defers deciding the exact placement on the disk until all the dirty buffers are being written out to disk", so that it can place large runs together. It has a cost after a crash. A file whose blocks are not yet allocated has, on the disk, a size of what is allocated. On `laptopthree`, a file replaced the quick way, write `cfg.new`, `rename` it over `cfg`, no fsync, the image copied 7 s later:

```
=== replace by rename without fsync, noauto_da_alloc; image copied 7 s later
crash.img: recovering journal
0 bytes:
=== the same with auto_da_alloc (the default)
crash.img: recovering journal
8192 bytes: N x 8192
```

The commit recorded the rename, but the data was still waiting for the flusher: `cfg` came back empty, and the old version was gone. ext4's `auto_da_alloc`, on unless you turn it off, exists for exactly this: "Many broken applications don't use fsync() when replacing existing files via patterns such as ... rename("foo.new", "foo")", and with it ext4 forces the new file's data out before the commit that holds the rename. It acts on a rename over an existing file and on a file truncated to zero and closed. A kindness of one filesystem, not a promise of the interface.

**Two other designs.** XFS keeps metadata in a write-ahead log too ("XFS uses Write Ahead Logging for ensuring changes to the filesystem metadata are atomic and recoverable", `xfs-delayed-logging-design.rst`), with extents and the disk split into allocation groups that are managed side by side; `admin-guide/ext4.rst` likens ext4's writeback mode to XFS's default. Btrfs and ZFS are **copy-on-write**: they never overwrite a block in place. A change is written to new blocks, then the pointers above it, up to a new root, and the switch to the new root is the commit; the old tree stays whole until then, so the main tree never needs repair; what programs fsync'ed since the last commit is kept in a small separate log (Btrfs's log tree, replayed at mount; ZFS's intent log, which "satisfies POSIX requirements for synchronous transactions", `zpoolconcepts(7)`). Both checksum data as well as metadata (`btrfs.rst`: "Checksums on data and metadata"; OpenZFS: "The block checksum is calculated when the block is written", and checked when it is read). ext4's `metadata_csum` covers only metadata (`checksums.rst`): a data block that the disk returns silently corrupted, or that was written to the wrong place, reaches your program from ext4 unnoticed, while ZFS sees the mismatch and, with a second copy, repairs it.
"#,
        )
        .text(
            r#"
**What fsync promises.** `fsync(2)`: it "transfers ("flushes") all modified in-core data of ... the file ... to the disk device ... This includes writing through or flushing a disk cache if present. The call blocks until the device reports that the transfer has completed." It also flushes the file's metadata. But: "Calling fsync() does not necessarily ensure that the entry in the directory containing the file has also reached disk. For that an explicit fsync() on a file descriptor for the directory is also needed." A file's name is data of its directory.

- `fdatasync` "does not flush modified metadata unless that metadata is needed in order to allow a subsequent data retrieval to be correctly handled": a changed modification time is left, a changed size is not.
- `O_DSYNC` and `O_SYNC` on `open` make every `write` behave "as though each write(2) was followed by a call to" `fdatasync` or `fsync` respectively.
- `O_DIRECT` skips the page cache: the data goes from your buffer to the device. It "may impose alignment restrictions on the length and address of user-space buffers and the file offset of I/Os" (`open(2)`, NOTES; since Linux 6.1 `statx` with `STATX_DIOALIGN` reports them, and a block device's logical block size, 512 bytes on `laptopthree`'s NVMe drive, is the usual unit). It is not durability: "To guarantee synchronous I/O, O_SYNC must be used in addition to O_DIRECT", since the file's metadata and the drive's cache are not covered.

A Python script on `laptopthree` wrote 64 MiB in 1 MiB writes four ways, each ending with an `fsync` so that all four end durable, in a folder on the laptop's own ext4 root (`commit` at its default, a drive with `write_cache: write back`); median of three runs, `time.monotonic()`, from an `mmap` buffer, which is page-aligned as `O_DIRECT` needs (the script's rate column is left out):

```
buffered    65 calls  writes done     8.9 ms  durable    37.0 ms
fsync-each 129 calls  writes done   269.6 ms  durable   269.8 ms
direct      65 calls  writes done    23.9 ms  durable    28.0 ms
dsync       65 calls  writes done   299.3 ms  durable   299.5 ms
```

On this drive, about: buffered `write`s return in 9 ms, having only copied into memory, and the data is durable 28 ms later at the one `fsync`. An `fsync` after every 1 MiB, or `O_DSYNC`, costs seven to eight times as long: 64 waits for the device and its cache flush instead of one. `O_DIRECT` skipped the copy and was quickest, and its final `fsync` still had metadata and a cache flush to do. The order is the lesson, not the milliseconds: they are one laptop's, on one evening.
"#,
        )
        .choice(
            "dirsync",
            "A training job creates `/data/run7/step1000.ckpt`, writes it, calls `fsync` on it, which returns 0, and records in its log that the checkpoint is safe. The machine then loses power. According to `fsync(2)`, what may be missing after the reboot?",
            &[
                "The name `step1000.ckpt` in `/data/run7`: the directory entry",
                "The data of the file, although `fsync` returned 0",
                "The file's size: `fsync` covers data, and only `fdatasync` covers the size",
                "Nothing: an `fsync` of a new file covers its directory entry",
            ],
            0,
            "The directory entry. `fsync` makes the file's data and its own metadata durable; the entry that names it is data of `/data/run7`, and the man page says outright that it needs \"an explicit fsync() on a file descriptor for the directory\". Open the directory with `O_RDONLY` and `fsync` that descriptor. On ext4 with its journal the entry usually survives anyway, because the commit that `fsync` forces holds every metadata change made before it, the creation included; the interface does not promise that, and a program that relies on it relies on one filesystem.\n\nThe data is the one thing `fsync` returning 0 does promise. The size is metadata that `fsync` flushes, and that even `fdatasync` flushes, since a read needs it. The last option is the assumption the man page warns against.",
        )
        .text(
            r#"
**Replacing a file.** Overwriting a file in place cannot be done safely: between the truncation and the last byte there is a moment when the file is neither old nor new. The recipe that can be, in Python:

```python
import os

def replace(path, data):
    tmp = path + ".tmp"
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o644)
    try:
        os.write(fd, data)      # a real one loops until all of data is written
        os.fsync(fd)            # raises OSError on EIO: stop, the old file stays
    finally:
        os.close(fd)
    os.rename(tmp, path)        # readers see the old file or the new, never neither
    dfd = os.open(os.path.dirname(path) or ".", os.O_RDONLY)
    try:
        os.fsync(dfd)           # the rename itself is now on the disk
    finally:
        os.close(dfd)
```

`rename(2)`: if the new name "already exists, it will be atomically replaced, so that there is no point at which another process attempting to access newpath will find it missing." That is atomic for other processes; for a crash, the rename must reach the disk after the data, which is what the first `fsync` is for, and the last makes the rename durable before you say so. A `torch.save` straight to the final name is an overwrite in place.

Pillai et al., "All File Systems Are Not Created Equal" (OSDI 2014), analysed eleven widely used systems, databases, key-value stores, version control and others, with a tool that explores the crash states their writes can leave under an abstract model of what filesystems allow, and found "a total of 60 vulnerabilities, many of which lead to severe consequences": update protocols that leave out one of these steps and are saved only by the filesystem they happened to be tested on.
"#,
        )
        .figure(
            fig("jrnl-replace"),
            "A configuration file `cfg` is replaced by one of five recipes. Each row is a call of the program or an event of the kernel, in order; the crash comes after the row you set, and the right says what `cfg` holds after the reboot and what the program had said. The model follows ext4 in `data=ordered` with delayed allocation and `noauto_da_alloc`: a block is allocated only when its data is written out, and a commit records a file's size only as far as its allocated blocks. The model's choice of timing is the worst for the program: the journal's timer commits after every call but the last. A failing fsync returns EIO without committing; the pages are marked clean and keep the new text, and the next commit records blocks that were never written (zeros on v7.0, whose default `dioread_nolock` leaves them marked unwritten; the old disk contents on the 5.2 kernel Rebello et al. tested).",
        )
        .goal(
            "weakest",
            "With no fsync errors, find the weakest of the five recipes that leaves `cfg` whole, the old text or the new, whatever the crash point.",
            fig("jrnl-replace"),
            "recipe=temp-fsync-rename&errors=0&always=1",
            "Write a temporary file, fsync it, rename: whole at all 8 crash points. The data is on the disk before any commit can record the rename, so `cfg` names either the old inode or a new one whose data is complete.\n\nThe weaker ones each have a gap. The overwrite, and the overwrite followed by fsync, empty the file at the first commit after the truncation, before the new data is allocated. Temporary file and rename without fsync leaves `cfg` empty after the commit that records the rename and before the flusher's data is committed: the 0-byte file of the run above. The full recipe adds the fsync of the directory, and it buys durability, not wholeness: under the weaker recipe a crash after \"saved\" and before the next commit brings back the old text, whole, after the program had said the new one was saved. Turn on the fsync error, though, and the temporary-file recipe that ignores fsync's result renames a file whose blocks were never written over `cfg`, and the timer's next commit makes that durable: whole at 7 of 8 points. Only the full recipe, which checks and stops, is whole at every point then.",
        )
        .hint("Look for the recipes whose rename can reach the disk before the new file's data.")
        .text(
            r#"
**When fsync fails.** In 2018 PostgreSQL's developers found that their database could lose data after an `fsync` error (the PostgreSQL wiki's page "Fsync Errors" calls it "fsyncgate 2018"). PostgreSQL retried a failed `fsync`, and the retry succeeded, without the data ever reaching the disk: the kernel had dropped the failed pages' dirty state with the error. `fsync(2)`: "Since Linux 4.13, errors from write-back will be reported to all file descriptors that might have written the data which triggered the error", but each error is reported once to each file descriptor open at the time. The fix in PostgreSQL 12, backpatched to 9.4, was to stop: "PostgreSQL will now PANIC on fsync() failure", and recover from its write-ahead log at restart.

Rebello et al., "Can Applications Recover from fsync Failures?" (USENIX ATC 2020) injected failed block writes under ext4, XFS and Btrfs. "Pages are always marked clean": a second `fsync` has nothing left to write. What the clean pages hold differs: "ext4 and XFS contain the latest copy in memory while Btrfs reverts to the previous consistent state". So on ext4 and XFS a reader sees the new data until the page is evicted, then what is on the disk. The failing `fsync` itself does not commit (in `ext4_sync_file`, an error from writing the data skips the journal commit; the paper: "ext4 does not write the metadata to the journal"), but in ext4's ordered mode the next commit records the allocation anyway, leaving the file pointing at blocks whose write failed: on the 5.2 kernel they tested, "the on-disk file contains a non-overwritten block where it was supposed to contain the data"; on v7.0 with its default `dioread_nolock`, those blocks stay marked unwritten ("Do not convert the unwritten extents if data writeback fails, or stale data may be exposed", `fs/ext4/page-io.c`) and read back as zeros. Their finding on ext4's journal mode is headed "Ext4 data mode provides a false sense of durability". None of the five applications they studied handled every case.
"#,
        )
        .multi(
            "retry",
            "A program's `fsync` on ext4 returns `EIO`. Which of these hold?",
            &[
                "The failed pages stay dirty in the page cache, so a second `fsync` writes them again",
                "The pages are marked clean but keep the new data, so a reader sees it until they are evicted",
                "A second `fsync` can return 0 without that data being on the disk",
                "PostgreSQL now retries `fsync` until it succeeds",
                "PostgreSQL now stops with a PANIC and recovers from its write-ahead log",
            ],
            &[1, 2, 4],
            "The second, third and fifth. After a failed write-back the kernel marks the pages clean (\"pages are always marked clean\", in all three filesystems Rebello et al. tested), and on ext4 they keep the latest write, so the program, and any reader, sees data that is not on the disk. A second `fsync` finds nothing dirty and returns 0: the error was reported once to each descriptor. That is exactly how PostgreSQL lost data until 2018, and why it now PANICs and replays its log from the last checkpoint it knows is durable.\n\nThe first option is what PostgreSQL assumed; the fourth is what it used to do. A program that must not lose data treats a failed `fsync` as \"this file's recent writes are lost\" and rebuilds them from something it trusts.",
        )
        .text(&format!(
            r#"
**The page cache between.** *Virtual memory and the page cache* showed that `write` returns once the data is in memory. How long it stays there is set in `/proc/sys/vm` (`admin-guide/sysctl/vm.rst`). On this server and on `laptopthree` alike:

```
$ for f in dirty_background_ratio dirty_ratio dirty_expire_centisecs dirty_writeback_centisecs; do echo "$f: $(cat /proc/sys/vm/$f)"; done
dirty_background_ratio: 10
dirty_ratio: 20
dirty_expire_centisecs: 3000
dirty_writeback_centisecs: 500
```

- `dirty_background_ratio`: the share "of total available memory that contains free pages and reclaimable pages" at which "the background kernel flusher threads will start writing out dirty data".
- `dirty_ratio`: the share at which "a process which is generating disk writes will itself start writing out dirty data": the writer is held back.
- `dirty_expire_centisecs`: "Data which has been dirty in-memory for longer than this interval will be written out next time a flusher thread wakes up": 30 s.
- `dirty_writeback_centisecs`: how often the flushers wake, 5 s.

The kernel turns the ratios into pages in `/proc/vmstat`: on `laptopthree`, with 32 GB, `nr_dirty_background_threshold` was 789 081 and `nr_dirty_threshold` 1 580 092, {} and {} GiB. A Python script there wrote 1 GiB without `fsync` and read `/proc/meminfo` every second: `write` returned after 0.15 s with `Dirty` at 1 026 MiB, and `Dirty` stayed there, under the background threshold, for 33 s, then fell to 305 MiB at 34 s and to 1 MiB at 35 s. For half a minute a gigabyte existed only in memory. The journal's timer is separate: metadata commits every 5 s by default; this server mounts its root with `commit=30` (lesson 1's `findmnt`), and `admin-guide/ext4.rst` warns that "due to delayed allocation even older data can be lost on power failure since writeback of those data begins only after time set in /proc/sys/vm/dirty_expire_centisecs."

A last word on the other way to write: **io_uring**, "a Linux-specific API for asynchronous I/O", which "gets its name from ring buffers which are shared between user space and kernel space" (`io_uring(7)`): a submission ring and a completion ring, as NVMe's queues in lesson 1, so that a program keeps many reads, writes and fsyncs in flight with few system calls. It changes how many requests wait at once, not what any of them promises.
"#,
            tidy(bg, 1),
            tidy(hard, 1),
        ))
        .about(
            "atrisk",
            "On `laptopthree`, a logger appends 20 MB a second to a file and never calls `fsync`. Nothing else writes. At the worst moment, how many MB of its log exist only in memory, so that a power cut would take them? Use the settings above.",
            650.0,
            60.0,
            "MB",
            "About 600 to 700 MB. 20 MB a second is far under the background threshold's 3 GiB, so the flusher does not start early. The kernel times dirtiness per file, from when it first became dirty (`dirtied_when`, `fs/fs-writeback.c`): after 30 s, at the flusher's next 5 s wake-up, it writes all of the file's dirty pages, so up to 30 to 35 s of writes are in memory only: 20 × 30 = 600 to 20 × 35 = 700 MB. The 1 GiB run on the same laptop behaved so: dirty for 33 s, gone by 35.\n\nThe tempting answers use the ratios: 10% of 32 GB is 3.2 GB, but the background threshold only matters for a writer that fills it within 30 s, faster than about 100 MB a second here. And 5 s, the journal's commit, is when metadata becomes durable, not data. For a checkpoint, the same reasoning says a rank's 244 MB shard written without fsync is at risk for half a minute after the last byte.",
        )
        .hint("The background threshold is gigabytes away. What, then, decides when the flusher writes a page out?")
        .text(
            "**What you can do now**

- Read a filesystem's layout from `mkfs.ext4` and `dumpe2fs`: block groups, bitmaps, inode tables, and where an inode number lives.
- Find a file's blocks through the block map or the extent tree, compute the block map's limit, and say when an extent tree grows a level, from `filefrag -v` and `debugfs`.
- Follow an append through jbd2: descriptor, logged blocks, commit, checkpoint, replay; and predict what a crash leaves under `data=journal`, `ordered` and `writeback`, including another file's bytes.
- Say what `fsync`, `fdatasync`, `O_SYNC`, `O_DSYNC` and `O_DIRECT` promise, and replace a file with write, fsync, rename and fsync of the directory, checking each result.
- Treat a failed `fsync` as lost data, and compute how much buffered data a crash can take from the dirty-page settings.

Next: many disks as one, with RAID and erasure coding.",
        )
}

// What the figures share.

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// Whether `want` names the switch's state ("1" or "0").
fn flag(want: &str, have: bool) -> bool {
    matches!(want, "0" | "1") && (want == "1") == have
}

/// `value` rounded to `places`, without trailing zeros.
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn tidy(value: f64, places: usize) -> String {
    let scale = 10_f64.powi(places as i32);
    let value = (value * scale).round() / scale;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// A count of blocks, grouped.
fn blocks_label(n: u64) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { "block" } else { "blocks" }
    )
}

// Block map against extents: jrnl-inode.

/// The model's first free block.
const FIRST_FREE: u64 = 2000;
/// The append sizes the slider offers, in blocks.
const APPENDS: [u64; 11] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512, 1024];

/// How the file's blocks are found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scheme {
    Map,
    Extents,
}

impl Scheme {
    fn key(self) -> &'static str {
        match self {
            Self::Map => "map",
            Self::Extents => "extents",
        }
    }
}

/// Blocks of the block map a file of `n` blocks needs: indirect,
/// double-indirect and triple-indirect blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
struct MapMeta {
    ind: u64,
    dind: u64,
    tind: u64,
}

impl MapMeta {
    fn of(n: u64) -> Self {
        let mut m = Self::default();
        if n > DIRECT {
            m.ind += 1;
        }
        let double = n.saturating_sub(DIRECT + PTRS).min(PTRS * PTRS);
        if double > 0 {
            m.dind += 1;
            m.ind += double.div_ceil(PTRS);
        }
        let triple = n.saturating_sub(DIRECT + PTRS + PTRS * PTRS);
        if triple > 0 {
            m.tind += 1;
            m.dind += triple.div_ceil(PTRS * PTRS);
            m.ind += triple.div_ceil(PTRS);
        }
        m
    }

    fn total(self) -> u64 {
        self.ind + self.dind + self.tind
    }
}

/// Blocks of map read, after the inode, to reach file block `b`.
fn map_reads(b: u64) -> u64 {
    if b < DIRECT {
        0
    } else if b < DIRECT + PTRS {
        1
    } else if b < DIRECT + PTRS + PTRS * PTRS {
        2
    } else {
        3
    }
}

/// Extents in `inode`, depth of the tree and tree blocks outside the
/// inode, for `extents` extents.
fn tree_of(extents: u64) -> (u64, u64) {
    if extents <= IN_INODE {
        return (0, 0);
    }
    let leaves = extents.div_ceil(per_tree_block());
    if leaves <= IN_INODE {
        (1, leaves)
    } else {
        (2, leaves + leaves.div_ceil(per_tree_block()))
    }
}

/// What a stretch of the disk holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    File,
    Other,
    Map,
}

/// A run of physical blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    start: u64,
    len: u64,
    owner: Owner,
}

/// A file mapped by the block map or by extents.
#[derive(Clone, Debug)]
pub struct Inode {
    scheme: Scheme,
    interleaved: bool,
    /// Index into [`APPENDS`].
    size: usize,
    /// The file's length in blocks.
    blocks: u64,
    /// The disk from [`FIRST_FREE`], in runs, in order.
    disk: Vec<Run>,
    /// The file's data runs, in file order (physically contiguous each).
    data: Vec<(u64, u64)>,
    /// Blocks of map outside the inode so far.
    meta: u64,
    next_free: u64,
    appends: u32,
}

impl Inode {
    pub fn new(spec: &FigureSpec) -> Self {
        let scheme = if spec.text("scheme", "map") == "extents" {
            Scheme::Extents
        } else {
            Scheme::Map
        };
        let size = APPENDS
            .iter()
            .position(|&a| i64::try_from(a).is_ok_and(|a| a == spec.whole("size", 1024)))
            .unwrap_or(10);
        let mut f = Self {
            scheme,
            interleaved: spec.text("pattern", "alone") == "interleaved",
            size,
            blocks: 0,
            disk: Vec::new(),
            data: Vec::new(),
            meta: 0,
            next_free: FIRST_FREE,
            appends: 0,
        };
        f.reset();
        f
    }

    fn reset(&mut self) {
        self.blocks = 0;
        self.disk.clear();
        self.data.clear();
        self.meta = 0;
        self.next_free = FIRST_FREE;
        self.appends = 0;
    }

    /// Takes `n` free blocks for `owner`.
    fn take(&mut self, n: u64, owner: Owner) -> u64 {
        let start = self.next_free;
        self.next_free += n;
        match self.disk.last_mut() {
            Some(last) if last.owner == owner && last.start + last.len == start => last.len += n,
            _ => self.disk.push(Run {
                start,
                len: n,
                owner,
            }),
        }
        start
    }

    /// One data block of the file at the next free block.
    fn take_data(&mut self) {
        let p = self.take(1, Owner::File);
        match self.data.last_mut() {
            Some(last) if last.0 + last.1 == p => last.1 += 1,
            _ => self.data.push((p, 1)),
        }
        self.blocks += 1;
    }

    /// Extents the file's data needs: one per run, more for runs longer
    /// than an extent may be.
    fn extents(&self) -> u64 {
        self.data
            .iter()
            .map(|&(_, len)| len.div_ceil(EXT_MAX))
            .sum()
    }

    fn depth(&self) -> u64 {
        match self.scheme {
            Scheme::Map => 0,
            Scheme::Extents => tree_of(self.extents()).0,
        }
    }

    /// Blocks of map read, after the inode, to reach the last block.
    fn reads_to_last(&self) -> u64 {
        match self.scheme {
            Scheme::Map => self.blocks.checked_sub(1).map_or(0, map_reads),
            Scheme::Extents => self.depth(),
        }
    }

    fn append(&mut self) {
        let n = APPENDS[self.size];
        for _ in 0..n {
            if self.scheme == Scheme::Map {
                let need = MapMeta::of(self.blocks + 1).total();
                if need > self.meta {
                    self.take(need - self.meta, Owner::Map);
                    self.meta = need;
                }
            }
            self.take_data();
        }
        if self.scheme == Scheme::Extents {
            let need = tree_of(self.extents()).1;
            if need > self.meta {
                self.take(need - self.meta, Owner::Map);
                self.meta = need;
            }
        }
        if self.interleaved {
            self.take(n, Owner::Other);
        }
        self.appends += 1;
    }

    fn describe(&self) -> String {
        match self.scheme {
            Scheme::Map => {
                let m = MapMeta::of(self.blocks);
                if m.total() == 0 {
                    "no block of map: the direct pointers suffice".to_owned()
                } else {
                    format!(
                        "{} of map: {} indirect, {} double, {} triple",
                        counted(usize::try_from(m.total()).unwrap_or(0), "block", "blocks"),
                        m.ind,
                        m.dind,
                        m.tind
                    )
                }
            }
            Scheme::Extents => {
                let (depth, blocks) = tree_of(self.extents());
                if depth == 0 {
                    "no block of map: the extents fit in the inode".to_owned()
                } else {
                    format!(
                        "{} of map, the tree at depth {depth}",
                        counted(usize::try_from(blocks).unwrap_or(0), "block", "blocks")
                    )
                }
            }
        }
    }

    fn draw_inode(&self, svg: &mut Svg) {
        svg.text(
            (8.0, 36.0),
            "lf-tiny lf-muted",
            "The inode's 60 bytes of block numbers (i_block)",
        );
        match self.scheme {
            Scheme::Map => {
                let m = MapMeta::of(self.blocks);
                let used = self.blocks.min(DIRECT);
                svg.rect(
                    (8.0, 42.0, 170.0, 36.0),
                    3.0,
                    if used > 0 { "lf-c2" } else { "lf-box" },
                );
                svg.text((93.0, 57.0), "lf-mid lf-small", "12 direct pointers");
                svg.text(
                    (93.0, 72.0),
                    "lf-mid lf-tiny",
                    &format!("{used} of 12 used"),
                );
                for (i, (name, on)) in [
                    ("indirect", self.blocks > DIRECT),
                    ("double", m.dind > 0),
                    ("triple", m.tind > 0),
                ]
                .into_iter()
                .enumerate()
                {
                    #[allow(clippy::cast_precision_loss)]
                    let x = 184.0 + i as f64 * 70.0;
                    svg.rect(
                        (x, 42.0, 66.0, 36.0),
                        3.0,
                        if on { "lf-on" } else { "lf-box" },
                    );
                    let class = if on {
                        "lf-mid lf-tiny lf-on-ink"
                    } else {
                        "lf-mid lf-tiny lf-muted"
                    };
                    svg.text((x + 33.0, 57.0), class, name);
                    svg.text((x + 33.0, 72.0), class, if on { "in use" } else { "empty" });
                }
            }
            Scheme::Extents => {
                let depth = self.depth();
                svg.rect((8.0, 42.0, 80.0, 36.0), 3.0, "lf-box");
                svg.text((48.0, 57.0), "lf-mid lf-tiny", "header");
                svg.text((48.0, 72.0), "lf-mid lf-tiny", &format!("depth {depth}"));
                let leaves = tree_of(self.extents()).1;
                for slot in 0..4u64 {
                    #[allow(clippy::cast_precision_loss)]
                    let x = 94.0 + slot as f64 * 75.0;
                    let (fill, top, bottom) = if depth == 0 {
                        match self.extent_at(slot) {
                            Some((first, len)) => (
                                "lf-c2",
                                format!("from {}", grouped(u128::from(first))),
                                format!("{} long", grouped(u128::from(len))),
                            ),
                            None => ("lf-box", "extent".to_owned(), "empty".to_owned()),
                        }
                    } else if slot < leaves.min(IN_INODE) {
                        ("lf-c4", "index".to_owned(), format!("to tree {}", slot + 1))
                    } else {
                        ("lf-box", "index".to_owned(), "empty".to_owned())
                    };
                    svg.rect((x, 42.0, 71.0, 36.0), 3.0, fill);
                    svg.text((x + 35.5, 57.0), "lf-mid lf-tiny", &top);
                    svg.text((x + 35.5, 72.0), "lf-mid lf-tiny", &bottom);
                }
            }
        }
    }

    /// The `slot`th extent: its first file block and length.
    fn extent_at(&self, slot: u64) -> Option<(u64, u64)> {
        let mut first = 0;
        let mut i = 0;
        for &(_, len) in &self.data {
            let mut left = len;
            while left > 0 {
                let piece = left.min(EXT_MAX);
                if i == slot {
                    return Some((first, piece));
                }
                first += piece;
                left -= piece;
                i += 1;
            }
        }
        None
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw_disk(&self, svg: &mut Svg) {
        let end = self.next_free.max(FIRST_FREE + 64);
        let span = (end - FIRST_FREE) as f64;
        svg.text(
            (8.0, 140.0),
            "lf-tiny lf-muted",
            &format!(
                "The disk from block {} to {}",
                grouped(u128::from(FIRST_FREE)),
                grouped(u128::from(end))
            ),
        );
        svg.rect((8.0, 146.0, 384.0, 22.0), 2.0, "lf-box");
        for run in &self.disk {
            let x = 8.0 + 384.0 * (run.start - FIRST_FREE) as f64 / span;
            let w = (384.0 * run.len as f64 / span).max(1.0);
            let class = match run.owner {
                Owner::File => "lf-c2",
                Owner::Other => "lf-c5",
                Owner::Map => "lf-c4",
            };
            svg.rect((x, 146.0, w, 22.0), 0.0, class);
        }
        for (x, class, label) in [
            (8.0, "lf-c2", "this file"),
            (130.0, "lf-c5", "the other file"),
            (270.0, "lf-c4", "blocks of map"),
        ] {
            svg.rect((x, 178.0, 12.0, 12.0), 2.0, class);
            svg.text((x + 17.0, 188.0), "lf-small", label);
        }
    }
}

impl Figure for Inode {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}, {}: {} ({})",
                match self.scheme {
                    Scheme::Map => "Block map",
                    Scheme::Extents => "Extents",
                },
                if self.interleaved {
                    "interleaved"
                } else {
                    "written alone"
                },
                blocks_label(self.blocks),
                bytes((self.blocks * BLOCK) as f64)
            ),
        );
        self.draw_inode(&mut svg);
        svg.text((8.0, 100.0), "lf-small", &self.describe());
        let pieces = match self.scheme {
            Scheme::Map => format!(
                "{} of 4 bytes, one for every block",
                counted(
                    usize::try_from(self.blocks).unwrap_or(0),
                    "pointer",
                    "pointers"
                )
            ),
            Scheme::Extents => format!(
                "{} of 12 bytes, each at most {} blocks",
                counted(
                    usize::try_from(self.extents()).unwrap_or(0),
                    "extent",
                    "extents"
                ),
                grouped(u128::from(EXT_MAX))
            ),
        };
        svg.text((8.0, 120.0), "lf-small", &pieces);
        self.draw_disk(&mut svg);
        svg.text(
            (8.0, 216.0),
            "lf-small",
            &format!(
                "To reach the last block: {} of map after the inode.",
                counted(
                    usize::try_from(self.reads_to_last()).unwrap_or(0),
                    "read",
                    "reads"
                )
            ),
        );
        svg.text(
            (8.0, 236.0),
            "lf-small",
            &format!(
                "{} so far, {} each.",
                counted(self.appends as usize, "append", "appends"),
                blocks_label(APPENDS[self.size])
            ),
        );
        svg.text(
            (8.0, 258.0),
            "lf-tiny lf-muted",
            "Pick a scheme or a pattern again to start a new file.",
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "scheme",
                "Mapped by",
                &["block map", "extents"],
                usize::from(self.scheme == Scheme::Extents),
            ),
            pick(
                "pattern",
                "Appends",
                &["alone", "interleaved"],
                usize::from(self.interleaved),
            ),
            slider(
                "size",
                "Each append",
                (0.0, (APPENDS.len() - 1) as f64, 1.0),
                self.size as f64,
                format!(
                    "{} ({})",
                    blocks_label(APPENDS[self.size]),
                    bytes((APPENDS[self.size] * BLOCK) as f64)
                ),
            ),
            button("append", "Append", true),
        ]
    }

    #[allow(clippy::cast_possible_truncation)]
    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("scheme") {
            self.scheme = if i == 1 { Scheme::Extents } else { Scheme::Map };
            self.reset();
        }
        if let Some(i) = action.picked("pattern") {
            self.interleaved = i == 1;
            self.reset();
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, APPENDS.len() as u32 - 1) as usize;
        }
        if action.pressed() == Some("append") {
            self.append();
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn readout(&self) -> String {
        format!(
            "A file of {} ({}), {}, mapped by {}: {}; reaching its last block reads {} after the inode.",
            blocks_label(self.blocks),
            bytes((self.blocks * BLOCK) as f64),
            if self.interleaved {
                "appended in turn with another file"
            } else {
                "written alone"
            },
            match self.scheme {
                Scheme::Map => format!(
                    "its block map of {}",
                    counted(
                        usize::try_from(self.blocks).unwrap_or(0),
                        "pointer",
                        "pointers"
                    )
                ),
                Scheme::Extents => counted(
                    usize::try_from(self.extents()).unwrap_or(0),
                    "extent",
                    "extents",
                ),
            },
            self.describe(),
            counted(
                usize::try_from(self.reads_to_last()).unwrap_or(0),
                "block of map",
                "blocks of map"
            ),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "scheme" => want == self.scheme.key(),
            "pattern" => {
                want == (if self.interleaved {
                    "interleaved"
                } else {
                    "alone"
                })
            }
            "blocks" => want.parse::<u64>().is_ok_and(|n| n == self.blocks),
            "dind" => flag(
                want,
                self.scheme == Scheme::Map && MapMeta::of(self.blocks).dind > 0,
            ),
            "depth_at_least" => want.parse::<u64>().is_ok_and(|d| self.depth() >= d),
            _ => false,
        })
    }
}

// One append and a crash: jrnl-crash.

/// ext4's data modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Journal,
    Ordered,
    Writeback,
}

impl Mode {
    const ALL: [Self; 3] = [Self::Journal, Self::Ordered, Self::Writeback];

    fn key(self) -> &'static str {
        match self {
            Self::Journal => "journal",
            Self::Ordered => "ordered",
            Self::Writeback => "writeback",
        }
    }
}

/// A metadata block the append changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meta {
    Bitmap,
    Inode,
    Group,
}

impl Meta {
    const ALL: [Self; 3] = [Self::Bitmap, Self::Inode, Self::Group];

    fn index(self) -> usize {
        match self {
            Self::Bitmap => 0,
            Self::Inode => 1,
            Self::Group => 2,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Bitmap => "bitmap",
            Self::Inode => "inode",
            Self::Group => "group desc.",
        }
    }
}

/// One write to the disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Write {
    /// A data block to its home: block 0 or 1 of the append.
    Data(usize),
    Descriptor,
    LogMeta(Meta),
    LogData(usize),
    Commit,
    Checkpoint(Meta),
    CheckpointData(usize),
}

impl Write {
    fn label(self, flusher: bool) -> String {
        match self {
            Self::Data(i) if flusher => format!("flusher: data block {}", i + 1),
            Self::Data(i) => format!("data block {} to its place", i + 1),
            Self::Descriptor => "journal: descriptor".to_owned(),
            Self::LogMeta(m) => format!("journal: {} copy", m.name()),
            Self::LogData(i) => format!("journal: data {} copy", i + 1),
            Self::Commit => "journal: commit block".to_owned(),
            Self::Checkpoint(m) => format!("checkpoint: {}", m.name()),
            Self::CheckpointData(i) => format!("checkpoint: data {}", i + 1),
        }
    }
}

/// The writes of one append of two blocks, in the order `mode` sends
/// them.
fn writes(mode: Mode, fsync: bool) -> Vec<Write> {
    let log = [
        Write::Descriptor,
        Write::LogMeta(Meta::Bitmap),
        Write::LogMeta(Meta::Inode),
        Write::LogMeta(Meta::Group),
    ];
    let checkpoint = Meta::ALL.map(Write::Checkpoint);
    let mut w = Vec::new();
    match (mode, fsync) {
        (Mode::Journal, _) => {
            w.extend(log);
            w.extend([Write::LogData(0), Write::LogData(1), Write::Commit]);
            w.extend(checkpoint);
            w.extend([Write::CheckpointData(0), Write::CheckpointData(1)]);
        }
        (Mode::Ordered, _) | (Mode::Writeback, true) => {
            w.extend([Write::Data(0), Write::Data(1)]);
            w.extend(log);
            w.push(Write::Commit);
            w.extend(checkpoint);
        }
        (Mode::Writeback, false) => {
            w.extend(log);
            w.push(Write::Commit);
            w.extend(checkpoint);
            w.extend([Write::Data(0), Write::Data(1)]);
        }
    }
    w
}

/// What a data block holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bytes {
    /// The deleted file's old bytes.
    Foreign,
    New,
}

/// The disk after some writes, and perhaps a replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Disk {
    /// Whether each home metadata block is new.
    meta: [bool; 3],
    data: [Bytes; 2],
    logged: usize,
    committed: bool,
}

/// What the file is after the crash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// The old version: 4 KiB, the append lost.
    Old,
    /// The new version, whole.
    New,
    /// 12 KiB, with another file's bytes in it.
    Foreign,
    /// The metadata disagrees with itself.
    Inconsistent,
}

impl Verdict {
    fn key(self) -> &'static str {
        match self {
            Self::Old => "old",
            Self::New => "new",
            Self::Foreign => "foreign",
            Self::Inconsistent => "inconsistent",
        }
    }
}

fn disk_after(list: &[Write], done: usize, replay: bool) -> Disk {
    let mut d = Disk {
        meta: [false; 3],
        data: [Bytes::Foreign; 2],
        logged: 0,
        committed: false,
    };
    let mut logged_data = [false; 2];
    for w in &list[..done.min(list.len())] {
        match *w {
            Write::Data(i) | Write::CheckpointData(i) => d.data[i] = Bytes::New,
            Write::Checkpoint(m) => d.meta[m.index()] = true,
            Write::Descriptor | Write::LogMeta(_) => d.logged += 1,
            Write::LogData(i) => {
                d.logged += 1;
                logged_data[i] = true;
            }
            Write::Commit => {
                d.logged += 1;
                d.committed = true;
            }
        }
    }
    if replay && d.committed {
        d.meta = [true; 3];
        for (i, logged) in logged_data.iter().enumerate() {
            if *logged {
                d.data[i] = Bytes::New;
            }
        }
    }
    d
}

fn verdict(d: &Disk) -> Verdict {
    if d.meta.iter().any(|&m| m != d.meta[0]) {
        Verdict::Inconsistent
    } else if !d.meta[0] {
        Verdict::Old
    } else if d.data.contains(&Bytes::Foreign) {
        Verdict::Foreign
    } else {
        Verdict::New
    }
}

/// The most writes the crash slider offers.
const CRASH_MAX: u32 = 12;

/// One append under a data mode, and a crash.
#[derive(Clone, Debug)]
pub struct Crash {
    mode: Mode,
    fsync: bool,
    replay: bool,
    /// Writes done before the crash; clamped to the mode's count.
    crash: usize,
}

impl Crash {
    pub fn new(spec: &FigureSpec) -> Self {
        let mode = Mode::ALL
            .into_iter()
            .find(|m| m.key() == spec.text("mode", "ordered"))
            .unwrap_or(Mode::Ordered);
        Self {
            mode,
            fsync: spec.flag("fsync"),
            replay: !spec.text("replay", "1").starts_with('0'),
            crash: stop(spec.number("crash", f64::from(CRASH_MAX)), 0, CRASH_MAX) as usize,
        }
    }

    fn list(&self) -> Vec<Write> {
        writes(self.mode, self.fsync)
    }

    fn done(&self) -> usize {
        self.crash.min(self.list().len())
    }

    fn verdict_at(&self, done: usize) -> Verdict {
        verdict(&disk_after(&self.list(), done, self.replay))
    }

    fn verdict(&self) -> Verdict {
        self.verdict_at(self.done())
    }

    /// Whether this is the last crash point that leaves the old version.
    fn latest_old(&self) -> bool {
        let done = self.done();
        self.verdict() == Verdict::Old
            && done < self.list().len()
            && self.verdict_at(done + 1) != Verdict::Old
    }

    fn verdict_phrase(&self) -> &'static str {
        match self.verdict() {
            Verdict::Old => "the old version, 4 KiB, with the append lost",
            Verdict::New => "the new version, 12 KiB, all of it written",
            Verdict::Foreign => "12 KiB long and holds another file's old bytes",
            Verdict::Inconsistent => "described by metadata that disagrees with itself",
        }
    }

    fn verdict_text(&self) -> (&'static str, &'static str) {
        match self.verdict() {
            Verdict::Old => (
                "lf-small lf-warn",
                "Old version: 4 KiB, the append is lost.",
            ),
            Verdict::New => (
                "lf-small lf-good",
                "New version: 12 KiB, all of it written.",
            ),
            Verdict::Foreign => (
                "lf-small lf-bad",
                "12 KiB, holding another file's old bytes.",
            ),
            Verdict::Inconsistent => (
                "lf-small lf-bad",
                "The metadata disagrees with itself: fsck needed.",
            ),
        }
    }
}

impl Figure for Crash {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let list = self.list();
        let done = self.done();
        let flusher = self.mode == Mode::Writeback && !self.fsync;
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "data={}, {}: crash after {} of {}",
                self.mode.key(),
                if self.fsync { "fsync" } else { "no fsync" },
                done,
                counted(list.len(), "write", "writes")
            ),
        );
        let row = |i: usize| 40.0 + i as f64 * 20.0;
        for (i, w) in list.iter().enumerate() {
            let class = if i < done {
                "lf-small"
            } else {
                "lf-small lf-muted"
            };
            svg.text((8.0, row(i)), "lf-small lf-muted", &format!("{}", i + 1));
            svg.text((26.0, row(i)), class, &w.label(flusher));
            if i < done {
                svg.circle((212.0, row(i) - 4.0), 3.0, "lf-dot");
            }
        }
        let y = row(done) - 14.0;
        svg.line((4.0, y), (196.0, y), "lf-bad-line lf-dash");
        svg.text((200.0, y + 4.0), "lf-tiny lf-bad", "crash");
        // The disk.
        let d = disk_after(&list, done, self.replay);
        svg.text((240.0, 40.0), "lf-small lf-bold", "On the disk");
        svg.text(
            (240.0, 56.0),
            "lf-tiny lf-muted",
            if self.replay {
                "after replay"
            } else {
                "at the crash, no replay"
            },
        );
        let mut lines: Vec<(String, &str)> = Meta::ALL
            .iter()
            .map(|m| {
                let new = d.meta[m.index()];
                let text = match (m, new) {
                    (Meta::Inode, true) => "inode: 12 KiB".to_owned(),
                    (Meta::Inode, false) => "inode: 4 KiB".to_owned(),
                    (_, true) => format!("{}: new", m.name()),
                    (_, false) => format!("{}: old", m.name()),
                };
                (text, if new { "lf-small" } else { "lf-small lf-muted" })
            })
            .collect();
        for (i, b) in d.data.iter().enumerate() {
            lines.push(match b {
                Bytes::New => (format!("data {}: new", i + 1), "lf-small"),
                Bytes::Foreign => (format!("data {}: old bytes", i + 1), "lf-small lf-warn"),
            });
        }
        lines.push((
            format!("journal: {}", counted(d.logged, "block", "blocks")),
            "lf-small",
        ));
        lines.push((
            format!("commit block: {}", if d.committed { "yes" } else { "no" }),
            "lf-small",
        ));
        for (i, (text, class)) in lines.iter().enumerate() {
            svg.text((240.0, 78.0 + i as f64 * 18.0), class, text);
        }
        let (class, text) = self.verdict_text();
        svg.text((8.0, 290.0), class, text);
        svg.text(
            (8.0, 308.0),
            "lf-tiny lf-muted",
            if self.fsync {
                "fsync returns once the commit block is on the disk."
            } else {
                "Without fsync, the program was told nothing about durability."
            },
        );
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        let at = Mode::ALL.iter().position(|m| *m == self.mode).unwrap_or(1);
        vec![
            pick(
                "mode",
                "Mode",
                &["data=journal", "data=ordered", "data=writeback"],
                at,
            ),
            toggle("fsync", "fsync after the append", self.fsync),
            slider(
                "crash",
                "Crash after",
                (0.0, f64::from(CRASH_MAX), 1.0),
                self.done() as f64,
                counted(self.done(), "write", "writes"),
            ),
            toggle("replay", "Replay the journal", self.replay),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("mode") {
            self.mode = Mode::ALL[i.min(2)];
            self.crash = self.crash.min(self.list().len());
        }
        match action.pressed() {
            Some("fsync") => {
                self.fsync = !self.fsync;
                self.crash = self.crash.min(self.list().len());
            }
            Some("replay") => self.replay = !self.replay,
            _ => {}
        }
        if let Some(v) = action.set("crash") {
            self.crash = (stop(v, 0, CRASH_MAX) as usize).min(self.list().len());
        }
    }

    fn readout(&self) -> String {
        let list = self.list();
        let d = disk_after(&list, self.done(), self.replay);
        format!(
            "In data={} {} the append takes {}; after a crash after {}, {}, the journal holds {} {} a commit block, and the file is {}.",
            self.mode.key(),
            if self.fsync {
                "with fsync"
            } else {
                "without fsync"
            },
            counted(list.len(), "write", "writes"),
            counted(self.done(), "write", "writes"),
            if self.replay {
                "and the journal's replay"
            } else {
                "before any replay"
            },
            counted(d.logged, "block", "blocks"),
            if d.committed { "with" } else { "without" },
            self.verdict_phrase(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mode" => want == self.mode.key(),
            "fsync" => flag(want, self.fsync),
            "replay" => flag(want, self.replay),
            "verdict" => want == self.verdict().key(),
            "latest" => flag(want, self.latest_old()),
            "crash" => want.parse::<usize>().is_ok_and(|n| n == self.done()),
            _ => false,
        })
    }
}

// Replacing a file: jrnl-replace.

/// The five recipes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recipe {
    Overwrite,
    OverwriteFsync,
    TempRename,
    TempFsyncRename,
    Full,
}

impl Recipe {
    const ALL: [Self; 5] = [
        Self::Overwrite,
        Self::OverwriteFsync,
        Self::TempRename,
        Self::TempFsyncRename,
        Self::Full,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Overwrite => "overwrite",
            Self::OverwriteFsync => "overwrite-fsync",
            Self::TempRename => "temp-rename",
            Self::TempFsyncRename => "temp-fsync-rename",
            Self::Full => "full",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Overwrite => "overwrite",
            Self::OverwriteFsync => "overwrite + fsync",
            Self::TempRename => "temp + rename",
            Self::TempFsyncRename => "temp + fsync + rename",
            Self::Full => "full recipe",
        }
    }
}

/// A call of the program or an event of the kernel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// `open(cfg, O_TRUNC)` and `write`.
    TruncWrite,
    /// `open(cfg.tmp)` and `write`.
    WriteTmp,
    /// The journal's timer commits.
    Commit,
    /// The first half of `fsync`: the file's data written out (or not).
    FsyncData {
        tmp: bool,
        fails: bool,
    },
    /// The second half: the commit it forces.
    FsyncCommit {
        tmp: bool,
    },
    Rename,
    FsyncDir,
    Saved,
    Error,
    /// The flusher writes the data out.
    Writeback,
}

impl Step {
    fn label(self) -> &'static str {
        match self {
            Self::TruncWrite => "open cfg with O_TRUNC, write",
            Self::WriteTmp => "write cfg.tmp",
            Self::Commit => "journal commits (timer)",
            Self::FsyncData {
                tmp: true,
                fails: false,
            } => "fsync(cfg.tmp): data written",
            Self::FsyncData {
                tmp: false,
                fails: false,
            } => "fsync(cfg): data written",
            Self::FsyncData {
                tmp: true,
                fails: true,
            } => "fsync(cfg.tmp): write fails, EIO",
            Self::FsyncData {
                tmp: false,
                fails: true,
            } => "fsync(cfg): write fails, EIO",
            Self::FsyncCommit { tmp: true } => "fsync(cfg.tmp): commit",
            Self::FsyncCommit { tmp: false } => "fsync(cfg): commit",
            Self::Rename => "rename(cfg.tmp, cfg)",
            Self::FsyncDir => "fsync(directory)",
            Self::Saved => "program says: saved",
            Self::Error => "program reports the error",
            Self::Writeback => "flusher writes the data",
        }
    }
}

/// The steps of `recipe`, the first fsync failing when `errors`.
fn recipe_steps(recipe: Recipe, errors: bool) -> Vec<Step> {
    use Step::{Commit, FsyncCommit, FsyncData, FsyncDir, Rename, Saved, TruncWrite, WriteTmp};
    let fails = errors;
    // A failing fsync does not commit (`ext4_sync_file` skips the journal
    // when writing the data fails): the timer's commit takes its place.
    let after_fsync = |tmp: bool| {
        if errors { Commit } else { FsyncCommit { tmp } }
    };
    match recipe {
        Recipe::Overwrite => vec![TruncWrite, Saved, Commit, Step::Writeback, Commit],
        Recipe::OverwriteFsync if errors => vec![
            TruncWrite,
            Commit,
            FsyncData { tmp: false, fails },
            Saved,
            Commit,
        ],
        Recipe::OverwriteFsync => vec![
            TruncWrite,
            Commit,
            FsyncData { tmp: false, fails },
            FsyncCommit { tmp: false },
            Saved,
        ],
        Recipe::TempRename => vec![
            WriteTmp,
            Commit,
            Rename,
            Saved,
            Commit,
            Step::Writeback,
            Commit,
        ],
        Recipe::TempFsyncRename => vec![
            WriteTmp,
            Commit,
            FsyncData { tmp: true, fails },
            after_fsync(true),
            Rename,
            Saved,
            Commit,
        ],
        Recipe::Full if errors => vec![
            WriteTmp,
            Commit,
            FsyncData { tmp: true, fails },
            Step::Error,
            Commit,
        ],
        Recipe::Full => vec![
            WriteTmp,
            Commit,
            FsyncData { tmp: true, fails },
            FsyncCommit { tmp: true },
            Rename,
            Commit,
            FsyncDir,
            Saved,
        ],
    }
}

/// What a file's blocks hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Content {
    Old,
    New,
    /// Allocated, never written.
    Unwritten,
}

/// One inode: on the disk, and in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct File {
    /// Durable: whether its size covers blocks, and what they hold.
    disk_full: bool,
    disk: Content,
    /// In memory: new data waiting, not yet allocated.
    dirty: bool,
    /// In memory: blocks allocated (by fsync or the flusher), with what
    /// they hold on the disk; the commit records them.
    allocated: Option<Content>,
    /// In memory: truncated since the last commit.
    truncated: bool,
}

impl File {
    fn old() -> Self {
        Self {
            disk_full: true,
            disk: Content::Old,
            dirty: false,
            allocated: None,
            truncated: false,
        }
    }

    fn empty() -> Self {
        Self {
            disk_full: false,
            disk: Content::Unwritten,
            dirty: false,
            allocated: None,
            truncated: false,
        }
    }

    fn write_out(&mut self, fails: bool) {
        if self.dirty {
            self.dirty = false;
            self.allocated = Some(if fails {
                Content::Unwritten
            } else {
                Content::New
            });
        }
    }

    fn commit(&mut self) {
        if let Some(c) = self.allocated.take() {
            self.disk_full = true;
            self.disk = c;
            self.truncated = false;
        } else if self.truncated {
            self.disk_full = false;
            self.truncated = false;
        }
    }
}

/// What `cfg` is after a crash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Old,
    New,
    Empty,
    Unwritten,
}

impl Outcome {
    fn whole(self) -> bool {
        matches!(self, Self::Old | Self::New)
    }

    fn text(self) -> &'static str {
        match self {
            Self::Old => "the old text, whole",
            Self::New => "the new text, whole",
            Self::Empty => "nothing: 0 bytes",
            Self::Unwritten => "8 KiB never written",
        }
    }
}

/// The state after the first `done` steps: what `cfg` holds on the
/// disk, and what the program last said.
fn replay_steps(steps: &[Step], done: usize) -> (Outcome, Option<Step>) {
    let mut cfg = File::old();
    let mut tmp = File::empty();
    let mut tmp_exists = false;
    // Whether cfg names the temporary file's inode, on the disk and in memory.
    let mut renamed_disk = false;
    let mut renamed_mem = false;
    let mut said = None;
    let commit = |cfg: &mut File, tmp: &mut File, renamed_disk: &mut bool, renamed_mem: bool| {
        cfg.commit();
        tmp.commit();
        *renamed_disk = renamed_mem;
    };
    for step in &steps[..done.min(steps.len())] {
        match *step {
            Step::TruncWrite => {
                cfg.truncated = true;
                cfg.dirty = true;
            }
            Step::WriteTmp => {
                tmp_exists = true;
                tmp.dirty = true;
            }
            Step::Commit | Step::FsyncDir => {
                commit(&mut cfg, &mut tmp, &mut renamed_disk, renamed_mem);
            }
            Step::FsyncData { tmp: on_tmp, fails } => {
                if on_tmp {
                    tmp.write_out(fails);
                } else {
                    cfg.write_out(fails);
                }
            }
            Step::FsyncCommit { .. } => {
                commit(&mut cfg, &mut tmp, &mut renamed_disk, renamed_mem);
            }
            Step::Rename => renamed_mem = tmp_exists,
            Step::Writeback => {
                cfg.write_out(false);
                tmp.write_out(false);
            }
            Step::Saved | Step::Error => said = Some(*step),
        }
    }
    let file = if renamed_disk { tmp } else { cfg };
    let outcome = if !file.disk_full {
        Outcome::Empty
    } else {
        match file.disk {
            Content::Old => Outcome::Old,
            Content::New => Outcome::New,
            Content::Unwritten => Outcome::Unwritten,
        }
    };
    (outcome, said)
}

/// The most steps the crash slider offers.
const STEPS_MAX: u32 = 8;

/// A file replaced by a recipe, and a crash.
#[derive(Clone, Debug)]
pub struct Replace {
    recipe: Recipe,
    errors: bool,
    crash: usize,
}

impl Replace {
    pub fn new(spec: &FigureSpec) -> Self {
        let recipe = Recipe::ALL
            .into_iter()
            .find(|r| r.key() == spec.text("recipe", "overwrite"))
            .unwrap_or(Recipe::Overwrite);
        Self {
            recipe,
            errors: spec.flag("errors"),
            crash: stop(spec.number("crash", f64::from(STEPS_MAX)), 0, STEPS_MAX) as usize,
        }
    }

    fn steps(&self) -> Vec<Step> {
        recipe_steps(self.recipe, self.errors)
    }

    fn done(&self) -> usize {
        self.crash.min(self.steps().len())
    }

    fn outcome(&self) -> (Outcome, Option<Step>) {
        replay_steps(&self.steps(), self.done())
    }

    /// Crash points (0 to all steps) after which `cfg` is whole, and
    /// how many there are.
    fn whole_points(&self) -> (usize, usize) {
        let steps = self.steps();
        let whole = (0..=steps.len())
            .filter(|&k| replay_steps(&steps, k).0.whole())
            .count();
        (whole, steps.len() + 1)
    }

    fn always(&self) -> bool {
        let (whole, all) = self.whole_points();
        whole == all
    }

    fn said_text(said: Option<Step>) -> &'static str {
        match said {
            Some(Step::Saved) => "saved",
            Some(Step::Error) => "an error",
            _ => "nothing yet",
        }
    }
}

impl Figure for Replace {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let steps = self.steps();
        let done = self.done();
        svg.text(
            (8.0, 16.0),
            "lf-small lf-bold",
            &format!(
                "{}{}: crash after step {} of {}",
                self.recipe.name(),
                if self.errors { ", fsync fails" } else { "" },
                done,
                steps.len()
            ),
        );
        let row = |i: usize| 44.0 + i as f64 * 22.0;
        for (i, s) in steps.iter().enumerate() {
            let class = if i < done {
                "lf-small"
            } else {
                "lf-small lf-muted"
            };
            svg.text((8.0, row(i)), "lf-small lf-muted", &format!("{}", i + 1));
            svg.text((26.0, row(i)), class, s.label());
        }
        let y = row(done) - 15.0;
        svg.line((4.0, y), (204.0, y), "lf-bad-line lf-dash");
        svg.text((208.0, y + 4.0), "lf-tiny lf-bad", "crash");
        let (outcome, said) = self.outcome();
        svg.text((256.0, 44.0), "lf-small lf-bold", "After the reboot");
        svg.text((256.0, 66.0), "lf-small lf-muted", "cfg holds:");
        svg.text(
            (256.0, 84.0),
            if outcome.whole() {
                "lf-small lf-good"
            } else {
                "lf-small lf-bad"
            },
            outcome.text(),
        );
        svg.text((256.0, 110.0), "lf-small lf-muted", "The program said:");
        svg.text((256.0, 128.0), "lf-small", Self::said_text(said));
        let (whole, all) = self.whole_points();
        svg.text(
            (8.0, 252.0),
            if whole == all {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &if whole == all {
                format!("Whole after a crash at every one of the {all} points.")
            } else {
                format!("Whole after a crash at {whole} of {all} points.")
            },
        );
        if self.errors && outcome == Outcome::Unwritten {
            svg.text(
                (8.0, 274.0),
                "lf-tiny lf-muted",
                "Before the reboot, readers saw the new text: the pages kept it.",
            );
        }
        svg.done()
    }

    #[allow(clippy::cast_precision_loss)]
    fn controls(&self) -> Vec<Control> {
        let at = Recipe::ALL
            .iter()
            .position(|r| *r == self.recipe)
            .unwrap_or(0);
        vec![
            pick("recipe", "Recipe", &Recipe::ALL.map(Recipe::name), at),
            slider(
                "crash",
                "Crash after step",
                (0.0, f64::from(STEPS_MAX), 1.0),
                self.done() as f64,
                format!("{} of {}", self.done(), self.steps().len()),
            ),
            toggle("errors", "The first fsync fails (EIO)", self.errors),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("recipe") {
            self.recipe = Recipe::ALL[i.min(4)];
            self.crash = self.crash.min(self.steps().len());
        }
        if action.pressed() == Some("errors") {
            self.errors = !self.errors;
            self.crash = self.crash.min(self.steps().len());
        }
        if let Some(v) = action.set("crash") {
            self.crash = (stop(v, 0, STEPS_MAX) as usize).min(self.steps().len());
        }
    }

    fn readout(&self) -> String {
        let (outcome, said) = self.outcome();
        let (whole, all) = self.whole_points();
        format!(
            "Replacing cfg by the recipe \"{}\"{}, a crash after step {} of {} leaves cfg holding {}, and the program had said {}; the file is whole after a crash at {} of the {} points.",
            self.recipe.name(),
            if self.errors {
                " with the first fsync failing"
            } else {
                ""
            },
            self.done(),
            self.steps().len(),
            outcome.text(),
            Self::said_text(said),
            whole,
            all,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "recipe" => want == self.recipe.key(),
            "errors" => flag(want, self.errors),
            "always" => flag(want, self.always()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn set(id: &str, v: f64) -> Action {
        Action::Set(id.to_owned(), v)
    }

    fn choose(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    /// The slider stop of an append of `n` blocks.
    #[allow(clippy::cast_precision_loss)]
    fn size_stop(n: u64) -> f64 {
        APPENDS.iter().position(|&a| a == n).unwrap() as f64
    }

    fn append(f: &mut Inode, n: u64) {
        f.act(&set("size", size_stop(n)));
        f.act(&press("append"));
    }

    #[test]
    #[allow(clippy::cast_precision_loss)]
    fn the_numbers_of_the_text() {
        assert_eq!(map_capacity(), 1_074_791_436);
        assert_eq!(map_capacity() * BLOCK, 4_402_345_721_856);
        assert_eq!(
            tidy((map_capacity() * BLOCK) as f64 / (1u64 << 40) as f64, 1),
            "4"
        );
        // The first three parts are a thousandth of the fourth.
        let first = DIRECT + PTRS + PTRS * PTRS;
        assert!((first as f64 / PTRS.pow(3) as f64 - 0.001).abs() < 0.0001);
        assert!(map_capacity() * 4 > 4_000_000_000);
        // A 1 GiB file in blocks; the 100 MiB file's pointers and map.
        assert_eq!((1u64 << 30) / BLOCK, 262_144);
        assert_eq!((100u64 << 20) / BLOCK, 25_600);
        assert_eq!(MapMeta::of(25_600).total(), 26);
        // The ext2 file of 5 MiB: 1 280 blocks and 3 of map.
        assert_eq!((5u64 << 20) / BLOCK, 1280);
        assert_eq!(
            MapMeta::of(1280),
            MapMeta {
                ind: 2,
                dind: 1,
                tind: 0
            }
        );
        assert_eq!(map_reads(1100), 2);
        // Block groups and inode tables.
        assert_eq!(BLOCK * 8, 32_768);
        assert_eq!(32_768 * BLOCK, 128 << 20);
        assert_eq!(8192 * 256 / BLOCK, 512);
        assert_eq!(584 - 73 + 1, 512);
        assert_eq!(inode_place(19, 8192, 256), (1, 0x200));
        assert_eq!(18 * 256, 4608);
        // Extents.
        assert_eq!(EXT_MAX, 32_768);
        assert_eq!(EXT_MAX * BLOCK, 128 << 20);
        assert_eq!(per_tree_block(), 340);
        assert_eq!(BLOCK - 12 - 340 * 12, 4);
        assert_eq!(12 + 4 * 12, 60);
        assert_eq!(tree_of(1360), (1, 4));
        assert_eq!(tree_of(1361).0, 2);
        assert_eq!(4 * EXT_MAX, 131_072);
        assert_eq!(4 * EXT_MAX * BLOCK, 512 << 20);
        // The first double-indirect block.
        assert_eq!(DIRECT + PTRS + 1, 1037);
        assert_eq!(1037 * BLOCK, 4_247_552);
        // Journal blocks of one append: ordered and journal mode.
        assert_eq!((1 + 3 + 1) * 4, 20);
        assert_eq!(56 * 512 / 1024, 28);
        assert_eq!(20 + 8, 28);
        assert_eq!((1 + 3 + 2 + 1) * 4, 28);
        assert_eq!(1887 - 1881 + 1, 7);
        // The real crash: 4 MiB of S less 64 KiB of zeros.
        assert_eq!(4_128_768 + 65_536, 4 << 20);
        // Dirty limits on laptopthree.
        assert_eq!(tidy(pages_gib(789_081), 1), "3");
        assert_eq!(tidy(pages_gib(1_580_092), 1), "6");
        // Timings: an fsync every write costs about seven times as much.
        assert_eq!(tidy(269.8 / 37.0, 0), "7");
        assert_eq!(tidy(37.0 - 8.9, 0), "28");
        // Data at risk: 20 MB/s for 30 to 35 s.
        assert_eq!(20 * 30, 600);
        assert_eq!(20 * 35, 700);
        assert!(20.0 * 35.0 < pages_gib(789_081) * 1024.0);
        // The background threshold fills within 30 s only above about 100 MB/s.
        assert_eq!(
            tidy(pages_gib(789_081) * 1.073_741_824e9 / 1e6 / 30.0, 0),
            "108"
        );
    }

    #[test]
    fn the_double_indirect_block_comes_at_1037() {
        let mut f = Inode::new(&fig("jrnl-inode"));
        let goal = "scheme=map&blocks=1037";
        assert!(!f.reached(goal));
        append(&mut f, 1024);
        append(&mut f, 8);
        append(&mut f, 4);
        assert_eq!(f.blocks, 1036);
        assert_eq!(f.meta, 1);
        assert!(!f.reached("dind=1"));
        assert_eq!(f.reads_to_last(), 1);
        assert!(f.draw().contains("empty"));
        append(&mut f, 1);
        assert!(f.reached(goal));
        assert!(f.reached("dind=1"));
        assert_eq!(f.meta, 3);
        assert_eq!(f.reads_to_last(), 2);
        assert!(
            f.readout()
                .contains("3 blocks of map: 2 indirect, 1 double, 0 triple")
        );
        // The blocks of map lie on the disk with the data.
        let map: u64 = f
            .disk
            .iter()
            .filter(|r| r.owner == Owner::Map)
            .map(|r| r.len)
            .sum();
        assert_eq!(map, 3);
        assert_eq!(f.next_free, FIRST_FREE + 1037 + 3);
        assert!(f.draw().contains("blocks of map"));
    }

    #[test]
    fn interleaved_appends_split_the_extent_tree_on_the_fifth() {
        let mut f = Inode::new(&fig("jrnl-inode").set("scheme", "extents"));
        let goal = "scheme=extents&depth_at_least=1";
        assert!(!f.reached(goal));
        f.act(&choose("pattern", 1));
        for k in 1..=4 {
            append(&mut f, 16);
            assert_eq!(f.extents(), k);
            assert_eq!(f.depth(), 0);
            assert!(!f.reached(goal));
        }
        assert!(f.draw().contains("from 48"));
        append(&mut f, 16);
        assert_eq!(f.extents(), 5);
        assert_eq!(f.depth(), 1);
        assert_eq!(f.reads_to_last(), 1);
        assert!(f.reached(goal));
        assert!(f.draw().contains("to tree 1"));
        assert!(f.readout().contains("5 extents"));
        // A leaf holds 340: depth 1 up to 1 360 extents.
        assert_eq!(tree_of(1360).0, 1);
    }

    #[test]
    fn a_file_written_alone_stays_one_extent_up_to_32768_blocks() {
        let mut f = Inode::new(&fig("jrnl-inode").set("scheme", "extents"));
        for _ in 0..32 {
            append(&mut f, 1024);
        }
        assert_eq!(f.blocks, 32_768);
        assert_eq!(f.extents(), 1);
        append(&mut f, 1);
        assert_eq!(f.extents(), 2);
        // Up to four full extents, 131 072 blocks, the tree stays in the inode.
        let mut g = Inode::new(&fig("jrnl-inode").set("scheme", "extents"));
        for _ in 0..128 {
            append(&mut g, 1024);
        }
        assert_eq!(g.blocks, 131_072);
        assert_eq!(g.extents(), 4);
        assert_eq!(g.depth(), 0);
        append(&mut g, 1);
        assert_eq!(g.depth(), 1);
        // Picking again starts a new file.
        g.act(&choose("scheme", 1));
        assert_eq!(g.blocks, 0);
    }

    #[test]
    fn writeback_without_fsync_leaves_foreign_bytes_from_write_5_to_9() {
        let mut f = Crash::new(&fig("jrnl-crash"));
        let goal = "mode=writeback&replay=1&verdict=foreign";
        assert!(!f.reached(goal));
        f.act(&choose("mode", 2));
        assert_eq!(f.list().len(), 10);
        for k in 0..=10u32 {
            f.act(&set("crash", f64::from(k)));
            let want = match k {
                0..=4 => Verdict::Old,
                5..=9 => Verdict::Foreign,
                _ => Verdict::New,
            };
            assert_eq!(f.verdict(), want, "crash after {k}");
        }
        f.act(&set("crash", 7.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("data 1: old bytes"));
        assert!(f.readout().contains("another file"));
        // Without replay, a crash in the checkpoint is inconsistent.
        f.act(&press("replay"));
        f.act(&set("crash", 5.0));
        assert_eq!(f.verdict(), Verdict::Old);
        for k in [6, 7] {
            f.act(&set("crash", f64::from(k)));
            assert_eq!(f.verdict(), Verdict::Inconsistent);
        }
        f.act(&set("crash", 8.0));
        assert_eq!(f.verdict(), Verdict::Foreign);
        // With fsync, writeback sends the data first: never foreign.
        f.act(&press("replay"));
        f.act(&press("fsync"));
        for k in 0..=12 {
            f.act(&set("crash", f64::from(k)));
            assert_ne!(f.verdict(), Verdict::Foreign);
        }
    }

    #[test]
    fn ordered_and_journal_never_show_foreign_bytes_after_replay() {
        for (mode, at) in [(Mode::Ordered, 1), (Mode::Journal, 0)] {
            for fsync in [false, true] {
                let list = writes(mode, fsync);
                let commit = list.iter().position(|w| *w == Write::Commit).unwrap();
                for k in 0..=list.len() {
                    let v = verdict(&disk_after(&list, k, true));
                    assert_ne!(v, Verdict::Foreign);
                    assert_eq!(v == Verdict::New, k > commit, "{mode:?} {k}");
                }
                let f = Crash::new(
                    &fig("jrnl-crash")
                        .set("mode", mode.key())
                        .set("fsync", u8::from(fsync)),
                );
                assert_eq!(Mode::ALL[at], mode);
                assert_eq!(f.verdict(), Verdict::New);
            }
        }
        // Journal mode without replay, after the metadata's checkpoint and
        // before the data's: foreign until replayed.
        let list = writes(Mode::Journal, false);
        assert_eq!(list.len(), 12);
        assert_eq!(verdict(&disk_after(&list, 10, false)), Verdict::Foreign);
        assert_eq!(verdict(&disk_after(&list, 10, true)), Verdict::New);
    }

    #[test]
    fn the_latest_lost_append_under_ordered_is_before_the_commit() {
        let mut f = Crash::new(&fig("jrnl-crash").set("mode", "ordered"));
        let goal = "mode=ordered&replay=1&verdict=old&latest=1";
        assert!(!f.reached(goal));
        f.act(&set("crash", 5.0));
        assert_eq!(f.verdict(), Verdict::Old);
        assert!(!f.reached(goal));
        f.act(&set("crash", 6.0));
        assert!(f.reached(goal));
        let d = disk_after(&f.list(), 6, true);
        assert_eq!(d.data, [Bytes::New, Bytes::New]);
        assert_eq!(d.logged, 4);
        assert!(!d.committed);
        assert!(f.draw().contains("commit block: no"));
        f.act(&set("crash", 7.0));
        assert_eq!(f.verdict(), Verdict::New);
        // With fsync on, the same point.
        f.act(&press("fsync"));
        f.act(&set("crash", 6.0));
        assert!(f.reached(goal));
        // Replay off: after 7 the homes are still old; after 8 a mixture.
        f.act(&press("replay"));
        f.act(&set("crash", 7.0));
        assert_eq!(f.verdict(), Verdict::Old);
        f.act(&set("crash", 8.0));
        assert_eq!(f.verdict(), Verdict::Inconsistent);
        let d = disk_after(&f.list(), 8, false);
        assert_eq!(d.meta, [true, false, false]);
        assert!(f.draw().contains("no replay"));
        // The slider stops at the mode's own count.
        f.act(&set("crash", 12.0));
        assert_eq!(f.done(), 10);
    }

    #[test]
    fn every_recipe_tallied_crash_point_by_crash_point() {
        let outcomes = |r: Recipe, errors: bool| -> Vec<Outcome> {
            let s = recipe_steps(r, errors);
            (0..=s.len()).map(|k| replay_steps(&s, k).0).collect()
        };
        use Outcome::{Empty, New, Old, Unwritten};
        assert_eq!(
            outcomes(Recipe::Overwrite, false),
            [Old, Old, Old, Empty, Empty, New]
        );
        assert_eq!(
            outcomes(Recipe::OverwriteFsync, false),
            [Old, Old, Empty, Empty, New, New]
        );
        assert_eq!(
            outcomes(Recipe::TempRename, false),
            [Old, Old, Old, Old, Old, Empty, Empty, New]
        );
        assert_eq!(
            outcomes(Recipe::TempFsyncRename, false),
            [Old, Old, Old, Old, Old, Old, Old, New]
        );
        assert_eq!(
            outcomes(Recipe::Full, false),
            [Old, Old, Old, Old, Old, Old, New, New, New]
        );
        // With the first fsync failing.
        assert_eq!(
            outcomes(Recipe::OverwriteFsync, true),
            [Old, Old, Empty, Empty, Empty, Unwritten]
        );
        assert_eq!(
            outcomes(Recipe::TempFsyncRename, true),
            [Old, Old, Old, Old, Old, Old, Old, Unwritten]
        );
        assert!(outcomes(Recipe::Full, true).iter().all(|o| *o == Old));
        assert_eq!(outcomes(Recipe::Full, true).len(), 6);
        // The failing fsync forces no commit: no FsyncCommit row follows it.
        for r in Recipe::ALL {
            let steps = recipe_steps(r, true);
            assert!(!steps.iter().any(|s| matches!(s, Step::FsyncCommit { .. })));
        }
        // Errors change nothing where there is no fsync.
        assert_eq!(
            outcomes(Recipe::TempRename, true),
            outcomes(Recipe::TempRename, false)
        );
    }

    #[test]
    fn the_weakest_always_whole_recipe_is_temp_fsync_rename() {
        let mut f = Replace::new(&fig("jrnl-replace"));
        let goal = "recipe=temp-fsync-rename&errors=0&always=1";
        assert!(!f.reached(goal));
        let whole: Vec<(usize, usize)> = (0..5)
            .map(|i| {
                f.act(&choose("recipe", i));
                f.whole_points()
            })
            .collect();
        assert_eq!(whole, [(4, 6), (4, 6), (6, 8), (8, 8), (9, 9)]);
        f.act(&choose("recipe", 3));
        assert!(f.reached(goal));
        assert!(f.draw().contains("every one of the 8 points"));
        // A crash after "saved" and before the commit: old, whole, but
        // the program had said saved.
        f.act(&set("crash", 6.0));
        assert_eq!(f.outcome(), (Outcome::Old, Some(Step::Saved)));
        assert!(
            f.readout()
                .contains("the old text, whole, and the program had said saved")
        );
        // In the full recipe, "saved" only comes after the new text is durable.
        f.act(&choose("recipe", 4));
        let s = f.steps();
        let saved = s.iter().position(|x| *x == Step::Saved).unwrap();
        assert_eq!(replay_steps(&s, saved).0, Outcome::New);
        // With errors on, only the full recipe stays whole.
        f.act(&press("errors"));
        assert!(f.always());
        f.act(&choose("recipe", 3));
        assert!(!f.always());
        assert_eq!(f.whole_points(), (7, 8));
        assert!(!f.reached(goal));
        f.act(&choose("recipe", 1));
        assert_eq!(f.whole_points(), (2, 6));
        f.act(&choose("recipe", 4));
        assert_eq!(f.whole_points(), (6, 6));
        f.act(&choose("recipe", 3));
        f.act(&set("crash", 8.0));
        assert_eq!(f.outcome().0, Outcome::Unwritten);
        assert!(f.draw().contains("8 KiB never written"));
        assert!(f.draw().contains("pages kept it"));
        // The temp-and-rename recipe's empty file: after the rename's commit.
        f.act(&press("errors"));
        f.act(&choose("recipe", 2));
        f.act(&set("crash", 5.0));
        assert_eq!(f.outcome(), (Outcome::Empty, Some(Step::Saved)));
        assert!(f.draw().contains("nothing: 0 bytes"));
    }
}
