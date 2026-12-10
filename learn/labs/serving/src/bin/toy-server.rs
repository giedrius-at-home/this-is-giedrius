//! `toy-server [flags]`: a model server whose "model" is a sleep. A batch
//! of b requests takes t0 + t1 × b milliseconds, the cost model of the
//! lesson on batching. It listens on 127.0.0.1 and answers
//!
//! - `POST /generate`: queued, batched, "computed", then `200`; `429` with
//!   `Retry-After: 1` if the queue is full; `503` if the request waited
//!   longer than its deadline before reaching the model;
//! - `GET /metrics`: its counters, one a line.
//!
//! Flags (milliseconds unless said): `--t0 20 --t1 5`, `--max-batch 1`
//! (1: no batching), `--max-delay 0` (how long the batcher may hold the
//! first request waiting for more), `--queue 0` (the most requests that
//! may wait; 0: no bound), `--deadline 0` (0: none), `--stall-every 0
//! --stall 0` (every that many seconds of work, one batch takes this much
//! longer; after a second or more with nothing to do the clock starts again,
//! with the next stall half a period away, so a run of one period meets one),
//! `--port 0` (0: any free port), `--for 300` (seconds, then it stops).

use std::collections::VecDeque;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serving_lab::{SMALL_STACK, SOCKET_LIMIT, flag, read_request, respond, take_batch};

struct Config {
    t0: u64,
    t1: u64,
    max_batch: usize,
    max_delay: Duration,
    bound: usize,
    deadline: Option<Duration>,
    stall_every: u64,
    stall: u64,
}

/// The queue: requests waiting, each with its arrival time and the channel
/// its connection waits on for (status, body).
type Queue = Mutex<VecDeque<(Instant, Sender<(u16, String)>)>>;

#[derive(Default)]
struct Counters {
    served: AtomicU64,
    batches: AtomicU64,
    refused: AtomicU64,
    expired: AtomicU64,
}

struct Shared {
    config: Config,
    queue: Queue,
    ready: Condvar,
    count: Counters,
}

/// The batcher and the model, on one thread: wait for a first request,
/// hold it up to `max_delay` while the batch fills, take the batch, sleep.
fn model(sh: &Shared) {
    let c = &sh.config;
    let every = Duration::from_secs(c.stall_every);
    // When the next stall is due, and when the last batch ended.
    let mut due = Instant::now() + every / 2;
    let mut idle_since = Instant::now();
    loop {
        let mut q = sh.queue.lock().unwrap();
        while q.is_empty() {
            q = sh.ready.wait(q).unwrap();
        }
        let until = q[0].0 + c.max_delay;
        while q.len() < c.max_batch && Instant::now() < until {
            q = sh.ready.wait_timeout(q, until - Instant::now()).unwrap().0;
        }
        let (batch, expired) = take_batch(&mut q, c.max_batch, c.deadline, Instant::now());
        drop(q);
        for reply in expired {
            sh.count.expired.fetch_add(1, Relaxed);
            let _ = reply.send((503, "deadline passed before the model\n".into()));
        }
        if batch.is_empty() {
            continue;
        }
        let b = batch.len() as u64;
        let mut ms = c.t0 + c.t1 * b;
        // One stall a period at most, and none owed for time spent idle: after
        // an idle second the clock starts again, half a period from now.
        if c.stall_every > 0 {
            let now = Instant::now();
            if now - idle_since > Duration::from_secs(1) {
                due = now + every / 2;
            }
            if now >= due {
                due = now + every;
                ms += c.stall; // a hiccup: a slow batch, as after a GC or a preemption
            }
        }
        thread::sleep(Duration::from_millis(ms));
        idle_since = Instant::now();
        sh.count.batches.fetch_add(1, Relaxed);
        sh.count.served.fetch_add(b, Relaxed);
        for reply in batch {
            let _ = reply.send((200, format!("generated in a batch of {b}, {ms} ms\n")));
        }
    }
}

