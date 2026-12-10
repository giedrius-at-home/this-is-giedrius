//! Lesson 4: parallel filesystems: metadata and data apart.
//!
//! Its figures: one Lustre file on an MDS and eight OSTs, with its layout
//! (stripe count, size, Data-on-MDT) set by the learner, and the requests
//! an `open`, a read, a `stat` and an `ls -l` of many such files send to
//! each server; an MDS taking creates from clients in one shared
//! directory, a directory each or one striped directory, on one MDT or
//! four; and a training set of 1 TB read in one epoch as files of a size
//! the learner sets, with the seconds the MDS and the busiest OST are busy.
//!
//! Lustre is from the Operations Manual (doc.lustre.org, the continuous
//! build of 6 December 2026, which "covers a range of Lustre 2.x software
//! releases"), read on 9 December 2026, and from the source at tag 2.17.0
//! on the GitHub mirror of `fs/lustre-release`: `mgs_write_log_lov` in
//! `lustre/mgs/mgs_llog.c`, `lustre/include/uapi/linux/lustre/lustre_idl.h`
//! and `lnet/include/uapi/linux/lnet/lnet-types.h`. Where the manual and
//! the source disagree (the default stripe size), the source is followed.
//! BeeGFS is from its 8.4 documentation (doc.beegfs.io/8.4), CephFS from
//! the Umbrella documentation, DAOS from its 2.8 documentation, LUMI and
//! JUPITER from their operators' pages, all read on 9 December 2026.
//! Nothing here was run: no parallel filesystem exists on this server or on
//! the learner's laptops. Every rate inside a figure is the model's choice.

use std::fmt::Write as _;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, bytes, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![parallel()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "pfs-layout" => Box::new(Layout::new(spec)),
        "pfs-md" => Box::new(Md::new(spec)),
        "pfs-small" => Box::new(Small::new(spec)),
        _ => return None,
    })
}

// The numbers of the text and the questions.

/// Seconds to move `gb` gigabytes at `gbs` GB/s.
fn seconds(gb: f64, gbs: f64) -> f64 {
    gb / gbs
}

/// GB/s of one gigabit-per-second link.
fn gbit(gbits: f64) -> f64 {
    gbits / 8.0
}

/// Requests of `ls -l` over `n` files, each with `objects` OST objects:
/// a getattr to the MDS and a glimpse to each object (readdir left out).
fn list_rpcs(n: u64, objects: u64) -> u64 {
    n * (1 + objects)
}

