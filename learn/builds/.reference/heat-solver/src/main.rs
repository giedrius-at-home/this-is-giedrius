//! The scaling study, and the launcher of ranks as processes.
//!
//! This file comes with the starter and needs no changes: it stands on
//! your library, and each command works once the milestones it uses pass.
//!
//! ```text
//! heat-study run    --mode MODE [--size N] [--p P] [--steps S]
//! heat-study strong [--size N,N..] [--p P,P..] [--modes M,M..] [--steps S] [--reps R]
//! heat-study weak   [--rows-per R] [--cols C] [--p P,P..] [--modes M,M..] [--steps S] [--reps R]
//! ```
//!
//! The modes: `serial` (milestone 1), `threads` (2), `ranks`, ranks as
//! threads joined by channels (5), and `tcp`, ranks as processes of this
//! same program joined by TCP on 127.0.0.1 (4, 5 and 6). `strong` and
//! `weak` write the CSV of milestone 7 to standard output and what they
//! are doing to standard error.
//!
//! Every result is checked against the serial solver's plate, to the
//! bit, before it is timed; a mode that gives other bits stops the study.

use std::env;
use std::hint::black_box;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::{self, Child, Command, Stdio};
use std::time::Instant;

use heat_solver::{
    Comm, Grid, Mode, Rank, Row, Sample, Scaling, TcpTransport, broadcast, csv, min, run,
    run_ranks, run_threads, time_reps, world,
};

/// The defaults are small, so that a first run takes seconds anywhere.
const SIZE: usize = 128;
const STEPS: usize = 50;
const REPS: usize = 3;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        usage("no command");
    };
    let options = Options::parse(rest);
    match command.as_str() {
        "run" => run_once(&options),
        "strong" => strong(&options),
        "weak" => weak(&options),
        "rank" => rank_process(&options),
        other => usage(&format!("no command {other:?}")),
    }
}

fn usage(why: &str) -> ! {
    eprintln!("heat-study: {why}");
    eprintln!(
        "usage: heat-study run --mode serial|threads|ranks|tcp [--size N] [--p P] [--steps S]"
    );
    eprintln!(
        "       heat-study strong [--size N,N..] [--p P,P..] [--modes M,M..] [--steps S] [--reps R]"
    );
    eprintln!(
        "       heat-study weak [--rows-per R] [--cols C] [--p P,P..] [--modes M,M..] [--steps S] [--reps R]"
    );
    process::exit(2);
}

/// `--name value` pairs, every value kept as text until it is asked for.
struct Options(Vec<(String, String)>);

