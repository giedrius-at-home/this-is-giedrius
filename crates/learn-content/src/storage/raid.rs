//! Lesson 3: RAID and erasure coding.
//!
//! Its figures: six disks as RAID 0, 1, 5, 6 or 10, two stripes deep,
//! where a write is priced by Linux md's own choice between
//! read-modify-write and reconstruct-write, disks fail when pressed, a
//! rebuild recomputes their blocks from XOR parity and from RAID 6's Q,
//! and a crash between data and parity leaves a stripe that rebuilds
//! wrong; a 4 + 2 Reed-Solomon code over GF(2^8) built as Plank and Ding
//! build it, with two chunks erased and the decode matrix inverted step by
//! step; a (k, m) erasure code beside two and three copies, with the
//! chance of losing a stripe in a window; and the rebuild of one disk for
//! RAID 5, RAID 6 and a declustered layout, with the chance of a clean
//! finish.
//!
//! Linux behaviour is from the kernel at tag v7.0, read from the GitHub
//! mirror of the tree on 9 December 2026: `Documentation/admin-guide/md.rst`,
//! `Documentation/driver-api/md/raid5-ppl.rst` and `raid5-cache.rst`,
//! `drivers/md/md.c`, `drivers/md/raid5.c`, `lib/raid6/mktables.c` and
//! `lib/raid6/algos.c`. `mdadm` is quoted from its manual page in the
//! project's repository, which calls itself v4.6. RAID 6 arithmetic is from
//! H. Peter Anvin, "The mathematics of RAID-6" (last updated 20 December
//! 2011); Reed-Solomon from Plank's 1997 tutorial (technical report
//! CS-96-332) and Plank and Ding's 2005 correction (CS-03-504), whose
//! GF(2^4) example the tests reproduce. GF(2^8) here is the field of both
//! Linux and Plank: x^8 + x^4 + x^3 + x^2 + 1, 0x11d. The `modprobe` and
//! `dmesg` run was made on `laptopthree` (Ubuntu 26.04.1, kernel
//! 7.0.0-48) on 9 December 2026; `mdadm` is not installed there and was not
//! run. Every rate, size and probability inside a figure is the model's
//! choice.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![raid()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "raid-stripe" => Box::new(Stripe::new(spec)),
        "raid-gf" => Box::new(Field::new(spec)),
        "raid-ec" => Box::new(Code::new(spec)),
        "raid-rebuild" => Box::new(Rebuild::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// Failures a year among `disks` at an annualised failure rate `afr`.
fn failures_a_year(disks: f64, afr: f64) -> f64 {
    disks * afr
}

/// Hours to write a whole disk of `tb` terabytes at `mbs` MB/s.
fn rebuild_hours(tb: f64, mbs: f64) -> f64 {
    tb * 1e12 / (mbs * 1e6) / 3600.0
}

/// Bits read from `disks` whole disks of `tb` terabytes.
fn bits_of(disks: f64, tb: f64) -> f64 {
    disks * tb * 8e12
}

/// The chance that `bits` read hold no unreadable sector, when such errors
/// come independently at one in `per` bits.
fn no_error(bits: f64, per: f64) -> f64 {
    (-bits / per).exp()
}

/// The chance that one disk fails within `days`, at `afr` failures a
/// drive-year, failures independent and at a steady rate.
fn window_p(afr: f64, days: f64) -> f64 {
    -(-afr * days / 365.0).exp_m1()
}

/// The chance that more than `m` of `k + m` disks fail, each with chance
/// `p`, independently.
#[allow(clippy::cast_precision_loss)]
fn loss(k: u32, m: u32, p: f64) -> f64 {
    let n = k + m;
    (m + 1..=n)
        .map(|j| choose(n, j) * p.powi(j as i32) * (1.0 - p).powi((n - j) as i32))
        .sum()
}

/// n choose j, as a float.
fn choose(n: u32, j: u32) -> f64 {
    (0..j).fold(1.0, |acc, i| acc * f64::from(n - i) / f64::from(i + 1))
}

#[allow(clippy::too_many_lines)]
fn raid() -> Lesson {
    let per_year = failures_a_year(1000.0, 0.0141);
    let small6 = Stripe::healthy_cost(Level::Six, 0, 1);
    let hours = rebuild_hours(20.0, 200.0);
    let bits = bits_of(7.0, 20.0);
    let clean = no_error(bits, 1e15);
    let bytes_slip = no_error(bits / 8.0, 1e15);
    let p_week = window_p(0.0141, 7.0);
    let p3 = loss(1, 2, p_week);
    let p63 = loss(6, 3, p_week);
    let p42 = loss(4, 2, p_week);
    let lost_pair = Field::steps_for([1, 3]).len();
    let half5 = Rebuild::half_size(8, 200, 1e15);
    let r6 = Rebuild {
        size: 20,
        rate: 200,
        disks: 8,
        ure: 1,
    };
    let rows = r6.rows();
    Lesson::new("storage", "raid", "RAID and erasure coding", 40)
        .summary("Compute what RAID 0, 1, 5, 6 and 10 store, survive and pay for a write, follow Linux md's choice between read-modify-write and reconstruct-write, rebuild two lost disks from RAID 6's P and Q, say what closes the write hole, encode and decode a Reed-Solomon code over GF(2^8) by hand, weigh an erasure code against replication, and price a rebuild and its risk of an unreadable sector.")
        .text(&format!(
            r#"
Lesson 2 kept a filesystem whole on one disk through a crash. This lesson is about the disk itself dying. It does, at a steady rate: Backblaze publishes the failures of the hard disks in its data centres every quarter, and for the second quarter of 2026 it counted 1 498 failures among 354 415 drives, an **annualised failure rate** of 1.73% for that quarter and 1.41% in its lifetime table (drive models with more than 500 drives and more than 100 000 lifetime drive days) ("Backblaze Drive Stats for Q2 2026"). The rate is failures per drive-year. At 1.41%, a server of 24 disks loses one about every three years, and a storage system of 1 000 disks about {} a year: more than one a month. A failure is not an accident to plan around but a rate to design for.

The answer is to make many disks look like one, keeping enough extra to rebuild any of them: a **redundant array**. Patterson, Gibson and Katz gave the idea its name and numbered five levels, 1 to 5 ("A Case for Redundant Arrays of Inexpensive Disks (RAID)", SIGMOD 1988: "This paper introduces five levels of RAIDs"); RAID 0 (striping with no redundancy), RAID 6 and RAID 10 are not in the paper and were named later. On Linux the arrays are made by the kernel's **md** driver (`Documentation/admin-guide/md.rst`, v7.0) and managed with `mdadm`. On `laptopthree`:

```
$ cat /proc/mdstat
Personalities :
unused devices: <none>
$ grep -E 'CONFIG_(BLK_DEV_MD|MD_RAID0|MD_RAID1|MD_RAID10|MD_RAID456|RAID6_PQ_BENCHMARK)=' /boot/config-$(uname -r)
CONFIG_BLK_DEV_MD=y
CONFIG_MD_RAID0=m
CONFIG_MD_RAID1=m
CONFIG_MD_RAID10=m
CONFIG_MD_RAID456=m
CONFIG_RAID6_PQ_BENCHMARK=y
$ dpkg -l mdadm
dpkg-query: no packages found matching mdadm
```

md is built into the kernel (`=y`), with each level a module loaded when an array needs it (`=m`); no array exists yet, so no "personality" is loaded. `mdadm` is not installed, so the commands below are quoted from its manual and were not run; the lab builds an array out of files.
"#,
            tidy(per_year, 1),
        ))
        .text(
            r#"
**The levels that survived.** An array cuts its disks into **chunks** and lays them out in **stripes**, one chunk per disk. For six disks of 20 TB:

- **RAID 0**, striping: data on every disk, 120 TB usable, no failure survived. It is for speed only.
- **RAID 1**, mirroring: md writes every block to every member, so six members are six copies: 20 TB, five failures survived. Two members are the usual mirror.
- **RAID 10**: md's `raid10` with its default layout keeps two copies of each chunk on neighbouring disks: 60 TB, one failure survived for certain, three if each falls in a different pair.
- **RAID 5**: one **parity** chunk per stripe, P = D0 + D1 + D2 + D3 + D4, where + is XOR, on a disk that rotates from stripe to stripe so that no disk carries all the parity: 100 TB, one failure survived. Any one lost chunk is the XOR of the other five.
- **RAID 6**: two, P and a second syndrome Q: 80 TB, two failures survived.

`mdadm(8)`: the chunk size "The default when creating an array is 512KB", and for RAID 5 the layout "The default is left-symmetric": in stripe s the parity sits on disk 5 − s mod 6, and the data begins on the disk after it (`raid5_compute_sector` in `drivers/md/raid5.c`). An array is made with, for instance, `mdadm --create /dev/md0 --level=6 --raid-devices=6 /dev/sd[b-g]` (not run).

**The small write.** Changing one block of a RAID 5 stripe must change P too, and there are two ways. **Read-modify-write**: read the old block and the old P, compute P′ = P + D + D′, write D′ and P′: four I/Os for one. **Reconstruct-write**: read the stripe's other data blocks and compute P from scratch. md counts the reads each would need and takes the smaller, in `handle_stripe_dirtying` (`drivers/md/raid5.c`, v7.0); a disk that cannot be read counts 2 × disks, so that it is never chosen while the other way works:

```c
if ((rmw < rcw || (rmw == rcw && conf->rmw_level == PARITY_PREFER_RMW)) && rmw > 0) {
```

`rmw_level` is `PARITY_ENABLE_RMW` for RAID 5, so a tie goes to reconstruct-write.
"#,
        )
        .figure(
            fig("raid-stripe"),
            "Six disks, two stripes deep, each cell one block of a stripe with its byte in hex: data D, parity P and RAID 6's Q, laid out as md lays them out (left-symmetric for RAID 5 and 6, the near layout for RAID 10). Pick a level, set the size of a write and press a data block to write that many blocks from it: each written byte goes up by one. The write is priced by md's rule above, stripe by stripe, and the cells it reads and writes are marked; where both ways would need a failed disk, the model reads every surviving block of the stripe instead. Press a disk's name to fail it, and restart to rebuild what it held from the others. With the crash on, the next write stops after its data blocks reach the disks, all of them in this model, and before its parity does (on a mirror, after the first copy).",
        )
        .goal(
            "ios4",
            "In RAID 5, make one write that costs exactly four I/Os.",
            fig("raid-stripe"),
            "level=raid5&ios=4",
            "A write of one block: set the size to 1 and press any data block. md counts 2 reads for read-modify-write (the block and P) against 4 for reconstruct-write (the four other data blocks of the stripe), takes the smaller, and does 2 reads and 2 writes. It still costs 4 with another data disk failed, since reconstruct-write would then need the failed disk. With the written block's own disk failed, or P's, it is the other way round: 4 reads and 1 write, 5 I/Os.
\nThe figure started at two blocks for a reason: there the counts tie, 3 against 3, and md gives the tie to reconstruct-write, 3 reads and 3 writes, 6. Every larger write inside a healthy stripe costs 6 too, down to the full stripe, which reads nothing and writes all six blocks. That is why databases and filesystems on RAID 5 try to write whole stripes: the four I/Os of a small write are the expensive case: four I/Os to change one block, against six for a whole stripe of five.",
        )
        .hint("Which write needs the fewest old blocks read before its parity can be computed?")
        .number(
            "smallw",
            "Now a healthy six-disk RAID 6 (four data blocks, P and Q in each stripe). By md's rule, how many I/Os does a write of one block cost?",
            f64::from(small6),
            "I/Os",
            "6. Read-modify-write must read the old block, P and Q: 3 reads. Reconstruct-write must read the other three data blocks: 3 reads too. md's `rmw_level` for RAID 6 is `PARITY_ENABLE_RMW` (when the CPU code has an `xor_syndrome`, as the run below shows), so the tie goes to reconstruct-write; either way it is 3 reads, then D, P and Q written: 6 I/Os.
\nThe tempting 4 is RAID 5's count, forgetting Q. Pick RAID 6 in the figure and write one block to see md's choice: the other data of the stripe is read, not P and Q.",
        )
        .with(fig("raid-stripe").set("level", "raid6").set("size", 1))
        .hint("Count the reads each way needs: the old block and every syndrome, or the rest of the data.")
        .text(
            r#"
**RAID 6: P and Q.** One parity tells you a block is missing and what the XOR of everything was; with two lost blocks, one equation is not enough. H. Peter Anvin's "The mathematics of RAID-6" (last updated 20 December 2011) gives the second: treat each byte as an element of the field **GF(2⁸)**, where adding is XOR and multiplying is "boolean polynomial multiplication modulo the irreducible polynomial x⁸ + x⁴ + x³ + x² + 1", and for data disks D0 to Dn−1 (n ≤ 255) compute

    P = D0 + D1 + D2 + ... + Dn−1
    Q = g⁰·D0 + g¹·D1 + g²·D2 + ... + gⁿ⁻¹·Dn−1,   g = {02}

Each disk's byte is weighted by a different power of 2, so two unknowns give two independent equations. Lose Dx and Dy: compute Pxy and Qxy as if both were 0, and

    Dx = A·(P + Pxy) + B·(Q + Qxy),   Dy = (P + Pxy) + Dx
    A = gʸ⁻ˣ / (gʸ⁻ˣ + 1),   B = g⁻ˣ / (gʸ⁻ˣ + 1)

Lose Dx and P: Dx = (Q + Qx)·g⁻ˣ. Linux builds its tables from the same polynomial (`gfmul` in `lib/raid6/mktables.c` reduces by `0x1d`), and md numbers the data disks of a stripe 0, 1, 2, ... from the disk after Q (`raid6_idx_to_slot` in `raid5.c`): that number is the power of g. In the figure, pick RAID 6, fail two disks that hold data, and restart: the lines under the stripes show A, B and the bytes they give back.

Is all that multiplying slow? Loading the RAID 6 module and the XOR module on `laptopthree` makes the kernel time its implementations (`lib/raid6/algos.c`: a stripe of 8 disks, 6 of them data, one page each, for 16 timer ticks each):

```
$ sudo modprobe raid6_pq && sudo modprobe xor
$ sudo dmesg | grep -E 'raid6|xor:'
[ 6840.868894] raid6: avx2x4   gen() 39199 MB/s
[ 6840.885892] raid6: avx2x2   gen() 46684 MB/s
[ 6840.902892] raid6: avx2x1   gen() 41305 MB/s
[ 6840.902893] raid6: using algorithm avx2x2 gen() 46684 MB/s
[ 6840.919899] raid6: .... xor() 27344 MB/s, rmw enabled
[ 6840.919901] raid6: using avx2x2 recovery algorithm
[ 6840.927909] xor: automatically using best checksumming function   avx
```

One core of the laptop's i7-10510U computes P and Q over about 46 684 MiB of data a second, on data already in its cache (8 pages, 32 KiB, timed over and over: my reading of `algos.c`, so this is arithmetic, not memory or disk) (the kernel's MB is 2²⁰ bytes: the count of pages is shifted down by 20 − `PAGE_SHIFT`). A hard disk gives a couple of hundred MB/s: the arithmetic is not what limits a rebuild. `rmw enabled` is the `xor_syndrome` that lets md use read-modify-write on RAID 6 at all. The modules stay loaded; nothing else was changed.
"#,
        )
        .text(
            r#"
**The write hole.** A RAID 5 write changes two disks, the data and the parity, and lesson 1 showed a power cut losing a write that the drive had already acknowledged, held in its volatile cache. Nothing orders the two writes of a stripe on two disks either, and if a crash falls between them, the stripe's parity no longer matches its data. Nothing seems wrong: every block reads back as written. But if a disk then fails, its blocks are rebuilt from that parity, and come back wrong, including blocks that no write touched. `Documentation/driver-api/md/raid5-cache.rst` (v7.0): "an unclean shutdown can cause data in some stripes to not be in consistent state, eg, data and parity don't match ... This problem is called 'write hole'."

md's answers (`md.rst`, `mdadm(8)` `--consistency-policy`):

- By default, "Full resync is performed and all redundancy is regenerated when the array is started after unclean shutdown." The hole stays open until the resync has passed the stripe, so "If a raid5 or raid6 array is both dirty and degraded, it could have undetectable data corruption", and "md will normally refuse to start such an array". Starting it anyway "is normally done with" `mdadm --assemble --force`; the module parameter `start_dirty_degraded` does it at boot, for an array holding the root filesystem.
- A **write-intent bitmap** (`--bitmap=internal`) records which regions have writes in flight, so that the resync after a crash covers only those: "Resync assisted by a write-intent bitmap." It shortens the resync; it does not change what a failure before it finishes does.
- A **journal** device (`--write-journal`, an SSD): "For raid4/5/6, journal device is used to log transactions and replay after unclean shutdown." In its default write-through mode, data and parity go to the journal first, and "The two-step write will guarantee MD can recover correct data after unclean shutdown even the array is degraded" (`raid5-cache.rst`).
- A **partial parity log** (`--consistency-policy=ppl`), RAID 5 only: "Partial parity for a write operation is the XOR of stripe data chunks not modified by this write", written before the new data and parity, kept in the member disks' metadata area; "Write performance is reduced by up to 30%-40%" (`raid5-ppl.rst`). It "does not protect from losing in-flight data, only from silent data corruption": if the disk being written is the one lost, "it is possible to have arbitrary data in the written part of a stripe".

ZFS's RAID-Z has no hole to close: OpenZFS's RAIDZ page says it "eliminates the RAID-5 “write hole” (in which data and parity become inconsistent after a power loss)", and its stripe width is "dynamic". My reading of why, from lesson 2's copy-on-write: every block is written whole, data and parity together, to space that held nothing live, and only then does a new tree point at it; a crash before the switch leaves the old, consistent stripes untouched.
"#,
        )
        .goal(
            "hole",
            "Fall into the write hole: make a crash and a disk failure leave a rebuilt block wrong, one that the interrupted write never touched.",
            fig("raid-stripe").set("size", 1),
            "wrong_at_least=1",
            "In RAID 5 (or 6): turn on the crash, write one block, say D0; then, before restarting, fail a disk that holds another data block of the same stripe, say disk 1 with D1; then restart. The write put D0's new byte on disk 0 and never reached P, so P is still the XOR of the old D0 with the rest. Rebuilding D1 as P + D0 + D2 + D3 + D4 adds the new D0 to a sum that held the old one, and D1 comes back changed by exactly old D0 + new D0: 0x65 (`e`) becomes 0x64.
\nmd would have refused to start this array, dirty and degraded, unless forced with `mdadm --assemble --force`; the figure starts it so that you can see why. Restart before failing the disk and you get md's resync instead: parity recomputed from the data as it is on the disks, so every later rebuild returns what the disks held. That may be a half-finished write, which is the filesystem's journal's business (lesson 2), not md's; in the figure every data block of the interrupted write landed. Fail P's disk (or in RAID 6 Q's), or the disk of D0 itself, and nothing at rest is lost: only the other data blocks of the interrupted stripe are rebuilt through the stale parity, and every disk's block in the other stripe comes back right. On a mirror the hole cannot appear: each copy holds the old or the new byte of the block that was being written, never a wrong byte of another.",
        )
        .hint("The crash leaves one stripe's parity stale. Which rebuild uses that parity to compute a block?")
        .multi(
            "closehole",
            "Which of these close the RAID 5 write hole, so that a crash followed by a disk failure cannot leave wrong a rebuilt block that the interrupted write never touched?",
            &[
                "A write-intent bitmap, `--bitmap=internal`",
                "A journal device, `--write-journal`, in its default write-through mode",
                "A partial parity log, `--consistency-policy=ppl`",
                "md's full resync at the next start after the crash",
                "ZFS's RAID-Z in place of md",
            ],
            &[1, 2, 4],
            "The journal, the partial parity log and RAID-Z. The journal holds data and parity before either reaches the array, so replay can finish the stripe even with a disk missing. The partial parity log keeps, before each write, the XOR of the chunks the write does not change, which with the chunks it does change gives a parity matching the stripe whichever of its writes finished. RAID-Z never rewrites a live stripe in place. Two limits: PPL protects only the untouched blocks, so if the disk being written is the one lost, its block may come back as anything (`raid5-ppl.rst`), as in plain RAID 5; and the journal's protection lasts while the journal device does: \"cache disk failure means the array is exposed to 'write hole' again\" (`raid5-cache.rst`).
\nThe bitmap and the resync are the tempting ones. Both repair parity after a crash, and both leave a window: until the resync reaches the stripe, its parity is stale, and a disk failing in that window rebuilds through it. The bitmap only makes the window shorter, by resyncing only what was being written. That is why md, without a journal or PPL, refuses to start an array that is dirty and degraded at once, unless forced.",
        )
        .text(
            r#"
**Erasure codes.** RAID 5 and 6 are two members of a family. An **erasure code** cuts data into **k** data chunks, computes **m** parity chunks, and stores the k + m on different disks or machines; if any k of them survive, the data can be computed back. A code with that property, the most that m extra chunks can buy, is called **MDS** (maximum distance separable). RAID 5 is k + 1, RAID 6 is k + 2, and three copies are 1 + 2. Ceph's documentation (Umbrella) speaks of K, "The number of data chunks into which an object is divided", and M, "The number of coding chunks computed by the encoding function".

The usual code for any m is **Reed-Solomon**, and Plank's "A Tutorial on Reed-Solomon Coding for Fault-Tolerance in RAID-like Systems" (Software, Practice and Experience 27(9), 1997) builds it for programmers. Its arithmetic is in GF(2ʷ), for bytes w = 8. Addition is XOR, so subtraction is too. Multiplication goes through two tables, as logarithms turn products into sums: `gfilog[i]` is the field element 2ⁱ, `gflog` its inverse. The tutorial's C:

```c
unsigned int prim_poly_8 = 0435;
...
  b = 1;
  for (log = 0; log < x_to_w-1; log++) {
    gflog[b] = (unsigned short) log;
    gfilog[log] = (unsigned short) b;
    b = b << 1;
    if (b & x_to_w) b = b ^ prim_poly;
  }
```

0435 in octal is 0x11d, the same polynomial as Linux's RAID 6. To multiply a by b, add their logs modulo 255 and look the sum up: a·b = gfilog[(gflog[a] + gflog[b]) mod 255], with 0 handled apart. For example 0x80 · 0x02: logs 7 and 1, gfilog[8] = 0x1d; shifting 0x80 left overflows the byte, and the overflow is replaced by the low byte of the polynomial. Anvin's paper has the same line: "{02}⁸ = {1d}".
"#,
        )
        .word(
            "gfmul",
            "In this field (polynomial 0x11d), gflog[0x53] = 206 and gflog[0xCA] = 73. What is 0x53 · 0xCA? Answer in hex.",
            &["0x8F", "8F", "0x8f", "8f"],
            "0x8F. 206 + 73 = 279, and 279 mod 255 = 24: the product is gfilog[24], 0x8F. The exponents live modulo 255 because the 255 non-zero elements form a cycle: 2²⁵⁵ = 1.
\nThe tempting answers are other arithmetics. 0x53 × 0xCA as integers is 0x417E, and keeping the low byte gives 0x7E: but ordinary multiplication has carries and no inverse for every byte, so Gaussian elimination over it fails. 0x99 is 0x53 + 0xCA in this field, an XOR. And 0x01 is the right answer in a different field: AES uses x⁸ + x⁴ + x³ + x + 1 (0x11b), where these two bytes are each other's inverse. The bytes are the same; which polynomial a system uses decides every parity it ever wrote.",
        )
        .hint("Add the two logarithms, reduce modulo 255, and look the sum up in gfilog: that is 2 to that power.")
        .text(
            r#"
**The coding matrix.** A Reed-Solomon code multiplies the k data bytes by a (k + m) × k **coding matrix** whose top k rows are the identity (so the data chunks are stored as they are) and whose bottom m rows make the parity. Decoding takes the rows of any k surviving chunks, a k × k matrix, inverts it, and multiplies the survivors by the inverse. So the matrix must have one property: every k × k matrix made of k of its rows is invertible.

The 1997 tutorial's matrix does not. Plank and Ding's "Note: Correction to the 1997 Tutorial on Reed-Solomon Coding" (SPE 35(2), 2005): it "does not have the properties claimed - that the deletion of any m rows results in an invertable [n × n] matrix". Their fix starts from a (k + m) × k **Vandermonde** matrix, row i being i⁰, i¹, ..., iᵏ⁻¹, which has the property, and applies column operations (swap two columns, multiply one by a non-zero element, add a multiple of one to another), which keep it, until the top k rows are the identity. Their worked example in GF(2⁴) is reproduced exactly in this lesson's tests. The 1997 matrix (an identity on top of rows jⁱ⁻¹) is fine for m ≤ 3 at every k: with rows j⁰, j¹ and j², the square pieces a decode can need are j, j², j + l, (j + l)², jl(j + l) and a Vandermonde determinant, none zero for distinct non-zero j and l (my check); with k = 3 and m = 4 in GF(2⁸), losing the three data chunks and the second parity leaves a singular matrix: data that four parities should protect, gone after four losses.

This standard-library Python script, run on this server (Python 3.14.4), builds the tables, builds the 4 + 2 matrix by Plank and Ding's construction, encodes 16 bytes, loses D1 and C0, decodes, and then tries every pair of losses:

```python
POLY = 0x11D                     # x^8 + x^4 + x^3 + x^2 + 1: Plank's 0435, Linux's
EXP, LOG = [0] * 255, [0] * 256
b = 1
for i in range(255):
    EXP[i], LOG[b] = b, i
    b <<= 1
    if b & 0x100:
        b ^= POLY

def mul(a, c):
    return 0 if a == 0 or c == 0 else EXP[(LOG[a] + LOG[c]) % 255]

def inv(a):
    return EXP[(255 - LOG[a]) % 255]

def coding_matrix(k, m):
    # Vandermonde rows i^j, then column operations until the top k rows are I.
    V = [[1 if j == 0 else (0 if i == 0 else EXP[LOG[i] * j % 255]) for j in range(k)]
         for i in range(k + m)]
    for r in range(k):
        if V[r][r] == 0:
            c = next(c for c in range(r + 1, k) if V[r][c])
            for row in V:
                row[r], row[c] = row[c], row[r]
        f = inv(V[r][r])
        for row in V:
            row[r] = mul(row[r], f)
        for c in range(k):
            if c != r and V[r][c]:
                f = V[r][c]
                for row in V:
                    row[c] ^= mul(f, row[r])
    return V
```

and, with a Gauss-Jordan `invert` and a matrix-times-chunks `apply` in the same field (left out here), it printed:

```
coding rows: ['1b 1c 12 14', '1c 1b 14 12']
parity: 87 86 3d 7e | 81 b0 11 0e
lost ['D1', 'C0'] rebuilt from ['D0', 'D2', 'D3', 'C1']
data back: b'Learn RAID well!' True
pairs of chunks lost: 15, decoded wrong or not at all: 0
```

So C0 = 1b·D0 + 1c·D1 + 12·D2 + 14·D3 and C1 = 1c·D0 + 1b·D1 + 14·D2 + 12·D3, byte by byte. The matrix is this lesson's own, by Plank and Ding's construction. Libraries choose other matrices (ISA-L's `gf_gen_rs_matrix` gives rows 1 1 1 1 and 1 2 4 8), so their parity bytes differ. The figure below is the same code on four bytes you choose.
"#,
        )
        .figure(
            fig("raid-gf"),
            "The 4 + 2 code of the script on four data bytes: D0 to D3, and the parities C0 and C1 computed from them with the coding rows shown. Pick a byte and slide its value. Press up to two chunks to lose them. The decode matrix is the rows of the first four surviving chunks; beside it, the identity that Gauss-Jordan elimination turns into its inverse. Each step swaps two rows, scales one so that its pivot is 1, or adds a multiple of one row to another, and the product it needs is shown through the log and antilog tables. At the end, the inverse times the surviving bytes gives the lost data back.",
        )
        .goal(
            "decode",
            "Lose two data chunks and step the inversion to the end, so that the code gives them back.",
            fig("raid-gf"),
            "data_lost=2&solved=1",
            &format!(
                "Press two of D0 to D3, then step. For D1 and D3 the decode matrix is the rows of D0, D2, C0 and C1, and Gauss-Jordan takes {} steps; the last column of numbers is the inverse, and its rows times the four surviving bytes give D1 and D3 back exactly. Any two of the six work: the tests decode all 15 pairs for every byte you could type in one chunk, which is the property Plank and Ding's construction guarantees.
\nLose only C0 and C1 and there is nothing to step: the decode matrix is the rows of the four data chunks, the identity, and decoding is reading the data. That is why a code that stores its data chunks as they are (a **systematic** code) costs nothing to read while it is whole: the arithmetic is paid only by rebuilds and by reads that hit a lost chunk.",
                lost_pair
            ),
        )
        .hint("Lose two of D0 to D3, not a parity chunk, then press the step button until it stops.")
        .text(
            r#"
**The price of a code.** Against replication, an erasure code is cheap in space. A k + m code stores (k + m) / k bytes for each byte of data and survives m losses: 10 + 4 stores 1.4 and survives 4, where three copies store 3 and survive 2. It costs elsewhere:

- **Repair reads k.** Rebuilding one lost chunk reads k others, from k machines: with 10 + 4, ten times what it restores. A copy is rebuilt by reading one copy.
- **Small updates.** Changing one data chunk changes all m parity chunks: RAID 5's read-modify-write, m times over.
- **Decoding takes CPU** for every rebuild and for every read that lands on a lost chunk.
- **Failure domains.** The code survives m losses only if no two chunks share what can fail together: k + m disks, or k + m hosts, or racks. Ceph's default profile in Umbrella is `k=2`, `m=2`, `plugin=isa`, `technique=reed_sol_van`, `crush-failure-domain=host`; it notes that a 4 + 2 profile has "the overhead ... 1.5" and recommends that a pool's `min_size` "be K+1 or greater to prevent loss of writes and loss of data".

**Locally repairable codes** trade a little space for cheaper repair. Huang et al., "Erasure Coding in Windows Azure Storage" (USENIX ATC 2012): their LRC (12, 2, 2) splits 12 data fragments into two groups of 6, each with a local parity, plus 2 global parities, 16 fragments in all and 1.33× the data; a lost data fragment is rebuilt from the 6 others of its group instead of 12. A (k, l, r) LRC decodes "arbitrary failures up to r + 1", any 3 for (12, 2, 2); of the smaller (6, 2, 2), the paper adds that it decodes "all the information-theoretically decodable four failure patterns, which accounts for 86% of all the four failures". A European example: LUMI's object store, LUMI-O, is Ceph, and LUMI's training material (not its operator documentation) says "each object is spread over 11 so-called storage nodes, spread over at least 6 racks", "with never more than 2 storage nodes in a single rack", and "only 8 storage nodes of an object are needed to recover the data": what a code with k = 8 over 11 chunks gives, though the material does not name the code.
"#,
        )
        .figure(
            fig("raid-ec"),
            "A k + m erasure code beside two and three copies of the same data, which are codes with k = 1. For each: the bytes stored per byte of data, the losses survived, the chunks read to rebuild one, and the chance of losing a stripe within a window of days. The model's rule: each of a stripe's disks fails within the window with probability 1 − e^(−rate × days / 365), independently of the others, and nothing is repaired before the window ends; the stripe is lost when more than m of its k + m disks fail, a binomial sum. The rate starts at Backblaze's 1.41% a year. Slide k, m, the rate and the window.",
        )
        .goal(
            "beat3x",
            "Find a code that stores at most 1.5 bytes per byte, survives three losses, and loses a stripe less often than three copies do, at the figure's starting rate and window.",
            fig("raid-ec"),
            "overhead_at_most=1.5&tolerates_at_least=3&beats_3x=1",
            &format!(
                "For example 6 + 3: 1.5 bytes per byte, half of three copies' 3, and four losses needed to lose a stripe instead of three. With each disk failing in a week with probability {} (1.41% a year), three copies lose a stripe with probability about p³, {}, and 6 + 3 with about 126 p⁴ (126 ways to choose 4 of 9 disks), {}: {} times less. 8 + 3, 10 + 4 and 12 + 4 also qualify.
\nThe tempting 4 + 2 has the same 1.5 overhead but survives only two losses, and 20 ways to pick 3 of its 6 disks: {}, about 20 times worse than three copies. Every extra parity chunk multiplies the safety by roughly 1 / p; every extra data chunk adds ways to fail. Push the rate up and the window out and wide codes lose their lead, since C(k + m, m + 1) grows with k. And the model leaves out what makes it optimistic: disks of one batch fail together, a rebuild reads k chunks and takes longer when k is large, and the window is as long as the repair is slow.",
                sci(p_week),
                sci(p3),
                sci(p63),
                tidy(p3 / p63, 0),
                sci(p42),
            ),
        )
        .hint("Three losses survived means m of at least 3. Then what does k have to be for (k + m) / k to stay at 1.5 or under?")
        .number(
            "repair",
            "A 10 + 4 pool loses one 20 TB disk full of chunks, each from a different stripe. How many TB must the cluster read to rebuild them?",
            200.0,
            "TB",
            "200 TB. Each lost chunk is rebuilt from 10 surviving chunks of its stripe, so 20 TB of lost chunks need 10 × 20 TB read, from many disks and, in a cluster, across the network. Three copies would read 20 TB.
\nThe tempting 20 TB counts what is written back, not what is read; and 260 TB (13 × 20) reads every survivor, which RAID 5's XOR needs but an MDS code does not: any 10 of the 13 do. This tenfold repair traffic is what LRC attacks, and why a cluster throttles its rebuilds.",
        )
        .hint("One lost chunk needs k surviving chunks of its stripe.")
        .text(&format!(
            r#"
**Rebuild time.** A rebuild writes the whole replacement disk, so it takes at least the disk's size over the rate it can be written. A 20 TB disk at 200 MB/s, with nothing else running: 20 × 10¹² / (200 × 10⁶) = 100 000 s, {} hours. md caps it: `md.c` keeps a guaranteed minimum of 1 000 KiB/s per disk (its log line: "minimum _guaranteed_  speed: %d KB/sec/disk") and a maximum, used when the disks are otherwise idle, of 200 000 KiB/s ("200 MB/sec by default"; `md.rst` gives the unit as kibibytes per second), tunable in `/proc/sys/dev/raid/speed_limit_min` and `_max` or per array in `sync_speed_min` and `sync_speed_max`. An array in use rebuilds slower, and for all that time it has one redundancy fewer.

**Unreadable sectors.** A drive's datasheet gives a bound on read errors it cannot correct. Seagate's Exos X20 sheet, as StorageReview's review of the 20 TB drive reproduces it (Seagate's own PDF could not be read here): "Non-recoverable Read Errors per Bits Read | 1 sector per 10E15", and "Max. Sustained Transfer Rate OD | 285MB/s". It is a specification limit the maker states, not a measured rate. Field studies find far fewer: Bairavasundaram et al., "An Analysis of Latent Sector Errors in Disk Drives" (SIGMETRICS 2007), followed 1.53 million disks for 32 months, and "A total of 3.45% of 1.53 million disks developed latent sector errors" (about 8.5% of the nearline ones); and "Latent sector errors are not independent of each other", with "a significant amount of spatial and temporal locality". The paper does not compare its figure with the datasheet bound; my reading is that disks scrubbed in full again and again for 32 months would have met errors far more often at the bound, so read as a forecast it overstates the risk. A RAID 5 of 8 such disks that loses one must read the other 7 in full: 7 × 20 TB = 1.12 × 10¹⁵ bits, and with no redundancy left, an unreadable sector there is a lost block. If errors came independently at exactly the bound, the number in 1.12 × 10¹⁵ bits would be Poisson with mean 1.12, and the chance of none e^(−1.12).

**Declustered parity** shortens the window. Instead of a group of n disks rebuilding onto one spare, stripes of width n are scattered over a larger pool with spare space on every disk, so that every survivor reads a little and writes a little. OpenZFS's dRAID is "a variant of raidz that provides integrated distributed hot spares", whose sequential resilver performance "scales with the number of disks divided by the stripe width (D+P)" (OpenZFS documentation, dRAID Howto; names like `draid1:4d:11c:1s`): faster by the pool's size over the stripe width at best, and replacing the failed disk afterwards, which the Howto calls "rebalancing", is "essentially a resilver" of one disk, run with redundancy already whole. IBM's declustered arrays in Storage Scale RAID do the same: data, parity and spare space spread over all the disks of an array, with "erased data ... rebuilt using all the operational disks" (IBM's Elastic Storage Server 5.0.0 documentation). JUPITER's 29 PB ExaFLASH and its 308 PB ExaSTORE are built from IBM Storage Scale System 6000 blocks (Jülich's JUPITER page); which RAID those blocks run, the page does not say.
"#,
            tidy(hours, 1),
        ))
        .about(
            "clean",
            "Under that assumption, what is the chance, in percent, that the 8-disk RAID 5 of 20 TB disks finishes its rebuild without meeting an unreadable sector?",
            clean * 100.0,
            1.0,
            "%",
            &format!(
                "About {}%. The rebuild reads 7 disks × 20 × 10¹² bytes × 8 = 1.12 × 10¹⁵ bits. At one error per 10¹⁵ bits, independently, the expected count is 1.12, and the chance of none is e^(−1.12) = {}: two rebuilds in three would hit a sector they cannot read, and RAID 5 has nothing left to correct it with.
\nThe tempting slip is to count bytes: 1.4 × 10¹⁴ bytes against a rate per bit gives e^(−0.14), {}%. The other is 1 − 1.12, a negative chance, from treating the expected number of errors as a probability. And the answer is only as good as its assumption: the 10¹⁵ is the datasheet's limit, not a rate anyone measured on your drives, and the field study above found errors rarer and clustered, so read as a forecast this overstates the risk. It shows the scaling, not the odds: the risk grows with the bits read, the size of each disk times their number, while the bound has not moved for years.",
                tidy(clean * 100.0, 1),
                tidy(clean, 3),
                tidy(bytes_slip * 100.0, 0),
            ),
        )
        .hint("Count the bits read in the rebuild, then e to the minus (bits / 10¹⁵).")
        .figure(
            fig("raid-rebuild"),
            "The rebuild of one failed disk in a group of disks you set, at a rate you set. The model's rules: the rebuild takes the disk's size over the rate; unreadable sectors come independently at the rating you pick; any other disk of the group fails at 1.41% a year (Backblaze's lifetime rate to Q2 2026), independently. RAID 5 finishes clean only with no unreadable sector in all it reads and no second failure. RAID 6 corrects an unreadable sector from P and Q (the lost disk and the bad sector are two erasures in that stripe), so it fails only if a second disk fails and an unreadable sector then follows in what is left to read (two errors in one stripe are left out, as far too rare to show). The declustered layout is RAID 6's stripes of the same width spread over a pool of 48 disks: its rebuild is faster by 48 / width at best, the dRAID rule (replacing the failed disk afterwards is a full resilver of one disk, run with redundancy already whole), and a second failure exposes only the stripes holding both failed disks, a share of (width − 1) / 47.",
        )
        .goal(
            "half",
            "With 8 disks and a rating of 1 in 10¹⁵ bits, find the smallest disk size at which RAID 5 finishes its rebuild clean less than half the time.",
            fig("raid-rebuild").set("size", 4),
            "disks=8&ure=15&raid5_half=1",
            &format!(
                "{} TB. The chance of a clean finish is e^(−7 × size × 8 × 10¹²/10¹⁵) = e^(−0.056 × size), times a second-failure term that is under 0.1% here; it falls below one half when 0.056 × size passes ln 2 = 0.693, at 12.4 TB: 12 TB still finishes clean 51.1% of the time, 13 TB 48.3%. At 1 in 10¹⁴ the line is at 2 TB, and at 1 in 10¹⁶ beyond the slider.
\nLook at the other rows on the way. RAID 6's chance stays near 100% at every size here: an unreadable sector during a one-disk rebuild is corrected from P and Q, and it takes a second failure during the rebuild to expose it; at 20 TB and 8 disks the model gives RAID 6 {}% and the declustered layout {}%, against RAID 5's {}%. This is the arithmetic that moved large disks from RAID 5 to RAID 6, and large pools to declustered layouts.",
                half5,
                tidy(rows[1].clean * 100.0, 3),
                tidy(rows[2].clean * 100.0, 4),
                tidy(rows[0].clean * 100.0, 1),
            ),
        )
        .hint("Slide the size up from 4 TB and watch RAID 5's chance cross 50%.")
        .text(
            r#"
**What RAID cannot see.** An array repairs what it knows is lost: a disk that is gone, a sector that returns an error. A disk that returns the wrong bytes without an error, a write that landed in the wrong place, a bit flipped on the way, is not lost to md; the bytes are read and passed on. md can look: writing `check` to the array's `sync_action` reads every stripe and compares, and `mismatch_cnt` counts "the number of sectors that were re-written, or (for `check`) would have been re-written" (`md.rst`). But a RAID 5 mismatch says that something in the stripe disagrees, not which block: one equation, one unknown too many.

That is what checksums are for. Lesson 2 showed ZFS checksumming every block when it is written and checking it when it is read; with redundancy beneath, it knows which copy or which chunk is wrong and rebuilds that one. A **scrub** does it to everything, before a failure makes it urgent: `zpool-scrub(8)` (OpenZFS's current manual page): "A normal scrub examines all data in the specified pools and verifies each block's checksum. For replicated (mirror, raidz, or draid) devices, ZFS automatically repairs any damage discovered during the scrub." Ceph's object store scrubs too, the subject of lesson 6. And a scrub run regularly is also the best defence against the last figure's unreadable sector: found while the redundancy is whole, it is rewritten from parity at no risk.

Not run in this lesson: an md array (the lab makes one out of files on his laptops, fails a member with `mdadm --fail`, watches `/proc/mdstat` rebuild it and measures degraded reads), and any measurement of a real disk's error rate.
"#,
        )
        .text(
            "**What you can do now**

- Give the usable capacity, the failures survived and the write cost of RAID 0, 1, 5, 6 and 10, and predict md's choice between read-modify-write and reconstruct-write for a write of any size.
- Compute a RAID 5 parity byte, and rebuild two lost RAID 6 blocks from P and Q with Anvin's formulas.
- Say what the write hole is, why md refuses an array that is dirty and degraded, and what a bitmap, a journal, a partial parity log and RAID-Z each do about it.
- Multiply in GF(2⁸) through its log tables, build a Reed-Solomon coding matrix as Plank and Ding do, and decode two lost chunks by inverting a matrix.
- Weigh a k + m code against replication in space, losses survived, repair reads and the chance of loss in a window, saying what the model assumes.
- Price a rebuild in hours and in its chance of an unreadable sector, and say why large disks went to RAID 6 and declustered layouts, and what only checksums and scrubs catch.

Next: a filesystem across many machines.",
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

/// Whether the number `want` names is `have`.
fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-9)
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

/// A small chance as people write it: "2.7 × 10⁻⁴".
#[allow(clippy::cast_possible_truncation)]
fn sci(x: f64) -> String {
    if x <= 0.0 {
        return "0".to_owned();
    }
    if x >= 0.001 {
        return tidy(x, 4);
    }
    let mut e = x.log10().floor() as i32;
    let mut mant = (x / 10_f64.powi(e) * 10.0).round() / 10.0;
    if mant >= 10.0 {
        mant /= 10.0;
        e += 1;
    }
    format!("{} × 10{}", tidy(mant, 1), sup(e))
}

/// An exponent in superscript digits.
fn sup(e: i32) -> String {
    e.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            _ => '⁹',
        })
        .collect()
}