#[allow(clippy::too_many_lines)]
fn parallel() -> Lesson {
    let nfs_link = gbit(100.0);
    let nfs_ckpt = seconds(840.0, nfs_link);
    let lumi_ckpt = seconds(840.0, 240.0);
    let per_node = nfs_link * 1000.0 / 1000.0;
    let ls_million = list_rpcs(1_000_000, 4);
    let ls_one = list_rpcs(1_000_000, 1);
    let ls_dom = list_rpcs(1_000_000, 0);
    let epoch_files = 10_000_000_u64;
    let epoch_ops = epoch_files * 2;
    #[allow(clippy::cast_precision_loss)]
    let epoch_md = epoch_ops as f64 / MDS_RATE;
    let lumi_p = 240.0 / 32.0;
    let lumi_f = 1740.0 / 58.0;
    let knee1 = Md::knee_of(1, Dirs::Each);
    let knee4 = Md::knee_of(4, Dirs::Each);
    let small_100k = Small::of(0, 50_000, false);
    let small_1g = Small::of(SMALL_SIZES.len() - 1, 50_000, false);
    let small_500m = Small::of(SMALL_SIZES.len() - 2, 50_000, false);
    let small_1g_stat = Small::of(SMALL_SIZES.len() - 1, 50_000, true);
    Lesson::new("storage", "parallel", "Parallel filesystems: metadata and data apart", 40)
        .summary("Say why one file server cannot feed a cluster, name the parts of Lustre and BeeGFS and what each holds, count the requests an open, a read, a stat and an ls -l send to which servers, predict when a metadata server stops scaling and what DNE or Data-on-MDT change, and price a training set of small files against the same bytes in shards.")
        .text(&format!(
            r#"
Lesson 3 made many disks look like one inside one machine. A cluster needs the opposite as well: one filesystem that a thousand machines see at once, with the same names and the same bytes. The simplest answer is a file server. **NFS** exports a directory from one server, and every client mounts it; every `open`, every `read` and every `write` of every client goes to that one machine.

That machine is the limit. Give it a 100 Gb/s network link, {} GB/s (the model's choice, a fast link for one server). Spread over 1 000 nodes that is {} MB/s each, less than one laptop's SSD. And take the course's big checkpoint: a 70-billion-parameter model with fp32 weights and Adam's two moments, 12 bytes a parameter, 840 GB. Through one 12.5 GB/s server it takes {} s before a single disk is considered. One LUMI-P filesystem, described below, is rated at 240 GB/s: {} s, if the job had it to itself, which it never does.

Bigger servers do not change the shape: whatever one machine can do, a thousand clients can ask for more. NFS has a parallel extension, **pNFS** (NFS version 4.1, RFC 8881, section 12), in which the server hands the client a layout that sends its reads and writes straight to data servers. That idea, a layout that sends the client to many servers, is the whole of this lesson.
"#,
            tidy(nfs_link, 1),
            tidy(per_node, 1),
            tidy(nfs_ckpt, 1),
            tidy(lumi_ckpt, 1),
        ))
        .about(
            "nfsfeed",
            "A job of 64 ranks writes its 15.6 GB checkpoint (244 MB a rank) to one NFS server with a 100 Gb/s link. If the link is the only limit, how many seconds does the checkpoint take?",
            1.248,
            0.01,
            "s",
            "1.248 s. 100 Gb/s is 12.5 GB/s, and 15.6 / 12.5 = 1.248. Every rank's 244 MB goes through the same link, so the time is the total over the one link, not 244 MB over it: the tempting 0.02 s (244 MB / 12.5 GB/s) assumes each rank has the server to itself.\n\nThe slip the other way is to forget the factor 8: 15.6 GB over \"100 GB/s\" gives 0.156 s. Network rates are in bits, storage sizes in bytes. And 1.2 s is the best case: the server must also put the bytes on its disks, and every one of the 64 opens and closes waits on the same machine.",
        )
        .hint("Convert the link to bytes a second first, then put the whole checkpoint through it.")
        .text(
            r#"
**Names here, bytes there.** A parallel filesystem splits the file server in two. **Metadata servers** keep the namespace: names, directories, permissions, and for each file its **layout**, the list of places its bytes are. **Storage servers** keep the bytes, each file cut into pieces spread over many of them. A client asks a metadata server once, gets the layout, and then reads and writes the storage servers directly and in parallel. Bandwidth grows with the number of storage servers; the metadata servers see only the questions about names.

**Lustre** is one of them: LUMI-P is four Lustre filesystems and LUMI-F a fifth. Its parts, in the words of the Operations Manual (chapter 1, "Understanding Lustre Architecture"):

- The **MGS**, management server, "stores configuration information for all the Lustre file systems in a cluster and provides this information to other Lustre components."
- An **MDS**, metadata server, "makes metadata stored in one or more MDTs available to Lustre clients"; an **MDT**, metadata target, "stores metadata (such as filenames, directories, permissions and file layout) on storage attached to an MDS". The manual's table gives "1-4 MDTs per MDS".
- An **OSS**, object storage server, "provides file I/O service and network request handling for one or more local OSTs", "Typically ... between two and eight OSTs"; on an **OST**, object storage target, "User file data is stored in one or more objects, each object on a separate OST".
- **Clients** run "Lustre client software, allowing them to mount the Lustre file system": a kernel filesystem like ext4, not a library. Your Python `open()` on `/scratch` is a Lustre call.
- **LNet** "provides the communication infrastructure that handles metadata and file I/O data", over TCP or over RDMA networks (*Networks and interconnects*, "RDMA: bypassing the kernel").

A target is a disk volume, usually a RAID 6 or declustered array from lesson 3; a server is the machine in front of it.
"#,
        )
        .text(
            r#"
**A file's layout.** The manual (section 1.3): "Information about where file data is located on the OST(s) is stored as an extended attribute called layout EA in an MDT object identified by the FID for the file." The MDT object "points to 1-to-N OST object(s)"; with more than one, "the file data is striped across the objects using RAID 0, and each object is stored on a different OST." And: "When a client wants to read from or write to a file, it first fetches the layout EA from the MDT object for the file. The client then uses this information to perform I/O on the file, directly interacting with the OSS nodes where the objects are stored."

You see a layout with `lfs getstripe`, and set one, for a new file or as a directory's default, with `lfs setstripe -c count -S size`. The manual's example (section 19.4.1; not run, there is no Lustre here):

```
$ lfs getstripe /mnt/lustre/foo
/mnt/lustre/foo
lmm_stripe_count:   1
lmm_stripe_size:    1048576
lmm_pattern:        1
lmm_layout_gen:     0
lmm_stripe_offset:  0
  obdidx   objid    objid      group
  2        835487   m0xcbf9f   0
```

One object, object 835487 on OST index 2 (the stray `m` is in the manual). The default count is 1: a file lives on one OST unless you ask for more. On LUMI, projects since May 2026 get a progressive layout instead (LUMI's Lustre page, read on 9 December 2026: "For projects starting from May 2026 onwards, default striping layout uses a Progressive File Layout (PFL)"): on LUMI-P "1 stripe up to 256 MB, 256M to 16G striped over 4 OSTs, 16G and larger striped over 8 OSTs", and "Projects created before May 2026 have no default striping applied". A file has OST objects only in the components its size has reached, so a small file there is glimpsed on one OST.

The default stripe size is where the manual contradicts itself and the source settles it. The manual says both: "The default stripe_size is 1 MB" in its setstripe section (19.3) and lfs reference (40.1), and "The default Lustre stripe size is 4MB" in its llapi_file_create reference (42.1). At tag 2.17.0 the MGS writes the filesystem's default as `ld_default_stripe_size = LOV_DESC_STRIPE_SIZE_DEFAULT` with `ld_default_stripe_count = 1` (`mgs_write_log_lov`), and `lustre_idl.h` defines `LOV_DESC_STRIPE_SIZE_DEFAULT (4 << LNET_MTU_BITS)`, with `LNET_MTU_BITS 20`: 4 MiB. So the built-in default in 2.17 is one stripe of 4 MiB, and the figures use it; but what counts is the default your site set on the directory, which `lfs getstripe -d` on the directory shows (the manual's example above has 1 MiB). Which byte lands on which OST is arithmetic, the subject of the next lesson; here what matters is how many servers each operation has to ask.
"#,
        )
        .figure(
            fig("pfs-layout"),
            "One Lustre file on one MDS and eight OSTs. Set its stripe count, its size, and whether its first 1 MiB is kept on the MDT (Data-on-MDT, below); stripes are 4 MiB, the source's default. Pick an operation, or press a stripe of the file to read it. The arrows go to every server the operation asks, with the number of requests each gets. The counts are the model's: an open is one request to the MDS, whose reply carries the layout; a read of one stripe is a lock request and a read to the server holding it (for data on the MDT, Lustre by default tries the lock with the open and can return a small file's data in the open reply, so in practice this can cost nothing more); a stat is a getattr to the MDS and a glimpse to every OST object of the file; `ls -l` is a stat for each of 10 000 such files, counted as operations (the MDS may receive its getattrs batched), with the readdir requests that fetch the names left out. Objects are placed from OST 0 (the model's choice; Lustre picks the starting OST itself). Caches are cold: no lock or attribute is held from before.",
        )
        .goal(
            "allost",
            "Make one `stat` that has to ask all eight OSTs.",
            fig("pfs-layout"),
            "op=stat&glimpses=8",
            "Set the stripe count to 8 and pick stat, at any size, with Data-on-MDT off. The MDS answers the getattr, but it does not hold the size: each OST holds the size of its own object, and the file's size is where the last byte of the furthest object falls. So the client sends a **glimpse** to each of the 8 OSTs. Even a 64 KiB file, whose bytes are all on OST 0, has 8 objects once it was created with count 8, and all 8 are asked.\n\nWith Data-on-MDT on, a file of 1 MiB or less has no OST object at all and its stat asks only the MDS; a larger one has instantiated its OST component, all 8 objects of it, and is glimpsed on all 8 again.",
        )
        .hint("Which layout gives a file an object on every OST?")
        .text(
            r#"
**Why a stat asks the OSTs.** The manual's chapter on Lazy Size on MDT (section 21.1) says it plainly: "The OSSs store the size and number of blocks used for each file. To obtain the correct file size, the client must contact each OST that the file is stored across, which means multiple RPCs to get the size and blocks for a file when a file is striped over multiple OSTs." Those size requests are **glimpses**: a lock request that only asks for the size (the manual's statahead tuning speaks of the "asynchronous glimpse lock (AGL)").

**LSoM**, Lazy Size on MDT (Lustre 2.12 on), keeps a copy of the size on the MDT, but "Lazy means there is no guarantee of the accuracy of the attributes stored on the MDS", and the manual names its users as "Lustre policy engines that scan the backend MDT storage" and `lfs getsom`, not a client's `stat`. A plain stat of an ordinary file still goes to the OSTs.

So a listing is many round trips. `ls -l` reads the directory, then stats every name: one getattr to the MDS and one glimpse per object. Lustre hides some of the waiting: "Many system commands, such as ls -l, du, and find, traverse a directory sequentially", so the client's **statahead** thread fetches attributes ahead of the program ("By default, statahead is enabled and statahead_max is 128 files"), and "will also prefetch the file size/block attributes from the OSTs". That overlaps the requests. In the 2.17 source it also packs up to 64 getattrs into one RPC when the MDS supports batched RPCs (`LL_SA_BATCH_DEF 64` in `llite_internal.h`, tunable as `statahead_batch_max`), but the glimpses stay one per OST object.
"#,
        )
        .choice(
            "glimpse",
            "Why does a `stat` of a Lustre file with stripe count 4 send requests to four OSTs, when the MDT holds the file's inode?",
            &[
                "Each OST holds its own object's size, and the file's size can only be put together from all of them",
                "The OSTs check the caller's permissions on their objects",
                "Lazy Size on MDT is switched off by default, so the MDT has no size",
                "The client needs the layout, and each OST holds a part of it",
            ],
            0,
            "The size lives with the data. A client writing to the end of an object changes that object's size on its OST, and the MDS is not told on every write; so the file's size, the end of the furthest byte over all objects, has to be asked of each object's OST.\n\nPermissions are on the MDT, with the name: the OSTs are not asked about them. LSoM is not switched off: the manual says \"LSoM is always enabled\", but its size is lazy, not guaranteed, and a normal `stat` does not trust it. And the layout is on the MDT, in the layout EA: the client gets it from the MDS before it knows which OSTs to ask at all.",
        )
        .number(
            "lsrpc",
            "A directory holds a million files, each created with stripe count 4 and no Data-on-MDT. Counting, as the model does, a getattr and the glimpses for each file as operations, and leaving out the readdir requests, how many operations does `ls -l` on it send?",
            u64_f(ls_million),
            "requests",
            &format!(
                "{}. Each file costs one getattr at the MDS and a glimpse to each of its 4 objects: 5 operations, times 1 000 000. The MDS gets a million getattrs (statahead may pack up to 64 into one RPC); the other four million are glimpses to the OSTs, spread over whichever hold the objects, one RPC each.\n\nThe tempting 1 000 000 counts only the MDS, as on a local filesystem, where an inode holds its size. With count 1 it would be {}, and with the files on the MDT through Data-on-MDT {}: the stripe count you set for throughput is paid again by every listing.",
                prose(ls_million),
                prose(ls_one),
                prose(ls_dom),
            ),
        )
        .with(fig("pfs-layout").set("count", 4).set("op", "list"))
        .hint("One getattr at the MDS, plus one glimpse per object, for each file.")
        .text(
            r#"
**Data on MDT.** Most files in most directories are small, and a small file striped on an OST costs an MDS request and an OST request for every stat and every open-and-read. Lustre 2.11 added **Data-on-MDT** (DoM, chapter 20): "The Lustre Data on MDT (DoM) feature improves small file IO by placing small files directly on the MDT". A DoM layout is a composite one: its first component is on the MDT, the next ones on OSTs. The manual's example:

```
client$ lfs setstripe -E 1M -L mdt -E -1 -S 4M -c -1 /mnt/lustre/domfile
```

reads: bytes 0 to 1 MiB on the MDT; from 1 MiB to the end (`-E -1`), 4 MiB stripes over every OST (`-c -1`). The MDT limits the first component with its `dom_stripesize`: "The default value of the parameter is 1MB". And "The OST components are not instantiated until a client writes or truncates the file beyond the size of the MDT component": a file of 1 MiB or less never has an OST object (unless it is opened for append: "When files are opened for append, they instantiate all uninitialized components", so a log file written with `O_APPEND` gets them), so its stat, its open and its read all go to the MDS alone. The price is the MDT's own space and bandwidth: it now serves data too, which is why the limit is small.
"#,
        )
        .goal(
            "ls20k",
            "Make `ls -l` of the 10 000 files cost fewer than 20 000 requests.",
            fig("pfs-layout").set("op", "list"),
            "op=list&under=20000",
            "Turn Data-on-MDT on and keep the file at 1 MiB or less: 10 000 getattrs and nothing else, since the files have no OST object to glimpse. It is the only way here. Without DoM every file has at least one OST object, so even count 1 costs 2 requests a file, 20 000 for the directory: not fewer than 20 000. With DoM and a file over 1 MiB, the OST component exists and is glimpsed on every one of its objects.\n\nThis is why a site that holds many small files gives directories a DoM default, and why the right layout depends on the size a file will have, which Lustre's composite layouts express by components.",
        )
        .hint("Which layout leaves a file with no OST object at all?")
        .text(
            r#"
**Locks: the price of one file seen by many machines.** A local filesystem promises that a `read` sees every `write` that returned before it. Lustre keeps that promise across machines with a lock manager (manual, section 1.1.1): "The Lustre distributed lock manager (LDLM) ensures that files are coherent between all clients and servers in the file system. The MDT LDLM manages locks on inode permissions and pathnames. Each OST has its own LDLM for locks on file stripes stored thereon". A client must hold a lock on a range of bytes of an object, an **extent**, before it caches them; that is the lock request before each read in the figure.

When another client asks for a conflicting lock, the OST asks the holder to give its lock back; the manual's timeout table (section 39.5) speaks of "an initial AST (lock cancellation request)", and "If the client replies to the AST, the server will give it a normal timeout ... to flush any dirty data and release the lock." Only then is the new lock granted. So a write by one node and a read by another of the same bytes costs a lock request, a callback, the writer's flush and cancel, and the grant, several round trips, where on one machine it was a page in shared memory. Clients that touch different objects, or ranges far apart, never meet: which is why the layout of a shared file and the alignment of what each process writes matter, the subject of the next lesson.
"#,
        )
        .text(
            r#"
**When the MDS is the wall.** Data scales with OSTs; every name still goes through the MDS. One MDT serves creates at some rate, and a job that makes a file per rank, or untars a dataset, can reach it. Lustre's **DNE**, distributed namespace, adds MDTs (manual, sections 13.9 and 13.10):

```
client$ lfs mkdir -i mdt_index /mount_point/remote_dir
client$ lfs mkdir -c mdt_count /mount_point/new_directory
```

The first puts a directory on another MDT: "This command will allocate the sub-directory remote_dir onto the MDT with index mdt_index", and what is created under it stays there. The second, a **striped directory** (Lustre 2.8 on), "enables files in a single large directory to be distributed across multiple MDTs", each name going to one of them by a hash of the name. Without either, "all files in a directory must be created on a single MDT". Since 2.15, the directories in the top three levels below the root are spread over the MDTs (round-robin while their free space differs by less than 5%, section 13.10.2). Deeper down, a new directory normally stays on its parent's MDT unless that MDT is fuller than the rest. To spread a job's directories yourself, use `lfs mkdir -c 1 -i -1` or a default `lfs setdirstripe -D -c 1 -i -1` on the parent. The rule to carry: **a directory's entries live on one MDT unless the directory is striped**. A thousand clients creating in one plain directory use one MDT, however many there are.
"#,
        )
        .figure(
            fig("pfs-md"),
            "Clients creating files, each with one create in flight at a time. The model's choices: an MDT completes 50 000 creates a second; a create takes 0.2 ms when nothing waits, so one client alone makes 5 000 a second. Pick one MDT or four, and where the files go: one shared plain directory (on MDT 0), a directory per client (placed over the MDTs as `lfs mkdir -i -1` would place them, round-robin while they are equally full), or one directory striped over all of them (each client's creates spread evenly). Each MDT completes the smaller of what its clients ask and its rate; what it cannot take waits (Little's law gives the queue). The curve is creates a second against the number of clients, the dot is now.",
        )
        .goal(
            "knee",
            "Find the client count where the next client adds nothing: the first point of the flat part of the curve.",
            fig("pfs-md"),
            "knee=1",
            &format!(
                "{knee1} clients with one MDT. Each client asks 5 000 creates a second, so {knee1} ask 50 000, all the MDT can do; the {}th only makes the queue longer and every create slower. Past the wall, the creates a second stay put and the time per create grows with the clients: at 20 clients, 10 wait at any moment and a create takes 0.4 ms.\n\nThe wall is the MDT's rate over one client's rate, 50 000 / 5 000. With four MDTs and a directory per client, spread with `lfs mkdir -i -1`, it is at {knee4}: each MDT gets every fourth client and fills at 10 of them. Left to the defaults, deep in a job's tree, those directories would all stay on their parent's MDT, and the wall would stay at {knee1}.",
                knee1 + 1,
            ),
        )
        .hint("Move the clients up one at a time and watch when the creates a second stop growing.")
        .multi(
            "raise",
            "Which changes raise the height of the flat part, the most creates a second the filesystem completes?",
            &[
                "Four MDTs, all clients still creating in one shared plain directory",
                "Four MDTs, a directory per client, made with `lfs mkdir -i -1`",
                "Four MDTs, one directory striped over the four",
                "Twice as many clients",
                "A faster network, so that a create takes 0.1 ms when nothing waits",
            ],
            &[1, 2],
            "A directory per client, placed over the MDTs as the figure places them (`lfs mkdir -i -1`; below the top three levels a new directory otherwise stays on its parent's MDT), and a striped directory: both spread the creates over the four MDTs, and the plateau goes from 50 000 to 200 000 creates a second.\n\nThe tempting one is the first: four MDTs bought, and nothing gained, because a plain directory's entries are all on one MDT, so every create still queues at MDT 0. More clients only lengthen that queue. A faster network moves the wall to fewer clients (each client asks 10 000 a second, so 5 reach one MDT's 50 000), but the MDT's rate, the height, is unchanged.",
        )
        .with(fig("pfs-md").set("clients", 64))
        .hint("Which of them put the creates on more than one MDT?")
        .text(
            r#"
**BeeGFS** makes the same split with different names (BeeGFS 8.4 documentation, "Architecture"): "The management service, which serves as registry and watchdog for clients and servers"; "metadata servers do the coordination of file placement and striping among the storage servers"; "storage servers are responsible for storing stripes of the actual contents of user files", on **storage targets**; and "The BeeGFS client is implemented as a Linux kernel module which provides a normal mount-point". Its metadata is spread by directory: "Metadata is distributed across the metadata nodes on a per directory basis. The content of a directory is always stored on one metadata node", and "A metadata node is chosen at random for each directory" (not round-robin, as in the figure). The same rule as Lustre's, then: one busy directory is one busy server.

Redundancy is by **buddy groups**: "a buddy group is a pair of two targets that internally manage data replication between each other", and "File contents and metadata are mirrored synchronously". A pair of copies, where lesson 3's codes would store less. Licensing matters if you try it at home: the licensing page says "Enterprise features are disabled unless the system has a valid enterprise or temporary license installed", "Additional enterprise functionality such as storage pools and quotas will be available", and from 8.4: "When no license is installed, up to five clients may mount the filesystem". The licence agreement still asks for a (free) community licence, which has a capacity limit (from 8.3: "A system must have an enterprise license, a temporary license, or a community license installed to comply with the BeeGFS License Agreement"); the five-client limit is only what the software enforces without one. Striping is set on a directory, for the files made in it later ("Stripe settings will be applied to new files, not to existing files"), with the `beegfs` tool of the `beegfs-tools` package; the documentation's example (not run):

```
$ beegfs entry set --num-targets=4 --chunk-size=4MiB /mnt/beegfs/
```

which it shows printing `Configuration Updates: Chunksize (4194304), DefaultNumTargets (4)`. BeeGFS calls a stripe a **chunk**.
"#,
        )
        .text(
            r#"
**Others, in a sentence each.** **IBM Storage Scale**, once GPFS, runs JUPITER's ExaFLASH tier; its metadata design is its own (IBM's documentation has topics on a "metanode" and a "file system manager", which could not be read from this server, so this lesson says no more). **CephFS** (Umbrella documentation): "file metadata is stored in a RADOS pool separate from file data and is served via a resizable cluster of Metadata Servers, or MDSes", and "Clients of the file system have direct access to RADOS for reading and writing file data blocks": the same split over the object store of lesson 6. **DAOS** (2.8 documentation) drops the kernel filesystem: "an open-source software-defined scale-out object store" that "stores data on both storage-class memory (SCM) and NVMe storage" and "operates End-to-End (E2E) in user space with full OS bypass", with files and directories as a layer on top (`libdfs`, and `dfuse` for ordinary programs).

**European machines**, from their operators, read on 9 December 2026. LUMI, in Kajaani: "The LUMI-P hardware partition provides 4 independent Lustre file systems", each of "20 PB with an aggregate bandwidth of 240 GB/s", "composed of 1 MDS (metadata server) and 32 Object Storage Targets (OSTs)", on hard disks; LUMI-F, "a Lustre file system with a storage capacity of 8 PB and an aggregate bandwidth of 1 740 GB/s", "composed of 2 MDSs (metadata servers) and 58 Object Storage Targets (OSTs)", on SSDs. JUPITER, in Jülich: ExaFLASH, "a 29 Petabyte Flash Module ... based on the IBM Storage Scale software", "around 20 Petabyte" usable, aiming at "more than 2 TB/s write and 3TB/s read", beside ExaSTORE, of spinning disks, with a "raw capacity of 308 Petabyte". Snellius, SURF's national machine in Amsterdam, documents its filesystems on a wiki page that needs a login from here, and BSC's MareNostrum 5 pages refused this server: neither is described here.
"#,
        )
        .number(
            "perost",
            "LUMI-P's filesystem gives 240 GB/s over 32 OSTs, 7.5 GB/s an OST. How many GB/s an OST does LUMI-F give, from its published figures?",
            lumi_f,
            "GB/s",
            &format!(
                "{} GB/s: 1 740 GB/s over 58 OSTs, four times LUMI-P's {}. SSDs behind each target instead of disks. The number matters for a file's layout: a file with stripe count 1 on LUMI-P can go no faster than one OST, 7.5 GB/s at best and shared with every other job on it, and a large file read at full speed needs many stripes.\n\nThe tempting 870 GB/s divides by LUMI-F's 2 MDSs: but the MDSs carry no file data at all. Both are averages from the operator's totals; LUMI does not publish a per-OST figure.",
                tidy(lumi_f, 1),
                tidy(lumi_p, 1),
            ),
        )
        .hint("Divide the filesystem's bandwidth by the targets that hold data.")
        .text(&format!(
            r#"
**Small files hurt more here.** On a laptop, opening a file is a system call into a local cache. On a parallel filesystem, it is a request to a server that every node of the machine shares, and if the file is on an OST, a second server's lock. The course's training set shows the cost: 1 TB as 10 million files of 100 KB, read in random order every epoch by a 64-rank job, against the same bytes as 1 000 shards of 1 GB (*Distributed training*, "Data loading as the usual bottleneck", seen from the client).

Count only an open and a close per file, two MDS requests (a reader that also stats each file adds a third and a glimpse): 10 million files are {} MDS operations an epoch. 1 000 shards are 2 000.

That is why LUMI counts files, not just bytes. Its quota table: home 20 GB and 100k files, project 50 GB and 100k, scratch 50 TB and 2 000k, flash 2 TB and 1 000k. And its reason: "For reasons related to performance, we are particularly attentive to the number of files present on the parallel file system. A lot of small files negatively impact all users by stressing the file system metadata servers." Its advice: "consider tools like HDF5 or SIONlib". For a training set the usual answer is shards: tar files of samples (WebDataset), or Parquet files whose row groups are read by range, so that a reader opens a file once and reads megabytes.
"#,
            prose(epoch_ops),
        ))
        .number(
            "epochmd",
            "An MDS completes 50 000 operations a second, all for this job. At an open and a close per file, how many seconds of the MDS does one epoch over the 10 million files take?",
            epoch_md,
            "s",
            &format!(
                "{} s. 10 000 000 files × 2 operations = 20 000 000, over 50 000 a second. The data, 1 TB over 32 OSTs at 7.5 GB/s each, needs about 4.2 s: the epoch is a hundred times longer than its bytes need, and every other user of the MDS waits behind it.\n\nThe tempting 200 s counts only the opens: the close is a request too, since Lustre must release the open on the MDS. And it is the best case; it assumes the MDS is yours.",
                tidy(epoch_md, 0)
            ),
        )
        .hint("Operations are files times two; time is operations over the rate.")
        .figure(
            fig("pfs-small"),
            "One epoch over 1 TB, as files of the size you set (1 000 000 000 000 / size of them), read by 64 ranks. The model's choices: each file is an open and a close at the MDS, plus a stat and a glimpse if you turn that on; files have stripe count 1 and are spread evenly over 32 OSTs; an OST moves 7.5 GB/s (LUMI-P's average) and handles 20 000 requests a second; each file needs a lock request and one read per 4 MiB (the manual's default largest RPC). The ranks keep the MDS and the OSTs busy at once, so the epoch takes at least as long as the busier of the MDS and the busiest OST. The client side is left out.",
        )
        .goal(
            "shard",
            "With the MDS at 50 000 operations a second and no stat, find the smallest file size at which the MDS is busy for less than 1% of the epoch.",
            fig("pfs-small"),
            "smallest_under=1&rate=50000&stat=0",
            &format!(
                "1 GB, 1 000 shards. The MDS needs 2 000 operations, {} s, against {} s for the busiest OST, which holds 32 of the shards: {}%. At 500 MB the MDS needs twice as long against about the same bytes on the busiest OST, {}%. At 100 KB the MDS needs {} s and the whole epoch is the MDS's.\n\nTurn the stat on and 1 GB gives {}%: no size on the slider reaches 1%. Per byte, every operation on a name costs, and the only lever with a large effect is fewer names.",
                tidy(small_1g.mds_s, 3),
                tidy(small_1g.ost_s, 2),
                tidy(small_1g.share() * 100.0, 2),
                tidy(small_500m.share() * 100.0, 1),
                tidy(small_100k.mds_s, 0),
                tidy(small_1g_stat.share() * 100.0, 1),
            ),
        )
        .hint("Slide the size up from 100 KB and watch the MDS's share of the epoch.")
        .text(
            r#"
Not run in this lesson: any Lustre, BeeGFS, Storage Scale or CephFS. The `lfs`, `lctl` and `beegfs` commands and their output are quoted from the Lustre Operations Manual and the BeeGFS 8.4 documentation. The lab builds a small BeeGFS on the three laptops, where you can time what this lesson modelled: `ls -l` and a read of many small files against a few large ones.
"#,
        )
        .text(
            "**What you can do now**

- Say why one file server limits a cluster, and what moving metadata and data apart buys.
- Name Lustre's MGS, MDS and MDT, OSS and OST, client and LNet, and BeeGFS's management, metadata and storage services, and say what each holds.
- Read a layout from `lfs getstripe`, and know the defaults: one stripe of 4 MiB in the 2.17 source (the manual says 1 MB in two places and 4 MB in one), unless your site set its own on the directory, as LUMI does with a progressive layout.
- Count the requests an open, a read, a stat and an `ls -l` send to which servers, and say why a stat asks every OST object (glimpses) and what LSoM and Data-on-MDT change.
- Predict the client count at which creates stop scaling, and say why more MDTs help only when directories are spread or striped.
- Price a training set's metadata in operations and seconds, and say why LUMI counts files.

Next: how a file is spread, and how to write it.",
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

/// A whole number for prose, its thousands apart by a plain space.
fn prose(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// A whole number for a drawing or a readout.
fn shown(value: u64) -> String {
    grouped(u128::from(value))
}

#[allow(clippy::cast_precision_loss)]
fn u64_f(value: u64) -> f64 {
    value as f64
}

// One file, one MDS, eight OSTs: pfs-layout.

const KIB: u64 = 1 << 10;
const MIB: u64 = 1 << 20;
/// The default stripe size at tag 2.17.0: `4 << LNET_MTU_BITS`.
const STRIPE: u64 = 4 * MIB;
/// The end of the MDT component: the default `dom_stripesize`, 1 MiB.
const DOM_END: u64 = MIB;
const OSTS: u32 = 8;
const SIZES: [u64; 6] = [64 * KIB, 512 * KIB, MIB, 4 * MIB, 16 * MIB, 64 * MIB];
/// The files `ls -l` lists.
const LIST_FILES: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Open,
    Read,
    Stat,
    List,
}

impl Op {
    const ALL: [Self; 4] = [Self::Open, Self::Read, Self::Stat, Self::List];

    fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Read => "read",
            Self::Stat => "stat",
            Self::List => "list",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Read => "read",
            Self::Stat => "stat",
            Self::List => "ls -l",
        }
    }
}

