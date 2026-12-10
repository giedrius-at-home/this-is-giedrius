//! The course's build: a reliable transport over UDP, then RDMA.
//!
//! The starter crate and its tests are in `learn/builds/reliable-udp`, and
//! a reference solution that proves the tests can pass is in
//! `learn/builds/.reference/reliable-udp`.

use learn_types::{Build, Measure, Milestone};

/// Whether the build is written (the course shows it once it is).
pub const READY: bool = true;

pub fn project() -> Build {
    Build {
        id: "rudp".to_owned(),
        title: "A reliable transport over UDP, then RDMA".to_owned(),
        about: "Write a reliable byte stream over UDP from the RFCs, with your own wire format and checksum, a sliding window, SACK, RFC 6298's timer, flow control, Reno and CUBIC, tested in virtual time against a simulated lossy link and measured against Mathis's model and the kernel's TCP, then optionally move the same file with RDMA WRITE over soft RoCE.".to_owned(),
        brief: BRIEF.to_owned(),
        path: "learn/builds/reliable-udp".to_owned(),
        milestones: milestones(),
        measures: vec![
            measure(
                "goodput",
                "Goodput in the simulator at 100 Mb/s and an RTT of 40 ms, from 0.05% to 5% loss: go-back-N, SACK with Reno and SACK with CUBIC, beside Mathis's model",
                "Mb/s",
                false,
            ),
            measure(
                "retransmit",
                "The bytes sent again in the same runs, as a share of the file, at each loss rate",
                "% of file",
                true,
            ),
            measure(
                "loopback",
                "4 MiB over a real UDP socket on 127.0.0.1 with 5 ms added each way, at 0, 0.1%, 1% and 5% injected loss, beside the kernel's TCP, which you measure with iperf3 on your own machine",
                "Mb/s",
                false,
            ),
            measure(
                "regain",
                "The time Reno and CUBIC take to regain their window after one loss, at an RTT of 100 ms",
                "s",
                true,
            ),
            measure(
                "rdma",
                "Optional: the target's CPU time to receive the same file by RDMA WRITE and by your transport",
                "s CPU",
                true,
            ),
        ],
        ..Build::default()
    }
}

const BRIEF: &str = "You are going to write, from the standards, what the kernel's TCP does for every connection you open.

A **reliable transport** in Rust over UDP, with nothing but the standard library. Your own **wire format**, 24 bytes of header fixed to the byte, sealed with the Internet checksum of RFC 1071. A **sliding window** with cumulative acknowledgements, then **selective acknowledgements** as RFC 2018 gives them, so that a loss costs a segment and not a window. The **retransmission timer** of RFC 6298, with Karn's rule and the backoff. **Flow control**, the receiver's window and the zero-window probe of RFC 9293. **Congestion control** behind one trait: **Reno** by RFC 5681, then **CUBIC** by RFC 9438. And at the end the real thing, a file over a `UdpSocket` with loss and delay injected in your own code.

The sender and the receiver are state machines that never read a clock or touch a socket, so the tests run them over a simulated link that loses, duplicates, reorders, delays and damages datagrams, in virtual time: a minute of a lossy link in a fraction of a second, and the same answer on every machine.

Part two is optional and not tested: the same file moved by RDMA WRITE on a reliable-connected queue pair, over software RoCE on two Linux machines of your own, and the target's CPU time set beside your transport's.

It is about 1 000 lines of Rust for you, in one crate with no dependencies. It was built and tested with Rust 1.99.1; the let chains in the given code need 1.88 or later.

**Why it is worth building**

Every distributed training job, every storage system and every service you will tune stands on a transport, and its settings, `tcp_rmem`, `rto_min`, `net.ipv4.tcp_congestion_control`, a retransmission count in `ss -ti`, are parts of this build. After it each is a line of code you wrote and a number you measured. It is also the way into RDMA: once you have written the reliability yourself, you can say exactly what the NIC takes off the CPU.

Every lesson of the course has its place in it. *Frames, packets, segments: the layers with real bytes* is milestone 1, the header and the checksum. *TCP: reliability and congestion control* is milestones 2 to 7, down to the equations' numbers. *Where the kernel costs time: copies and interrupts* is milestone 8 and the gap to the kernel's TCP. *Measuring a network: latency, bandwidth, jitter* is the measures. *RDMA: bypassing the kernel* and *InfiniBand and RoCE* are part two, and the lab *From a handshake to soft RoCE* sets up its machines. *Topologies: fat tree, dragonfly, and why* is what the build leaves out, and a good paragraph for the write-up.

**How to start**

The starter is in this repository, in `learn/builds/reliable-udp`. Copy it into a new repository of your own, so that the build is yours from its first commit:

```bash
cp -r learn/builds/reliable-udp ~/code/reliable-udp
```

```bash
cd ~/code/reliable-udp && git init && cargo test --test m1_wire
```

Every test fails, each at the `todo!` of a function you have yet to write. `src/` holds the whole interface with its documentation, one module for each part; open `src/wire.rs` beside `tests/m1_wire.rs` and make the tests pass one at a time. The starter's `README.md` has the rest: why there is no clock, where the build is simpler than TCP, how the tests are written, how to run the program, and how to take the measurements, with the course's own numbers.

