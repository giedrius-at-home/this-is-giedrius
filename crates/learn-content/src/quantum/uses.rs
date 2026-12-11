//! Lesson 5 of the quantum course: what quantum algorithms are, which
//! speed-ups they give, what breaking RSA would take, where a speed-up
//! pays for the slowness of error-corrected gates, and what error
//! correction costs.
//!
//! Its figures: Grover's search on 16 or 32 amplitudes, oracle and
//! diffusion step by step from a real statevector; a periodic state on a
//! register of five qubits and the quantum Fourier transform, run as a
//! circuit of H and controlled phases; the crossover of a quantum and a
//! classical machine at the rates Hoefler, Häner and Troyer give; and the
//! surface code's logical error and qubit count from a scaling formula
//! whose constants are the model's.
//!
//! Sources, all read on 9 December 2026: Grover, arXiv:quant-ph/9605043
//! (STOC 1996); Boyer, Brassard, Høyer and Tapp, arXiv:quant-ph/9605034
//! (Fortschritte der Physik 46, 493, 1998); Bennett, Bernstein, Brassard and
//! Vazirani, arXiv:quant-ph/9701001 (SIAM Journal on Computing 26, 1510,
//! 1997); Shor, arXiv:quant-ph/9508027 (SIAM Journal on Computing 26, 1484,
//! 1997); Gidney and Ekerå, arXiv:1905.09749 (Quantum 5, 433, 2021);
//! Gidney, arXiv:2505.15917 (2025); Vandersypen and others,
//! arXiv:quant-ph/0112176 (Nature 414, 883, 2001); Smolin, Smith and Vargo,
//! arXiv:1301.7007 (Nature 499, 163, 2013); NIST's pages of FIPS 203, 204
//! and 205; AIVD's news page of 3 December 2024 and the PQC migration
//! handbook, second edition (CWI repository); Hoefler, Häner and Troyer,
//! arXiv:2307.00523 (Communications of the ACM, 2023); Babbush and others,
//! arXiv:2011.04149 (PRX Quantum 2, 010103, 2021); Aaronson, "Read the fine
//! print" (scottaaronson.com/papers/qml.pdf); Tang, arXiv:1807.04271;
//! Preskill, arXiv:1801.00862 (Quantum 2, 79, 2018); Google Quantum AI and
//! collaborators, arXiv:2408.13687 (Nature 638, 920, 2025). Every
//! probability, count and time the lesson states is computed in the tests.

