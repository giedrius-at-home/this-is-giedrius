//! Lesson 5: queues, admission and backpressure.
//!
//! Its figures: one server of 10 requests a second under a burst the
//! reader places, with an unbounded queue, a bounded one, deadlines or
//! newest first, and its queue, throughput and goodput over two minutes;
//! twelve waiting generation requests admitted by a count or by tokens
//! against a cache budget; a token bucket against three patterns of
//! arrivals; and clients that retry at once, with back-off, with jitter
//! or within a retry budget, against a server that was down for a while.
//!
//! Sources, all read on 9 December 2026: RFC 6585, section 4 (429);
//! RFC 9110, sections 10.2.3 (Retry-After) and 15.6.4 (503); RFC 9113,
//! section 5.2 (HTTP/2 flow control); RFC 5681, section 3.1; gRPC's
//! status-code page and its guide "Deadlines"; gRFC A6 "gRPC Retry
//! Design" (retry throttling); Google's "Site Reliability Engineering",
//! the chapters "Handling Overload" and "Addressing Cascading Failures";
//! Bronson and others, "Metastable Failures in Distributed Systems",
//! HotOS 2021; vLLM v0.34.0, `vllm/config/scheduler.py`
//! (`max_num_queued_reqs`, `max_num_queued_tokens`, `policy`),
//! `vllm/engine/arg_utils.py` (their flags),
//! `vllm/entrypoints/serve/utils/api_utils.py` (`with_cancellation`),
//! `vllm/entrypoints/openai/chat_completion/api_router.py` and
//! `vllm/entrypoints/openai/completion/api_router.py`, and
//! `vllm/v1/engine/async_llm.py` (the abort on a disconnect); Hugging
//! Face Text Generation Inference 3.3.5, `docs/source/reference/launcher.md`,
//! `router/src/infer/mod.rs` and `router/src/server.rs`; NVIDIA Triton
//! Inference Server r26.11, `protobuf/model_config.proto` in the common
//! repository and `docs/user_guide/batcher.md`; the README of Netflix's
//! concurrency-limits and Envoy's page on its adaptive concurrency filter
//! (1.41.0-dev). Every rate and size in the figures is the model's.

use std::collections::VecDeque;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![queues()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "queue-overload" => Box::new(Overload::new(spec)),
        "queue-tokens" => Box::new(Tokens::new(spec)),
        "queue-bucket" => Box::new(BucketFig::new(spec)),
        "queue-retry" => Box::new(Retries::new(spec)),
        _ => return None,
    })
}

/// The server of `queues.rs` (the function `serve` of this file), built
/// with rustc 1.99.1 `-O` and run on the server.
const PROGRAM: &str = r#"const SERVICE: f64 = 0.1; // s a request: 10 a second
const DEADLINE: f64 = 5.0; // the client's timeout, s

#[derive(Clone, Copy, PartialEq)]
enum Policy { Unbounded, Bounded(usize), Deadline, Lifo }

struct Fate { arrive: f64, start: Option<f64>, leave: f64 }

/// One server; `arrive` sorted. A refused request leaves as it arrives,
/// a dropped one when it reaches the head of the queue too late.
fn serve(arrive: &[f64], policy: Policy) -> Vec<Fate> {
    let mut fate: Vec<Fate> = arrive.iter()
        .map(|&a| Fate { arrive: a, start: None, leave: f64::INFINITY })
        .collect();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut free = 0.0_f64; // when the server is next free
    let work = |queue: &mut VecDeque<usize>, free: &mut f64, until: f64,
                fate: &mut [Fate]| {
        while *free <= until {
            let next = if policy == Policy::Lifo { queue.pop_back() }
                       else { queue.pop_front() };
            let Some(i) = next else { break };
            if policy == Policy::Deadline
                && *free + SERVICE > fate[i].arrive + DEADLINE {
                fate[i].leave = *free; // past saving: no pass spent on it
                continue;
            }
            fate[i].start = Some(*free);
            *free += SERVICE;
            fate[i].leave = *free;
        }
    };
    for (i, &a) in arrive.iter().enumerate() {
        work(&mut queue, &mut free, a, &mut fate);
        if queue.is_empty() && free <= a {
            fate[i].start = Some(a); // the server is idle: serve it now
            free = a + SERVICE;
            fate[i].leave = free;
        } else if matches!(policy, Policy::Bounded(b) if queue.len() >= b) {
            fate[i].leave = a; // full: refused at once
        } else {
            queue.push_back(i);
        }
    }
    work(&mut queue, &mut free, f64::INFINITY, &mut fate);
    fate
}"#;

/// What `queues.rs` printed.
const RUN: &str = "1127 requests in 120 s (seed 42): 8 a second, 16 a second from 30 s to 50 s;
service 0.1 s (10 a second), timeout 5 s; rates over the 120 s
policy          served/s  good/s  refused  dropped  p99 (s)  most waiting  in time from
unbounded FIFO      9.39    6.31        0        0    10.89           111  +23.9 s
bounded at 40       8.80    8.80       71        0     4.09            40  +0.0 s
deadlines           8.88    8.88        0       62     4.99            80  +0.0 s
LIFO                9.39    8.53        0        0    68.49           111  +0.0 s";

/// The token bucket of `queues.rs`, and its part of `main`.
const BUCKET_PROGRAM: &str = r#"/// A token bucket: `rate` tokens a second, at most `burst` saved up.
struct Bucket { rate: f64, burst: f64, tokens: f64, last: f64 }

impl Bucket {
    fn new(rate: f64, burst: f64) -> Self {
        Self { rate, burst, tokens: burst, last: 0.0 } // it starts full
    }

