//! The program, given: it writes the reference data and prints the
//! analysis of your kernels, on your library.
//!
//! ```text
//! cuda-kernels data      [--out data] [--saxpy 4194304] [--a 1.5] [--matmul 1024]
//!                        [--conv 1024,1024,2] [--seed 1]
//! cuda-kernels sectors   [--n 64]
//! cuda-kernels occupancy THREADS REGISTERS [SHARED_BYTES]
//! cuda-kernels reads     N TILE
//! ```
//!
//! `data` writes the three cases of milestone 7 into `--out`: SAXPY on
//! `--saxpy` elements, the product of two `--matmul` × `--matmul`
//! matrices, and the convolution of a width × height image with a filter
//! of the given radius. `sectors` runs SAXPY, both products and both
//! convolutions on the executor with traces on, n × n in size, and prints
//! for each array the warp-wide accesses and the 32-byte sectors they cost:
//! the profile's first key number, without a profiler. `occupancy` prints
//! the resident blocks and warps of an SM of compute capability 8.6 for a
//! kernel's block size, registers a thread and shared bytes a block: the
//! second, without a profiler (compare it with what
//! `cudaOccupancyMaxActiveBlocksPerMultiprocessor` prints in `cuda/`).
//! `reads` prints the global reads of the naive and the tiled product.

use std::path::PathBuf;
use std::process::ExitCode;

