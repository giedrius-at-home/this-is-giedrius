//! Lesson 4 of the quantum course: what a statevector simulation costs in
//! memory, time, threads and ranks, and what the other methods do.
//!
//! Its figures: the vector's bytes against the memory of five machines on
//! a logarithmic scale; sixteen amplitudes in four cache lines, walked by
//! the pair loop one pair at a time; thirty-two amplitudes split over
//! threads, with every pair that falls to two threads marked as a race;
//! and thirty qubits on a number of ranks, with the bytes each gate of a
//! circuit sends and what a swap of a global with a local qubit saves.
//!
//! Sources, all read on 9 December 2026: Häner and Steiger, arXiv:1704.01127
//! (SC 2017); De Raedt and others, arXiv:1805.04708 (Computer Physics
//! Communications, 2019); Jones and others on QuEST, arXiv:1802.08032;
//! Qiskit Aer 0.18.4's documentation of `AerSimulator` and of running on
//! GPUs; cuQuantum 25.03.0's page on distributed index bit swaps; SURF's
//! page on Snellius; LUMI's documentation of LUMI-C and LUMI-G and its
//! page on the system; Jülich's page on JUPITER's technology (updated 26
//! June 2026); Arute and others, Nature 574, 505 (abstract, Europe PMC)
//! and its supplement, arXiv:1910.11333; Pednault and others,
//! arXiv:1910.09534; Pan, Chen and Zhang, arXiv:2111.03011 (Physical
//! Review Letters 129, 090502); Aaronson and Gottesman,
//! arXiv:quant-ph/0406196; Markov and Shi, arXiv:quant-ph/0511069; Aaronson
//! and Chen, arXiv:1612.05903. Every size, time and error the lesson
//! states is computed in the tests.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![simulation()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "sv-memory" => Box::new(Memory::new(spec)),
        "sv-kernel" => Box::new(Kernel::new(spec)),
        "sv-threads" => Box::new(Threads::new(spec)),
        "sv-ranks" => Box::new(Ranks::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn simulation() -> Lesson {
    Lesson::new(
        "quantum",
        "simulation",
        "Simulating a quantum computer on a classical one",
        30,
    )
    .summary("Work out the memory and the time of a statevector simulation on a given machine, split its gate loop over threads and ranks without races and with little communication, choose another method where the vector is hopeless, and judge a claim that a circuit cannot be simulated by what its source really did.")
    .text(
        r"
*Gates and circuits* ended with the loop that is the whole of a simulator, and *Entanglement and measurement* with the reason it has to keep every amplitude: an entangled state does not come apart into small pieces. This lesson puts a price on that loop. Keeping all 2ⁿ amplitudes and applying each gate as one pass of the pair loop is the **statevector** method, and it is where every simulator starts.

Its memory is the vector. An amplitude is two `f64`, 16 bytes, so n qubits take 16 × 2ⁿ bytes:

```
qubits   amplitudes              bytes
26       67 108 864              1 GiB
30       1 073 741 824           16 GiB
34       17 179 869 184          256 GiB
40       1 099 511 627 776       16 TiB
45       35 184 372 088 832      512 TiB
```

Its time is the vector too. Every gate is one pass that reads every amplitude and writes it back. So one more qubit doubles the memory **and** the time of every gate: 31 qubits are not 3% harder than 30, they are twice as hard, and 40 qubits are 1 024 times 30.
",
    )
    .number(
        "bytes",
        "How many GiB does the statevector of 36 qubits take with `f64` amplitudes?",
        1024.0,
        "GiB",
        "16 × 2³⁶ = 2⁴ × 2³⁶ = 2⁴⁰ bytes, which is 1 TiB or 1 024 GiB. From the 16 GiB of 30 qubits it is six doublings: 16 × 2⁶ = 1 024.

512 GiB counts 8 bytes an amplitude, one `f64`, and forgets that an amplitude is a length and an angle, two real numbers. 576 bytes, 36 × 16, is what 36 qubits take as a product state, the count of the last lesson, and is right only while nothing is entangled.",
    )
    .hint("Each qubit more doubles it. Start from 30 qubits at 16 GiB.")
    .text(
        r"
Set that against machines. Your server has 12 GB and a laptop 16 GB. Computing centres publish theirs; these were read on their pages on 9 December 2026:

- **Snellius**, the Dutch national supercomputer at SURF in Amsterdam: SURF lists fat nodes with 1 TB and high-memory nodes with 4 TB and 8 TB. It gives no total for the machine.
- **LUMI**, a EuroHPC system in Kajaani, Finland: its CPU partition, LUMI-C, has 2 048 nodes, 1 888 with 256 GiB, 128 with 512 GiB and 32 with 1 TiB: 568 TiB in all by this lesson's sum; the page gives no total.
- **JUPITER** at Jülich, which the centre describes as moving to production: its Booster has 5 884 nodes, each with four GH200 superchips that carry 4 × 96 GB of HBM3 on the GPUs and 4 × 120 GB of LPDDR5X on the CPUs. That is 864 GB a node, about 5.08 PB together by this lesson's product; the page gives no total.

The published records are of the same size. Häner and Steiger (SC 2017, arXiv:1704.01127) simulated **45 qubits** on Cori II with 8 192 nodes and 0.5 petabytes of memory: a circuit of depth 25 with 569 gates in 552.61 s, 78% of which went to communication and synchronisation. De Raedt and others (Computer Physics Communications, 2019, arXiv:1805.04708) ran their simulator JUQCS at 16 bytes an amplitude up to 43 qubits on JUQUEEN and 45 on the K computer and on Sunway TaihuLight; with an encoding of 2 bytes an amplitude they reached 46, 48 and 48. They also note that a notebook with 16 GB holds 29 qubits at 16 bytes.
",
    )
    .figure(
        fig("sv-memory"),
        "The vector's bytes for n qubits, drawn as a marked line through the memory of five machines, on a logarithmic scale: each step to the right doubles the bytes, and the marks 1 GiB, 1 TiB and 1 PiB are 1 024 times apart. Slide the qubits, switch to single precision, and read which machines it fits. The machines' figures are those of the list above. A real run also needs memory for buffers, the program and the operating system, so read 'fits' as an upper bound.",
    )
    .goal(
        "server",
        "Find the largest number of qubits whose vector, in double precision, fits your server's 12 GB.",
        fig("sv-memory"),
        "precision=double&largest_for=server",
        "29 qubits: 16 × 2²⁹ bytes = 8 GiB = 8.6 GB. At 30 the vector is 16 GiB, 17.2 GB, which is too large for 12 GB and even for a laptop's 16. In single precision the server holds 30.

At the other end of the scale, the JUPITER Booster holds 48 qubits, 4 PiB or 4.5 PB of its 5.08 PB, and from 46 qubits up it is the only machine shown that holds the vector at all. Between your server and the largest machine shown lie 19 qubits.",
    )
    .hint("Start at 30 and go down one qubit at a time: each step halves the bytes.")
    .text(
        r#"
Single precision, two `f32` an amplitude, halves the vector to 8 × 2ⁿ bytes: one qubit more in the same memory. Qiskit Aer 0.18.4 offers it as an option, `precision="single"`, and QuEST can be configured for it. What does it cost?

An `f32` keeps 24 bits of significand, so every operation rounds by up to 2⁻²⁴ ≈ 6 × 10⁻⁸ of the value, the unit roundoff of *Floating-point error and when it grows*. Over a circuit these errors pile up. The tests of this lesson run one circuit of H, T and CNOT gates on random qubits, drawn from a fixed sequence, on 12 qubits, once in `f32` and once in `f64`:

```
                            f32                 f64
sum of squares − 1,
  after 1 000 gates         −1.5 × 10⁻⁵         under 10⁻¹³ in size
  after 10 000 gates        −1.5 × 10⁻⁴         under 10⁻¹¹ in size
largest amplitude error,
  after 10 000 gates        3.5 × 10⁻⁶          (the reference)
```

The loss of length is not random. 1/√2 rounded to `f32` is 0.70710677, a little below the true 0.70710678…, so every H and every T shrinks the squared length of the amplitudes it changes by a factor of about 1 − 3.4 × 10⁻⁸ (the amplitudes themselves by 1 − 1.7 × 10⁻⁸), and the shrinking adds up gate after gate: ten times the gates, ten times the loss. A rescale to length 1, one more pass, repairs it. What is left after the rescale is a difference in direction: the squared overlap of the `f32` vector with the `f64` one, both at length 1, is within 2 × 10⁻¹¹ of 1, far below the statistical error, of the order of 1/√N = 10⁻³, of a probability estimated from N = a million shots. For circuits of this size `f32` is ample; very deep circuits and very small probabilities are where `f64` earns its memory.
"#,
    )
    .text(
        r"
Now the time. One gate is one pass of the pair loop: it reads every amplitude once and writes it once, 2 × 16 × 2ⁿ bytes. The write costs no extra read, because the loop has just read the same line, as in `axpy` in *The roofline*.

The arithmetic per pair is small. A general 2 × 2 matrix of complex numbers makes each new amplitude from two complex products and one complex sum, 2 × 6 + 2 = 14 FLOP, so 28 FLOP for a pair, against 64 bytes moved. That is an arithmetic intensity of 28 ÷ 64 ≈ 0.44 FLOP per byte, far to the left of the ridge point of any machine in that lesson: the pair loop is **memory bound**, under the sloped part of the roof. Häner and Steiger say the same of their kernels: the application is memory-bandwidth bound on most systems. So a gate takes the vector's traffic over the memory bandwidth B:

```
time of one gate ≈ 2 × 16 × 2ⁿ bytes ÷ B
```

Take B = 200 GB/s as this model's choice: about one server socket, and LUMI's documentation gives a theoretical 204.8 GB/s for each socket of a LUMI-C node. At 30 qubits a gate moves 34.4 GB and takes 0.17 s. A circuit of 1 000 gates takes about 3 minutes; at 40 qubits, if one socket had the memory, it would take 1 024 times as long: two days.
",
    )
    .about(
        "gatetime",
        "By this model, how many seconds does one gate on a 32-qubit state in double precision take, on a machine whose memory delivers 200 GB/s?",
        0.687,
        0.01,
        "s",
        "The vector is 16 × 2³² = 68.7 GB, and one pass reads it and writes it: 137.4 GB. At 200 GB/s that is 0.687 s, four times the 0.17 s of 30 qubits.

0.34 s counts the reading only, and a gate must write every amplitude back. Counting the arithmetic instead, 28 FLOP for each of the 2³¹ pairs, gives 60 GFLOP: a socket that computes several hundred GFLOP/s would do that in a fraction of the time, which is the point of the roofline: the bytes, not the FLOP, set the time of this loop.",
    )
    .hint("Bytes of one pass: the vector read once and written once. Then divide by the bandwidth.")
    .text(
        r"
Which bytes, in which order? Memory moves in cache lines of 64 bytes (*How bits move*), four amplitudes of 16 bytes. The loop of qubit q pairs i with i + 2^q, so the two amplitudes of a pair lie 2^q × 16 bytes apart:

```
q = 0     16 bytes apart       both in one line
q = 1     32 bytes apart       both in one line
q = 2     64 bytes apart       two neighbouring lines
q = 8     4 096 bytes apart    two 4 KiB pages
q = 29    8 GiB apart          the two halves of a 30-qubit vector
```

From q = 2 on, the loop reads two **streams**, the lower amplitudes from one place and the upper ones from another, each in order. Every line is still loaded once and written back once in a pass, so the bytes do not change with q. What can change is how well the hardware keeps up. A prefetcher follows a few streams, and two are few; but from q = 8 the two streams are on different 4 KiB pages, each needing its own TLB entry, and from q = 17, 2 MiB apart, not even a huge page holds both. So the memory system gives no reason for a gate on a high qubit to cost more than one on qubit 0. The lab measures it, and finds the low qubits slower for another reason: the loop's bookkeeping, since at qubit 0 the outer loop turns once for every pair.
",
    )
    .figure(
        fig("sv-kernel"),
        "Sixteen amplitudes of four qubits, in four cache lines of 64 bytes. Pick the target qubit and press Step to walk the loop of *Gates and circuits*, one pair at a time: the pair, its two indices, their distance in bytes, and the lines touched so far. Run the pass finishes it.",
    )
    .goal(
        "split",
        "Find the lowest target qubit at which every pair spans two cache lines, and walk a full pass on it.",
        fig("sv-kernel"),
        "target_max=2&all_split=1&done=1",
        "Qubit 2. Its stride is 4 amplitudes, 64 bytes, one whole line, so i and i + 4 always sit in neighbouring lines: (0, 4) in lines 0 and 1, (8, 12) in lines 2 and 3. On qubits 0 and 1 every pair stays in one line, and on qubit 3 the pairs span two lines as well, lines two apart.

Count what every target has in common: 8 pairs, and each of the 4 lines touched once in the pass. The stride changes the order of the visits and the number of streams, not the bytes.",
    )
    .hint("A line holds four amplitudes. Which stride is at least four?")
    .choice(
        "stride",
        "A 30-qubit vector, 16 GiB. Compare one H on qubit 0 with one H on qubit 29. By this lesson's model, which holds?",
        &[
            "Qubit 29 moves far more bytes, because the two amplitudes of each pair are 8 GiB apart",
            "Both read and write every line of the vector once: the same bytes, in one stream for qubit 0 and two for qubit 29",
            "Qubit 0 is slower, because both amplitudes of a pair share a cache line and the two writes collide",
            "Qubit 29 needs a second copy of the vector, because its pairs cross the middle",
        ],
        1,
        "Each pass reads 16 GiB and writes 16 GiB, whatever the target: every amplitude belongs to exactly one pair, and every line is visited once. Qubit 29 pairs the first half with the second, so it reads two streams 8 GiB apart, each in order, which a prefetcher can follow.

The distance is not traffic: bytes travel by the line, and lines are loaded once either way. Two writes into one line from one thread are not a collision, only threads on different cores can make that (*False sharing and other parallel surprises*). And a gate on the top qubit works in place like any other: the loop holds two amplitudes at a time, not a copy.",
    )
    .text(
        r"
The pairs do not depend on each other, so a pass can be split over threads, as long as no pair is split between two of them: a thread that owned index i while another owned i + 2^q would need the other's amplitude. For a target q, the indices fall into **blocks** of 2^(q+1), and each block holds whole pairs. `chunks_mut`, from *Systems programming in Rust*, hands out equal chunks, and they are safe when a chunk is a whole number of blocks:

```rust
/// Qubit `q` on up to `threads` threads (a power of two):
/// equal chunks, each a whole number of blocks.
fn apply_chunks(state: &mut [C], q: usize, m: [[C; 2]; 2], threads: usize) {
    let block = 2 << q; // 2^(q+1) amplitudes: whole pairs
    let chunk = (state.len() / threads).max(block);
    std::thread::scope(|s| {
        for part in state.chunks_mut(chunk) {
            s.spawn(move || apply(part, q, m));
        }
    });
}
```

`apply` is the loop of *Gates and circuits*, run on each chunk as if it were a vector of its own. For the highest qubits a block is half the vector or all of it, so there are too few blocks to go round, and `max(block)` leaves threads idle. Then split the two halves instead. `split_at_mut` gives the lower and the upper half, the k-th amplitude of one pairs with the k-th of the other, and each thread takes matching chunks of both:

```rust
/// The top qubit, q = n − 1, on `threads` threads: the halves zipped.
fn apply_top(state: &mut [C], m: [[C; 2]; 2], threads: usize) {
    let half = state.len() / 2;
    let (lo, hi) = state.split_at_mut(half);
    let each = (half / threads).max(1);
    std::thread::scope(|s| {
        for (a, b) in lo.chunks_mut(each).zip(hi.chunks_mut(each)) {
            s.spawn(move || {
                for (x, y) in a.iter_mut().zip(b.iter_mut()) {
                    let (u, v) = (*x, *y);
                    *x = m[0][0] * u + m[0][1] * v;
                    *y = m[1][0] * u + m[1][1] * v;
                }
            });
        }
    });
}
```

Both compile, and the tests of this lesson check them against the plain loop. They are the parallel milestone of this course's build.
",
    )
    .figure(
        fig("sv-threads"),
        "Thirty-two amplitudes of five qubits, each cell marked with the thread that owns it. Pick the target, the number of threads and the split: equal chunks of the index range, or the two halves of each block zipped together and dealt out. Every pair whose amplitudes fall to different threads is drawn as a race in a darker line. The last line is a bandwidth model with its own choices: each thread can pull 20 GB/s, and the memory delivers 50 GB/s.",
    )
    .goal(
        "race",
        "Split a gate on the highest qubit, qubit 4, over four threads with no race.",
        fig("sv-threads"),
        "target=4&threads=4&races=0",
        "Zip the halves: thread 0 takes indices 0 to 3 and 16 to 19, thread 1 takes 4 to 7 and 20 to 23, and so on, so every pair (k, k + 16) stays with one thread. Equal chunks of 8 put index k and k + 16 on threads two apart: all 16 pairs race.

The rule for equal chunks: a chunk must be a multiple of 2^(q+1). For qubit 2 that is 8, so 32 amplitudes allow at most 4 threads; for qubit 4 it is 32, one thread. And look at the last line: from 3 threads on the model's speed-up stays at 2.5, because 50 GB/s ÷ 20 GB/s = 2.5. Nothing in the loop is serial, so this is not Amdahl's limit. It is the memory bandwidth, as in *Memory bandwidth and why more cores stop helping*.",
    )
    .hint("For qubit 4, index k pairs with k + 16. Which split gives a thread both?")
    .text(
        r"
To go faster than one machine's channels, and further than one machine's memory, a simulator spreads the vector over many machines. With 2ᵏ **ranks**, processes with memory of their own, rank r holds the 2ⁿ⁻ᵏ amplitudes whose top k index bits spell r. A gate on one of the low n − k qubits, the **local** qubits, pairs amplitudes on the same rank: every rank runs the pair loop on its part, and nothing crosses the network. A gate on one of the top k qubits, a **global** qubit, pairs every amplitude with one on another rank: each rank with one partner, a pairwise exchange as in *Parallel programming*.

How much moves? Jones and others describe the common scheme, and QuEST's (arXiv:1802.08032): every rank sends its whole part to its partner and receives the partner's, which needs a buffer as large as the part, twice the memory. They also describe sending half of each part, at 1.5 times the memory. Häner and Steiger's first scheme applies a global gate with two pairwise exchanges of half the state vector, and De Raedt and others write that half of all amplitudes have to be transferred to another node. Either way, one global gate sends of the order of the whole state over the network: 16 × 2ⁿ bytes whether every rank sends its whole part at once or in two halves, and half that when a global qubit is swapped with a local one, as JUQCS does.
",
    )
    .number(
        "exchange",
        "A 40-qubit state in double precision is spread over 1 024 ranks, and a gate acts on a global qubit. Each rank sends its whole part to its partner. How many GiB does each rank send?",
        16.0,
        "GiB",
        "2⁴⁰ amplitudes over 2¹⁰ ranks are 2³⁰ a rank, 16 GiB at 16 bytes each, and every rank sends all of it: 16 GiB. Together the 1 024 ranks send 16 TiB, the whole state, for one gate.

Put a network of 25 GB/s a node beside a memory of 200 GB/s, both the model's choices: the exchange takes 17.2 GB ÷ 25 GB/s = 0.69 s, the pass over the rank's own memory 0.17 s, so the global gate costs about five local ones. 16 MiB comes from dividing the state by the ranks twice; 8 GiB is one of the two halves of the 1.5-times scheme, which sends both, or what a swap of the global qubit with a local one moves.",
    )
    .hint("First the amplitudes on one rank, then their bytes.")
    .figure(
        fig("sv-ranks"),
        "Thirty qubits, 16 GiB, spread over a number of ranks, and a circuit of six H gates on qubits 29, 0, 29, 1, 28 and 29. Each row is a gate, with the bytes it sends over the network in all; the qubits at the top of the index are global. Pick a swap of global with local qubits before the circuit: the swap moves data once, and afterwards the qubits are relabelled, not moved back. Times use the model's choices: 25 GB/s of network and 200 GB/s of memory for each rank.",
    )
    .goal(
        "swap",
        "On 4 ranks, with no swap, the circuit sends 64 GiB. Bring what it sends, the swap included, under half of that.",
        fig("sv-ranks"),
        "ranks=4&under_half=1",
        "Swap qubit 29 with qubit 2, which the circuit does not use: the swap sends 8 GiB, half of every rank's part, and then the three gates on qubit 29 are local. Only the gate on qubit 28 still sends 16 GiB: 24 GiB in all, 37.5%. Swapping both global qubits, 28 and 29, with 2 and 3 sends 12 GiB once, three quarters of the state, and nothing after: 18.75%.

Swapping 29 with 0 is the trap. Qubit 0 is in the circuit, and after the swap it sits at the top of the index: its gate now sends 16 GiB, and the total is 40 GiB, 62.5%. A scheduler chooses the swap from the whole circuit, which is what Häner and Steiger did: their 45-qubit circuit needed 2 global-to-local swaps.",
    )
    .hint("Which local qubit does the circuit never touch? Move a global qubit there.")
    .text(
        r#"
What real simulators do, each as its own paper or documentation describes it:

- **Gate fusion.** Several gates in a row on a few qubits make one larger unitary, applied in one pass. Häner and Steiger merge sequences of 1- and 2-qubit gates into one k-qubit gate; Qiskit Aer 0.18.4 does it by default (`fusion_enable`), for the statevector method from 14 qubits up (`fusion_threshold`). It is the fused loop of *The roofline*: the same arithmetic, fewer passes over memory.
- **Cache blocking.** Aer's guide to GPUs splits a 30-qubit state into 2¹⁰ chunks of 20 qubits, remaps the circuit so that its gates act on the lower qubits of a chunk, and inserts swap gates where data must be exchanged. The chunks then go to several GPUs or MPI processes.
- **Swapping global with local qubits.** The trick of the figure, chosen by a scheduler. JUQCS swaps and keeps track of the swaps. NVIDIA's cuStateVec (cuQuantum 25.03.0) calls them index bit swaps, because gate applications on global index bits result in data transfers between GPUs, "which is the performance limiter".
- **GPUs.** Memory of far higher bandwidth, in smaller amounts: one of JUPITER's GPUs, with 96 GB, holds 32 qubits (64 GiB); one of LUMI-G's dies, with 64 GB, holds 31. QuEST runs on CUDA GPUs, and Aer with `device="GPU"`.

Noise changes the count. A noisy state is a **density matrix**, 2ⁿ × 2ⁿ: 4ⁿ entries, 16 × 4ⁿ bytes, the vector's count squared, so the same memory holds half the qubits. Aer has it as its `density_matrix` method; its statevector method instead samples a noisy circuit for each shot, with the errors drawn at random, and keeps one vector at a time.
"#,
    )
    .number(
        "density",
        "A machine holds the statevector of 34 qubits in double precision, 256 GiB. How many qubits does a density-matrix simulation reach in the same memory, at 16 bytes an entry?",
        17.0,
        "qubits",
        "The vector takes 16 × 2³⁴ bytes; the density matrix of m qubits 16 × 4ᵐ = 16 × 2²ᵐ. So 2m ≤ 34, and m = 17: the qubits are halved, not reduced by one.

33 assumes the matrix costs twice the vector, one qubit less. The matrix costs the vector's count squared: every entry pairs a row string with a column string, 2ᵐ × 2ᵐ of them, so it takes 2ᵐ times the bytes of a vector of m qubits.",
    )
    .hint("16 × 4ᵐ ≤ 16 × 2³⁴. Write 4ᵐ as a power of 2.")
    .text(
        r"
The vector is one method of several, and each of the others wins somewhere.

- **Stabiliser simulation.** Clifford circuits, H, S and CNOT, are followed by a table that describes the state instead of by its amplitudes. Aaronson and Gottesman (Physical Review A 70, 052328, 2004) give such an algorithm and a program, CHP, that handles thousands of qubits easily, and extend the method to circuits with a limited number of other gates. In Aer: `stabilizer` and `extended_stabilizer`.
- **Tensor networks.** Every gate is a small tensor, the circuit a network of them, and the result is contracted in a well chosen order. Markov and Shi (SIAM Journal on Computing 38, 963, 2008) show that a circuit of T gates whose graph has treewidth d is simulated in T^O(1) exp[O(d)] time, polynomial in T when d grows like log T. The cost is set by the circuit's shape and the entanglement it builds, not by n alone. In Aer: `matrix_product_state`.
- **Sums over paths.** An output amplitude is a sum over paths through the circuit, as the paths of *A qubit, without mysticism* were. Added up one at a time they need almost no memory and exponential time: Aaronson and Chen (arXiv:1612.05903, 2016) give an algorithm in polynomial space and m^O(n) time for n qubits and m gates. Google's estimate below uses a hybrid of paths and vectors, the Schrödinger–Feynman algorithm.
",
    )
    .text(
        r"
In 2019, Arute and others (Nature 574, 505) ran random circuits on Sycamore, a 53-qubit processor, and sampled one circuit instance a million times in about 200 seconds. They estimated that a state-of-the-art supercomputer would need about 10 000 years. Their supplement (arXiv:1910.11333) shows where the number comes from: run times of their Schrödinger–Feynman simulator for 53 qubits, 20 cycles and a fidelity of 0.2%, on one million CPU cores, extrapolated from the average run time. One method, extrapolated. The vector was out of the question: 16 × 2⁵³ bytes are 128 PiB.

The same month, Pednault and others at IBM (arXiv:1910.09534) answered with an estimate: on Summit, with the amplitudes on its 250 PiB of disk (64 PiB of it, in single precision, for 53 qubits), the same circuits would take 2.55 days at high fidelity. The paper says it plainly: they did not carry out these computations. In 2022, Pan, Chen and Zhang (Physical Review Letters 129, 090502) did run a sampling task on that circuit, at low fidelity, with tensor networks: one million uncorrelated bitstrings of the 53-qubit, 20-cycle circuit, in about 15 hours on a cluster of 512 GPUs, from an approximate state of fidelity about 0.0037. Their few dozen seconds on a machine of an exaflop is again an estimate, 'ideally'.

Read every such claim for what was done: a run, an estimate or an extrapolation; which method; at which fidelity. 'It cannot be simulated' always means: by the methods of that year, at that fidelity.
",
    )
    .multi(
        "claims",
        "Which of these statements about the 2019 experiment and the replies to it hold, by their own papers?",
        &[
            "Google's 10 000 years is a run time that was measured",
            "IBM's 2.55 days on Summit was an estimate, and the paper says the computation was not carried out",
            "Pan, Chen and Zhang produced one million samples of the 53-qubit circuit in about 15 hours on 512 GPUs",
            "Pan, Chen and Zhang stored the full 53-qubit statevector across their GPUs",
            "The 53-qubit statevector in double precision takes 128 PiB",
        ],
        &[1, 2, 4],
        "IBM's paper gives 2.55 days and says that they did not carry out these computations. Pan, Chen and Zhang ran theirs: one million bitstrings, about 15 hours, 512 GPUs. And 16 × 2⁵³ bytes are 2⁵⁷, 128 PiB.

The 10 000 years were extrapolated from run times of one simulator, for a machine of one million CPU cores: an estimate, not a measurement. Pan, Chen and Zhang used tensor networks precisely because the vector would not fit: 128 PiB is far more than 512 GPUs hold.",
    )
    .hint("For each, ask: was it run, estimated or extrapolated, and which method held the state?")
    .text(
        r"
**What you can do now**

- Give the bytes of a statevector of n qubits in double or single precision, and the largest n a machine holds.
- Say what single precision costs over many gates, and how a rescale repairs most of it.
- Estimate the time of a gate from the vector's bytes and the memory bandwidth, and say why the kernel is memory bound.
- Predict how a gate on a low or a high qubit walks the cache lines.
- Split the pair loop over threads without a race, with `chunks_mut` or `split_at_mut`, and name what stops the speed-up.
- Count the bytes a global gate sends between ranks, and cut them by swapping global with local qubits.
- Choose between the statevector, density-matrix, stabiliser, tensor-network and path methods, and read a claim of 'cannot be simulated' by its source.

Next: what the real machines are for.
",
    )
}

// What the figures share.

/// `value` to at most `places` decimals, with no trailing zeros and a
/// real minus sign.
fn tidy(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    };
    if text == "-0" {
        "0".to_owned()
    } else {
        text.replace('-', "−")
    }
}