    /// Whether a request at time `now` (seconds) is admitted.
    fn admit(&mut self, now: f64) -> bool {
        self.tokens = (self.tokens + (now - self.last) * self.rate).min(self.burst);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

fn bucket() {
    // 2 tokens a second, a burst of 5; a client sends 20 at once at t = 0,
    // then one every 0.1 s from t = 1 to t = 10.
    let mut b = Bucket::new(2.0, 5.0);
    let first = (0..20).filter(|_| b.admit(0.0)).count();
    let later = (10..=100).filter(|i| b.admit(*i as f64 / 10.0)).count();
    println!("burst of 20 at t = 0: {first} admitted");
    println!("91 requests from t = 1 s to t = 10 s: {later} admitted");
}"#;

const BUCKET_RUN: &str = "burst of 20 at t = 0: 5 admitted
91 requests from t = 1 s to t = 10 s: 20 admitted";

/// The toy server of `queues.rs`: a limit of 2 in the model, 429 beyond.
const SERVER_PROGRAM: &str = r#"let listener = TcpListener::bind("127.0.0.1:0").unwrap(); // any free port
let addr = listener.local_addr().unwrap();
let busy = Arc::new(AtomicUsize::new(0));
thread::spawn(move || {
    for conn in listener.incoming() {
        let mut conn = conn.unwrap();
        let busy = Arc::clone(&busy);
        thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(&conn).read_line(&mut line).unwrap();
            // Admission: at most 2 requests in the "model" at once.
            if busy.fetch_add(1, Ordering::SeqCst) >= 2 {
                busy.fetch_sub(1, Ordering::SeqCst);
                let _ = conn.write_all(b"HTTP/1.1 429 Too Many Requests\r\n\
                    Retry-After: 1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                return;
            }
            thread::sleep(Duration::from_millis(200)); // the model
            busy.fetch_sub(1, Ordering::SeqCst);
            let _ = conn.write_all(b"HTTP/1.1 200 OK\r\n\
                Content-Length: 3\r\nConnection: close\r\n\r\nok\n");
        });
    }
});
// ...then five clients, 10 ms apart, each POST once and print the
// status line and Retry-After of the reply."#;

const SERVER_RUN: &str = "client 2: HTTP/1.1 429 Too Many Requests, Retry-After: 1
client 3: HTTP/1.1 429 Too Many Requests, Retry-After: 1
client 4: HTTP/1.1 429 Too Many Requests, Retry-After: 1
client 0: HTTP/1.1 200 OK
client 1: HTTP/1.1 200 OK";

/// The channel of `queues.rs`: a tokeniser stage feeding an engine stage.
const CHANNEL_PROGRAM: &str = r#"let (tx, rx) = sync_channel::<u32>(4);
let start = Instant::now();
let engine = thread::spawn(move || {
    for _prompt in rx {
        thread::sleep(Duration::from_millis(50)); // the engine: 20 a second
    }
});
for prompt in 0..10 {
    let before = start.elapsed();
    tx.send(prompt).unwrap(); // blocks while 4 are waiting
    let blocked = start.elapsed() - before;
    println!("send {prompt}: at {:>4} ms, blocked {:>3} ms",
             before.as_millis(), blocked.as_millis());
}
drop(tx);
engine.join().unwrap();"#;

const CHANNEL_RUN: &str = "send 0: at    0 ms, blocked   0 ms
send 1: at    0 ms, blocked   0 ms
send 2: at    0 ms, blocked   0 ms
send 3: at    0 ms, blocked   0 ms
send 4: at    0 ms, blocked   0 ms
send 5: at    0 ms, blocked  50 ms
send 6: at   50 ms, blocked  50 ms
send 7: at  100 ms, blocked  50 ms
send 8: at  150 ms, blocked  50 ms
send 9: at  200 ms, blocked  50 ms";

/// The burst of the drain question: rates a second and its length in s.
const DRAIN: (f64, f64, f64, f64) = (16.0, 10.0, 8.0, 20.0);
/// The bucket question: rate, burst, a client's steady rate and seconds.
const ADMIT: (f64, f64, f64, u32) = (2.0, 10.0, 5.0, 60);
/// The retry question: layers, and attempts at each.
const LAYERS: (u32, u32) = (3, 3);

/// The requests a bucket of `rate` and `burst` admits from a client
/// sending `every` a second, evenly from t = 0, for `secs` seconds.
pub fn steady_admitted(rate: f64, burst: f64, every: f64, secs: u32) -> usize {
    let mut b = Bucket::new(rate, burst);
    let n = (every * f64::from(secs)).round() as u32;
    (0..n).filter(|i| b.admit(f64::from(*i) / every)).count()
}

#[allow(clippy::too_many_lines)]
fn queues() -> Lesson {
    let (burst, cap, base, len) = DRAIN;
    let backlog = (burst - cap) * len;
    let drain = backlog / (cap - base);
    let unbounded = Overload::new(&fig("queue-overload"));
    let uo = unbounded.outcome();
    let admitted = steady_admitted(ADMIT.0, ADMIT.1, ADMIT.2, ADMIT.3);
    let amplify = LAYERS.1.pow(LAYERS.0);
    let split = Tokens::new(&fig("queue-tokens").set("mix", "SSSSLLLL"));
    let (_, split_cu) = split.by_count();
    let (split_tn, split_tu) = split.by_tokens();
    let first_long = Tokens::new(&fig("queue-tokens").set("mix", "LLLLSSSS"));
    let budget_run = Retries::new(&fig("queue-retry").set("retry", "budget"));
    let best49 = Overload::new(
        &fig("queue-overload")
            .set("policy", "bounded")
            .set("bound", 49),
    )
    .outcome()
    .clone();
    let fifty = Overload::new(
        &fig("queue-overload")
            .set("policy", "bounded")
            .set("bound", 50),
    );
    let late50 = fifty.outcome().served - fifty.outcome().good;
    let sent = (ADMIT.2 * f64::from(ADMIT.3)).round() as usize;
    let stuck = Retries::new(&fig("queue-retry"));
    let stuck_offered = stuck.run().offered[100..].iter().sum::<f64>() / 20.0;
    Lesson::new("serving", "queues", "Queues, admission and backpressure", 25)
    .summary("Say what a server under more load than it can serve should do with the excess, bound a queue by length and by deadline, refuse early by requests, by estimated wait or by tokens, rate-limit a client with a token bucket, make a sender slow down, and keep retries from turning an overload into an outage.")
    .text(
        r#"
*Latency, throughput and the percentiles that matter* ended with Little's law and goodput; *Batching*, *The key-value cache* and *Quantisation* then made one server serve as many requests as it can. This lesson is about the moment that is not enough. At a quarter past nine on a Monday the help desk gets more questions a second than its GPUs can answer, for a minute or for an hour, and every question it cannot start must go somewhere.

*Backpressure* in the streaming course named the three places, for records: keep them, drop them, or slow the producer. For a service the same three have other names:

- **Queue** the request, and serve it later. Right for a burst shorter than the patience of the person waiting.
- **Refuse** it, at once and cheaply, so that the client can wait, go elsewhere or give up while that still helps.
- **Slow the sender**: make the stage before you wait, which works when the sender is a program you control and not a resident with a browser.

A stream processor may keep a record for an hour and still be right; a question kept for an hour is worth nothing, because its asker left after a few seconds. That difference decides almost everything below.
"#,
    )
    .text(&format!(
        r#"
**An unbounded queue is the wrong default.** It is also what you get without asking: Python's `asyncio.Queue()`, Rust's `mpsc::channel()`, a web framework that accepts every connection, and, by its own documentation, vLLM: its option `max_num_queued_reqs`, off by default, exists because, in the words of `vllm/config/scheduler.py` at v0.34.0, it "bounds vLLM's otherwise unbounded request queue".

Feed a queue faster than it drains and four things happen together. Its length grows by the difference, λ − μ a second. The wait grows with it: by Little's law, a request that finds n waiting at a server finishing μ a second waits about n ÷ μ. Memory follows the length. And from the moment the wait passes the client's timeout, every answer the server produces is for someone who has already gone: the server works at full speed, its **throughput** at the maximum, and its **goodput**, the answers that came in time, falls to zero. When the burst ends, the queue does not empty at once: it drains at only the spare capacity, μ − λ, and for all that time new arrivals wait behind the old ones.

Take the model this lesson uses: a server that finishes {} requests a second (0.1 s each), {} a second arriving normally, a burst of {} a second for {} s, and clients that give up after 5 s. The rates are the model's choices.
"#,
        tidy(cap, 0),
        tidy(base, 0),
        tidy(burst, 0),
        tidy(len, 0),
    ))
    .number(
        "drain",
        "In that model, how many seconds after the burst ends does the queue, on average, take to empty?",
        drain,
        "s",
        &format!(
            "During the burst the queue grows by {} − {} = {} a second, so after {} s it holds {} requests. Afterwards {} a second arrive and {} leave, so it shrinks by {} a second: {} ÷ {} = {} s.

The wait falls the same way. At the burst's end a new request finds {} ahead, {} s of work; it falls by {} ÷ {} = 0.2 s every second, so requests arriving in the first {} s after the burst still wait past their 5 s, though nothing is wrong any more. The tempting answer, {} ÷ {} = {} s, divides by the server's whole capacity; only the spare part drains a backlog. In the seeded run below, the burst's random arrivals left {} waiting rather than 120, and the queue was empty {} s after it.",
            tidy(burst, 0),
            tidy(cap, 0),
            tidy(burst - cap, 0),
            tidy(len, 0),
            tidy(backlog, 0),
            tidy(base, 0),
            tidy(cap, 0),
            tidy(cap - base, 0),
            tidy(backlog, 0),
            tidy(cap - base, 0),
            tidy(drain, 0),
            tidy(backlog, 0),
            tidy(backlog / cap, 0),
            tidy(cap - base, 0),
            tidy(cap, 0),
            tidy((backlog / cap - 5.0) / 0.2, 0),
            tidy(backlog, 0),
            tidy(cap, 0),
            tidy(backlog / cap, 0),
            count(uo.peak),
            tidy(uo.drained.unwrap_or(0.0), 0),
        ),
    )
    .hint("Only the difference between arrivals and service fills the queue, and only the spare capacity empties it.")
    .text(&format!(
        r#"
**Four policies, simulated.** One server, the model's arrivals drawn from a seed, and four ways of treating a request it cannot start: an unbounded first-in-first-out queue; a queue **bounded** at 40, which refuses a request when 40 are waiting; a queue with **deadlines**, which drops a request unserved when it reaches the head too late to finish in 5 s; and **LIFO**, last in first out, which serves the newest request first. A request is good if it is answered within 5 s of arriving:

```rust
{PROGRAM}
```

Built with `rustc -O` (1.99.1) and run on the server. The numbers come from the seed, not the clock, so another machine prints the same:

```
{RUN}
```

The unbounded queue served the most and the fewest in time: about a third of its work went to clients who had gone, its p99 was 10.9 s, twice the timeout, and it served everyone in time again only 24 s after the burst ended. Bounding the queue at 40 refused 71 requests (6%) and lost nothing else: every request it served was in time, and the p99 fell to 4.1 s. Deadlines did slightly better, because they keep a request as long as it can still be saved and drop it only when it cannot: 62 dropped, none refused. LIFO served as many as the unbounded queue, and most of them in time, because under overload the newest request is the one whose client is still waiting; its p99 of 68 s is the price, paid by the old requests it served long after their clients had gone, when the burst was over.
"#
    ))
    .figure(
        fig("queue-overload"),
        "The server of the program: 10 requests a second, 0.1 s each; 8 arrive a second at random, and 16 a second during the burst you place (shaded); a client waits 5 s. Above, the requests waiting, with the length that is 5 s of wait at this server; below, each second's arrivals, requests served, and requests served in time. The seed is the program's, so the default is its first row. A model: the rates are its choices.",
    )
    .goal(
        "recover",
        "Find a policy under which every request is served in time again within ten seconds of the burst's end.",
        fig("queue-overload"),
        "recover10=1",
        &format!(
            "In this run Bounded, Deadline and LIFO all do it, from the moment the burst ends; with other arrivals Bounded and Deadline still do, while LIFO often needs longer, because a new request can still be buried under later ones while the old backlog sits beneath it. The unbounded queue takes {} s: it ends the burst with about {} waiting, more than 5 s of work, and drains them at 2 a second while new requests queue behind.

The three work for different reasons. A bound keeps the wait under the timeout by refusing; a deadline keeps it there by dropping what can no longer be saved; LIFO does not shorten the wait of the old requests at all, it only stops them standing in front of the new ones. Watch the lower chart under the unbounded queue: during and after the burst the server runs flat out at 10 a second while the requests served in time fall to nothing. That gap is the work done for nobody.",
            tidy(uo.recovery.unwrap_or(0.0), 0),
            count(uo.queue[50]),
        ),
    )
    .hint("The unbounded queue's trouble is the requests that stand in front of new ones after their clients have left. Which policies get rid of them, or step round them?")
    .text(
        r#"
**Bound the queue by length and by time.** A bound on length is a bound on waiting. With one server finishing μ a second, a request that finds n waiting and one being served is answered within (n + 2) ÷ μ: what remains of the one in service, the n ahead, and its own pass. Little's law turned round gives the bound for a latency objective T: no admitted request may find more than T × μ − 2 waiting. For a batching engine, put its rate of finishing requests for μ.

A length bound assumes the service time. A **deadline** does not: the request carries the time by which its answer is worthless, and every stage checks it before spending work. The client's own timeout is that time, and it should travel with the request. gRPC's guide "Deadlines" says that "by default, gRPC does not set a deadline", that clients should "always explicitly set a realistic deadline", and that "automatically propagating the deadline from an incoming RPC to an outgoing one is supported by some gRPC implementations", by default in Java and Go and explicitly in C++. Google's SRE book, in "Addressing Cascading Failures": "Rather than inventing a deadline when sending RPCs to backends, servers should employ deadline propagation", and "the server should check the deadline left at each stage before attempting to perform any more work on the request". At the help desk the page gives up after 30 s (the example's choice); the gateway passes the time left to the model service, which drops the request before its prefill if the queue in front of it is longer than that. Over plain HTTP nothing carries it for you: a header of your own will.
"#,
    )
    .goal(
        "bound",
        "With the bounded queue, find the largest bound at which no request is served after its client's 5 s timeout.",
        fig("queue-overload").set("policy", "bounded"),
        "policy=bounded&best=1",
        &format!(
            "49. The queue refuses a request when 49 are waiting, so an admitted one finds at most 48 waiting and one in service: at most 0.1 s for what is left of that one, 4.8 s for the 48, 0.1 s for its own pass: 5.0 s, just in time. At 50 a request can find 49 ahead and finish at up to 5.1 s, and in this run {} do: served late, their pass spent for nobody.

So the bound is T × μ − 1 places. Much smaller, it refuses requests it could have served in time; larger, it serves late. The figure's dashed line, 50 waiting, is the same arithmetic drawn: 5 s of wait at 10 a second. Under the burst the bound of 49 refuses {} of the {} requests and serves every other one in time.",
            count(late50),
            count(best49.refused),
            count(best49.arrived),
        ),
    )
    .hint("A new request waits for every request ahead of it, including what is left of the one in service, and then for its own pass. Set that to 5 s.")
    .text(&format!(
        r#"
**Refuse early and cheaply.** A refusal is only useful if it costs the server almost nothing, so it comes before the prompt is tokenised, long before a GPU sees it, and it says when to come back. HTTP has two answers. RFC 6585, section 4: "The 429 status code indicates that the user has sent too many requests in a given amount of time ("rate limiting")", and the response "MAY include a Retry-After header indicating how long to wait before making a new request". RFC 9110, section 15.6.4: "The 503 (Service Unavailable) status code indicates that the server is currently unable to handle the request due to a temporary overload or scheduled maintenance, which will likely be alleviated after some delay." So 429 is about this client, 503 about the server. `Retry-After` (section 10.2.3) "can be either an HTTP-date or a number of seconds"; `Retry-After: 120` asks for two minutes. gRPC's codes are `RESOURCE_EXHAUSTED` (8), "Some resource has been exhausted, perhaps a per-user quota", and `UNAVAILABLE` (14), "most likely a transient condition, which can be corrected by retrying with a backoff".

What to refuse on: the queue's length; the **estimated wait**, length × service time, which is the same thing in seconds and can be compared with the request's own deadline; or, for text generation, its tokens, below. A toy server that admits two requests into its "model" and refuses the rest, run here with five clients 10 ms apart:

```rust
{SERVER_PROGRAM}
```

```
{SERVER_RUN}
```

The three refusals came back at once, before the two that were served, which is the point. The engines do the same, each in its own words. vLLM v0.34.0 has `--max-num-queued-reqs`: requests "in-flight (waiting or running)", beyond which "new requests are rejected with HTTP 503 so the client can retry on another instance" (the body says "The engine is currently busy and cannot accept new requests", and no `Retry-After` is sent). Text Generation Inference 3.3.5 has `--max-concurrent-requests`, default 128: "Having a low limit will refuse clients requests instead of having them wait for too long"; its API documentation lists 429, "Model is overloaded", for `/generate` and `/generate_stream`. By RFC 9110's words a server that is full should say 503, and a client should treat TGI's 429 the same way.
"#
    ))
    .text(
        r#"
**Queue policies in an engine.** Triton (r26.11, `model_config.proto`) gives each model a `ModelQueuePolicy`: `default_timeout_microseconds`, "The default timeout for every request, in microseconds. The default value is 0 which indicates that no timeout is set"; `allow_timeout_override`, so that a request may ask for a shorter timeout but "may not increase the timeout"; `max_queue_size`, where "A request will be rejected immediately if it can't be enqueued because the queue is full", 0 meaning no maximum; and `timeout_action`, `REJECT` (the default, "Reject the request and return error message accordingly") or `DELAY`. With `priority_levels` (1 is the highest) and `priority_queue_policy`, each priority gets its own policy, and the dynamic batcher lets "requests with higher priority … bypass requests with lower priority".

**Shedding under overload** chooses which requests to lose. The SRE book: "Load shedding drops some proportion of load by dropping traffic as the server approaches overload conditions"; switching the queue from first-in-first-out to last-in-first-out "can reduce load by removing requests that are unlikely to be worth processing", and "it is usually better to have small queue lengths relative to the thread pool size (e.g., 50% or less)". **Priorities** shed the cheapest loss first: a resident's question before a batch job that summarises yesterday's tickets. vLLM's `--scheduling-policy priority` handles requests "based on given priority (lower value means earlier handling) and time of arrival deciding any ties"; the default is `fcfs`.
"#,
    )
    .choice(
        "delay",
        "A Triton model is overloaded for twenty minutes. Its queue policy has `default_timeout_microseconds: 2000000` and `timeout_action: DELAY`. What happens to a request that has waited 2 s?",
        &[
            "It is rejected with an error, so that the client can retry",
            "It is put behind every request of its priority that has not timed out, and may wait indefinitely while new ones arrive",
            "It is dropped without an answer",
            "It is moved to the highest priority, so that it is served next",
        ],
        1,
        "`DELAY`: \"Delay the request until all other requests at the same (or higher) priority levels that have not reached their timeouts are processed. A delayed request will eventually be processed, but may be delayed indefinitely due to newly arriving requests.\" Under a lasting overload there are always newer requests, so the delayed one starves; its client has long gone, and if it is served at all its pass is wasted, as in the unbounded queue.

Rejecting is `REJECT`, the default, and the right action when the client has a timeout of its own. Nothing in the policy drops a request silently or promotes it. `DELAY` suits work that must be done eventually and that nobody is waiting for, a batch job's requests; for a resident at a screen, use `REJECT` with a timeout below the client's.",
    )
    .text(&format!(
        r#"
**Admission by tokens.** For a generation service a request's cost is not 1. *The key-value cache* computed what a running answer holds in GPU memory, a fixed number of bytes for every token of its prompt and its output, and showed vLLM preempting a request when the cache runs out, to compute it again later. An admission controller that counts requests lets in eight questions or eight documents to summarise alike. One that counts **tokens** charges each request its prompt plus the most output it may ask for (`max_tokens`): the most cache it can come to need.

That is the worst case, and it is a choice. Charging the worst case never overflows the cache and so never preempts, but leaves cache idle when answers end early; charging the expected length admits more and relies on preemption for the unlucky. vLLM v0.34.0 offers a related valve, `--max-num-queued-tokens`: "Maximum total prompt tokens of requests currently in the prefill phase", rejected with 503 beyond it. Its documentation calls it "a TTFT QoS mechanism: by setting it to `target_TTFT * prefill_throughput` you reject requests when the prefill backlog would exceed the latency target": a bound on the estimated wait, in tokens.

The figure's cache holds {} tokens, the model's choice; a help-desk question is 400 tokens of prompt and at most 250 of answer, a document to summarise 3 000 and at most 1 000.
"#,
        grouped(u128::from(BUDGET)),
    ))
    .figure(
        fig("queue-tokens"),
        "Twelve requests waiting, A first. Above, admission by a count limit you set: the first requests up to the limit, whatever they may need. Below, admission by tokens: in order, each charged its prompt plus its most output, while the next one fits the cache. The dashed line is the cache; a red block is a request whose tokens would not fit. Press a request to make it long or short. A model: the sizes are its choices.",
    )
    .goal(
        "split",
        "Make a mix that would overflow the cache under the count limit of 8, while admission by tokens still takes at least six requests.",
        fig("queue-tokens"),
        "countover=1&tokens6=1",
        &format!(
            "At least four long requests among the first eight, with short ones in front of them: for example four short, then four long. Counting admits all eight, which may need {} tokens, {} more than the cache holds: some of them will be preempted mid-answer and computed again. Tokens admit {}, needing at most {}, and the eighth waits until an answer ends.

Put the long ones first and tokens admit only {}: admission in order stops at the first request that does not fit, so one large request at the head holds back the small ones behind it. A scheduler may let a small request pass the large one; that trades fairness to the large one for throughput. The count limit that can never overflow with all-long requests is {} ÷ {} rounded down, 4; with all-short requests it then uses 2 600 tokens, 16% of the cache. A count limit is set for the worst mix and wastes the cache on every other.",
            grouped(u128::from(split_cu)),
            grouped(u128::from(split_cu - BUDGET)),
            split_tn,
            grouped(u128::from(split_tu)),
            first_long.by_tokens().0,
            grouped(u128::from(BUDGET)),
            grouped(u128::from(cost(true))),
        ),
    )
    .hint("A long request costs more than six short ones. How many long ones in the first eight push the sum past 16 384, and where must they stand for tokens to admit six?")
    .text(&format!(
        r#"
**Rate limiting per client: the token bucket.** Admission protects the server from all its clients together; a **rate limit** protects them from each other. The usual one is a **token bucket**: tokens drip in at a rate r up to a size b, the **burst**; each request takes one or is refused. Over any window of T seconds it admits at most b + r × T requests, and in the long run r a second: a quiet client saves up to b for a burst, a busy one gets r. Twenty lines, run here:

```rust
{BUCKET_PROGRAM}
```

```
{BUCKET_RUN}
```

The burst got exactly the 5 saved tokens. From t = 1 s the bucket had refilled 2 tokens, and 2 a second for the 9 s after that: 2 + 2 × 9 = 20 of 91. A gateway keeps one bucket per client, per API key or per department, and a 429 with `Retry-After` for the refused.

**Fairness between tenants** is the same idea at the queue: a bucket per tenant stops one from taking every place, and a queue per tenant served in turn stops one tenant's thousand-request batch from standing in front of another's single question. Within each, order is first in first out; between them, the turns decide the shares.

**Rate limits and concurrency limits** bound different things. A rate limit counts requests a second; a **concurrency limit** counts requests inside at once, which by Little's law is rate × time. When requests get slower, the same rate means more of them inside, so a rate limit lets the server drown while a concurrency limit, like the bounded queue, does not. Setting the limit by hand needs the right number; **adaptive concurrency** finds it the way TCP finds its window, AIMD: add a little while all is well (RFC 5681, section 3.1: in congestion avoidance the window grows "by roughly 1 full-sized segment per round-trip time"), cut by a factor on a sign of overload. Netflix's library concurrency-limits "implements and integrates concepts from TCP congestion control to auto-detect concurrency limits"; Envoy's adaptive concurrency filter uses a gradient of measured round-trip times instead.
"#
    ))
    .figure(
        fig("queue-bucket"),
        "A token bucket that starts full, against one of three patterns over 20 s: bursts of 10 every 4 s, one burst of 25 at 2 s, or 8 a second evenly. Above, each request: admitted above the line, refused below, a bunch at one moment stacked. Below, the tokens in the bucket: it fills at the rate, never above the burst, and drops by one for each admitted request.",
    )
    .goal(
        "burst",
        "With one burst of 25, make the bucket admit the whole burst, with the smallest burst setting that does it.",
        fig("queue-bucket").set("pattern", "burst"),
        "pattern=burst&admitted=25&burst=25",
        "A burst of 25. All 25 arrive at the same moment, so nothing drips in between them: the bucket admits exactly as many as it holds, whatever the rate, and with the bucket full from the start that is the burst setting. At 24 the 25th is refused.

So b is the most a client can send at once, and r what it can keep up. A help desk that lets a department upload a file of 25 questions at once, but no more than 2 a second over an hour, sets b = 25 and r = 2.",
    )
    .about(
        "admitted",
        &format!(
            "A client's bucket has a rate of {} a second and a burst of {}, and is full. The client sends {} requests a second, evenly, for {} s, the first at t = 0. About how many are admitted?",
            tidy(ADMIT.0, 0),
            tidy(ADMIT.1, 0),
            tidy(ADMIT.2, 0),
            ADMIT.3,
        ),
        admitted as f64,
        2.0,
        "requests",
        &format!(
            "b + r × T = {} + {} × {} = {}, and the exact count, run through the bucket above, is {}: the last request is at {} s, not {} s, and the share of a token left over at the end is not spent.

The client sent {} and {} were refused. In the long run the bucket admits its rate, not the client's; the burst is spent once, in the first {} s here, and then the client is held to 2 a second.",
            tidy(ADMIT.1, 0),
            tidy(ADMIT.0, 0),
            ADMIT.3,
            tidy(ADMIT.1 + ADMIT.0 * f64::from(ADMIT.3), 0),
            admitted,
            tidy(f64::from(ADMIT.3) - 1.0 / ADMIT.2, 1),
            ADMIT.3,
            sent,
            sent - admitted,
            tidy(ADMIT.1 / (ADMIT.2 - ADMIT.0), 1),
        ),
    )
    .hint("Over a window of T seconds, a full bucket gives its burst once and then its rate for the whole window.")
    .text(&format!(
        r#"
**Backpressure: making the sender slow down.** When the sender is your own stage, it can be made to wait instead of refused. *Threads, locks and channels* showed it with `sync_channel(2)`; here a tokeniser stage feeds an engine stage that takes 50 ms a prompt through `sync_channel(4)`, run here:

```rust
{CHANNEL_PROGRAM}
```

```
{CHANNEL_RUN}
```

Five sends return at once, four into the channel and one taken by the engine; from then on each waits 50 ms, the engine's pace. The tokeniser runs exactly as fast as the engine, and no more than four prompts wait between them. The timings are about, on two shared cores; the shape is not.

Between machines the same happens without your help. *Backpressure* followed TCP's window: a receiver that stops reading closes it, and the sender's `send()` blocks. HTTP/2 adds its own, because many streams share one connection: "Flow control is used for both individual streams and the connection as a whole" (RFC 9113, section 5.2), and "The initial value for the flow-control window is 65,535 octets for both new streams and the overall connection". A slow reader of one stream stalls that stream, not its neighbours.

A streamed answer turns this round. The reader is the resident's browser; if it reads slowly, or the network to it is slow, the engine either keeps generating and buffers the text for it, or slows that sequence down, which keeps its batch slot and its cache occupied for longer than its tokens need. vLLM v0.34.0 does the first: the engine never waits for the reader, and the API server keeps the text not yet sent in a per-request collector that, in its source's words (`vllm/v1/engine/output_processor.py`), merges outputs "if the producer gets ahead of the consumer". The slot is freed when generation ends, but the text waits in the server's memory. What it does with a reader that has gone is in its source: the route handlers for `/v1/chat/completions` and `/v1/completions` carry the decorator `with_cancellation`, "Decorator that allows a route handler to be cancelled by client disconnections", for a streamed answer the `StreamingResponse` does the same once the handler has returned it, and either way `AsyncLLM.generate` is cancelled and aborts the request in the engine ("If the request is disconnected by the client, generate() is cancelled … So, we abort the request if we end up here"). **Cancellation** is admission's twin: work for a client that has gone is the waste of the unbounded queue, and the engine should stop it at the next step. Text Generation Inference 3.3.5 frees the concurrency slot when the response stream is dropped, and at the next generation step its batching loop finds the client's channel closed, removes the request and filters it out of the batch (`backends/v3/src/backend.rs`).
"#
    ))
    .text(
        r#"
**Retries.** A client that retries at once on a 503 or a timeout sends the same request again into the server that could not serve it. Under overload every request fails, so every request becomes several, and the load is multiplied by the number of attempts. Across layers it compounds: in the SRE book's example, a browser, a frontend and a backend each retry 3 times, and "a single user action may create 64 attempts (4^3) on the database".

Three defences, together:

- **Back-off with jitter.** "Always use randomized exponential backoff when scheduling retries" (SRE book): wait 1 s, then 2 s, then 4 s, each a random share of that, so that clients failed by the same outage do not return in the same instant.
- **A cap per request**: "a per-request retry budget of up to three attempts" (SRE book, "Handling Overload").
- **A retry budget per client**: retry "only as long as this ratio is below 10%", the ratio of retries to requests. gRPC's retry throttling (gRFC A6) does it with tokens: `maxTokens` and `tokenRatio`, a count that "is initially set to maxTokens", "Every failed RPC will decrement the token_count by 1", "Every successful RPC will increment the token_count by tokenRatio", and no retries while it is at or under `maxTokens / 2`.

**Metastable failure.** Bronson, Aghayev, Charapko and Zhu, "Metastable Failures in Distributed Systems" (HotOS 2021): "Metastable failures occur in open systems with an uncontrolled source of load where a trigger causes the system to enter a bad state that persists even when the trigger is removed." In that state "the goodput (i.e., throughput of useful work) is unusably low", held there by a **sustaining effect**, and "One of the most common failure-sustaining mechanisms is request retries." Their example: a database that answers in under 100 ms below 300 queries a second, a web application that sends one query and a retry after 1 s, 280 a second, and a 10 s network outage; afterwards "client queries will continue at 560 QPS due to retries", and recovery "requires reducing the web application load to under 150 QPS or limiting retries to less than 20 QPS". The server is not broken: its load is its own failures.

**Timeouts from percentiles.** A timeout below the normal p99 retries 1% of healthy requests all the time, load nobody needed; a timeout far above it keeps a client waiting on a dead request. Set it a little above the percentile you promise, the p99 or p99.9 of the latency when all is well, and below the deadline the caller gave you, so that a retry still has time to succeed.
"#,
    )
    .number(
        "amplify",
        "The help desk's page retries a failed question up to 2 times, the gateway retries each call to the model service up to 2 times, and the model service retries the engine up to 2 times. When the engine fails every attempt, how many attempts reach it for one question?",
        f64::from(amplify),
        "attempts",
        &format!(
            "Each layer makes {} attempts for each one it receives: {}{} = {}. The page sends 3 to the gateway, each becomes 3 to the model service, each of those 3 to the engine.

The tempting answers add, 1 + 2 + 2 + 2 = 7, or count only the last layer, 3. Multiplying is why the SRE book's three layers of 3 retries give 64. The cure is to retry in one layer only, usually the one nearest the user, and to make every layer below it fail fast and say so.",
            LAYERS.1,
            LAYERS.1,
            ['⁰', '¹', '²', '³', '⁴'][LAYERS.0 as usize],
            amplify,
        ),
    )
    .hint("Every attempt a layer receives becomes three attempts below it.")
    .figure(
        fig("queue-retry"),
        "A model: a server that answers 10 attempts a second, 6 new requests a second at random, and clients that wait 1 s for an answer and make at most 3 attempts. The server is down from 20 s for the time you set, keeping what arrives. Retries are sent at once, after 1 s and then 2 s, after a random wait up to those, or at once within gRPC's retry throttling (10 tokens, −1 a failure, +0.1 a success). The server serves its queue in order; with the toggle on it skips an attempt whose client has already given up.",
    )
    .goal(
        "retry",
        "With the server down for 10 s and abandoned attempts still served, find the retry policy under which the server recovers.",
        fig("queue-retry"),
        "down=10&cancel=0&recovered=1",
        &format!(
            "The budget. After the outage the queue is long, every attempt times out, and with any of the other three each request becomes 3 attempts: {} a second over the last 20 s for a server of 10, which never catches up. Back-off and jitter spread the retries out but do not reduce them; under a lasting overload they arrive all the same. With the budget the tokens run out within the first seconds of trouble, retries stop, and the server sees only the new requests, 6 a second, and drains its queue: over the last 20 s, {} of new requests are answered in time. In this model the budget recovers from every outage up to the slider's 20 s.

Two more things to try. Shorten the outage: in this run, from 1 s every policy recovers, from 2 s back-off and jitter still do and retrying at once does not, and from 3 s none of the three. Another seed moves these edges by a second either way, often enough that back-off fails at 2 s as well. What does not move is that the budget recovers from every outage, and that skipping abandoned attempts rescues every policy. The size of the trigger decides, what Bronson and others call its intensity: a server at 60% of its capacity is in their vulnerable state, safe until something pushes it far enough. And switch on skipping of abandoned attempts: then every policy recovers, because the server stops spending its passes on answers nobody will read. That is cancellation, and the deadline policy of the first figure.",
            tidy(stuck_offered, 1),
            pct(budget_run.run().share()),
        ),
    )
    .hint("Which policy reduces the number of attempts, rather than only moving them in time?")
    .task(
        r#"
On laptopone, with the virtual environment and the model of the first lesson (vLLM v0.34.0, `HuggingFaceTB/SmolLM2-360M-Instruct`), overload the server and watch it refuse. Start it with a small batch and a bound on the requests in flight:

```bash
source .venv/bin/activate
vllm serve HuggingFaceTB/SmolLM2-360M-Instruct --max-num-seqs 8 --max-num-queued-reqs 16
```

In a second terminal, send far more than it can serve:

```bash
source .venv/bin/activate
vllm bench serve --model HuggingFaceTB/SmolLM2-360M-Instruct \
  --dataset-name random --random-input-len 400 --random-output-len 250 \
  --num-prompts 300 --request-rate 32 --ignore-eos \
  --percentile-metrics ttft,e2el --metric-percentiles 50,99 \
  --goodput ttft:1000
```

While it runs, in a third:

```bash
curl -s -o /dev/null -w '%{http_code}\n' localhost:8000/v1/completions \
  -H 'Content-Type: application/json' \
  -d '{"model": "HuggingFaceTB/SmolLM2-360M-Instruct", "prompt": "Hello", "max_tokens": 5}'
curl -s localhost:8000/metrics | grep -E '^vllm:num_requests_(running|waiting)'
```

Write down how many requests the benchmark completed, the goodput and the TTFT p99, and whether the `curl` got 503. Restart without `--max-num-queued-reqs` and run the same load: predict first which of the three numbers gets worse. Last, cancellation: start one long answer with `curl -N` and `"stream": true, "max_tokens": 2000`, press Ctrl-C after a second, and see whether `vllm:num_requests_running` falls at once.
"#,
    )
    .text(
        r#"
**What you can do now**

- Say what an unbounded queue does under overload: wait and memory without limit, throughput at the maximum and goodput at zero, and a backlog that drains only at the spare capacity, (λ_burst − μ) × T ÷ (μ − λ).
- Bound a queue for a latency objective with Little's law, and drop a request past its deadline before it costs a pass; propagate the deadline.
- Refuse early with 429 or 503 and `Retry-After` (or `RESOURCE_EXHAUSTED`), on queue length, estimated wait or tokens, and say what Triton's queue policy and vLLM's and TGI's limits do.
- Charge a generation request its prompt plus its most output, and say when a count limit overflows the cache.
- Rate-limit a client with a token bucket, b + r × T, and tell a rate limit from a concurrency limit.
- Make a sender slow down with a bounded channel, and say what TCP and HTTP/2 flow control and cancellation do for a server.
- Keep retries from multiplying an overload: back-off with jitter, a cap per request, a budget per client, and name the metastable failure.

Next: Autoscaling and cold starts.
"#,
    )
}

