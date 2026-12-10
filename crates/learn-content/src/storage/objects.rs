//! Lesson 6: object storage, from the server's side.
//!
//! Its figures: objects hashed to 64 placement groups and the groups placed
//! on OSDs in hosts by a simplified straw2 function of the model's own,
//! with hosts added, failed, OSDs marked out and a weight changed, and the
//! copies that move counted beside `hash mod n`; a pool's PG count against
//! OSDs of three sizes, with each OSD's fill; and one write to a 3× pool
//! and to a 4 + 2 erasure-coded pool, step by step, with an OSD failed on
//! the way and what peering keeps.
//!
//! Ceph is from its source at tag v21.2.0 ("Umbrella") on GitHub, read with
//! `gh api ...?ref=v21.2.0` on 10 December 2026: `src/osd/osd_types.cc`,
//! `src/include/rados.h`, `src/crush/mapper.c`, `src/common/options/*.yaml.in`,
//! `src/common/config.h`, `src/mon/OSDMonitor.cc`, `src/osd/PeeringState.cc`,
//! `src/osd/PrimaryLogPG.cc`, `src/osd/ReplicatedBackend.cc`,
//! `src/rgw/driver/rados/rgw_reshard.{h,cc}`, `src/rgw/driver/rados/rgw_rados.cc`
//! and `src/rgw/rgw_zone_types.h`; and from the documentation's source, the
//! `doc/` tree at the same tag. Where the documentation and the source
//! disagree (a pool's `min_size` in an example, the meaning of
//! `rgw_override_bucket_index_max_shards = 0`), the source is followed and
//! the lesson says so. SeaweedFS is
//! from its README and source at tag 4.57. The placement in the figures is
//! the model's, not CRUSH: it keeps straw2's draw and the failure domain and
//! drops the per-replica draws, as the lesson states. Real CRUSH was run on
//! laptopthree with Ubuntu's Ceph 20.2.0 tools (Run 13 of the laptop runs).

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![objects()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "rados-crush" => Box::new(Crush::new(spec)),
        "rados-pg" => Box::new(Pgs::new(spec)),
        "rados-write" => Box::new(Write::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// `ceph_stable_mod` from `src/include/rados.h` at v21.2.0.
fn stable_mod(x: u32, b: u32, bmask: u32) -> u32 {
    if (x & bmask) < b {
        x & bmask
    } else {
        x & (bmask >> 1)
    }
}

/// `pg_num_mask` as `calc_pg_masks` makes it: `(1 << cbits(pg_num-1)) - 1`.
fn pg_mask(pg_num: u32) -> u32 {
    let bits = u32::BITS - (pg_num - 1).leading_zeros();
    (1 << bits) - 1
}

/// The default `rgw_max_objs_per_shard`.
const OBJS_PER_SHARD: u64 = 100_000;
/// The default `rgw_max_dynamic_shards`.
const MAX_SHARDS: u32 = 1999;
/// A new bucket's shards: the zone's `default_bucket_index_max_shards`.
const FIRST_SHARDS: u32 = 11;

fn is_prime(n: u32) -> bool {
    n >= 2
        && (2..n)
            .take_while(|d| d * d <= n)
            .all(|d| !n.is_multiple_of(d))
}

/// The shards an expansion reshard asks for, by
/// `RGWBucketReshard::calculate_preferred_shards` for a plain bucket in
/// one zone: twice the objects over 100 000, then the next prime.
fn reshard_to(objects: u64, shards: u32) -> Option<u32> {
    if shards >= MAX_SHARDS || objects <= u64::from(shards) * OBJS_PER_SHARD {
        return None;
    }
    let calc = u32::try_from(objects * 2 / OBJS_PER_SHARD)
        .unwrap_or(MAX_SHARDS)
        .clamp(FIRST_SHARDS, MAX_SHARDS);
    if calc == shards {
        return None;
    }
    let prime = (calc..=MAX_SHARDS).find(|&n| is_prime(n)).unwrap_or(calc);
    Some(prime.clamp(FIRST_SHARDS, MAX_SHARDS))
}

/// The shard counts a bucket passes through while it grows to `objects`,
/// if the check ran after every object.
fn reshards(objects: u64) -> Vec<u32> {
    let mut out = vec![FIRST_SHARDS];
    let mut now = FIRST_SHARDS;
    while u64::from(now) * OBJS_PER_SHARD < objects {
        let at = u64::from(now) * OBJS_PER_SHARD + 1;
        match reshard_to(at, now) {
            Some(next) => {
                now = next;
                out.push(next);
            }
            None => break,
        }
    }
    out
}

/// Hours to re-read `tb` terabytes spread over `peers` OSDs at `mbs` MB/s each.
fn spread_hours(tb: f64, peers: f64, mbs: f64) -> f64 {
    tb * 1e12 / (peers * mbs * 1e6) / 3600.0
}

#[allow(clippy::too_many_lines)]
fn objects() -> Lesson {
    let add = Crush::after_adding_a_host();
    let (lost_host, lost_pgs, lost_objects) = Crush::host_that_loses_data();
    let pg512 = Pgs::stats(512, true);
    let pg1024 = Pgs::stats(1024, true);
    let pg512_equal = Pgs::stats(512, false);
    let rehours = spread_hours(20.0, 47.0, 100.0);
    let one_disk = spread_hours(20.0, 1.0, 200.0);
    let shard_chain = reshards(10_000_000);
    let chain_text = shard_chain
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let first_reshard = reshard_to(1_100_001, FIRST_SHARDS).unwrap_or(0);
    let folded = stable_mod(13, 12, pg_mask(12));
    Lesson::new("storage", "objects", "Object storage", 45)
        .summary("Say how an object store finds an object without a table, compute an object's placement group, predict how much data moves when a server joins or leaves under CRUSH and under hash mod n, choose a PG count, follow a write to a replicated and an erasure-coded pool and say what an unacknowledged write may leave, and size an RGW bucket index and a SeaweedFS volume server.")
        .text(
            r#"
Lesson 4 split the file server in two: a metadata server that knows every name and every file's layout, and storage servers that hold the bytes. Every open still asked the metadata server, and a busy directory was one server's problem. An **object store** drops the namespace. A bucket holds objects under flat keys (`train/shard-00042.tar` is a name with a slash in it, not a directory inside another); an object is written whole by one PUT and read whole or by a byte range; there is no rename, no append and no write into its middle. The course *File formats and memory layout*, in its lesson "Files on object storage: ranges, sizes and small files", showed this from the client's side. This lesson is the server's side.

Written whole, an object never changes in place, so the server may keep it anywhere and move it later, as long as every reader can still find it. Finding it is the design problem. With billions of objects, a table of where each one lives is itself a database that every read must ask, the metadata server again. **Ceph**, the open-source store this lesson takes apart, keeps no such table: a client computes where an object is.
"#,
        )
        .text(
            r#"
**RADOS**, Ceph's object store underneath everything else (Weil et al., "RADOS", PDSW 2007), has few parts. The quotes are from the Umbrella (21.2) documentation's source at tag v21.2.0.

- An **OSD**, object storage daemon: "Usually each OSD is backed by a single storage device." Its back end, **BlueStore**, "consumes raw block devices or partitions. This avoids intervening layers of abstraction (such as local file systems like XFS)", keeps its own metadata in RocksDB, and does "Full data and metadata checksumming".
- **Monitors** hold the **cluster map**: which OSDs exist, which are up, the pools and the placement rules. "To establish consensus among the monitors regarding the state of the cluster, Ceph uses the Paxos algorithm and a majority of monitors", two of three, three of five.
- A **pool** is a named set of objects with one redundancy rule: three copies, say, or an erasure code.
- A **placement group** (PG) is a slice of a pool: "Placement groups (PGs) are subsets of each logical Ceph pool". Ceph places groups, not objects: "It would be infeasible for a system with millions of RADOS objects to efficiently track placement on a per-object basis."

An object reaches its OSDs in two steps. First its name is hashed to a PG. The documentation says "Ceph calculates the hash, modulo the number of PGs"; the source is a little different. `pg_pool_t::hash_key` hashes the name (rjenkins by default), and `raw_hash_to_pg` keeps the PG by `ceph_stable_mod`, in `src/include/rados.h`:

```
static inline int ceph_stable_mod(int x, int b, int bmask)
{
	if ((x & bmask) < b)
		return x & bmask;
	else
		return x & (bmask >> 1);
}
```

with `b` the pool's `pg_num` and `bmask` from `calc_pg_masks`: `pg_num_mask = (1 << cbits(pg_num-1)) - 1`, the smallest power of two minus one that covers it. With `pg_num` a power of two this is the hash modulo `pg_num`; with any other count, hashes whose masked value is too big fold onto the lower half, which keeps most objects in place when `pg_num` grows by one. Second, the PG is placed on OSDs by **CRUSH**, below. On `laptopthree`, Ceph's own `osdmaptool` placed one of the course's training shards (a pool of 768 PGs, real tools, no cluster; Ubuntu's Ceph 20.2.0, run on 10 December 2026):

```
$ osdmaptool om --mark-up-in --test-map-object shard-00042.tar --pool 1
marking all OSDs up and in
 object 'shard-00042.tar' -> 1.2be -> [9,5,2]
```

(Its line naming the map file, written to standard error, is left out here and below.) Pool 1, PG 0x2be (702), on OSDs 9, 5 and 2; the first is the **primary**.
"#,
        )
        .word(
            "stablemod",
            "A pool has `pg_num` 12. An object's name hashes to a value whose low four bits are 1101 (13). Which PG number does `ceph_stable_mod` give it? (Type it in decimal.)",
            &["5", "0x5", "05"],
            &format!(
                "PG {folded}. `pg_num` 12 gives `cbits(11)` = 4, so `bmask` is 15. 13 & 15 = 13, which is not below 12, so the function takes 13 & (15 >> 1) = 13 & 7 = {folded}.\n\nThe tempting 1 is 13 mod 12, what the documentation's \"modulo the number of PGs\" suggests; and 13 itself is a PG that does not exist. The fold onto the lower half is why PGs 4 to 7 of such a pool hold twice the hash range of the others, and why the documentation's autoscaler always rounds `pg_num` to a power of two."
            ),
        )
        .hint("Find bmask first: the smallest 2ᵏ − 1 that is at least pg_num − 1.")
        .text(
            r#"
**Why not hash modulo the servers?** Put each object on server `hash(name) mod n` and every client can compute it, with no table. But add one server and n changes for every name. Here is the experiment, run with Python 3.14's standard library on the course's server:

```
import hashlib

def h(*parts):
    data = "/".join(str(p) for p in parts).encode()
    return int.from_bytes(hashlib.sha256(data).digest()[:8], "big")

names = [f"sample-{i:06d}.jpg" for i in range(100_000)]

def modulo(name, n):
    return h(name) % n

def rendezvous(name, n):
    return max(range(n), key=lambda s: h(name, s))

for place in (modulo, rendezvous):
    moved = sum(place(x, 10) != place(x, 11) for x in names)
    print(f"{place.__name__:>10}: {moved} of {len(names)} moved ({moved / len(names):.2%})")
```

```
    modulo: 90874 of 100000 moved (90.87%)
rendezvous: 9047 of 100000 moved (9.05%)
```

**Rendezvous hashing** scores every server for each name and takes the highest score. Adding an eleventh server moves only the names on which it scores highest, about 1 in 11, all of them onto the new server; the other ten keep their order. **Consistent hashing** reaches the same property another way, by placing names and servers on a ring. Both move about the share that changed. With modulo, every server's data is reshuffled to every other, so growing a petabyte cluster by one server would copy nearly the whole petabyte over the network.
"#,
        )
        .about(
            "modmove",
            "Under `hash mod n`, a store goes from 10 servers to 11. For names whose hashes are spread evenly, what percentage of them change server?",
            1000.0 / 11.0,
            0.5,
            "%",
            "About 90.9%, 10 in 11. A name stays put only when h mod 10 = h mod 11. Over any 110 consecutive hash values (the least common multiple of 10 and 11) that holds for exactly 10 of them, h mod 110 from 0 to 9; so 1 in 11 stays and 10 in 11 move. The script measured 90.87% on 100 000 names.\n\nThe tempting answer is 9.1%, or 10%: the new server's share, which is what rendezvous hashing moves. Modulo moves that share onto the new server and also shuffles almost everything else between the old ten.",
        )
        .hint("A name stays only if its hash gives the same remainder modulo 10 and modulo 11. How often, over 110 consecutive values?")
        .text(
            r#"
**CRUSH** (Weil et al., "CRUSH", SC 2006) places a PG on OSDs by a function of the PG and the cluster map, so every client and every OSD computes the same answer and nobody stores it. Its rule walks a tree of buckets (root, racks, hosts, OSDs), and in each bucket of the default kind, **straw2**, every item draws a number and the largest wins. From `bucket_straw2_choose` and `generate_exponential_distribution` in `src/crush/mapper.c` (lines left out are marked):

```
	unsigned int u = crush_hash32_3(type, x, y, z);
	u &= 0xffff;
	(...)
	__s64 ln = crush_ln(u) - 0x1000000000000ll;
	(...)
	return div64_s64(ln, weight);
```

`x` is the PG's placement seed (`raw_pg_to_pps`, a hash of the PG number and the pool id), `y` the item, `z` the replica number r. The draw is ln(u) / weight with u in (0, 1]: an exponential race, in which item i wins with probability wᵢ / Σw, its share of the weight, up to rounding (u keeps 16 bits, and a tie goes to the earlier item). Change one item's weight and only that item's draws change, so data moves only to or from it. The documentation (CRUSH tunables, "hammer"): `straw2` "achieves the original goal of changing mappings only to or from the bucket item whose weight has changed", and "The `straw2` type is the default type for any newly created buckets."

A rule also names a **failure domain**: no two copies in one host, or one rack. The default replicated rule, as `crushtool -d` printed it on laptopthree:

```
rule replicated_rule {
	id 0
	type replicated
	step take root
	step chooseleaf firstn 0 type host
	step emit
}
```

The figure's placement is a simplification of mine, not CRUSH. It keeps straw2's draw, ln(u) / weight with weights, and the failure domain. It drops two things: its hash is not Ceph's rjenkins, and it draws once per host for each PG and takes the hosts with the three largest draws, where Ceph draws again for each replica r and, when a draw lands on a host already chosen, retries with a larger r. Ceph's per-replica r, which also picks the OSD inside each host, costs real CRUSH some extra movement, measured below.
"#,
        )
        .figure(
            fig("rados-crush"),
            "6 400 objects hashed into 64 PGs (`pg_num` 64, a power of two, so the PG is the hash modulo 64), each PG placed on 3 OSDs by the model's straw2: every host draws ln(u) / weight for the PG, the three highest win, and in each the OSD with the highest draw holds the copy (or, with one copy per OSD, the three highest OSDs anywhere). OSDs weigh 1 except osd.0, whose weight you set. Press a host to fail it (its disks are gone), an OSD to mark it out or in, or add a host of three OSDs. An OSD marked out keeps its CRUSH weight in its host, as in Ceph; in the model the host still wins the same PGs and hands them to another of its OSDs, where Ceph retries the whole choice and about half of them land on other hosts. In the model a host with no OSD in is skipped. The bars count the copies of objects that have moved since the start, for the model and for `hash mod n` over the OSDs that are in (an object on the OSD at its hash modulo n and the next two). The model assumes recovery finishes between presses; an object is lost when every copy of its PG was on a host that failed. Each box shows the PGs it holds.",
        )
        .goal(
            "crushadd",
            "Add one host, nothing else, and compare what moves: CRUSH's model close to the new host's share of the weight, `hash mod n` more than half.",
            fig("rados-crush"),
            "hosts=5&near_share=1&mod_over=50",
            &format!(
                "Press Add a host once. The new host's three OSDs are 3 of 15, {}% of the weight, and the model moves {}% of the copies, every one of them onto the new host: no copy moves between the old hosts, because their draws did not change and the top three of the old ones keep their order. `hash mod n`, with 15 OSDs instead of 12, moves {}%.\n\nIt is not exactly 20% because 64 PGs are few: which PGs the new host wins is a draw, and each carries about a sixty-fourth of the objects. Over 10 000 PGs the model's tests find it within 1.5 points of 20%. Real CRUSH moves somewhat more, which the next step shows.",
                tidy(add.share * 100.0, 1),
                tidy(add.moved * 100.0, 1),
                tidy(add.mod_moved * 100.0, 1),
            ),
        )
        .hint("Press Add a host once and read the two bars.")
        .text(&format!(
            r#"
**Real CRUSH, on laptopthree.** Ubuntu 26.04 packages Ceph 20.2.0, "tentacle", not the Umbrella release this lesson is written against; its `crushtool` and `osdmaptool` were unpacked into a folder (`apt-get download`, `dpkg-deb -x`, nothing installed, no daemon started, all deleted afterwards) and run on 10 December 2026. Two maps of 3 OSDs a host, straw2 everywhere, four hosts and five, and the placement of 10 000 inputs on each with 3 copies:

```
$ crushtool --outfn four.map --build --num_osds 12 host straw2 3 root straw2 0
$ crushtool --outfn five.map --build --num_osds 15 host straw2 3 root straw2 0
$ crushtool -i four.map --test --rule 0 --num-rep 3 --min-x 0 --max-x 9999 --show-mappings > four.out
$ crushtool -i five.map --test --rule 0 --num-rep 3 --min-x 0 --max-x 9999 --show-mappings > five.out
$ head -3 four.out five.out
==> four.out <==
CRUSH rule 0 x 0 [0,9,4]
CRUSH rule 0 x 1 [0,8,4]
CRUSH rule 0 x 2 [1,9,6]

==> five.out <==
CRUSH rule 0 x 0 [13,9,4]
CRUSH rule 0 x 1 [12,8,2]
CRUSH rule 0 x 2 [1,9,13]
```

A short script compared the two files: of 30 000 copies, 7 519 moved (25.06%); 5 967 of them onto the new host (19.9%, its share of the weight) and 1 552 to other OSDs of the old hosts (5.2%). That is, in my reading of `crush_choose_firstn`, the cost of choosing replicas one after another: when the new host wins an earlier replica's draw, the hosts after it are reached with different values of r, and `chooseleaf` picks the OSD inside a host with that r too. Input 1 shows it: osd.12 took the first copy, and host0, pushed out of the first place, came back for the third with r = 2, which picks osd.2 rather than osd.0. Of the 1 552, a port of CRUSH to Python made for this lesson's fact-check (the checker's count, not a run of Ceph) counts 1 334 moves to another OSD of a host that already held a copy and 218 to an old host that had none. Marking one OSD out instead (`osdmaptool --mark-out 4`, on the 768-PG pool) changed exactly the 175 PGs that had a copy on osd.4 and no other:

```
$ grep -P "^1\.a5\t" in.dump out.dump
in.dump:1.a5<tab>[1,4,8]<tab>1
out.dump:1.a5<tab>[1,8,3]<tab>1
```

(`in.dump` and `out.dump` are `--test-map-pgs-dump` before and after; the last number is the primary.)

PG 1.a5 lost osd.4 and gained osd.3, on the same host: CRUSH retried with a larger r, which happened to pick host1 again and then another OSD in it. In this pool 83 of the 175 PGs stayed in osd.4's host and 92 went to other hosts (counted with the fact-check's Python port of CRUSH, which reproduces these runs; not a run of Ceph). So real CRUSH moves about the share that changed, a little more when a host joins, against the {}% that `hash mod n` moves when 12 OSDs become 15.
"#,
            tidy(add.mod_moved * 100.0, 0),
        )
        .replace("<tab>", "\t"))
        .goal(
            "domain",
            "Find the failure-domain choice that lets the failure of one host lose objects, and lose some.",
            fig("rados-crush"),
            "domain=osd&lost_over=0",
            &format!(
                "Pick one copy per OSD, then fail host{lost_host}. With that rule CRUSH picks any three OSDs, and some PGs get two or all three copies on one host: here {} on host{lost_host} has all three, so its {} objects are lost when that host dies. Failing any other one host alone loses nothing, which is the trap: the rule looks safe until the wrong host fails.\n\nWith one copy per host, no single host's failure loses anything, since every PG has its copies on three different hosts; the figure's tests fail each host in turn to check. This is why Ceph's default rule says `chooseleaf ... type host`, and why a site with racks on separate power names the rack as the failure domain. Its cost: a domain must have room. With 3 copies, one per host, and only 3 hosts, one dead host leaves every PG a copy short with nowhere to put it until the host returns; with `min_size` 2 they stay active, but undersized.",
                counted(lost_pgs, "PG", "PGs"),
                grouped(u128::try_from(lost_objects).unwrap_or(0)),
            ),
        )
        .hint("Switch the rule to one copy per OSD, then try failing each host in turn.")
        .text(
            r#"
**Recovery and backfill.** An OSD that stops answering is marked `down` by the monitors, and after `mon_osd_down_out_interval` ("mark any OSD 'out' that has been 'down' for this long (seconds)", default `10_min`) it is marked `out`: its weight in the map becomes zero and CRUSH re-places its PGs. The survivors then copy the missing data. Ceph has two words for that copying. **Recovery** brings a PG's copies up to date from its log, after an OSD that was briefly down comes back. **Backfill** copies whole PGs to OSDs that newly hold them: "When a new OSD joins the cluster, CRUSH will reassign PGs from OSDs that are already in the cluster to the newly added OSD", and a cluster that changed its map moves PGs by backfill. `osd_max_backfills` limits it "to and from an OSD" (default 1); with the mClock scheduler, the default, recovery speed is set by its profile instead.

The difference from lesson 3's RAID rebuild is who does the work. A RAID group rebuilds one disk from its few partners onto one spare. In Ceph a dead OSD's PGs are scattered: the documentation's example has 10 OSDs and 512 PGs of 3 copies, "each OSD hosts ... ~150 PGs", and after one fails "Each remaining OSD is therefore likely to send copies of objects to all other OSDs and also likely to receive some new objects". Reading and writing are spread over the whole cluster, like lesson 3's declustered layout. And "Ceph populates data into the new PGs before removing it from the old PGs", so a backfill never lowers the number of copies.

The OSDs also **scrub**: compare copies of each PG, "usually performed daily", and deep scrub, "comparing the data in objects, bit-for-bit, against their checksums", which finds what lesson 3 called unreadable sectors (the "latent sector errors" of the paper it cited) before a failure makes them matter.
"#,
        )
        .about(
            "rereplicate",
            "A cluster of 48 OSDs loses one 20 TB OSD that was full. Its PGs are spread so evenly that each of the other 47 OSDs reads an equal part of the lost data, at 100 MB/s each for recovery (the question's choice), and the writes are spread just as evenly. How many hours does it take to read the lost 20 TB?",
            rehours,
            0.05,
            "h",
            &format!(
                "About {} hours. 20 × 10¹² bytes over 47 × 100 × 10⁶ bytes a second is {} s. Lesson 3's RAID rebuild of the same 20 TB disk onto one spare at 200 MB/s took {} hours: the replacement disk's write speed was the limit, and here no single disk is.\n\nThe tempting 55.6 hours puts all 20 TB through one OSD at 100 MB/s. In a real cluster the recovery limits (the mClock scheduler's profile by default, or `osd_max_backfills`), the network and client traffic slow it, and the time grows as OSDs hold fewer PGs each: the documentation warns that with 200 OSDs of about 7 PGs each, recovery \"will happen across at most\" about 21 OSDs (7 × 3). A good spread needs many PGs, the next question.",
                tidy(rehours, 2),
                tidy(rehours * 3600.0, 0),
                tidy(one_disk, 1),
            ),
        )
        .hint("Total bytes over the summed rate of the 47 readers, then seconds to hours.")
        .text(
            r#"
**How many PGs?** CRUSH spreads PGs, not bytes, so few PGs spread badly: with 64 PGs on 12 OSDs, each OSD holds about 16 PG copies and one more or less is 6% of its data. The documentation: "Performance and even data distribution across OSDs weigh in favor of a higher number of PGs. Conserving CPU resources and minimizing memory usage weigh in favor of a lower number of PGs", because "Every PG in the cluster imposes memory, network, and CPU demands upon OSDs and Monitors". Its baseline for one pool, given for clusters of more than 50 OSDs, is Total PGs = OSDs × 100 / pool size.

The numbers in the v21.2.0 source: `mon_target_pg_per_osd` is 200 ("Target number of PG replicas per OSD"), what the autoscaler aims for once pools are full or marked `bulk`; the documentation adds that with the balancer and default values a new cluster starts at roughly 50-70 PG replicas per OSD, which is why it calls 200 "suggested (but not default)". `mon_max_pg_per_osd` is 500, and the monitor refuses a `pg_num` that would pass it on average: `check_pg_num` divides the projected PG copies by the OSDs the rule can use and fails with "... cumulative PGs per OSD ... which exceeds the mon_max_pg_per_osd value of 500". New pools start small: "When 'on', the autoscaler assigns 1 pg to new pools unless the user specifies a value", and grows them as they fill.

Real CRUSH on laptopthree, 768 PGs of 3 copies on 12 equal OSDs, 192 copies each on average (the last lines of `osdmaptool om --mark-up-in --test-map-pgs --pool 1`):

```
 in 12
 avg 192 stddev 11.2916 (0.0588104x) (expected 13.2665 0.0690963x))
 min osd.4 175
 max osd.9 215
```

The fullest holds 215, 12% above the mean. The cluster is full when its fullest OSD reaches the full ratio (`mon_osd_full_ratio`, 0.95 by default), not when the average does, so that 12% is capacity you bought and cannot use. (The documentation expects Ceph's balancer to be on, which moves PGs to even this out further; the figure has no balancer.)
"#,
        )
        .figure(
            fig("rados-pg"),
            "One pool of 3 copies, one per host, on 4 hosts of 3 OSDs, placed by the same model of straw2 with each OSD weighted by its size: 4, 8 and 12 TB in every host, or all 8 TB. The pool holds data equal to 60% of the raw capacity once copied three times, spread evenly over its PGs (the model's choice; real objects differ in size). Each bar is an OSD's fill, its PG copies times a PG's data over its size; the dashed lines are the mean, 60%, and 10% above it. Slide `pg_num` through the powers of two.",
        )
        .goal(
            "pgcount",
            "With disks of 4, 8 and 12 TB, find the smallest `pg_num` at which the fullest OSD is within 10% of the mean fill.",
            fig("rados-pg").set("pgs", 2),
            "smallest_within=10&disks=mixed",
            &format!(
                "1024. There the fullest OSD is at {}% of the mean fill; at 512 it is at {}%. Every OSD then holds 256 PG copies on average and the largest, a 12 TB disk, {}: well under `mon_max_pg_per_osd`. At 2048 the average would be 512, over 500, and the monitor would refuse the change.\n\nThe weights did their job: the 12 TB OSDs hold three times the PGs of the 4 TB ones, so all fill alike on average, and what is left is the luck of the draw, which only more PGs smooth. With all disks 8 TB, 512 is not enough either ({}%), and that is luck too: a different hash would give a different 512. The documentation's baseline (its formula for more than 50 OSDs) applied to 12 OSDs and 3 copies is 12 × 100 / 3 = 400; the next power of two, 512, is here not quite enough.",
                tidy(pg1024.fullest_ratio * 100.0, 1),
                tidy(pg512.fullest_ratio * 100.0, 1),
                pg1024.max_pgs,
                tidy(pg512_equal.fullest_ratio * 100.0, 1),
            ),
        )
        .hint("Slide up one power of two at a time and read the fullest OSD's share of the mean.")
        .text(
            r#"
**A write to a replicated pool.** A pool's `size` is its copies; `osd_pool_default_size` is 3 ("the number of copies of an object for new replicated pools"). `min_size` is "the minimum number of active replicas (or shards) required for PGs to be active and thus for I/O operations to proceed". Its default, `osd_pool_default_min_size`, is 0, which `src/common/config.h` turns into `size - size / 2`: 2 for 3 copies. The documentation's own example of `ceph osd pool ls detail` shows pools with "replicated size 3 min_size 1", which is not what a default pool gets; Ceph 20.2's `osdmaptool --createsimple` on laptopthree made `pool 1 'rbd' replicated size 3 min_size 2 crush_rule 0 object_hash rjenkins pg_num 768 ...`, as the source says.

The client sends the write to the PG's primary only. The architecture page: the primary "replicates the object to the placement groups in those secondary OSDs, confirms that the object was stored successfully in the secondary OSDs, and reports to the client that the object was stored successfully". In the source, `ReplicatedBackend` waits for a commit from every OSD of the PG (`op.waiting_for_commit.insert(parent->get_acting_recovery_backfill_shards().begin(), ...)`), and `PrimaryLogPG::eval_repop` replies only `if (repop->all_committed)`. So an acknowledged write is on every OSD of the acting set, and a read, served by the primary, sees it: RADOS is **strongly consistent**, unlike the eventually consistent stores a client lesson may have warned you of.

If an OSD fails mid-write, the PG **peers**: its surviving OSDs compare their logs and agree on one. `find_best_info` in `src/osd/PeeringState.cc` says how: "find osd with newest last_update (oldest for ec_pool)". The client library resends a write that got no answer when the map moves its PG (`Objecter` puts it in `need_resend` on `RECALC_OP_TARGET_NEED_RESEND`), and `PrimaryLogPG::do_op` checks its log first (`// dup/resent?`): a write already there is answered, not done twice.
"#,
        )
        .text(
            r#"
**A write to an erasure-coded pool.** Lesson 3's codes, applied per object. The default profile in the v21.2.0 source, `osd_pool_default_erasure_code_profile`, is `plugin=isa technique=reed_sol_van k=2 m=2`, as lesson 3 said. `OSDMonitor::prepare_pool_size` sets an EC pool's `size` to k + m and its `min_size` to k + min(1, m − 1): 3 for 2 + 2, 5 for 4 + 2, in line with the documentation's advice that `min_size` "be K+1 or greater to prevent loss of writes and loss of data".

"By default, erasure-coded pools work only with operations that perform full RADOS object writes, for example, RGW", the S3 gateway below; `ceph osd pool set ec_pool allow_ec_overwrites true` enables partial writes, which block devices and CephFS need, and since Tentacle `allow_ec_optimizations` makes small writes cheaper. It is off for new pools in v21.2.0 (`osd_pool_default_flag_ec_optimizations` is false), so the write and its rollback below are the default path; pools with it on were not examined for this lesson. An object store's whole-object PUT is the easy case, which is one reason object stores use erasure codes widely.

The write: "the primary OSD in the up set receives all write operations. It is responsible for encoding the payload into K+M chunks and sends them to the other OSDs", and, as for a replicated pool, `PrimaryLogPG::eval_repop` answers the client only `if (repop->all_committed)`. The documentation's example of a failure mid-write ends with the new version's divergent log entry "discarded": the PG goes back to the old version. That is the "oldest for ec_pool" of `find_best_info`: a replicated PG keeps the newest write any survivor holds, an EC PG the oldest every survivor holds, since a version whose chunks did not reach every survivor may not be decodable. The figure plays both, with the model's order of events.
"#,
        )
        .figure(
            fig("rados-write"),
            "One write of version 2 of an object that exists as version 1, to a PG of a 3× pool (primary osd.3) or of a 4 + 2 pool (primary osd.2, which also holds chunk D0). Press Next step to move it on; the order in which the OSDs commit is the model's (in Ceph they work at the same time). Press an OSD to fail it at that moment; the PG then peers by the rule of `find_best_info`: the newest version any survivor holds for the replicated pool, the oldest every survivor holds for the EC pool. The model stops there, before the client resends.",
        )
        .goal(
            "unacked",
            "Make the write fail before the client is acknowledged, yet leave version 2 as what every read returns afterwards.",
            fig("rados-write"),
            "failed=1&acked=0&reads=v2",
            "In the 3× pool, step until osd.7 has committed v2, then fail the primary osd.3. The client never heard back; peering picks the newest log among osd.7 and osd.10, which is osd.7's, so v2 is the object, and recovery copies it to osd.10. When the client's library resends the write, the new primary finds it in its log and answers it as done. In the 4 + 2 pool it takes a failure after every surviving OSD has its chunk: step until five chunks are stored and fail the sixth OSD, or until all six are stored and fail any.\n\nIs that allowed? Yes. Ceph promises that an acknowledged write is never lost, and the figure's tests check it in every state; it promises nothing about one still in flight, which may land or not. A client that got no answer must treat the write as unknown and retry it, which is safe here because a PUT of a whole object is idempotent: doing it twice leaves the same object.",
        )
        .hint("Let one replica commit, then take away the OSD that would have answered the client.")
        .choice(
            "ecroll",
            "In the 4 + 2 pool, chunks D0 to D3 of version 2 are stored (four chunks, as many as k) when osd.9, which would hold C1, fails, before C0 is stored. After peering, what does a read return?",
            &[
                "Version 1: version 2's chunks are rolled back",
                "Version 2: four chunks, k of them, are enough to decode it",
                "Nothing until osd.9 returns: a 4 + 2 pool needs all six OSDs",
                "An error: the PG has fewer than `min_size` OSDs",
            ],
            0,
            "Version 1. The survivors are the OSDs of D0 to D3 and C0, and C0's OSD never got version 2. For an EC pool peering takes the oldest log a survivor has, so version 2's entries on the other four are divergent and rolled back, and each restores its version 1 chunk, which it kept for exactly this.\n\nThe tempting answer is version 2: four chunks are indeed enough to decode it. But peering works on logs, not on counting chunks, and rolling back is what keeps every survivor's chunk of one object at one version. The PG stays active: five OSDs remain and `min_size` for 4 + 2 is 5, so neither the third nor the fourth option holds. The client got no acknowledgement and will resend.",
        )
        .with(fig("rados-write").set("pool", "ec").set("stage", 5))
        .hint("Which rule does peering use for an EC pool: the newest log, or the oldest?")
        .text(&format!(
            r#"
**S3 on RADOS, and its metadata problem.** RGW, the RADOS Gateway, speaks S3: an object you PUT becomes one or more RADOS objects in a data pool. Listing a bucket needs what RADOS lacks, an index of names. RGW keeps it beside the data (`doc/radosgw/layout.rst`): "The bucket index holds a key-value map attached to RADOS objects. (...) The map itself is kept in omap", a key-value store inside the object. Every PUT and DELETE updates an index entry, so one bucket's index object is one PG's primary doing every update: the metadata server of lesson 4, back again, one per shard.

The defaults in the v21.2.0 source: a new bucket gets the zone's `default_bucket_index_max_shards = 11` shards. The option `rgw_override_bucket_index_max_shards` defaults to 0, which its own description says "indicates there is no sharding"; the source (`RGWRados::init_complete`) reads 0 as "use the zone's value", 11. **Dynamic resharding** (`rgw_dynamic_resharding`, true) queues a bucket when its objects pass `rgw_max_objs_per_shard` (100 000) times its shards, and `calculate_preferred_shards`, in a single-zone setup, asks for twice the objects over 100 000 (eight times when the zone logs data for multisite), then the next prime ("When possible, the process chooses a prime number of shards"), up to `rgw_max_dynamic_shards`, 1999. A versioned bucket divides the 100 000 by 3. The source also shrinks an index (`rgw_dynamic_resharding_may_reduce`, true): below 1 000 objects a shard it queues a reduction, done after `rgw_dynamic_resharding_reduction_wait` (120 hours) if still due, and never below 11 shards. While a bucket is resharded, "Writes to the target bucket can be blocked briefly during resharding process, but reads are not." The course's training set as 10 million objects in one bucket would pass, if the check ran after every object, through {chain_text} shards.
"#,
        ))
        .number(
            "reshard",
            "A new bucket has 11 index shards. With the default settings, the check after its 1 100 001st object asks for a reshard. To how many shards?",
            f64::from(first_reshard),
            "shards",
            &format!(
                "{first_reshard}. 1 100 001 objects is more than 11 × 100 000, so the bucket needs resharding; the calculation asks for 1 100 001 × 2 / 100 000 = 22 (in whole numbers), and the next prime, {first_reshard}.\n\nThe tempting 22 forgets the prime; 12, one more shard, forgets that RGW doubles to avoid resharding again soon: each reshard rewrites every index entry, so growing by doubling keeps the total work proportional to the objects. Ten million objects end at 197 shards, about 50 000 entries each."
            ),
        )
        .hint("Twice the objects over 100 000, then the smallest prime at least that.")
        .text(
            r#"
**A second design: SeaweedFS** (4.57, released 7 December 2026, Apache License 2.0 by its `LICENSE` file). Its README: "The blob store started from Facebook's Haystack" (Beaver et al., "Finding a needle in Haystack", OSDI 2010). A **master** places nothing by hash: it "track[s] which volume lives on which volume server and hand[s] out file ids", and "The master tracks volumes, not files. A cluster with billions of files has a few thousand volumes". **Volume servers** "store blobs in append-only volume files, keep a 16-byte in-memory index per blob", with "40 bytes of metadata per file on disk. Small files are packed into append-only volume files, so there is no per-file inode". In the source a volume is at most 30 GiB by default (`DefaultVolumeSizeLimitMB = 30 * KiByte`), and in the default build the 16 bytes are `NeedleMapEntrySize = NeedleIdSize + OffsetSize + SizeSize` (`offset_4bytes.go`, `//go:build !5BytesOffset`; the build for larger volumes, with 5-byte offsets, has 17). So a read is one lookup in memory and one disk read: the small-file problem of lesson 4 solved by packing, the way the course's training set is packed into shards. Its README compares itself with Ceph in its own words: "Ceph uses CRUSH hashing to automatically manage data placement", while "SeaweedFS places data by assigning them to any writable volumes". It trades a computed placement for a small central table, of volumes rather than of files.

MinIO, long the usual S3 server to run yourself, has its community repository on GitHub archived (read-only; its last push was 24 April 2026).

**LUMI-O**, the object store of the European LUMI machine. Its operator's page (read 10 December 2026): "LUMI-O offers a total of 30 PB storage space", "By default 150 TB of storage space is allocated per LUMI project", "One bucket can contain up to 500k objects"; it does not name the software. LUMI's training material (the December 2024 course, `2day-20241210/10-ObjectStorage`, re-read 10 December 2026; not the operator's documentation) says "LUMI-O is an object storage system (based on Ceph)", "each object is spread over 11 so-called storage nodes, spread over at least 6 racks, with never more than 2 storage nodes in a single rack", and "only 8 storage nodes of an object are needed to recover the data". The arithmetic from those words is mine: the raw space is 11 / 8 = 1.375 times the data, against 3 for three copies; any 3 of the 11 can be lost; a rack holds at most 2 of them, so a whole rack can go, as the material says, and a rack and one more node too. The material does not name the code, so this lesson does not call it 8 + 3.
"#,
        )
        .number(
            "seaweedram",
            "The course's training set as 10 million blobs in SeaweedFS: how many MB of the volume servers' memory does the index take, at 16 bytes a blob? (1 MB = 10⁶ bytes.)",
            160.0,
            "MB",
            "160 MB: 10 000 000 × 16 bytes = 160 000 000 bytes, spread over the volume servers that hold the blobs. Each entry, in the default build, is a needle id (8 bytes), an offset (4) and a size (4). On disk the same set fills at least 32 volumes of 30 GiB (1 TB / 30 GiB is 31.04), the master tracks those, not 10 million files, and each blob costs 40 bytes of headers there.\n\nThe tempting 16 MB and 1.6 GB each slip a factor of ten, in the count of blobs or in the conversion to MB; the blobs' data stays on disk. That is the point of Haystack's design: the index of every object fits in memory, so a read is one disk access, where a local filesystem would first read an inode.",
        )
        .hint("Entries times bytes per entry.")
        .text(
            "**What you can do now**

- Say what an object store gives up (in-place writes, rename, a namespace) and why whole-object writes let it place and move objects freely.
- Name RADOS's parts (OSDs on BlueStore, monitors agreeing by Paxos, pools and placement groups) and compute an object's PG with `ceph_stable_mod`.
- Predict what moves when a server joins or leaves: about the changed share under CRUSH, rendezvous or consistent hashing, a little more for real CRUSH's per-replica draws, and almost everything under `hash mod n`.
- Choose a failure domain and a PG count, and say what too few and too many PGs cost.
- Follow a write to a replicated and an erasure-coded pool, say when it is acknowledged, and what peering keeps of a write that was not.
- Size an RGW bucket's index shards and a SeaweedFS volume server's index.

Not run in this lesson: a Ceph cluster, RGW or SeaweedFS. CRUSH and `osdmaptool` were run on laptopthree from Ubuntu's Ceph 20.2.0 packages, not the pinned 21.2.0; everything else is from the source and documentation at v21.2.0 and SeaweedFS 4.57.

Next: the storage under a training run's checkpoints.",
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

#[allow(clippy::cast_precision_loss)]
fn f(value: usize) -> f64 {
    value as f64
}

// The model's placement: straw2's draw, top k.

const SEED: u64 = 0x5EED;

/// splitmix64's finaliser: the model's hash (not Ceph's rjenkins).
fn mix(z: u64) -> u64 {
    let mut z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash3(a: u64, b: u64, c: u64) -> u64 {
    mix(mix(mix(a ^ SEED) ^ b) ^ c)
}

/// straw2's draw for item `item` and input `x`: ln(u) / weight, u in (0, 1].
#[allow(clippy::cast_precision_loss)]
fn draw(x: u64, item: u64, weight: f64) -> f64 {
    if weight <= 0.0 {
        return f64::NEG_INFINITY;
    }
    let u = ((hash3(x, item, 0) >> 11) + 1) as f64 / (1_u64 << 53) as f64;
    u.ln() / weight
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Domain {
    Host,
    Osd,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Osd {
    id: u32,
    host: u32,
    /// Its CRUSH weight, which marking it out does not change.
    weight: f64,
    /// Whether it is in: up and holding data.
    up: bool,
}

impl Osd {
    fn on(&self) -> bool {
        self.up && self.weight > 0.0
    }
}

/// The OSDs input `x` is placed on: with one copy per host, the `size`
/// hosts with the highest draws among those with an OSD in (a host weighs
/// the CRUSH weights of all its OSDs, in or out, as in Ceph), each giving
/// its OSD in with the highest draw; with one copy per OSD, the `size` OSDs
/// in with the highest draws. The first is the primary.
fn place(x: u64, osds: &[Osd], size: usize, domain: Domain) -> Vec<u32> {
    match domain {
        Domain::Host => {
            let mut hosts: Vec<(u32, f64)> = Vec::new();
            for o in osds
                .iter()
                .filter(|o| osds.iter().any(|p| p.host == o.host && p.on()))
            {
                match hosts.iter_mut().find(|(h, _)| *h == o.host) {
                    Some((_, w)) => *w += o.weight,
                    None => hosts.push((o.host, o.weight)),
                }
            }
            let mut ranked: Vec<(f64, u32)> = hosts
                .iter()
                .filter(|&&(_, w)| w > 0.0)
                .map(|&(h, w)| (draw(x, 1000 + u64::from(h), w), h))
                .collect();
            ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
            ranked
                .iter()
                .take(size)
                .filter_map(|&(_, h)| {
                    osds.iter()
                        .filter(|o| o.host == h && o.on())
                        .map(|o| (draw(x, u64::from(o.id), o.weight), o.id))
                        .max_by(|a, b| a.0.total_cmp(&b.0))
                        .map(|(_, id)| id)
                })
                .collect()
        }
        Domain::Osd => {
            let mut ranked: Vec<(f64, u32)> = osds
                .iter()
                .filter(|o| o.on())
                .map(|o| (draw(x, u64::from(o.id), o.weight), o.id))
                .collect();
            ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
            ranked.iter().take(size).map(|&(_, id)| id).collect()
        }
    }
}

/// `hash mod n` with copies: the OSD at the hash modulo the OSDs that are
/// in (by id), and the next `size - 1`.
#[allow(clippy::cast_possible_truncation)]
fn modulo(x: u64, osds: &[Osd], size: usize) -> Vec<u32> {
    let mut ins: Vec<u32> = osds.iter().filter(|o| o.on()).map(|o| o.id).collect();
    ins.sort_unstable();
    if ins.is_empty() {
        return Vec::new();
    }
    let n = ins.len();
    let i = (mix(x ^ 0xABC) % n as u64) as usize;
    (0..size.min(n)).map(|j| ins[(i + j) % n]).collect()
}

/// Copies in `now` that are not in `before`.
fn new_in(now: &[u32], before: &[u32]) -> usize {
    now.iter().filter(|o| !before.contains(o)).count()
}

/// Hosts of three OSDs of weight 1.
fn plain(hosts: u32) -> Vec<Osd> {
    (0..hosts * 3)
        .map(|id| Osd {
            id,
            host: id / 3,
            weight: 1.0,
            up: true,
        })
        .collect()
}

// Objects to PGs to OSDs: rados-crush.

const PG_NUM: u64 = 64;
const OBJECTS: u64 = 6400;
const SIZE: usize = 3;
const START_HOSTS: u32 = 4;
const MAX_HOSTS: u32 = 6;
/// What makes a PG's input to the placement: the model's pool.
const CRUSH_POOL: u64 = 1_000_000;

/// What adding a host does, for the text.
#[derive(Clone, Copy, Debug)]
struct Added {
    share: f64,
    moved: f64,
    mod_moved: f64,
}

/// A small cluster under the model's CRUSH, with a count of what moved.
#[derive(Clone, Debug)]
pub struct Crush {
    domain: Domain,
    hosts: u32,
    w0: f64,
    out: Vec<u32>,
    failed: Vec<u32>,
    lost: Vec<u64>,
    objects: Vec<u64>,
    per_pg: Vec<usize>,
    base: Vec<Vec<u32>>,
    base_mod: Vec<Vec<u32>>,
}

impl Crush {
    pub fn new(spec: &FigureSpec) -> Self {
        let domain = if spec.text("domain", "host") == "osd" {
            Domain::Osd
        } else {
            Domain::Host
        };
        Self::start(domain)
    }

    fn start(domain: Domain) -> Self {
        let objects: Vec<u64> = (0..OBJECTS).map(|i| hash3(7, i, 1)).collect();
        let mut per_pg = vec![0; PG_NUM as usize];
        for o in &objects {
            per_pg[(o % PG_NUM) as usize] += 1;
        }
        let first = plain(START_HOSTS);
        let base = (0..PG_NUM)
            .map(|p| place(CRUSH_POOL + p, &first, SIZE, domain))
            .collect();
        let base_mod = objects.iter().map(|&o| modulo(o, &first, SIZE)).collect();
        Self {
            domain,
            hosts: START_HOSTS,
            w0: 1.0,
            out: Vec::new(),
            failed: Vec::new(),
            lost: Vec::new(),
            objects,
            per_pg,
            base,
            base_mod,
        }
    }

    fn weight(&self, id: u32) -> f64 {
        let h = id / 3;
        if h >= self.hosts || self.failed.contains(&h) || self.out.contains(&id) {
            0.0
        } else if id == 0 {
            self.w0
        } else {
            1.0
        }
    }

    fn osds(&self) -> Vec<Osd> {
        (0..self.hosts * 3)
            .map(|id| Osd {
                id,
                host: id / 3,
                weight: if id == 0 { self.w0 } else { 1.0 },
                up: !self.failed.contains(&(id / 3)) && !self.out.contains(&id),
            })
            .collect()
    }

    fn placement(&self) -> Vec<Vec<u32>> {
        let osds = self.osds();
        (0..PG_NUM)
            .map(|p| place(CRUSH_POOL + p, &osds, SIZE, self.domain))
            .collect()
    }

    /// The share of all object copies that moved since the start.
    fn moved(&self) -> f64 {
        let now = self.placement();
        let slots: usize = (0..PG_NUM as usize)
            .map(|p| self.per_pg[p] * new_in(&now[p], &self.base[p]))
            .sum();
        f(slots) / f(OBJECTS as usize * SIZE)
    }

    /// The same for `hash mod n` over the OSDs that are in.
    fn mod_moved(&self) -> f64 {
        let osds = self.osds();
        let slots: usize = self
            .objects
            .iter()
            .zip(&self.base_mod)
            .map(|(&o, before)| new_in(&modulo(o, &osds, SIZE), before))
            .sum();
        f(slots) / f(OBJECTS as usize * SIZE)
    }

    /// The weight that changed since the start, as a share of the larger
    /// of the total weights then and now.
    fn share(&self) -> f64 {
        let base = |id: u32| if id < START_HOSTS * 3 { 1.0 } else { 0.0 };
        let ids = 0..MAX_HOSTS * 3;
        let changed: f64 = ids
            .clone()
            .map(|id| (self.weight(id) - base(id)).abs())
            .sum();
        let then: f64 = ids.clone().map(base).sum();
        let now: f64 = ids.map(|id| self.weight(id)).sum();
        changed / then.max(now)
    }

    fn near_share(&self) -> bool {
        let share = self.share();
        share > 0.0 && (self.moved() - share).abs() <= 0.3 * share
    }

    /// The PGs whose every copy is on host `h` now.
    fn lost_if_failed(&self, h: u32) -> Vec<u64> {
        self.placement()
            .iter()
            .enumerate()
            .filter(|(_, set)| !set.is_empty() && set.iter().all(|o| o / 3 == h))
            .map(|(p, _)| p as u64)
            .collect()
    }

    fn lost_objects(&self) -> usize {
        self.lost.iter().map(|&p| self.per_pg[p as usize]).sum()
    }

    fn fail(&mut self, h: u32) {
        if h >= self.hosts || self.failed.contains(&h) {
            return;
        }
        for p in self.lost_if_failed(h) {
            if !self.lost.contains(&p) {
                self.lost.push(p);
            }
        }
        self.failed.push(h);
    }

    fn after_adding_a_host() -> Added {
        let mut c = Self::start(Domain::Host);
        c.act(&Action::Press("addhost".to_owned()));
        Added {
            share: c.share(),
            moved: c.moved(),
            mod_moved: c.mod_moved(),
        }
    }

    /// The first host whose failure loses data under one copy per OSD:
    /// the host, the PGs lost and their objects.
    fn host_that_loses_data() -> (u32, usize, usize) {
        let c = Self::start(Domain::Osd);
        (0..START_HOSTS)
            .find_map(|h| {
                let lost = c.lost_if_failed(h);
                (!lost.is_empty()).then(|| {
                    let objects = lost.iter().map(|&p| c.per_pg[p as usize]).sum();
                    (h, lost.len(), objects)
                })
            })
            .unwrap_or((0, 0, 0))
    }

    fn rule(&self) -> &'static str {
        match self.domain {
            Domain::Host => "one copy per host",
            Domain::Osd => "one copy per OSD",
        }
    }

    fn ins(&self) -> usize {
        self.osds().iter().filter(|o| o.on()).count()
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Crush {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "64 PGs of {} objects, 3 copies, {}",
                grouped(u128::from(OBJECTS)),
                self.rule()
            ),
        );
        let now = self.placement();
        let mut held = vec![0_usize; (MAX_HOSTS * 3) as usize];
        for set in &now {
            for &o in set {
                held[o as usize] += 1;
            }
        }
        for h in 0..self.hosts {
            let x = 8.0 + 64.0 * f64::from(h);
            let dead = self.failed.contains(&h);
            svg.hit(&format!("host:{h}"), &format!("Fail host{h}"), |s| {
                s.rect(
                    (x + 2.0, 24.0, 60.0, 22.0),
                    3.0,
                    if dead { "lf-fill-bad" } else { "lf-c2" },
                );
                s.text(
                    (x + 32.0, 39.0),
                    "lf-mid lf-small",
                    &if dead {
                        "failed".to_owned()
                    } else {
                        format!("host{h}")
                    },
                );
            });
            for j in 0..3 {
                let id = 3 * h + j;
                let y = 52.0 + 44.0 * f64::from(j);
                let out = self.out.contains(&id);
                let class = if dead {
                    "lf-fill-bad"
                } else if out {
                    "lf-box"
                } else {
                    "lf-c1"
                };
                let label = if dead {
                    "lost".to_owned()
                } else if out {
                    "out".to_owned()
                } else {
                    counted(held[id as usize], "PG", "PGs")
                };
                svg.hit(
                    &format!("osd:{id}"),
                    &format!("Mark osd.{id} out or in"),
                    |s| {
                        s.rect((x + 2.0, y, 60.0, 40.0), 3.0, class);
                        s.text(
                            (x + 32.0, y + 16.0),
                            "lf-mid lf-small",
                            &format!("osd.{id}"),
                        );
                        s.text((x + 32.0, y + 32.0), "lf-mid lf-small lf-bold", &label);
                    },
                );
            }
        }
        svg.text(
            (8.0, 200.0),
            "lf-small lf-muted",
            "Copies of objects moved since the start",
        );
        let bars = [
            ("CRUSH model", self.moved()),
            ("hash mod n", self.mod_moved()),
        ];
        for (i, (name, share)) in bars.iter().enumerate() {
            let y = 208.0 + 24.0 * i as f64;
            svg.text(
                (8.0, y + 11.0),
                "lf-small",
                &format!("{name} {}%", tidy(share * 100.0, 1)),
            );
            svg.rect((140.0, y + 1.0, 252.0, 12.0), 2.0, "lf-box");
            svg.rect(
                (140.0, y + 1.0, (252.0 * share).max(1.0), 12.0),
                2.0,
                if i == 0 {
                    "lf-fill-accent"
                } else {
                    "lf-fill-warn"
                },
            );
        }
        svg.text(
            (8.0, 272.0),
            "lf-small",
            &format!(
                "Weight changed: {}% of the total; {} OSDs in",
                tidy(self.share() * 100.0, 1),
                self.ins()
            ),
        );
        let lost = self.lost_objects();
        svg.text(
            (8.0, 292.0),
            if lost > 0 {
                "lf-small lf-bad"
            } else {
                "lf-small lf-muted"
            },
            &format!(
                "Lost: {} in {}",
                counted(lost, "object", "objects"),
                counted(self.lost.len(), "PG", "PGs")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "domain",
                "Failure domain",
                &["one copy per host", "one copy per OSD"],
                usize::from(self.domain == Domain::Osd),
            ),
            button("addhost", "Add a host", self.hosts < MAX_HOSTS),
            slider(
                "w0",
                "Weight of osd.0",
                (0.0, 3.0, 0.5),
                self.w0,
                tidy(self.w0, 1),
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("domain") {
            *self = Self::start(if i == 1 { Domain::Osd } else { Domain::Host });
        }
        match action.pressed() {
            Some("addhost") if self.hosts < MAX_HOSTS => self.hosts += 1,
            Some("reset") => *self = Self::start(self.domain),
            _ => {}
        }
        if let Some(v) = action.set("w0") {
            self.w0 = (f64::from(stop(v * 2.0, 0, 6))) / 2.0;
        }
        if let Some(h) = action.hit("host:").and_then(|s| s.parse::<u32>().ok()) {
            self.fail(h);
        }
        if let Some(id) = action.hit("osd:").and_then(|s| s.parse::<u32>().ok())
            && id / 3 < self.hosts
            && !self.failed.contains(&(id / 3))
        {
            if let Some(at) = self.out.iter().position(|&o| o == id) {
                self.out.remove(at);
            } else {
                self.out.push(id);
            }
        }
    }

    fn readout(&self) -> String {
        format!(
            "With {} on {} hosts and {} OSDs in, {}% of the object copies have moved since the start, against {}% of the weight changed; hash mod n would have moved {}%, and {} lost.",
            self.rule(),
            self.hosts - u32::try_from(self.failed.len()).unwrap_or(0),
            self.ins(),
            tidy(self.moved() * 100.0, 1),
            tidy(self.share() * 100.0, 1),
            tidy(self.mod_moved() * 100.0, 1),
            counted(self.lost_objects(), "object is", "objects are"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "hosts" => want.parse::<u32>().is_ok_and(|n| n == self.hosts),
            "near_share" => flag(want, self.near_share()),
            "mod_over" => want
                .parse::<f64>()
                .is_ok_and(|p| self.mod_moved() * 100.0 > p),
            "domain" => {
                want == match self.domain {
                    Domain::Host => "host",
                    Domain::Osd => "osd",
                }
            }
            "lost_over" => want.parse::<usize>().is_ok_and(|n| self.lost_objects() > n),
            _ => false,
        })
    }
}

// PG count against OSD sizes: rados-pg.

/// The powers of two the slider stops at: 16 to 4096.
const PG_STOPS: u32 = 8;
/// The mean fill: the model's choice.
const MEAN_FILL: f64 = 0.6;
const MAX_PG_PER_OSD: usize = 500;
const PG_POOL: u64 = 2_000_000;

/// What one PG count gives.
#[derive(Clone, Debug)]
struct PgStats {
    fills: Vec<f64>,
    fullest: usize,
    emptiest: usize,
    fullest_ratio: f64,
    max_pgs: usize,
    mean_pgs: f64,
}

/// One pool's PGs on 12 OSDs of mixed or equal sizes.
#[derive(Clone, Debug)]
pub struct Pgs {
    step: u32,
    mixed: bool,
}

impl Pgs {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            step: stop(spec.number("pgs", 2.0), 0, PG_STOPS),
            mixed: spec.text("disks", "mixed") != "equal",
        }
    }

    fn pg_num(&self) -> usize {
        16 << self.step
    }

    fn sizes(mixed: bool) -> [f64; 3] {
        if mixed {
            [4.0, 8.0, 12.0]
        } else {
            [8.0, 8.0, 8.0]
        }
    }

    fn osds(mixed: bool) -> Vec<Osd> {
        let sizes = Self::sizes(mixed);
        (0..12)
            .map(|id| Osd {
                id,
                host: id / 3,
                weight: sizes[(id % 3) as usize],
                up: true,
            })
            .collect()
    }

    fn stats(pg_num: usize, mixed: bool) -> PgStats {
        let osds = Self::osds(mixed);
        let mut counts = vec![0_usize; osds.len()];
        for p in 0..pg_num as u64 {
            for o in place(PG_POOL + p, &osds, SIZE, Domain::Host) {
                counts[o as usize] += 1;
            }
        }
        let raw: f64 = osds.iter().map(|o| o.weight).sum();
        // Data before copying, so that three copies fill MEAN_FILL.
        let data = MEAN_FILL * raw / 3.0;
        let fills: Vec<f64> = osds
            .iter()
            .map(|o| f(counts[o.id as usize]) * data / f(pg_num) / o.weight)
            .collect();
        let by = |a: &usize, b: &usize| fills[*a].total_cmp(&fills[*b]);
        let fullest = (0..fills.len()).max_by(by).unwrap_or(0);
        let emptiest = (0..fills.len()).min_by(by).unwrap_or(0);
        PgStats {
            fullest_ratio: fills[fullest] / MEAN_FILL,
            max_pgs: counts.iter().copied().max().unwrap_or(0),
            mean_pgs: f(pg_num * SIZE) / f(osds.len()),
            fills,
            fullest,
            emptiest,
        }
    }

    fn within(pg_num: usize, mixed: bool, pct: f64) -> bool {
        Self::stats(pg_num, mixed).fullest_ratio <= 1.0 + pct / 100.0 + 1e-12
    }

    fn smallest_within(&self, pct: f64) -> bool {
        Self::within(self.pg_num(), self.mixed, pct)
            && (0..self.step).all(|s| !Self::within(16 << s, self.mixed, pct))
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Pgs {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let s = Self::stats(self.pg_num(), self.mixed);
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "pg_num {}: {} PG copies per OSD on average",
                self.pg_num(),
                tidy(s.mean_pgs, 0)
            ),
        );
        let (top, bottom) = (36.0, 196.0);
        let y_of = |fill: f64| bottom - (bottom - top) * fill.min(1.0);
        svg.line((40.0, bottom), (392.0, bottom), "lf-line");
        svg.text((36.0, top + 4.0), "lf-end lf-tiny lf-muted", "100%");
        svg.text((36.0, bottom), "lf-end lf-tiny lf-muted", "0");
        svg.text(
            (36.0, y_of(MEAN_FILL) + 3.0),
            "lf-end lf-tiny lf-muted",
            "mean",
        );
        let sizes = Self::sizes(self.mixed);
        for (i, &fill) in s.fills.iter().enumerate() {
            let x = 44.0 + 29.0 * i as f64;
            let class = if fill > MEAN_FILL * 1.1 {
                "lf-fill-bad"
            } else {
                "lf-fill-good"
            };
            svg.rect((x, top, 24.0, bottom - top), 2.0, "lf-box");
            let y = y_of(fill);
            svg.rect((x, y, 24.0, (bottom - y).max(1.0)), 2.0, class);
            svg.text((x + 12.0, bottom + 13.0), "lf-mid lf-tiny", &i.to_string());
            svg.text(
                (x + 12.0, bottom + 25.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}T", sizes[i % 3]),
            );
        }
        svg.line(
            (40.0, y_of(MEAN_FILL)),
            (392.0, y_of(MEAN_FILL)),
            "lf-accent-line lf-dash",
        );
        svg.line(
            (40.0, y_of(MEAN_FILL * 1.1)),
            (392.0, y_of(MEAN_FILL * 1.1)),
            "lf-bad-line lf-dash",
        );
        svg.text(
            (8.0, 248.0),
            "lf-small",
            &format!(
                "Fullest osd.{}: {}% full, {}% of the mean",
                s.fullest,
                tidy(s.fills[s.fullest] * 100.0, 1),
                tidy(s.fullest_ratio * 100.0, 1)
            ),
        );
        svg.text(
            (8.0, 268.0),
            "lf-small",
            &format!(
                "Emptiest osd.{}: {}% full",
                s.emptiest,
                tidy(s.fills[s.emptiest] * 100.0, 1)
            ),
        );
        let refused = s.mean_pgs > f(MAX_PG_PER_OSD);
        svg.text(
            (8.0, 288.0),
            if refused {
                "lf-small lf-bad"
            } else {
                "lf-small lf-muted"
            },
            &if refused {
                format!(
                    "Average {} PGs an OSD: over 500, the monitor refuses",
                    tidy(s.mean_pgs, 0)
                )
            } else {
                format!("Most PG copies on one OSD: {}", s.max_pgs)
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "pgs",
                "pg_num",
                (0.0, f64::from(PG_STOPS), 1.0),
                f64::from(self.step),
                self.pg_num().to_string(),
            ),
            pick(
                "disks",
                "Disks",
                &["4, 8 and 12 TB", "all 8 TB"],
                usize::from(!self.mixed),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("pgs") {
            self.step = stop(v, 0, PG_STOPS);
        }
        if let Some(i) = action.picked("disks") {
            self.mixed = i == 0;
        }
    }

    fn readout(&self) -> String {
        let s = Self::stats(self.pg_num(), self.mixed);
        format!(
            "With pg_num {} on 12 OSDs of {}, each OSD holds {} PG copies on average and at most {}; the fullest, osd.{}, is {}% full, {}% of the mean fill of 60%, and the emptiest {}%{}.",
            self.pg_num(),
            if self.mixed { "4, 8 and 12 TB" } else { "8 TB" },
            tidy(s.mean_pgs, 0),
            s.max_pgs,
            s.fullest,
            tidy(s.fills[s.fullest] * 100.0, 1),
            tidy(s.fullest_ratio * 100.0, 1),
            tidy(s.fills[s.emptiest] * 100.0, 1),
            if s.mean_pgs > f(MAX_PG_PER_OSD) {
                ", but the monitor would refuse this pg_num"
            } else {
                ""
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "smallest_within" => want.parse::<f64>().is_ok_and(|p| self.smallest_within(p)),
            "disks" => want == if self.mixed { "mixed" } else { "equal" },
            "pgs" => want.parse::<usize>().is_ok_and(|n| n == self.pg_num()),
            _ => false,
        })
    }
}

// One write, one failure: rados-write.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pool {
    Rep,
    Ec,
}

impl Pool {
    fn members(self) -> &'static [u32] {
        match self {
            Self::Rep => &[3, 7, 10],
            Self::Ec => &[2, 5, 8, 11, 0, 9],
        }
    }

    fn chunk(self, i: usize) -> String {
        match self {
            Self::Rep if i == 0 => "primary".to_owned(),
            Self::Rep => "replica".to_owned(),
            Self::Ec if i < 4 => format!("D{i}"),
            Self::Ec => format!("C{}", i - 4),
        }
    }

    /// The stage at which the client is acknowledged.
    fn last(self) -> u32 {
        match self {
            Self::Rep => 5,
            Self::Ec => 8,
        }
    }

    fn min_size(self) -> usize {
        match self {
            Self::Rep => 2,
            Self::Ec => 5,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rep => "3× pool",
            Self::Ec => "4 + 2 pool",
        }
    }
}

/// A write of version 2 to one PG, step by step.
#[derive(Clone, Debug)]
pub struct Write {
    pool: Pool,
    stage: u32,
    failed: Option<usize>,
}

impl Write {
    pub fn new(spec: &FigureSpec) -> Self {
        let pool = if spec.text("pool", "rep") == "ec" {
            Pool::Ec
        } else {
            Pool::Rep
        };
        Self {
            pool,
            stage: stop(spec.number("stage", 0.0), 0, pool.last()),
            failed: None,
        }
    }

    /// Whether member `i` has committed version 2. The model's order: the
    /// primary first, then the others in turn.
    fn has_v2(&self, i: usize) -> bool {
        self.stage >= 2 + u32::try_from(i).unwrap_or(u32::MAX)
    }

    fn acked(&self) -> bool {
        self.stage >= self.pool.last()
    }

    /// What a read returns after peering, once an OSD has failed.
    fn reads_v2(&self) -> Option<bool> {
        let failed = self.failed?;
        let mut survivors = (0..self.pool.members().len()).filter(|&i| i != failed);
        Some(match self.pool {
            Pool::Rep => survivors.any(|i| self.has_v2(i)),
            Pool::Ec => survivors.all(|i| self.has_v2(i)),
        })
    }

    fn step_text(&self) -> (String, String) {
        let m = self.pool.members();
        let n = m.len();
        match (self.pool, self.stage) {
            (_, 0) => (
                format!("The client is about to send version 2 to osd.{},", m[0]),
                "the PG's primary.".to_owned(),
            ),
            (Pool::Rep, 1) => (
                format!("osd.{} has the request: it logs it and sends", m[0]),
                format!("it to osd.{} and osd.{}.", m[1], m[2]),
            ),
            (Pool::Ec, 1) => (
                format!("osd.{} has the request: it encodes 4 data", m[0]),
                "and 2 coding chunks and sends one to each OSD.".to_owned(),
            ),
            (_, s) if s < self.pool.last() => {
                let i = (s - 2) as usize;
                let what = match self.pool {
                    Pool::Rep => "v2".to_owned(),
                    Pool::Ec => format!("chunk {} of v2", self.pool.chunk(i)),
                };
                (
                    format!("osd.{} has committed {what}:", m[i]),
                    format!("{} of {n} OSDs have it.", i + 1),
                )
            }
            _ => (
                "Every OSD of the acting set has v2:".to_owned(),
                "the primary acknowledges the client.".to_owned(),
            ),
        }
    }

    fn outcome(&self) -> Option<String> {
        let failed = self.failed?;
        let osd = self.pool.members()[failed];
        let v2 = self.reads_v2().unwrap_or(false);
        let rule = match self.pool {
            Pool::Rep => "newest",
            Pool::Ec => "oldest",
        };
        Some(format!(
            "osd.{osd} failed{}; peering keeps the {rule} log: reads give {}",
            if self.acked() {
                " after the ack"
            } else {
                " before any ack"
            },
            if v2 { "v2" } else { "v1" }
        ))
    }
}

#[allow(clippy::cast_precision_loss)]
impl Figure for Write {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let m = self.pool.members();
        let n = m.len();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "A write of v2 to a {}, min_size {}",
                self.pool.name(),
                self.pool.min_size()
            ),
        );
        svg.rect((150.0, 24.0, 100.0, 26.0), 4.0, "lf-c2");
        svg.text(
            (200.0, 41.0),
            "lf-mid lf-small",
            if self.acked() {
                "client: acked"
            } else {
                "client: waiting"
            },
        );
        let w = 384.0 / n as f64;
        let cx = |i: usize| 8.0 + w * i as f64 + w / 2.0;
        if self.stage >= 1 {
            svg.arrow((200.0, 50.0), (cx(0), 93.0), "lf-accent-line");
            for i in 1..n {
                let x = cx(i);
                svg.path(
                    &format!("M{} 154 V166 H{x} V158", cx(0)),
                    "lf-none lf-accent-line lf-thin",
                );
            }
        }
        if self.acked() {
            svg.arrow((cx(0) + 6.0, 93.0), (220.0, 51.0), "lf-good-line");
        }
        for (i, &id) in m.iter().enumerate() {
            let x = 8.0 + w * i as f64;
            let dead = self.failed == Some(i);
            let class = if dead {
                "lf-fill-bad"
            } else if self.has_v2(i) {
                "lf-fill-good"
            } else {
                "lf-c1"
            };
            let held = if dead {
                "failed"
            } else if self.has_v2(i) {
                "v2"
            } else {
                "v1"
            };
            svg.hit(&format!("osd:{i}"), &format!("Fail osd.{id}"), |s| {
                s.rect((x + 3.0, 96.0, w - 6.0, 58.0), 3.0, class);
                s.text(
                    (x + w / 2.0, 112.0),
                    "lf-mid lf-small",
                    &format!("osd.{id}"),
                );
                s.text(
                    (x + w / 2.0, 128.0),
                    "lf-mid lf-tiny lf-muted",
                    &self.pool.chunk(i),
                );
                s.text((x + w / 2.0, 146.0), "lf-mid lf-small lf-bold", held);
            });
        }
        let (a, b) = self.step_text();
        svg.text((8.0, 196.0), "lf-small", &a);
        svg.text((8.0, 214.0), "lf-small", &b);
        if let Some(o) = self.outcome() {
            let (first, rest) = o.split_once("; ").unwrap_or((o.as_str(), ""));
            svg.text((8.0, 246.0), "lf-small lf-bold", first);
            svg.text((8.0, 264.0), "lf-small lf-bold", rest);
        } else {
            svg.text(
                (8.0, 246.0),
                "lf-small lf-muted",
                "Press an OSD to fail it now.",
            );
        }
        let survivors = n - usize::from(self.failed.is_some());
        svg.text(
            (8.0, 290.0),
            "lf-small lf-muted",
            &format!(
                "{} of {n} OSDs up; the PG serves I/O with {} or more",
                survivors,
                self.pool.min_size()
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "pool",
                "Pool",
                &["3 copies", "4 + 2 erasure code"],
                usize::from(self.pool == Pool::Ec),
            ),
            button("next", "Next step", self.failed.is_none() && !self.acked()),
            button("restart", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.picked("pool") {
            self.pool = if i == 1 { Pool::Ec } else { Pool::Rep };
            self.stage = 0;
            self.failed = None;
        }
        match action.pressed() {
            Some("next") if self.failed.is_none() && !self.acked() => self.stage += 1,
            Some("restart") => {
                self.stage = 0;
                self.failed = None;
            }
            _ => {}
        }
        if let Some(i) = action.hit("osd:").and_then(|s| s.parse::<usize>().ok())
            && i < self.pool.members().len()
            && self.failed.is_none()
        {
            self.failed = Some(i);
        }
    }

    fn readout(&self) -> String {
        let (a, b) = self.step_text();
        let mut text = format!("In the {}: {a} {b}", self.pool.name());
        if let Some(o) = self.outcome() {
            let _ = write!(text, " Then {o}.");
        } else {
            text.push_str(" No OSD has failed.");
        }
        text
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pool" => {
                want == match self.pool {
                    Pool::Rep => "rep",
                    Pool::Ec => "ec",
                }
            }
            "failed" => flag(want, self.failed.is_some()),
            "acked" => flag(want, self.acked()),
            "reads" => match self.reads_v2() {
                Some(true) => want == "v2",
                Some(false) => want == "v1",
                None => false,
            },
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    #[test]
    fn the_text_numbers() {
        // ceph_stable_mod: pg_num 12, mask 15, 13 folds to 5.
        assert_eq!(pg_mask(12), 15);
        assert_eq!(pg_mask(64), 63);
        assert_eq!(pg_mask(768), 1023);
        assert_eq!(stable_mod(13, 12, 15), 5);
        assert_eq!(stable_mod(11, 12, 15), 11);
        // With a power of two it is the modulo.
        assert!((0..10_000_u32).all(|x| stable_mod(x, 64, pg_mask(64)) == x % 64));
        // hash mod n, 10 to 11: 1 in 11 stays.
        let stays = (0..110_u32).filter(|h| h % 10 == h % 11).count();
        assert_eq!(stays, 10);
        // Re-replication: 20 TB over 47 OSDs at 100 MB/s.
        assert!((spread_hours(20.0, 47.0, 100.0) - 1.182).abs() < 1e-3);
        assert!((spread_hours(20.0, 1.0, 200.0) - 27.78).abs() < 1e-2);
        assert!((spread_hours(20.0, 1.0, 100.0) - 55.56).abs() < 1e-2);
        // RGW: 1 100 001 objects in 11 shards ask for 23; 10 million end at 197.
        assert_eq!(reshard_to(1_100_000, 11), None);
        assert_eq!(reshard_to(1_100_001, 11), Some(23));
        assert_eq!(reshards(10_000_000), vec![11, 23, 47, 97, 197]);
        assert_eq!(10_000_000 / 197, 50_761);
        // SeaweedFS: 16 bytes a blob, 30 GiB volumes.
        assert_eq!(10_000_000_u64 * 16, 160_000_000);
        let volumes: f64 = 1e12 / (30.0 * 1024.0 * 1024.0 * 1024.0);
        assert!((volumes - 31.04).abs() < 0.01);
        // LUMI-O's 11 over 8, and the EC min_size rule k + min(1, m - 1).
        assert!((11.0_f64 / 8.0 - 1.375).abs() < 1e-12);
        let ec_min = |k: u32, m: u32| k + 1.min(m - 1);
        assert_eq!(ec_min(4, 2), 5);
        assert_eq!(ec_min(2, 2), 3);
        assert_eq!(ec_min(2, 1), 2);
        // Replicated min_size: size - size / 2.
        assert_eq!(3 - 3 / 2, 2);
        // The real run's PG spread.
        assert!((215.0_f64 / 192.0 - 1.12).abs() < 0.001);
        assert_eq!(768 * 3 / 12, 192);
        // The fact-check's counts from its Python port of CRUSH: the old
        // hosts' extra moves, and osd.4's PGs after it is marked out.
        assert_eq!(1334 + 218, 1552);
        assert_eq!(83 + 92, 175);
        // The reduction threshold: min(10 000, ceil(100 000 / 100)).
        assert_eq!(10_000_u64.min(100_000_u64.div_ceil(100)), 1000);
    }

    /// The claim of the text: adding a host moves about its share under
    /// the model, and most under hash mod n, measured over many PGs.
    #[test]
    fn only_the_changed_share_moves() {
        let n = 10_000_u64;
        let four = plain(4);
        let five = plain(5);
        let before: Vec<_> = (0..n).map(|x| place(x, &four, 3, Domain::Host)).collect();
        let after: Vec<_> = (0..n).map(|x| place(x, &five, 3, Domain::Host)).collect();
        let moved: usize = after.iter().zip(&before).map(|(a, b)| new_in(a, b)).sum();
        let share = f(moved) / f(3 * n as usize);
        assert!((share - 0.2).abs() < 0.015, "{share}");
        // Every moved copy went to the new host.
        for (a, b) in after.iter().zip(&before) {
            for o in a.iter().filter(|o| !b.contains(o)) {
                assert!(*o >= 12);
            }
        }
        let mod_moved: usize = (0..n)
            .map(|x| new_in(&modulo(x, &five, 3), &modulo(x, &four, 3)))
            .sum();
        assert!(f(mod_moved) / f(3 * n as usize) > 0.75);
        // Marking an OSD out moves exactly the copies it held.
        let mut out = four.clone();
        out[4].up = false;
        let held = before.iter().filter(|s| s.contains(&4)).count();
        let moved_out: usize = (0..n)
            .map(|x| new_in(&place(x, &out, 3, Domain::Host), &before[x as usize]))
            .sum();
        assert_eq!(moved_out, held);
        assert!((f(held) / f(3 * n as usize) - 1.0 / 12.0).abs() < 0.01);
        // A heavier osd.0 makes host0 heavier: copies move only into host0,
        // and inside host0 only onto osd.0.
        let mut heavy = four.clone();
        heavy[0].weight = 2.0;
        for x in 0..n {
            let was = &before[x as usize];
            let a = place(x, &heavy, 3, Domain::Host);
            for o in a.iter().filter(|o| !was.contains(o)) {
                assert_eq!(*o / 3, 0);
                if was.iter().any(|p| p / 3 == 0) {
                    assert_eq!(*o, 0);
                }
            }
        }
        // straw2's race gives each item its share of the weight.
        let weighted = [
            Osd {
                id: 0,
                host: 0,
                weight: 1.0,
                up: true,
            },
            Osd {
                id: 1,
                host: 1,
                weight: 3.0,
                up: true,
            },
        ];
        let wins = (0..n)
            .filter(|&x| place(x, &weighted, 1, Domain::Osd) == vec![1])
            .count();
        assert!((f(wins) / f(n as usize) - 0.75).abs() < 0.015);
    }

    #[test]
    fn hosts_and_osds_are_distinct() {
        let c = Crush::start(Domain::Host);
        for set in c.placement() {
            assert_eq!(set.len(), 3);
            let mut hosts: Vec<u32> = set.iter().map(|o| o / 3).collect();
            hosts.dedup();
            hosts.sort_unstable();
            hosts.dedup();
            assert_eq!(hosts.len(), 3);
        }
        assert_eq!(c.per_pg.iter().sum::<usize>(), 6400);
        assert!(c.moved().abs() < 1e-12 && c.mod_moved().abs() < 1e-12);
    }

    #[test]
    fn crushadd_is_reached_by_adding_a_host() {
        let mut c = Crush::new(&fig("rados-crush"));
        let goal = "hosts=5&near_share=1&mod_over=50";
        assert!(!c.reached(goal));
        c.act(&press("addhost"));
        assert!(c.reached(goal));
        let a = Crush::after_adding_a_host();
        assert!((a.share - 0.2).abs() < 1e-12);
        assert!((a.moved - 0.1733).abs() < 1e-3, "{}", a.moved);
        assert!((a.mod_moved - 0.7993).abs() < 1e-3, "{}", a.mod_moved);
        // No copy moved between old hosts.
        let now = c.placement();
        for (p, set) in now.iter().enumerate() {
            for o in set.iter().filter(|o| !c.base[p].contains(o)) {
                assert!(*o >= 12);
            }
        }
        assert!(c.draw().contains("host4"));
        assert!(c.readout().contains("20%"));
    }

    #[test]
    fn domain_osd_loses_data_and_domain_host_never() {
        let host = Crush::start(Domain::Host);
        for h in 0..START_HOSTS {
            assert!(host.lost_if_failed(h).is_empty(), "{h}");
        }
        let (h, pgs, objects) = Crush::host_that_loses_data();
        assert_eq!((h, pgs, objects), (2, 1, 115));
        let osd = Crush::start(Domain::Osd);
        for g in 0..START_HOSTS {
            assert_eq!(osd.lost_if_failed(g).is_empty(), g != 2, "{g}");
        }
        assert_eq!(osd.lost_if_failed(2), vec![8]);
        let mut c = Crush::new(&fig("rados-crush"));
        let goal = "domain=osd&lost_over=0";
        assert!(!c.reached(goal));
        c.act(&choose("domain", 1));
        for g in 0..2 {
            c.act(&hit(&format!("host:{g}")));
            assert!(!c.reached(goal), "{g}");
        }
        c.act(&hit("host:2"));
        assert!(c.reached(goal));
        let mut once = Crush::new(&fig("rados-crush"));
        once.act(&choose("domain", 1));
        once.act(&hit("host:2"));
        assert!(once.draw().contains("Lost: 115 objects in 1 PG"));
        // The same presses under one copy per host lose nothing.
        let mut d = Crush::new(&fig("rados-crush"));
        for g in 0..3 {
            d.act(&hit(&format!("host:{g}")));
        }
        assert_eq!(d.lost_objects(), 0);
    }

    #[test]
    fn crush_controls_act() {
        let mut c = Crush::new(&fig("rados-crush"));
        c.act(&hit("osd:4"));
        assert!(c.out.contains(&4));
        let share = c.share();
        assert!((share - 1.0 / 12.0).abs() < 1e-12);
        assert!(c.draw().contains(">out<"));
        c.act(&hit("osd:4"));
        assert!(c.out.is_empty());
        c.act(&set("w0", 2.0));
        assert!((c.w0 - 2.0).abs() < 1e-12);
        c.act(&press("reset"));
        assert!((c.w0 - 1.0).abs() < 1e-12);
        for _ in 0..5 {
            c.act(&press("addhost"));
        }
        assert_eq!(c.hosts, MAX_HOSTS);
    }

    #[test]
    fn pg_counts_and_the_goal() {
        let s512 = Pgs::stats(512, true);
        let s1024 = Pgs::stats(1024, true);
        assert!(
            (s512.fullest_ratio - 1.156).abs() < 1e-3,
            "{}",
            s512.fullest_ratio
        );
        assert!(
            (s1024.fullest_ratio - 1.078).abs() < 1e-3,
            "{}",
            s1024.fullest_ratio
        );
        assert_eq!(s1024.max_pgs, 401);
        assert!((s1024.mean_pgs - 256.0).abs() < 1e-12);
        assert!(Pgs::stats(2048, true).mean_pgs > 500.0);
        let eq512 = Pgs::stats(512, false);
        assert!((eq512.fullest_ratio - 1.102).abs() < 1e-3);
        assert!(Pgs::within(1024, false, 10.0));
        // The goal holds at 1024 only.
        let goal = "smallest_within=10&disks=mixed";
        let mut p = Pgs::new(&fig("rados-pg").set("pgs", 2));
        assert!(!p.reached(goal));
        for step in 0..=PG_STOPS {
            p.act(&set("pgs", f64::from(step)));
            assert_eq!(p.reached(goal), p.pg_num() == 1024, "{}", p.pg_num());
        }
        p.act(&set("pgs", 6.0));
        assert!(p.reached(goal));
        assert!(p.readout().contains("107.8%"));
        assert!(p.draw().contains("osd."));
        p.act(&set("pgs", 7.0));
        assert!(p.draw().contains("the monitor refuses"));
        p.act(&choose("disks", 1));
        assert!(!p.reached(goal));
    }

    #[test]
    fn an_acknowledged_write_is_never_lost() {
        for pool in [Pool::Rep, Pool::Ec] {
            for stage in 0..=pool.last() {
                for failed in 0..pool.members().len() {
                    let w = Write {
                        pool,
                        stage,
                        failed: Some(failed),
                    };
                    if w.acked() {
                        assert_eq!(w.reads_v2(), Some(true));
                    }
                    if stage < 2 {
                        assert_eq!(w.reads_v2(), Some(false));
                    }
                }
            }
        }
    }

    #[test]
    fn unacked_is_reached_both_ways() {
        let goal = "failed=1&acked=0&reads=v2";
        let mut w = Write::new(&fig("rados-write"));
        assert!(!w.reached(goal));
        for _ in 0..3 {
            w.act(&press("next"));
        }
        assert!(w.has_v2(1) && !w.acked());
        w.act(&hit("osd:0"));
        assert!(w.reached(goal));
        assert!(w.draw().contains("reads give v2"));
        // In the EC pool: five chunks stored, the sixth OSD fails.
        let mut e = Write::new(&fig("rados-write"));
        e.act(&choose("pool", 1));
        for _ in 0..6 {
            e.act(&press("next"));
        }
        e.act(&hit("osd:5"));
        assert!(e.reached(goal));
        // Every state that meets it, searched.
        for pool in [Pool::Rep, Pool::Ec] {
            for stage in 0..=pool.last() {
                for failed in 0..pool.members().len() {
                    let w = Write {
                        pool,
                        stage,
                        failed: Some(failed),
                    };
                    let any_other = (0..pool.members().len())
                        .filter(|&i| i != failed)
                        .any(|i| w.has_v2(i));
                    let all_other = (0..pool.members().len())
                        .filter(|&i| i != failed)
                        .all(|i| w.has_v2(i));
                    let want = !w.acked()
                        && match pool {
                            Pool::Rep => any_other,
                            Pool::Ec => all_other,
                        };
                    assert_eq!(w.reached(goal), want, "{pool:?} {stage} {failed}");
                }
            }
        }
    }

    #[test]
    fn ecroll_rolls_back() {
        let mut e = Write::new(&fig("rados-write").set("pool", "ec").set("stage", 5));
        assert_eq!(e.pool, Pool::Ec);
        assert!((0..4).all(|i| e.has_v2(i)) && !e.has_v2(4));
        assert_eq!(e.pool.members()[5], 9);
        e.act(&hit("osd:5"));
        assert_eq!(e.reads_v2(), Some(false));
        // Five survivors: min_size 5 keeps it active.
        assert_eq!(e.pool.members().len() - 1, e.pool.min_size());
        assert!(e.draw().contains("reads give v1"));
        assert!(e.readout().contains("oldest"));
    }

    #[test]
    fn write_steps_draw() {
        let mut w = Write::new(&fig("rados-write"));
        assert!(w.draw().contains("osd.3") && w.draw().contains("primary"));
        for _ in 0..10 {
            w.act(&press("next"));
        }
        assert_eq!(w.stage, Pool::Rep.last());
        assert!(w.draw().contains("client: acked"));
        w.act(&press("restart"));
        assert_eq!(w.stage, 0);
        w.act(&choose("pool", 1));
        assert!(w.draw().contains("C1") && w.draw().contains("D0"));
    }
}