impl Options {
    fn parse(args: &[String]) -> Options {
        let mut pairs = Vec::new();
        let mut it = args.iter();
        while let Some(name) = it.next() {
            let Some(name) = name.strip_prefix("--") else {
                usage(&format!("expected an option, found {name:?}"));
            };
            let Some(value) = it.next() else {
                usage(&format!("--{name} needs a value"));
            };
            pairs.push((name.to_owned(), value.clone()));
        }
        Options(pairs)
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .rev()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn list(&self, name: &str, default: &[usize]) -> Vec<usize> {
        match self.text(name) {
            None => default.to_vec(),
            Some(text) => text
                .split(',')
                .map(|v| {
                    v.trim()
                        .parse()
                        .unwrap_or_else(|_| usage(&format!("--{name}: {v:?} is not a number")))
                })
                .collect(),
        }
    }

    fn number(&self, name: &str, default: usize) -> usize {
        match self.list(name, &[default])[..] {
            [n] => n,
            _ => usage(&format!("--{name} takes one number")),
        }
    }

    fn modes(&self, default: &[&str]) -> Vec<String> {
        let modes: Vec<String> = match self.text("modes") {
            None => default.iter().map(|m| (*m).to_owned()).collect(),
            Some(text) => text.split(',').map(|m| m.trim().to_owned()).collect(),
        };
        for mode in &modes {
            if !["serial", "threads", "ranks", "tcp"].contains(&mode.as_str()) {
                usage(&format!("no mode {mode:?}"));
            }
        }
        modes
    }
}

/// One run of one mode, with its time and the check against the serial
/// solver.
fn run_once(options: &Options) {
    let mode = options
        .text("mode")
        .unwrap_or_else(|| usage("run needs --mode"));
    let size = options.number("size", SIZE);
    let p = options.number("p", 2);
    let steps = options.number("steps", STEPS);
    let plate = Grid::hot_top(size, size);
    let serial = run(&plate, steps);
    let times = measure(mode, &plate, p, steps, 1, &serial);
    let centre = serial.get(size / 2, size / 2);
    println!(
        "{mode}: {steps} steps of a {size} x {size} plate on {p}, {:.6} s, equal to the serial plate to the bit; centre cell ({}, {}) = {centre}",
        times[0],
        size / 2,
        size / 2
    );
}

/// The same plates on more workers.
fn strong(options: &Options) {
    let sizes = options.list("size", &[SIZE]);
    let ps = options.list("p", &[1, 2]);
    let modes = options.modes(&["threads", "ranks"]);
    let steps = options.number("steps", STEPS);
    let reps = options.number("reps", REPS);
    let mut rows = Vec::new();
    for &size in &sizes {
        let plate = Grid::hot_top(size, size);
        let serial = run(&plate, steps);
        let base = sample("serial", 1, &plate, steps, reps, &serial);
        let t1 = min(&base.times);
        rows.push(Row::new(Scaling::Strong, t1, &base));
        for mode in modes.iter().filter(|m| *m != "serial") {
            for &p in &ps {
                let s = sample(mode, p, &plate, steps, reps, &serial);
                rows.push(Row::new(Scaling::Strong, t1, &s));
            }
        }
    }
    print!("{}", csv(&rows));
}

/// The plate grown with the workers: `rows-per` inner rows each.
fn weak(options: &Options) {
    let per = options.number("rows-per", 64);
    let cols = options.number("cols", SIZE);
    let ps = options.list("p", &[1, 2]);
    let modes = options.modes(&["ranks"]);
    let steps = options.number("steps", STEPS);
    let reps = options.number("reps", REPS);
    let one = Grid::hot_top(per + 2, cols);
    let base = sample("serial", 1, &one, steps, reps, &run(&one, steps));
    let t1 = min(&base.times);
    let mut rows = vec![Row::new(Scaling::Weak, t1, &base)];
    for mode in modes.iter().filter(|m| *m != "serial") {
        for &p in &ps {
            let plate = Grid::hot_top(per * p + 2, cols);
            let serial = run(&plate, steps);
            let s = sample(mode, p, &plate, steps, reps, &serial);
            rows.push(Row::new(Scaling::Weak, t1, &s));
        }
    }
    print!("{}", csv(&rows));
}

fn sample(mode: &str, p: usize, plate: &Grid, steps: usize, reps: usize, serial: &Grid) -> Sample {
    eprintln!(
        "{mode} on {p}: {} x {} plate, {steps} steps, {reps} runs",
        plate.rows(),
        plate.cols()
    );
    Sample {
        mode: mode.to_owned(),
        p,
        rows: plate.rows(),
        cols: plate.cols(),
        steps,
        times: measure(mode, plate, p, steps, reps, serial),
    }
}

/// `reps` times of `mode`, after one run whose plate must equal `serial`.
fn measure(
    mode: &str,
    plate: &Grid,
    p: usize,
    steps: usize,
    reps: usize,
    serial: &Grid,
) -> Vec<f64> {
    if mode == "tcp" {
        return launch(plate, p, steps, reps);
    }
    let solve = || match mode {
        "serial" => run(plate, steps),
        "threads" => run_threads(plate, steps, p),
        "ranks" => run_ranks(world(p, Mode::Buffered), plate, steps)
            .unwrap_or_else(|e| fail(&format!("ranks on {p}: {e}"))),
        _ => usage(&format!("no mode {mode:?}")),
    };
    if !same_bits(&solve(), serial) {
        fail(&format!(
            "{mode} on {p} gives another plate than the serial solver"
        ));
    }
    time_reps(reps, || {
        black_box(solve());
    })
}

/// Whether two plates have the same shape and every cell the same bits.
/// Not `==`, which takes 0.0 and −0.0 as equal and a NaN as unequal to
/// itself.
fn same_bits(have: &Grid, want: &Grid) -> bool {
    (have.rows(), have.cols()) == (want.rows(), want.cols())
        && have
            .cells()
            .iter()
            .zip(want.cells())
            .all(|(h, w)| h.to_bits() == w.to_bits())
}

fn fail(why: &str) -> ! {
    eprintln!("heat-study: {why}");
    process::exit(1);
}

/// Starts `p` processes of this program, one a rank, tells each where
/// the others listen, and answers the times rank 0 reports.
fn launch(plate: &Grid, p: usize, steps: usize, reps: usize) -> Vec<f64> {
    let exe = env::current_exe().unwrap_or_else(|e| fail(&format!("this program's path: {e}")));
    let mut children: Vec<Child> = Vec::new();
    for r in 0..p {
        let child = Command::new(&exe)
            .args(["rank", "--rank", &r.to_string(), "--size", &p.to_string()])
            .args([
                "--rows",
                &plate.rows().to_string(),
                "--cols",
                &plate.cols().to_string(),
            ])
            .args(["--steps", &steps.to_string(), "--reps", &reps.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        match child {
            Ok(child) => children.push(child),
            Err(e) => stop(&mut children, &format!("starting rank {r}: {e}")),
        }
    }
    let mut readers = Vec::new();
    let mut addrs = Vec::new();
    for child in &mut children {
        let mut reader = BufReader::new(child.stdout.take().expect("a piped stdout"));
        let line = read_line(&mut reader);
        readers.push(reader);
        match line
            .strip_prefix("port ")
            .and_then(|a| a.parse::<SocketAddr>().ok())
        {
            Some(addr) => addrs.push(addr),
            None => stop(
                &mut children,
                &format!("a rank said {line:?}, not its port"),
            ),
        }
    }
    let list: Vec<String> = addrs.iter().map(SocketAddr::to_string).collect();
    for child in &mut children {
        let mut stdin = child.stdin.take().expect("a piped stdin");
        if writeln!(stdin, "{}", list.join(" ")).is_err() {
            stop(&mut children, "a rank did not take the addresses");
        }
    }
    let mut times = Vec::new();
    loop {
        let line = read_line(&mut readers[0]);
        if line.is_empty() {
            break;
        }
        if let Some(t) = line.strip_prefix("time ").and_then(|t| t.parse().ok()) {
            times.push(t);
        } else if line != "check ok" {
            stop(&mut children, &format!("rank 0 says {line:?}"));
        }
    }
    for (r, child) in children.iter_mut().enumerate() {
        match child.wait() {
            Ok(status) if status.success() => {}
            Ok(status) => fail(&format!("rank {r} ended with {status}")),
            Err(e) => fail(&format!("waiting for rank {r}: {e}")),
        }
    }
    if times.len() != reps {
        fail(&format!("rank 0 reported {} times of {reps}", times.len()));
    }
    times
}

fn read_line(reader: &mut impl BufRead) -> String {
    let mut line = String::new();
    // A rank that has ended gives an empty line, which the caller handles.
    let _ = reader.read_line(&mut line);
    line.trim_end().to_owned()
}

/// Ends the processes this program started, by their handles, and stops.
fn stop(children: &mut [Child], why: &str) -> ! {
    for child in children.iter_mut() {
        let _ = child.kill();
        let _ = child.wait();
    }
    fail(why)
}

/// One rank as a process: listen, learn the others' addresses, join,
/// then run the steps `reps` times. Rank 0 checks the first plate against
/// the serial solver and reports each time: from a broadcast that starts
/// the run to the gathered plate.
fn rank_process(options: &Options) {
    let rank = options.number("rank", 0);
    let size = options.number("size", 1);
    let plate = Grid::hot_top(options.number("rows", SIZE), options.number("cols", SIZE));
    let steps = options.number("steps", STEPS);
    let reps = options.number("reps", REPS);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| fail(&format!("bind: {e}")));
    let here = listener
        .local_addr()
        .unwrap_or_else(|e| fail(&format!("address: {e}")));
    println!("port {here}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        fail("no addresses on standard input");
    }
    let addrs: Vec<SocketAddr> = line
        .split_whitespace()
        .map(|a| {
            a.parse()
                .unwrap_or_else(|_| fail(&format!("not an address: {a:?}")))
        })
        .collect();
    if addrs.len() != size {
        fail(&format!("{} addresses for {size} ranks", addrs.len()));
    }
    let transport = TcpTransport::join(rank, listener, &addrs)
        .unwrap_or_else(|e| fail(&format!("rank {rank} joining: {e}")));
    let mut comm = Comm::new(transport);
    for rep in 0..reps {
        broadcast(&mut comm, 0, Vec::new()).unwrap_or_else(|e| fail(&format!("start: {e}")));
        let mut solver = Rank::new(comm, &plate);
        let start = Instant::now();
        for _ in 0..steps {
            solver
                .step()
                .unwrap_or_else(|e| fail(&format!("rank {rank}: {e}")));
        }
        let gathered = solver
            .gather()
            .unwrap_or_else(|e| fail(&format!("rank {rank} gathering: {e}")));
        let seconds = start.elapsed().as_secs_f64();
        comm = solver.into_comm();
        if let Some(grid) = gathered {
            if rep == 0 {
                if !same_bits(&grid, &run(&plate, steps)) {
                    fail("over TCP the plate differs from the serial solver's");
                }
                println!("check ok");
            }
            println!("time {seconds}");
            let _ = std::io::stdout().flush();
        }
    }
}
