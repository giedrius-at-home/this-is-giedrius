//! GIVEN: the program. You do not write this file.
//!
//! ```text
//! mini-pfs bench ior [--clients 8] [--targets 8] [--stripe-kib 1024] [--count 4]
//!                    [--mirror | --ec K+M] [--block-mib 16] [--transfer-kib 1024]
//!                    [--offset 0] [--fpp]
//! mini-pfs bench mdtest [--clients 8] [--files 500] [--shared-dir]
//! mini-pfs measure scaling | creates | rebuild | patterns
//! ```
//!
//! `bench` runs your benchmark once on a fresh cluster with the defaults
//! of `cluster.rs`, except what the flags change, and prints its phases in
//! virtual seconds. `measure` runs the series of the build's measures and
//! prints each beside what the lessons' arithmetic predicts. Every number
//! is virtual: it depends on your design and the cluster's stated speeds,
//! not on the machine you run it on.

use std::process::ExitCode;

use mini_pfs::bench::{self, Ior, Mdtest, Phase};
use mini_pfs::cluster::{Cluster, ClusterConfig, Fault};
use mini_pfs::layout::LayoutSpec;
use mini_pfs::{Answer, Op};

const MIB: u64 = 1 << 20;

fn usage() -> ExitCode {
    eprintln!(
        "usage:\n  mini-pfs bench ior [--clients 8] [--targets 8] [--stripe-kib 1024] [--count 4] [--mirror | --ec K+M] [--block-mib 16] [--transfer-kib 1024] [--offset 0] [--fpp]\n  mini-pfs bench mdtest [--clients 8] [--files 500] [--shared-dir]\n  mini-pfs measure scaling | creates | rebuild | patterns"
    );
    ExitCode::from(2)
}

/// The value after a flag, if the flag is there.
fn value(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|a| a == flag)
        .and_then(|i| args.get(i + 1).cloned())
}

fn number(args: &[String], flag: &str, default: u64) -> Result<u64, String> {
    match value(args, flag) {
        None => Ok(default),
        Some(v) => v
            .parse()
            .map_err(|_| format!("{flag} takes a whole number, not {v:?}")),
    }
}

fn print(phases: &[Phase]) {
    for p in phases {
        if p.bytes > 0 {
            println!(
                "{:>7}: {:>6} ops, {:>10} bytes in {:.6} s: {:>8.1} MB/s",
                p.name,
                p.ops,
                p.bytes,
                p.seconds(),
                p.bandwidth() / 1e6
            );
        } else {
            println!(
                "{:>7}: {:>6} ops in {:.6} s: {:>8.0} ops/s",
                p.name,
                p.ops,
                p.seconds(),
                p.rate()
            );
        }
    }
}

fn cluster(targets: u64, clients: u64) -> Result<Cluster, String> {
    let to_u16 = |n: u64, what: &str| u16::try_from(n).map_err(|_| format!("too many {what}"));
    Ok(Cluster::new(ClusterConfig {
        targets: to_u16(targets, "targets")?,
        clients: to_u16(clients, "clients")?,
        ..ClusterConfig::default()
    }))
}

fn run_ior(args: &[String]) -> Result<(), String> {
    let clients = number(args, "--clients", 8)?;
    let targets = number(args, "--targets", 8)?;
    let stripe = number(args, "--stripe-kib", 1024)? * 1024;
    let count = u16::try_from(number(args, "--count", 4)?).map_err(|_| "--count is too large")?;
    let mut spec = LayoutSpec::striped(stripe, count);
    if args.iter().any(|a| a == "--mirror") {
        spec = LayoutSpec::mirrored(stripe, count);
    }
    if let Some(code) = value(args, "--ec") {
        let (k, m) = code
            .split_once('+')
            .and_then(|(k, m)| Some((k.parse().ok()?, m.parse().ok()?)))
            .ok_or("--ec takes K+M, as 4+2")?;
        spec = LayoutSpec::erasure(stripe, k, m);
    }
    let ior = Ior {
        clients: u16::try_from(clients).map_err(|_| "too many clients")?,
        file_per_process: args.iter().any(|a| a == "--fpp"),
        block: number(args, "--block-mib", 16)? * MIB,
        transfer: number(args, "--transfer-kib", 1024)? * 1024,
        offset: number(args, "--offset", 0)?,
        spec,
    };
    let mut c = cluster(targets, clients)?;
    let phases = bench::ior(&mut c, &ior).map_err(|e| format!("ior: {e}"))?;
    println!("ior: {ior:?}");
    print(&phases);
    Ok(())
}

fn run_mdtest(args: &[String]) -> Result<(), String> {
    let clients = number(args, "--clients", 8)?;
    let md = Mdtest {
        clients: u16::try_from(clients).map_err(|_| "too many clients")?,
        files: number(args, "--files", 500)?,
        shared_dir: args.iter().any(|a| a == "--shared-dir"),
    };
    let mut c = cluster(8, clients)?;
    let phases = bench::mdtest(&mut c, &md).map_err(|e| format!("mdtest: {e}"))?;
    println!("mdtest: {md:?}");
    print(&phases);
    Ok(())
}