/// Where a piece of the file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Mdt,
    Ost(u32),
}

/// One stripe of the file: its bytes and where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    start: u64,
    len: u64,
    place: Place,
}

/// One Lustre file and the requests an operation on it sends.
#[derive(Clone, Debug)]
pub struct Layout {
    count: u32,
    size: usize,
    dom: bool,
    op: Op,
    piece: usize,
}

#[allow(clippy::cast_possible_truncation)]
impl Layout {
    pub fn new(spec: &FigureSpec) -> Self {
        let op = Op::ALL
            .into_iter()
            .find(|o| o.key() == spec.text("op", "open"))
            .unwrap_or(Op::Open);
        let size = stop(spec.number("size", 3.0), 0, 5) as usize;
        Self {
            count: stop(spec.number("count", 1.0), 1, OSTS),
            size,
            dom: spec.flag("dom"),
            op,
            piece: 0,
        }
    }

    fn file_size(&self) -> u64 {
        SIZES[self.size.min(SIZES.len() - 1)]
    }

    /// The file's stripes: with DoM, its first 1 MiB on the MDT, then 4 MiB
    /// stripes from OST 0 round the objects, numbered from the absolute
    /// offset, so that the OST component's first stripe is 1 to 4 MiB.
    fn pieces(&self) -> Vec<Piece> {
        let size = self.file_size();
        let mut out = Vec::new();
        let mut at = 0;
        if self.dom {
            let len = size.min(DOM_END);
            out.push(Piece {
                start: 0,
                len,
                place: Place::Mdt,
            });
            at = len;
        }
        while at < size {
            // lov_stripe_number(): the absolute file offset modulo the
            // stripe width, as in lov/lov_offset.c.
            let i = at / STRIPE;
            let end = ((i + 1) * STRIPE).min(size);
            out.push(Piece {
                start: at,
                len: end - at,
                place: Place::Ost(u32::try_from(i % u64::from(self.count)).unwrap_or(0)),
            });
            at = end;
        }
        out
    }