/// A share as a percentage, to the whole: "95%".
fn pct(share: f64) -> String {
    format!("{}%", tidy(share * 100.0, 0))
}

// What the figures share.

/// SplitMix64: the same numbers from the same seed, on every machine.
#[derive(Clone, Debug)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// An exponential draw with mean `mean`.
    fn exp(&mut self, mean: f64) -> f64 {
        -(1.0 - self.next()).ln() * mean
    }
}

/// The value at rank ⌈q·n⌉ of `sorted` (the nearest-rank percentile).
fn nearest(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: u32, max: u32) -> u32 {
    if value.is_nan() {
        return min;
    }
    value.round().clamp(f64::from(min), f64::from(max)) as u32
}

/// `value` to at most `places` decimals, no trailing zeros, a true minus.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        return "0".to_owned();
    }
    text.replace('-', "−")
}

/// A count as it is read: "1 115".
fn count(n: usize) -> String {
    grouped(n as u128)
}

/// A flag as a goal reads it.
fn flag(want: &str, have: bool) -> bool {
    want == if have { "1" } else { "0" }
}

/// Whether `have` is `want`, a whole number.
fn is(want: &str, have: usize) -> bool {
    want.parse::<usize>().is_ok_and(|w| w == have)
}

/// The left and right edge of a chart over time.
const X0: f64 = 46.0;
const X1: f64 = 390.0;