/// One connection: read the request, queue it (or refuse it), wait for the
/// answer and write it.
fn serve(sh: &Shared, mut conn: TcpStream) -> std::io::Result<()> {
    conn.set_read_timeout(Some(SOCKET_LIMIT))?;
    let req = read_request(&conn)?;
    if req.method == "GET" && req.path == "/metrics" {
        let n = &sh.count;
        let waiting = sh.queue.lock().unwrap().len();
        let text = format!(
            "toy_served {}\ntoy_batches {}\ntoy_refused {}\ntoy_expired {}\ntoy_waiting {waiting}\n",
            n.served.load(Relaxed),
            n.batches.load(Relaxed),
            n.refused.load(Relaxed),
            n.expired.load(Relaxed),
        );
        return respond(&mut conn, 200, &text);
    }
    if req.method != "POST" || req.path != "/generate" {
        return respond(&mut conn, 404, "POST /generate or GET /metrics\n");
    }
    let (tx, rx) = channel();
    {
        let mut q = sh.queue.lock().unwrap();
        if sh.config.bound > 0 && q.len() >= sh.config.bound {
            drop(q);
            sh.count.refused.fetch_add(1, Relaxed);
            return respond(&mut conn, 429, "queue full\n");
        }
        q.push_back((Instant::now(), tx));
    }
    sh.ready.notify_one();
    let (status, body) = rx.recv().unwrap_or((503, "the model stopped\n".into()));
    respond(&mut conn, status, &body)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ms = |name, default| flag(&args, name, default);
    let parsed = (|| {
        let config = Config {
            t0: ms("--t0", 20)?,
            t1: ms("--t1", 5)?,
            max_batch: flag(&args, "--max-batch", 1usize)?.max(1),
            max_delay: Duration::from_millis(ms("--max-delay", 0)?),
            bound: flag(&args, "--queue", 0usize)?,
            deadline: Some(ms("--deadline", 0)?)
                .filter(|&d| d > 0)
                .map(Duration::from_millis),
            stall_every: ms("--stall-every", 0)?,
            stall: ms("--stall", 0)?,
        };
        Ok::<_, String>((config, flag(&args, "--port", 0u16)?, ms("--for", 300)?))
    })();
    let (config, port, lifetime) = parsed.unwrap_or_else(|e| {
        eprintln!("toy-server: {e}");
        std::process::exit(2);
    });
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind 127.0.0.1");
    let addr = listener.local_addr().unwrap();
    let c = &config;
    println!(
        "toy-server on {addr}: a batch of b takes {} + {} × b ms; max batch {}, max delay {} ms, queue {}, deadline {}; stops after {lifetime} s",
        c.t0,
        c.t1,
        c.max_batch,
        c.max_delay.as_millis(),
        if c.bound == 0 {
            "unbounded".into()
        } else {
            c.bound.to_string()
        },
        c.deadline
            .map_or("none".into(), |d| format!("{} ms", d.as_millis())),
    );
    let sh = Arc::new(Shared {
        config,
        queue: Mutex::new(VecDeque::new()),
        ready: Condvar::new(),
        count: Counters::default(),
    });
    let m = Arc::clone(&sh);
    thread::spawn(move || model(&m));
    let a = Arc::clone(&sh);
    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let sh = Arc::clone(&a);
            let spawned = thread::Builder::new()
                .stack_size(SMALL_STACK)
                .spawn(move || serve(&sh, conn));
            if spawned.is_err() {
                eprintln!("toy-server: could not start a thread for a connection");
            }
        }
    });
    // Once a second, a line of what happened in it, if anything did.
    let mut last = [0; 4];
    for second in 1..=lifetime {
        thread::sleep(Duration::from_secs(1));
        let n = &sh.count;
        let now = [&n.served, &n.batches, &n.refused, &n.expired].map(|a| a.load(Relaxed));
        let waiting = sh.queue.lock().unwrap().len();
        if now != last || waiting > 0 {
            let d: Vec<u64> = now.iter().zip(last).map(|(a, b)| a - b).collect();
            let mean = if d[1] > 0 {
                d[0] as f64 / d[1] as f64
            } else {
                0.0
            };
            println!(
                "{second:4} s: {:3} served in {:3} batches (mean {mean:.1}), {:3} refused, {:3} expired, {waiting:3} waiting",
                d[0], d[1], d[2], d[3]
            );
            last = now;
        }
    }
    println!("toy-server: {lifetime} s are up, stopping");
}