**The rules**

1. **Write it yourself.** Do not copy from a TCP stack, Linux's, smoltcp, quinn, lwIP or any other, and do not have an assistant write the code. Ask for an explanation of an error message or a piece of Rust, as you would ask a colleague. A build you did not write teaches you nothing and is worth nothing in a portfolio.
2. **The tests are the specification.** Do not change them. Take the milestones in order; each stands on the ones before it. A milestone is done when its command passes and all the earlier ones still do. Then tick it here.
3. **Predict, then measure, and record both here.** The goodput and the bytes sent again after milestone 7, the loopback after milestone 8, the regained window after milestone 7, and part two's CPU if you do it. Each with the number you predicted and a note saying how you got it.
4. **Publish it with a write-up.** Push the repository when all eight pass, write its README for a stranger (what it is, the header byte by byte, the table with your predictions beside it and the machine it is from, what it does not do), and enter its address here.

> The repository also holds a reference solution, in `learn/builds/.reference`. It is there to prove that the tests can pass. Do not open it before you have finished.

**Where it is simpler than TCP**

- **Its own header.** Version, flags (ACK and FIN only), a connection id, 32-bit sequence and acknowledgement numbers, a 32-bit window in bytes with no scaling, the payload's length and the checksum, then up to three SACK blocks. No ports, since UDP has them; no options; and the checksum covers the header and payload only, not a pseudo-header.
- **No handshake.** Both ends are given the same configuration: the connection id, the first sequence number, the MSS, whether SACK is on and the receive buffer. A real connection agrees these in its SYNs. The FIN still takes one sequence number, and there is no FIN-WAIT or TIME-WAIT: the sender sends its FIN alone once every byte is acknowledged, and stops waiting for the FIN's ACK after four expiries of its timer.
- **An ACK for every segment.** No delayed ACKs, so Mathis's constant is √(3/2), not √(3/4); and no limited transmit, RACK, tail loss probe, HyStart++ or timestamps.
- **SACK recovery inside Reno's window.** With SACK on, the holes are resent as Reno's inflated window allows, not by RFC 6675's count of the bytes in the pipe.
- **A simpler receive window.** Every ACK advertises the buffer less what is unread. RFC 9293 section 3.8.6.2.2 keeps the right edge fixed until it can move by the smaller of half the buffer and one MSS; the build uses that amount only to decide when to send a window update of its own. The sender takes the window of any ACK not older than the last, which is RFC 9293's SND.WL1 and SND.WL2 rule with the sequence number left out, since the receiver sends no data.
- **Its own choice where an RFC leaves one.** At cwnd = ssthresh Reno takes congestion avoidance, which RFC 5681 section 3.1 allows, and CUBIC slow start, which RFC 9438 section 4.10 requires. After the first SACK block, which RFC 2018 section 4 fixes, the receiver lists the recently reported blocks newest first, where the RFC allows any order. And without SACK only the first partial ACK of a fast recovery restarts the timer, the variant of NewReno that RFC 3782 called Impatient; with SACK every one does.
- **One floor on the RTO.** The library's floor is on the whole RTO, RFC 6298's 1 s by default, and the program uses 200 ms. Linux's 200 ms is a floor on the variance term, not on the total, as *TCP: reliability and congestion control* shows.

**The tests say right, not fast**

The tests drive your two ends through a simulator that the starter gives you: two links, one each way, that lose, duplicate and damage datagrams by a seeded generator, drop exactly the datagram a test names, add a delay spike, and queue at a rate. It reads the header of every datagram your sender sends at its fixed offsets, without your decoder, and counts the bytes sent again, the most bytes ever outstanding and any byte sent past the receiver's window, so a test asks the wire and not your own counters. Every constant a test asserts is worked out beside it from the RFC's text: equation 1's windows, rule 2.3's arithmetic, Figure 2's K.

**What to measure**

Measure with a release build, and note which machine. The program comes with the starter and stands on your library: it moves a file between two machines, runs both ends over 127.0.0.1, and takes the measurements in the simulator:

```bash
cargo build --release && alias rudp=target/release/rudp
```

```bash
rudp sim-goodput
```

The starter's `README.md` gives the command for each measure and the course's own numbers.

**Goodput and the bytes sent again against loss.** Predict from Mathis, Semke, Mahdavi and Ott (1997), rate ≈ (MSS / RTT) × √(3/2) / √p, where SACK lifts go-back-N, and where the model fails: a short file is mostly slow start, and at high loss the timer rules.

**Over a real socket.** Predict what a user-space loop with a copy each way costs against the kernel's TCP, and measure both: yours with `rudp loopback`, the kernel's with `iperf3`.

**Regaining the window.** One loss at an RTT of 100 ms. Predict Reno's time from the round trips it needs, one segment each, and CUBIC's from K = ∛(W_max × (1 − β) / C).

**Part two's CPU.** Predict which end of an RDMA WRITE uses more CPU, with soft RoCE and with a real NIC.";