/// The x of `t` seconds on a chart of `span` seconds.
fn tx(t: f64, span: f64) -> f64 {
    X0 + (X1 - X0) * (t / span).clamp(0.0, 1.0)
}

/// Time labels under a chart of `span` seconds, every `every`.
fn time_axis(svg: &mut Svg, y: f64, span: f64, every: f64) {
    svg.line((X0, y), (X1, y), "lf-rule");
    let mut t = 0.0;
    while t <= span + 1e-9 {
        let x = tx(t, span);
        svg.line((x, y), (x, y + 4.0), "lf-rule");
        // A label at the right end ends at its tick, inside the figure.
        let (lx, class) = if x > X1 - 1.0 {
            (x + 2.0, "lf-end lf-small lf-muted")
        } else {
            (x, "lf-mid lf-small lf-muted")
        };
        svg.text((lx, y + 15.0), class, &format!("{} s", tidy(t, 0)));
        t += every;
    }
}

/// A polyline through `points` as a path.
fn polyline(points: &[(f64, f64)]) -> String {
    let mut d = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        d.push_str(if i == 0 { "M" } else { " L" });
        d.push_str(&format!("{} {}", tidy(*x, 1), tidy(*y, 1)));
    }
    d
}

/// A series of one value a second as steps of a chart from `top` to
/// `base` for values 0 to `max`.
fn steps(values: &[f64], span: f64, (top, base): (f64, f64), max: f64) -> String {
    let y = |v: f64| base - (base - top) * (v / max).clamp(0.0, 1.0);
    let mut points = Vec::with_capacity(values.len() * 2);
    for (k, v) in values.iter().enumerate() {
        let (a, b) = (tx(k as f64, span), tx(k as f64 + 1.0, span));
        points.push((a, y(*v)));
        points.push((b, y(*v)));
    }
    polyline(&points)
}

// The overloaded server: `queue-overload`.

/// Seconds of service a request: the server finishes 10 a second.
const SERVICE: f64 = 0.1;
/// The client's timeout: an answer later than this is worth nothing.
const DEADLINE: f64 = 5.0;
/// The seconds a run lasts.
const SPAN: f64 = 120.0;
/// The arrivals: a base rate, a burst rate, and the seed.
const BASE: f64 = 8.0;
const BURST: f64 = 16.0;
const SEED: u64 = 42;

/// What a server does with a request it cannot start at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    /// Queue it, first in first out, without limit.
    Unbounded,
    /// Queue it if fewer than the bound are waiting, else refuse it.
    Bounded(usize),
    /// Queue it, and drop it unserved if it can no longer finish in time.
    Deadline,
    /// Queue it, and serve the newest first.
    Lifo,
}

/// Poisson arrivals over the run: `base` a second, and `burst` a second
/// from `start` for `len` seconds (by thinning a stream at the higher rate).
pub fn arrivals(base: f64, burst: f64, start: f64, len: f64, seed: u64) -> Vec<f64> {
    let mut rng = Rng(seed);
    let top = base.max(burst);
    let (mut t, mut out) = (0.0, Vec::new());
    loop {
        t += rng.exp(1.0 / top);
        if t >= SPAN {
            return out;
        }
        let rate = if t >= start && t < start + len {
            burst
        } else {
            base
        };
        if rng.next() * top < rate {
            out.push(t);
        }
    }
}