use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::ops::{Add, Mul};

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![uses()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "qalg-grover" => Box::new(Grover::new(spec)),
        "qalg-period" => Box::new(Period::new(spec)),
        "qalg-crossover" => Box::new(Crossover::new(spec)),
        "qalg-code" => Box::new(Code::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn uses() -> Lesson {
    Lesson::new(
        "quantum",
        "uses",
        "What quantum computers may be good for, and what not",
        35,
    )
    .summary("Run Grover's search and the period finding at the heart of Shor's algorithm amplitude by amplitude, say what a quantum computer would break and what it would take, decide from the gate rates whether a speed-up pays within a working fortnight, and count the physical qubits that error correction asks for one logical qubit.")
    .text(
        r"
The last lessons ended at a vector of 2ⁿ amplitudes. A reading of it returns **one** bit string, drawn with the probabilities of the squares. So a quantum computer does not hand you 2ⁿ results: it hands you one sample, and the 2ⁿ amplitudes behind it are never read out. Popular accounts say that a quantum computer 'tries every answer at once'. That misleads, because a sample from a state that holds every answer equally is a random answer, which a coin could give you too.

A **quantum algorithm** is a circuit arranged so that, before the reading, the amplitudes of wrong answers cancel and those of right answers add up, as the two paths to |1⟩ cancelled in *A qubit, without mysticism*. Then one sample, or a few, is likely to be right. This lesson takes the two algorithms that everything else is measured against, Grover's search and Shor's factoring, and then asks the question that matters to a computing centre: for which problems would such a machine pay for itself, and what would it have to be built of.
",
    )
    .text(
        r"
**Grover's search** (Grover, STOC 1996). There are N = 2ⁿ items, one of them marked, and the only way to learn whether item x is marked is to ask a function f(x). Classically you ask item after item: about N/2 questions on average. Grover's circuit starts from the uniform state, H on every qubit, and repeats one **round** of two steps:

1. The **oracle** multiplies the amplitude of the marked item by −1. It is the question f, asked once, of every string in the vector.
2. The **diffusion** step reflects every amplitude about the mean of all of them: a becomes 2m − a. As gates it is H on every qubit, a sign flip on every string but |0…0⟩, and H on every qubit again.

With numbers, for N = 16 and the marked item 11, |1011⟩. Every amplitude starts at 1/4 = 0.25. The oracle makes the marked one −0.25. The mean is now (15 × 0.25 − 0.25)/16 = 0.21875. The reflection sends the fifteen others to 2 × 0.21875 − 0.25 = 0.1875 and the marked one to 2 × 0.21875 + 0.25 = 0.6875. One round has moved the probability of the marked item from 1/16 = 0.0625 to 0.6875² = 0.473.
",
    )
    .figure(
        fig("qalg-grover"),
        "Grover's search on 16 or 32 amplitudes, the marked item 11 drawn dark, the dashed line the mean of all amplitudes. Oracle and Diffusion take one step at a time; One round takes both. The vector is real and computed: the diffusion is H on every qubit, a sign flip on every string but the first, and H again. Below, the probability of reading the marked item and the formula of the next page. Picking a size starts again.",
    )
    .goal(
        "peak",
        "Bring the probability of reading the marked item above 95%.",
        fig("qalg-grover"),
        "p_min=0.95",
        "Three rounds on 16 items give 0.961; on 32 items, four rounds give 0.999. Watch the diffusion step: once the oracle has flipped the marked amplitude below the line, its reflection about the mean lands it far above, while the others, a little above the mean, drop a little below their old height.

Pressing on does not help. A fourth round on 16 items gives 0.582, because the marked amplitude is now so large that the mean, after the oracle, is pulled down, and the reflection overshoots.",
    )
    .hint("Press One round and watch the probability after each round. Stop when it is highest.")
    .text(
        r"
The rounds turn the state at a steady angle. Write sin θ = 1/√N. After k rounds the probability of reading the marked item is exactly

P(k) = sin²((2k + 1)θ)

which Boyer, Brassard, Høyer and Tapp give in closed form (Fortschritte der Physik 46, 493, 1998). It is highest when (2k + 1)θ is nearest a quarter turn, π/2, which for large N is near k = (π/4)√N rounds. After that it falls again: at 16 items, 0.961 after 3 rounds, 0.582 after 4, 0.020 after 6. So a run must stop at the right count, which needs N, or the number of marked items, to be known. The same paper shows how to search when it is not.

The speed-up is quadratic: about √N questions instead of about N. And no quantum algorithm does better on a search with no structure. Bennett, Bernstein, Brassard and Vazirani (SIAM Journal on Computing 26, 1510, 1997) proved that, relative to an oracle chosen uniformly at random, with probability 1, the class NP cannot be solved on a quantum computer in time o(2^(n/2)), and they note that the bound is tight because Grover's algorithm meets it. A quantum computer that searched a list of 2ⁿ in fewer than about 2^(n/2) questions would contradict that theorem.
",
    )
    .about(
        "rounds",
        "A search over N = 2²⁰ = 1 048 576 items has one marked item. How many rounds give the highest probability of reading it?",
        804.0,
        1.0,
        "rounds",
        "θ = arcsin(1/1024) = 0.000 976 6 radians, and (2k + 1)θ comes nearest π/2 at k = π/(4θ) − ½ = 803.7, so 804 rounds, after which the marked item reads with probability 0.999 999 8. The rough rule (π/4)√N = 804.2 gives the same.

Each round asks the oracle once, so that is 804 questions against about 524 288 for a classical search to reach even odds. Answering 1 024, √N, forgets the π/4; and 1 608 rounds, twice the best, would bring the probability back near 0.",
    )
    .hint("sin θ = 1/√N. Find k at which (2k + 1)θ is nearest π/2.")
    .goal(
        "overshoot",
        "On 16 items, find a number of rounds, at least 4, after which the marked item reads with probability under 10%.",
        fig("qalg-grover"),
        "p_max=0.1&rounds_min=4",
        "Six rounds: sin²(13θ) with θ = 14.48° gives 0.020, less than the 0.0625 of no rounds at all. The angle has turned past the quarter turn at 3 rounds and on towards the half turn, where the marked amplitude is back near zero. Five rounds give 0.125, still above 10%.

So 'more of the algorithm' is not 'more likely right'. Grover's search rotates the state at a fixed angle, and a program that does not know how far to rotate it gets a coin toss.",
    )
    .with(fig("qalg-grover"))
    .hint("The best count on 16 items is 3. Keep going past it.")
    .text(
        r"
**Shor's algorithm** (SIAM Journal on Computing 26, 1484, 1997) factors an integer n by finding a **period**. Pick a number a that shares no factor with n. The powers of a modulo n repeat with some period r: for n = 15 and a = 7 they run 1, 7, 4, 13, 1, 7, 4, 13, …, so r = 4. When r is even, a^(r/2) ± 1 often share a factor with n: 7² − 1 = 48 and 7² + 1 = 50, and the greatest common divisors with 15 are 3 and 5. That last step is ordinary arithmetic on a laptop. The hard part is r.

The quantum part fills a register with every x at once, computes aˣ mod n into a second register, and so holds a state in which the first register's amplitudes repeat with period r. Say the second register reads 7: the first then holds the x with 7ˣ mod 15 = 7, that is x = 1, 5, 9, 13, …, each with the same amplitude. Reading it now would give one of them, which tells you nothing. Instead, the circuit applies the **quantum Fourier transform**, which turns basis state x into the amplitudes e^(2πi·xk/N)/√N for every k: a turn by the angle 2π·xk/N on each. For a state that repeats with period r, these turns add up only at k that are multiples of N/r and cancel elsewhere. One reading gives such a k, and k/N ≈ j/r gives r.
",
    )
    .figure(
        fig("qalg-period").set("want", "0,4,8,12,16,20,24,28"),
        "A register of five qubits, 32 amplitudes, holding the strings x = offset, offset + r, offset + 2r, … with equal amplitudes. Set the period and the offset, then apply the quantum Fourier transform: it is run as a circuit of H gates, controlled phase gates and swaps on the vector, not looked up. The bars are probabilities; the largest peak after 0 is read as a fraction k/32 and turned into a period.",
    )
    .goal(
        "period",
        "Find the period whose peaks, after the transform, fall exactly on the indices 0, 4, 8, 12, 16, 20, 24 and 28.",
        fig("qalg-period").set("want", "0,4,8,12,16,20,24,28"),
        "match=1",
        "Period 8. The peaks sit at multiples of N/r = 32/8 = 4, eight of them, each read with probability 1/8. The largest after 0 is 4, and 4/32 = 1/8 gives r = 8.

Period 4 gives peaks at 0, 8, 16 and 24, every 32/4 = 8: the gap between peaks is N/r, not r. And the offset changes no probability at all: it turns the amplitude of each k by an angle, which a reading cannot see. That is why it does not matter which value the second register read.",
    )
    .hint("The peaks are N/r apart, with N = 32.")
    .text(
        r"
Try a period that does not divide 32, such as 3 or 5: the peaks fall between whole indices and spread over their neighbours, and k/32 is only near j/r. Shor's paper takes the register's size q, a power of 2, with n² ≤ q < 2n², so that the nearest fraction with a small denominator is r's; for n = 15 that is q = 256, eight qubits, where the figure uses 32 to stay readable. And a peak can give a divisor of r rather than r: period 6 often reads 16/32 = 1/2. Then the run is repeated, and Shor shows that a few repetitions suffice.

The cost, as Shor states it: O((log n)² (log log n)(log log log n)) steps on the quantum computer, plus polynomial work on a classical one, against the number field sieve, which Shor names as the best known classical method, at exp(c (log n)^(1/3) (log log n)^(2/3)) for a constant c. One is polynomial in the number of digits, the other is not: the gain is **superpolynomial**. But 'best known' is not 'proven best': nobody has proved that factoring needs that long on a classical machine.

What it breaks: RSA rests on factoring; Diffie–Hellman on discrete logarithms, which Shor's paper solves the same way, and elliptic-curve keys on discrete logarithms in another group, which the same method solves. What it does not break: symmetric ciphers such as AES and hash functions like SHA-256, which only Grover touches. A k-bit key searched by Grover takes about 2^(k/2) evaluations, so a 128-bit key keeps about 64 bits of security and a 256-bit key about 128. The Dutch PQC migration handbook (AIVD, CWI and TNO, second edition, December 2024) adds that more detailed cost evaluations suggest doubling key lengths may be overly conservative, and that quantum computers are primarily expected to affect public-key cryptography.
",
    )
    .multi(
        "breaks",
        "Which of these hold?",
        &[
            "Shor's algorithm on a large enough error-corrected machine breaks RSA",
            "It also breaks Diffie–Hellman and elliptic-curve keys",
            "AES-128 is broken outright by Shor's algorithm",
            "Against Grover's search, a 256-bit key keeps about 128 bits of security, counted in evaluations of the cipher",
            "ML-KEM is broken by Shor's algorithm, since every public-key method is",
            "RSA-encrypted data sent today is safe until a large quantum computer exists",
        ],
        &[0, 1, 3],
        "RSA rests on factoring, and Diffie–Hellman and elliptic curves on discrete logarithms: both are period finding. No period-finding attack is known on a well-designed symmetric cipher used in the ordinary way, so the best known attack is Grover's search over keys: 2^(256/2) = 2¹²⁸ evaluations.

ML-KEM is the public-key method NIST standardised precisely because its security rests on another problem, Module Learning with Errors, and FIPS 203 calls it believed secure even against adversaries with a quantum computer. And data sent today can be recorded today and decrypted when the machine exists: 'store now, decrypt later', the reason the next page gives for not waiting.",
    )
    .hint("Which problems are period finding? What does Grover do to a k-bit key?")
    .text(
        r"
What would a run take? Gidney and Ekerå (Quantum 5, 433, 2021) estimated that a 2048-bit RSA integer could be factored with **20 million noisy qubits in about 8 hours** (an expected 0.31 days in their table). Gidney (arXiv:2505.15917, May 2025) brought that to **less than a million noisy qubits in less than a week**: 897 864 physical qubits, 1 537 logical ones, 12.07 hours a run and about 9 runs expected, 4.63 days, or 4.96 days a factoring once runs spoiled by logical errors are counted. Both rest on the same stated assumptions: a square grid of qubits with nearest-neighbour connections, a uniform gate error rate of 0.1%, a surface code cycle of 1 µs, and a control system that reacts in 10 µs. These are estimates for machines that do not exist, with every assumption on the page; no such machine has been built.

On real hardware the numbers are tiny. Vandersypen and others (Nature 414, 883, 2001) factored **15** with Shor's algorithm on seven nuclear spins in a molecule, by NMR. Smolin, Smith and Vargo (Nature 499, 163, 2013) then showed that a 'compiled' version, simplified with knowledge of the answer, factors products of any size with two qubits, and concluded that the size of the number factored is not the measure of difficulty.
",
    )
    .text(
        r"
What you do about it today is change the cryptography, not wait for the machine. On 13 August 2024 NIST published three standards: **FIPS 203**, ML-KEM, a key-encapsulation mechanism whose security is related to the Module Learning with Errors problem; **FIPS 204**, ML-DSA, digital signatures on module lattices; and **FIPS 205**, SLH-DSA, stateless hash-based signatures derived from SPHINCS+.

The reason to start before a machine exists is **store now, decrypt later**: data intercepted and stored today can be decrypted once a large enough machine exists, so data that must stay secret for twenty years is at risk now. AIVD, announcing the handbook, adds that a migration may take ten years or longer. For an infrastructure team that means an inventory first: which services, certificates, VPNs, backups and data stores use RSA or elliptic curves, and which of them hold data with a long life.
",
    )
    .choice(
        "estimates",
        "Which statement about the published estimates for RSA-2048 holds, by the papers themselves?",
        &[
            "Gidney (2025) estimates under a week with under a million noisy qubits, assuming 0.1% gate errors, a 1 µs surface code cycle and a 10 µs reaction time",
            "A machine of about a million qubits factored a 2048-bit RSA integer in 2025",
            "Gidney (2025) needs fewer qubits than Gidney and Ekerå (2021) because it assumes gates ten times better",
            "The million counts logical qubits, each an error-corrected qubit",
        ],
        0,
        "Gidney states exactly these assumptions, the same as in 2021: the twentyfold fewer qubits come from the algorithm, mainly approximate residue arithmetic, denser 'yoked' storage of idle qubits and magic state cultivation, at the price of more time, about 5 days instead of 8 hours.

No such machine exists: these are estimates. And the million are physical qubits; the logical ones number 1 537, so each logical qubit costs hundreds of physical ones, which the last part of this lesson computes.",
    )
    .hint("Read each as run, estimated or extrapolated, and ask which kind of qubit is counted.")
    .text(
        r"
Shor's gain is superpolynomial. Grover's is only quadratic, and most proposed uses rest on speed-ups of that kind. Does a quadratic speed-up pay? Hoefler, Häner and Troyer (Communications of the ACM, 2023) compare one chip of today, an NVIDIA A100 or a hypothetical ASIC with as many transistors, with an optimistic future quantum computer: 10 000 error-corrected logical qubits, 10 µs a logical gate, all-to-all connectivity. Counting 16-bit floating-point operations (for the quantum machine only the multiplication of the 10-bit mantissa, which favours it), the GPU does 195 Top/s and the ASIC 550 Top/s; the quantum machine 10.5 kop/s, more than ten orders of magnitude slower.

If a problem needs N calls of a function on the quantum machine and N^s on the classical one, both doing M operations a call, the classical time N^s·M ÷ r_C passes the quantum N·M ÷ r_Q only beyond N* = (r_C/r_Q)^(1/(s − 1)) calls. They ask how many operations a call may take for the crossover to come within 10⁶ seconds, about two weeks: 0.2 for a quadratic speed-up, 45 800 for a cubic, 2 800 000 for a quartic. Their words: quadratic speedups are insufficient for practical quantum advantage. Babbush and others (PRX Quantum 2, 010103, 2021) reach the same conclusion from the surface code: at a code distance of about 30 and 1 µs a cycle, one Toffoli gate takes about 170 µs, and for a quadratic speed-up the crossover comes after T* = t_Q²/t_C, about 2.4 hours for a call of 100 Toffoli gates against one core, and about 100 days against 1 000 cores.
",
    )
    .figure(
        fig("qalg-crossover").set("ops", 3),
        "Time against problem size, both on logarithmic scales: the quantum machine's line rises with N, the classical one with N², N³ or N⁴. The rates are Hoefler, Häner and Troyer's for 16-bit floating point, shown as the model's inputs: 10.5 kop/s for their future quantum computer, 550 Top/s for a hypothetical ASIC with the A100's transistor count or 195 Top/s for the A100 itself. The ring marks the crossover; the dashed line is 10⁶ seconds, about two weeks.",
    )
    .goal(
        "least",
        "With 1 000 operations a call, find the least speed-up whose crossover comes within two weeks.",
        fig("qalg-crossover").set("ops", 3),
        "least=1&ops=3",
        "Cubic. Quadratic crosses at N* = 550 × 10¹² ÷ 10 500 = 5.2 × 10¹⁰ calls, after 5.0 × 10⁹ seconds, about 158 years. Cubic crosses at √(5.2 × 10¹⁰) = 228 869 calls, after about 6 hours; quartic at 3 742 calls, after 6 minutes.

The exponent works on the ratio of the rates: it is the (s − 1)-th root of 5.2 × 10¹⁰ that sets the crossover, so each step from quadratic to cubic to quartic shortens it enormously, while a tenfold faster quantum machine, at quadratic, would still leave 1.6 years.",
    )
    .hint("Change only the kind of speed-up, and read the crossover time.")
    .about(
        "crossover",
        "Babbush and others take a quantum call of 100 Toffoli gates, t_Q = 17 ms, against a classical call of t_C = 33 ns on one core. For a quadratic speed-up the crossover time is T* = t_Q²/t_C. How many hours is that?",
        2.43,
        0.05,
        "hours",
        "0.017² ÷ (33 × 10⁻⁹) = 2.89 × 10⁻⁴ ÷ 3.3 × 10⁻⁸ = 8 758 s, which is 2.43 hours, the paper's 2.4 hours. It needs M > t_Q/t_C = 515 000 calls before the quantum machine is ahead.

That looks encouraging, and the paper explains why it is not: one core is the wrong opponent for problems that split over cores, and with 1 000 cores they find about 100 days. Their realistic case, simulated annealing at 512 qubits, gives 320 days against a single core. Squaring t_Q is what makes slow gates so costly: twice the time a call, four times the crossover.",
    )
    .hint("Square 0.017 s, divide by 33 × 10⁻⁹ s, and divide by 3 600.")
    .text(
        r"
What is left is the use the idea began with: **simulating quantum systems**, molecules and materials, which Feynman proposed in 1982 (International Journal of Theoretical Physics 21). Hoefler, Häner and Troyer find the most promising candidates to be small-data problems with an exponential speed-up, and name chemistry and materials science as the most promising application. Their other condition is input: at one gate a bit, their machine reads about 1 Gbit/s, so it suits 'big compute' problems on small data, not big data. Aaronson's 'Read the fine print' makes the same point about quantum machine learning: the claimed exponential speed-ups of the HHL algorithm for linear systems hold only if the input can be loaded quickly, the matrix is sparse and well conditioned, and you need only a few statistics of the answer, not the answer itself. And Ewin Tang (arXiv:1807.04271, 2018) found a classical algorithm for recommendation systems only polynomially slower than the quantum algorithm of Kerenidis and Prakash, which had looked like an exponential speed-up: a speed-up without a proof that classical methods cannot match it is a conjecture.

Nor are quantum computers known to solve NP-complete problems quickly. The theorem of Bennett and others above says that treated as search without structure, such a problem gains only the square root; Aaronson writes that quantum computers might 'maybe achieve a modest speedup' on NP-hard optimisation problems, 'but no one is sure about the last one'. And today's machines are noisy. Preskill, who named them **NISQ** (Quantum 2, 79, 2018), expected that devices of 50 to 100 qubits may do some things beyond classical computers, that noise limits the size of the circuits they can run reliably, and that 'the 100-qubit quantum computer will not change the world right away'.
",
    )
    .text(
        r"
Every estimate above assumes **error correction**: many noisy physical qubits make one **logical qubit**. In the surface code of distance d, a patch of d² data qubits and d² − 1 measuring ones, 2d² − 1 in all, is read every cycle, and the logical error per cycle falls as

P_L ≈ A × (p/p_th)^((d + 1)/2)

when the physical error p is under a threshold p_th. Each step of 2 in d divides P_L by Λ = p_th/p. Above the threshold, Λ < 1 and more qubits make it worse. Gidney and Ekerå assume that each increase of d by 2 divides the logical error by 10 at a physical error of 10⁻³; A = 0.1 and p_th = 1% reproduce that, and are this lesson's model.

The experiment: Google Quantum AI and collaborators (Nature 638, 920, 2025) ran surface codes of distance 3, 5 and 7 on a superconducting processor. Going from one distance to the next divided the logical error by **Λ = 2.14 ± 0.02**; the distance-7 code, 101 qubits, lost **0.143% per cycle** of 1.1 µs, and its logical qubit lived **2.4 ± 0.3 times** as long as its best physical qubit. In the error budget of their 72-qubit processor, a two-qubit CZ gate errs with 2.8 × 10⁻³, crosstalk and leakage counted apart. What it was: one logical qubit kept as a memory. What it was not: logical gates between logical qubits, which every algorithm needs; and an algorithm like Gidney's asks for about 10⁻¹⁵ per logical qubit per cycle, not 10⁻³.
",
    )
    .figure(
        fig("qalg-code"),
        "The model's logical error per cycle, P_L = 0.1 × (p/1%)^((d + 1)/2), for every odd distance from 3 to 41, on a logarithmic scale, at the physical error p you set; the dark dot is the distance chosen. A = 0.1 and p_th = 1% are the model's constants, chosen to match Gidney and Ekerå's rule of a factor 10 per step of 2 at p = 0.1%. Below, Λ, and the physical qubits of one patch, 2d² − 1, and of the logical qubits you pick, patches only: no routing or magic-state factories. Set p to 1% and above to see where distance stops helping.",
    )
    .goal(
        "distance",
        "At a physical error of 0.1%, find the smallest distance at which the model's logical error per cycle is under 10⁻¹².",
        fig("qalg-code"),
        "p=0.001&least_under=12",
        "Distance 23: P_L = 0.1 × 0.1¹² = 10⁻¹³. At distance 21 it is 0.1 × 0.1¹¹ = 10⁻¹², exactly on the line, not under it. One patch of distance 23 takes 2 × 23² − 1 = 1 057 physical qubits.

At p = 0.5%, Λ is only 2, close to the 2.14 Google measured, and 10⁻¹² needs distance 73, far off the scale: halving Λ more than triples the distance. At p = 1% the error is 0.1 at every distance, and above it grows with d: the threshold.",
    )
    .hint("Each step of 2 in d divides P_L by 10 at p = 0.1%. Start from 10⁻³ at d = 3.")
    .number(
        "qubits",
        "A machine needs 1 000 logical qubits as surface code patches of distance 25, each 2d² − 1 physical qubits. How many physical qubits are that, patches only?",
        1_249_000.0,
        "qubits",
        "2 × 25² − 1 = 1 249 a patch, times 1 000: 1 249 000. Routing space between patches, magic-state factories and spare qubits come on top. Gidney and Ekerå count 2(d + 1)² a logical qubit with the spacing included, 1 352 at d = 25.

Answering 625 000 counts only the d² data qubits and forgets those that measure them. Gidney's 897 864 for 1 537 logical qubits is fewer than this arithmetic gives (1 537 patches of distance 25 would be 1.9 million), because much of his storage uses a denser 'yoked' surface code at 430 physical qubits a logical qubit.",
    )
    .with(fig("qalg-code").set("d", 25))
    .hint("One patch: 2 × 25 × 25 − 1.")
    .text(
        r"
**What you can do now**

- Say why 2ⁿ amplitudes are not 2ⁿ results, and what a quantum algorithm arranges instead.
- Run Grover's search by hand: oracle, reflection about the mean, sin²((2k + 1)θ), the best round count, and why more rounds are worse.
- Find a period from the peaks of a quantum Fourier transform, and turn it into the factors of a small number.
- Say what Shor's algorithm breaks, what Grover does to a symmetric key, and what NIST's FIPS 203, 204 and 205 replace.
- Quote a resource estimate with its assumptions, and tell an estimate from a run.
- Compute the crossover of a polynomial speed-up from two machines' rates, and say why quadratic speed-ups do not pay.
- Count the physical qubits of a logical one, and say what the threshold means.

Next: where these machines stand, and what they need.
",
    )
}

// What the figures share.

/// A complex number: an arrow with a length and an angle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct C {
    re: f64,
    im: f64,
}

impl C {
    const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// A turn by `radians`: length 1.
    fn turn(radians: f64) -> Self {
        Self::new(radians.cos(), radians.sin())
    }

    /// The length squared: the probability, for an amplitude.
    fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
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

impl Mul<f64> for C {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self::new(self.re * k, self.im * k)
    }
}

const ZERO: C = C::new(0.0, 0.0);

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

/// An exponent in superscript digits: −12 gives "⁻¹²".
fn sup(e: i32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut out = String::new();
    if e < 0 {
        out.push('⁻');
    }
    for c in e.unsigned_abs().to_string().chars() {
        out.push(DIGITS[c.to_digit(10).unwrap_or(0) as usize]);
    }
    out
}

/// A number in scientific form: "1.4 × 10⁻³", or plainly when it is
/// between 0.01 and 10 000.
fn sci(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if (0.01..10_000.0).contains(&value.abs()) {
        return tidy(value, if value.abs() < 1.0 { 3 } else { 1 });
    }
    let e = value.abs().log10().floor();
    let mantissa = value / 10f64.powf(e);
    let (mantissa, e) = if (mantissa.abs() - 10.0).abs() < 0.05 {
        (mantissa / 10.0, e + 1.0)
    } else {
        (mantissa, e)
    };
    format!("{} × 10{}", tidy(mantissa, 1), sup(e as i32))
}

/// A duration in seconds as people say it: "6.1 hours", "158 years".
fn duration(seconds: f64) -> String {
    const MINUTE: f64 = 60.0;
    const HOUR: f64 = 3_600.0;
    const DAY: f64 = 86_400.0;
    const YEAR: f64 = 365.25 * DAY;
    let (value, one, many) = if seconds < 1e-3 {
        (seconds * 1e6, "µs", "µs")
    } else if seconds < 1.0 {
        (seconds * 1e3, "ms", "ms")
    } else if seconds < 2.0 * MINUTE {
        (seconds, "second", "seconds")
    } else if seconds < 2.0 * HOUR {
        (seconds / MINUTE, "minute", "minutes")
    } else if seconds < 2.0 * DAY {
        (seconds / HOUR, "hour", "hours")
    } else if seconds < 2.0 * YEAR {
        (seconds / DAY, "day", "days")
    } else {
        (seconds / YEAR, "year", "years")
    };
    let shown = if value >= 10_000.0 {
        sci(value)
    } else if value >= 100.0 {
        tidy(value.round(), 0)
    } else {
        tidy(value, 1)
    };
    format!("{shown} {}", if shown == "1" { one } else { many })
}

fn is(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| (w - have).abs() < 1e-6)
}