fn milestones() -> Vec<Milestone> {
    vec![
        milestone(
            "m1_wire",
            "The wire format",
            "Write `Packet::encode` and `Packet::decode`, `ones_complement_sum`, `checksum`, `seq_lt` and `seq_le`. The header is 24 bytes, every field at a fixed offset in network byte order, followed by up to three SACK blocks of 8 bytes and the payload. The checksum is RFC 1071's: the one's complement of the one's complement sum of 16-bit words, an odd last byte padded on the right, the carries folded back in. A decoder answers every malformed datagram with a reason and never panics.

The tests take RFC 1071's own example, `00 01 f2 03 f4 f5 f6 f7`, which sums to `ddf2`, so its checksum is `220d`. They check every field's offset, round-trip 500 random packets, flip every single bit of a datagram and ask for `BadChecksum`, cut and lengthen it, change each field and reseal it, and throw 20 000 random datagrams at the decoder. Sequence numbers compare across the wrap at 2³².

Afterwards you can read a header from a hex dump and say why a flipped bit never gets through. This is *Frames, packets, segments: the layers with real bytes*: the checksum IP, UDP and TCP share, and a header you laid out yourself.",
        ),
        milestone(
            "m2_window",
            "A sliding window",
            "Write `Sender`, `Receiver` and `cc::Fixed`, without SACK: go-back-N. The sender cuts the stream into segments of one MSS, keeps a window of them outstanding, slides it on with each cumulative ACK and sends the FIN last. The receiver delivers in order, throws away what is out of order, and acknowledges every segment with the next byte it wants. The sender needs its timer already, so write the simplest `RtoEstimator` that works, one fixed RTO; milestone 4 makes it RFC 6298's.

The tests send 250 segments over a clean link and ask for 250 ACKs and no resend. Then the stream must arrive intact, byte for byte, over a link that loses 5%, duplicates 2% and damages 1%, for every one of eight seeds, with the sequence numbers wrapping past 2³², and the wire must never show more outstanding than the window.

Afterwards you have a transport that is correct and slow, and you can say why. This is the cumulative acknowledgement of *TCP: reliability and congestion control*: one number that says everything before it has arrived.",
        ),
        milestone(
            "m3_sack",
            "Selective acknowledgements",
            "Turn SACK on. The receiver keeps what arrives out of order and reports it in up to three blocks, the block that holds the segment just arrived first, then the blocks it reported most recently, as RFC 2018 section 4 says. The sender marks what the blocks cover and resends only the holes, lowest first.

The tests play RFC 2018's three examples of section 7 block for block. Then three segments are lost from a flight of twenty: with SACK exactly those three are sent again, in order, with one fast retransmit and no timeout; without it, at least fifteen. On a lossy link SACK resends less than a quarter of what go-back-N does. After a timeout the sender forgets what the SACKs said, as RFC 2018 section 5 asks, and sends those segments again.

Afterwards you know why every modern TCP asks for SACK in its SYN. This is the SACK of *TCP: reliability and congestion control*.",
        ),
        milestone(
            "m4_rto",
            "The retransmission timer",
            "Write `RtoEstimator` and the sender's timer by RFC 6298. The first sample sets SRTT and RTTVAR by rule 2.2; each later one updates RTTVAR before SRTT by rule 2.3; the RTO is SRTT plus the greater of the clock's granularity and 4 × RTTVAR, between a least and a greatest of at least 60 s. The timer starts with a send, restarts on an ACK of new data and stops when all is acknowledged; when it fires, the earliest segment goes again and the RTO doubles. Karn's rule takes no sample from a segment that was sent twice.

The tests work rule 2.3 out by hand: samples of 100 and then 120 ms give RTTVAR 42.5 ms, SRTT 102.5 ms and an RTO of 272.5 ms, in whole microseconds. The backoff doubles to the greatest and stays there; a new sample brings it back. A delay spike of 1.5 s costs exactly three resends and three expiries, not a storm.

Afterwards you can read `rto:` in `ss -ti` and say where the number came from. This is the timer and Karn's rule of *TCP: reliability and congestion control*.",
        ),
        milestone(
            "m5_flow",
            "Flow control",
            "The receiver's window is its buffer less what the application has not read, sent with every ACK. When reading opens it far enough, the receiver sends a window update; the sender never sends past the window, and waits rather than send a silly small segment. A zero window is probed one byte at a time, after an RTO and then ever more slowly, as RFC 9293 section 3.8.6.1 asks.

The tests stall the reader until the window closes, and ask that the probes reopen it; then they drop the window update itself, and the next probe must repair it. A slow reader with a 32 KiB buffer sets the pace, and the wire never shows a byte past the window. The receiver holds nothing out of order beyond its window either, and three ACKs of a zero window are not taken for duplicates.

Afterwards you know what a zero window in a capture means, and why a slow consumer slows the producer rather than losing data. This is the receive window of *TCP: reliability and congestion control*.",
        ),
        milestone(
            "m6_reno",
            "Reno",
            "Write `cc::Reno` by RFC 5681, behind the trait `CongestionControl`: the initial window of equation 1, slow start by equation 2, congestion avoidance by equation 3, fast retransmit on the third duplicate ACK with ssthresh by equation 4 and the window inflated by three segments, and one segment after a timeout. Recovery is NewReno's, RFC 6582 section 3.2 step 3: a partial ACK, one that does not reach `recover`, deflates the window by what it acknowledged and adds one segment back if that was at least one, resends the next hole at once and keeps the sender in fast recovery; the full ACK ends it with cwnd = ssthresh.

The tests check the equations with the lesson's numbers: a flight of 40 segments gives ssthresh 20 and a window of 23. Slow start doubles the window each round trip; the second duplicate ACK starts nothing and the third does; an ACK that changes the window is not a duplicate. With two segments lost from one window, the partial ACK resends the second at once, with no timeout. Over a bottleneck Reno repairs its losses with fast retransmits, not the timer, and two flows converge to a fair share.

Afterwards you can predict the saw-tooth of a flow before you plot it. This is Reno in *TCP: reliability and congestion control*.",
        ),
        milestone(
            "m7_cubic",
            "CUBIC",
            "Write `Cubic` by RFC 9438 section 4, behind the same trait: C = 0.4 and β = 0.7, K and W_cubic of Figures 1 and 2, the Reno-friendly estimate with α = 3 × (1 − β) / (1 + β), the target held to 1.5 times the window, fast convergence, and a start over with K = 0 after a timeout. Slow start goes on while cwnd is no more than ssthresh, as section 4.10 says it MUST, so at cwnd = ssthresh too, where Reno takes congestion avoidance.

The tests take W_max = 100 and a window of 70 after the cut: K = ∛75 = 4.217 s, and the window at stated times after a loss is checked to a tolerance against an independent model. At a short round trip the Reno-friendly estimate rules. After a loss at 300 segments and 100 ms, Reno needs 17.2 s to regain its window and CUBIC 6.2 s, near K = ∛225 = 6.08 s. On a long lossy path CUBIC moves more than Reno.

Afterwards you can say why Linux made CUBIC its default and when it makes no difference. This is CUBIC in *TCP: reliability and congestion control*.",
        ),
        milestone(
            "m8_udp",
            "Over a real socket",
            "Write `net::send_file`, `net::recv_file` and the `Injector`. The same sender and receiver now run on a `UdpSocket` with a real clock: each loop waits on the socket until the timer the state machine asked for, feeds it what arrived and sends what it gives. The injector drops datagrams by a seeded generator and holds the rest for a delay, in your own code, so a lossy path needs no root.

The end needs care with no FIN-WAIT or TIME-WAIT. The sender closes only once every byte is acknowledged, so its FIN goes alone and it knows the receiver has the whole file; then it stops waiting for the FIN's ACK after four expiries of its timer. The receiver stays until nothing has come for its linger, the longer of a second and two and a half times the least RTO, so that it can answer the FIN's first two resends.

The tests check the injector's drops and timing, then move a file across 127.0.0.1, first clean and then with 2% of the datagrams dropped and 5 ms added each way, and the digests must match. Three more drop the ACK of the FIN, once, twice and every time, with the injector's `dropping`: the resent FIN must be answered, from a linger counted from the last datagram, and a sender that never hears must stop after its four expiries, not wait out the ten seconds of silence. Without a socket to bind, in a sandbox, the test says so in one line and passes.

Afterwards you have a program that moves a file between two machines, and its numbers to set beside the kernel's. This is *Where the kernel costs time: copies and interrupts*: every datagram a system call and a copy, which the measures make visible.",
        ),
    ]
}