/// A count of bytes in powers of 1 000, as machines are sold: "17.2 GB".
fn decimal(count: f64) -> String {
    const UNITS: [&str; 7] = ["B", "kB", "MB", "GB", "TB", "PB", "EB"];
    let mut value = count;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let places = if value < 10.0 { 2 } else { 1 };
    format!("{} {}", tidy(value, places), UNITS[unit])
}

fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

fn yes(want: &str, have: bool) -> bool {
    (want == "1") == have
}

/// 2 to the power `n`, as a float.
fn pow2(n: u32) -> f64 {
    2f64.powi(i32::try_from(n).unwrap_or(i32::MAX))
}

// The vector against the machines.

/// The machines of the lesson's list: id, name, bytes, and the size as
/// the lesson gives it.
const MACHINES: [(&str, &str, f64, &str); 5] = [
    ("server", "your server", 12e9, "12 GB"),
    ("laptop", "a laptop", 16e9, "16 GB"),
    ("snellius", "a Snellius high-memory node", 8e12, "8 TB"),
    // 1 888 × 256 GiB + 128 × 512 GiB + 32 × 1 024 GiB.
    (
        "lumi",
        "all of LUMI-C",
        581_632.0 * 1_073_741_824.0,
        "568 TiB",
    ),
    // 5 884 nodes × (4 × 96 GB + 4 × 120 GB).
    (
        "jupiter",
        "all of the JUPITER Booster",
        5884.0 * 864e9,
        "5.08 PB",
    ),
];