// The field: GF(2^8) with x^8 + x^4 + x^3 + x^2 + 1.

/// The polynomial of Linux's RAID 6 (`mktables.c` reduces by its low byte,
/// 0x1d) and of Plank's tutorial (`prim_poly_8 = 0435`).
const POLY: u16 = 0x11d;

/// Antilog and log tables: `exp[i]` is 2 to the i, `log` its inverse.
#[derive(Debug)]
struct Tables {
    exp: [u8; 255],
    log: [u8; 256],
}

#[allow(clippy::cast_possible_truncation)]
const GF: Tables = {
    let mut exp = [0u8; 255];
    let mut log = [0u8; 256];
    let mut b: u16 = 1;
    let mut i = 0;
    while i < 255 {
        exp[i] = b as u8;
        log[b as usize] = i as u8;
        b <<= 1;
        if b & 0x100 != 0 {
            b ^= POLY;
        }
        i += 1;
    }
    Tables { exp, log }
};

fn glog(a: u8) -> usize {
    usize::from(GF.log[usize::from(a)])
}

/// 2 to the `i`.
fn gexp(i: usize) -> u8 {
    GF.exp[i % 255]
}

fn gmul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        0
    } else {
        gexp(glog(a) + glog(b))
    }
}

/// The inverse of a non-zero element.
fn ginv(a: u8) -> u8 {
    gexp(255 - glog(a))
}