/// Read bandwidth of one shared file against its stripe count, on 8
/// targets, 8 clients.
fn scaling() -> Result<(), String> {
    let config = ClusterConfig::default();
    let per_target = config.disk.bandwidth.min(config.net.server_link) as f64;
    let links = f64::from(config.clients.max(8)) * config.net.client_link as f64;
    println!(
        "8 targets, 8 clients, one shared file, 16 MiB a client in 4 MiB transfers, 1 MiB stripes"
    );
    println!("count   read MB/s   ceiling MB/s   write MB/s");
    for count in [1u16, 2, 4, 8] {
        let mut c = cluster(8, 8)?;
        let ior = Ior {
            clients: 8,
            file_per_process: false,
            block: 16 * MIB,
            transfer: 4 * MIB,
            offset: 0,
            spec: LayoutSpec::striped(MIB, count),
        };
        let phases = bench::ior(&mut c, &ior).map_err(|e| format!("ior: {e}"))?;
        let ceiling = (f64::from(count) * per_target).min(links);
        println!(
            "{count:>5}   {:>9.1}   {:>12.1}   {:>10.1}",
            phases[1].bandwidth() / 1e6,
            ceiling / 1e6,
            phases[0].bandwidth() / 1e6
        );
    }
    Ok(())
}

/// Creates a second against the number of clients, one metadata server.
fn creates() -> Result<(), String> {
    let config = ClusterConfig::default();
    let one = 1.0 / (2.0 * config.net.latency.as_secs_f64() + config.mds_op.as_secs_f64());
    let wall = 1.0 / config.mds_op.as_secs_f64();
    println!(
        "200 creates a client, a directory each; predicted: {one:.0} a client, at most {wall:.0}"
    );
    println!("clients   creates/s   stats/s   removes/s");
    for clients in [1u16, 2, 4, 8, 10, 12, 16, 32, 64] {
        let mut c = cluster(8, u64::from(clients))?;
        let md = Mdtest {
            clients,
            files: 200,
            shared_dir: false,
        };
        let phases = bench::mdtest(&mut c, &md).map_err(|e| format!("mdtest: {e}"))?;
        println!(
            "{clients:>7}   {:>9.0}   {:>7.0}   {:>9.0}",
            phases[0].rate(),
            phases[1].rate(),
            phases[2].rate()
        );
    }
    Ok(())
}

/// The network bytes and the time to rebuild a replaced target, under
/// mirroring and under 4 + 2.
fn rebuild() -> Result<(), String> {
    println!(
        "one 64 MiB file in 1 MiB stripes over 8 targets (mirror) or 6 (4 + 2); target 0 replaced by an empty one"
    );
    println!(
        "layout        on target 0   network bytes   network MiB   storage to client   seconds"
    );
    for (name, spec) in [
        ("mirror, 4x2", LayoutSpec::mirrored(MIB, 4)),
        ("4 + 2", LayoutSpec::erasure(MIB, 4, 2)),
    ] {
        let mut c = cluster(8, 1)?;
        let attr = match c.call(0, Op::Create("/f".to_owned(), spec)) {
            Ok(Answer::Attr(attr)) => attr,
            other => return Err(format!("create: {other:?}")),
        };
        let data = bench::pattern(0, 0, 64 * MIB);
        c.call(
            0,
            Op::Write {
                inode: attr.inode,
                offset: 0,
                data,
            },
        )
        .map_err(|e| format!("write: {e}"))?;
        c.call(0, Op::Close { inode: attr.inode })
            .map_err(|e| format!("close: {e}"))?;
        let before = c.stats().clone();
        let start = c.now();
        c.fault(Fault::Replace(0));
        c.run();
        let after = c.stats();
        let rebuilt = c
            .log()
            .iter()
            .rev()
            .find(|f| f.op == "rebuild")
            .ok_or("no rebuild ran")?;
        let report = match &rebuilt.result {
            Ok(Answer::Rebuilt(r)) => *r,
            other => return Err(format!("rebuild: {other:?}")),
        };
        let network = after.network_bytes() - before.network_bytes();
        println!(
            "{name:<12}  {:>11}   {:>13}   {:>11.2}   {:>17}   {:.4}",
            report.bytes,
            network,
            network as f64 / MIB as f64,
            after.storage_to_client - before.storage_to_client,
            (rebuilt.finished - start).as_secs_f64()
        );
    }
    Ok(())
}

/// A file each against one shared file, aligned and shifted by one byte.
fn patterns() -> Result<(), String> {
    println!(
        "8 clients, 8 targets, 16 MiB a client in 1 MiB transfers, 1 MiB stripes over 4 objects"
    );
    println!("pattern      offset   write MB/s   read MB/s");
    for fpp in [true, false] {
        for offset in [0u64, 1] {
            let mut c = cluster(8, 8)?;
            let ior = Ior {
                clients: 8,
                file_per_process: fpp,
                block: 16 * MIB,
                transfer: MIB,
                offset,
                spec: LayoutSpec::striped(MIB, 4),
            };
            let phases = bench::ior(&mut c, &ior).map_err(|e| format!("ior: {e}"))?;
            println!(
                "{:<11}  {offset:>6}   {:>10.1}   {:>9.1}",
                if fpp { "file each" } else { "shared" },
                phases[0].bandwidth() / 1e6,
                phases[1].bandwidth() / 1e6
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match (
        args.first().map(String::as_str),
        args.get(1).map(String::as_str),
    ) {
        (Some("bench"), Some("ior")) => run_ior(&args[2..]),
        (Some("bench"), Some("mdtest")) => run_mdtest(&args[2..]),
        (Some("measure"), Some("scaling")) => scaling(),
        (Some("measure"), Some("creates")) => creates(),
        (Some("measure"), Some("rebuild")) => rebuild(),
        (Some("measure"), Some("patterns")) => patterns(),
        _ => return usage(),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mini-pfs: {e}");
            ExitCode::FAILURE
        }
    }
}