const FEWEST_QUBITS: u32 = 20;
const MOST_QUBITS: u32 = 50;

/// The bytes of a vector of `n` qubits, 8 or 16 an amplitude.
fn vector_bytes(n: u32, single: bool) -> f64 {
    (if single { 8.0 } else { 16.0 }) * pow2(n)
}

/// The most qubits whose vector fits `memory` bytes.
fn most_qubits(memory: f64, single: bool) -> u32 {
    (1..=64)
        .take_while(|n| vector_bytes(*n, single) <= memory)
        .last()
        .unwrap_or(0)
}

/// A vector of n qubits beside the memory of five machines.
#[derive(Clone, Debug)]
pub struct Memory {
    n: u32,
    single: bool,
}

impl Memory {
    /// `n` qubits (30 by default), `single` for `f32` amplitudes.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            n: u32::try_from(spec.whole("n", 30))
                .unwrap_or(30)
                .clamp(FEWEST_QUBITS, MOST_QUBITS),
            single: spec.flag("single"),
        }
    }

    fn bytes(&self) -> f64 {
        vector_bytes(self.n, self.single)
    }

    fn fits(&self, machine: usize) -> bool {
        self.bytes() <= MACHINES[machine].2
    }

    fn machine(id: &str) -> Option<usize> {
        MACHINES.iter().position(|m| m.0 == id)
    }

    fn precision(&self) -> &'static str {
        if self.single { "single" } else { "double" }
    }
}