/// `a` to the power `e`, with 0⁰ = 1 as in a Vandermonde matrix.
fn gpow(a: u8, e: usize) -> u8 {
    if e == 0 {
        1
    } else if a == 0 {
        0
    } else {
        gexp(glog(a) * e)
    }
}

/// Plank and Ding's coding matrix: a (k + m) × k Vandermonde matrix, then
/// column operations until its top k rows are the identity.
fn coding(k: usize, m: usize) -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = (0..k + m)
        .map(|i| {
            let i = u8::try_from(i).unwrap_or(0);
            (0..k).map(|j| gpow(i, j)).collect()
        })
        .collect();
    for r in 0..k {
        if v[r][r] == 0
            && let Some(c) = (r + 1..k).find(|&c| v[r][c] != 0)
        {
            for row in &mut v {
                row.swap(r, c);
            }
        }
        let f = ginv(v[r][r]);
        for row in &mut v {
            row[r] = gmul(row[r], f);
        }
        for c in 0..k {
            let f = v[r][c];
            if c != r && f != 0 {
                for row in &mut v {
                    let x = gmul(f, row[r]);
                    row[c] ^= x;
                }
            }
        }
    }
    v
}

/// The 4 + 2 coding matrix of the lesson.
fn code42() -> [[u8; 4]; 6] {
    let g = coding(4, 2);
    std::array::from_fn(|i| std::array::from_fn(|j| g[i][j]))
}

/// The two hex digits of a byte.
fn hex(b: u8) -> String {
    format!("{b:02x}")
}

// Six disks: raid-stripe.

const DISKS: usize = 6;
const ROWS: usize = 2;
/// What the data blocks hold at the start.
const START: &[u8; 12] = b"Learn RAID 6";
/// What a disk that cannot be read costs in md's count.
const CANNOT: usize = 2 * DISKS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Zero,
    One,
    Five,
    Six,
    Ten,
}

impl Level {
    const ALL: [Self; 5] = [Self::Zero, Self::One, Self::Five, Self::Six, Self::Ten];

    fn key(self) -> &'static str {
        match self {
            Self::Zero => "raid0",
            Self::One => "raid1",
            Self::Five => "raid5",
            Self::Six => "raid6",
            Self::Ten => "raid10",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Zero => "RAID 0",
            Self::One => "RAID 1",
            Self::Five => "RAID 5",
            Self::Six => "RAID 6",
            Self::Ten => "RAID 10",
        }
    }

    fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|l| l.key() == key)
            .unwrap_or(Self::Five)
    }

    /// Data blocks in the two stripes.
    fn data(self) -> usize {
        self.per_row() * ROWS
    }

    /// Data blocks in one stripe of six disks: the usable share.
    fn per_row(self) -> usize {
        match self {
            Self::Zero => 6,
            Self::One => 1,
            Self::Five => 5,
            Self::Six => 4,
            Self::Ten => 3,
        }
    }

    fn parity(self) -> bool {
        matches!(self, Self::Five | Self::Six)
    }

    fn mirror(self) -> bool {
        matches!(self, Self::One | Self::Ten)
    }
}

/// What a cell of a stripe holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Data(usize),
    P,
    Q,
}

/// What `disk` holds in stripe `row`, as md lays it out.
fn role(level: Level, row: usize, disk: usize) -> Role {
    match level {
        Level::Zero => Role::Data(row * DISKS + disk),
        Level::One => Role::Data(row),
        Level::Ten => Role::Data(row * 3 + disk / 2),
        Level::Five => {
            // ALGORITHM_LEFT_SYMMETRIC: pd_idx = data_disks - stripe % raid_disks.
            let pd = DISKS - 1 - row % DISKS;
            if disk == pd {
                Role::P
            } else {
                Role::Data(row * 5 + (disk + DISKS - pd - 1) % DISKS)
            }
        }
        Level::Six => {
            // pd_idx = raid_disks - 1 - stripe % raid_disks; qd_idx after it.
            let pd = DISKS - 1 - row % DISKS;
            let qd = (pd + 1) % DISKS;
            if disk == pd {
                Role::P
            } else if disk == qd {
                Role::Q
            } else {
                Role::Data(row * 4 + (disk + 2 * DISKS - pd - 2) % DISKS)
            }
        }
    }
}

/// The stripe of data block `i`.
fn row_of(level: Level, i: usize) -> usize {
    i / level.per_row()
}