fn at_most(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have <= w + 1e-9)
}

fn at_least(want: &str, have: f64) -> bool {
    want.parse::<f64>().is_ok_and(|w| have >= w - 1e-9)
}

fn yes(want: &str, have: bool) -> bool {
    (want == "1") == have
}

/// The pair loop of *Gates and circuits*, for a real 2 × 2 matrix.
fn apply_real(state: &mut [f64], q: usize, m: [[f64; 2]; 2]) {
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

/// H on every qubit of a real vector.
fn h_all(state: &mut [f64]) {
    let r = FRAC_1_SQRT_2;
    let n = state.len().trailing_zeros() as usize;
    for q in 0..n {
        apply_real(state, q, [[r, r], [r, -r]]);
    }
}

// Grover's search.

/// The marked item of the Grover figure: |1011⟩.
const MARKED: usize = 11;
/// The most rounds the figure keeps.
const MOST_ROUNDS: u32 = 40;

/// The oracle: the marked amplitude times −1.
fn oracle(state: &mut [f64], marked: usize) {
    state[marked] = -state[marked];
}

/// The diffusion step as gates: H on every qubit, every string but the
/// first times −1, and H on every qubit again.
fn diffusion(state: &mut [f64]) {
    h_all(state);
    for a in state.iter_mut().skip(1) {
        *a = -*a;
    }
    h_all(state);
}

/// sin²((2k + 1)θ) with sin θ = 1/√N.
fn grover_formula(len: usize, k: u32) -> f64 {
    let theta = (1.0 / (len as f64).sqrt()).asin();
    ((2.0 * f64::from(k) + 1.0) * theta).sin().powi(2)
}

/// The round count with the highest probability for one marked item in
/// `len`: the k nearest π/(4θ) − ½.
fn best_rounds(len: f64) -> u32 {
    let theta = (1.0 / len.sqrt()).asin();
    let k = (PI / (4.0 * theta) - 0.5).round().max(0.0);
    k as u32
}

/// Grover's search on 16 or 32 amplitudes.
#[derive(Clone, Debug)]
pub struct Grover {
    n: usize,
    state: Vec<f64>,
    rounds: u32,
    /// The oracle has run and the diffusion of this round has not.
    half: bool,
}

impl Grover {
    /// `qubits`: 4 (by default) or 5.
    pub fn new(spec: &FigureSpec) -> Self {
        let n = if spec.whole("qubits", 4) == 5 { 5 } else { 4 };
        Self::start(n)
    }

    fn start(n: usize) -> Self {
        let mut state = vec![0.0; 1 << n];
        state[0] = 1.0;
        h_all(&mut state);
        Self {
            n,
            state,
            rounds: 0,
            half: false,
        }
    }

    fn len(&self) -> usize {
        1 << self.n
    }

    fn p(&self) -> f64 {
        self.state[MARKED].powi(2)
    }

    fn mean(&self) -> f64 {
        self.state.iter().sum::<f64>() / self.len() as f64
    }

    fn step(&mut self) {
        if self.half {
            diffusion(&mut self.state);
            self.half = false;
            self.rounds += 1;
        } else if self.rounds < MOST_ROUNDS {
            oracle(&mut self.state, MARKED);
            self.half = true;
        }
    }

    fn round(&mut self) {
        if self.half {
            self.step();
        } else if self.rounds < MOST_ROUNDS {
            self.step();
            self.step();
        }
    }

    fn theta_degrees(&self) -> f64 {
        (1.0 / (self.len() as f64).sqrt()).asin().to_degrees()
    }
}

impl Figure for Grover {
    fn size(&self) -> (u32, u32) {
        (400, 320)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let len = self.len();
        let where_ = if self.half {
            "; oracle done, diffusion next"
        } else {
            ""
        };
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!(
                "N = {len}, item {MARKED}, {}{where_}",
                counted(self.rounds as usize, "round", "rounds")
            ),
        );
        // Bars about a zero line at y = 130: an amplitude of 1 is 90 units.
        let (left, right, zero, scale) = (34.0, 392.0, 130.0, 90.0);
        let slot = (right - left) / len as f64;
        svg.text((28.0, zero - scale + 4.0), "lf-small lf-end lf-muted", "+1");
        svg.text((28.0, zero + 4.0), "lf-small lf-end lf-muted", "0");
        svg.text((28.0, zero + scale + 4.0), "lf-small lf-end lf-muted", "−1");
        svg.line((left, zero), (right, zero), "lf-rule");
        for (i, a) in self.state.iter().enumerate() {
            let x = left + slot * i as f64 + 1.0;
            let h = (a.abs() * scale).max(0.5);
            let y = if *a >= 0.0 { zero - h } else { zero };
            let class = if i == MARKED { "lf-on" } else { "lf-c1" };
            svg.rect((x, y, slot - 2.0, h), 1.0, class);
        }
        let mx = left + slot * (MARKED as f64 + 0.5);
        let a = self.state[MARKED];
        let label_y = if a >= 0.0 {
            (zero - a * scale - 6.0).max(32.0)
        } else {
            zero - 8.0
        };
        svg.text(
            (mx, label_y),
            "lf-mid lf-small lf-bold",
            &format!("{} (11)", tidy(a, 3)),
        );
        let m = self.mean();
        svg.line(
            (left, zero - m * scale),
            (right, zero - m * scale),
            "lf-accent-line lf-dash",
        );
        svg.text(
            (right, zero - m * scale - 4.0),
            "lf-small lf-end lf-accent",
            &format!("mean {}", tidy(m, 4)),
        );
        svg.text(
            (mx, zero + scale + 18.0),
            "lf-mid lf-small lf-muted",
            &format!("|{MARKED:0w$b}⟩", w = self.n),
        );
        svg.text(
            (8.0, 262.0),
            "lf-small",
            &format!("P(marked) = {}² = {}", tidy(a.abs(), 4), tidy(self.p(), 4)),
        );
        let formula = if self.half {
            "the formula holds after whole rounds".to_owned()
        } else {
            format!(
                "sin²((2k + 1)θ) = {}, with θ = {}°",
                tidy(grover_formula(len, self.rounds), 4),
                tidy(self.theta_degrees(), 2)
            )
        };
        svg.text((8.0, 282.0), "lf-small", &formula);
        let best = best_rounds(len as f64);
        svg.text(
            (8.0, 304.0),
            "lf-small lf-muted",
            &format!(
                "Best for N = {len}: {best} rounds, P = {}.",
                tidy(grover_formula(len, best), 3)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "size",
                "Items (picking starts again)",
                &["16 items", "32 items"],
                self.n - 4,
            ),
            button(
                "step",
                if self.half { "Diffusion" } else { "Oracle" },
                self.half || self.rounds < MOST_ROUNDS,
            ),
            button("round", "One round", self.half || self.rounds < MOST_ROUNDS),
            button("reset", "Reset", self.rounds > 0 || self.half),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("size") {
            *self = Self::start(4 + k.min(1));
            return;
        }
        match action.pressed() {
            Some("step") => self.step(),
            Some("round") => self.round(),
            Some("reset") => *self = Self::start(self.n),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let after = if self.half {
            format!(
                "after {} and the oracle of the next",
                counted(self.rounds as usize, "round", "rounds")
            )
        } else {
            format!("after {}", counted(self.rounds as usize, "round", "rounds"))
        };
        format!(
            "Searching {} items for item {MARKED}, {after}: its amplitude is {}, the mean of all amplitudes {}, and it reads with probability {}; the best count for this size is {} rounds.",
            self.len(),
            tidy(self.state[MARKED], 4),
            tidy(self.mean(), 4),
            tidy(self.p(), 4),
            best_rounds(self.len() as f64),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p_min" => at_least(want, self.p()),
            "p_max" => at_most(want, self.p()),
            "rounds" => is(want, f64::from(self.rounds)),
            "rounds_min" => at_least(want, f64::from(self.rounds)),
            "items" => is(want, self.len() as f64),
            _ => false,
        })
    }
}

// Period finding and the quantum Fourier transform.

/// Qubits of the period register, and its amplitudes.
const PERIOD_QUBITS: usize = 5;
const PERIOD_LEN: usize = 1 << PERIOD_QUBITS;
const FEWEST_PERIOD: usize = 2;
const MOST_PERIOD: usize = 8;
/// A probability at least this large counts as a peak.
const PEAK: f64 = 0.05;

/// H on qubit `q` of a complex vector.
fn hadamard(state: &mut [C], q: usize) {
    let step = 1 << q;
    for i in 0..state.len() {
        if i & step == 0 {
            let j = i | step;
            let (a, b) = (state[i], state[j]);
            state[i] = (a + b) * FRAC_1_SQRT_2;
            state[j] = (a + b * -1.0) * FRAC_1_SQRT_2;
        }
    }
}

/// The controlled phase: strings with bits `a` and `b` both set turned by
/// `angle`.
fn cphase(state: &mut [C], a: usize, b: usize, angle: f64) {
    let both = (1 << a) | (1 << b);
    let turn = C::turn(angle);
    for (i, amp) in state.iter_mut().enumerate() {
        if i & both == both {
            *amp = *amp * turn;
        }
    }
}

/// SWAP of qubits `a` and `b`.
fn swap(state: &mut [C], a: usize, b: usize) {
    for i in 0..state.len() {
        let (x, y) = ((i >> a) & 1, (i >> b) & 1);
        if x == 1 && y == 0 {
            let j = (i & !(1 << a)) | (1 << b);
            state.swap(i, j);
        }
    }
}

/// The quantum Fourier transform as a circuit: H and controlled phases
/// from the top qubit down, then the swaps that reverse the order. Basis
/// state x goes to the amplitudes e^(2πi·xk/N)/√N.
fn qft(state: &mut [C]) {
    let n = state.len().trailing_zeros() as usize;
    for j in (0..n).rev() {
        hadamard(state, j);
        for k in (0..j).rev() {
            cphase(state, k, j, PI / f64::from(1_u32 << (j - k)));
        }
    }
    for q in 0..n / 2 {
        swap(state, q, n - 1 - q);
    }
}

/// The strings offset, offset + r, … below `len`, with equal amplitudes.
fn periodic(len: usize, r: usize, offset: usize) -> Vec<C> {
    let xs: Vec<usize> = (offset..len).step_by(r).collect();
    let a = 1.0 / (xs.len() as f64).sqrt();
    let mut state = vec![ZERO; len];
    for x in xs {
        state[x] = C::new(a, 0.0);
    }
    state
}

/// The fraction j/s with s ≤ `most` nearest `k`/`len`, as (j, s) in
/// lowest terms.
fn nearest_fraction(k: usize, len: usize, most: usize) -> (usize, usize) {
    let target = k as f64 / len as f64;
    let mut best = (0, 1);
    let mut gap = f64::INFINITY;
    for s in 1..=most {
        let j = (target * s as f64).round() as usize;
        let g = (target - j as f64 / s as f64).abs();
        if g < gap - 1e-12 {
            gap = g;
            best = (j, s);
        }
    }
    best
}

/// A periodic register and its quantum Fourier transform.
#[derive(Clone, Debug)]
pub struct Period {
    r: usize,
    offset: usize,
    applied: bool,
    /// The peaks a goal asks for, when the spec names them.
    want: Vec<usize>,
}

impl Period {
    /// `r` (2 to 8, 3 by default), `offset`, `qft` to start transformed,
    /// `want`: the peaks a goal asks for, as "0,4,8".
    pub fn new(spec: &FigureSpec) -> Self {
        let r = usize::try_from(spec.whole("r", 3))
            .unwrap_or(3)
            .clamp(FEWEST_PERIOD, MOST_PERIOD);
        Self {
            r,
            offset: usize::try_from(spec.whole("offset", 0)).unwrap_or(0) % r,
            applied: spec.flag("qft"),
            want: spec
                .text("want", "")
                .split(',')
                .filter_map(|w| w.trim().parse().ok())
                .collect(),
        }
    }

    fn state(&self) -> Vec<C> {
        let mut s = periodic(PERIOD_LEN, self.r, self.offset);
        if self.applied {
            qft(&mut s);
        }
        s
    }

    fn probs(&self) -> Vec<f64> {
        self.state().iter().map(|a| a.norm_sqr()).collect()
    }

    fn peaks(&self) -> Vec<usize> {
        self.probs()
            .iter()
            .enumerate()
            .filter(|(_, p)| **p >= PEAK)
            .map(|(k, _)| k)
            .collect()
    }

    /// The largest peak after 0, the smallest index first among equals.
    fn top(&self) -> Option<usize> {
        let probs = self.probs();
        probs
            .iter()
            .enumerate()
            .skip(1)
            .fold(None, |best: Option<usize>, (k, p)| {
                if best.is_none_or(|b| *p > probs[b] + 1e-9) {
                    Some(k)
                } else {
                    best
                }
            })
    }

    /// The period read from the largest peak after 0.
    fn read(&self) -> Option<(usize, usize, usize)> {
        if !self.applied {
            return None;
        }
        let k = self.top()?;
        let (j, s) = nearest_fraction(k, PERIOD_LEN, MOST_PERIOD);
        Some((k, j, s))
    }

    fn divides(&self) -> bool {
        PERIOD_LEN.is_multiple_of(self.r)
    }
}

fn listed(values: &[usize]) -> String {
    values
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl Figure for Period {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let what = if self.applied {
            "after the quantum Fourier transform"
        } else {
            "before the transform: the periodic register"
        };
        svg.text(
            (8.0, 14.0),
            "lf-small",
            &format!("period {}, offset {}; {what}", self.r, self.offset),
        );
        let (left, right, base, scale) = (10.0, 394.0, 170.0, 130.0);
        let slot = (right - left) / PERIOD_LEN as f64;
        let probs = self.probs();
        let top = probs.iter().copied().fold(0.0, f64::max).max(1e-9);
        svg.line((left, base), (right, base), "lf-line");
        for (k, p) in probs.iter().enumerate() {
            let x = left + slot * k as f64 + 1.0;
            let h = p / top * scale;
            if h > 0.3 {
                let class = if *p >= PEAK { "lf-on" } else { "lf-c2" };
                svg.rect((x, base - h, slot - 2.0, h), 1.0, class);
            }
            if k % 4 == 0 {
                svg.text(
                    (x + slot / 2.0 - 1.0, base + 14.0),
                    "lf-mid lf-tiny lf-muted",
                    &k.to_string(),
                );
            }
        }
        svg.text(
            (8.0, 30.0),
            "lf-small lf-muted",
            &format!("tallest bar: probability {}", tidy(top, 3)),
        );
        let peaks = self.peaks();
        let shown = if peaks.len() > 10 {
            format!("{} indices", peaks.len())
        } else {
            listed(&peaks)
        };
        svg.text(
            (8.0, 206.0),
            "lf-small",
            &format!("Bars of 5% or more: {shown}."),
        );
        let ratio = PERIOD_LEN as f64 / self.r as f64;
        let spacing = if self.divides() {
            format!("N/r = 32/{} = {}, a whole number.", self.r, tidy(ratio, 2))
        } else {
            format!(
                "N/r = 32/{} = {}: peaks fall between indices.",
                self.r,
                tidy(ratio, 2)
            )
        };
        svg.text((8.0, 226.0), "lf-small", &spacing);
        let reading = match self.read() {
            Some((k, j, s)) => {
                let verdict = if s == self.r {
                    "the period"
                } else if self.r.is_multiple_of(s) {
                    "a divisor: run again"
                } else {
                    "wrong: run again"
                };
                format!("Peak k = {k}: {k}/32 ≈ {j}/{s}, so r = {s}, {verdict}.")
            }
            None => "Apply the transform to read a period.".to_owned(),
        };
        svg.text((8.0, 248.0), "lf-small", &reading);
        if !self.want.is_empty() {
            svg.text(
                (8.0, 272.0),
                "lf-small lf-muted",
                &format!("Wanted peaks: {}.", listed(&self.want)),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "r",
                "Period",
                (FEWEST_PERIOD as f64, MOST_PERIOD as f64, 1.0),
                self.r as f64,
                format!("r = {}", self.r),
            ),
            slider(
                "offset",
                "Offset",
                (0.0, (MOST_PERIOD - 1) as f64, 1.0),
                self.offset as f64,
                self.offset.to_string(),
            ),
            toggle("qft", "Quantum Fourier transform", self.applied),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(r) = action.set("r") {
            self.r = (r.round() as usize).clamp(FEWEST_PERIOD, MOST_PERIOD);
            self.offset %= self.r;
        } else if let Some(o) = action.set("offset") {
            self.offset = (o.round().max(0.0) as usize).min(self.r - 1);
        } else if action.pressed() == Some("qft") {
            self.applied = !self.applied;
        }
    }

    fn readout(&self) -> String {
        let peaks = self.peaks();
        let state = if self.applied {
            "after the quantum Fourier transform"
        } else {
            "before the transform"
        };
        let read = match self.read() {
            Some((k, j, s)) => format!(
                "; the largest peak after 0 is {k}, and {k}/32 is nearest {j}/{s}, which reads r = {s}"
            ),
            None => String::new(),
        };
        format!(
            "Period {} and offset {}, {state}: {} at 5% or more ({}){read}.",
            self.r,
            self.offset,
            counted(peaks.len(), "index reads", "indices read"),
            if peaks.len() > 10 {
                "many".to_owned()
            } else {
                listed(&peaks)
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "r" => is(want, self.r as f64),
            "qft" => yes(want, self.applied),
            "match" => yes(
                want,
                self.applied && !self.want.is_empty() && self.peaks() == self.want,
            ),
            "read" => self.read().is_some_and(|(_, _, s)| is(want, s as f64)),
            _ => false,
        })
    }
}

// The crossover of a polynomial speed-up.

/// Hoefler, Häner and Troyer's rates for 16-bit floating point, in
/// operations a second: their future quantum computer, an ASIC on A100
/// silicon, and the A100 GPU.
const QUANTUM_RATE: f64 = 10.5e3;
const ASIC_RATE: f64 = 550e12;
const GPU_RATE: f64 = 195e12;
/// Their crossover budget: 10⁶ seconds, about two weeks.
const BUDGET: f64 = 1e6;
const KINDS: [&str; 3] = ["quadratic", "cubic", "quartic"];
const MOST_OPS: i32 = 7;
const MOST_SIZE: i32 = 14;

/// The calls N* at which the classical N^s·M/r_C passes the quantum
/// N·M/r_Q.
fn crossover_calls(power: i32, classical: f64, quantum: f64) -> f64 {
    (classical / quantum).powf(1.0 / f64::from(power - 1))
}

/// The most operations a call may take for the crossover to come within
/// the budget: Hoefler, Häner and Troyer's Table 2.
fn ops_within(power: i32, classical: f64, quantum: f64) -> f64 {
    BUDGET * quantum / crossover_calls(power, classical, quantum)
}

/// A quantum and a classical machine racing over problem size.
#[derive(Clone, Debug)]
pub struct Crossover {
    kind: usize,
    /// log₁₀ of the operations a call.
    ops: i32,
    /// log₁₀ of the calls the quantum machine makes.
    size: i32,
    gpu: bool,
}

impl Crossover {
    /// `kind` (0 quadratic, 1 cubic, 2 quartic), `ops` and `size` as
    /// powers of ten, `gpu` for the A100 instead of the ASIC.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            kind: usize::try_from(spec.whole("kind", 0)).unwrap_or(0) % KINDS.len(),
            ops: i32::try_from(spec.whole("ops", 3))
                .unwrap_or(3)
                .clamp(0, MOST_OPS),
            size: i32::try_from(spec.whole("size", 6))
                .unwrap_or(6)
                .clamp(0, MOST_SIZE),
            gpu: spec.flag("gpu"),
        }
    }

    fn power(&self) -> i32 {
        i32::try_from(self.kind).unwrap_or(0) + 2
    }

    fn classical(&self) -> f64 {
        if self.gpu { GPU_RATE } else { ASIC_RATE }
    }

    fn m(&self) -> f64 {
        10f64.powi(self.ops)
    }

    fn n(&self) -> f64 {
        10f64.powi(self.size)
    }

    fn quantum_time(&self, n: f64) -> f64 {
        n * self.m() / QUANTUM_RATE
    }

    fn classical_time(&self, n: f64) -> f64 {
        n.powi(self.power()) * self.m() / self.classical()
    }

    fn calls(&self) -> f64 {
        crossover_calls(self.power(), self.classical(), QUANTUM_RATE)
    }

    fn crossover_time(&self) -> f64 {
        self.quantum_time(self.calls())
    }

    fn wins_for(&self, kind: usize) -> bool {
        let mut other = self.clone();
        other.kind = kind;
        other.crossover_time() <= BUDGET
    }

    /// This kind wins within the budget, and no smaller one does.
    fn least(&self) -> bool {
        self.wins_for(self.kind) && (0..self.kind).all(|k| !self.wins_for(k))
    }
}