/// Where `bytes` sits on the figure's axis, which runs from 2²⁴ to 2⁵⁴.
fn axis_x(bytes: f64) -> f64 {
    let (left, right) = (10.0, 390.0);
    let at = ((bytes.log2() - 24.0) / 30.0).clamp(0.0, 1.0);
    left + at * (right - left)
}

impl Figure for Memory {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (10.0, 14.0),
            "lf-small lf-muted",
            "log scale: each step to the right doubles the bytes",
        );
        let v = axis_x(self.bytes());
        for (k, (_, name, memory, shown)) in MACHINES.iter().enumerate() {
            let y = 42.0 + 42.0 * k as f64;
            svg.text((10.0, y), "lf-small", &format!("{name}: {shown}"));
            let (word, class) = if self.fits(k) {
                ("fits", "lf-small lf-end lf-good")
            } else {
                ("too small", "lf-small lf-end lf-bad")
            };
            svg.text((390.0, y), class, word);
            svg.rect(
                (10.0, y + 7.0, axis_x(*memory) - 10.0, 12.0),
                2.0,
                &format!("lf-c{}", k + 1),
            );
            svg.line((v, y + 4.0), (v, y + 22.0), "lf-accent-line");
        }
        svg.line((10.0, 262.0), (390.0, 262.0), "lf-line");
        for (power, label) in [(30.0, "1 GiB"), (40.0, "1 TiB"), (50.0, "1 PiB")] {
            let x = axis_x(2f64.powf(power));
            svg.line((x, 258.0), (x, 266.0), "lf-line");
            svg.text((x, 279.0), "lf-mid lf-small lf-muted", label);
        }
        svg.path(
            &format!("M{v} 262 L{} 270 L{} 270 Z", v - 4.0, v + 4.0),
            "lf-on",
        );
        let count = (0..MACHINES.len()).filter(|k| self.fits(*k)).count();
        svg.text(
            (10.0, 304.0),
            "lf-small",
            &format!(
                "{} qubits, {}: {} = {}; fits {} of 5",
                self.n,
                if self.single { "f32" } else { "f64" },
                bytes(self.bytes()),
                decimal(self.bytes()),
                count
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "n",
                "Qubits",
                (f64::from(FEWEST_QUBITS), f64::from(MOST_QUBITS), 1.0),
                f64::from(self.n),
                format!("{} qubits", self.n),
            ),
            toggle("single", "Single precision (f32)", self.single),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(n) = action.set("n") {
            let n = n
                .round()
                .clamp(f64::from(FEWEST_QUBITS), f64::from(MOST_QUBITS));
            self.n = n as u32;
        } else if action.pressed() == Some("single") {
            self.single = !self.single;
        }
    }

    fn readout(&self) -> String {
        let fit: Vec<&str> = (0..MACHINES.len())
            .filter(|k| self.fits(*k))
            .map(|k| MACHINES[k].1)
            .collect();
        let fit = match fit.len() {
            0 => "none of the five machines".to_owned(),
            1 => fit[0].to_owned(),
            k => format!("{} and {}", fit[..k - 1].join(", "), fit[k - 1]),
        };
        format!(
            "{} qubits in {} precision take {}, which is {}; the vector fits {fit}.",
            self.n,
            self.precision(),
            bytes(self.bytes()),
            decimal(self.bytes()),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => is(want, f64::from(self.n)),
            "precision" => want == self.precision(),
            "fits" => Self::machine(want).is_some_and(|k| self.fits(k)),
            "largest_for" => Self::machine(want)
                .is_some_and(|k| self.n == most_qubits(MACHINES[k].2, self.single)),
            _ => false,
        })
    }
}

// The pair loop against the cache lines.

/// Amplitudes in a cache line of 64 bytes.
const LINE: usize = 4;
/// Amplitudes in the kernel figure: four qubits.
const KERNEL_LEN: usize = 16;

/// The pairs of a gate on qubit `q` of `len` amplitudes, in the order the
/// loop of lesson 2 visits them.
fn loop_pairs(len: usize, q: usize) -> Vec<(usize, usize)> {
    (0..len)
        .filter(|i| i & (1 << q) == 0)
        .map(|i| (i, i | (1 << q)))
        .collect()
}

/// The loop over sixteen amplitudes, one pair at a time.
#[derive(Clone, Debug)]
pub struct Kernel {
    q: usize,
    walked: usize,
}

impl Kernel {
    /// `target`: the qubit, 0 by default.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            q: usize::try_from(spec.whole("target", 0)).unwrap_or(0).min(3),
            walked: 0,
        }
    }

    fn pairs(&self) -> Vec<(usize, usize)> {
        loop_pairs(KERNEL_LEN, self.q)
    }

    fn done(&self) -> bool {
        self.walked == self.pairs().len()
    }

    /// The pairs walked so far that span two lines.
    fn split(&self) -> usize {
        self.pairs()
            .iter()
            .take(self.walked)
            .filter(|(i, j)| i / LINE != j / LINE)
            .count()
    }

    /// The lines touched so far, in order.
    fn lines(&self) -> Vec<usize> {
        let mut lines: Vec<usize> = self
            .pairs()
            .iter()
            .take(self.walked)
            .flat_map(|(i, j)| [i / LINE, j / LINE])
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    fn stride_bytes(&self) -> usize {
        16 << self.q
    }
}

fn joined(values: &[usize]) -> String {
    let parts: Vec<String> = values.iter().map(ToString::to_string).collect();
    match parts.len() {
        0 => "none".to_owned(),
        1 => parts[0].clone(),
        k => format!("{} and {}", parts[..k - 1].join(", "), parts[k - 1]),
    }
}

impl Figure for Kernel {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "four cache lines of 64 bytes; under each cell, its bit {}",
                self.q
            ),
        );
        let pairs = self.pairs();
        let current = self.walked.checked_sub(1).map(|k| pairs[k]);
        let walked: Vec<usize> = pairs
            .iter()
            .take(self.walked)
            .flat_map(|(i, j)| [*i, *j])
            .collect();
        let cx = |i: usize| 8.0 + 96.0 * (i / LINE) as f64 + 4.0 + 22.0 * (i % LINE) as f64 + 10.0;
        for line in 0..KERNEL_LEN / LINE {
            let x0 = 8.0 + 96.0 * line as f64;
            svg.rect((x0, 22.0, 92.0, 76.0), 5.0, "lf-box");
            svg.text(
                (x0 + 46.0, 36.0),
                "lf-mid lf-small",
                &format!("line {line}"),
            );
        }
        for i in 0..KERNEL_LEN {
            let x = cx(i) - 10.0;
            let now = current.is_some_and(|(a, b)| a == i || b == i);
            let (cell, ink) = if now {
                ("lf-on", "lf-mid lf-small lf-on-ink")
            } else if walked.contains(&i) {
                ("lf-c1", "lf-mid lf-small")
            } else {
                ("lf-bit", "lf-mid lf-small")
            };
            svg.rect((x, 44.0, 20.0, 26.0), 3.0, cell);
            svg.text((x + 10.0, 61.0), ink, &i.to_string());
            svg.text(
                (x + 10.0, 88.0),
                "lf-mid lf-tiny lf-muted",
                &format!("{}", (i >> self.q) & 1),
            );
        }
        if let Some((i, j)) = current {
            let (xi, xj) = (cx(i), cx(j));
            svg.path(
                &format!("M{xi} 100 V108 H{xj} V100"),
                "lf-none lf-accent-line",
            );
            svg.text(
                ((xi + xj) / 2.0, 124.0),
                "lf-mid lf-small",
                &format!("{} bytes apart", self.stride_bytes()),
            );
        }
        let n = pairs.len();
        svg.text(
            (8.0, 148.0),
            "lf-small",
            &format!(
                "Target qubit {}: i pairs with i + {}, {} bytes on.",
                self.q,
                1 << self.q,
                self.stride_bytes()
            ),
        );
        let now = match current {
            Some((i, j)) => format!(
                "Pair {} of {n}: indices {i} and {j}, lines {} and {}.",
                self.walked,
                i / LINE,
                j / LINE
            ),
            None => "Press Step to walk the loop.".to_owned(),
        };
        svg.text((8.0, 168.0), "lf-small", &now);
        let lines = self.lines();
        svg.text(
            (8.0, 188.0),
            "lf-small",
            &format!(
                "Lines touched so far: {} ({} of 4).",
                joined(&lines),
                lines.len()
            ),
        );
        svg.text(
            (8.0, 208.0),
            "lf-small",
            &format!(
                "Pairs walked: {}, of which {} span two lines.",
                self.walked,
                self.split()
            ),
        );
        let streams = if self.q >= 2 {
            "Two streams: the lower and the upper amplitudes."
        } else {
            "One stream: each pair inside one line."
        };
        svg.text((8.0, 228.0), "lf-small", streams);
        let state = if self.done() {
            "The pass is done: 8 pairs, every line once."
        } else {
            "The pass is not done yet."
        };
        svg.text((8.0, 252.0), "lf-small lf-muted", state);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("target", "Target qubit", &["0", "1", "2", "3"], self.q),
            button("step", "Step", !self.done()),
            button("run", "Run the pass", !self.done()),
            button("reset", "Reset", self.walked > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(q) = action.picked("target") {
            self.q = q.min(3);
            self.walked = 0;
            return;
        }
        match action.pressed() {
            Some("step") if !self.done() => self.walked += 1,
            Some("run") => self.walked = self.pairs().len(),
            Some("reset") => self.walked = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let pairs = self.pairs();
        let now = match self.walked.checked_sub(1).map(|k| pairs[k]) {
            Some((i, j)) => format!(
                "the last pair walked is {i} and {j}, in lines {} and {}",
                i / LINE,
                j / LINE
            ),
            None => "no pair is walked yet".to_owned(),
        };
        format!(
            "On target qubit {} the pairs are {} bytes apart; {now}; {} walked, {} of them across two lines, touching {}.",
            self.q,
            self.stride_bytes(),
            counted(self.walked, "pair", "pairs"),
            self.split(),
            counted(self.lines().len(), "line", "lines"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "target" => is(want, self.q as f64),
            "target_max" => at_most(want, self.q as f64),
            "done" => yes(want, self.done()),
            "all_split" => yes(want, self.walked > 0 && self.split() == self.walked),
            "split" => is(want, self.split() as f64),
            _ => false,
        })
    }
}