/// The place of data block `i` in its stripe: the power of g in Q.
fn slot(level: Level, i: usize) -> usize {
    i % level.per_row()
}

/// P and Q of `row`, given each data disk's byte.
fn pq(level: Level, row: usize, value: impl Fn(usize) -> u8) -> (u8, u8) {
    (0..DISKS).fold((0, 0), |(p, q), disk| match role(level, row, disk) {
        Role::Data(i) => {
            let v = value(disk);
            (p ^ v, q ^ gmul(gexp(slot(level, i)), v))
        }
        _ => (p, q),
    })
}

/// How md writes one stripe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    /// No parity: each block is written where it goes.
    Plain,
    ReadModify,
    Reconstruct,
    /// Both ways need a failed disk: the model reads every survivor.
    Survivors,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::ReadModify => "read-modify-write",
            Self::Reconstruct => "reconstruct-write",
            Self::Survivors => "read all survivors",
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct RowCost {
    row: usize,
    method: Method,
    reads: usize,
    writes: usize,
}

#[derive(Clone, Debug)]
struct WriteLog {
    first: usize,
    last: usize,
    rows: Vec<RowCost>,
    /// (row, disk) of each cell read, and written.
    read: Vec<(usize, usize)>,
    wrote: Vec<(usize, usize)>,
    crashed: bool,
}

impl WriteLog {
    fn ios(&self) -> usize {
        self.rows.iter().map(|r| r.reads + r.writes).sum()
    }
}

#[derive(Clone, Debug, Default)]
struct RebuildLog {
    lines: Vec<String>,
    /// Data blocks rebuilt, with what they hold now and held before.
    rebuilt: Vec<(usize, u8, u8)>,
    /// (row, disk) of each cell rebuilt.
    cells: Vec<(usize, usize)>,
    disks: usize,
    resync: bool,
    forced: bool,
    refused: bool,
    /// Rebuilt blocks that the interrupted write never touched and that
    /// came back different.
    wrong: Vec<usize>,
}

/// Six disks as an md array.
#[derive(Clone, Debug)]
pub struct Stripe {
    level: Level,
    size: usize,
    crash: bool,
    cells: [[u8; DISKS]; ROWS],
    /// What each data block was last given.
    truth: Vec<u8>,
    failed: [bool; DISKS],
    /// The blocks of a write a crash interrupted: the array is dirty.
    dirty: Vec<usize>,
    write: Option<WriteLog>,
    rebuild: Option<RebuildLog>,
}

impl Stripe {
    pub fn new(spec: &FigureSpec) -> Self {
        let level = Level::from_key(spec.text("level", "raid5"));
        let size = stop(spec.number("size", 2.0), 1, 6) as usize;
        Self::fresh(level, size)
    }

    fn fresh(level: Level, size: usize) -> Self {
        let mut s = Self {
            level,
            size,
            crash: false,
            cells: [[0; DISKS]; ROWS],
            truth: START[..level.data()].to_vec(),
            failed: [false; DISKS],
            dirty: Vec::new(),
            write: None,
            rebuild: None,
        };
        for row in 0..ROWS {
            s.fill(row);
        }
        s
    }

    /// The I/Os of a write of `size` blocks from block `first` into a
    /// healthy array of `level`.
    fn healthy_cost(level: Level, first: usize, size: usize) -> u32 {
        let mut s = Self::fresh(level, size);
        s.write_from(first);
        s.write
            .map_or(0, |w| u32::try_from(w.ios()).unwrap_or(u32::MAX))
    }

    /// Puts on every working disk of `row` what the array means it to hold.
    fn fill(&mut self, row: usize) {
        let level = self.level;
        let truth = self.truth.clone();
        let (p, q) = pq(level, row, |disk| match role(level, row, disk) {
            Role::Data(i) => truth[i],
            _ => 0,
        });
        for disk in 0..DISKS {
            if !self.failed[disk] {
                self.cells[row][disk] = match role(level, row, disk) {
                    Role::Data(i) => truth[i],
                    Role::P => p,
                    Role::Q => q,
                };
            }
        }
    }

    fn failures(&self) -> usize {
        self.failed.iter().filter(|f| **f).count()
    }

    /// Whether more disks have failed than the level survives.
    fn lost(&self) -> bool {
        let n = self.failures();
        match self.level {
            Level::Zero => n > 0,
            Level::One => n == DISKS,
            Level::Five => n > 1,
            Level::Six => n > 2,
            Level::Ten => (0..3).any(|pair| self.failed[2 * pair] && self.failed[2 * pair + 1]),
        }
    }

    /// The first working disk that holds data block `i`.
    fn holder(&self, i: usize) -> Option<(usize, usize)> {
        let row = row_of(self.level, i);
        (0..DISKS)
            .find(|&d| !self.failed[d] && role(self.level, row, d) == Role::Data(i))
            .map(|d| (row, d))
    }

    /// md's price of writing the blocks `here` of `row`, and the cells
    /// read and written.
    fn price(
        &self,
        row: usize,
        here: &[usize],
        read: &mut Vec<(usize, usize)>,
        wrote: &mut Vec<(usize, usize)>,
    ) -> RowCost {
        let level = self.level;
        let mine = |r: Role| matches!(r, Role::Data(i) if here.contains(&i));
        let method = if level.parity() {
            // handle_stripe_dirtying: count the reads each way needs.
            let (mut rmw, mut rcw) = (0, 0);
            for disk in 0..DISKS {
                let cost = if self.failed[disk] { CANNOT } else { 1 };
                match role(level, row, disk) {
                    Role::Data(i) if here.contains(&i) => rmw += cost,
                    Role::Data(_) => rcw += cost,
                    Role::P | Role::Q => rmw += cost,
                }
            }
            if rmw.min(rcw) >= CANNOT {
                Method::Survivors
            } else if rmw < rcw {
                Method::ReadModify
            } else {
                Method::Reconstruct
            }
        } else {
            Method::Plain
        };
        let (mut reads, mut writes) = (0, 0);
        for disk in (0..DISKS).filter(|&d| !self.failed[d]) {
            let r = role(level, row, disk);
            let is_read = match method {
                Method::Plain => false,
                Method::ReadModify => mine(r) || matches!(r, Role::P | Role::Q),
                Method::Reconstruct => matches!(r, Role::Data(_)) && !mine(r),
                Method::Survivors => true,
            };
            if is_read {
                reads += 1;
                read.push((row, disk));
            }
            if mine(r) || matches!(r, Role::P | Role::Q) {
                writes += 1;
                wrote.push((row, disk));
            }
        }
        RowCost {
            row,
            method,
            reads,
            writes,
        }
    }

    /// Writes `self.size` blocks from data block `first`.
    fn write_from(&mut self, first: usize) {
        if self.lost() || !self.dirty.is_empty() || first >= self.level.data() {
            return;
        }
        let last = (first + self.size).min(self.level.data()) - 1;
        let blocks: Vec<usize> = (first..=last).collect();
        let (mut read, mut wrote) = (Vec::new(), Vec::new());
        let rows: Vec<RowCost> = (0..ROWS)
            .filter_map(|row| {
                let here: Vec<usize> = blocks
                    .iter()
                    .copied()
                    .filter(|&i| row_of(self.level, i) == row)
                    .collect();
                (!here.is_empty()).then(|| self.price(row, &here, &mut read, &mut wrote))
            })
            .collect();
        let crashed = self.crash && self.level != Level::Zero;
        for &i in &blocks {
            self.truth[i] = self.truth[i].wrapping_add(1);
        }
        if crashed {
            // The data reaches the disks (a mirror: its first copy), the
            // parity never does.
            for &i in &blocks {
                let row = row_of(self.level, i);
                let holders: Vec<usize> = (0..DISKS)
                    .filter(|&d| !self.failed[d] && role(self.level, row, d) == Role::Data(i))
                    .collect();
                let reach = if self.level.mirror() {
                    1
                } else {
                    holders.len()
                };
                for &d in holders.iter().take(reach) {
                    self.cells[row][d] = self.truth[i];
                }
            }
            self.dirty.clone_from(&blocks);
            self.crash = false;
        } else {
            for cost in &rows {
                self.fill(cost.row);
            }
        }
        self.write = Some(WriteLog {
            first,
            last,
            rows,
            read,
            wrote,
            crashed,
        });
        self.rebuild = None;
    }

    /// Starts the array again: a resync after a crash, or a rebuild of the
    /// failed disks onto new ones.
    fn restart(&mut self) {
        let failed: Vec<usize> = (0..DISKS).filter(|&d| self.failed[d]).collect();
        let mut log = RebuildLog::default();
        if self.lost() {
            log.refused = true;
            log.lines.push(format!(
                "{} lost: more than {} survives; the data is gone",
                counted(failed.len(), "disk", "disks"),
                self.level.name()
            ));
            self.rebuild = Some(log);
            self.write = None;
            return;
        }
        if failed.is_empty() {
            if self.dirty.is_empty() {
                return;
            }
            log.resync = true;
            for row in 0..ROWS {
                self.resync(row);
            }
            log.lines.push(if self.level.parity() {
                "Resync: parity recomputed from the data on the disks".to_owned()
            } else {
                "Resync: every copy made equal to the first".to_owned()
            });
        } else {
            log.disks = failed.len();
            log.forced = !self.dirty.is_empty() && self.level.parity();
            if log.forced {
                log.lines
                    .push("Dirty and degraded: started by force".to_owned());
            }
            for row in 0..ROWS {
                self.rebuild_row(row, &mut log);
            }
            self.failed = [false; DISKS];
            log.wrong = log
                .rebuilt
                .iter()
                .filter(|(i, now, _)| !self.dirty.contains(i) && *now != self.truth[*i])
                .map(|(i, _, _)| *i)
                .collect();
        }
        self.dirty.clear();
        self.rebuild = Some(log);
        self.write = None;
    }

    /// md's resync of one stripe.
    fn resync(&mut self, row: usize) {
        let level = self.level;
        if level.parity() {
            let cells = self.cells[row];
            let (p, q) = pq(level, row, |d| cells[d]);
            for disk in 0..DISKS {
                match role(level, row, disk) {
                    Role::P => self.cells[row][disk] = p,
                    Role::Q => self.cells[row][disk] = q,
                    Role::Data(_) => {}
                }
            }
        } else if level.mirror() {
            for disk in 0..DISKS {
                if let Role::Data(i) = role(level, row, disk)
                    && let Some((_, first)) = self.holder(i)
                {
                    self.cells[row][disk] = self.cells[row][first];
                }
            }
        }
    }

    /// Recomputes the failed cells of `row` from the cells that survive.
    fn rebuild_row(&mut self, row: usize, log: &mut RebuildLog) {
        let level = self.level;
        let gone: Vec<usize> = (0..DISKS).filter(|&d| self.failed[d]).collect();
        if gone.is_empty() {
            return;
        }
        let before = self.cells[row];
        let mut cells = self.cells[row];
        let survivors = |d: usize| !gone.contains(&d);
        match level {
            Level::Zero => return,
            Level::One | Level::Ten => {
                for &d in &gone {
                    if let Role::Data(i) = role(level, row, d)
                        && let Some(src) = (0..DISKS)
                            .find(|&s| survivors(s) && role(level, row, s) == Role::Data(i))
                    {
                        cells[d] = cells[src];
                        log.lines.push(format!(
                            "D{i} on disk {d} copied from disk {src}: {}",
                            hex(cells[d])
                        ));
                    }
                }
            }
            Level::Five => {
                let d = gone[0];
                let v = (0..DISKS)
                    .filter(|&s| s != d)
                    .fold(0, |acc, s| acc ^ cells[s]);
                cells[d] = v;
                log.lines.push(match role(level, row, d) {
                    Role::Data(i) => format!("D{i} = P + the other data = {}", hex(v)),
                    _ => format!("P of stripe {row} = the data's XOR = {}", hex(v)),
                });
            }
            Level::Six => self.six(row, &gone, &mut cells, log),
        }
        for &d in &gone {
            log.cells.push((row, d));
            if let Role::Data(i) = role(level, row, d) {
                log.rebuilt.push((i, cells[d], before[d]));
            }
        }
        self.cells[row] = cells;
    }

    /// RAID 6: the lost cells of one stripe from P, Q and the survivors,
    /// by Anvin's formulas.
    fn six(&self, row: usize, gone: &[usize], cells: &mut [u8; DISKS], log: &mut RebuildLog) {
        let level = self.level;
        let find = |want: Role| (0..DISKS).find(|&d| role(level, row, d) == want);
        let (Some(pd), Some(qd)) = (find(Role::P), find(Role::Q)) else {
            return;
        };
        let lost_data: Vec<(usize, usize)> = gone
            .iter()
            .filter_map(|&d| match role(level, row, d) {
                Role::Data(i) => Some((d, i)),
                _ => None,
            })
            .collect();
        // P and Q of the data that survives, with the lost data as 0.
        let partial = |cells: &[u8; DISKS]| {
            pq(level, row, |d| {
                if lost_data.iter().any(|(ld, _)| *ld == d) {
                    0
                } else {
                    cells[d]
                }
            })
        };
        let (pxy, qxy) = partial(cells);
        let p_lost = gone.contains(&pd);
        let q_lost = gone.contains(&qd);
        match lost_data.as_slice() {
            [] => {}
            [(d, i)] if !p_lost => {
                let v = cells[pd] ^ pxy;
                cells[*d] = v;
                log.lines
                    .push(format!("D{i} = P + the other data = {}", hex(v)));
            }
            [(d, i)] => {
                let x = slot(level, *i);
                let v = gmul(cells[qd] ^ qxy, gexp(255 - x));
                cells[*d] = v;
                log.lines.push(format!(
                    "D{i} = (Q + Qx) · g{} = {}",
                    sup(-i32::try_from(x).unwrap_or(0)),
                    hex(v)
                ));
            }
            [(dx, ix), (dy, iy), ..] => {
                let (x, y) = (slot(level, *ix), slot(level, *iy));
                let gyx = gexp(y + 255 - x);
                let denom = ginv(gyx ^ 1);
                let a = gmul(gyx, denom);
                let b = gmul(gexp(255 - x), denom);
                let vx = gmul(a, cells[pd] ^ pxy) ^ gmul(b, cells[qd] ^ qxy);
                let vy = cells[pd] ^ pxy ^ vx;
                cells[*dx] = vx;
                cells[*dy] = vy;
                log.lines.push(format!(
                    "D{ix}, D{iy} from P and Q: A = {}, B = {}",
                    hex(a),
                    hex(b)
                ));
                log.lines.push(format!(
                    "D{ix} = A(P + Pxy) + B(Q + Qxy) = {}, D{iy} = {}",
                    hex(vx),
                    hex(vy)
                ));
            }
        }
        if p_lost || q_lost {
            let (p, q) = pq(level, row, |d| cells[d]);
            if p_lost {
                cells[pd] = p;
            }
            if q_lost {
                cells[qd] = q;
            }
            log.lines.push(format!(
                "Stripe {row}: {} recomputed from the data",
                match (p_lost, q_lost) {
                    (true, true) => "P and Q",
                    (true, false) => "P",
                    _ => "Q",
                }
            ));
        }
    }

    fn survives(&self) -> &'static str {
        match self.level {
            Level::Zero => "no failure",
            Level::One => "5 failures",
            Level::Five => "1 failure",
            Level::Six => "2 failures",
            Level::Ten => "1 failure for certain, 3 if each is in a different pair",
        }
    }

    fn restart_label(&self) -> &'static str {
        if self.failures() > 0 {
            "Restart and rebuild"
        } else if self.dirty.is_empty() {
            "Restart"
        } else {
            "Restart and resync"
        }
    }

    fn status(&self) -> String {
        let n = self.failures();
        if self.lost() {
            format!(
                "{} failed, more than {} survives: data lost",
                counted(n, "disk", "disks"),
                self.level.name()
            )
        } else if !self.dirty.is_empty() {
            let rows: Vec<String> = (0..ROWS)
                .filter(|&r| self.dirty.iter().any(|&i| row_of(self.level, i) == r))
                .map(|r| r.to_string())
                .collect();
            format!(
                "Crashed: stripe {} inconsistent until restart{}",
                rows.join(" and "),
                if n > 0 { ", and degraded" } else { "" }
            )
        } else if n > 0 {
            format!("Degraded: {} failed", counted(n, "disk", "disks"))
        } else {
            "Healthy: every disk working".to_owned()
        }
    }
}