/// Where log₁₀ N sits across, and log₁₀ seconds up, in the plot.
const PLOT: (f64, f64, f64, f64) = (52.0, 390.0, 28.0, 200.0);
const LOWEST_SECONDS: f64 = -9.0;
const HIGHEST_SECONDS: f64 = 15.0;

fn plot_x(log_n: f64) -> f64 {
    PLOT.0 + (PLOT.1 - PLOT.0) * log_n / f64::from(MOST_SIZE)
}

fn plot_y(log_t: f64) -> f64 {
    PLOT.3 - (PLOT.3 - PLOT.2) * (log_t - LOWEST_SECONDS) / (HIGHEST_SECONDS - LOWEST_SECONDS)
}

/// A line of log time against log size, drawn only inside the plot.
fn time_path(time: impl Fn(f64) -> f64) -> String {
    let mut d = String::new();
    let mut inside = false;
    for step in 0..=280 {
        let log_n = f64::from(step) * f64::from(MOST_SIZE) / 280.0;
        let log_t = time(10f64.powf(log_n)).log10();
        if (LOWEST_SECONDS..=HIGHEST_SECONDS).contains(&log_t) {
            let cmd = if inside { 'L' } else { 'M' };
            d.push_str(&format!("{cmd}{:.1} {:.1} ", plot_x(log_n), plot_y(log_t)));
            inside = true;
        } else {
            inside = false;
        }
    }
    d
}