// Threads.

/// Amplitudes in the threads figure: five qubits.
const THREADS_LEN: usize = 32;
const THREAD_COUNTS: [usize; 4] = [1, 2, 4, 8];
/// The bandwidth model: what one thread can pull, and the memory gives,
/// in GB/s.
const THREAD_PULL: f64 = 20.0;
const MEMORY_GIVES: f64 = 50.0;

/// Thirty-two amplitudes split over threads.
#[derive(Clone, Debug)]
pub struct Threads {
    q: usize,
    threads: usize,
    zip: bool,
}

/// Which of `threads` threads owns index `i` of `len`, for a gate on
/// qubit `q`: equal chunks of the index range, or the halves of each
/// block zipped and the pairs dealt out in equal runs.
fn owner(i: usize, len: usize, q: usize, threads: usize, zip: bool) -> usize {
    if zip {
        let half = 1 << q;
        let pair = (i >> (q + 1)) * half + (i & (half - 1));
        pair / (len / 2 / threads).max(1)
    } else {
        i / (len / threads)
    }
}

impl Threads {
    /// `target` (0 to 4), `threads` (1, 2, 4 or 8), `zip` for the zipped
    /// halves.
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted = usize::try_from(spec.whole("threads", 1)).unwrap_or(1);
        Self {
            q: usize::try_from(spec.whole("target", 0)).unwrap_or(0).min(4),
            threads: THREAD_COUNTS.iter().position(|t| *t == wanted).unwrap_or(0),
            zip: spec.flag("zip"),
        }
    }

    fn count(&self) -> usize {
        THREAD_COUNTS[self.threads]
    }

    fn owner(&self, i: usize) -> usize {
        owner(i, THREADS_LEN, self.q, self.count(), self.zip)
    }

    fn races(&self) -> Vec<(usize, usize)> {
        loop_pairs(THREADS_LEN, self.q)
            .into_iter()
            .filter(|(i, j)| self.owner(*i) != self.owner(*j))
            .collect()
    }

    fn speedup(&self) -> f64 {
        (self.count() as f64 * THREAD_PULL).min(MEMORY_GIVES) / THREAD_PULL
    }

    fn split_name(&self) -> &'static str {
        if self.zip { "zip" } else { "equal" }
    }
}

impl Figure for Threads {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "32 amplitudes; the number in a cell is its thread",
        );
        let cx = |i: usize| 8.0 + 12.0 * i as f64 + 6.0;
        for i in 0..THREADS_LEN {
            if i % 4 == 0 {
                svg.text((cx(i), 30.0), "lf-mid lf-tiny lf-muted", &i.to_string());
            }
            let t = self.owner(i);
            svg.rect(
                (cx(i) - 6.0, 36.0, 12.0, 22.0),
                1.5,
                &format!("lf-c{}", 1 + t % 6),
            );
            svg.text((cx(i), 51.0), "lf-mid lf-tiny", &t.to_string());
        }
        let races = self.races();
        for (i, j) in loop_pairs(THREADS_LEN, self.q) {
            let level = 64.0 + 5.0 * (i & ((1 << self.q) - 1)) as f64;
            let class = if races.contains(&(i, j)) {
                "lf-none lf-bad-line"
            } else {
                "lf-none lf-rule"
            };
            svg.path(&format!("M{} 58 V{level} H{} V58", cx(i), cx(j)), class);
        }
        let t = self.count();
        let how = if self.zip {
            format!(
                "Blocks of {}, halves zipped; {} pairs a thread.",
                2 << self.q,
                16 / t
            )
        } else {
            format!(
                "Equal chunks of {} amplitudes, one a thread.",
                THREADS_LEN / t
            )
        };
        svg.text((8.0, 162.0), "lf-small", &how);
        svg.text(
            (8.0, 182.0),
            "lf-small",
            &format!(
                "Qubit {} pairs i with i + {}: blocks of {}.",
                self.q,
                1 << self.q,
                2 << self.q
            ),
        );
        let (word, class) = if races.is_empty() {
            ("no race", "lf-small lf-good")
        } else {
            ("races", "lf-small lf-bad")
        };
        svg.text(
            (8.0, 204.0),
            class,
            &format!(
                "{} of 16 pairs split over two threads: {word}.",
                races.len()
            ),
        );
        if !self.zip {
            let chunk = THREADS_LEN / t;
            let ok = chunk.is_multiple_of(2 << self.q);
            svg.text(
                (8.0, 224.0),
                "lf-small",
                &format!(
                    "Chunk {chunk} a multiple of {}? {}.",
                    2 << self.q,
                    if ok { "yes" } else { "no" }
                ),
            );
        }
        svg.text(
            (8.0, 252.0),
            "lf-small lf-muted",
            &format!("Model: {t} × 20 GB/s asked, 50 GB/s given:"),
        );
        svg.text(
            (8.0, 272.0),
            "lf-small lf-muted",
            &format!("speed-up {}×, of {t} threads.", tidy(self.speedup(), 2)),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("target", "Target qubit", &["0", "1", "2", "3", "4"], self.q),
            pick("threads", "Threads", &["1", "2", "4", "8"], self.threads),
            pick(
                "split",
                "Split",
                &["equal chunks", "zip halves"],
                usize::from(self.zip),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(q) = action.picked("target") {
            self.q = q.min(4);
        } else if let Some(t) = action.picked("threads") {
            self.threads = t.min(THREAD_COUNTS.len() - 1);
        } else if let Some(s) = action.picked("split") {
            self.zip = s == 1;
        }
    }

    fn readout(&self) -> String {
        let races = self.races().len();
        format!(
            "A gate on qubit {} split over {} by {}: {} of 16 pairs fall to two threads{}; the bandwidth model gives a speed-up of {}.",
            self.q,
            counted(self.count(), "thread", "threads"),
            if self.zip {
                "zipping the halves of each block"
            } else {
                "equal chunks"
            },
            races,
            if races == 0 {
                ", so there is no race"
            } else {
                " and race"
            },
            tidy(self.speedup(), 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "target" => is(want, self.q as f64),
            "threads" => is(want, self.count() as f64),
            "races" => is(want, self.races().len() as f64),
            "split" => want == self.split_name(),
            _ => false,
        })
    }
}

// Ranks.

/// Qubits in the ranks figure, and the qubits its six H gates act on.
const RANK_QUBITS: u32 = 30;
const CIRCUIT: [u32; 6] = [29, 0, 29, 1, 28, 29];
const RANK_COUNTS: [u32; 4] = [2, 4, 8, 16];
/// The swaps that can come before the circuit.
const SWAPS: [&[(u32, u32)]; 4] = [&[], &[(29, 0)], &[(29, 2)], &[(28, 2), (29, 3)]];
const SWAP_NAMES: [&str; 4] = ["none", "29 ↔ 0", "29 ↔ 2", "28, 29 ↔ 2, 3"];
/// The model's network and memory, for each rank, in bytes a second.
const NETWORK: f64 = 25e9;
const RANK_MEMORY: f64 = 200e9;
const GIB: f64 = 1_073_741_824.0;

/// Thirty qubits on 2ᵏ ranks, and what a circuit sends between them.
#[derive(Clone, Debug)]
pub struct Ranks {
    ranks: usize,
    swap: usize,
    half: bool,
}

/// The cost of one step of the circuit: bytes sent in all, and seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cost {
    sent: f64,
    seconds: f64,
}

impl Ranks {
    /// `ranks` (2, 4, 8 or 16; 4 by default), `swap` (0 to 3), `half` for
    /// the scheme that sends half of each part.
    pub fn new(spec: &FigureSpec) -> Self {
        let wanted = u32::try_from(spec.whole("ranks", 4)).unwrap_or(4);
        Self {
            ranks: RANK_COUNTS.iter().position(|r| *r == wanted).unwrap_or(1),
            swap: usize::try_from(spec.whole("swap", 0)).unwrap_or(0) % SWAPS.len(),
            half: spec.flag("half"),
        }
    }

    fn count(&self) -> u32 {
        RANK_COUNTS[self.ranks]
    }

    /// The global qubits: the top k of the index.
    fn first_global(&self) -> u32 {
        RANK_QUBITS - self.count().trailing_zeros()
    }