impl Figure for Stripe {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let level = self.level;
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "{}: six disks, two stripes; press a block to write",
                level.name()
            ),
        );
        let x_of = |d: usize| 10.0 + 64.0 * d as f64;
        for d in 0..DISKS {
            let failed = self.failed[d];
            svg.hit(&format!("disk:{d}"), &format!("Fail disk {d}"), |s| {
                s.rect(
                    (x_of(d), 22.0, 60.0, 28.0),
                    3.0,
                    if failed { "lf-fill-bad" } else { "lf-box" },
                );
                s.text(
                    (x_of(d) + 30.0, 34.0),
                    "lf-mid lf-small",
                    &format!("disk {d}"),
                );
                s.text(
                    (x_of(d) + 30.0, 46.0),
                    "lf-mid lf-tiny",
                    if failed { "failed" } else { "working" },
                );
            });
        }
        let (read, wrote) = self.write.as_ref().map_or((Vec::new(), Vec::new()), |w| {
            (w.read.clone(), w.wrote.clone())
        });
        let rebuilt = self
            .rebuild
            .as_ref()
            .map_or(Vec::new(), |r| r.cells.clone());
        let wrong: Vec<usize> = self
            .rebuild
            .as_ref()
            .map_or(Vec::new(), |r| r.wrong.clone());
        for row in 0..ROWS {
            let y = 58.0 + 58.0 * row as f64;
            for d in 0..DISKS {
                let x = x_of(d);
                let r = role(level, row, d);
                let failed = self.failed[d];
                let (label, class) = match r {
                    Role::Data(i) => (format!("D{i}"), "lf-c1"),
                    Role::P => ("P".to_owned(), "lf-c3"),
                    Role::Q => ("Q".to_owned(), "lf-c4"),
                };
                let tag = if failed {
                    ""
                } else if matches!(r, Role::Data(i) if wrong.contains(&i)) {
                    "wrong"
                } else if rebuilt.contains(&(row, d)) {
                    "rebuilt"
                } else if wrote.contains(&(row, d)) && read.contains(&(row, d)) {
                    "read, written"
                } else if wrote.contains(&(row, d)) {
                    "written"
                } else if read.contains(&(row, d)) {
                    "read"
                } else {
                    ""
                };
                let byte = if failed {
                    "lost".to_owned()
                } else {
                    hex(self.cells[row][d])
                };
                let fill = if failed {
                    "lf-fill-bad".to_owned()
                } else if tag.is_empty() {
                    class.to_owned()
                } else {
                    format!("{class} lf-chosen")
                };
                let body = |s: &mut Svg| {
                    s.rect((x, y, 60.0, 52.0), 3.0, &fill);
                    s.text((x + 30.0, y + 14.0), "lf-mid lf-small", &label);
                    s.text(
                        (x + 30.0, y + 35.0),
                        if failed {
                            "lf-mid lf-small lf-bad"
                        } else {
                            "lf-mid lf-digit"
                        },
                        &byte,
                    );
                    if !tag.is_empty() {
                        s.text(
                            (x + 30.0, y + 48.0),
                            if tag == "wrong" {
                                "lf-mid lf-tiny lf-bad"
                            } else {
                                "lf-mid lf-tiny"
                            },
                            tag,
                        );
                    }
                };
                match r {
                    Role::Data(i) => {
                        svg.hit(
                            &format!("blk:{i}"),
                            &format!("Write {} from D{i}", counted(self.size, "block", "blocks")),
                            body,
                        );
                    }
                    _ => {
                        body(&mut svg);
                    }
                }
            }
        }
        let mut y = 192.0;
        let mut line = |svg: &mut Svg, class: &str, text: &str| {
            svg.text((8.0, y), class, text);
            y += 17.0;
        };
        if let Some(w) = &self.write {
            for cost in &w.rows {
                line(
                    &mut svg,
                    "lf-small",
                    &format!(
                        "Stripe {}: {}, {} + {}",
                        cost.row,
                        cost.method.name(),
                        counted(cost.reads, "read", "reads"),
                        counted(cost.writes, "write", "writes")
                    ),
                );
            }
            line(
                &mut svg,
                "lf-small lf-bold",
                &format!(
                    "Write of D{} to D{}: {}{}",
                    w.first,
                    w.last,
                    counted(w.ios(), "I/O", "I/Os"),
                    if w.crashed {
                        "; the crash came before the parity"
                    } else {
                        ""
                    }
                ),
            );
        }
        if let Some(r) = &self.rebuild {
            for text in r.lines.iter().take(4) {
                line(&mut svg, "lf-small lf-mono", text);
            }
            if !r.wrong.is_empty() {
                let names: Vec<String> = r.wrong.iter().map(|i| format!("D{i}")).collect();
                line(
                    &mut svg,
                    "lf-small lf-bad",
                    &format!("Wrong after the rebuild: {}", names.join(", ")),
                );
            }
        }
        let status = self.status();
        svg.text(
            (8.0, 318.0),
            if self.lost() || !self.dirty.is_empty() {
                "lf-small lf-warn"
            } else {
                "lf-small lf-muted"
            },
            &status,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let at = Level::ALL
            .iter()
            .position(|l| *l == self.level)
            .unwrap_or(2);
        vec![
            pick(
                "level",
                "Level",
                &["RAID 0", "RAID 1", "RAID 5", "RAID 6", "RAID 10"],
                at,
            ),
            slider(
                "size",
                "Blocks in a write",
                (1.0, 6.0, 1.0),
                self.size as f64,
                counted(self.size, "block", "blocks"),
            ),
            toggle("crash", "Crash in the next write", self.crash),
            button(
                "restart",
                self.restart_label(),
                self.failures() > 0 || !self.dirty.is_empty(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("level") {
            *self = Self::fresh(Level::ALL[i.min(4)], self.size);
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 1, 6) as usize;
        }
        match action.pressed() {
            Some("crash") => self.crash = !self.crash,
            Some("restart") => self.restart(),
            _ => {}
        }
        if let Some(d) = action.hit("disk:").and_then(|d| d.parse::<usize>().ok())
            && d < DISKS
            && !self.failed[d]
        {
            self.failed[d] = true;
            self.rebuild = None;
        }
        if let Some(i) = action.hit("blk:").and_then(|i| i.parse::<usize>().ok()) {
            self.write_from(i);
        }
    }

    fn readout(&self) -> String {
        let level = self.level;
        let mut text = format!(
            "{} over six disks keeps {} of every 6 blocks for data and survives {}",
            level.name(),
            level.per_row(),
            self.survives()
        );
        if let Some(w) = &self.write {
            let ways: Vec<&str> = w.rows.iter().map(|r| r.method.name()).collect();
            let reads: usize = w.rows.iter().map(|r| r.reads).sum();
            let writes: usize = w.rows.iter().map(|r| r.writes).sum();
            text.push_str(&format!(
                "; the write of D{} to D{} cost {} and {}, {} ({}){}",
                w.first,
                w.last,
                counted(reads, "read", "reads"),
                counted(writes, "write", "writes"),
                counted(w.ios(), "I/O", "I/Os"),
                ways.join(", then "),
                if w.crashed {
                    ", and a crash stopped it after the data and before the parity"
                } else {
                    ""
                }
            ));
        }
        if let Some(r) = &self.rebuild {
            if r.refused {
                text.push_str("; too many disks are lost to rebuild anything");
            } else if r.resync {
                text.push_str("; the restart resynced the array, so its parity matches its data");
            } else {
                let blocks: Vec<String> = r
                    .rebuilt
                    .iter()
                    .map(|(i, now, _)| format!("D{i} = {}", hex(*now)))
                    .collect();
                text.push_str(&format!(
                    "; the restart rebuilt {}{}",
                    counted(r.disks, "disk", "disks"),
                    if blocks.is_empty() {
                        String::new()
                    } else {
                        format!(", giving {}", blocks.join(", "))
                    }
                ));
                if !r.wrong.is_empty() {
                    let bad: Vec<String> = r
                        .wrong
                        .iter()
                        .map(|&i| format!("D{i}, which should hold {}", hex(self.truth[i])))
                        .collect();
                    text.push_str(&format!(
                        ", from stale parity: wrong are {}",
                        bad.join(" and ")
                    ));
                }
            }
        }
        text.push_str(&format!("; {}.", self.status().to_lowercase()));
        text
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "level" => want == self.level.key(),
            "ios" => self
                .write
                .as_ref()
                .is_some_and(|w| is(want, w.ios() as f64)),
            "failed" => is(want, self.failures() as f64),
            "lost" => flag(want, self.lost()),
            "wrong_at_least" => want
                .parse::<usize>()
                .is_ok_and(|n| self.rebuild.as_ref().is_some_and(|r| r.wrong.len() >= n)),
            "rebuilt_disks" => want.parse::<usize>().is_ok_and(|n| {
                self.rebuild
                    .as_ref()
                    .is_some_and(|r| !r.refused && r.disks == n && r.wrong.is_empty())
            }),
            _ => false,
        })
    }
}

// A 4 + 2 code by hand: raid-gf.

/// One step of Gauss-Jordan elimination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Swap(usize, usize),
    Scale(usize, u8),
    AddRow { to: usize, factor: u8, from: usize },
}

/// A decode matrix with the identity beside it.
type Aug = [[u8; 8]; 4];

/// The steps that invert `b`, each with the matrix after it.
fn gauss(b: &[[u8; 4]; 4]) -> Vec<(Op, Aug)> {
    let mut m: Aug = [[0; 8]; 4];
    for (r, row) in m.iter_mut().enumerate() {
        row[..4].copy_from_slice(&b[r]);
        row[4 + r] = 1;
    }
    let mut out = Vec::new();
    for c in 0..4 {
        if m[c][c] == 0
            && let Some(p) = (c + 1..4).find(|&p| m[p][c] != 0)
        {
            m.swap(c, p);
            out.push((Op::Swap(c, p), m));
        }
        let pivot = m[c][c];
        if pivot == 0 {
            break;
        }
        if pivot != 1 {
            let f = ginv(pivot);
            for x in &mut m[c] {
                *x = gmul(*x, f);
            }
            out.push((Op::Scale(c, f), m));
        }
        for r in 0..4 {
            let factor = m[r][c];
            if r != c && factor != 0 {
                let src = m[c];
                for (x, y) in m[r].iter_mut().zip(src) {
                    *x ^= gmul(factor, y);
                }
                out.push((
                    Op::AddRow {
                        to: r,
                        factor,
                        from: c,
                    },
                    m,
                ));
            }
        }
    }
    out
}

const CHUNK_NAMES: [&str; 6] = ["D0", "D1", "D2", "D3", "C0", "C1"];

/// A 4 + 2 Reed-Solomon code worked by hand.
#[derive(Clone, Debug)]
pub struct Field {
    data: [u8; 4],
    edit: usize,
    lost: Vec<usize>,
    step: usize,
}

impl Field {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut data = *b"RAID";
        for (i, d) in data.iter_mut().enumerate() {
            *d = stop(spec.number(&format!("d{i}"), f64::from(*d)), 0, 255) as u8;
        }
        Self {
            data,
            edit: 0,
            lost: Vec::new(),
            step: 0,
        }
    }

    /// The steps for a given pair of lost chunks.
    fn steps_for(lost: [usize; 2]) -> Vec<(Op, Aug)> {
        let f = Self {
            data: *b"RAID",
            edit: 0,
            lost: lost.to_vec(),
            step: 0,
        };
        f.ops()
    }

    fn chunks(&self) -> [u8; 6] {
        let g = code42();
        std::array::from_fn(|i| {
            g[i].iter()
                .zip(self.data)
                .fold(0, |acc, (&f, d)| acc ^ gmul(f, d))
        })
    }

    /// The first four chunks that survive.
    fn kept(&self) -> [usize; 4] {
        let mut kept = [0; 4];
        for (slot, i) in kept
            .iter_mut()
            .zip((0..6).filter(|i| !self.lost.contains(i)))
        {
            *slot = i;
        }
        kept
    }

    fn decode_matrix(&self) -> [[u8; 4]; 4] {
        let g = code42();
        let kept = self.kept();
        std::array::from_fn(|r| g[kept[r]])
    }

    fn ops(&self) -> Vec<(Op, Aug)> {
        gauss(&self.decode_matrix())
    }

    fn data_lost(&self) -> usize {
        self.lost.iter().filter(|&&i| i < 4).count()
    }

    fn identity(&self) -> bool {
        self.kept() == [0, 1, 2, 3]
    }

    fn solved(&self) -> bool {
        self.step >= self.ops().len()
    }

    /// The matrix after the steps taken so far.
    fn now(&self) -> Aug {
        let ops = self.ops();
        if self.step == 0 {
            let b = self.decode_matrix();
            std::array::from_fn(|r| {
                std::array::from_fn(|c| if c < 4 { b[r][c] } else { u8::from(c - 4 == r) })
            })
        } else {
            ops[self.step.min(ops.len()) - 1].1
        }
    }

    /// The data computed back from the four kept chunks, once inverted.
    fn decoded(&self) -> Option<[u8; 4]> {
        if !self.solved() {
            return None;
        }
        let m = self.now();
        let chunks = self.chunks();
        let kept = self.kept();
        Some(std::array::from_fn(|j| {
            (0..4).fold(0, |acc, t| acc ^ gmul(m[j][4 + t], chunks[kept[t]]))
        }))
    }

    /// What the last step did, and one product it needed through the tables.
    fn step_text(&self) -> (String, String) {
        let ops = self.ops();
        if self.step == 0 {
            return if ops.is_empty() {
                (
                    "Nothing to invert: the decode matrix is the identity".to_owned(),
                    // Drawn in a monospace font: short enough for the figure.
                    "All four data chunks are there: decoding is reading them".to_owned(),
                )
            } else {
                (
                    format!(
                        "{} to invert it; press Next step",
                        counted(ops.len(), "step", "steps")
                    ),
                    "a·b = exp[(log a + log b) mod 255], through the tables".to_owned(),
                )
            };
        }
        let at = self.step.min(ops.len());
        let before = if at == 1 {
            let b = self.decode_matrix();
            std::array::from_fn(|r| {
                std::array::from_fn(|c| if c < 4 { b[r][c] } else { u8::from(c - 4 == r) })
            })
        } else {
            ops[at - 2].1
        };
        let product = |a: u8, b: u8| {
            let (la, lb) = (glog(a), glog(b));
            format!(
                "{} · {} = exp[({la} + {lb}) mod 255] = exp[{}] = {}",
                hex(a),
                hex(b),
                (la + lb) % 255,
                hex(gmul(a, b))
            )
        };
        match ops[at - 1].0 {
            Op::Swap(a, b) => (
                format!("Step {at} of {}: swap rows {a} and {b}", ops.len()),
                "A zero pivot: another row takes its place".to_owned(),
            ),
            Op::Scale(r, f) => (
                format!(
                    "Step {at} of {}: row {r} × {}, the inverse of its pivot",
                    ops.len(),
                    hex(f)
                ),
                product(before[r][r], f),
            ),
            Op::AddRow { to, factor, from } => {
                let x = before[from].iter().copied().find(|&x| x > 1).unwrap_or(1);
                (
                    format!(
                        "Step {at} of {}: row {to} + {} × row {from}",
                        ops.len(),
                        hex(factor)
                    ),
                    product(factor, x),
                )
            }
        }
    }

    fn changed_row(&self) -> Option<usize> {
        let ops = self.ops();
        if self.step == 0 || ops.is_empty() {
            return None;
        }
        Some(match ops[self.step.min(ops.len()) - 1].0 {
            Op::Swap(a, _) | Op::Scale(a, _) => a,
            Op::AddRow { to, .. } => to,
        })
    }
}