    /// The OSTs holding an object of the file. A plain layout has all its
    /// objects from creation; a DoM file's OST component is instantiated
    /// only once the file grows past the MDT component, all its objects at
    /// once.
    fn objects(&self) -> Vec<u32> {
        if !self.dom || self.file_size() > DOM_END {
            (0..self.count).collect()
        } else {
            Vec::new()
        }
    }

    /// Requests to the MDS (index 0) and to each OST (1 to 8).
    fn rpcs(&self) -> [u64; 9] {
        let mut r = [0; 9];
        let at = |p: Place| match p {
            Place::Mdt => 0,
            Place::Ost(i) => i as usize + 1,
        };
        match self.op {
            Op::Open => r[0] = 1,
            Op::Read => {
                let pieces = self.pieces();
                let p = pieces[self.piece.min(pieces.len() - 1)];
                r[at(p.place)] = 2;
            }
            Op::Stat => {
                r[0] = 1;
                for o in self.objects() {
                    r[o as usize + 1] = 1;
                }
            }
            Op::List => {
                r[0] = LIST_FILES;
                for o in self.objects() {
                    r[o as usize + 1] = LIST_FILES;
                }
            }
        }
        r
    }

    fn total(&self) -> u64 {
        self.rpcs().iter().sum()
    }