/// What became of one request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fate {
    pub arrive: f64,
    /// When its service started; `None` if it was refused or dropped.
    pub start: Option<f64>,
    /// When it left: served, dropped, or (at its arrival) refused.
    pub leave: f64,
}

impl Fate {
    pub fn refused(&self) -> bool {
        self.start.is_none() && self.leave == self.arrive
    }

    pub fn dropped(&self) -> bool {
        self.start.is_none() && self.leave > self.arrive
    }

    /// Served within the client's timeout.
    pub fn good(&self) -> bool {
        self.start.is_some() && self.leave - self.arrive <= DEADLINE + 1e-9
    }

    /// When it stopped waiting in the queue.
    fn dequeued(&self) -> f64 {
        self.start.unwrap_or(self.leave)
    }
}

/// One server, service `SERVICE` each, under `policy`; runs until every
/// queued request is served or dropped.
pub fn serve(arrive: &[f64], policy: Policy) -> Vec<Fate> {
    let mut fate: Vec<Fate> = arrive
        .iter()
        .map(|&a| Fate {
            arrive: a,
            start: None,
            leave: f64::INFINITY,
        })
        .collect();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut free = 0.0_f64;
    let work = |queue: &mut VecDeque<usize>, free: &mut f64, until: f64, fate: &mut [Fate]| {
        while *free <= until {
            let next = if policy == Policy::Lifo {
                queue.pop_back()
            } else {
                queue.pop_front()
            };
            let Some(i) = next else { break };
            if policy == Policy::Deadline && *free + SERVICE > fate[i].arrive + DEADLINE + 1e-9 {
                fate[i].leave = *free; // past saving: dropped before it costs a pass
                continue;
            }
            fate[i].start = Some(*free);
            *free += SERVICE;
            fate[i].leave = *free;
        }
    };
    for (i, &a) in arrive.iter().enumerate() {
        work(&mut queue, &mut free, a, &mut fate);
        if queue.is_empty() && free <= a {
            fate[i].start = Some(a);
            free = a + SERVICE;
            fate[i].leave = free;
        } else if matches!(policy, Policy::Bounded(b) if queue.len() >= b) {
            fate[i].leave = a;
        } else {
            queue.push_back(i);
        }
    }
    work(&mut queue, &mut free, f64::INFINITY, &mut fate);
    fate
}

/// What a run of the overloaded server comes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub arrived: usize,
    /// Finished within the run.
    pub served: usize,
    pub good: usize,
    pub refused: usize,
    pub dropped: usize,
    /// The p99 of the time in the system of those served, in s.
    pub p99: f64,
    /// The most requests waiting at once.
    pub peak: usize,
    /// Seconds after the burst until every later request was served in
    /// time; `None` if that did not happen within the run.
    pub recovery: Option<f64>,
    /// Seconds after the burst until the queue was first empty.
    pub drained: Option<f64>,
    /// The time in the system of the last request to arrive, if served.
    pub last: Option<f64>,
    /// Requests waiting at each whole second.
    pub queue: Vec<usize>,
    /// Arrivals, completions and completions in time, each second.
    pub rate_in: Vec<f64>,
    pub rate_out: Vec<f64>,
    pub rate_good: Vec<f64>,
}

pub fn outcome(fate: &[Fate], end: f64) -> Outcome {
    let secs = SPAN as usize;
    let mut rate_in = vec![0.0; secs];
    let mut rate_out = vec![0.0; secs];
    let mut rate_good = vec![0.0; secs];
    let mut times = Vec::new();
    for f in fate {
        rate_in[(f.arrive as usize).min(secs - 1)] += 1.0;
        if f.start.is_some() && f.leave < SPAN {
            rate_out[f.leave as usize] += 1.0;
            times.push(f.leave - f.arrive);
            if f.good() {
                rate_good[f.leave as usize] += 1.0;
            }
        }
    }
    times.sort_by(f64::total_cmp);
    // The queue: +1 when a request starts waiting, −1 when it stops.
    let mut events: Vec<(f64, i32)> = Vec::new();
    for f in fate {
        if !f.refused() && f.dequeued() > f.arrive {
            events.push((f.arrive, 1));
            events.push((f.dequeued(), -1));
        }
    }
    events.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let (mut now, mut peak, mut drained) = (0_i32, 0, None);
    let mut queue = vec![0; secs + 1];
    let mut second = 0;
    for (t, step) in &events {
        while second <= secs && (second as f64) < *t {
            queue[second] = now as usize;
            second += 1;
        }
        now += step;
        peak = peak.max(now as usize);
        if now == 0 && *t >= end && drained.is_none() && *t <= SPAN {
            drained = Some(*t - end);
        }
    }
    while second <= secs {
        queue[second] = now as usize;
        second += 1;
    }
    if drained.is_none() && queue[end.ceil() as usize] == 0 {
        drained = Some(0.0);
    }
    let judged = SPAN - DEADLINE;
    let last_bad = fate
        .iter()
        .filter(|f| f.arrive >= end && f.arrive <= judged && !f.good())
        .map(|f| f.arrive)
        .next_back();
    let recovery = match last_bad {
        None => Some(0.0),
        Some(t) if t > judged - 1.0 => None,
        Some(t) => Some(t - end),
    };
    let last = fate
        .last()
        .filter(|f| f.start.is_some())
        .map(|f| f.leave - f.arrive);
    Outcome {
        arrived: fate.len(),
        served: times.len(),
        good: fate.iter().filter(|f| f.good() && f.leave < SPAN).count(),
        refused: fate.iter().filter(|f| f.refused()).count(),
        dropped: fate.iter().filter(|f| f.dropped()).count(),
        p99: nearest(&times, 0.99),
        peak,
        recovery,
        drained,
        last,
        queue,
        rate_in,
        rate_out,
        rate_good,
    }
}

const POLICY_NAMES: [&str; 4] = ["Unbounded", "Bounded", "Deadline", "LIFO"];

/// `queue-overload`: the server above, a burst the reader places, and
/// four policies.
pub struct Overload {
    policy: usize,
    start: u32,
    len: u32,
    bound: u32,
    out: Outcome,
}

impl Overload {
    pub fn new(spec: &FigureSpec) -> Self {
        let policy = match spec.text("policy", "unbounded") {
            "bounded" => 1,
            "deadline" => 2,
            "lifo" => 3,
            _ => 0,
        };
        let mut f = Self {
            policy,
            start: stop(spec.number("start", 30.0), 10, 60),
            len: stop(spec.number("len", 20.0), 5, 40),
            bound: stop(spec.number("bound", 40.0), 5, 100),
            out: outcome(&[], 0.0),
        };
        f.out = f.run(f.bound);
        f
    }

    fn policy(&self, bound: u32) -> Policy {
        match self.policy {
            1 => Policy::Bounded(bound as usize),
            2 => Policy::Deadline,
            3 => Policy::Lifo,
            _ => Policy::Unbounded,
        }
    }

    fn end(&self) -> f64 {
        f64::from(self.start + self.len)
    }

    fn run(&self, bound: u32) -> Outcome {
        let arrive = arrivals(
            BASE,
            BURST,
            f64::from(self.start),
            f64::from(self.len),
            SEED,
        );
        outcome(&serve(&arrive, self.policy(bound)), self.end())
    }

    pub fn outcome(&self) -> &Outcome {
        &self.out
    }

    /// Served late: finished within the run, after the client had gone.
    fn late(&self) -> usize {
        self.out.served - self.out.good
    }

    /// Bounded, nothing served late, and one more place would serve some late.
    fn best(&self) -> bool {
        self.policy == 1 && self.late() == 0 && {
            let more = self.run(self.bound + 1);
            more.served > more.good
        }
    }
}

impl Figure for Overload {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let o = &self.out;
        let mut svg = Svg::new();
        let (start, end) = (f64::from(self.start), self.end());
        svg.rect(
            (
                tx(start, SPAN),
                22.0,
                tx(end, SPAN) - tx(start, SPAN),
                268.0,
            ),
            0.0,
            "lf-soft",
        );
        svg.text(
            ((tx(start, SPAN) + tx(end, SPAN)) / 2.0, 16.0),
            "lf-mid lf-small",
            &format!("burst: {} a second", tidy(BURST, 0)),
        );
        // The queue, 30 to 140.
        let qmax = [50, 100, 200, 400, 800, 1600]
            .into_iter()
            .find(|m| *m >= o.peak)
            .unwrap_or(3200) as f64;
        let qy = |n: f64| 140.0 - 110.0 * (n / qmax).min(1.0);
        svg.text((4.0, 24.0), "lf-small", "waiting");
        svg.text(
            (X0 - 4.0, qy(qmax) + 4.0),
            "lf-end lf-small lf-muted",
            &tidy(qmax, 0),
        );
        svg.text((X0 - 4.0, 144.0), "lf-end lf-small lf-muted", "0");
        svg.line((X0, 140.0), (X1, 140.0), "lf-rule");
        // Little: 50 waiting is 5 s of wait at 10 a second.
        let five = DEADLINE / SERVICE;
        svg.line((X0, qy(five)), (X1, qy(five)), "lf-line lf-thin lf-dash");
        svg.text(
            (X1, qy(five) - 4.0),
            "lf-end lf-small lf-muted",
            "50 waiting: 5 s of wait",
        );
        if let Policy::Bounded(b) = self.policy(self.bound) {
            let y = qy(b as f64);
            svg.line((X0, y), (X1, y), "lf-bad-line lf-thin");
            svg.text(
                (X0 + 4.0, y - 4.0),
                "lf-small lf-bad",
                &format!("bound {b}"),
            );
        }
        let points: Vec<(f64, f64)> = o
            .queue
            .iter()
            .enumerate()
            .map(|(k, n)| (tx(k as f64, SPAN), qy(*n as f64)))
            .collect();
        svg.path(&polyline(&points), "lf-none lf-accent-line");
        // The rates, 170 to 280, 0 to 20 a second.
        let band = (170.0, 280.0);
        let ry = |v: f64| band.1 - (band.1 - band.0) * (v / 20.0).min(1.0);
        svg.text((4.0, 158.0), "lf-small", "a second");
        svg.text((X0 - 4.0, ry(20.0) + 4.0), "lf-end lf-small lf-muted", "20");
        svg.text((X0 - 4.0, ry(10.0) + 4.0), "lf-end lf-small lf-muted", "10");
        svg.text((X0 - 4.0, band.1 + 4.0), "lf-end lf-small lf-muted", "0");
        svg.line((X0, ry(10.0)), (X1, ry(10.0)), "lf-rule lf-dash");
        svg.path(
            &steps(&o.rate_in, SPAN, band, 20.0),
            "lf-none lf-line lf-thin lf-dash",
        );
        svg.path(
            &steps(&o.rate_out, SPAN, band, 20.0),
            "lf-none lf-line lf-thin",
        );
        svg.path(
            &steps(&o.rate_good, SPAN, band, 20.0),
            "lf-none lf-good-line",
        );
        time_axis(&mut svg, band.1, SPAN, 30.0);
        // A legend that does not lean on colour.
        let y = 318.0;
        svg.line(
            (X0, y - 4.0),
            (X0 + 18.0, y - 4.0),
            "lf-line lf-thin lf-dash",
        );
        svg.text((X0 + 22.0, y), "lf-small", "arriving");
        svg.line(
            (X0 + 96.0, y - 4.0),
            (X0 + 114.0, y - 4.0),
            "lf-line lf-thin",
        );
        svg.text((X0 + 118.0, y), "lf-small", "served");
        svg.line((X0 + 180.0, y - 4.0), (X0 + 198.0, y - 4.0), "lf-good-line");
        svg.text((X0 + 202.0, y), "lf-small", "served in time");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("policy", "Policy", &POLICY_NAMES, self.policy),
            slider(
                "start",
                "Burst starts at",
                (10.0, 60.0, 5.0),
                f64::from(self.start),
                format!("{} s", self.start),
            ),
            slider(
                "len",
                "Burst lasts",
                (5.0, 40.0, 5.0),
                f64::from(self.len),
                format!("{} s", self.len),
            ),
            slider(
                "bound",
                "Queue bound (Bounded)",
                (5.0, 100.0, 1.0),
                f64::from(self.bound),
                format!("{} waiting", self.bound),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("policy") {
            self.policy = p.min(3);
        } else if let Some(v) = action.set("start") {
            self.start = stop(v, 10, 60);
        } else if let Some(v) = action.set("len") {
            self.len = stop(v, 5, 40);
        } else if let Some(v) = action.set("bound") {
            self.bound = stop(v, 5, 100);
        } else {
            return;
        }
        self.out = self.run(self.bound);
    }

