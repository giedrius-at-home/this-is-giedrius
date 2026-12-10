//! `stencil N SWEEPS THREADS`: SWEEPS Jacobi sweeps of an N × N plate,
//! first serial, then on THREADS threads in strips, each timed; then the
//! checksums, which must be equal to the bit.

use std::time::Instant;

use parallel_lab::{MAX_THREADS, checksum, number, solve};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let parsed = (|| {
        Ok::<_, String>((
            number(args.get(1), "N")?,
            number(args.get(2), "SWEEPS")?,
            number(args.get(3), "THREADS")?,
        ))
    })();
    let (n, sweeps, threads) = match parsed {
        Ok((n, s, t)) if (3..=4096).contains(&n) && (1..=MAX_THREADS).contains(&t) => (n, s, t),
        Ok(_) => {
            return usage(&format!(
                "N from 3 to 4096, THREADS from 1 to {MAX_THREADS}"
            ));
        }
        Err(e) => return usage(&e),
    };
    let kib = 2 * n * n * 8 / 1024;
    println!("plate {n} x {n} ({kib} KiB in two grids), {sweeps} sweeps");

    let start = Instant::now();
    let one = solve(n, sweeps, 0);
    let t_serial = start.elapsed().as_secs_f64() * 1e3;
    let start = Instant::now();
    let many = solve(n, sweeps, threads);
    let t_threads = start.elapsed().as_secs_f64() * 1e3;

    let (a, b) = (checksum(&one), checksum(&many));
    let name = if threads == 1 {
        "1 thread".to_string()
    } else {
        format!("{threads} threads")
    };
    println!("{:<11} {t_serial:9.2} ms  checksum {a}", "serial");
    println!("{name:<11} {t_threads:9.2} ms  checksum {b}");
    let differ = one
        .iter()
        .zip(&many)
        .filter(|(x, y)| x.to_bits() != y.to_bits())
        .count();
    if differ == 0 {
        println!("every cell equal to the bit");
    } else {
        println!("{differ} cells differ from the serial plate");
        std::process::exit(1);
    }
}

fn usage(why: &str) {
    eprintln!("stencil: {why}\nusage: stencil N SWEEPS THREADS");
    std::process::exit(2);
}