    fn glimpses(&self) -> usize {
        match self.op {
            Op::Stat | Op::List => self.objects().len(),
            _ => 0,
        }
    }

    fn command(&self) -> String {
        if self.dom {
            format!("lfs setstripe -E 1M -L mdt -E -1 -c {}", self.count)
        } else {
            format!("lfs setstripe -c {} -S 4M", self.count)
        }
    }

    fn what(&self) -> String {
        let r = self.rpcs();
        let osts = r[1..].iter().filter(|&&n| n > 0).count();
        match self.op {
            Op::Open => "open: 1 request to the MDS; its reply carries the layout".to_owned(),
            Op::Read => {
                let pieces = self.pieces();
                let p = pieces[self.piece.min(pieces.len() - 1)];
                let place = match p.place {
                    Place::Mdt => "the MDS".to_owned(),
                    Place::Ost(i) => format!("OST {i}"),
                };
                format!(
                    "read of {} at {}: a lock and a read on {place}",
                    bytes(u64_f(p.len)),
                    bytes(u64_f(p.start)),
                )
            }
            Op::Stat => format!(
                "stat: 1 getattr to the MDS and {}, {} in all",
                counted(osts, "glimpse", "glimpses"),
                self.total()
            ),
            Op::List => format!(
                "ls -l of {} such files: {} requests",
                shown(LIST_FILES),
                shown(self.total())
            ),
        }
    }
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
impl Figure for Layout {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    #[allow(clippy::cast_precision_loss)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "{}: a {} file",
                self.command(),
                bytes(u64_f(self.file_size()))
            ),
        );
        svg.rect((140.0, 26.0, 120.0, 24.0), 4.0, "lf-box");
        svg.text(
            (200.0, 42.0),
            "lf-mid lf-small",
            &format!("client: {}", self.op.name()),
        );
        let r = self.rpcs();
        let objects = self.objects();
        let y0 = 98.0;
        for (i, &n) in r.iter().enumerate() {
            let (x, w, name) = if i == 0 {
                (8.0, 60.0, "MDS".to_owned())
            } else {
                (76.0 + 39.5 * (i - 1) as f64, 35.5, format!("OST{}", i - 1))
            };
            let cx = x + w / 2.0;
            if n > 0 {
                svg.arrow((200.0, 50.0), (cx, y0 - 1.0), "lf-accent-line");
            }
            svg.rect(
                (x, y0, w, 40.0),
                3.0,
                if n > 0 { "lf-fill-accent" } else { "lf-box" },
            );
            svg.text((cx, y0 + 15.0), "lf-mid lf-tiny", &name);
            let label = if n == 0 {
                "–".to_owned()
            } else if n >= 1000 {
                format!("{}k", n / 1000)
            } else {
                format!("×{n}")
            };
            svg.text((cx, y0 + 32.0), "lf-mid lf-small lf-bold", &label);
            let holds = if i == 0 {
                Some(if self.dom { "inode+data" } else { "inode" })
            } else if objects.contains(&u32::try_from(i - 1).unwrap_or(0)) {
                Some("object")
            } else {
                None
            };
            if let Some(h) = holds {
                svg.text((cx, y0 + 52.0), "lf-mid lf-tiny lf-muted", h);
            }
        }
        let objs = if objects.is_empty() {
            "No OST object: the whole file is on the MDT".to_owned()
        } else if objects.len() == 1 {
            "One object, on OST 0".to_owned()
        } else {
            format!("Objects on OST 0 to {}", objects.len() - 1)
        };
        svg.text((8.0, 174.0), "lf-small", &objs);
        svg.text(
            (8.0, 194.0),
            "lf-small lf-muted",
            "The file in stripes (press one to read it)",
        );
        let pieces = self.pieces();
        let w = 384.0 / pieces.len() as f64;
        for (i, p) in pieces.iter().enumerate() {
            let x = 8.0 + w * i as f64;
            let label = match p.place {
                Place::Mdt => {
                    if w >= 30.0 {
                        "MDT".to_owned()
                    } else {
                        "M".to_owned()
                    }
                }
                Place::Ost(o) => o.to_string(),
            };
            let class = match (p.place, self.op == Op::Read && i == self.piece) {
                (Place::Mdt, true) => "lf-c3 lf-chosen",
                (Place::Mdt, false) => "lf-c3",
                (Place::Ost(_), true) => "lf-c1 lf-chosen",
                (Place::Ost(_), false) => "lf-c1",
            };
            let place = match p.place {
                Place::Mdt => "the MDT".to_owned(),
                Place::Ost(o) => format!("OST {o}"),
            };
            svg.hit(
                &format!("piece:{i}"),
                &format!("Read the stripe at {} on {place}", bytes(u64_f(p.start))),
                |s| {
                    s.rect((x + 0.5, 202.0, w - 1.0, 24.0), 2.0, class);
                    s.text((x + w / 2.0, 218.0), "lf-mid lf-small", &label);
                },
            );
        }
        svg.text((8.0, 240.0), "lf-tiny lf-muted", "0");
        svg.text(
            (392.0, 240.0),
            "lf-end lf-tiny lf-muted",
            &bytes(u64_f(self.file_size())),
        );
        svg.text((8.0, 262.0), "lf-small", &self.what());
        svg.text(
            (8.0, 282.0),
            "lf-small lf-muted",
            &format!(
                "{} to the MDS, {} to OSTs",
                counted(usize::try_from(r[0]).unwrap_or(0), "request", "requests"),
                shown(r[1..].iter().sum())
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "count",
                "Stripe count",
                (1.0, f64::from(OSTS), 1.0),
                f64::from(self.count),
                self.count.to_string(),
            ),
            slider(
                "size",
                "File size",
                (0.0, (SIZES.len() - 1) as f64, 1.0),
                self.size as f64,
                bytes(u64_f(self.file_size())),
            ),
            toggle("dom", "First 1 MiB on the MDT", self.dom),
            pick(
                "op",
                "Operation",
                &["open", "read", "stat", "ls -l"],
                Op::ALL.iter().position(|&o| o == self.op).unwrap_or(0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("count") {
            self.count = stop(v, 1, OSTS);
        }
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, (SIZES.len() - 1) as u32) as usize;
        }
        if action.pressed() == Some("dom") {
            self.dom = !self.dom;
        }
        if let Some(i) = action.picked("op") {
            self.op = Op::ALL[i.min(3)];
        }
        if let Some(i) = action.hit("piece:").and_then(|s| s.parse::<usize>().ok()) {
            self.op = Op::Read;
            self.piece = i;
        }
        self.piece = self.piece.min(self.pieces().len() - 1);
    }

    fn readout(&self) -> String {
        format!(
            "A {} file laid out by {} has {}; {}.",
            bytes(u64_f(self.file_size())),
            self.command(),
            match self.objects().len() {
                0 => "no OST object".to_owned(),
                n => counted(n, "OST object", "OST objects"),
            },
            self.what()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "op" => want == self.op.key(),
            "glimpses" => is(want, self.glimpses() as f64),
            "under" => want.parse::<u64>().is_ok_and(|limit| self.total() < limit),
            "count" => is(want, f64::from(self.count)),
            "dom" => flag(want, self.dom),
            _ => false,
        })
    }
}

// Creates against MDTs: pfs-md.