    fn readout(&self) -> String {
        let o = &self.out;
        let name = match self.policy(self.bound) {
            Policy::Bounded(b) => format!("A queue bounded at {b}"),
            Policy::Unbounded => "An unbounded queue".to_owned(),
            Policy::Deadline => "A queue with deadlines".to_owned(),
            Policy::Lifo => "Newest first".to_owned(),
        };
        let recovery = o.recovery.map_or_else(
            || "did not recover within the run".to_owned(),
            |r| {
                format!(
                    "served every request in time from {} s after the burst",
                    tidy(r, 1)
                )
            },
        );
        let last = o.last.map_or_else(
            || "the last request was not served".to_owned(),
            |w| format!("the last request spent {} s inside", tidy(w, 1)),
        );
        let mut turned = Vec::new();
        if o.refused > 0 {
            turned.push(format!("{} refused", count(o.refused)));
        }
        if o.dropped > 0 {
            turned.push(format!("{} dropped", count(o.dropped)));
        }
        let turned = if turned.is_empty() {
            String::new()
        } else {
            format!(" ({})", turned.join(", "))
        };
        format!(
            "{name}: of {} arrivals, {} were served within the run and {} of them in time{turned}, a goodput of {} a second; up to {} waited at once, the server {recovery}, and {last}.",
            count(o.arrived),
            count(o.served),
            count(o.good),
            tidy(o.good as f64 / SPAN, 1),
            count(o.peak),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "policy" => POLICY_NAMES[self.policy].eq_ignore_ascii_case(want),
            "recover10" => flag(want, self.out.recovery.is_some_and(|r| r <= 10.0)),
            "late" => is(want, self.late()),
            "best" => flag(want, self.best()),
            "start" => is(want, self.start as usize),
            "len" => is(want, self.len as usize),
            _ => false,
        })
    }
}

// Admission by requests or by tokens: `queue-tokens`.

/// The tokens of cache the batch may hold (the model's choice).
const BUDGET: u32 = 16_384;
/// A short request (a help-desk question) and a long one (a document to
/// summarise): prompt tokens and the most output tokens it may ask for.
const SHORT: (u32, u32) = (400, 250);
const LONG: (u32, u32) = (3_000, 1_000);
/// The requests waiting, in order.
const WAITING: usize = 12;

/// What a request may take of the cache: its prompt and its whole output.
fn cost(long: bool) -> u32 {
    let (prompt, out) = if long { LONG } else { SHORT };
    prompt + out
}

/// `queue-tokens`: twelve waiting requests, admitted in order by a count
/// limit or by a token budget.
pub struct Tokens {
    long: [bool; WAITING],
    limit: u32,
}

impl Tokens {
    pub fn new(spec: &FigureSpec) -> Self {
        let mut long = [false; WAITING];
        for (slot, c) in long.iter_mut().zip(spec.text("mix", "").chars()) {
            *slot = c == 'L';
        }
        Self {
            long,
            limit: stop(spec.number("limit", 8.0), 1, WAITING as u32),
        }
    }

    /// Admitted by count: the first `limit`, and the tokens they may take.
    pub fn by_count(&self) -> (usize, u32) {
        let n = self.limit as usize;
        (n, self.long[..n].iter().map(|l| cost(*l)).sum())
    }

    /// Admitted by tokens: in order, while the next one fits the budget.
    pub fn by_tokens(&self) -> (usize, u32) {
        let mut used = 0;
        for (i, l) in self.long.iter().enumerate() {
            if used + cost(*l) > BUDGET {
                return (i, used);
            }
            used += cost(*l);
        }
        (WAITING, used)
    }

    fn over(&self) -> bool {
        self.by_count().1 > BUDGET
    }

    fn row(&self, svg: &mut Svg, y: f64, label: &str, (n, used): (usize, u32)) {
        let scale = |tokens: u32| X0 + (X1 - X0) * f64::from(tokens) / 24_000.0;
        svg.text((4.0, y - 8.0), "lf-small lf-bold", label);
        svg.rect((X0, y, X1 - X0, 22.0), 2.0, "lf-box");
        let mut at = 0;
        for (i, l) in self.long[..n].iter().enumerate() {
            let next = at + cost(*l);
            let fits = next <= BUDGET;
            let class = match (fits, *l) {
                (false, _) => "lf-fill-bad",
                (true, true) => "lf-c2",
                (true, false) => "lf-c1",
            };
            let (x0, x1) = (scale(at.min(24_000)), scale(next.min(24_000)));
            if x1 > x0 {
                svg.rect((x0, y, x1 - x0, 22.0), 0.0, class);
            }
            if x1 - x0 > 12.0 {
                svg.text(((x0 + x1) / 2.0, y + 15.0), "lf-mid lf-small", &letter(i));
            }
            at = next;
        }
        let state = if used > BUDGET {
            format!(
                "{} admitted, {} tokens: {} over",
                n,
                grouped(u128::from(used)),
                grouped(u128::from(used - BUDGET))
            )
        } else {
            format!(
                "{} admitted, {} tokens, {} refused for now",
                n,
                grouped(u128::from(used)),
                WAITING - n
            )
        };
        let class = if used > BUDGET {
            "lf-small lf-bad"
        } else {
            "lf-small lf-muted"
        };
        svg.text((X0, y + 36.0), class, &state);
    }
}

/// The name of the `i`th request: A, B, ...
fn letter(i: usize) -> String {
    char::from(b'A' + i as u8).to_string()
}

impl Figure for Tokens {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (4.0, 16.0),
            "lf-small lf-bold",
            "Waiting, in order (press one to change it)",
        );
        let w = (X1 - 4.0) / WAITING as f64;
        for (i, l) in self.long.iter().enumerate() {
            let x = 4.0 + w * i as f64;
            let label = format!(
                "Request {}: {}, {} tokens",
                letter(i),
                if *l { "long" } else { "short" },
                cost(*l)
            );
            let long = *l;
            svg.hit(&format!("req:{i}"), &label, |s| {
                s.rect(
                    (x + 1.0, 26.0, w - 2.0, 44.0),
                    3.0,
                    if long { "lf-bit lf-c2" } else { "lf-bit lf-c1" },
                );
                s.text((x + w / 2.0, 44.0), "lf-mid lf-bold", &letter(i));
                s.text(
                    (x + w / 2.0, 62.0),
                    "lf-mid lf-small",
                    if long { "long" } else { "short" },
                );
            });
        }
        svg.text(
            (4.0, 88.0),
            "lf-small lf-muted",
            &format!(
                "short: {} + {} = {} tokens; long: {} + {} = {}",
                SHORT.0,
                SHORT.1,
                cost(false),
                grouped(u128::from(LONG.0)),
                grouped(u128::from(LONG.1)),
                grouped(u128::from(cost(true)))
            ),
        );
        let scale = |tokens: f64| X0 + (X1 - X0) * tokens / 24_000.0;
        let bx = scale(f64::from(BUDGET));
        svg.line((bx, 104.0), (bx, 262.0), "lf-bad-line lf-dash");
        svg.text(
            (bx, 116.0),
            "lf-mid lf-small lf-bad",
            &format!("cache: {} tokens", grouped(u128::from(BUDGET))),
        );
        self.row(
            &mut svg,
            140.0,
            &format!("By count: at most {} running", self.limit),
            self.by_count(),
        );
        self.row(
            &mut svg,
            214.0,
            "By tokens: prompt + most output",
            self.by_tokens(),
        );
        for (t, label) in [
            (0.0, "0"),
            (8_000.0, "8 000"),
            (16_000.0, "16 000"),
            (24_000.0, "24 000"),
        ] {
            // The last label ends at its tick, inside the figure.
            let (x, class) = if t == 24_000.0 {
                (scale(t) + 2.0, "lf-end lf-small lf-muted")
            } else {
                (scale(t), "lf-mid lf-small lf-muted")
            };
            svg.text((x, 288.0), class, &label.replace(' ', "\u{202f}"));
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "limit",
                "Count limit",
                (1.0, WAITING as f64, 1.0),
                f64::from(self.limit),
                counted(self.limit as usize, "request", "requests"),
            ),
            button("short", "All short", self.long.iter().any(|l| *l)),
            button("long", "All long", self.long.iter().any(|l| !*l)),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("limit") {
            self.limit = stop(v, 1, WAITING as u32);
        } else if let Some(i) = action.hit("req:").and_then(|i| i.parse::<usize>().ok()) {
            if let Some(l) = self.long.get_mut(i) {
                *l = !*l;
            }
        } else if action.pressed() == Some("short") {
            self.long = [false; WAITING];
        } else if action.pressed() == Some("long") {
            self.long = [true; WAITING];
        }
    }

    fn readout(&self) -> String {
        let (cn, cu) = self.by_count();
        let (tn, tu) = self.by_tokens();
        let longs = self.long.iter().filter(|l| **l).count();
        let counting = if cu > BUDGET {
            format!(
                "admits {cn} that may need {} tokens, {} more than the cache holds",
                grouped(u128::from(cu)),
                grouped(u128::from(cu - BUDGET))
            )
        } else {
            format!(
                "admits {cn} that may need {} tokens, {}% of the cache",
                grouped(u128::from(cu)),
                tidy(f64::from(cu) / f64::from(BUDGET) * 100.0, 0)
            )
        };
        format!(
            "With {} of 12 long, admission by a count of {} {counting}; admission by tokens admits {tn}, which may need {} tokens.",
            longs,
            self.limit,
            grouped(u128::from(tu))
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "countover" => flag(want, self.over()),
            "tokens6" => flag(want, self.by_tokens().0 >= 6),
            "alllong" => flag(want, self.long.iter().all(|l| *l)),
            "safe" => flag(
                want,
                !self.over()
                    && (self.limit as usize == WAITING
                        || self.long[..=self.limit as usize]
                            .iter()
                            .map(|l| cost(*l))
                            .sum::<u32>()
                            > BUDGET),
            ),
            "limit" => is(want, self.limit as usize),
            _ => false,
        })
    }
}

// A token bucket: `queue-bucket`.

/// A token bucket: `rate` tokens a second, at most `burst` saved up; it
/// starts full.
#[derive(Clone, Debug)]
pub struct Bucket {
    rate: f64,
    burst: f64,
    tokens: f64,
    last: f64,
}

impl Bucket {
    pub fn new(rate: f64, burst: f64) -> Self {
        Self {
            rate,
            burst,
            tokens: burst,
            last: 0.0,
        }
    }

    /// The tokens there would be at `now`.
    fn level(&self, now: f64) -> f64 {
        (self.tokens + (now - self.last) * self.rate).min(self.burst)
    }