impl Figure for Crossover {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1, y0, y1) = PLOT;
        svg.rect((x0, y0, x1 - x0, y1 - y0), 3.0, "lf-box");
        for (log_t, label) in [(-6.0, "1 µs"), (0.0, "1 s"), (12.0, "10¹² s")] {
            let y = plot_y(log_t);
            svg.line((x0 - 4.0, y), (x0, y), "lf-line");
            svg.text((x0 - 6.0, y + 4.0), "lf-small lf-end lf-muted", label);
        }
        let budget_y = plot_y(BUDGET.log10());
        svg.line((x0, budget_y), (x1, budget_y), "lf-rule lf-dash");
        svg.text((x0 - 6.0, budget_y + 4.0), "lf-small lf-end", "2 wk");
        for log_n in [0, 7, 14] {
            let x = plot_x(f64::from(log_n));
            svg.line((x, y1), (x, y1 + 4.0), "lf-line");
            // The last label ends at its tick, inside the figure.
            let (lx, class) = if log_n == 14 {
                (x + 2.0, "lf-end lf-small lf-muted")
            } else {
                (x, "lf-mid lf-small lf-muted")
            };
            svg.text((lx, y1 + 16.0), class, &format!("10{}", sup(log_n)));
        }
        // Between the first two labels, clear of the middle one.
        svg.text(
            ((x0 + plot_x(7.0)) / 2.0, y1 + 16.0),
            "lf-mid lf-small lf-muted",
            "calls N (log)",
        );
        svg.path(
            &time_path(|n| self.quantum_time(n)),
            "lf-none lf-accent-line",
        );
        svg.path(&time_path(|n| self.classical_time(n)), "lf-none lf-line");
        svg.text((x0 + 6.0, y0 + 14.0), "lf-small lf-accent", "quantum: N");
        svg.text(
            (x0 + 6.0, y0 + 28.0),
            "lf-small",
            &format!("classical: N{}", sup(self.power())),
        );
        let calls = self.calls();
        if calls.log10() <= f64::from(MOST_SIZE) {
            let t = self.crossover_time().log10();
            if (LOWEST_SECONDS..=HIGHEST_SECONDS).contains(&t) {
                svg.circle(
                    (plot_x(calls.log10()), plot_y(t)),
                    5.0,
                    "lf-none lf-accent-line",
                );
            }
        }
        let xn = plot_x(f64::from(self.size));
        svg.line((xn, y0), (xn, y1), "lf-accent-line lf-thin");
        let n = self.n();
        let lines = [
            format!(
                "At N = 10{}: quantum {}, classical {}.",
                sup(self.size),
                duration(self.quantum_time(n)),
                duration(self.classical_time(n))
            ),
            format!(
                "Crossover at N* = {} calls, after {}.",
                sci(calls),
                duration(self.crossover_time())
            ),
            format!(
                "Within two weeks: {} (it allows {} operations a call).",
                if self.crossover_time() <= BUDGET {
                    "yes"
                } else {
                    "no"
                },
                sci(ops_within(self.power(), self.classical(), QUANTUM_RATE))
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 252.0 + 22.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("kind", "Speed-up", &KINDS, self.kind),
            slider(
                "ops",
                "Operations a call",
                (0.0, f64::from(MOST_OPS), 1.0),
                f64::from(self.ops),
                format!("10{}", sup(self.ops)),
            ),
            slider(
                "size",
                "Problem size (quantum calls)",
                (0.0, f64::from(MOST_SIZE), 1.0),
                f64::from(self.size),
                format!("10{}", sup(self.size)),
            ),
            toggle("gpu", "Classical: the A100 GPU, not the ASIC", self.gpu),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(k) = action.picked("kind") {
            self.kind = k.min(KINDS.len() - 1);
        } else if let Some(v) = action.set("ops") {
            self.ops = (v.round() as i32).clamp(0, MOST_OPS);
        } else if let Some(v) = action.set("size") {
            self.size = (v.round() as i32).clamp(0, MOST_SIZE);
        } else if action.pressed() == Some("gpu") {
            self.gpu = !self.gpu;
        }
    }

    fn readout(&self) -> String {
        format!(
            "With a {} speed-up, 10{} operations a call and the {} as the classical machine, the quantum machine is ahead beyond {} calls, after {}, which is {} two weeks.",
            KINDS[self.kind],
            sup(self.ops),
            if self.gpu { "A100 GPU" } else { "ASIC" },
            sci(self.calls()),
            duration(self.crossover_time()),
            if self.crossover_time() <= BUDGET {
                "within"
            } else {
                "beyond"
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "kind" => want == KINDS[self.kind],
            "ops" => is(want, f64::from(self.ops)),
            "wins" => yes(want, self.crossover_time() <= BUDGET),
            "least" => yes(want, self.least()),
            "gpu" => yes(want, self.gpu),
            _ => false,
        })
    }
}