/// Creates an MDT completes a second: the model's choice.
const MDT_RATE: f64 = 50_000.0;
/// Creates one client asks a second, one in flight, 0.2 ms each.
const CLIENT_RATE: f64 = 5_000.0;
const MAX_CLIENTS: u32 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dirs {
    Shared,
    Each,
    Striped,
}

impl Dirs {
    const ALL: [Self; 3] = [Self::Shared, Self::Each, Self::Striped];

    fn key(self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Each => "each",
            Self::Striped => "striped",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Shared => "one shared directory",
            Self::Each => "a directory each",
            Self::Striped => "one striped directory",
        }
    }
}

/// Clients creating files on one MDT or four.
#[derive(Clone, Debug)]
pub struct Md {
    clients: u32,
    mdts: u32,
    dirs: Dirs,
}

impl Md {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            clients: stop(spec.number("clients", 4.0), 1, MAX_CLIENTS),
            mdts: if spec.number("mdts", 1.0) >= 4.0 {
                4
            } else {
                1
            },
            dirs: Dirs::ALL
                .into_iter()
                .find(|d| d.key() == spec.text("dirs", "shared"))
                .unwrap_or(Dirs::Shared),
        }
    }

    /// The clients each MDT serves, as shares of whole clients.
    fn loads(n: u32, mdts: u32, dirs: Dirs) -> Vec<f64> {
        let m = mdts as usize;
        match dirs {
            Dirs::Shared => {
                let mut l = vec![0.0; m];
                l[0] = f64::from(n);
                l
            }
            Dirs::Each => (0..mdts)
                .map(|j| {
                    f64::from(u32::try_from((0..n).filter(|i| i % mdts == j).count()).unwrap_or(0))
                })
                .collect(),
            Dirs::Striped => vec![f64::from(n) / f64::from(mdts); m],
        }
    }

    /// Creates a second each MDT completes.
    fn rates_of(n: u32, mdts: u32, dirs: Dirs, client_rate: f64) -> Vec<f64> {
        Self::loads(n, mdts, dirs)
            .iter()
            .map(|l| (l * client_rate).min(MDT_RATE))
            .collect()
    }

    fn rate_of(n: u32, mdts: u32, dirs: Dirs, client_rate: f64) -> f64 {
        Self::rates_of(n, mdts, dirs, client_rate).iter().sum()
    }

    /// The highest rate any number of clients reaches.
    fn plateau(mdts: u32, dirs: Dirs, client_rate: f64) -> f64 {
        (1..=MAX_CLIENTS)
            .map(|n| Self::rate_of(n, mdts, dirs, client_rate))
            .fold(0.0, f64::max)
    }

    /// Whether `n` clients is the first count where one more adds nothing.
    fn knee_at(n: u32, mdts: u32, dirs: Dirs) -> bool {
        let r = |n| Self::rate_of(n, mdts, dirs, CLIENT_RATE);
        (r(n + 1) - r(n)).abs() < 1e-6 && (n == 1 || r(n) - r(n - 1) > 1e-6)
    }

    fn knee_of(mdts: u32, dirs: Dirs) -> u32 {
        (1..MAX_CLIENTS)
            .find(|&n| Self::knee_at(n, mdts, dirs))
            .unwrap_or(MAX_CLIENTS)
    }

    fn rate(&self) -> f64 {
        Self::rate_of(self.clients, self.mdts, self.dirs, CLIENT_RATE)
    }

    /// Clients whose create is waiting at an MDT, beyond the 0.2 ms they
    /// would take with nothing waiting (Little's law, per MDT).
    fn waiting(&self) -> f64 {
        Self::loads(self.clients, self.mdts, self.dirs)
            .iter()
            .map(|l| (l - (l * CLIENT_RATE).min(MDT_RATE) / CLIENT_RATE).max(0.0))
            .sum()
    }

    /// Milliseconds a create takes, from Little's law over all clients.
    fn ms_per_create(&self) -> f64 {
        f64::from(self.clients) / self.rate() * 1000.0
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(x: f64) -> String {
    shown(x.round().max(0.0) as u64)
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
impl Figure for Md {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "{} creating in {}, {}",
                counted(self.clients as usize, "client", "clients"),
                self.dirs.name(),
                counted(self.mdts as usize, "MDT", "MDTs")
            ),
        );
        let loads = Self::loads(self.clients, self.mdts, self.dirs);
        let rates = Self::rates_of(self.clients, self.mdts, self.dirs, CLIENT_RATE);
        for (j, (l, r)) in loads.iter().zip(&rates).enumerate() {
            let y = 26.0 + 22.0 * j as f64;
            svg.text((8.0, y + 12.0), "lf-small", &format!("MDT{j}"));
            svg.rect((52.0, y + 2.0, 180.0, 13.0), 3.0, "lf-box");
            svg.rect(
                (52.0, y + 2.0, (180.0 * r / MDT_RATE).max(1.5), 13.0),
                3.0,
                if *r >= MDT_RATE - 1e-6 {
                    "lf-fill-warn"
                } else {
                    "lf-fill-good"
                },
            );
            svg.text(
                (392.0, y + 12.0),
                "lf-end lf-small",
                &format!("{} clients, {}/s", tidy(*l, 1), whole(*r)),
            );
        }
        // The curve of creates a second against clients.
        let (px, py, pw, ph) = (52.0, 128.0, 336.0, 100.0);
        let ymax = 4.0 * MDT_RATE;
        svg.line((px, py + ph), (px + pw, py + ph), "lf-line");
        svg.line((px, py), (px, py + ph), "lf-line");
        svg.text((px - 4.0, py + 4.0), "lf-end lf-tiny lf-muted", "200k");
        svg.text((px - 4.0, py + ph), "lf-end lf-tiny lf-muted", "0");
        svg.text((px, py + ph + 12.0), "lf-mid lf-tiny lf-muted", "1");
        svg.text((px + pw, py + ph + 12.0), "lf-mid lf-tiny lf-muted", "128");
        svg.text(
            (px + pw / 2.0, py + ph + 12.0),
            "lf-mid lf-tiny lf-muted",
            "clients",
        );
        let xy = |n: u32, r: f64| {
            (
                px + pw * f64::from(n - 1) / f64::from(MAX_CLIENTS - 1),
                py + ph - ph * r / ymax,
            )
        };
        let mut d = String::new();
        for n in 1..=MAX_CLIENTS {
            let (x, y) = xy(n, Self::rate_of(n, self.mdts, self.dirs, CLIENT_RATE));
            let _ = write!(d, "{}{x:.1} {y:.1} ", if n == 1 { "M" } else { "L" });
        }
        svg.path(&d, "lf-none lf-accent-line");
        let (cx, cy) = xy(self.clients, self.rate());
        svg.circle((cx, cy), 4.0, "lf-dot lf-chosen");
        svg.text(
            (px + 4.0, py + 10.0),
            "lf-tiny lf-muted",
            "creates a second",
        );
        svg.text(
            (8.0, 262.0),
            "lf-small",
            &format!(
                "{} creates a second; {} waiting; {} ms a create",
                whole(self.rate()),
                tidy(self.waiting(), 1),
                tidy(self.ms_per_create(), 2)
            ),
        );
        svg.text(
            (8.0, 282.0),
            "lf-small lf-muted",
            "An MDT: 50 000 creates/s. A client: one at a time, 0.2 ms",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "clients",
                "Clients",
                (1.0, f64::from(MAX_CLIENTS), 1.0),
                f64::from(self.clients),
                self.clients.to_string(),
            ),
            pick(
                "mdts",
                "MDTs",
                &["1 MDT", "4 MDTs"],
                usize::from(self.mdts == 4),
            ),
            pick(
                "dirs",
                "Files go to",
                &[
                    "one shared directory",
                    "a directory each",
                    "one striped directory",
                ],
                Dirs::ALL.iter().position(|&d| d == self.dirs).unwrap_or(0),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("clients") {
            self.clients = stop(v, 1, MAX_CLIENTS);
        }
        if let Some(i) = action.picked("mdts") {
            self.mdts = if i >= 1 { 4 } else { 1 };
        }
        if let Some(i) = action.picked("dirs") {
            self.dirs = Dirs::ALL[i.min(2)];
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} creating in {} on {} complete {} creates a second, with {} waiting and {} ms a create; the most this arrangement reaches is {} a second, from {} on.",
            counted(self.clients as usize, "client", "clients"),
            self.dirs.name(),
            counted(self.mdts as usize, "MDT", "MDTs"),
            whole(self.rate()),
            tidy(self.waiting(), 1),
            tidy(self.ms_per_create(), 2),
            whole(Self::plateau(self.mdts, self.dirs, CLIENT_RATE)),
            counted(
                Self::knee_of(self.mdts, self.dirs) as usize,
                "client",
                "clients"
            ),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "knee" => flag(want, Self::knee_at(self.clients, self.mdts, self.dirs)),
            "clients" => is(want, f64::from(self.clients)),
            "mdts" => is(want, f64::from(self.mdts)),
            "dirs" => want == self.dirs.key(),
            _ => false,
        })
    }
}