    /// Whether a request at `now` (seconds, never earlier than the last)
    /// is admitted.
    pub fn admit(&mut self, now: f64) -> bool {
        self.tokens = self.level(now);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// The seconds a pattern lasts.
const WINDOW: f64 = 20.0;
const PATTERNS: [&str; 3] = ["Bursts", "One burst", "Steady"];

/// The arrival times of a pattern, in s.
fn pattern(which: usize) -> Vec<f64> {
    match which {
        // 25 at once, at 2 s.
        1 => vec![2.0; 25],
        // 8 a second, evenly.
        2 => (0..160).map(|i| f64::from(i) / 8.0).collect(),
        // 10 at once every 4 s.
        _ => (0..5).flat_map(|k| [f64::from(k) * 4.0; 10]).collect(),
    }
}

/// Each arrival with whether it was admitted, and the bucket's level.
type BucketRun = (Vec<(f64, bool)>, Vec<(f64, f64)>);

/// `queue-bucket`: a token bucket against a pattern of arrivals.
pub struct BucketFig {
    pattern: usize,
    rate: u32,
    burst: u32,
}

impl BucketFig {
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            pattern: match spec.text("pattern", "bursts") {
                "burst" => 1,
                "steady" => 2,
                _ => 0,
            },
            rate: stop(spec.number("rate", 2.0), 1, 10),
            burst: stop(spec.number("burst", 5.0), 1, 30),
        }
    }

    /// Each arrival with whether it was admitted, and the bucket's level
    /// as a path of (time, tokens).
    fn run(&self) -> BucketRun {
        let mut b = Bucket::new(f64::from(self.rate), f64::from(self.burst));
        let mut fate = Vec::new();
        let mut level = vec![(0.0, b.level(0.0))];
        let push_until = |b: &Bucket, level: &mut Vec<(f64, f64)>, t: f64| {
            let (t0, v0) = *level.last().unwrap_or(&(0.0, 0.0));
            // where the refill reaches the top, if before t
            let full = t0 + (b.burst - v0) / b.rate;
            if full < t && v0 < b.burst {
                level.push((full, b.burst));
            }
            level.push((t, b.level(t)));
        };
        for t in pattern(self.pattern) {
            push_until(&b, &mut level, t);
            let ok = b.admit(t);
            level.push((t, b.tokens));
            fate.push((t, ok));
        }
        push_until(&b, &mut level, WINDOW);
        (fate, level)
    }

    pub fn admitted(&self) -> usize {
        self.run().0.iter().filter(|(_, ok)| *ok).count()
    }
}

impl Figure for BucketFig {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let (fate, level) = self.run();
        let mut svg = Svg::new();
        // Arrivals, 20 to 100: admitted above the line, refused below; a
        // bunch at one time is stacked.
        svg.text((4.0, 34.0), "lf-small", "admitted");
        svg.text((4.0, 88.0), "lf-small", "refused");
        svg.line((X0, 62.0), (X1, 62.0), "lf-rule");
        let mut stack: Vec<(f64, bool, usize)> = Vec::new();
        for (t, ok) in &fate {
            let n = stack
                .iter()
                .filter(|(s, o, _)| (s - t).abs() < 1e-9 && o == ok)
                .count();
            stack.push((*t, *ok, n));
            let x = tx(*t, WINDOW);
            let h = 1.6;
            if *ok {
                let y = 58.0 - h * n as f64;
                svg.line((x - 2.5, y), (x + 2.5, y), "lf-good-line");
            } else {
                let y = 66.0 + h * n as f64;
                svg.line((x - 2.5, y), (x + 2.5, y), "lf-bad-line");
            }
        }
        // The bucket's level, 130 to 230.
        let max = f64::from(self.burst);
        let ly = |v: f64| 230.0 - 100.0 * (v / max).clamp(0.0, 1.0);
        svg.text((4.0, 124.0), "lf-small", "tokens in the bucket");
        svg.text(
            (X0 - 4.0, ly(max) + 4.0),
            "lf-end lf-small lf-muted",
            &self.burst.to_string(),
        );
        svg.text((X0 - 4.0, 234.0), "lf-end lf-small lf-muted", "0");
        svg.line((X0, ly(max)), (X1, ly(max)), "lf-rule lf-dash");
        let points: Vec<(f64, f64)> = level
            .iter()
            .map(|(t, v)| (tx(*t, WINDOW), ly(*v)))
            .collect();
        svg.path(&polyline(&points), "lf-none lf-accent-line");
        time_axis(&mut svg, 230.0, WINDOW, 4.0);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("pattern", "Arrivals", &PATTERNS, self.pattern),
            slider(
                "rate",
                "Rate",
                (1.0, 10.0, 1.0),
                f64::from(self.rate),
                format!("{} a second", self.rate),
            ),
            slider(
                "burst",
                "Burst",
                (1.0, 30.0, 1.0),
                f64::from(self.burst),
                counted(self.burst as usize, "token", "tokens"),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("pattern") {
            self.pattern = p.min(2);
        } else if let Some(v) = action.set("rate") {
            self.rate = stop(v, 1, 10);
        } else if let Some(v) = action.set("burst") {
            self.burst = stop(v, 1, 30);
        }
    }

    fn readout(&self) -> String {
        let (fate, _) = self.run();
        let admitted = fate.iter().filter(|(_, ok)| *ok).count();
        let tail = fate
            .iter()
            .filter(|(t, ok)| *ok && *t >= WINDOW / 2.0)
            .count();
        format!(
            "A bucket of {} a second with a burst of {} admitted {} of {} requests and refused {}; in the last 10 s it admitted {}, {} a second.",
            self.rate,
            self.burst,
            admitted,
            fate.len(),
            fate.len() - admitted,
            tail,
            tidy(tail as f64 / (WINDOW / 2.0), 1)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "pattern" => ["bursts", "burst", "steady"][self.pattern] == want,
            "admitted" => is(want, self.admitted()),
            "burst" => is(want, self.burst as usize),
            _ => false,
        })
    }
}

// Retries against a server that recovers: `queue-retry`.

/// Ticks of 0.1 s; the server serves one attempt a tick, 10 a second.
const TICKS: usize = 1200;
/// A client waits 10 ticks (1 s) for an answer, then gives up on it.
const TIMEOUT: usize = 10;
/// At most this many attempts for one request.
const ATTEMPTS: u32 = 3;
/// New requests a tick: 6 a second.
const NEW: f64 = 0.6;
/// The outage starts at 20 s.
const DOWN_FROM: usize = 200;
const RETRY_NAMES: [&str; 4] = ["At once", "Back-off", "Jitter", "Budget"];

/// How a client retries an attempt that timed out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retry {
    /// Again at once.
    AtOnce,
    /// After 1 s, then 2 s.
    Backoff,
    /// After a time drawn evenly from 0 to 1 s, then 0 to 2 s.
    Jitter,
    /// At once, but only while gRPC's retry throttling allows: 10 tokens,
    /// −1 a failure, +0.1 a success, no retry at 5 or under.
    Budget,
}

/// A run, one value a second.
#[derive(Clone, Debug, PartialEq)]
pub struct Retried {
    /// Attempts sent: new requests and retries.
    pub offered: Vec<f64>,
    /// New requests.
    pub new: Vec<f64>,
    /// Attempts answered within the client's timeout.
    pub good: Vec<f64>,
    /// Attempts waiting at the end of each second.
    pub queue: Vec<usize>,
}

impl Retried {
    /// Goodput over new requests in the last 20 s.
    pub fn share(&self) -> f64 {
        let n = self.new.len();
        let good: f64 = self.good[n - 20..].iter().sum();
        let new: f64 = self.new[n - 20..].iter().sum();
        good / new.max(1.0)
    }

    pub fn recovered(&self) -> bool {
        self.share() >= 0.9
    }
}

/// The server down from 20 s for `down` s; `cancel`: it skips an attempt
/// whose client has already given up.
pub fn retried(retry: Retry, cancel: bool, down: usize, seed: u64) -> Retried {
    let mut rng = Rng(seed);
    let secs = TICKS / 10;
    let mut run = Retried {
        offered: vec![0.0; secs],
        new: vec![0.0; secs],
        good: vec![0.0; secs],
        queue: vec![0; secs],
    };
    let mut sent: Vec<(usize, u32)> = Vec::new(); // tick sent, attempt number
    let mut done: Vec<bool> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut due: Vec<Vec<u32>> = vec![Vec::new(); TICKS + 4 * TIMEOUT];
    let mut tokens = 10.0_f64;
    let mut next_new = rng.exp(1.0 / NEW);
    let down_to = DOWN_FROM + down * 10;
    for tick in 0..TICKS {
        let sec = tick / 10;
        let mut send = |n: u32, sent: &mut Vec<(usize, u32)>, done: &mut Vec<bool>| {
            sent.push((tick, n));
            done.push(false);
            queue.push_back(sent.len() - 1);
        };
        while next_new < (tick + 1) as f64 {
            run.new[sec] += 1.0;
            run.offered[sec] += 1.0;
            send(1, &mut sent, &mut done);
            next_new += rng.exp(1.0 / NEW);
        }
        for n in std::mem::take(&mut due[tick]) {
            run.offered[sec] += 1.0;
            send(n, &mut sent, &mut done);
        }
        if tick < DOWN_FROM || tick >= down_to {
            while let Some(i) = queue.pop_front() {
                let gone = tick >= sent[i].0 + TIMEOUT;
                if gone && cancel {
                    continue; // its client has gone: no work for it
                }
                if !gone {
                    done[i] = true;
                    run.good[sec] += 1.0;
                    tokens = (tokens + 0.1).min(10.0);
                }
                break; // one attempt a tick, answered or wasted
            }
        }
        // Attempts whose second ran out at the end of this tick.
        let from = sent.partition_point(|s| s.0 + TIMEOUT < tick + 1);
        let to = sent.partition_point(|s| s.0 + TIMEOUT <= tick + 1);
        for i in from..to {
            if done[i] {
                continue;
            }
            tokens = (tokens - 1.0).max(0.0);
            let n = sent[i].1;
            if n >= ATTEMPTS || (retry == Retry::Budget && tokens <= 5.0) {
                continue;
            }
            let base = TIMEOUT << (n - 1);
            let wait = match retry {
                Retry::AtOnce | Retry::Budget => 0,
                Retry::Backoff => base,
                Retry::Jitter => (rng.next() * (base + 1) as f64) as usize,
            };
            due[tick + 1 + wait].push(n + 1);
        }
        if tick % 10 == 9 {
            run.queue[sec] = queue.len();
        }
    }
    run
}

/// `queue-retry`: clients that retry, against a server down for a while.
pub struct Retries {
    retry: usize,
    cancel: bool,
    down: u32,
    run: Retried,
}

impl Retries {
    pub fn new(spec: &FigureSpec) -> Self {
        let retry = match spec.text("retry", "atonce") {
            "backoff" => 1,
            "jitter" => 2,
            "budget" => 3,
            _ => 0,
        };
        let mut f = Self {
            retry,
            cancel: spec.flag("cancel"),
            down: stop(spec.number("down", 10.0), 1, 20),
            run: retried(Retry::AtOnce, false, 0, 1),
        };
        f.run = f.simulate();
        f
    }

    fn policy(&self) -> Retry {
        [Retry::AtOnce, Retry::Backoff, Retry::Jitter, Retry::Budget][self.retry]
    }

    fn simulate(&self) -> Retried {
        retried(self.policy(), self.cancel, self.down as usize, 7)
    }

    pub fn run(&self) -> &Retried {
        &self.run
    }
}

impl Figure for Retries {
    fn size(&self) -> (u32, u32) {
        (400, 260)
    }

