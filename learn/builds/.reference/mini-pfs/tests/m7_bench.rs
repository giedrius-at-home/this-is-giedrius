//! Milestone 7: the benchmark. `cargo test --test m7_bench`

mod common;

use common::MIB;
use mini_pfs::bench::{Ior, Mdtest, ior, mdtest, pattern};
use mini_pfs::{Cluster, Fault, FsError, LayoutSpec};

fn shared(clients: u16, count: u16, block: u64, transfer: u64, offset: u64) -> Ior {
    Ior {
        clients,
        file_per_process: false,
        block,
        transfer,
        offset,
        spec: LayoutSpec::striped(MIB, count),
    }
}

/// The phase's first start and last finish among the log's operations of
/// that name finished after `from` entries.
fn span(c: &Cluster, from: usize, name: &str) -> (mini_pfs::Time, mini_pfs::Time, usize) {
    let ops: Vec<_> = c.log()[from..].iter().filter(|f| f.op == name).collect();
    let start = ops.iter().map(|f| f.started).min().unwrap();
    let end = ops.iter().map(|f| f.finished).max().unwrap();
    (start, end, ops.len())
}

#[test]
fn ior_times_its_phases_from_the_operations() {
    let mut c = common::cluster(8, 4);
    let phases = ior(&mut c, &shared(4, 4, 2 * MIB, 512 * 1024, 0)).unwrap();
    let names: Vec<&str> = phases.iter().map(|p| p.name).collect();
    assert_eq!(names, ["write", "read"]);
    for p in &phases {
        let (start, end, n) = span(&c, 0, p.name);
        assert_eq!(
            (p.started, p.finished),
            (start, end),
            "{}: from its first operation to its last",
            p.name
        );
        assert_eq!(
            (p.ops, n as u64),
            (16, 16),
            "{}: 4 clients × 4 transfers",
            p.name
        );
        assert_eq!(p.bytes, 8 * MIB);
        assert!((p.bandwidth() - p.bytes as f64 / p.seconds()).abs() < 1e-6);
    }
    // The write phase is the writes, not the setup before it.
    let (create_start, _, _) = span(&c, 0, "create");
    assert!(phases[0].started > create_start);
}

#[test]
fn ior_writes_the_pattern_where_ior_puts_it() {
    let mut c = common::cluster(8, 2);
    ior(&mut c, &shared(2, 4, 3 * MIB, MIB, 7)).unwrap();
    // The shared file: client 1's segment starts at its block, shifted by 7.
    let f = common::open(&mut c, 0, "/ior/shared");
    assert_eq!(f.size, 6 * MIB + 7);
    let got = common::read(&mut c, 0, f.inode, 3 * MIB + 7, 100).unwrap();
    assert_eq!(got, pattern(1, 3 * MIB + 7, 100));
    let mut c = common::cluster(8, 3);
    let fpp = Ior {
        file_per_process: true,
        ..shared(3, 2, MIB, 256 * 1024, 0)
    };
    ior(&mut c, &fpp).unwrap();
    for client in 0..3u16 {
        let f = common::open(&mut c, 0, &format!("/ior/file.{client}"));
        assert_eq!(f.size, MIB);
        assert_eq!(
            common::read(&mut c, 0, f.inode, 0, MIB).unwrap(),
            pattern(client, 0, MIB)
        );
    }
    assert_eq!(
        pattern(0, 0, 4),
        pattern(0, 0, 8)[..4],
        "a byte depends on its offset, not the call"
    );
    assert_ne!(pattern(0, 0, 64), pattern(1, 0, 64));
    assert_ne!(pattern(0, 0, 64), pattern(0, 1, 64));
}

#[test]
fn ior_refuses_what_it_cannot_run() {
    let mut c = common::cluster(8, 2);
    for bad in [
        shared(0, 4, MIB, MIB, 0),
        shared(3, 4, MIB, MIB, 0),
        shared(2, 4, MIB, 0, 0),
        shared(2, 4, MIB, 3 * 1024, 0),
    ] {
        assert_eq!(ior(&mut c, &bad), Err(FsError::Invalid), "{bad:?}");
    }
    let md = Mdtest {
        clients: 3,
        files: 1,
        shared_dir: true,
    };
    assert_eq!(mdtest(&mut c, &md), Err(FsError::Invalid));
}