// The surface code.

/// The physical error rates the code figure offers.
const RATES: [f64; 11] = [
    0.0001, 0.0002, 0.0005, 0.001, 0.002, 0.003, 0.005, 0.007, 0.01, 0.015, 0.02,
];
/// The model's constants: P_L = A × (p/p_th)^((d + 1)/2).
const CODE_A: f64 = 0.1;
const THRESHOLD: f64 = 0.01;
const FEWEST_D: u32 = 3;
const MOST_D: u32 = 41;
const LOGICALS: [u64; 4] = [1, 100, 1_000, 10_000];

/// log₁₀ of the model's logical error per cycle.
fn log_logical(p: f64, d: u32) -> f64 {
    CODE_A.log10() + f64::from(d + 1) / 2.0 * (p / THRESHOLD).log10()
}

/// Physical qubits of one patch of distance `d`: d² data and d² − 1
/// measuring qubits.
fn patch(d: u32) -> u64 {
    2 * u64::from(d) * u64::from(d) - 1
}

/// The smallest odd distance at which the model's logical error is under
/// 10^(−`exp`), if any up to `most`.
fn least_distance(p: f64, exp: f64, most: u32) -> Option<u32> {
    (FEWEST_D..=most)
        .step_by(2)
        .find(|d| log_logical(p, *d) < -exp - 1e-9)
}

/// The surface code's logical error and qubits.
#[derive(Clone, Debug)]
pub struct Code {
    rate: usize,
    d: u32,
    logical: usize,
}

impl Code {
    /// `rate` (an index into the offered rates; 0.1% by default), `d` (odd,
    /// 3 by default), `logical` (an index into 1, 100, 1 000, 10 000).
    pub fn new(spec: &FigureSpec) -> Self {
        let d = u32::try_from(spec.whole("d", 3))
            .unwrap_or(3)
            .clamp(FEWEST_D, MOST_D);
        Self {
            rate: usize::try_from(spec.whole("rate", 3))
                .unwrap_or(3)
                .min(RATES.len() - 1),
            d: d | 1,
            logical: usize::try_from(spec.whole("logical", 2))
                .unwrap_or(2)
                .min(LOGICALS.len() - 1),
        }
    }

    fn p(&self) -> f64 {
        RATES[self.rate]
    }

    fn lambda(&self) -> f64 {
        THRESHOLD / self.p()
    }

    fn log_pl(&self) -> f64 {
        log_logical(self.p(), self.d)
    }

    fn total(&self) -> u64 {
        patch(self.d) * LOGICALS[self.logical]
    }
}

fn percent(p: f64) -> String {
    format!("{}%", tidy(p * 100.0, 2))
}

/// 10 to a power, as text: "10⁻¹²" or "3.2 × 10⁻⁵".
fn power_text(log: f64) -> String {
    if log >= 0.0 {
        return "≥ 1 (the formula breaks down)".to_owned();
    }
    sci(10f64.powf(log))
}