    fn draw(&self) -> String {
        let r = &self.run;
        let span = (TICKS / 10) as f64;
        let mut svg = Svg::new();
        let (a, b) = (
            DOWN_FROM as f64 / 10.0,
            DOWN_FROM as f64 / 10.0 + f64::from(self.down),
        );
        svg.rect(
            (tx(a, span), 22.0, tx(b, span) - tx(a, span), 188.0),
            0.0,
            "lf-soft",
        );
        svg.text((tx(a, span), 16.0), "lf-small", "server down");
        let band = (30.0, 210.0);
        let max = 30.0;
        let y = |v: f64| band.1 - (band.1 - band.0) * (v / max).min(1.0);
        for v in [0.0, 10.0, 20.0, 30.0] {
            svg.text(
                (X0 - 4.0, y(v) + 4.0),
                "lf-end lf-small lf-muted",
                &tidy(v, 0),
            );
        }
        svg.line((X0, y(10.0)), (X1, y(10.0)), "lf-rule lf-dash");
        svg.text(
            (X1, y(10.0) - 4.0),
            "lf-end lf-small lf-muted",
            "capacity: 10 a second",
        );
        svg.path(
            &steps(&r.new, span, band, max),
            "lf-none lf-line lf-thin lf-dash",
        );
        svg.path(
            &steps(&r.offered, span, band, max),
            "lf-none lf-line lf-thin",
        );
        svg.path(&steps(&r.good, span, band, max), "lf-none lf-good-line");
        time_axis(&mut svg, band.1, span, 30.0);
        let ly = 248.0;
        svg.line(
            (X0, ly - 4.0),
            (X0 + 18.0, ly - 4.0),
            "lf-line lf-thin lf-dash",
        );
        svg.text((X0 + 22.0, ly), "lf-small", "new");
        svg.line(
            (X0 + 64.0, ly - 4.0),
            (X0 + 82.0, ly - 4.0),
            "lf-line lf-thin",
        );
        svg.text((X0 + 86.0, ly), "lf-small", "sent, with retries");
        svg.line(
            (X0 + 204.0, ly - 4.0),
            (X0 + 222.0, ly - 4.0),
            "lf-good-line",
        );
        svg.text((X0 + 226.0, ly), "lf-small", "answered in time");
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("retry", "Retries", &RETRY_NAMES, self.retry),
            toggle("cancel", "Server skips abandoned attempts", self.cancel),
            slider(
                "down",
                "Server down for",
                (1.0, 20.0, 1.0),
                f64::from(self.down),
                format!("{} s", self.down),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.picked("retry") {
            self.retry = p.min(3);
        } else if action.pressed() == Some("cancel") {
            self.cancel = !self.cancel;
        } else if let Some(v) = action.set("down") {
            self.down = stop(v, 1, 20);
        } else {
            return;
        }
        self.run = self.simulate();
    }

    fn readout(&self) -> String {
        let r = &self.run;
        let n = r.new.len();
        let offered: f64 = r.offered[n - 20..].iter().sum::<f64>() / 20.0;
        let new: f64 = r.new[n - 20..].iter().sum::<f64>() / 20.0;
        let good: f64 = r.good[n - 20..].iter().sum::<f64>() / 20.0;
        format!(
            "{} retries{}, server down for {} s: over the last 20 s the clients sent {} attempts a second for {} new requests a second, {} a second were answered in time, and {} were waiting at the end; the server {}.",
            RETRY_NAMES[self.retry],
            if self.cancel {
                ", abandoned attempts skipped"
            } else {
                ""
            },
            self.down,
            tidy(offered, 1),
            tidy(new, 1),
            tidy(good, 1),
            count(r.queue[n - 1]),
            if r.recovered() {
                "has recovered"
            } else {
                "has not recovered"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "recovered" => flag(want, self.run.recovered()),
            "cancel" => flag(want, self.cancel),
            "down" => is(want, self.down as usize),
            "retry" => RETRY_NAMES[self.retry].eq_ignore_ascii_case(want),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table `queues.rs` printed, made again from this file's code.
    fn table() -> String {
        let arrive = arrivals(8.0, 16.0, 30.0, 20.0, 42);
        let mut out = format!(
            "{} requests in 120 s (seed 42): 8 a second, 16 a second from 30 s to 50 s;\nservice 0.1 s (10 a second), timeout 5 s; rates over the 120 s\npolicy          served/s  good/s  refused  dropped  p99 (s)  most waiting  in time from",
            arrive.len()
        );
        for (n, p) in [
            ("unbounded FIFO", Policy::Unbounded),
            ("bounded at 40", Policy::Bounded(40)),
            ("deadlines", Policy::Deadline),
            ("LIFO", Policy::Lifo),
        ] {
            let o = outcome(&serve(&arrive, p), 50.0);
            out.push_str(&format!(
                "\n{n:<14} {:>9.2} {:>7.2} {:>8} {:>8} {:>8.2} {:>13}  {}",
                o.served as f64 / 120.0,
                o.good as f64 / 120.0,
                o.refused,
                o.dropped,
                o.p99,
                o.peak,
                o.recovery
                    .map_or("never".to_owned(), |r| format!("+{r:.1} s"))
            ));
        }
        out
    }

    #[test]
    fn the_run_is_this_files_server() {
        assert_eq!(table(), RUN);
    }

    #[test]
    fn the_unbounded_queue_drains_slowly_and_the_rest_recover() {
        let mut f = Overload::new(&fig("queue-overload"));
        let o = f.outcome().clone();
        assert!(!f.reached("recover10=1"));
        assert_eq!(o.served, o.arrived, "everything is served, late or not");
        let drained = o.drained.unwrap();
        assert!((50.0..65.0).contains(&drained), "{drained}");
        assert!(o.recovery.unwrap() > 15.0);
        // Goodput falls to zero while the server is busy.
        assert!(o.rate_good[45..55].contains(&0.0));
        assert!(o.rate_out[45..55].iter().all(|s| *s >= 9.0));
        for p in 1..4 {
            f.act(&Action::Pick("policy".into(), p));
            assert!(f.reached("recover10=1"), "policy {p}");
        }
        // A long late burst leaves the unbounded queue unrecovered.
        let mut g = Overload::new(&fig("queue-overload").set("start", 60).set("len", 40));
        assert!(g.outcome().recovery.is_none());
        assert!(g.readout().contains("did not recover"));
        g.act(&Action::Set("bound".into(), 7.0));
        assert!(g.draw().contains("waiting"));
    }

    #[test]
    fn the_best_bound_is_forty_nine() {
        let mut f = Overload::new(&fig("queue-overload").set("policy", "bounded"));
        assert!(!f.reached("policy=bounded&best=1"));
        assert!(f.reached("late=0"));
        f.act(&Action::Set("bound".into(), 49.0));
        assert!(f.reached("policy=bounded&best=1"));
        f.act(&Action::Set("bound".into(), 50.0));
        assert!(!f.reached("late=0"));
        assert!(f.draw().contains("bound 50"));
        let o = f.outcome();
        assert!(o.p99 > DEADLINE);
    }

    #[test]
    fn deadlines_serve_only_in_time_and_lifo_serves_late_ones_last() {
        let arrive = arrivals(BASE, BURST, 30.0, 20.0, SEED);
        let d = serve(&arrive, Policy::Deadline);
        assert!(d.iter().filter(|f| f.start.is_some()).all(Fate::good));
        let l = outcome(&serve(&arrive, Policy::Lifo), 50.0);
        assert!(l.p99 > 30.0 && l.good > 1000);
    }

    #[test]
    fn tokens_overflow_by_count_and_fit_by_tokens() {
        let mut f = Tokens::new(&fig("queue-tokens"));
        assert_eq!(f.by_count(), (8, 8 * 650));
        assert_eq!(f.by_tokens(), (12, 12 * 650));
        assert!(!f.reached("countover=1&tokens6=1"));
        for i in 4..8 {
            f.act(&Action::Hit(format!("req:{i}")));
        }
        assert!(f.reached("countover=1&tokens6=1"));
        assert_eq!(f.by_count(), (8, 18_600));
        assert_eq!(f.by_tokens(), (7, 14_600));
        assert!(f.draw().contains("over"));
        let first = Tokens::new(&fig("queue-tokens").set("mix", "LLLLSSSS"));
        assert_eq!(first.by_tokens().0, 4);
        assert!(!first.reached("tokens6=1"));
        let mut g = Tokens::new(&fig("queue-tokens"));
        g.act(&Action::Press("long".into()));
        assert!(!g.reached("alllong=1&safe=1"));
        g.act(&Action::Set("limit".into(), 4.0));
        assert!(g.reached("alllong=1&safe=1&limit=4"));
        g.act(&Action::Set("limit".into(), 3.0));
        assert!(!g.reached("safe=1"));
        assert!(g.readout().contains("12 of 12 long"));
    }

    #[test]
    fn the_bucket_admits_its_burst_then_its_rate() {
        let mut b = Bucket::new(2.0, 5.0);
        assert_eq!((0..20).filter(|_| b.admit(0.0)).count(), 5);
        assert_eq!(
            (10..=100).filter(|i| b.admit(f64::from(*i) / 10.0)).count(),
            20
        );
        let mut f = BucketFig::new(&fig("queue-bucket").set("pattern", "burst"));
        assert_eq!(f.admitted(), 5);
        assert!(!f.reached("pattern=burst&admitted=25&burst=25"));
        f.act(&Action::Set("burst".into(), 24.0));
        assert_eq!(f.admitted(), 24);
        f.act(&Action::Set("burst".into(), 25.0));
        assert!(f.reached("pattern=burst&admitted=25&burst=25"));
        let steady = BucketFig::new(
            &fig("queue-bucket")
                .set("pattern", "steady")
                .set("rate", 4)
                .set("burst", 21),
        );
        assert!(steady.reached("admitted=100"));
        let start = BucketFig::new(&fig("queue-bucket"));
        assert_eq!(start.admitted(), 25);
        assert!(start.readout().contains("25 of 50"));
        assert!(start.draw().contains("tokens in the bucket"));
    }

    #[test]
    fn the_questions_add_up() {
        let a = steady_admitted(ADMIT.0, ADMIT.1, ADMIT.2, ADMIT.3);
        let rough = ADMIT.1 + ADMIT.0 * f64::from(ADMIT.3);
        assert!((a as f64 - rough).abs() <= 2.0, "{a}");
        assert_eq!(LAYERS.1.pow(LAYERS.0), 27);
        let (burst, cap, base, len) = DRAIN;
        assert_eq!((burst - cap) * len / (cap - base), 60.0);
    }

    #[test]
    fn retries_hold_the_server_down_unless_budgeted_or_cancelled() {
        let mut f = Retries::new(&fig("queue-retry"));
        let r = f.run().clone();
        // Healthy before the outage.
        let good: f64 = r.good[2..20].iter().sum();
        let new: f64 = r.new[2..20].iter().sum();
        assert!(good >= 0.95 * new, "{good} {new}");
        assert!(!f.reached("down=10&cancel=0&recovered=1"));
        for p in [1, 2] {
            f.act(&Action::Pick("retry".into(), p));
            assert!(!f.run().recovered(), "policy {p}");
        }
        f.act(&Action::Pick("retry".into(), 3));
        assert!(f.reached("down=10&cancel=0&recovered=1"));
        for down in [1, 20] {
            let b = Retries::new(&fig("queue-retry").set("retry", "budget").set("down", down));
            assert!(b.run().recovered(), "{down}");
        }
        let short = |retry: &str, down: u32| {
            Retries::new(&fig("queue-retry").set("retry", retry).set("down", down))
                .run()
                .recovered()
        };
        assert!(short("atonce", 1) && short("backoff", 1) && short("jitter", 1));
        assert!(!short("atonce", 2) && short("backoff", 2) && short("jitter", 2));
        assert!(!short("backoff", 3) && !short("jitter", 3));
        let mut c = Retries::new(&fig("queue-retry").set("down", 20));
        c.act(&Action::Press("cancel".into()));
        assert!(c.run().recovered());
        assert!(c.readout().contains("has recovered"));
        assert!(c.draw().contains("server down"));
    }
}