use cuda_kernels::{
    Access, Border, Buf, Conv2d, Conv2dTiled, Device, KernelError, Sm, Stats, conv_case, conv2d,
    conv2d_tiled, matmul_case, matmul_naive, matmul_tiled, naive_reads, occupancy, requests, saxpy,
    saxpy_case, tiled_reads, write_case,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("data") => data(&args[1..]),
        Some("sectors") => show_sectors(&args[1..]),
        Some("occupancy") => show_occupancy(&args[1..]),
        Some("reads") => reads(&args[1..]),
        _ => Err(
            "usage: cuda-kernels data|sectors|occupancy|reads [...]; see src/main.rs".to_owned(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The value after `name`, or `default`.
fn flag<'a>(args: &'a [String], name: &str, default: &'a str) -> &'a str {
    args.iter()
        .position(|a| a == name)
        .and_then(|at| args.get(at + 1))
        .map_or(default, String::as_str)
}

fn number<T: std::str::FromStr>(text: &str, what: &str) -> Result<T, String> {
    text.parse()
        .map_err(|_| format!("{what}: {text:?} is not a number"))
}

fn data(args: &[String]) -> Result<(), String> {
    let out = PathBuf::from(flag(args, "--out", "data"));
    let seed: u64 = number(flag(args, "--seed", "1"), "--seed")?;
    let n: usize = number(flag(args, "--saxpy", "4194304"), "--saxpy")?;
    let a: f32 = number(flag(args, "--a", "1.5"), "--a")?;
    let m: usize = number(flag(args, "--matmul", "1024"), "--matmul")?;
    let conv: Vec<usize> = flag(args, "--conv", "1024,1024,2")
        .split(',')
        .map(|p| number(p, "--conv"))
        .collect::<Result<_, _>>()?;
    let [width, height, radius] = conv[..] else {
        return Err("--conv takes width,height,radius".to_owned());
    };
    for case in [
        saxpy_case(n, a, seed),
        matmul_case(m, seed),
        conv_case(width, height, radius, seed),
    ] {
        write_case(&out, &case).map_err(|e| format!("{}: {e}", out.display()))?;
        let bytes: usize = case.arrays.iter().map(|a| 16 + 4 * a.values.len()).sum();
        let params: Vec<String> = case
            .params
            .iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect();
        println!(
            "{}/{}: {}; {} arrays, {bytes} bytes",
            out.display(),
            case.name,
            params.join(", "),
            case.arrays.len()
        );
    }
    Ok(())
}

fn show_sectors(args: &[String]) -> Result<(), String> {
    let n: usize = number(flag(args, "--n", "64"), "--n")?;
    let fail = |e: KernelError| format!("{e:?}");
    println!(
        "warp-wide accesses to global memory and the 32-byte sectors they touch, from the traces of your kernels"
    );
    println!("kernel                    array   access  requests   sectors  sectors a request");
    let row = |kernel: &str, stats: &Stats, names: &[(Buf, &str)]| {
        for &(buf, name) in names {
            for access in [Access::Load, Access::Store, Access::Atomic] {
                let r = requests(&stats.trace, buf, access);
                if r.requests > 0 {
                    println!(
                        "{kernel:<25} {name:<7} {:<7} {:>9} {:>9} {:>18.2}",
                        format!("{access:?}").to_lowercase(),
                        r.requests,
                        r.sectors,
                        r.per_request()
                    );
                }
            }
        }
    };

    let mut dev = Device::new();
    dev.set_trace(true);
    let case = saxpy_case(n * n, 1.5, 1);
    let (x, y) = (dev.upload(case.array("x")), dev.upload(case.array("y")));
    let stats = saxpy(&mut dev, n * n, 1.5, x, y, 256).map_err(fail)?;
    row(
        &format!("saxpy n = {}", n * n),
        &stats,
        &[(x, "x"), (y, "y")],
    );

    let case = matmul_case(n, 1);
    let a = dev.upload(case.array("a"));
    let b = dev.upload(case.array("b"));
    let c = dev.alloc(n * n);
    let stats = matmul_naive(&mut dev, n, a, b, c).map_err(fail)?;
    let names = [(a, "A"), (b, "B"), (c, "C")];
    row(&format!("matmul naive n = {n}"), &stats, &names);
    let naive = stats.counts(a).loads + stats.counts(b).loads;
    let stats = matmul_tiled(&mut dev, n, 16, a, b, c).map_err(fail)?;
    row(&format!("matmul tiled 16 n = {n}"), &stats, &names);
    let tiled = stats.counts(a).loads + stats.counts(b).loads;
    println!(
        "loads of A and B: naive {naive} (2n^3 = {}), tiled {tiled} (2n^2 ceil(n/16) = {})",
        naive_reads(n as u64),
        tiled_reads(n as u64, 16)
    );

    let case = conv_case(n, n, 2, 1);
    let input = dev.upload(case.array("input"));
    let filter = dev.upload(case.array("filter"));
    let output = dev.alloc(n * n);
    let conv = Conv2d {
        width: n,
        height: n,
        radius: 2,
        border: Border::Zero,
        input,
        filter,
        output,
    };
    let names = [(input, "input"), (filter, "filter"), (output, "output")];
    let stats = conv2d(&mut dev, conv).map_err(fail)?;
    row(&format!("conv2d r = 2, {n} x {n}"), &stats, &names);
    let tiled = Conv2dTiled {
        width: n,
        height: n,
        radius: 2,
        border: Border::Zero,
        tile: 16,
        input,
        filter,
        output,
    };
    let stats = conv2d_tiled(&mut dev, tiled).map_err(fail)?;
    row(&format!("conv2d tiled 16, {n} x {n}"), &stats, &names);
    Ok(())
}

fn show_occupancy(args: &[String]) -> Result<(), String> {
    let usage = "usage: cuda-kernels occupancy THREADS REGISTERS [SHARED_BYTES]";
    let threads: u32 = number(args.first().ok_or(usage)?, "THREADS")?;
    let registers: u32 = number(args.get(1).ok_or(usage)?, "REGISTERS")?;
    let shared: u32 = number(args.get(2).map_or("0", String::as_str), "SHARED_BYTES")?;
    if threads == 0 {
        return Err(usage.to_owned());
    }
    let sm = Sm::CC_8_6;
    let o = occupancy(&sm, threads, registers, shared);
    println!(
        "compute capability 8.6, {threads} threads, {registers} registers, {shared} shared bytes: {} blocks, {} warps, {:.1}%, bound by {:?}",
        o.blocks,
        o.warps,
        100.0 * o.ratio(&sm),
        o.bound
    );
    Ok(())
}

fn reads(args: &[String]) -> Result<(), String> {
    let usage = "usage: cuda-kernels reads N TILE";
    let n: u64 = number(args.first().ok_or(usage)?, "N")?;
    let t: u64 = number(args.get(1).ok_or(usage)?, "TILE")?;
    if t == 0 {
        return Err(usage.to_owned());
    }
    let (naive, tiled) = (naive_reads(n), tiled_reads(n, t));
    println!(
        "n = {n}, tile {t}: naive {naive} reads, tiled {tiled}, {:.2} times fewer, {} MiB instead of {} MiB of 4-byte reads",
        naive as f64 / tiled as f64,
        (tiled * 4) >> 20,
        (naive * 4) >> 20
    );
    Ok(())
}