// A training set in files of one size: pfs-small.

/// The data set: 1 TB.
const TOTAL: u64 = 1_000_000_000_000;
const SMALL_SIZES: [u64; 13] = [
    100_000,
    200_000,
    500_000,
    1_000_000,
    2_000_000,
    5_000_000,
    10_000_000,
    20_000_000,
    50_000_000,
    100_000_000,
    200_000_000,
    500_000_000,
    1_000_000_000,
];
/// The MDS rate of the text: the model's choice.
const MDS_RATE: f64 = 50_000.0;
const DATA_OSTS: u64 = 32;
/// Bytes a second of one OST: LUMI-P's 240 GB/s over 32.
const OST_BW: f64 = 7.5e9;
/// Requests a second one OST handles: the model's choice.
const OST_RPC: f64 = 20_000.0;
/// The largest read RPC: the manual's default `max_pages_per_rpc`, 4 MiB.
const RPC_BYTES: u64 = 4 * MIB;

/// One epoch's numbers.
#[derive(Clone, Copy, Debug)]
struct Epoch {
    files: u64,
    md_ops: u64,
    mds_s: f64,
    ost_files: u64,
    ost_rpcs: u64,
    ost_s: f64,
    bytes_bound: bool,
}

impl Epoch {
    fn seconds(self) -> f64 {
        self.mds_s.max(self.ost_s)
    }

    /// The MDS's busy time as a share of the epoch.
    fn share(self) -> f64 {
        self.mds_s / self.seconds()
    }
}

/// A training set read once.
#[derive(Clone, Debug)]
pub struct Small {
    size: usize,
    rate: u32,
    stat: bool,
}

#[allow(clippy::cast_possible_truncation)]
impl Small {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            size: stop(spec.number("size", 0.0), 0, (SMALL_SIZES.len() - 1) as u32) as usize,
            rate: stop(spec.number("rate", 50_000.0) / 10_000.0, 1, 20) * 10_000,
            stat: spec.flag("stat"),
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn of(size: usize, rate: u32, stat: bool) -> Epoch {
        let s = SMALL_SIZES[size.min(SMALL_SIZES.len() - 1)];
        let files = TOTAL / s;
        let extra = u64::from(stat);
        let md_ops = files * (2 + extra);
        let mds_s = md_ops as f64 / f64::from(rate);
        let ost_files = files.div_ceil(DATA_OSTS);
        let per_file = 1 + s.div_ceil(RPC_BYTES) + extra;
        let ost_rpcs = ost_files * per_file;
        let by_bytes = (ost_files * s) as f64 / OST_BW;
        let by_rpcs = ost_rpcs as f64 / OST_RPC;
        Epoch {
            files,
            md_ops,
            mds_s,
            ost_files,
            ost_rpcs,
            ost_s: by_bytes.max(by_rpcs),
            bytes_bound: by_bytes >= by_rpcs,
        }
    }

    fn epoch(&self) -> Epoch {
        Self::of(self.size, self.rate, self.stat)
    }

    /// Whether this is the smallest size whose MDS share is under 1%.
    fn smallest_under(&self) -> bool {
        let under = |i| Self::of(i, self.rate, self.stat).share() < 0.01;
        under(self.size) && (self.size == 0 || !under(self.size - 1))
    }

    fn size_name(&self) -> String {
        size_word(SMALL_SIZES[self.size.min(SMALL_SIZES.len() - 1)])
    }
}

/// A decimal size as people say it: "100 KB", "1 GB".
fn size_word(b: u64) -> String {
    if b >= 1_000_000_000 {
        format!("{} GB", b / 1_000_000_000)
    } else if b >= 1_000_000 {
        format!("{} MB", b / 1_000_000)
    } else {
        format!("{} KB", b / 1000)
    }
}