fn milestone(id: &str, title: &str, body: &str) -> Milestone {
    Milestone {
        id: id.to_owned(),
        title: title.to_owned(),
        body: body.to_owned(),
        check: format!("cargo test --test {id}"),
        done_at: String::new(),
    }
}

fn measure(id: &str, label: &str, unit: &str, lower_is_better: bool) -> Measure {
    Measure {
        id: id.to_owned(),
        label: label.to_owned(),
        unit: unit.to_owned(),
        lower_is_better,
        entries: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use super::*;

    /// The starter crate, found from this crate's own folder.
    fn starter(build: &Build) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(&build.path)
    }

    fn reference() -> PathBuf {
        starter(&project()).join("../.reference/reliable-udp")
    }

    /// The library's modules, which the starter leaves to write.
    const SOURCES: [&str; 8] = [
        "lib.rs",
        "wire.rs",
        "rto.rs",
        "cc.rs",
        "cubic.rs",
        "sender.rs",
        "receiver.rs",
        "net.rs",
    ];

    /// The modules the starter gives finished, the same in both.
    const GIVEN: [&str; 6] = [
        "time.rs",
        "rng.rs",
        "config.rs",
        "link.rs",
        "sim.rs",
        "digest.rs",
    ];

    #[test]
    fn the_build_is_well_formed() {
        let build = project();
        assert_eq!(build.id, "rudp");
        assert_eq!(build.title, "A reliable transport over UDP, then RDMA");
        assert!(!build.about.is_empty() && !build.brief.is_empty());
        assert!(
            build.about.matches(". ").count() == 0 && build.about.ends_with('.'),
            "the build is described in one sentence"
        );
        // What the owner does is the app's to fill in.
        assert!(build.course.is_empty() && build.course_title.is_empty());
        assert!(build.published.is_empty());

        let starter = starter(&build);
        for file in [
            "Cargo.toml",
            "Cargo.lock",
            ".gitignore",
            "README.md",
            "src/main.rs",
            "tests/common/mod.rs",
            "rdma/README.md",
            "rdma/rdma_write.c",
        ] {
            assert!(starter.join(file).is_file(), "the starter has no {file}");
        }
        for file in SOURCES.iter().chain(&GIVEN) {
            assert!(
                starter.join("src").join(file).is_file(),
                "the starter has no src/{file}"
            );
        }

        assert_eq!(build.milestones.len(), 8);
        let mut ids = BTreeSet::new();
        for (at, milestone) in build.milestones.iter().enumerate() {
            let id = &milestone.id;
            assert!(ids.insert(id), "{id} is there twice");
            assert!(!milestone.title.is_empty(), "{id} has no title");
            assert!(!milestone.body.is_empty(), "{id} says nothing");
            assert!(milestone.done_at.is_empty(), "{id} is ticked");
            let test = milestone
                .check
                .strip_prefix("cargo test --test ")
                .unwrap_or_else(|| panic!("{id}: its check runs no test file"));
            assert!(
                test.starts_with(&format!("m{}_", at + 1)),
                "{id} is out of order"
            );
            assert!(
                starter.join("tests").join(format!("{test}.rs")).is_file(),
                "{id}: the starter has no tests/{test}.rs"
            );
            // Each milestone names the lesson it stands on.
            assert!(
                milestone.body.contains('*') && milestone.body.contains("This is"),
                "{id} does not say which lesson it applies"
            );
        }

        // And no test file is left without a milestone.
        let test_files = std::fs::read_dir(starter.join("tests"))
            .expect("the starter's tests")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|e| e == "rs"))
            .count();
        assert_eq!(test_files, build.milestones.len());
    }

    #[test]
    fn the_measures_are_well_formed() {
        let build = project();
        let mut ids = BTreeSet::new();
        for measure in &build.measures {
            assert!(ids.insert(&measure.id), "{} is there twice", measure.id);
            assert!(!measure.label.is_empty() && !measure.unit.is_empty());
            assert!(measure.entries.is_empty());
        }
        let ids: Vec<_> = build.measures.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["goodput", "retransmit", "loopback", "regain", "rdma"]);
        // A rate is better higher; a share resent, a time and CPU lower.
        for measure in &build.measures {
            assert_eq!(
                measure.lower_is_better,
                !matches!(measure.id.as_str(), "goodput" | "loopback"),
                "{}",
                measure.id
            );
        }
        // Part two is optional, and its measure says so.
        assert!(build.measures[4].label.starts_with("Optional:"));

        // The commands the README runs are the ones the course ran, and
        // the program's defaults are the settings the labels give.
        let readme = std::fs::read_to_string(starter(&build).join("README.md")).expect("README.md");
        for command in [
            "rudp sim-goodput\n",
            "for l in 0 0.001 0.01 0.05; do rudp loopback --mib 4 --loss $l --delay-ms 5; done",
            "rudp sim-recover\n",
            "alias rudp=target/release/rudp",
        ] {
            assert!(
                readme.contains(command),
                "the README does not run {command:?}"
            );
        }
        assert!(
            !readme.contains("@@"),
            "a placeholder is left in the README"
        );
        let main = std::fs::read_to_string(starter(&build).join("src/main.rs")).expect("main.rs");
        for default in [
            "rudp sim-goodput [--rtt-ms 40] [--rate-mbit 100] [--mib 4] [--seeds 3]",
            "rudp sim-recover [--rtt-ms 100] [--window 100] [--mib 48]",
        ] {
            assert!(main.contains(default), "main.rs does not say {default:?}");
        }
        assert!(
            build.measures[0]
                .label
                .contains("100 Mb/s and an RTT of 40 ms")
        );
        assert!(build.measures[3].label.contains("an RTT of 100 ms"));
        assert!(
            build.measures[2].label.contains("4 MiB")
                && build.measures[2].label.contains("5 ms added each way")
        );
        // The measures that run over a socket stay on loopback unless told
        // otherwise, and nothing writes to /tmp.
        assert!(!main.contains("/tmp") && !main.contains("temp_dir"));
        let rdma = std::fs::read_to_string(starter(&build).join("rdma/README.md"))
            .expect("rdma/README.md");
        assert!(rdma.contains("(optional, not tested)"));
    }

    /// The starter's every body is still to write, and the reference's
    /// none.
    #[test]
    fn the_starter_is_all_todo_and_the_reference_has_none() {
        let starter = starter(&project());
        let reference = reference();
        let read = |root: &Path, file: &str| {
            std::fs::read_to_string(root.join("src").join(file))
                .unwrap_or_else(|_| panic!("src/{file} is missing"))
        };
        let mut todos = 0;
        for file in SOURCES {
            todos += read(&starter, file).matches("todo!()").count();
            assert!(
                !read(&reference, file).contains("todo!"),
                "the reference's src/{file} is not finished"
            );
            // The documentation is the specification, and it is the same
            // in both: every line of it in the starter is in the
            // reference too.
            let documented = read(&reference, file);
            for line in read(&starter, file).lines() {
                let line = line.trim();
                if line.starts_with("///") || line.starts_with("//!") {
                    assert!(
                        documented.contains(line),
                        "src/{file}: the reference does not say {line:?}"
                    );
                }
            }
        }
        assert_eq!(todos, 92, "the bodies left to write");
        // The finished modules are finished in both.
        for file in GIVEN {
            assert!(
                read(&starter, file) == read(&reference, file),
                "src/{file} differs between the starter and the reference"
            );
            assert!(read(&starter, file).starts_with("//! GIVEN"));
        }
        // No unsafe code, in either.
        for file in SOURCES.iter().chain(&GIVEN).chain(&["main.rs"]) {
            for root in [&starter, &reference] {
                assert!(
                    !read(root, file).contains("unsafe {"),
                    "src/{file} has unsafe code"
                );
            }
        }
        for root in [&starter, &reference] {
            let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
            assert!(manifest.contains("unsafe_code = \"forbid\""));
            assert!(manifest.contains("edition = \"2024\""));
            assert!(manifest.contains("[workspace]"));
            assert!(manifest.contains("[dependencies]\n\n"), "no dependencies");
        }
    }

    /// The reference solution runs the starter's own tests, program and
    /// part two: its copies of them are the same, byte for byte.
    #[test]
    fn the_reference_is_tested_by_the_starters_tests() {
        let starter = starter(&project());
        let reference = reference();
        let mut compared = 0;
        for folder in ["tests", "tests/common", "rdma"] {
            let names = |root: &Path| -> BTreeSet<String> {
                std::fs::read_dir(root.join(folder))
                    .unwrap_or_else(|_| panic!("{folder} is missing"))
                    .filter_map(Result::ok)
                    .filter(|entry| entry.path().is_file())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .collect()
            };
            let files = names(&starter);
            assert_eq!(files, names(&reference), "{folder} holds other files");
            for file in files {
                let read = |root: &Path| {
                    std::fs::read(root.join(folder).join(&file)).expect("a file just listed")
                };
                assert!(
                    read(&starter) == read(&reference),
                    "{folder}/{file} differs between the starter and the reference"
                );
                compared += 1;
            }
        }
        // Eight milestones and their helpers, and part two's two files.
        assert_eq!(compared, 11);
        for file in ["src/main.rs", "Cargo.toml", "Cargo.lock", ".gitignore"] {
            assert!(
                std::fs::read(starter.join(file)).unwrap()
                    == std::fs::read(reference.join(file)).unwrap(),
                "{file} differs between the starter and the reference"
            );
        }
    }

    #[test]
    fn the_text_keeps_the_rules() {
        let build = project();
        let mut texts = vec![&build.title, &build.about, &build.brief];
        for milestone in &build.milestones {
            texts.extend([&milestone.title, &milestone.body]);
        }
        for measure in &build.measures {
            texts.push(&measure.label);
        }
        for text in texts {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.lines().any(|line| line.starts_with('#')),
                "a heading in: {text}"
            );
            assert!(
                text.matches("```").count().is_multiple_of(2),
                "a code block is left open in: {text}"
            );
        }
        // The brief names what it must: the starter, the first command,
        // the program, the four rules, the lessons, where the build is
        // simpler than TCP, Mathis's model, and the reference to leave
        // alone.
        for needed in [
            "learn/builds/reliable-udp",
            "cargo test --test m1_wire",
            "cargo build --release && alias rudp=target/release/rudp",
            "**Write it yourself.**",
            "**The tests are the specification.**",
            "**Predict, then measure, and record both here.**",
            "**Publish it with a write-up.**",
            "**Its own header.**",
            "**No handshake.**",
            "**An ACK for every segment.**",
            "**One floor on the RTO.**",
            "**SACK recovery inside Reno's window.**",
            "**A simpler receive window.**",
            "**Its own choice where an RFC leaves one.**",
            "Mathis, Semke, Mahdavi and Ott (1997), rate ≈ (MSS / RTT) × √(3/2) / √p",
            "*Frames, packets, segments: the layers with real bytes*",
            "*TCP: reliability and congestion control*",
            "*Where the kernel costs time: copies and interrupts*",
            "*RDMA: bypassing the kernel*",
            "*InfiniBand and RoCE*",
            "*Topologies: fat tree, dragonfly, and why*",
            "*Measuring a network: latency, bandwidth, jitter*",
            "*From a handshake to soft RoCE*",
            ".reference",
        ] {
            assert!(
                build.brief.contains(needed),
                "the brief leaves out {needed}"
            );
        }
        // The lesson on TCP says Linux floors the variance term; the brief
        // must not say otherwise.
        assert!(
            build
                .brief
                .contains("a floor on the variance term, not on the total")
        );
        // Every lesson the page names is a lesson of the course (or one of
        // its topics).
        let mut titles: Vec<String> = Vec::new();
        for course in crate::map::stages().into_iter().flat_map(|s| s.courses) {
            if course.id == "networks" {
                titles.extend(course.topics.iter().map(|t| (*t).to_owned()));
                titles.extend((course.lessons)().into_iter().map(|l| l.title));
            }
        }
        assert!(titles.iter().any(|t| t == "From a handshake to soft RoCE"));
        let mut named = Vec::new();
        for text in std::iter::once(&build.brief).chain(build.milestones.iter().map(|m| &m.body)) {
            for (at, piece) in text.split('*').enumerate() {
                // The pieces between single stars that are not bold.
                if at % 2 == 1
                    && !piece.is_empty()
                    && piece.chars().next().is_some_and(char::is_uppercase)
                    && !piece.ends_with('.')
                {
                    named.push(piece.to_owned());
                }
            }
        }
        assert!(named.len() >= 10, "the page names {} lessons", named.len());
        for name in named {
            assert!(
                titles.iter().any(|t| t == &name),
                "the page names a lesson {name:?} that the course does not have"
            );
        }
    }

    /// The numbers the page quotes are worked out from the RFCs here, and
    /// checked against the tests that assert them.
    #[test]
    fn the_numbers_in_the_text_are_right() {
        let build = project();
        let starter = starter(&build);
        let body = |at: usize| build.milestones[at].body.as_str();
        let read = |file: &str| std::fs::read_to_string(starter.join(file)).unwrap();

        // m1: RFC 1071 section 3's example. The 16-bit words 0001, f203,
        // f4f5 and f6f7 sum to 2ddf0; folding the carry gives ddf2, and
        // the checksum is its complement.
        let words: [u32; 4] = [0x0001, 0xf203, 0xf4f5, 0xf6f7];
        let sum: u32 = words.iter().sum();
        assert_eq!(sum, 0x2ddf0);
        let folded = (sum & 0xffff) + (sum >> 16);
        assert_eq!(folded, 0xddf2);
        assert_eq!(!(folded as u16), 0x220d);
        assert!(body(0).contains("which sums to `ddf2`, so its checksum is `220d`"));
        let m1 = read("tests/m1_wire.rs");
        assert!(m1.contains("0xddf2") && m1.contains("0x220d"));
        assert!(
            body(0).contains("round-trip 500 random packets") && m1.contains("for _ in 0..500")
        );
        assert!(body(0).contains("20 000 random datagrams") && m1.contains("for _ in 0..20_000"));
        assert!(read("src/wire.rs").contains("pub const HEADER_LEN: usize = 24;"));
        assert!(
            body(0).contains("The header is 24 bytes")
                && build.brief.contains("24 bytes of header")
        );
        assert!(read("src/wire.rs").contains("pub const MAX_SACK_BLOCKS: usize = 3;"));

        // m2: eight seeds of a link losing 5%, duplicating 2%, damaging 1%.
        let m2 = read("tests/m2_window.rs");
        assert!(
            body(1).contains("for every one of eight seeds") && m2.contains("for seed in 1..=8")
        );
        let common = read("tests/common/mod.rs");
        assert!(
            common.contains("loss: 0.05")
                && common.contains("duplicate: 0.02")
                && common.contains("corrupt: 0.01")
        );
        assert!(body(1).contains("loses 5%, duplicates 2% and damages 1%"));
        assert!(body(1).contains("send 250 segments over a clean link and ask for 250 ACKs"));

        // m3: three holes in a flight of twenty.
        let m3 = read("tests/m3_sack.rs");
        assert!(m3.contains("drop: vec![5, 9, 13]") && m3.contains("15 * MSS as u64"));
        assert!(body(2).contains("three segments are lost from a flight of twenty"));
        assert!(body(2).contains("at least fifteen"));

        // m4: RFC 6298 rules 2.2 and 2.3 with K = 4, α = 1/8, β = 1/4.
        // R = 100 ms: SRTT 100, RTTVAR 50. R' = 120 ms:
        // RTTVAR = 3/4 × 50 + 1/4 × |100 − 120| = 42.5 (before SRTT),
        // SRTT = 7/8 × 100 + 1/8 × 120 = 102.5, RTO = 102.5 + 4 × 42.5.
        let (srtt, rttvar) = (100_000u64, 50_000u64);
        let rttvar = (3 * rttvar + srtt.abs_diff(120_000)) / 4;
        let srtt = (7 * srtt + 120_000) / 8;
        assert_eq!(
            (rttvar, srtt, srtt + 4 * rttvar),
            (42_500, 102_500, 272_500)
        );
        assert!(body(3).contains("RTTVAR 42.5 ms, SRTT 102.5 ms and an RTO of 272.5 ms"));
        let m4 = read("tests/m4_rto.rs");
        assert!(m4.contains("us(272_500)") && m4.contains("extra: ms(1_500)"));
        assert!(body(3).contains("A delay spike of 1.5 s costs exactly three resends"));
        assert!(body(3).contains("a greatest of at least 60 s"));

        // m5: the section of RFC 9293 on zero-window probing.
        assert!(body(4).contains("RFC 9293 section 3.8.6.1"));
        let m5 = read("tests/m5_flow.rs");
        assert!(body(4).contains("32 KiB buffer") && m5.contains("32 * 1024"));

        // m6: RFC 5681 equation 4 and step 3 of section 3.2, the lesson's
        // flight of 40 segments of 1 000 bytes.
        let (flight, smss) = (40_000usize, 1_000usize);
        let ssthresh = (flight / 2).max(2 * smss);
        assert_eq!((ssthresh, ssthresh + 3 * smss), (20_000, 23_000));
        assert!(body(5).contains("a flight of 40 segments gives ssthresh 20 and a window of 23"));
        assert!(read("tests/m6_reno.rs").contains("(20_000, 23_000)"));

        // m7: RFC 9438 section 4.2, Figure 2, with C = 0.4 (section 5.1)
        // and β = 0.7 (section 4.6). Checked also with python3 -I.
        let k = |w_max: f64, beta: f64| (w_max * (1.0 - beta) / 0.4f64).cbrt();
        assert!((k(100.0, 0.7) - 75f64.cbrt()).abs() < 1e-9);
        assert!((k(100.0, 0.7) - 4.217).abs() < 5e-4);
        assert!((k(300.0, 0.7) - 225f64.cbrt()).abs() < 1e-9);
        assert!((k(300.0, 0.7) - 6.08).abs() < 5e-3);
        assert!(body(6).contains("K = ∛75 = 4.217 s") && body(6).contains("K = ∛225 = 6.08 s"));
        // Section 4.3: α = 3 × (1 − 0.7) / (1 + 0.7) = 0.9 / 1.7.
        assert!((3.0 * (1.0 - 0.7) / (1.0 + 0.7) - 0.529_411_764_7f64).abs() < 1e-9);
        let m7 = read("tests/m7_cubic.rs");
        assert!(
            m7.contains("close(reno_time, 17.2, 1e-9")
                && m7.contains("close(cubic_time, 6.2, 1e-9")
        );
        assert!(body(6).contains("Reno needs 17.2 s to regain its window and CUBIC 6.2 s"));

        // m8: 2% and 5 ms.
        let m8 = read("tests/m8_udp.rs");
        assert!(m8.contains("over_loopback(&bytes, &config(), 0.02, ms(5))"));
        assert!(body(7).contains("with 2% of the datagrams dropped and 5 ms added each way"));

        // Mathis's model at the simulator's settings: 1 200-byte segments,
        // 40 ms, 1% loss, √(3/2) for an ACK a segment. The README quotes
        // 2.9 Mb/s, and the program prints it.
        let mathis = 1_200.0 * 8.0 / 0.040 * (1.5f64).sqrt() / 0.01f64.sqrt() / 1e6;
        assert!((mathis - 2.94).abs() < 0.01);
        assert!(read("README.md").contains("1 200 × 8 / 0.040 × 1.2247 / 0.1 = 2.9 Mb/s"));
        // Non-blank lines that are not comments, the reference's learner
        // modules less the starter's: 1 029 when this was written. (Counting
        // every line a diff adds, comments and blank lines in the bodies
        // too, gives about 100 more.)
        assert!(build.brief.contains("about 1 000 lines of Rust"));
        // Built with the only toolchain tried; the given code's let chains
        // need 1.88, and no older minimum is declared.
        let rust = "built and tested with Rust 1.99.1; the let chains in the given code need 1.88 or later";
        assert!(build.brief.contains(rust));
        assert!(read("README.md").replace('\n', " ").contains(rust));
        assert!(!read("Cargo.toml").contains("rust-version"));
        // m6: NewReno's partial ACK, RFC 6582 section 3.2 step 3, and the
        // tests that tell it from the two wrong readings.
        assert!(body(5).contains("RFC 6582 section 3.2 step 3"));
        let m6 = read("tests/m6_reno.rs");
        assert!(m6.contains("fn a_partial_ack_resends_the_next_hole_and_recovery_goes_on()"));
        assert!(m6.contains("only the first partial ACK of a recovery restarts the timer"));
        assert!(
            m6.contains("the first partial ACK restarts the timer (RFC 6582 section 3.2 step 3)")
        );
        assert!(m6.contains("with SACK, every partial ACK restarts the timer"));
        // m8: the FIN alone, and the tests of the end.
        let m8 = read("tests/m8_udp.rs");
        for test in [
            "fn a_lost_ack_of_the_fin_is_answered_when_the_fin_comes_again()",
            "fn the_receiver_lingers_from_the_last_datagram_not_from_the_end()",
            "fn a_sender_whose_fin_is_never_acknowledged_stops_after_fin_tries()",
        ] {
            assert!(m8.contains(test), "{test}");
        }
        assert!(body(7).contains("The sender closes only once every byte is acknowledged"));
        assert!(read("README.md").contains("a trace of the sender shows why"));
        // m7: slow start at cwnd = ssthresh, RFC 9438 section 4.10's MUST.
        assert!(body(6).contains("as section 4.10 says it MUST"));
        assert!(read("tests/m7_cubic.rs").contains("close(c.cwnd_segments(), 71.5, 1e-9"));
        // The loopback numbers are from the Arm server, and the kernel's
        // TCP on the cable was at another loss rate.
        let readme = read("README.md");
        assert!(readme.contains("so the two are not at the same loss rate"));
    }

    #[test]
    fn the_course_offers_the_build() {
        let build = crate::build("rudp").expect("the build is ready");
        assert_eq!(build.course, "networks");
        assert_eq!(build.course_title, "Networks and interconnects");
        assert_eq!(build.path, "learn/builds/reliable-udp");
        assert!(starter(&build).join("src/main.rs").is_file());
    }
}
