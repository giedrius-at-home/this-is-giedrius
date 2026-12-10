//! `halo RANKS [--update-first]`: the plate of the lesson on halo exchange,
//! 20 rows of 12 cells (top edge 100, other edges 0, inside 50), 100 steps:
//! once serial, then cut into strips of rows among RANKS ranks, threads
//! joined by TCP on 127.0.0.1. Each rank keeps its rows with one halo row
//! above and one below. Every step it exchanges its edge rows with its
//! neighbours and then updates; with `--update-first`, it updates and then
//! exchanges. The plates are compared cell by cell, to the bit.

use std::net::TcpStream;
use std::thread;

use parallel_lab::{checksum, number, pair, recv_f64s, send_f64s};

const ROWS: usize = 20;
const COLS: usize = 12;
const STEPS: usize = 100;

fn start_plate() -> Vec<f64> {
    let mut g = vec![50.0; ROWS * COLS];
    for i in 0..ROWS {
        for j in 0..COLS {
            if i == 0 {
                g[i * COLS + j] = 100.0;
            } else if i == ROWS - 1 || j == 0 || j == COLS - 1 {
                g[i * COLS + j] = 0.0;
            }
        }
    }
    g
}

/// One sweep of `rows` rows (the first and last are not updated).
fn sweep(old: &[f64], new: &mut [f64], rows: usize) {
    for i in 1..rows - 1 {
        for j in 1..COLS - 1 {
            new[i * COLS + j] = 0.25
                * (old[(i - 1) * COLS + j]
                    + old[(i + 1) * COLS + j]
                    + old[i * COLS + j - 1]
                    + old[i * COLS + j + 1]);
        }
    }
}

/// A rank's links: to and from the rank above, to and from the rank below.
struct Links {
    up: Option<TcpStream>,
    down: Option<TcpStream>,
}

/// Send my first and last rows, then receive my two halo rows.
fn exchange(u: &mut [f64], rows: usize, l: &mut Links) -> std::io::Result<()> {
    if let Some(s) = &mut l.up {
        send_f64s(s, &u[COLS..2 * COLS])?;
    }
    if let Some(s) = &mut l.down {
        send_f64s(s, &u[rows * COLS..(rows + 1) * COLS])?;
    }
    if let Some(s) = &mut l.up {
        recv_f64s(s, &mut u[..COLS])?;
    }
    if let Some(s) = &mut l.down {
        recv_f64s(s, &mut u[(rows + 1) * COLS..])?;
    }
    Ok(())
}

/// Rank r of `p`: owns `rows` inner rows from plate row `first`, runs the
/// steps, and returns its rows.
fn rank(
    first: usize,
    rows: usize,
    mut links: Links,
    update_first: bool,
) -> std::io::Result<Vec<f64>> {
    let start = start_plate();
    // My rows with a halo row on each side. A halo that is a fixed edge of
    // the plate holds that edge; a halo between ranks starts at 0.
    let mut old = vec![0.0; (rows + 2) * COLS];
    for k in 0..rows + 2 {
        let i = first + k - 1;
        let fixed = i == 0 || i == ROWS - 1;
        if (1..=rows).contains(&k) || fixed {
            old[k * COLS..(k + 1) * COLS].copy_from_slice(&start[i * COLS..(i + 1) * COLS]);
        }
    }
    let mut new = old.clone();
    for _ in 0..STEPS {
        if !update_first {
            exchange(&mut old, rows, &mut links)?;
        }
        sweep(&old, &mut new, rows + 2);
        std::mem::swap(&mut old, &mut new);
        if update_first {
            exchange(&mut old, rows, &mut links)?;
        }
    }
    Ok(old[COLS..(rows + 1) * COLS].to_vec())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let inner = ROWS - 2;
    let p = match number(args.get(1), "RANKS") {
        Ok(p) if (1..=inner).contains(&p) => p,
        Ok(_) => return usage(&format!("RANKS from 1 to {inner}, one row a rank at least")),
        Err(e) => return usage(&e),
    };
    let update_first = args.iter().any(|a| a == "--update-first");

    let mut serial = start_plate();
    let mut next = serial.clone();
    for _ in 0..STEPS {
        sweep(&serial, &mut next, ROWS);
        std::mem::swap(&mut serial, &mut next);
    }
    let centre = serial[10 * COLS + 6];
    println!(
        "serial: {STEPS} steps of a {ROWS} x {COLS} plate, checksum {}, centre cell (10, 6) = {centre}",
        checksum(&serial)
    );

    // The inner rows over p ranks: the first m get one more.
    let (q, m) = (inner / p, inner % p);
    let counts: Vec<usize> = (0..p).map(|r| q + usize::from(r < m)).collect();
    let mut links: Vec<Links> = (0..p)
        .map(|_| Links {
            up: None,
            down: None,
        })
        .collect();
    for r in 0..p - 1 {
        let (a, b) = pair().expect("cannot open a link");
        links[r].down = Some(a);
        links[r + 1].up = Some(b);
    }
    let strips = thread::scope(|s| {
        let mut first = 1;
        let handles: Vec<_> = links
            .into_iter()
            .zip(&counts)
            .map(|(l, &rows)| {
                let at = first;
                first += rows;
                s.spawn(move || rank(at, rows, l, update_first))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Result<Vec<_>, _>>()
    });
    let strips = strips.unwrap_or_else(|e| {
        eprintln!("a rank failed: {e}");
        std::process::exit(1);
    });

    let mut plate = start_plate();
    plate[COLS..(ROWS - 1) * COLS].copy_from_slice(&strips.concat());
    let rows: Vec<String> = counts.iter().map(|c| c.to_string()).collect();
    let order = if update_first {
        "update then exchange"
    } else {
        "exchange then update"
    };
    println!(
        "{p} ranks over TCP (rows {}), {order}: checksum {}",
        rows.join(" "),
        checksum(&plate)
    );
    let differ: Vec<usize> = (0..ROWS * COLS)
        .filter(|&c| plate[c].to_bits() != serial[c].to_bits())
        .collect();
    if differ.is_empty() {
        println!("{} of {} cells equal to the bit", ROWS * COLS, ROWS * COLS);
    } else {
        let worst = *differ
            .iter()
            .max_by(|&&x, &&y| {
                (plate[x] - serial[x])
                    .abs()
                    .total_cmp(&(plate[y] - serial[y]).abs())
            })
            .unwrap();
        println!(
            "{} cells differ, the most at ({}, {}): {:.4} against {:.4}",
            differ.len(),
            worst / COLS,
            worst % COLS,
            plate[worst],
            serial[worst]
        );
    }
}

fn usage(why: &str) {
    eprintln!("halo: {why}\nusage: halo RANKS [--update-first]");
    std::process::exit(2);
}