impl Figure for Code {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (x0, x1, y0, y1) = (52.0, 390.0, 24.0, 188.0);
        // log₁₀ P_L from 0 down to −30.
        let y = |log: f64| y0 + (y1 - y0) * (-log).clamp(0.0, 30.0) / 30.0;
        let x = |d: u32| x0 + (x1 - x0) * f64::from(d - FEWEST_D) / f64::from(MOST_D - FEWEST_D);
        svg.rect((x0, y0, x1 - x0, y1 - y0), 3.0, "lf-box");
        for (log, label) in [(0.0, "1"), (-12.0, "10⁻¹²"), (-24.0, "10⁻²⁴")] {
            svg.text((x0 - 6.0, y(log) + 4.0), "lf-small lf-end lf-muted", label);
        }
        svg.line((x0, y(-12.0)), (x1, y(-12.0)), "lf-rule lf-dash");
        for d in (FEWEST_D..=MOST_D).step_by(2) {
            let log = log_logical(self.p(), d);
            let class = if d == self.d { "lf-on" } else { "lf-dot" };
            let r = if d == self.d { 5.0 } else { 3.0 };
            svg.circle((x(d), y(log.min(0.0))), r, class);
        }
        for d in [3, 21, 41] {
            // The last label ends at its point, inside the figure.
            let (lx, class) = if d == MOST_D {
                (x(d) + 2.0, "lf-end lf-small lf-muted")
            } else {
                (x(d), "lf-mid lf-small lf-muted")
            };
            svg.text((lx, y1 + 16.0), class, &format!("d = {d}"));
        }
        let lambda = self.lambda();
        let gain = if lambda > 1.0 + 1e-9 {
            format!(
                "Λ = 1%/{} = {}: each step of 2 in d divides it by {}.",
                percent(self.p()),
                tidy(lambda, 2),
                tidy(lambda, 2)
            )
        } else if lambda > 1.0 - 1e-9 {
            "Λ = 1: at the threshold, distance changes nothing.".to_owned()
        } else {
            format!(
                "Λ = {}: above the threshold, more distance is worse.",
                tidy(lambda, 2)
            )
        };
        let lines = [
            format!(
                "p = {}, d = {}: logical error per cycle {}.",
                percent(self.p()),
                self.d,
                power_text(self.log_pl())
            ),
            gain,
            format!(
                "One patch: 2 × {}² − 1 = {} physical qubits.",
                self.d,
                grouped(u128::from(patch(self.d)))
            ),
            format!(
                "{} logical: {} physical, patches only.",
                grouped(u128::from(LOGICALS[self.logical])),
                grouped(u128::from(self.total()))
            ),
        ];
        for (k, line) in lines.iter().enumerate() {
            svg.text((8.0, 226.0 + 22.0 * k as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "rate",
                "Physical error",
                (0.0, (RATES.len() - 1) as f64, 1.0),
                self.rate as f64,
                percent(self.p()),
            ),
            slider(
                "d",
                "Code distance",
                (f64::from(FEWEST_D), f64::from(MOST_D), 2.0),
                f64::from(self.d),
                format!("d = {}", self.d),
            ),
            pick(
                "logical",
                "Logical qubits",
                &["1", "100", "1 000", "10 000"],
                self.logical,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("rate") {
            self.rate = (v.round().max(0.0) as usize).min(RATES.len() - 1);
        } else if let Some(v) = action.set("d") {
            let d = (v.round().max(0.0) as u32).clamp(FEWEST_D, MOST_D);
            self.d = (d | 1).min(MOST_D);
        } else if let Some(k) = action.picked("logical") {
            self.logical = k.min(LOGICALS.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "At a physical error of {} and distance {}, the model's logical error per cycle is {}, with Λ = {}; one patch takes {} physical qubits, and {} logical qubits take {}.",
            percent(self.p()),
            self.d,
            power_text(self.log_pl()),
            tidy(self.lambda(), 2),
            grouped(u128::from(patch(self.d))),
            grouped(u128::from(LOGICALS[self.logical])),
            grouped(u128::from(self.total())),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p" => is(want, self.p()),
            "d" => is(want, f64::from(self.d)),
            "least_under" => want
                .parse::<f64>()
                .is_ok_and(|exp| least_distance(self.p(), exp, MOST_D) == Some(self.d)),
            "no_gain" => yes(want, self.lambda() <= 1.0 + 1e-9),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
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

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("quantum.uses.{key}");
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

    #[test]
    fn the_lesson_keeps_the_bar() {
        let lesson = uses();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        assert_eq!(lesson.questions().count(), 10);
        let figures = lesson
            .steps
            .iter()
            .filter(|s| matches!(s, Step::Figure { .. }))
            .count();
        assert_eq!(figures, 4);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        // Never more than two text steps in a row; a figure is followed by
        // a question.
        let mut run = 0;
        for (k, step) in lesson.steps.iter().enumerate() {
            if matches!(step, Step::Text { .. }) {
                run += 1;
                assert!(run <= 2, "three text steps in a row at {k}");
            } else {
                run = 0;
            }
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[k + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        let all = words(&lesson);
        for bad in ['—', '\u{0304}', '\u{0305}', '\u{0302}'] {
            assert!(!all.contains(bad), "{bad:?} in the text");
        }
        assert!(!lesson.summary.contains('`') && !lesson.summary.contains("**"));
        for figure_id in ["qalg-grover", "qalg-period", "qalg-crossover", "qalg-code"] {
            assert!(figure(&fig(figure_id)).is_some());
        }
    }

    #[test]
    fn the_diffusion_is_a_reflection_about_the_mean() {
        // The uniform start is H on every qubit of |0000⟩.
        let g = Grover::start(4);
        assert!(g.state.iter().all(|a| (a - 0.25).abs() < 1e-12));
        // On any real vector, the gates give 2m − a.
        let mut v: Vec<f64> = (0..32).map(|i| (f64::from(i) * 0.37).sin()).collect();
        let m = v.iter().sum::<f64>() / 32.0;
        let want: Vec<f64> = v.iter().map(|a| 2.0 * m - a).collect();
        diffusion(&mut v);
        for (a, b) in v.iter().zip(&want) {
            assert!((a - b).abs() < 1e-12);
        }
    }

    #[test]
    fn one_round_on_sixteen_is_as_the_lesson_works_it() {
        let mut g = Grover::start(4);
        g.act(&press("step"));
        assert!((g.state[MARKED] + 0.25).abs() < 1e-12);
        assert!((g.mean() - 0.21875).abs() < 1e-12);
        g.act(&press("step"));
        assert!((g.state[MARKED] - 0.6875).abs() < 1e-12);
        assert!((g.state[0] - 0.1875).abs() < 1e-12);
        assert!((g.p() - 0.472_656_25).abs() < 1e-12);
        let sum: f64 = g.state.iter().map(|a| a * a).sum();
        assert!((sum - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_rounds_follow_the_formula() {
        for n in [4, 5] {
            let mut g = Grover::start(n);
            for k in 0..=12 {
                assert!(
                    (g.p() - grover_formula(1 << n, k)).abs() < 1e-12,
                    "n {n} k {k}"
                );
                g.act(&press("round"));
            }
        }
        // The numbers the lesson quotes.
        let p = |k| grover_formula(16, k);
        assert!((p(3) - 0.961).abs() < 5e-4);
        assert!((p(4) - 0.582).abs() < 5e-4);
        assert!((p(5) - 0.125).abs() < 5e-4);
        assert!((p(6) - 0.020).abs() < 5e-4);
        assert!((grover_formula(32, 4) - 0.999).abs() < 5e-4);
        assert_eq!(best_rounds(16.0), 3);
        assert_eq!(best_rounds(32.0), 4);
        assert!((Grover::start(4).theta_degrees() - 14.48).abs() < 5e-3);
    }

    #[test]
    fn the_rounds_question_is_computed() {
        let lesson = uses();
        let (value, tolerance) = asked(&lesson, "rounds");
        let n = 1_048_576.0;
        let best = best_rounds(n);
        assert_eq!(f64::from(best), value);
        assert!(tolerance <= 1.0);
        let theta = (1.0 / 1024.0_f64).asin();
        assert!((PI / (4.0 * theta) - 0.5 - 803.7).abs() < 0.05);
        assert!((PI / 4.0 * 1024.0 - 804.2).abs() < 0.05);
        let p = ((2.0 * f64::from(best) + 1.0) * theta).sin().powi(2);
        assert!((p - 0.999_999_8).abs() < 5e-8);
        // 1 608 rounds, twice the best, bring it near 0.
        let p2 = ((2.0 * 1608.0 + 1.0) * theta).sin().powi(2);
        assert!(p2 < 1e-5);
    }

    #[test]
    fn the_grover_goals_are_reachable() {
        let lesson = uses();
        let (mut f, g) = goal(&lesson, "peak");
        assert!(!f.reached(&g));
        for _ in 0..3 {
            f.act(&press("round"));
        }
        assert!(f.reached(&g));
        let (mut f, g) = goal(&lesson, "overshoot");
        for k in 1..=6 {
            f.act(&press("round"));
            assert_eq!(f.reached(&g), k == 6, "round {k}");
        }
        // Picking starts again.
        f.act(&choose("size", 1));
        assert!(f.readout().contains("32 items"));
        assert!(f.readout().contains("after 0 rounds"));
    }

    #[test]
    fn the_circuit_is_the_fourier_transform() {
        let len = PERIOD_LEN;
        for x in [0, 1, 5, 13, 31] {
            let mut s = vec![ZERO; len];
            s[x] = C::new(1.0, 0.0);
            qft(&mut s);
            for (k, a) in s.iter().enumerate() {
                let want =
                    C::turn(2.0 * PI * (x * k) as f64 / len as f64) * (1.0 / (len as f64).sqrt());
                assert!(
                    (a.re - want.re).abs() < 1e-12 && (a.im - want.im).abs() < 1e-12,
                    "x {x} k {k}"
                );
            }
        }
    }

    #[test]
    fn peaks_sit_at_multiples_of_n_over_r() {
        for r in [2, 4, 8] {
            let mut f = Period::new(&fig("qalg-period").set("r", r).set("qft", 1));
            let want: Vec<usize> = (0..PERIOD_LEN).step_by(PERIOD_LEN / r).collect();
            assert_eq!(f.peaks(), want, "r {r}");
            let probs = f.probs();
            for k in &want {
                assert!((probs[*k] - 1.0 / r as f64).abs() < 1e-12);
            }
            assert_eq!(f.read().map(|(_, _, s)| s), Some(r));
            // The offset changes no probability.
            for o in 1..r {
                f.act(&set("offset", o as f64));
                for (a, b) in f.probs().iter().zip(&probs) {
                    assert!((a - b).abs() < 1e-12);
                }
            }
        }
        // Periods that do not divide 32: 3 and 5 read right, 6 reads 2.
        let read = |r: usize| {
            Period::new(&fig("qalg-period").set("r", r).set("qft", 1))
                .read()
                .map(|(k, _, s)| (k, s))
        };
        assert_eq!(read(3).map(|x| x.1), Some(3));
        assert_eq!(read(5).map(|x| x.1), Some(5));
        assert_eq!(read(6), Some((16, 2)));
    }

    #[test]
    fn fifteen_factors_as_the_lesson_says() {
        let powers: Vec<u64> = (0..8).map(|x| 7_u64.pow(x) % 15).collect();
        assert_eq!(powers, [1, 7, 4, 13, 1, 7, 4, 13]);
        let gcd = |mut a: u64, mut b: u64| {
            while b != 0 {
                (a, b) = (b, a % b);
            }
            a
        };
        assert_eq!((gcd(48, 15), gcd(50, 15)), (3, 5));
        // The x with 7^x mod 15 = 7 are 1, 5, 9, 13, …: period 4.
        let xs: Vec<u32> = (0..16).filter(|x| 7_u64.pow(*x) % 15 == 7).collect();
        assert_eq!(xs, [1, 5, 9, 13]);
        // Shor's q for n = 15: the power of 2 with 225 ≤ q < 450.
        let q = (0..20).map(|k| 1_u32 << k).find(|q| *q >= 225).unwrap_or(0);
        assert_eq!(q, 256);
    }

    #[test]
    fn the_period_goal_is_reachable() {
        let lesson = uses();
        let (mut f, g) = goal(&lesson, "period");
        assert!(!f.reached(&g));
        f.act(&set("r", 4.0));
        f.act(&press("qft"));
        assert!(!f.reached(&g), "period 4 gives every eighth index");
        f.act(&set("r", 8.0));
        assert!(f.reached(&g));
        assert!(f.draw().contains("Wanted peaks"));
    }

    #[test]
    fn the_crossover_meets_the_papers_table() {
        let q = QUANTUM_RATE;
        assert!((ops_within(2, ASIC_RATE, q) - 0.2).abs() < 0.005);
        assert!((ops_within(3, ASIC_RATE, q) / 45_800.0 - 1.0).abs() < 0.005);
        assert!((ops_within(4, ASIC_RATE, q) / 2_800_000.0 - 1.0).abs() < 0.005);
        // The numbers of the goal's explanation, at 1 000 operations a call.
        let mut f = Crossover::new(&fig("qalg-crossover").set("ops", 3));
        assert!((f.calls() / 5.24e10 - 1.0).abs() < 0.01);
        assert!((f.crossover_time() / 4.99e9 - 1.0).abs() < 0.01);
        assert!((f.crossover_time() / (365.25 * 86_400.0) - 158.0).abs() < 1.0);
        f.act(&choose("kind", 1));
        assert!((f.calls() - 228_869.0).abs() < 1.0);
        assert!((f.crossover_time() / 3_600.0 - 6.05).abs() < 0.01);
        f.act(&choose("kind", 2));
        assert!((f.calls() - 3_742.0).abs() < 1.0);
        assert!((f.crossover_time() / 60.0 - 5.94).abs() < 0.01);
        // A quantum machine ten times faster, still quadratic.
        let t = crossover_calls(2, ASIC_RATE, 10.0 * q) * 1_000.0 / (10.0 * q);
        assert!((t / (365.25 * 86_400.0) - 1.58).abs() < 0.01);
        assert!(f.draw().contains("Crossover"));
    }

    #[test]
    fn the_crossover_goal_is_reachable() {
        let lesson = uses();
        let (mut f, g) = goal(&lesson, "least");
        assert!(!f.reached(&g));
        f.act(&choose("kind", 2));
        assert!(!f.reached(&g), "quartic wins but is not the least");
        f.act(&choose("kind", 1));
        assert!(f.reached(&g));
    }

    #[test]
    fn babbush_crossover_is_computed() {
        let lesson = uses();
        let (value, tolerance) = asked(&lesson, "crossover");
        let t = 0.017_f64.powi(2) / 33e-9;
        assert!((t - 8_758.0).abs() < 1.0);
        assert!((t / 3_600.0 - value).abs() < tolerance / 5.0);
        assert!((0.017_f64 / 33e-9 - 515_000.0).abs() < 500.0);
    }

    #[test]
    fn the_surface_code_numbers_hold() {
        // Gidney and Ekerå's rule: 10^(−⌈d/2 + 1⌉) at p = 10⁻³, odd d.
        for d in (3..=41).step_by(2) {
            let ge = -f64::from(d / 2 + 2);
            assert!((log_logical(0.001, d) - ge).abs() < 1e-9, "d {d}");
        }
        assert_eq!(least_distance(0.001, 12.0, 41), Some(23));
        assert_eq!(patch(23), 1_057);
        assert_eq!(patch(7), 97);
        // At 0.5%, 10⁻¹² needs distance 73.
        assert_eq!(least_distance(0.005, 12.0, 101), Some(73));
        // Google's own fit, C = 0.03 and Λ = 2.14: distance 27 for 10⁻⁶,
        // 1 457 qubits.
        let google = |d: u32| 0.03 * (1.0 / 2.14_f64).powf(f64::from(d + 1) / 2.0);
        assert!(google(25) > 1e-6 && google(27) < 1e-6);
        assert_eq!(patch(27), 1_457);
        // Λ = 2.14 is p = 0.47% in this model.
        assert!((THRESHOLD / 2.14 - 0.0047).abs() < 5e-5);
        // At the threshold the error is 0.1 at every distance.
        assert!((log_logical(0.01, 3) - log_logical(0.01, 41)).abs() < 1e-12);
        // Gidney and Ekerå's 2(d + 1)² at d = 25.
        assert_eq!(2 * 26 * 26, 1_352);
    }

    #[test]
    fn the_qubits_question_is_computed() {
        let lesson = uses();
        let (value, _) = asked(&lesson, "qubits");
        assert_eq!(value, (patch(25) * 1_000) as f64);
        let q = question(&lesson, "qubits");
        let spec = q.figure.as_ref().expect("a figure");
        let mut f = Code::new(spec);
        f.act(&choose("logical", 2));
        assert_eq!(f.total(), 1_249_000);
        assert!(f.readout().contains("1\u{202f}249\u{202f}000"));
    }

    #[test]
    fn the_code_goal_is_reachable() {
        let lesson = uses();
        let (mut f, g) = goal(&lesson, "distance");
        assert!(!f.reached(&g));
        f.act(&set("d", 21.0));
        assert!(!f.reached(&g), "21 sits exactly on 10⁻¹²");
        f.act(&set("d", 23.0));
        assert!(f.reached(&g));
        f.act(&set("d", 25.0));
        assert!(!f.reached(&g), "25 is not the smallest");
        // Above the threshold distance stops helping.
        f.act(&set("rate", 8.0));
        assert!(f.reached("no_gain=1"));
        assert!(f.draw().contains("changes nothing"));
        f.act(&set("rate", 10.0));
        assert!(f.draw().contains("more distance is worse"));
    }

    #[test]
    fn the_estimates_quoted_add_up() {
        // Gidney 2025: 1 280 + 131 + 7 × 18 logical qubits.
        assert_eq!(1280 + 131 + 7 * 18, 1_537);
        // 12.07 hours a run and 9.2 runs are 4.6 days before the paper's
        // further losses take it to 4.96.
        assert!((12.07_f64 * 9.2 / 24.0 - 4.63).abs() < 0.01);
        // Gidney and Ekerå's expected 0.31 days, in hours.
        assert!((0.31_f64 * 24.0 - 7.44).abs() < 0.01);
        // A 128-bit and a 256-bit key against Grover: 2^(k/2) evaluations.
        assert_eq!((128 / 2, 256 / 2), (64, 128));
    }

    #[test]
    fn the_helpers_write_numbers_as_the_app_does() {
        assert_eq!(sup(-12), "⁻¹²");
        assert_eq!(sci(1e-13), "1 × 10⁻¹³");
        assert_eq!(sci(5.238e10), "5.2 × 10¹⁰");
        assert_eq!(duration(21_797.0), "6.1 hours");
        assert_eq!(duration(4.99e9), "158 years");
        assert_eq!(nearest_fraction(11, 32, 8), (1, 3));
        assert_eq!(nearest_fraction(16, 32, 8), (1, 2));
    }

    #[test]
    fn every_figure_draws_after_every_control() {
        for id in ["qalg-grover", "qalg-period", "qalg-crossover", "qalg-code"] {
            let mut f = figure(&fig(id)).expect("figure");
            let (w, _) = f.size();
            assert!(w <= 400);
            for control in f.controls() {
                let action = match control {
                    Control::Slider { id, min, .. } => Action::Set(id.to_owned(), min),
                    Control::Toggle { id, .. } | Control::Button { id, .. } => {
                        Action::Press(id.to_owned())
                    }
                    Control::Pick { id, .. } => Action::Pick(id.to_owned(), 0),
                };
                f.act(&action);
                assert!(!f.draw().is_empty() && f.readout().ends_with('.'), "{id}");
            }
        }
    }
}