/// Seconds as shown: a few figures.
fn secs(s: f64) -> String {
    if s >= 100.0 {
        tidy(s, 0)
    } else if s >= 1.0 {
        tidy(s, 2)
    } else {
        tidy(s, 3)
    }
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
impl Figure for Small {
    fn size(&self) -> (u32, u32) {
        (400, 262)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let e = self.epoch();
        svg.text(
            (8.0, 15.0),
            "lf-small lf-bold",
            &format!(
                "1 TB as {} files of {}, read by 64 ranks",
                shown(e.files),
                self.size_name()
            ),
        );
        let total = e.seconds();
        let rows = [
            ("MDS", e.mds_s, format!("{} operations", shown(e.md_ops))),
            (
                "Busiest OST",
                e.ost_s,
                format!(
                    "{} files, {} requests, {}-bound",
                    shown(e.ost_files),
                    shown(e.ost_rpcs),
                    if e.bytes_bound { "bytes" } else { "request" }
                ),
            ),
        ];
        for (i, (name, s, what)) in rows.iter().enumerate() {
            let y = 30.0 + 64.0 * i as f64;
            svg.text((8.0, y + 12.0), "lf-small lf-bold", name);
            svg.text(
                (392.0, y + 12.0),
                "lf-end lf-small",
                &format!("{} s", secs(*s)),
            );
            svg.rect((8.0, y + 18.0, 384.0, 14.0), 3.0, "lf-box");
            svg.rect(
                (8.0, y + 18.0, (384.0 * s / total).max(1.5), 14.0),
                3.0,
                if i == 0 { "lf-c3" } else { "lf-c1" },
            );
            svg.text((8.0, y + 48.0), "lf-small", what);
        }
        svg.text(
            (8.0, 178.0),
            "lf-small",
            &format!(
                "Epoch at least {} s; the MDS is busy {}% of it",
                secs(total),
                tidy(e.share() * 100.0, 2)
            ),
        );
        svg.text(
            (8.0, 198.0),
            "lf-small",
            &format!("Each rank opens {} files", shown(e.files.div_ceil(64))),
        );
        svg.text(
            (8.0, 226.0),
            "lf-small lf-muted",
            &format!(
                "MDS {}/s; {} a file",
                whole(f64::from(self.rate)),
                if self.stat {
                    "open, stat, close"
                } else {
                    "open, close"
                }
            ),
        );
        svg.text(
            (8.0, 244.0),
            "lf-small lf-muted",
            "32 OSTs, each 7.5 GB/s and 20 000 requests/s",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "size",
                "File size",
                (0.0, (SMALL_SIZES.len() - 1) as f64, 1.0),
                self.size as f64,
                self.size_name(),
            ),
            slider(
                "rate",
                "MDS operations a second",
                (10_000.0, 200_000.0, 10_000.0),
                f64::from(self.rate),
                whole(f64::from(self.rate)),
            ),
            toggle("stat", "A stat per file too", self.stat),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("size") {
            self.size = stop(v, 0, (SMALL_SIZES.len() - 1) as u32) as usize;
        }
        if let Some(v) = action.set("rate") {
            self.rate = stop(v / 10_000.0, 1, 20) * 10_000;
        }
        if action.pressed() == Some("stat") {
            self.stat = !self.stat;
        }
    }

    fn readout(&self) -> String {
        let e = self.epoch();
        format!(
            "1 TB as {} files of {} costs the MDS {} operations, {} s at {} a second, against {} s for the busiest OST, so the epoch takes at least {} s and the MDS is busy for {}% of it.",
            shown(e.files),
            self.size_name(),
            shown(e.md_ops),
            secs(e.mds_s),
            whole(f64::from(self.rate)),
            secs(e.ost_s),
            secs(e.seconds()),
            tidy(e.share() * 100.0, 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "smallest_under" => flag(want, self.smallest_under()),
            "rate" => is(want, f64::from(self.rate)),
            "stat" => flag(want, self.stat),
            "size" => is(want, self.size as f64),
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

    #[test]
    fn the_text_numbers() {
        assert!((gbit(100.0) - 12.5).abs() < 1e-12);
        assert!((seconds(840.0, 12.5) - 67.2).abs() < 1e-9);
        assert!((seconds(840.0, 240.0) - 3.5).abs() < 1e-9);
        assert!((seconds(15.6, 12.5) - 1.248).abs() < 1e-12);
        assert_eq!(list_rpcs(1_000_000, 4), 5_000_000);
        assert_eq!(list_rpcs(1_000_000, 1), 2_000_000);
        assert_eq!(list_rpcs(1_000_000, 0), 1_000_000);
        assert!((20_000_000.0 / MDS_RATE - 400.0).abs() < 1e-9);
        assert!((1740.0_f64 / 58.0 - 30.0).abs() < 1e-12);
        assert!((240.0_f64 / 32.0 - 7.5).abs() < 1e-12);
        assert_eq!(prose(5_000_000), "5 000 000");
        // The source's default stripe size: 4 << LNET_MTU_BITS, bits 20.
        assert_eq!(STRIPE, 4 << 20);
        // The data of the training set: 1 TB over 32 OSTs at 7.5 GB/s.
        assert!((1e12 / 32.0 / OST_BW - 4.1667).abs() < 1e-3);
    }

    #[test]
    fn pieces_follow_the_layout() {
        let mut f = Layout::new(&fig("pfs-layout"));
        assert_eq!(f.file_size(), 4 * MIB);
        assert_eq!(f.pieces().len(), 1);
        f.act(&set("size", 5.0));
        f.act(&set("count", 4.0));
        let p = f.pieces();
        assert_eq!(p.len(), 16);
        assert_eq!(p[5].place, Place::Ost(1));
        assert_eq!(p[5].start, 20 * MIB);
        f.act(&press("dom"));
        let p = f.pieces();
        assert_eq!(p.len(), 17);
        assert_eq!(p[0].place, Place::Mdt);
        assert_eq!(p[0].len, MIB);
        assert_eq!(p[1].start, MIB);
        assert_eq!(p[1].place, Place::Ost(0));
        assert_eq!(p[1].len, 3 * MIB);
        // Stripe numbers count from the absolute offset, as
        // lov_stripe_number() does: 4.5 MiB of a DoM file is stripe 1.
        let at = 4 * MIB + MIB / 2;
        let hold = p.iter().find(|q| q.start <= at && at < q.start + q.len);
        assert_eq!(hold.map(|q| q.place), Some(Place::Ost(1)));
        assert_eq!(p[2].start, 4 * MIB);
        assert_eq!(p[16].len, 4 * MIB);
        assert_eq!(p[16].place, Place::Ost(3));
        assert_eq!(f.objects(), vec![0, 1, 2, 3]);
        f.act(&set("size", 1.0));
        assert!(f.objects().is_empty());
        assert_eq!(f.pieces().len(), 1);
    }

    #[test]
    fn requests_per_operation() {
        let mut f = Layout::new(&fig("pfs-layout").set("count", 4));
        assert_eq!(f.total(), 1);
        f.act(&choose("op", 2));
        assert_eq!(f.rpcs(), [1, 1, 1, 1, 1, 0, 0, 0, 0]);
        f.act(&choose("op", 3));
        assert_eq!(f.total(), 50_000);
        f.act(&set("size", 5.0));
        f.act(&Action::Hit("piece:6".to_owned()));
        assert_eq!(f.op, Op::Read);
        assert_eq!(f.rpcs()[3], 2);
        assert_eq!(f.total(), 2);
        f.act(&set("size", 0.0));
        assert_eq!(f.piece, 0);
        assert_eq!(f.rpcs()[1], 2);
        f.act(&press("dom"));
        assert_eq!(f.rpcs()[0], 2);
    }

    #[test]
    fn allost_is_reached_and_only_by_eight_objects() {
        let mut f = Layout::new(&fig("pfs-layout"));
        assert!(!f.reached("op=stat&glimpses=8"));
        f.act(&set("count", 8.0));
        f.act(&choose("op", 2));
        assert!(f.reached("op=stat&glimpses=8"));
        // Every state that meets it: count 8, and an OST component.
        for count in 1..=OSTS {
            for (size, &file) in SIZES.iter().enumerate() {
                for dom in [false, true] {
                    let g = Layout {
                        count,
                        size,
                        dom,
                        op: Op::Stat,
                        piece: 0,
                    };
                    let meets = g.reached("op=stat&glimpses=8");
                    assert_eq!(
                        meets,
                        count == 8 && (!dom || file > DOM_END),
                        "{count} {size} {dom}"
                    );
                }
            }
        }
    }

    #[test]
    fn ls20k_needs_data_on_mdt() {
        let start = Layout::new(&fig("pfs-layout").set("op", "list"));
        assert!(!start.reached("op=list&under=20000"));
        for count in 1..=OSTS {
            for (size, &file) in SIZES.iter().enumerate() {
                for dom in [false, true] {
                    let g = Layout {
                        count,
                        size,
                        dom,
                        op: Op::List,
                        piece: 0,
                    };
                    assert_eq!(g.reached("op=list&under=20000"), dom && file <= DOM_END);
                }
            }
        }
        let mut f = start;
        f.act(&press("dom"));
        f.act(&set("size", 2.0));
        assert!(f.reached("op=list&under=20000"));
        assert_eq!(f.total(), 10_000);
    }

    #[test]
    fn layout_draws_what_it_counts() {
        let mut f = Layout::new(&fig("pfs-layout").set("count", 8).set("op", "stat"));
        let d = f.draw();
        assert!(d.contains("OST7") && d.contains("MDS"));
        assert!(d.contains("data-hit=\"piece:0\""));
        assert!(d.contains("8 glimpses"));
        assert!(f.readout().contains("8 OST objects"));
        f.act(&press("dom"));
        f.act(&set("size", 0.0));
        assert!(f.draw().contains("No OST object"));
        assert!(f.readout().contains("no OST object"));
    }

    #[test]
    fn md_walls() {
        assert_eq!(Md::knee_of(1, Dirs::Shared), 10);
        assert_eq!(Md::knee_of(1, Dirs::Each), 10);
        assert_eq!(Md::knee_of(4, Dirs::Shared), 10);
        assert_eq!(Md::knee_of(4, Dirs::Each), 40);
        assert_eq!(Md::knee_of(4, Dirs::Striped), 40);
        assert!((Md::plateau(1, Dirs::Shared, CLIENT_RATE) - 50_000.0).abs() < 1e-6);
        assert!((Md::plateau(4, Dirs::Shared, CLIENT_RATE) - 50_000.0).abs() < 1e-6);
        assert!((Md::plateau(4, Dirs::Each, CLIENT_RATE) - 200_000.0).abs() < 1e-6);
        assert!((Md::plateau(4, Dirs::Striped, CLIENT_RATE) - 200_000.0).abs() < 1e-6);
        // A faster client moves the wall, not the height.
        assert!((Md::plateau(1, Dirs::Shared, 10_000.0) - 50_000.0).abs() < 1e-6);
        assert!((Md::rate_of(5, 1, Dirs::Shared, 10_000.0) - 50_000.0).abs() < 1e-6);
        assert!(Md::rate_of(4, 1, Dirs::Shared, 10_000.0) < 50_000.0);
        // Twenty clients on one MDT: ten wait, 0.4 ms a create.
        let f = Md::new(&fig("pfs-md").set("clients", 20));
        assert!((f.waiting() - 10.0).abs() < 1e-9);
        assert!((f.ms_per_create() - 0.4).abs() < 1e-9);
        // 37 clients, a directory each, four MDTs: not yet at the wall.
        assert!(!Md::knee_at(37, 4, Dirs::Each));
    }

    #[test]
    fn knee_goal_is_reached() {
        let mut f = Md::new(&fig("pfs-md"));
        assert!(!f.reached("knee=1"));
        f.act(&set("clients", 10.0));
        assert!(f.reached("knee=1"));
        f.act(&set("clients", 11.0));
        assert!(!f.reached("knee=1"));
        f.act(&choose("mdts", 1));
        f.act(&choose("dirs", 1));
        f.act(&set("clients", 40.0));
        assert!(f.reached("knee=1"));
        let d = f.draw();
        assert!(d.contains("MDT3") && d.contains("200k"));
        assert!(f.readout().contains("200\u{202f}000"));
    }

    #[test]
    fn small_epochs() {
        let e = Small::of(0, 50_000, false);
        assert_eq!(e.files, 10_000_000);
        assert_eq!(e.md_ops, 20_000_000);
        assert!((e.mds_s - 400.0).abs() < 1e-9);
        assert!((e.share() - 1.0).abs() < 1e-12);
        let g = Small::of(SMALL_SIZES.len() - 1, 50_000, false);
        assert_eq!(g.files, 1000);
        assert_eq!(g.ost_files, 32);
        assert!((g.mds_s - 0.04).abs() < 1e-12);
        assert!((g.ost_s - 32e9 / 7.5e9).abs() < 1e-9);
        assert!(g.bytes_bound);
        assert!(g.share() < 0.01);
        let h = Small::of(SMALL_SIZES.len() - 2, 50_000, false);
        assert_eq!(h.ost_files, 63);
        assert!(h.share() > 0.01);
        let s = Small::of(SMALL_SIZES.len() - 1, 50_000, true);
        assert!(s.share() > 0.01);
        // With a stat per file no size reaches 1%.
        assert!((0..SMALL_SIZES.len()).all(|i| Small::of(i, 50_000, true).share() >= 0.01));
    }

    #[test]
    fn shard_goal_is_reached_only_at_1_gb() {
        let goal = "smallest_under=1&rate=50000&stat=0";
        let mut f = Small::new(&fig("pfs-small"));
        assert!(!f.reached(goal));
        for i in 0..SMALL_SIZES.len() {
            f.act(&set("size", i as f64));
            assert_eq!(f.reached(goal), i == SMALL_SIZES.len() - 1, "{i}");
        }
        assert!(
            f.draw().contains("1000 files of 1 GB")
                || f.draw().contains("1\u{202f}000 files of 1 GB")
        );
        assert!(f.readout().contains("0.94%"));
        f.act(&press("stat"));
        assert!(!f.reached(goal));
    }
}