    fn global(&self, position: u32) -> bool {
        position >= self.first_global()
    }

    /// Where qubit `q` sits after the swap `swap`.
    fn position(swap: usize, q: u32) -> u32 {
        SWAPS[swap]
            .iter()
            .find_map(|(a, b)| {
                if *a == q {
                    Some(*b)
                } else if *b == q {
                    Some(*a)
                } else {
                    None
                }
            })
            .unwrap_or(q)
    }

    fn state_bytes() -> f64 {
        16.0 * pow2(RANK_QUBITS)
    }

    fn part_bytes(&self) -> f64 {
        Self::state_bytes() / f64::from(self.count())
    }

    /// One pass over a rank's own part.
    fn pass_seconds(&self) -> f64 {
        2.0 * self.part_bytes() / RANK_MEMORY
    }

    /// The swap before the circuit: the share of the state that changes
    /// rank is 1 − 2⁻ᵐ for m swaps that touch a global position.
    fn swap_cost(&self, swap: usize) -> Cost {
        let m = SWAPS[swap]
            .iter()
            .filter(|(a, b)| self.global(*a) || self.global(*b))
            .count();
        if SWAPS[swap].is_empty() {
            return Cost {
                sent: 0.0,
                seconds: 0.0,
            };
        }
        let share = 1.0 - pow2(u32::try_from(m).unwrap_or(0)).recip();
        Cost {
            sent: share * Self::state_bytes(),
            seconds: share * self.part_bytes() / NETWORK + self.pass_seconds(),
        }
    }

    /// The gate on qubit `q` after the swap `swap`.
    fn gate_cost(&self, swap: usize, q: u32) -> Cost {
        if self.global(Self::position(swap, q)) {
            let share = if self.half { 0.5 } else { 1.0 };
            Cost {
                sent: share * Self::state_bytes(),
                seconds: share * self.part_bytes() / NETWORK + self.pass_seconds(),
            }
        } else {
            Cost {
                sent: 0.0,
                seconds: self.pass_seconds(),
            }
        }
    }

    fn total(&self, swap: usize) -> Cost {
        let mut all = self.swap_cost(swap);
        for q in CIRCUIT {
            let c = self.gate_cost(swap, q);
            all.sent += c.sent;
            all.seconds += c.seconds;
        }
        all
    }

    fn ratio(&self) -> f64 {
        self.total(self.swap).sent / self.total(0).sent
    }
}