impl Figure for Field {
    fn size(&self) -> (u32, u32) {
        (400, 316)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            "A 4 + 2 Reed-Solomon code over GF(2⁸), polynomial 0x11d",
        );
        let chunks = self.chunks();
        for (i, name) in CHUNK_NAMES.iter().enumerate() {
            let x = 8.0 + 66.0 * i as f64;
            let lost = self.lost.contains(&i);
            let class = if lost {
                "lf-fill-bad"
            } else if i < 4 {
                "lf-c1"
            } else {
                "lf-c3"
            };
            let chosen = i == self.edit && !lost;
            svg.hit(
                &format!("chunk:{i}"),
                &format!("{} {name}", if lost { "Restore" } else { "Lose" }),
                |s| {
                    s.rect(
                        (x, 22.0, 58.0, 42.0),
                        3.0,
                        &if chosen {
                            format!("{class} lf-chosen")
                        } else {
                            class.to_owned()
                        },
                    );
                    s.text((x + 29.0, 35.0), "lf-mid lf-small", name);
                    s.text(
                        (x + 29.0, 56.0),
                        if lost {
                            "lf-mid lf-small lf-bad"
                        } else {
                            "lf-mid lf-digit"
                        },
                        &if lost {
                            "lost".to_owned()
                        } else {
                            hex(chunks[i])
                        },
                    );
                },
            );
        }
        let g = code42();
        for (n, row) in g[4..].iter().enumerate() {
            svg.text(
                (8.0, 80.0 + 14.0 * n as f64),
                "lf-small lf-mono",
                &format!(
                    "C{n} = {}·D0 + {}·D1 + {}·D2 + {}·D3",
                    hex(row[0]),
                    hex(row[1]),
                    hex(row[2]),
                    hex(row[3])
                ),
            );
        }
        let kept = self.kept();
        let names: Vec<&str> = kept.iter().map(|&k| CHUNK_NAMES[k]).collect();
        svg.text(
            (8.0, 118.0),
            "lf-small",
            &format!("Decode matrix: rows of {}", names.join(", ")),
        );
        svg.text((372.0, 118.0), "lf-end lf-small lf-muted", "inverse");
        let m = self.now();
        let changed = self.changed_row();
        for (r, row) in m.iter().enumerate() {
            let y = 126.0 + 20.0 * r as f64;
            if changed == Some(r) {
                svg.rect((32.0, y, 362.0, 18.0), 3.0, "lf-soft lf-flash");
            }
            svg.text((8.0, y + 13.0), "lf-small", &format!("row {r}"));
            for (c, x) in row.iter().enumerate() {
                let cx = 62.0 + 40.0 * c as f64 + if c >= 4 { 12.0 } else { 0.0 };
                svg.text((cx, y + 13.0), "lf-mid lf-small lf-mono", &hex(*x));
            }
        }
        svg.line((211.0, 126.0), (211.0, 204.0), "lf-rule");
        let (what, product) = self.step_text();
        svg.text((8.0, 226.0), "lf-small", &what);
        svg.text((8.0, 244.0), "lf-small lf-mono", &product);
        let result = match self.decoded() {
            Some(back) if !self.identity() => {
                let lost: Vec<String> = (0..4)
                    .filter(|i| self.lost.contains(i))
                    .map(|i| format!("D{i} = {}", hex(back[i])))
                    .collect();
                if lost.is_empty() {
                    "Inverted: the data is the inverse times the kept chunks".to_owned()
                } else {
                    format!("Decoded: {}, the bytes that were lost", lost.join(", "))
                }
            }
            Some(_) => "Lost parity is recomputed from the data, not decoded".to_owned(),
            None => format!(
                "{} lost; a 4 + 2 code survives any 2",
                counted(self.lost.len(), "chunk", "chunks")
            ),
        };
        svg.text(
            (8.0, 268.0),
            if self.decoded().is_some() && self.data_lost() > 0 {
                "lf-small lf-good"
            } else {
                "lf-small"
            },
            &result,
        );
        svg.text(
            (8.0, 292.0),
            "lf-small lf-muted",
            &format!(
                "Data: {} {} {} {}; press a chunk to lose or restore it",
                hex(self.data[0]),
                hex(self.data[1]),
                hex(self.data[2]),
                hex(self.data[3])
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let v = self.data[self.edit];
        vec![
            pick("byte", "Byte to set", &["D0", "D1", "D2", "D3"], self.edit),
            slider(
                "value",
                "Its value",
                (0.0, 255.0, 1.0),
                f64::from(v),
                format!("0x{v:02x}"),
            ),
            button("next", "Next step", !self.solved()),
            button("again", "Start the inversion again", self.step > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("byte") {
            self.edit = i.min(3);
        }
        if let Some(v) = action.set("value") {
            self.data[self.edit] = u8::try_from(stop(v, 0, 255)).unwrap_or(0);
            self.step = 0;
        }
        match action.pressed() {
            Some("next") if !self.solved() => self.step += 1,
            Some("again") => self.step = 0,
            _ => {}
        }
        if let Some(i) = action.hit("chunk:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some(at) = self.lost.iter().position(|&l| l == i) {
                self.lost.remove(at);
            } else if i < 6 && self.lost.len() < 2 {
                self.lost.push(i);
                self.lost.sort_unstable();
            }
            self.step = 0;
        }
    }

    fn readout(&self) -> String {
        let c = self.chunks();
        let lost: Vec<&str> = self.lost.iter().map(|&i| CHUNK_NAMES[i]).collect();
        let kept: Vec<&str> = self.kept().iter().map(|&k| CHUNK_NAMES[k]).collect();
        let ops = self.ops().len();
        let state = match self.decoded() {
            _ if ops == 0 => "it is the identity, so nothing needs inverting".to_owned(),
            Some(back) => {
                let got: Vec<String> = (0..4)
                    .filter(|i| self.lost.contains(i))
                    .map(|i| format!("D{i} = {}", hex(back[i])))
                    .collect();
                format!(
                    "inverted in {}, it gives back {}",
                    counted(ops, "step", "steps"),
                    if got.is_empty() {
                        "the data".to_owned()
                    } else {
                        got.join(" and ")
                    }
                )
            }
            None => format!("its inversion is at step {} of {ops}", self.step),
        };
        format!(
            "D0 to D3 hold {} {} {} {}, so C0 = {} and C1 = {}; {} lost, the decode matrix is the rows of {}, and {}.",
            hex(c[0]),
            hex(c[1]),
            hex(c[2]),
            hex(c[3]),
            hex(c[4]),
            hex(c[5]),
            if lost.is_empty() {
                "nothing is".to_owned()
            } else {
                format!(
                    "{} {}",
                    lost.join(" and "),
                    if lost.len() == 1 { "is" } else { "are" }
                )
            },
            kept.join(", "),
            state
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "data_lost" => is(want, self.data_lost() as f64),
            "lost" => is(want, self.lost.len() as f64),
            "solved" => flag(
                want,
                self.solved() && (self.step > 0 || self.ops().is_empty()),
            ),
            "identity" => flag(want, self.identity()),
            _ => false,
        })
    }
}

// A code beside replication: raid-ec.

/// A k + m code, two copies and three copies, and the chance of loss.
#[derive(Clone, Debug)]
pub struct Code {
    k: u32,
    m: u32,
    /// Failures per drive-year, in hundredths of a percent.
    afr: u32,
    days: u32,
}

/// One layout's numbers.
#[derive(Clone, Copy, Debug)]
struct Layout {
    k: u32,
    m: u32,
    loss: f64,
}

impl Layout {
    fn overhead(self) -> f64 {
        f64::from(self.k + self.m) / f64::from(self.k)
    }
}

impl Code {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            k: stop(spec.number("k", 4.0), 1, 16),
            m: stop(spec.number("m", 2.0), 0, 6),
            afr: stop(spec.number("afr", 141.0), 20, 600),
            days: stop(spec.number("days", 7.0), 1, 30),
        }
    }

    fn rate(&self) -> f64 {
        f64::from(self.afr) / 10_000.0
    }

    fn p(&self) -> f64 {
        window_p(self.rate(), f64::from(self.days))
    }

    fn layouts(&self) -> [Layout; 3] {
        let p = self.p();
        let of = |k, m| Layout {
            k,
            m,
            loss: loss(k, m, p),
        };
        [of(self.k, self.m), of(1, 1), of(1, 2)]
    }

    fn beats_3x(&self) -> bool {
        let [code, _, three] = self.layouts();
        code.loss < three.loss
    }
}

impl Figure for Code {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (k, m) = (self.k, self.m);
        let n = k + m;
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!("A {k} + {m} erasure code beside two and three copies"),
        );
        let w = (384.0 / f64::from(n)).min(26.0);
        for i in 0..n {
            svg.rect(
                (8.0 + w * f64::from(i), 24.0, w - 2.0, 18.0),
                2.0,
                if i < k { "lf-c1" } else { "lf-c3" },
            );
        }
        svg.text(
            (8.0, 58.0),
            "lf-small",
            &format!(
                "{} and {}: any {k} of the {n} give the data back",
                counted(k as usize, "data chunk", "data chunks"),
                counted(m as usize, "parity chunk", "parity chunks")
            ),
        );
        let heads = [
            (170.0, "stored"),
            (232.0, "survives"),
            (310.0, "rebuild reads"),
            (392.0, "loss in window"),
        ];
        for (x, head) in heads {
            svg.text((x, 82.0), "lf-end lf-tiny lf-muted", head);
        }
        svg.line((8.0, 88.0), (392.0, 88.0), "lf-rule");
        let names = [
            format!("{k} + {m} code"),
            "2 copies".to_owned(),
            "3 copies".to_owned(),
        ];
        let layouts = self.layouts();
        for (i, (l, name)) in layouts.iter().zip(&names).enumerate() {
            let y = 106.0 + 22.0 * i as f64;
            let class = if i == 0 {
                "lf-small lf-bold"
            } else {
                "lf-small"
            };
            svg.text((8.0, y), class, name);
            svg.text(
                (170.0, y),
                "lf-end lf-small",
                &format!("{}×", tidy(l.overhead(), 3)),
            );
            svg.text((232.0, y), "lf-end lf-small", &l.m.to_string());
            svg.text(
                (310.0, y),
                "lf-end lf-small",
                &counted(l.k as usize, "chunk", "chunks"),
            );
            svg.text((392.0, y), "lf-end lf-small", &sci(l.loss));
        }
        svg.line((8.0, 172.0), (392.0, 172.0), "lf-rule");
        svg.text(
            (8.0, 190.0),
            "lf-small",
            &format!("Needs {n} failure domains, one chunk in each, to survive {m} lost"),
        );
        svg.text(
            (8.0, 208.0),
            "lf-small",
            &format!(
                "A disk fails within {} with chance {}",
                counted(self.days as usize, "day", "days"),
                sci(self.p())
            ),
        );
        svg.text(
            (8.0, 226.0),
            "lf-small lf-muted",
            &format!(
                "({}% a year, independently; lost if more than {m} of {n} fail)",
                tidy(self.rate() * 100.0, 2)
            ),
        );
        let [code, _, three] = layouts;
        let verdict = if self.beats_3x() {
            format!(
                "Safer than 3 copies, in {}% of their space",
                tidy(code.overhead() / 3.0 * 100.0, 1)
            )
        } else {
            format!(
                "Less safe than 3 copies: {} times their chance of loss",
                tidy(code.loss / three.loss, 1)
            )
        };
        svg.text(
            (8.0, 250.0),
            if self.beats_3x() {
                "lf-small lf-good"
            } else {
                "lf-small lf-warn"
            },
            &verdict,
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "k",
                "Data chunks k",
                (1.0, 16.0, 1.0),
                f64::from(self.k),
                self.k.to_string(),
            ),
            slider(
                "m",
                "Parity chunks m",
                (0.0, 6.0, 1.0),
                f64::from(self.m),
                self.m.to_string(),
            ),
            slider(
                "afr",
                "Disk failures a year",
                (20.0, 600.0, 1.0),
                f64::from(self.afr),
                format!("{}%", tidy(self.rate() * 100.0, 2)),
            ),
            slider(
                "days",
                "Window",
                (1.0, 30.0, 1.0),
                f64::from(self.days),
                counted(self.days as usize, "day", "days"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("k") {
            self.k = stop(v, 1, 16);
        }
        if let Some(v) = action.set("m") {
            self.m = stop(v, 0, 6);
        }
        if let Some(v) = action.set("afr") {
            self.afr = stop(v, 20, 600);
        }
        if let Some(v) = action.set("days") {
            self.days = stop(v, 1, 30);
        }
    }

    fn readout(&self) -> String {
        let [code, two, three] = self.layouts();
        format!(
            "A {} + {} code stores {} bytes per byte of data, survives {}, reads {} to rebuild one and needs {} failure domains; with each disk failing within {} with chance {}, it loses a stripe with chance {}, against {} for two copies and {} for three.",
            self.k,
            self.m,
            tidy(code.overhead(), 3),
            counted(self.m as usize, "loss", "losses"),
            counted(self.k as usize, "chunk", "chunks"),
            self.k + self.m,
            counted(self.days as usize, "day", "days"),
            sci(self.p()),
            sci(code.loss),
            sci(two.loss),
            sci(three.loss),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let [code, ..] = self.layouts();
        all_wanted(goal, |key, want| match key {
            "k" => is(want, f64::from(self.k)),
            "m" => is(want, f64::from(self.m)),
            "overhead_at_most" => want
                .parse::<f64>()
                .is_ok_and(|x| code.overhead() <= x + 1e-9),
            "tolerates_at_least" => want.parse::<u32>().is_ok_and(|x| self.m >= x),
            "beats_3x" => flag(want, self.beats_3x()),
            _ => false,
        })
    }
}

// One rebuild, three layouts: raid-rebuild.

/// Failures per drive-year of the other disks during a rebuild.
const REBUILD_AFR: f64 = 0.0141;
/// Disks in the declustered pool.
const POOL: f64 = 48.0;
/// The ratings that can be picked: one unreadable sector in so many bits.
const RATINGS: [f64; 3] = [1e14, 1e15, 1e16];

/// One layout's rebuild.
#[derive(Clone, Copy, Debug)]
struct Outcome {
    hours: f64,
    clean: f64,
}

/// The chance that a double-parity rebuild finishes clean: it fails only if
/// another disk fails (chance `q`, at a time spread evenly over the
/// rebuild) and an unreadable sector then comes in what is left to read
/// (`bits_rate` expected errors over the whole rebuild).
fn double_clean(q: f64, bits_rate: f64) -> f64 {
    let after = if bits_rate > 0.0 {
        1.0 + (-bits_rate).exp_m1() / bits_rate
    } else {
        0.0
    };
    1.0 - q * after
}

/// The rebuild of one failed disk.
#[derive(Clone, Debug)]
pub struct Rebuild {
    /// Terabytes per disk.
    size: u32,
    /// MB/s of the rebuild.
    rate: u32,
    disks: u32,
    /// Which of `RATINGS`.
    ure: usize,
}

impl Rebuild {
    pub fn new(spec: &FigureSpec) -> Self {
        let ure = match spec.text("ure", "15") {
            "14" => 0,
            "16" => 2,
            _ => 1,
        };
        Self {
            size: stop(spec.number("size", 20.0), 1, 30),
            rate: stop(spec.number("rate", 200.0), 50, 300),
            disks: stop(spec.number("disks", 8.0), 3, 16),
            ure,
        }
    }

    fn per(&self) -> f64 {
        RATINGS[self.ure.min(2)]
    }

    /// RAID 5, RAID 6 and the declustered layout.
    fn rows(&self) -> [Outcome; 3] {
        let n = f64::from(self.disks);
        let size = f64::from(self.size);
        let h = rebuild_hours(size, f64::from(self.rate));
        let per = self.per();
        let second = |others: f64, hours: f64| -(-others * REBUILD_AFR * hours / 8760.0).exp_m1();
        let raid5 = no_error(bits_of(n - 1.0, size), per) * (1.0 - second(n - 1.0, h));
        let b6 = bits_of(n - 2.0, size) / per;
        let raid6 = double_clean(second(n - 1.0, h), b6);
        let hd = h * n / POOL;
        let declustered = double_clean(second(POOL - 1.0, hd), b6 * (n - 1.0) / (POOL - 1.0));
        [
            Outcome {
                hours: h,
                clean: raid5,
            },
            Outcome {
                hours: h,
                clean: raid6,
            },
            Outcome {
                hours: hd,
                clean: declustered,
            },
        ]
    }

    /// The smallest disk size, in TB, at which RAID 5 finishes clean less
    /// than half the time.
    fn half_size(disks: u32, rate: u32, per: f64) -> u32 {
        (1..=30)
            .find(|&size| {
                let r = Self {
                    size,
                    rate,
                    disks,
                    ure: RATINGS
                        .iter()
                        .position(|x| (x - per).abs() < 1.0)
                        .unwrap_or(1),
                };
                r.rows()[0].clean < 0.5
            })
            .unwrap_or(31)
    }

    fn half(&self) -> bool {
        self.size == Self::half_size(self.disks, self.rate, self.per())
    }
}

fn pct(x: f64) -> String {
    if x > 0.9999 && x < 1.0 {
        format!("{}%", tidy(x * 100.0, 4))
    } else {
        format!("{}%", tidy(x * 100.0, 1))
    }
}

const RATING_NAMES: [&str; 3] = ["1 in 10¹⁴ bits", "1 in 10¹⁵ bits", "1 in 10¹⁶ bits"];

impl Figure for Rebuild {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let n = self.disks;
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!("One failed {} TB disk in a group of {n}", self.size),
        );
        let bits = bits_of(f64::from(n - 1), f64::from(self.size));
        svg.text(
            (8.0, 34.0),
            "lf-small",
            &format!(
                "RAID 5 reads {} × {} TB = {} bits; {} expected errors",
                n - 1,
                self.size,
                sci_big(bits),
                tidy(bits / self.per(), 3)
            ),
        );
        let names = [
            "RAID 5".to_owned(),
            "RAID 6".to_owned(),
            format!("Declustered, width {n}, pool of 48"),
        ];
        for (i, (row, name)) in self.rows().iter().zip(&names).enumerate() {
            let y = 56.0 + 62.0 * i as f64;
            svg.text((8.0, y + 12.0), "lf-small lf-bold", name);
            svg.text(
                (392.0, y + 12.0),
                "lf-end lf-small",
                &format!("{} h", tidy(row.hours, 1)),
            );
            svg.rect((8.0, y + 18.0, 384.0, 14.0), 3.0, "lf-box");
            svg.rect(
                (8.0, y + 18.0, (384.0 * row.clean).max(1.5), 14.0),
                3.0,
                if row.clean >= 0.5 {
                    "lf-fill-good"
                } else {
                    "lf-fill-bad"
                },
            );
            svg.text(
                (8.0, y + 48.0),
                "lf-small",
                &format!("finishes clean {} of the time", pct(row.clean)),
            );
        }
        svg.text(
            (8.0, 252.0),
            "lf-small lf-muted",
            &format!("Unreadable sectors: {}", RATING_NAMES[self.ure.min(2)]),
        );
        svg.text(
            (8.0, 270.0),
            "lf-small lf-muted",
            "Other disks fail at 1.41% a year, independently",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "Disk size",
                (1.0, 30.0, 1.0),
                f64::from(self.size),
                format!("{} TB", self.size),
            ),
            slider(
                "rate",
                "Rebuild rate",
                (50.0, 300.0, 10.0),
                f64::from(self.rate),
                format!("{} MB/s", self.rate),
            ),
            slider(
                "disks",
                "Disks in the group",
                (3.0, 16.0, 1.0),
                f64::from(self.disks),
                self.disks.to_string(),
            ),
            pick(
                "ure",
                "Unreadable sectors",
                &["1 in 10¹⁴", "1 in 10¹⁵", "1 in 10¹⁶"],
                self.ure,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.size = stop(v, 1, 30);
        }
        if let Some(v) = action.set("rate") {
            self.rate = stop(v, 50, 300);
        }
        if let Some(v) = action.set("disks") {
            self.disks = stop(v, 3, 16);
        }
        if let Some(i) = action.picked("ure") {
            self.ure = i.min(2);
        }
    }

    fn readout(&self) -> String {
        let [r5, r6, dc] = self.rows();
        format!(
            "Rebuilding one {} TB disk of {} at {} MB/s takes {} hours; with unreadable sectors at {}, RAID 5 finishes clean {} of the time, RAID 6 {}, and the declustered layout, in {} hours, {}.",
            self.size,
            self.disks,
            self.rate,
            tidy(r5.hours, 1),
            RATING_NAMES[self.ure.min(2)],
            pct(r5.clean),
            pct(r6.clean),
            tidy(dc.hours, 1),
            pct(dc.clean),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "size" => is(want, f64::from(self.size)),
            "disks" => is(want, f64::from(self.disks)),
            "ure" => match want {
                "14" => self.ure == 0,
                "15" => self.ure == 1,
                "16" => self.ure == 2,
                _ => false,
            },
            "raid5_half" => flag(want, self.half()),
            _ => false,
        })
    }
}