#[test]
fn read_bandwidth_grows_with_the_stripe_count() {
    let mut last = 0.0;
    for count in [1u16, 2, 4, 8] {
        let mut c = common::cluster(8, 8);
        let phases = ior(&mut c, &shared(8, count, 4 * MIB, 4 * MIB, 0)).unwrap();
        let read = phases[1].bandwidth();
        // No more than `count` disks of 500 MB/s.
        let ceiling = f64::from(count) * 500e6;
        assert!(
            read <= ceiling,
            "count {count}: {read:.0} B/s over the ceiling {ceiling:.0}"
        );
        assert!(
            read > last * 1.5,
            "count {count}: {read:.0} B/s, not much above {last:.0}"
        );
        last = read;
    }
}

#[test]
fn a_misaligned_transfer_touches_two_objects() {
    let writes = |offset| {
        let mut c = common::cluster(8, 4);
        ior(&mut c, &shared(4, 4, 4 * MIB, MIB, offset)).unwrap();
        c.stats().sent("write")
    };
    assert_eq!(writes(0), 16, "4 clients × 4 transfers of one stripe each");
    assert_eq!(
        writes(1),
        32,
        "shifted by a byte, each transfer straddles two stripes"
    );
}

#[test]
fn creates_climb_to_the_metadata_servers_limit() {
    let rate = |clients: u16| {
        let mut c = common::cluster(8, clients);
        let md = Mdtest {
            clients,
            files: 40,
            shared_dir: false,
        };
        let before = c.stats().mds_ops;
        let phases = mdtest(&mut c, &md).unwrap();
        let names: Vec<&str> = phases.iter().map(|p| p.name).collect();
        assert_eq!(names, ["create", "stat", "remove"]);
        for p in &phases {
            assert_eq!(p.ops, 40 * u64::from(clients));
            assert_eq!(p.bytes, 0);
        }
        // mkdir /mdtest, one mkdir a client, and then one request an operation.
        assert_eq!(
            c.stats().mds_ops - before,
            1 + u64::from(clients) + 3 * 40 * u64::from(clients)
        );
        phases[0].rate()
    };
    // One client waits a round trip and the server's 20 µs for each create:
    // 1 / 200 µs = 5 000 a second.
    let one = rate(1);
    assert!(
        (one - 5_000.0).abs() < 100.0,
        "one client: {one:.0} creates a second"
    );
    // Many clients queue at the one server: at most 1 / 20 µs = 50 000.
    let many = rate(32);
    assert!(
        many <= 50_000.0 && many > 45_000.0,
        "32 clients: {many:.0} creates a second"
    );
    let four = rate(4);
    assert!(four > 3.5 * one && four < many, "4 clients: {four:.0}");
}

#[test]
fn ior_checks_every_byte_it_reads() {
    let mut c = common::cluster(8, 1);
    // mkdir, create, 4 writes and the close: then target 1's disk swaps
    // its blocks in pairs, each with a CRC that still matches, so its
    // stripes read back as the wrong bytes and only IOR's check sees it.
    c.fault_after_ops(7, Fault::Misdirect(1));
    let result = ior(&mut c, &shared(1, 4, 4 * MIB, MIB, 0));
    let ops: Vec<&str> = c.log().iter().map(|f| f.op).collect();
    assert_eq!(
        ops[..7],
        [
            "mkdir", "create", "write", "write", "write", "write", "close"
        ]
    );
    assert!(ops.contains(&"read"), "the read phase ran");
    assert_eq!(result, Err(FsError::Corrupt), "a read of the wrong bytes");
}

#[test]
fn mdtest_in_one_shared_directory_makes_no_directory_each() {
    let mut c = common::cluster(8, 4);
    let md = Mdtest {
        clients: 4,
        files: 10,
        shared_dir: true,
    };
    mdtest(&mut c, &md).unwrap();
    // mkdir /mdtest, then one request an operation.
    assert_eq!(c.stats().mds_ops, 1 + 3 * 4 * 10);
}

#[test]
fn ior_shifts_a_file_each_by_its_offset() {
    let mut c = common::cluster(8, 2);
    let mut run = shared(2, 4, 2 * MIB, MIB, 1);
    run.file_per_process = true;
    ior(&mut c, &run).unwrap();
    for client in 0..2 {
        let attr = c
            .mds()
            .namespace()
            .stat(&format!("/ior/file.{client}"))
            .unwrap();
        assert_eq!(attr.size, 2 * MIB + 1, "file.{client}");
    }
}