impl Figure for Ranks {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let r = self.count();
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "30 qubits, 16 GiB, on {r} ranks of {} each",
                bytes(self.part_bytes())
            ),
        );
        let first = self.first_global();
        let globals: Vec<usize> = (first..RANK_QUBITS).map(|p| p as usize).collect();
        svg.text(
            (8.0, 32.0),
            "lf-small lf-muted",
            &format!(
                "global positions, the top of the index: {}",
                joined(&globals)
            ),
        );
        let w = 384.0 / f64::from(r);
        for k in 0..r {
            let x = 8.0 + w * f64::from(k);
            svg.rect((x + 1.0, 40.0, w - 2.0, 22.0), 3.0, "lf-c2");
            let label = if w >= 48.0 {
                format!("rank {k}")
            } else {
                format!("r{k}")
            };
            svg.text((x + w / 2.0, 55.0), "lf-mid lf-tiny", &label);
        }
        let mut rows: Vec<(String, Cost)> = Vec::new();
        if self.swap > 0 {
            rows.push((
                format!("swap {}", SWAP_NAMES[self.swap]),
                self.swap_cost(self.swap),
            ));
        }
        for q in CIRCUIT {
            let p = Self::position(self.swap, q);
            let place = if self.global(p) { "global" } else { "local" };
            rows.push((
                format!("H q{q}: position {p}, {place}"),
                self.gate_cost(self.swap, q),
            ));
        }
        let most = Self::state_bytes();
        for (k, (name, cost)) in rows.iter().enumerate() {
            let y = 86.0 + 22.0 * k as f64;
            svg.text((8.0, y), "lf-small", name);
            svg.rect((196.0, y - 9.0, 140.0, 10.0), 2.0, "lf-soft");
            if cost.sent > 0.0 {
                svg.rect(
                    (196.0, y - 9.0, 140.0 * cost.sent / most, 10.0),
                    2.0,
                    "lf-fill-bad",
                );
            }
            let sent = if cost.sent > 0.0 {
                bytes(cost.sent)
            } else {
                "none".to_owned()
            };
            svg.text((392.0, y), "lf-small lf-end", &sent);
        }
        let now = self.total(self.swap);
        let before = self.total(0);
        svg.text(
            (8.0, 260.0),
            "lf-small",
            &format!(
                "Sent in all: {}; with no swap {}: {}%.",
                bytes(now.sent),
                bytes(before.sent),
                tidy(100.0 * self.ratio(), 2)
            ),
        );
        svg.text(
            (8.0, 282.0),
            "lf-small",
            &format!(
                "Model time: {} s; with no swap {} s.",
                tidy(now.seconds, 2),
                tidy(before.seconds, 2)
            ),
        );
        svg.text(
            (8.0, 306.0),
            "lf-small lf-muted",
            &format!(
                "A global gate: every rank sends {} of its part.",
                if self.half { "half" } else { "all" }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("ranks", "Ranks", &["2", "4", "8", "16"], self.ranks),
            pick("swap", "Swap first", &SWAP_NAMES, self.swap),
            pick(
                "exchange",
                "A global gate sends",
                &["whole part", "half part"],
                usize::from(self.half),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(r) = action.picked("ranks") {
            self.ranks = r.min(RANK_COUNTS.len() - 1);
        } else if let Some(s) = action.picked("swap") {
            self.swap = s.min(SWAPS.len() - 1);
        } else if let Some(e) = action.picked("exchange") {
            self.half = e == 1;
        }
    }

    fn readout(&self) -> String {
        let now = self.total(self.swap);
        let before = self.total(0);
        let swap = if self.swap == 0 {
            "with no swap".to_owned()
        } else {
            format!("after the swap {}", SWAP_NAMES[self.swap])
        };
        format!(
            "On {} ranks, {swap}, the six gates send {} over the network in all, {}% of the {} without a swap, and take {} s by the model.",
            self.count(),
            bytes(now.sent),
            tidy(100.0 * self.ratio(), 2),
            bytes(before.sent),
            tidy(now.seconds, 2),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "ranks" => is(want, f64::from(self.count())),
            "under_half" => yes(want, self.ratio() < 0.5),
            "sent_max_gib" => at_most(want, self.total(self.swap).sent / GIB),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_1_SQRT_2;
    use std::ops::{Add, Mul};

    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, k: usize) -> Action {
        Action::Pick(id.to_owned(), k)
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn lesson() -> Lesson {
        simulation()
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("quantum.simulation.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> (f64, f64) {
        match &question(lesson, key).answer {
            Answer::Number {
                value, tolerance, ..
            } => (*value, *tolerance),
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let question = question(lesson, key);
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    fn words(lesson: &Lesson) -> String {
        let mut all = String::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push_str(body),
                Step::Figure { caption, .. } => all.push_str(caption),
                Step::Question(q) => {
                    all.push_str(&q.prompt);
                    all.push_str(&q.explain);
                    all.push_str(&q.hint);
                    if let Answer::Choice { options, .. } | Answer::Multi { options, .. } =
                        &q.answer
                    {
                        for o in options {
                            all.push_str(o);
                        }
                    }
                }
            }
            all.push('\n');
        }
        all
    }

    // A complex number and the loops of the lesson, as it prints them.

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct C {
        re: f64,
        im: f64,
    }

    impl C {
        const fn new(re: f64, im: f64) -> Self {
            Self { re, im }
        }

        fn near(self, o: Self) -> bool {
            (self.re - o.re).abs() < 1e-12 && (self.im - o.im).abs() < 1e-12
        }
    }

    impl Add for C {
        type Output = Self;
        fn add(self, o: Self) -> Self {
            Self::new(self.re + o.re, self.im + o.im)
        }
    }

    impl Mul for C {
        type Output = Self;
        fn mul(self, o: Self) -> Self {
            Self::new(
                self.re * o.re - self.im * o.im,
                self.re * o.im + self.im * o.re,
            )
        }
    }

    fn apply(state: &mut [C], q: usize, m: [[C; 2]; 2]) {
        let step = 1 << q;
        for i in 0..state.len() {
            if i & step == 0 {
                let j = i | step;
                let (a, b) = (state[i], state[j]);
                state[i] = m[0][0] * a + m[0][1] * b;
                state[j] = m[1][0] * a + m[1][1] * b;
            }
        }
    }

    // These two are the lesson's code, word for word.

    /// Qubit `q` on up to `threads` threads (a power of two):
    /// equal chunks, each a whole number of blocks.
    fn apply_chunks(state: &mut [C], q: usize, m: [[C; 2]; 2], threads: usize) {
        let block = 2 << q; // 2^(q+1) amplitudes: whole pairs
        let chunk = (state.len() / threads).max(block);
        std::thread::scope(|s| {
            for part in state.chunks_mut(chunk) {
                s.spawn(move || apply(part, q, m));
            }
        });
    }

    /// The top qubit, q = n − 1, on `threads` threads: the halves zipped.
    fn apply_top(state: &mut [C], m: [[C; 2]; 2], threads: usize) {
        let half = state.len() / 2;
        let (lo, hi) = state.split_at_mut(half);
        let each = (half / threads).max(1);
        std::thread::scope(|s| {
            for (a, b) in lo.chunks_mut(each).zip(hi.chunks_mut(each)) {
                s.spawn(move || {
                    for (x, y) in a.iter_mut().zip(b.iter_mut()) {
                        let (u, v) = (*x, *y);
                        *x = m[0][0] * u + m[0][1] * v;
                        *y = m[1][0] * u + m[1][1] * v;
                    }
                });
            }
        });
    }

    fn sample(n: usize) -> Vec<C> {
        (0..1_usize << n)
            .map(|i| {
                let t = (i * 31 + 7) as f64;
                C::new((t * 0.37).sin(), (t * 0.61).cos())
            })
            .collect()
    }

    fn any_gate() -> [[C; 2]; 2] {
        [
            [C::new(0.6, 0.0), C::new(0.0, 0.8)],
            [C::new(0.0, 0.8), C::new(0.6, 0.0)],
        ]
    }

    #[test]
    fn the_parallel_loops_are_the_plain_loop() {
        let n = 6;
        let m = any_gate();
        for q in 0..n {
            for threads in [1, 2, 4, 8, 64] {
                let mut plain = sample(n);
                apply(&mut plain, q, m);
                let mut split = sample(n);
                apply_chunks(&mut split, q, m, threads);
                assert!(plain.iter().zip(&split).all(|(a, b)| a.near(*b)));
            }
        }
        for threads in [1, 2, 4, 8, 32, 64] {
            let mut plain = sample(n);
            apply(&mut plain, n - 1, m);
            let mut zipped = sample(n);
            apply_top(&mut zipped, m, threads);
            assert!(plain.iter().zip(&zipped).all(|(a, b)| a.near(*b)));
        }
        // The text prints both, as they are here.
        let all = words(&lesson());
        for line in [
            "fn apply_chunks(state: &mut [C], q: usize, m: [[C; 2]; 2], threads: usize) {",
            "    let chunk = (state.len() / threads).max(block);",
            "            s.spawn(move || apply(part, q, m));",
            "fn apply_top(state: &mut [C], m: [[C; 2]; 2], threads: usize) {",
            "    let (lo, hi) = state.split_at_mut(half);",
            "        for (a, b) in lo.chunks_mut(each).zip(hi.chunks_mut(each)) {",
        ] {
            assert!(all.contains(line), "{line}");
        }
    }

    // Single against double precision, on one fixed circuit.

    fn lcg(s: &mut u64) -> u64 {
        *s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        *s >> 33
    }

    /// H (0), T (1) or CNOT (2), its target and its control.
    fn circuit(n: usize, count: usize) -> Vec<(u8, usize, usize)> {
        let mut s = 12_345_u64;
        (0..count)
            .map(|_| {
                let g = (lcg(&mut s) % 3) as u8;
                let q = (lcg(&mut s) % n as u64) as usize;
                let mut c = (lcg(&mut s) % n as u64) as usize;
                if c == q {
                    c = (c + 1) % n;
                }
                (g, q, c)
            })
            .collect()
    }

    macro_rules! run_in {
        ($t:ty, $name:ident) => {
            #[allow(clippy::unnecessary_cast, clippy::useless_conversion)]
            fn $name(n: usize, gates: &[(u8, usize, usize)]) -> Vec<(f64, f64)> {
                let mut re = vec![0.0 as $t; 1 << n];
                let mut im = vec![0.0 as $t; 1 << n];
                re[0] = 1.0;
                let r = FRAC_1_SQRT_2 as $t;
                for &(g, q, c) in gates {
                    let step = 1_usize << q;
                    for i in 0..1_usize << n {
                        if i & step != 0 {
                            continue;
                        }
                        let j = i | step;
                        match g {
                            0 => {
                                let (ar, ai, br, bi) = (re[i], im[i], re[j], im[j]);
                                re[i] = r * (ar + br);
                                im[i] = r * (ai + bi);
                                re[j] = r * (ar - br);
                                im[j] = r * (ai - bi);
                            }
                            1 => {
                                let (br, bi) = (re[j], im[j]);
                                re[j] = r * (br - bi);
                                im[j] = r * (br + bi);
                            }
                            _ => {
                                if i & (1 << c) != 0 {
                                    re.swap(i, j);
                                    im.swap(i, j);
                                }
                            }
                        }
                    }
                }
                re.iter()
                    .zip(&im)
                    .map(|(a, b)| (f64::from(*a), f64::from(*b)))
                    .collect()
            }
        };
    }

    run_in!(f32, run_f32);
    run_in!(f64, run_f64);

    fn norm(v: &[(f64, f64)]) -> f64 {
        v.iter().map(|(x, y)| x * x + y * y).sum()
    }

    #[test]
    fn single_precision_loses_length_in_step() {
        let n = 12;
        let mut losses = Vec::new();
        for count in [1_000, 10_000] {
            let gates = circuit(n, count);
            let a = run_f32(n, &gates);
            let b = run_f64(n, &gates);
            let (n32, n64) = (norm(&a), norm(&b));
            losses.push(1.0 - n32);
            if count == 1_000 {
                assert!((1.4e-5..1.7e-5).contains(&(1.0 - n32)), "{n32}");
                assert!((n64 - 1.0).abs() < 1e-13, "{n64}");
            } else {
                assert!((1.4e-4..1.7e-4).contains(&(1.0 - n32)), "{n32}");
                assert!((n64 - 1.0).abs() < 1e-11, "{n64}");
                let worst = a
                    .iter()
                    .zip(&b)
                    .map(|((ar, ai), (br, bi))| (ar - br).hypot(ai - bi))
                    .fold(0.0, f64::max);
                assert!((3.0e-6..4.0e-6).contains(&worst), "{worst}");
                // After a rescale, the overlap with the f64 vector.
                let (mut re, mut im) = (0.0, 0.0);
                for ((ar, ai), (br, bi)) in a.iter().zip(&b) {
                    re += ar * br + ai * bi;
                    im += ar * bi - ai * br;
                }
                let fidelity = (re * re + im * im) / n32 / n64;
                assert!(1.0 - fidelity < 2e-11, "{fidelity}");
                assert!(1.0 - fidelity > 1e-12, "{fidelity}");
            }
        }
        // Ten times the gates, about ten times the loss.
        let ratio = losses[1] / losses[0];
        assert!((9.5..10.5).contains(&ratio), "{ratio}");
        // 1/√2 in f32, and the shrink of one pair by H.
        let r = f64::from(FRAC_1_SQRT_2 as f32);
        assert_eq!(format!("{:.8}", FRAC_1_SQRT_2 as f32), "0.70710677");
        assert!(r < FRAC_1_SQRT_2);
        let shrink = 1.0 - 2.0 * r * r;
        assert!((3.3e-8..3.5e-8).contains(&shrink), "{shrink}");
        // 2⁻²⁴ ≈ 6 × 10⁻⁸; a million shots: about 10⁻³.
        assert!((pow2(24).recip() - 6e-8).abs() < 0.1e-8);
        assert!((1e6_f64.sqrt().recip() - 1e-3).abs() < 1e-12);
    }

    #[test]
    fn the_numbers_of_the_text() {
        let lesson = lesson();
        // The table.
        for (n, want) in [
            (26, "1 GiB"),
            (30, "16 GiB"),
            (34, "256 GiB"),
            (40, "16 TiB"),
            (45, "512 TiB"),
        ] {
            assert_eq!(bytes(vector_bytes(n, false)), want);
        }
        assert_eq!(1_u64 << 45, 35_184_372_088_832);
        assert_eq!(1_u64 << 40, 1_099_511_627_776);
        // bytes: 36 qubits.
        assert_eq!(asked(&lesson, "bytes").0, vector_bytes(36, false) / GIB);
        assert_eq!(vector_bytes(36, false) / GIB, 1024.0);
        // The machines.
        assert_eq!(1888 * 256 + 128 * 512 + 32 * 1024, 581_632);
        assert_eq!(bytes(MACHINES[3].2), "568 TiB");
        assert_eq!(4 * 96 + 4 * 120, 864);
        assert_eq!(decimal(MACHINES[4].2), "5.08 PB");
        let most: Vec<u32> = MACHINES.iter().map(|m| most_qubits(m.2, false)).collect();
        assert_eq!(most, vec![29, 29, 38, 45, 48]);
        let single: Vec<u32> = MACHINES.iter().map(|m| most_qubits(m.2, true)).collect();
        assert_eq!(single, vec![30, 30, 39, 46, 49]);
        assert_eq!(48 - 29, 19);
        assert_eq!(decimal(vector_bytes(29, false)), "8.59 GB");
        assert_eq!(decimal(vector_bytes(30, false)), "17.2 GB");
        assert_eq!(decimal(vector_bytes(48, false)), "4.5 PB");
        assert_eq!(bytes(vector_bytes(48, false)), "4 PiB");
        // From 46 qubits only the largest machine holds the vector.
        assert!(vector_bytes(46, false) > MACHINES[3].2);
        assert!(vector_bytes(45, false) <= MACHINES[3].2);
        // GPUs: 96 GB holds 32 qubits, 64 GB holds 31.
        assert_eq!(most_qubits(96e9, false), 32);
        assert_eq!(most_qubits(64e9, false), 31);
        // The time of a gate at 200 GB/s.
        let gate = |n: u32| 2.0 * vector_bytes(n, false) / 200e9;
        assert!((2.0 * vector_bytes(30, false) / 1e9 - 34.4).abs() < 0.05);
        assert!((gate(30) - 0.17).abs() < 0.005);
        assert!((1000.0 * gate(30) / 60.0 - 3.0).abs() < 0.2);
        assert!((1024.0 * 1000.0 * gate(30) / 86_400.0 - 2.0).abs() < 0.05);
        let (value, tolerance) = asked(&lesson, "gatetime");
        assert!((gate(32) - value).abs() < tolerance / 2.0, "{}", gate(32));
        assert!((2.0 * vector_bytes(32, false) / 1e9 - 137.4).abs() < 0.05);
        assert!((vector_bytes(32, false) / 1e9 - 68.7).abs() < 0.05);
        assert!((pow2(31) * 28.0 / 1e9 - 60.0).abs() < 0.2);
        // The intensity: 28 FLOP for 64 bytes.
        assert_eq!(2 * 6 + 2, 14);
        assert!((28.0_f64 / 64.0 - 0.44).abs() < 0.005);
        // Strides: 2^q × 16 bytes; 4 KiB at q = 8, 2 MiB at q = 17.
        assert_eq!(16 << 8, 4096);
        assert_eq!(16 << 17, 2 * 1024 * 1024);
        assert_eq!(bytes(16.0 * pow2(29)), "8 GiB");
        // exchange: 40 qubits over 1 024 ranks.
        let part = vector_bytes(40, false) / 1024.0;
        assert_eq!(asked(&lesson, "exchange").0, part / GIB);
        assert!((part / NETWORK - 0.69).abs() < 0.005);
        assert!((2.0 * part / RANK_MEMORY - 0.17).abs() < 0.005);
        let ratio = (part / NETWORK + 2.0 * part / RANK_MEMORY) / (2.0 * part / RANK_MEMORY);
        assert!((ratio - 5.0).abs() < 0.01, "{ratio}");
        // density: the qubits of 34 as a density matrix.
        let budget = vector_bytes(34, false);
        let m = (1..40)
            .take_while(|m| 16.0 * 4f64.powi(*m) <= budget)
            .last();
        assert_eq!(m, Some(17));
        assert_eq!(asked(&lesson, "density").0, 17.0);
        // 2019: 53 qubits are 128 PiB.
        assert_eq!(bytes(vector_bytes(53, false)), "128 PiB");
    }

    #[test]
    fn memory_goals() {
        let lesson = lesson();
        let (mut f, g) = goal(&lesson, "server");
        assert!(!f.reached(&g));
        f.act(&set("n", 29.0));
        assert!(f.reached(&g));
        assert!(f.readout().contains("29 qubits"));
        f.act(&press("single"));
        assert!(!f.reached(&g), "in single precision 30 is the answer");
        f.act(&set("n", 30.0));
        assert!(f.reached("precision=single&largest_for=server"));
        // The largest machine.
        let mut f = Memory::new(&fig("sv-memory"));
        f.act(&set("n", 48.0));
        assert!(f.reached("precision=double&largest_for=jupiter&fits=jupiter"));
        assert!(!f.reached("fits=lumi"));
        assert!(f.draw().contains("4 PiB"));
        f.act(&set("n", 49.0));
        assert!(!f.reached("fits=jupiter"));
        assert!(f.readout().contains("none of the five"));
        // Drawing: the five machines and the scale.
        let f = Memory::new(&fig("sv-memory"));
        let d = f.draw();
        for (_, name, _, shown) in MACHINES {
            assert!(d.contains(name) && d.contains(shown), "{name}");
        }
        for word in [
            "1 GiB",
            "1 TiB",
            "1 PiB",
            "log scale",
            "16 GiB",
            "too small",
        ] {
            assert!(d.contains(word), "{word}");
        }
        assert!(f.readout().contains(
            "fits a Snellius high-memory node, all of LUMI-C and all of the JUPITER Booster."
        ));
    }

    #[test]
    fn the_kernel_walks_the_real_loop() {
        // Every target: 8 pairs, 4 lines in a pass.
        for q in 0..4 {
            let mut f = Kernel::new(&fig("sv-kernel").set("target", q));
            f.act(&press("run"));
            assert!(f.done());
            assert_eq!(f.walked, 8);
            assert_eq!(f.lines(), vec![0, 1, 2, 3]);
            assert_eq!(f.split(), if q >= 2 { 8 } else { 0 });
        }
        // The pairs in loop order.
        assert_eq!(
            loop_pairs(16, 2),
            vec![
                (0, 4),
                (1, 5),
                (2, 6),
                (3, 7),
                (8, 12),
                (9, 13),
                (10, 14),
                (11, 15)
            ]
        );
        let lesson = lesson();
        let (mut f, g) = goal(&lesson, "split");
        assert!(!f.reached(&g));
        f.act(&choose("target", 3));
        f.act(&press("run"));
        assert!(!f.reached(&g), "qubit 3 is not the lowest");
        f.act(&choose("target", 2));
        f.act(&press("step"));
        assert!(!f.reached(&g));
        assert!(f.readout().contains("0 and 4, in lines 0 and 1"));
        for _ in 0..7 {
            f.act(&press("step"));
        }
        assert!(f.reached(&g));
        f.act(&press("step"));
        assert!(f.reached(&g), "a step past the end does nothing");
        let d = f.draw();
        assert!(d.contains("64 bytes apart") && d.contains("Two streams"));
        f.act(&press("reset"));
        assert!(f.draw().contains("Press Step"));
    }

    #[test]
    fn threads_and_races() {
        // Equal chunks are safe exactly when a chunk holds whole blocks.
        for q in 0..5 {
            for t in THREAD_COUNTS {
                let races = loop_pairs(32, q)
                    .into_iter()
                    .filter(|(i, j)| owner(*i, 32, q, t, false) != owner(*j, 32, q, t, false))
                    .count();
                assert_eq!(races == 0, (32 / t).is_multiple_of(2 << q), "{q} {t}");
                let zipped = loop_pairs(32, q)
                    .into_iter()
                    .filter(|(i, j)| owner(*i, 32, q, t, true) != owner(*j, 32, q, t, true))
                    .count();
                assert_eq!(zipped, 0);
                // Every thread gets the same share.
                for zip in [false, true] {
                    for k in 0..t {
                        let mine = (0..32).filter(|i| owner(*i, 32, q, t, zip) == k).count();
                        assert_eq!(mine, 32 / t);
                    }
                }
            }
        }
        // For qubit 2, at most 4 threads with equal chunks.
        let safe = THREAD_COUNTS
            .iter()
            .filter(|t| (32 / **t).is_multiple_of(8))
            .max()
            .copied();
        assert_eq!(safe, Some(4));
        let lesson = lesson();
        let (mut f, g) = goal(&lesson, "race");
        assert!(!f.reached(&g));
        f.act(&choose("target", 4));
        f.act(&choose("threads", 2));
        assert!(!f.reached(&g));
        assert!(f.reached("races=16"));
        assert!(f.draw().contains("16 of 16 pairs"));
        f.act(&choose("split", 1));
        assert!(f.reached(&g));
        assert!(f.readout().contains("no race"));
        // Thread 0 holds 0 to 3 and 16 to 19.
        let t = Threads::new(
            &fig("sv-threads")
                .set("target", 4)
                .set("threads", 4)
                .set("zip", "1"),
        );
        let zero: Vec<usize> = (0..32).filter(|i| t.owner(*i) == 0).collect();
        assert_eq!(zero, vec![0, 1, 2, 3, 16, 17, 18, 19]);
        // The bandwidth model: 2.5 from 3 threads on.
        assert!((t.speedup() - 2.5).abs() < 1e-12);
        let mut one = Threads::new(&fig("sv-threads"));
        assert!((one.speedup() - 1.0).abs() < 1e-12);
        one.act(&choose("threads", 1));
        assert!((one.speedup() - 2.0).abs() < 1e-12);
        assert!(one.draw().contains("speed-up 2×"));
    }

    #[test]
    fn ranks_and_swaps() {
        let f = Ranks::new(&fig("sv-ranks"));
        assert_eq!(f.count(), 4);
        assert_eq!(f.first_global(), 28);
        assert!((f.total(0).sent / GIB - 64.0).abs() < 1e-9);
        let sent = |swap: usize| f.total(swap).sent / GIB;
        assert!((sent(1) - 40.0).abs() < 1e-9);
        assert!((sent(2) - 24.0).abs() < 1e-9);
        assert!((sent(3) - 12.0).abs() < 1e-9);
        assert_eq!(tidy(100.0 * 24.0 / 64.0, 2), "37.5");
        assert_eq!(tidy(100.0 * 12.0 / 64.0, 2), "18.75");
        assert_eq!(tidy(100.0 * 40.0 / 64.0, 2), "62.5");
        // The goal.
        let lesson = lesson();
        let (mut f, g) = goal(&lesson, "swap");
        assert!(!f.reached(&g));
        f.act(&choose("swap", 1));
        assert!(!f.reached(&g), "29 ↔ 0 moves a qubit the circuit uses");
        f.act(&choose("swap", 2));
        assert!(f.reached(&g));
        assert!(f.reached("sent_max_gib=24"));
        f.act(&choose("swap", 3));
        assert!(f.reached(&g));
        let d = f.draw();
        assert!(d.contains("swap 28, 29 ↔ 2, 3") && d.contains("18.75%"));
        // Two ranks: one global qubit; half parts halve every global gate.
        let mut two = Ranks::new(&fig("sv-ranks").set("ranks", 2));
        assert!((two.total(0).sent / GIB - 48.0).abs() < 1e-9);
        two.act(&choose("exchange", 1));
        assert!((two.total(0).sent / GIB - 24.0).abs() < 1e-9);
        // The swap moves the same share whatever the scheme.
        assert!((two.swap_cost(2).sent / GIB - 8.0).abs() < 1e-9);
        // Sixteen ranks: qubits 26 to 29 are global, and the drawing says so.
        let sixteen = Ranks::new(&fig("sv-ranks").set("ranks", 16));
        assert_eq!(sixteen.first_global(), 26);
        assert!(sixteen.draw().contains("26, 27, 28 and 29"));
        assert!(sixteen.draw().contains("r15"));
        // Time: a local pass on 4 GiB at 200 GB/s, and a global gate.
        let f = Ranks::new(&fig("sv-ranks"));
        let local = f.gate_cost(0, 0).seconds;
        assert!((local - 2.0 * 4.0 * GIB / 200e9).abs() < 1e-12);
        let global = f.gate_cost(0, 29).seconds;
        assert!((global - local - 4.0 * GIB / 25e9).abs() < 1e-12);
    }

    #[test]
    fn the_lesson_keeps_to_the_bar() {
        let lesson = lesson();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        // A figure is always followed by a question, and never more than
        // two text steps in a row.
        let mut texts = 0;
        for (k, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[k + 1], Step::Question(_)));
            }
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "step {k}");
        }
        let all = words(&lesson);
        assert!(!all.contains('\u{2014}'), "an em dash");
        assert!(
            !all.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
            "a combining mark"
        );
        for figure_spec in ["sv-memory", "sv-kernel", "sv-threads", "sv-ranks"] {
            let f = figure(&fig(figure_spec)).expect("a figure");
            let (w, _) = f.size();
            assert!(w <= 400);
        }
    }
}