/// A large count in powers of ten: "1.12 × 10¹⁵".
#[allow(clippy::cast_possible_truncation)]
fn sci_big(x: f64) -> String {
    let e = x.log10().floor() as i32;
    format!("{} × 10{}", tidy(x / 10_f64.powi(e), 2), sup(e))
}

/// A whole number, grouped, for text.
#[allow(dead_code, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(value: f64) -> String {
    grouped(value.round().max(0.0) as u128)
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

    fn choose_(id: &str, i: usize) -> Action {
        Action::Pick(id.to_owned(), i)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// A small field of 2^w elements, built as Plank's `setup_tables`.
    fn small_field(w: u32, poly: u32) -> (Vec<u32>, Vec<u32>) {
        let n = 1u32 << w;
        let mut log = vec![0; n as usize];
        let mut ilog = vec![0; n as usize];
        let mut b = 1u32;
        for l in 0..n - 1 {
            log[b as usize] = l;
            ilog[l as usize] = b;
            b <<= 1;
            if b & n != 0 {
                b ^= poly;
            }
        }
        (log, ilog)
    }

    #[test]
    fn plank_and_ding_in_gf16() {
        // Table 1 of the tutorial and of the correction: prim_poly_4 = 023.
        let (log, ilog) = small_field(4, 0o23);
        assert_eq!(log[1..], [0, 1, 4, 2, 8, 5, 10, 3, 14, 9, 7, 6, 13, 11, 12]);
        assert_eq!(
            ilog[..15],
            [1, 2, 4, 8, 3, 6, 12, 11, 5, 10, 7, 14, 15, 13, 9]
        );
        let mul = |a: u32, b: u32| {
            if a == 0 || b == 0 {
                0
            } else {
                ilog[((log[a as usize] + log[b as usize]) % 15) as usize]
            }
        };
        let div = |a: u32, b: u32| ilog[((log[a as usize] + 15 - log[b as usize]) % 15) as usize];
        // The tutorial's worked arithmetic, and its erratum: 3 / 7 = 10.
        assert_eq!(mul(3, 7), 9);
        assert_eq!(mul(13, 10), 11);
        assert_eq!(div(13, 10), 3);
        assert_eq!(div(3, 7), 10);
        // The correction's example: n = 3, m = 3 over GF(2^4).
        let pow = |a: u32, e: u32| (0..e).fold(1, |acc, _| mul(acc, a));
        let mut v: Vec<Vec<u32>> = (0..6)
            .map(|i| (0..3).map(|j| pow(i, j)).collect())
            .collect();
        for r in 0..3 {
            assert_ne!(v[r][r], 0);
            if r == 2 {
                // "since f(2,2) ≠ 1", the last column is divided by it: 6.
                assert_eq!(v[2][2], 6);
            }
            let f = div(1, v[r][r]);
            for row in &mut v {
                row[r] = mul(row[r], f);
            }
            for c in 0..3 {
                let f = v[r][c];
                if c != r && f != 0 {
                    for row in &mut v {
                        let x = mul(f, row[r]);
                        row[c] ^= x;
                    }
                }
            }
        }
        assert_eq!(v[3..], [vec![1, 1, 1], vec![15, 8, 6], vec![14, 9, 6]]);
    }

    #[test]
    fn the_field_of_the_lesson() {
        // Anvin: {02}^8 = {1d}; Plank's 0435 is Linux's 0x11d.
        assert_eq!(POLY, 0o435);
        assert_eq!(gexp(8), 0x1d);
        assert_eq!(gmul(0x80, 0x02), 0x1d);
        assert_eq!((glog(0x80), glog(0x02)), (7, 1));
        // The question: 0x53 · 0xCA.
        assert_eq!((glog(0x53), glog(0xca)), (206, 73));
        assert_eq!((206 + 73) % 255, 24);
        assert_eq!(gexp(24), 0x8f);
        assert_eq!(gmul(0x53, 0xca), 0x8f);
        // The tempting answers: integers, XOR, and AES's field.
        assert_eq!(0x53u32 * 0xca, 0x417e);
        assert_eq!(0x53 ^ 0xca, 0x99);
        let aes = |mut a: u8, mut b: u8| {
            let mut r = 0u8;
            while b != 0 {
                if b & 1 != 0 {
                    r ^= a;
                }
                a = (a << 1) ^ if a & 0x80 != 0 { 0x1b } else { 0 };
                b >>= 1;
            }
            r
        };
        assert_eq!(aes(0x53, 0xca), 0x01);
        // Every non-zero element has an inverse, and 2 generates them all.
        for a in 1..=255u8 {
            assert_eq!(gmul(a, ginv(a)), 1);
        }
        let mut seen = [false; 256];
        for i in 0..255 {
            seen[usize::from(gexp(i))] = true;
        }
        assert_eq!(seen.iter().filter(|s| **s).count(), 255);
    }

    /// The rank of a matrix over GF(2^8).
    fn rank(rows: &[Vec<u8>]) -> usize {
        let mut m: Vec<Vec<u8>> = rows.to_vec();
        let width = m.first().map_or(0, Vec::len);
        let mut rk = 0;
        for c in 0..width {
            let Some(p) = (rk..m.len()).find(|&r| m[r][c] != 0) else {
                continue;
            };
            m.swap(rk, p);
            let f = ginv(m[rk][c]);
            m[rk] = m[rk].iter().map(|&x| gmul(x, f)).collect();
            for r in 0..m.len() {
                let g = m[r][c];
                if r != rk && g != 0 {
                    let src = m[rk].clone();
                    for (x, y) in m[r].iter_mut().zip(src) {
                        *x ^= gmul(g, y);
                    }
                }
            }
            rk += 1;
        }
        rk
    }

    #[test]
    fn the_four_plus_two_code_of_the_script() {
        let g = code42();
        assert_eq!(
            g[..4],
            [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]
        );
        assert_eq!(g[4], [0x1b, 0x1c, 0x12, 0x14]);
        assert_eq!(g[5], [0x1c, 0x1b, 0x14, 0x12]);
        // "Learn RAID well!" in four chunks of four bytes.
        let data: [&[u8; 4]; 4] = [b"Lear", b"n RA", b"ID w", b"ell!"];
        let parity = |row: [u8; 4]| -> Vec<u8> {
            (0..4)
                .map(|b| (0..4).fold(0, |acc, j| acc ^ gmul(row[j], data[j][b])))
                .collect()
        };
        assert_eq!(parity(g[4]), [0x87, 0x86, 0x3d, 0x7e]);
        assert_eq!(parity(g[5]), [0x81, 0xb0, 0x11, 0x0e]);
        // Any 4 of the 6 rows are invertible: every pair of losses decodes.
        let all: Vec<Vec<u8>> = g.iter().map(|r| r.to_vec()).collect();
        for a in 0..6 {
            for b in a + 1..6 {
                let rows: Vec<Vec<u8>> = (0..6)
                    .filter(|&i| i != a && i != b)
                    .map(|i| all[i].clone())
                    .collect();
                assert_eq!(rank(&rows), 4, "lost {a} and {b}");
            }
        }
    }

    #[test]
    fn the_1997_matrix_fails_where_the_lesson_says() {
        // Identity on top of rows j^(i-1), j = 1..k, as the tutorial has it.
        let tutorial = |k: usize, m: usize| -> Vec<Vec<u8>> {
            let mut a: Vec<Vec<u8>> = (0..k)
                .map(|i| (0..k).map(|j| u8::from(i == j)).collect())
                .collect();
            for i in 0..m {
                a.push(
                    (0..k)
                        .map(|j| gpow(u8::try_from(j + 1).unwrap_or(0), i))
                        .collect(),
                );
            }
            a
        };
        let a = tutorial(3, 4);
        // Lose D0, D1, D2 and the second checksum (row 5).
        let rows: Vec<Vec<u8>> = [3, 4, 6].iter().map(|&i| a[i].clone()).collect();
        assert!(rank(&rows) < 3);
        // With m = 2 and m = 3 it holds for k up to 12 here.
        for m in 2..=3 {
            for k in 2..=12 {
                let a = tutorial(k, m);
                let n = k + m;
                for mask in 0u32..(1 << n) {
                    if mask.count_ones() as usize == m {
                        let rows: Vec<Vec<u8>> = (0..n)
                            .filter(|i| mask & (1 << i) == 0)
                            .map(|i| a[i].clone())
                            .collect();
                        assert_eq!(rank(&rows), k, "k {k}, m {m}");
                    }
                }
            }
        }
        // Plank and Ding's construction holds where the tutorial's fails.
        let c: Vec<Vec<u8>> = coding(3, 4);
        for mask in 0u32..(1 << 7) {
            if mask.count_ones() == 4 {
                let rows: Vec<Vec<u8>> = (0..7)
                    .filter(|i| mask & (1 << i) == 0)
                    .map(|i| c[i].clone())
                    .collect();
                assert_eq!(rank(&rows), 3);
            }
        }
    }

    #[test]
    fn the_numbers_of_the_text() {
        assert_eq!(tidy(failures_a_year(1000.0, 0.0141), 1), "14.1");
        assert_eq!(tidy(1.0 / (24.0 * 0.0141), 1), "3");
        // Usable capacity of six 20 TB disks.
        let usable: Vec<usize> = [Level::Zero, Level::One, Level::Ten, Level::Five, Level::Six]
            .iter()
            .map(|l| l.per_row() * 20)
            .collect();
        assert_eq!(usable, [120, 20, 60, 100, 80]);
        // Rebuild and unreadable sectors.
        assert!((rebuild_hours(20.0, 200.0) * 3600.0 - 100_000.0).abs() < 1e-6);
        assert_eq!(tidy(rebuild_hours(20.0, 200.0), 1), "27.8");
        let bits = bits_of(7.0, 20.0);
        assert!((bits - 1.12e15).abs() < 1.0);
        assert_eq!(tidy(no_error(bits, 1e15), 3), "0.326");
        assert_eq!(tidy(no_error(bits / 8.0, 1e15) * 100.0, 0), "87");
        assert_eq!(sci_big(bits), "1.12 × 10¹⁵");
        // A week at 1.41% a year, and the codes of the beat3x explanation.
        let p = window_p(0.0141, 7.0);
        assert_eq!(sci(p), "2.7 × 10⁻⁴");
        assert!((loss(1, 2, p) - p.powi(3)).abs() < 1e-20);
        assert!((loss(6, 3, p) / (126.0 * p.powi(4)) - 1.0).abs() < 0.01);
        assert!((loss(4, 2, p) / (20.0 * p.powi(3)) - 1.0).abs() < 0.01);
        assert_eq!(sci(loss(1, 2, p)), "2 × 10⁻¹¹");
        assert_eq!(sci(loss(6, 3, p)), "6.7 × 10⁻¹³");
        assert_eq!(tidy(loss(1, 2, p) / loss(6, 3, p), 0), "29");
        assert_eq!(sci(loss(4, 2, p)), "4 × 10⁻¹⁰");
        assert!((choose(9, 4) - 126.0).abs() < 1e-9 && (choose(6, 3) - 20.0).abs() < 1e-9);
        // LRC (12, 2, 2): 16 fragments, 1.33 times the data.
        assert_eq!(tidy(16.0 / 12.0, 2), "1.33");
        assert_eq!(sup(-11), "⁻¹¹");
        assert_eq!(sci(1.0e-9), "1 × 10⁻⁹");
        assert_eq!(sci(9.96e-5), "1 × 10⁻⁴");
    }

    #[test]
    fn md_lays_out_raid5_and_raid6_left_symmetric() {
        let names = |level: Level, row: usize| -> Vec<String> {
            (0..DISKS)
                .map(|d| match role(level, row, d) {
                    Role::Data(i) => format!("D{i}"),
                    Role::P => "P".to_owned(),
                    Role::Q => "Q".to_owned(),
                })
                .collect()
        };
        assert_eq!(names(Level::Five, 0), ["D0", "D1", "D2", "D3", "D4", "P"]);
        assert_eq!(names(Level::Five, 1), ["D6", "D7", "D8", "D9", "P", "D5"]);
        assert_eq!(names(Level::Six, 0), ["Q", "D0", "D1", "D2", "D3", "P"]);
        assert_eq!(names(Level::Six, 1), ["D4", "D5", "D6", "D7", "P", "Q"]);
        assert_eq!(names(Level::Ten, 1), ["D3", "D3", "D4", "D4", "D5", "D5"]);
        assert_eq!(names(Level::One, 1), ["D1"; 6]);
        // Q weights the data by g to its place, counted from the disk after Q.
        let s = Stripe::fresh(Level::Six, 1);
        let d: Vec<u8> = START[..4].to_vec();
        let q = d
            .iter()
            .enumerate()
            .fold(0, |acc, (j, &v)| acc ^ gmul(gexp(j), v));
        let p = d.iter().fold(0, |acc, &v| acc ^ v);
        assert_eq!((s.cells[0][5], s.cells[0][0]), (p, q));
    }

    #[test]
    fn md_prices_raid5_writes() {
        // Healthy: one block 4, every larger write inside a stripe 6.
        for first in 0..5 {
            assert_eq!(Stripe::healthy_cost(Level::Five, first, 1), 4);
        }
        assert_eq!(Stripe::healthy_cost(Level::Five, 0, 2), 6);
        assert_eq!(Stripe::healthy_cost(Level::Five, 0, 3), 6);
        assert_eq!(Stripe::healthy_cost(Level::Five, 0, 4), 6);
        assert_eq!(Stripe::healthy_cost(Level::Five, 0, 5), 6);
        // Two blocks tie at 3 reads each, and reconstruct-write wins.
        let mut s = Stripe::fresh(Level::Five, 2);
        s.write_from(0);
        let w = s.write.clone().expect("written");
        assert_eq!(w.rows[0].method, Method::Reconstruct);
        assert_eq!((w.rows[0].reads, w.rows[0].writes), (3, 3));
        // RAID 6, one block: 3 against 3, reconstruct-write, 6 I/Os.
        for first in 0..4 {
            assert_eq!(Stripe::healthy_cost(Level::Six, first, 1), 6);
        }
        let mut s = Stripe::fresh(Level::Six, 1);
        s.write_from(1);
        let w = s.write.clone().expect("written");
        assert_eq!(w.rows[0].method, Method::Reconstruct);
        // Every state in which a RAID 5 write costs 4: one block, with its
        // own disk and P's working.
        for failed in std::iter::once(None).chain((0..DISKS).map(Some)) {
            for size in 1..=6 {
                for first in 0..10 {
                    let mut s = Stripe::fresh(Level::Five, size);
                    if let Some(d) = failed {
                        s.act(&hit(&format!("disk:{d}")));
                    }
                    s.act(&hit(&format!("blk:{first}")));
                    let ios = s.write.as_ref().map_or(0, WriteLog::ios);
                    let row = row_of(Level::Five, first);
                    let own = (0..DISKS)
                        .find(|&d| role(Level::Five, row, d) == Role::Data(first))
                        .expect("holder");
                    let pd = (0..DISKS)
                        .find(|&d| role(Level::Five, row, d) == Role::P)
                        .expect("P");
                    let alone = size == 1 || first == 9;
                    let expect = alone && failed != Some(own) && failed != Some(pd);
                    assert_eq!(
                        ios == 4,
                        expect,
                        "failed {failed:?} size {size} first {first}"
                    );
                    if size == 1 && (failed == Some(own) || failed == Some(pd)) {
                        assert_eq!(ios, 5);
                    }
                }
            }
        }
    }

    #[test]
    fn a_four_io_write_reaches_the_goal() {
        let mut s = Stripe::new(&fig("raid-stripe"));
        assert!(!s.reached("level=raid5&ios=4"));
        s.act(&hit("blk:3"));
        assert!(!s.reached("level=raid5&ios=4"));
        assert!(s.reached("ios=6"));
        s.act(&set("size", 1.0));
        s.act(&hit("blk:3"));
        assert!(s.reached("level=raid5&ios=4"));
        let out = s.draw();
        assert!(out.contains("read-modify-write") && out.contains("4 I/Os"));
        assert!(s.readout().contains("2 reads and 2 writes, 4 I/Os"));
    }

    #[test]
    fn raid6_rebuilds_any_two_disks_exactly() {
        for a in 0..DISKS {
            for b in a + 1..DISKS {
                let mut s = Stripe::fresh(Level::Six, 3);
                s.act(&hit("blk:2"));
                s.act(&hit(&format!("disk:{a}")));
                s.act(&hit(&format!("disk:{b}")));
                assert!(!s.lost());
                // A degraded write too, priced and applied.
                s.act(&hit("blk:5"));
                assert!(s.write.is_some());
                s.act(&press("restart"));
                assert!(s.reached("rebuilt_disks=2"), "{a} {b}");
                let fresh = {
                    let mut f = Stripe::fresh(Level::Six, 3);
                    f.truth.clone_from(&s.truth);
                    for row in 0..ROWS {
                        f.fill(row);
                    }
                    f
                };
                assert_eq!(s.cells, fresh.cells, "{a} {b}");
            }
        }
        // A third failure is too many.
        let mut s = Stripe::fresh(Level::Six, 1);
        for d in 0..3 {
            s.act(&hit(&format!("disk:{d}")));
        }
        assert!(s.lost() && s.reached("lost=1"));
        s.act(&press("restart"));
        assert!(s.readout().contains("too many disks"));
        // RAID 5 dies at the second, RAID 10 at a whole pair.
        let mut s = Stripe::fresh(Level::Five, 1);
        s.act(&hit("disk:0"));
        assert!(!s.lost());
        s.act(&hit("disk:3"));
        assert!(s.lost());
        let mut s = Stripe::fresh(Level::Ten, 1);
        s.act(&hit("disk:0"));
        s.act(&hit("disk:2"));
        s.act(&hit("disk:4"));
        assert!(!s.lost());
        s.act(&hit("disk:1"));
        assert!(s.lost());
    }

    #[test]
    fn the_drawing_of_a_raid6_rebuild_shows_a_and_b() {
        let mut s = Stripe::fresh(Level::Six, 1);
        s.act(&hit("disk:1"));
        s.act(&hit("disk:2"));
        s.act(&press("restart"));
        let out = s.draw();
        assert!(out.contains("from P and Q: A = "), "{out}");
        assert!(out.contains("rebuilt"));
        // D0 and D1 come back as "L" and "e".
        assert!(s.readout().contains("D0 = 4c, D1 = 65"), "{}", s.readout());
    }

    #[test]
    fn the_write_hole_and_only_through_stale_parity() {
        let mut s = Stripe::new(&fig("raid-stripe").set("size", 1));
        assert!(!s.reached("wrong_at_least=1"));
        s.act(&press("crash"));
        s.act(&hit("blk:0"));
        assert!(!s.dirty.is_empty());
        // A crashed array takes no more writes until it restarts.
        s.act(&hit("blk:7"));
        assert_eq!(s.write.as_ref().map(|w| w.first), Some(0));
        s.act(&hit("disk:1"));
        s.act(&press("restart"));
        assert!(s.reached("wrong_at_least=1"));
        // D1 was "e", 0x65, and comes back changed by old D0 + new D0.
        assert_eq!(s.cells[0][1], 0x65 ^ 0x4c ^ 0x4d);
        assert_eq!(s.cells[0][1], 0x64);
        assert!(s.readout().contains("wrong are D1, which should hold 65"));
        assert!(s.draw().contains("Wrong after the rebuild: D1"));
        // Search: every level, crash on a one-block write at each block,
        // then fail one disk (within what the level survives) and restart.
        for level in Level::ALL {
            for first in 0..level.data() {
                for d in 0..DISKS {
                    let mut s = Stripe::fresh(level, 1);
                    s.act(&press("crash"));
                    s.act(&hit(&format!("blk:{first}")));
                    s.act(&hit(&format!("disk:{d}")));
                    s.act(&press("restart"));
                    let wrong = s.reached("wrong_at_least=1");
                    let row = row_of(level, first);
                    let expect = level.parity()
                        && matches!(role(level, row, d), Role::Data(i) if i != first);
                    assert_eq!(wrong, expect, "{level:?} {first} {d}");
                }
                // Restarted before the failure: a resync, and no wrong block.
                if level.parity() || level.mirror() {
                    for d in 0..DISKS {
                        let mut s = Stripe::fresh(level, 1);
                        s.act(&press("crash"));
                        s.act(&hit(&format!("blk:{first}")));
                        s.act(&press("restart"));
                        s.act(&hit(&format!("disk:{d}")));
                        s.act(&press("restart"));
                        assert!(!s.reached("wrong_at_least=1"));
                        assert!(s.reached("rebuilt_disks=1"));
                    }
                }
            }
        }
        // Without a crash nothing is ever wrong, at any failure pair RAID 6
        // survives.
        for first in 0..8 {
            for a in 0..DISKS {
                for b in a + 1..DISKS {
                    let mut s = Stripe::fresh(Level::Six, 2);
                    s.act(&hit(&format!("blk:{first}")));
                    s.act(&hit(&format!("disk:{a}")));
                    s.act(&hit(&format!("disk:{b}")));
                    s.act(&press("restart"));
                    assert!(!s.reached("wrong_at_least=1"));
                }
            }
        }
    }

    #[test]
    fn the_controls_of_the_stripe() {
        let mut s = Stripe::new(&fig("raid-stripe"));
        assert_eq!(s.controls().len(), 4);
        s.act(&choose_("level", 3));
        assert!(s.reached("level=raid6"));
        s.act(&choose_("level", 4));
        assert!(s.reached("level=raid10"));
        assert!(s.draw().contains("RAID 10"));
        s.act(&set("size", 9.0));
        assert_eq!(s.size, 6);
        s.act(&hit("blk:0"));
        assert!(s.reached("ios=12"));
        let restart = |s: &Stripe| match &s.controls()[3] {
            Control::Button { label, enabled, .. } => (label.clone(), *enabled),
            _ => (String::new(), false),
        };
        assert!(!restart(&s).1);
        s.act(&hit("disk:2"));
        assert_eq!(restart(&s), ("Restart and rebuild".to_owned(), true));
        s.act(&press("restart"));
        assert!(s.readout().contains("rebuilt 1 disk"));
        assert!(s.readout().ends_with("healthy: every disk working."));
    }

    #[test]
    fn decoding_two_lost_data_chunks_by_steps() {
        let mut f = Field::new(&fig("raid-gf"));
        assert!(!f.reached("data_lost=2&solved=1"));
        assert!(f.reached("identity=1"));
        f.act(&hit("chunk:1"));
        f.act(&hit("chunk:3"));
        assert_eq!(f.kept(), [0, 2, 4, 5]);
        assert!(!f.reached("solved=1"));
        let n = f.ops().len();
        assert_eq!(n, Field::steps_for([1, 3]).len());
        assert!(n > 4);
        for _ in 0..n {
            assert!(!f.reached("data_lost=2&solved=1"));
            f.act(&press("next"));
        }
        assert!(f.reached("data_lost=2&solved=1"));
        assert_eq!(f.decoded(), Some(*b"RAID"));
        assert!(f.draw().contains("Decoded: D1 = 41, D3 = 44"));
        assert!(f.readout().contains("gives back D1 = 41 and D3 = 44"));
        // A third chunk cannot be lost; pressing a lost one restores it.
        f.act(&hit("chunk:0"));
        assert_eq!(f.lost, [1, 3]);
        f.act(&hit("chunk:3"));
        assert_eq!(f.lost, [1]);
        // Both parities lost: the identity, nothing to step.
        let mut g = Field::new(&fig("raid-gf"));
        g.act(&hit("chunk:4"));
        g.act(&hit("chunk:5"));
        assert!(g.reached("identity=1&solved=1&lost=2"));
        assert!(!g.reached("data_lost=2"));
    }

    #[test]
    fn every_pair_decodes_for_every_byte() {
        for a in 0..6 {
            for b in a + 1..6 {
                for v in 0..=255u8 {
                    let mut f = Field::new(&fig("raid-gf"));
                    f.act(&choose_("byte", 2));
                    f.act(&set("value", f64::from(v)));
                    f.act(&hit(&format!("chunk:{a}")));
                    f.act(&hit(&format!("chunk:{b}")));
                    f.step = f.ops().len();
                    let mut want = *b"RAID";
                    want[2] = v;
                    assert_eq!(f.decoded(), Some(want), "{a} {b} {v}");
                }
            }
        }
    }

    #[test]
    fn the_steps_show_their_products() {
        let mut f = Field::new(&fig("raid-gf"));
        f.act(&hit("chunk:0"));
        f.act(&hit("chunk:1"));
        let ops = f.ops();
        for at in 1..=ops.len() {
            f.step = at;
            let (what, product) = f.step_text();
            assert!(what.starts_with(&format!("Step {at} of")), "{what}");
            if let Op::Scale(..) = ops[at - 1].0 {
                assert!(product.ends_with("= 01"), "{product}");
            }
            assert!(product.contains("mod 255") || product.starts_with("A zero"));
        }
    }

    #[test]
    fn a_cheaper_safer_code_than_three_copies() {
        let mut c = Code::new(&fig("raid-ec"));
        let goal = "overhead_at_most=1.5&tolerates_at_least=3&beats_3x=1";
        assert!(!c.reached(goal));
        assert!(c.reached("overhead_at_most=1.5"));
        assert!(!c.reached("beats_3x=1"));
        c.act(&set("k", 6.0));
        c.act(&set("m", 3.0));
        assert!(c.reached(goal));
        assert!(
            c.draw()
                .contains("Safer than 3 copies, in 50% of their space")
        );
        // Every code meeting it at the starting rate and window has m ≥ 3,
        // and the ones the explanation names meet it.
        let mut found = Vec::new();
        for k in 1..=16 {
            for m in 0..=6 {
                let mut c = Code::new(&fig("raid-ec"));
                c.act(&set("k", f64::from(k)));
                c.act(&set("m", f64::from(m)));
                if c.reached(goal) {
                    found.push((k, m));
                }
                if c.reached("overhead_at_most=1.5&beats_3x=1") {
                    assert!(m >= 3);
                }
            }
        }
        for want in [(6, 3), (8, 3), (10, 4), (12, 4)] {
            assert!(found.contains(&want), "{want:?}");
        }
        assert!(!found.contains(&(4, 2)));
        // Wide codes lose their lead when the rate and window grow.
        let mut c = Code::new(&fig("raid-ec"));
        c.act(&set("k", 12.0));
        c.act(&set("m", 3.0));
        assert!(c.reached("beats_3x=1"));
        c.act(&set("afr", 600.0));
        c.act(&set("days", 30.0));
        assert!(!c.reached("beats_3x=1"));
    }

    #[test]
    fn rebuild_numbers_and_the_half_goal() {
        let r = Rebuild::new(&fig("raid-rebuild"));
        let [r5, r6, dc] = r.rows();
        assert_eq!(tidy(r5.hours, 1), "27.8");
        assert_eq!(tidy(r5.clean * 100.0, 1), "32.6");
        assert!(r6.clean > 0.999 && dc.clean > r6.clean && dc.clean < 1.0);
        assert_eq!(tidy(dc.hours, 1), "4.6");
        // Twelve TB still clean more than half the time, 13 not.
        let at = |size: u32| Rebuild {
            size,
            rate: 200,
            disks: 8,
            ure: 1,
        };
        assert_eq!(tidy(at(12).rows()[0].clean * 100.0, 1), "51.1");
        assert_eq!(tidy(at(13).rows()[0].clean * 100.0, 1), "48.3");
        assert_eq!(tidy(std::f64::consts::LN_2 / 0.056, 1), "12.4");
        for rate in (50..=300).step_by(10) {
            assert_eq!(Rebuild::half_size(8, rate, 1e15), 13, "{rate}");
            assert_eq!(Rebuild::half_size(8, rate, 1e14), 2);
            assert_eq!(Rebuild::half_size(8, rate, 1e16), 31);
        }
        let mut f = Rebuild::new(&fig("raid-rebuild").set("size", 4));
        let goal = "disks=8&ure=15&raid5_half=1";
        assert!(!f.reached(goal));
        f.act(&set("size", 12.0));
        assert!(!f.reached(goal));
        f.act(&set("size", 13.0));
        assert!(f.reached(goal));
        assert!(f.draw().contains("finishes clean 48.3% of the time"));
        f.act(&set("size", 14.0));
        assert!(!f.reached(goal));
        f.act(&choose_("ure", 0));
        f.act(&set("size", 2.0));
        assert!(f.reached("ure=14&raid5_half=1"));
        // Second failures alone: RAID 5's term is under 0.1% at 20 TB.
        let q = -(-7.0 * REBUILD_AFR * r5.hours / 8760.0_f64).exp_m1();
        assert!(q < 0.001);
        assert!(
            r.readout()
                .contains("RAID 5 finishes clean 32.6% of the time")
        );
    }

    #[test]
    fn every_figure_draws_inside_its_box() {
        let figs: Vec<Box<dyn Figure>> = vec![
            Box::new(Stripe::new(&fig("raid-stripe"))),
            Box::new(Field::new(&fig("raid-gf"))),
            Box::new(Code::new(&fig("raid-ec"))),
            Box::new(Rebuild::new(&fig("raid-rebuild"))),
        ];
        for f in figs {
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340);
            assert!(f.readout().ends_with('.'));
            assert!(f.controls().len() <= 4);
        }
        assert!(figure(&fig("raid-nothing")).is_none());
        assert_eq!(whole(1234.0), "1\u{202f}234");
    }
}
