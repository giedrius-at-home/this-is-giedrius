# Assignments: "Quantum computing for infrastructure people" (course id `quantum`)

Six lessons, a lab and a build. Your prompt names YOUR section; the
others are here so that you know what your neighbours cover and do not
repeat it. The outlines are a guide, not a source, and parts of them
were written from memory: check every fact, number, name and date
yourself against a primary source and say in your report where an
outline was wrong. The sources, by kind of statement:

- the mathematics (amplitudes, gates, measurement, entanglement, the
  quantum Fourier transform, Grover's and Shor's algorithms): Nielsen
  and Chuang, "Quantum Computation and Quantum Information" (10th
  anniversary edition), by chapter and section, or the original paper;
  and, better than either, your own computation: every amplitude and
  probability a lesson shows is computed by a figure or a test in your
  file;
- every claim about a speed-up, a resource estimate or an experiment:
  the paper that makes it, named with authors, year and venue, read by
  you (arXiv or the publisher's page), with the number as the paper
  gives it. No claim about what quantum computers "will" do without a
  named source that says it, and none stated more strongly than the
  source states it;
- every statement about a machine in a computing centre (who hosts it,
  what kind of qubits, how many, whether it is running or only
  announced): the operator's own page (EuroHPC Joint Undertaking,
  the hosting centre, QuTech, SURF), with the date you read it in the
  lesson's text ("as of December 2026"). A press release of a plan is
  a plan: write "announced" or "planned for", not "has";
- software (OpenQASM, Qiskit, the Quantum Inspire SDK): the official
  documentation of ONE named version.

This is the first course of the last stage, "Horizon". The learner is
not a physicist and does not want to become one: he runs machines. He
has finished Foundation (complex numbers are NOT assumed beyond school:
introduce a complex amplitude as a length and an angle, and e^{iφ} as
"a turn by φ"), and stages two to four. What he brings and what this
course leans on by name: "How bits move" (a bit, a register, bytes),
"Systems programming in Rust" (threads, slices, `split_at_mut`),
"Performance engineering" (caches with 64-byte lines, memory
bandwidth, the roofline, Amdahl), and from stage three "Parallel
programming" (message passing between ranks; planned on another
branch: lean on its title, do not quote it). After this course he can
compute what a small circuit does, write and run a statevector
simulator and say where it stops, judge a claim of quantum advantage
by its source, and say what a quantum processor asks of the centre
that hosts it.

The tone is sober. No "a qubit is 0 and 1 at the same time", no
"tries every answer at once", no cats. A qubit is a vector of two
complex numbers; a gate is a 2 × 2 matrix; a measurement is a sample.
Where popular accounts say something wrong, say the right thing and,
once, why the popular one misleads.

Conventions for the whole course (the figures, the lab and the build
agree on them; do not deviate):

- A state of n qubits is a vector of 2ⁿ complex amplitudes, indexed
  0 to 2ⁿ − 1. **Qubit q is bit q of the index, and qubit 0 is the
  least significant bit** (the convention of Qiskit and of OpenQASM's
  common use; say once that textbooks, Nielsen and Chuang among them,
  draw the first qubit as the most significant). The ket is written
  with qubit 0 on the right: |110⟩ is index 6, qubits 1 and 2 set.
- An amplitude is two `f64`: 16 bytes. n qubits take 16 × 2ⁿ bytes:
  26 qubits 1 GiB, 30 qubits 16 GiB, 40 qubits 16 TiB.
- Gates and their matrices as Nielsen and Chuang give them: X, Y, Z,
  H, S = diag(1, i), T = diag(1, e^{iπ/4}), Rz(θ) = diag(e^{−iθ/2},
  e^{iθ/2}), CNOT (control, target), CZ, SWAP.
- Sampling in a figure uses a small fixed generator (no randomness in
  figures); say in the caption that the shots are drawn from a fixed
  sequence.
- Machines for scale: his server (2 cores, 12 GB), a laptop with
  16 GB, and European machines whose node and total memory you take
  from the operator's page (Snellius at SURF in Amsterdam; JUPITER or
  JUWELS at Jülich; LUMI at CSC in Kajaani), each with the date read.

Files are `crates/learn-content/src/quantum/<file>.rs`; lesson ids are
`quantum.<name>` (`Lesson::new("quantum", "<name>", ...)`). The models
of depth and voice named in `prompt-lesson.md` hold here too.

## 1. qubit.rs · `quantum.qubit` · prefix `qb-` · "A qubit, without mysticism"

Cover: three things side by side: a bit (0 or 1), a probabilistic bit
(two probabilities that add to 1: a coin in a closed hand), a qubit
(two **amplitudes** a₀ and a₁, complex numbers with |a₀|² + |a₁|² =
1); the measurement rule: reading a qubit gives 0 with probability
|a₀|² and 1 with |a₁|², and afterwards the qubit IS what was read;
first with real amplitudes only, where the state is a point on a
circle (cos θ, sin θ) and a gate turns or mirrors it: X swaps the two
amplitudes, Z flips the sign of a₁, H = (1/√2)[[1, 1], [1, −1]]; the
states |0⟩, |1⟩, |+⟩, |−⟩; why a qubit is not a coin: **interference**.
A coin mixed twice is still mixed; H applied twice gives |0⟩ back,
because the two paths to |1⟩ carry amplitudes +½ and −½ and cancel.
Show the sum of paths with numbers. A sign is invisible to one
measurement (|+⟩ and |−⟩ both read 50/50) and visible after a gate;
then the complex case: an amplitude is a length and an angle (its
**phase**); S and T turn the phase of a₁ by a quarter and an eighth
turn; a **global phase** (both amplitudes turned alike) changes no
measurement, a **relative phase** does; the Bloch sphere as the map of
all one-qubit states once the global phase is dropped (two angles),
with |0⟩ and |1⟩ at the poles and |+⟩, |−⟩, |+i⟩, |−i⟩ on the equator,
and gates as rotations of it (X, Y, Z: half turns about their axes;
H: a half turn about the axis between X and Z; S, T: quarter and
eighth turns about Z); what the sphere does NOT show (it is one qubit
only: lesson 3). Estimating from samples: a real device gives you
shots, not amplitudes; from N shots the estimate of a probability p
has standard error √(p(1 − p)/N) (the tie to "Performance
engineering", measuring); so one more decimal costs a hundred times
the shots. One paragraph, with sources left to lesson 6, on what a
qubit physically is: any system with two levels that can be kept
isolated and still steered.
Figures, for example: `qb-circle` (the state as a point on the circle
with its two real amplitudes and two probabilities; buttons X, Z, H
and reset; goals: reach |−⟩; return to |0⟩ by a path of at least four
gates); `qb-paths` (a coin and a qubit side by side, "mix" pressed
once and twice: the coin's probabilities and the qubit's amplitudes
along each path, summed; goal: a state the coin cannot reach after two
mixes); `qb-sphere` (the Bloch sphere drawn in projection with the
state's point, the two complex amplitudes as length and angle, and the
probabilities; a pick or buttons for X, Y, Z, H, S, T; goals: reach
|+i⟩; two different points with the same probabilities); `qb-shots`
(a state he sets and a slider of shots: the counts drawn from the
fixed sequence, the estimate, the true value and the standard error;
goal: the fewest shots at which the standard error is under 0.01).
Calculations: probabilities from two given amplitudes; the amplitudes
after H on a given real state; the shots for a wanted standard error;
the phase of an amplitude after S then T.
Next: more than one qubit, and gates between them.

## 2. gates.rs · `quantum.gates` · prefix `qg-` · "Gates and circuits"

Cover: n qubits hold 2ⁿ amplitudes, one for every bit string, not n
pairs; the index convention of this course (above), with a table for
three qubits; a **product state** is built by multiplying the
amplitudes of its qubits (do one by hand: |+⟩ on qubit 0 and |1⟩ on
qubit 1), which is the tensor product without the word; how a
one-qubit gate on qubit q acts on the whole vector: it pairs each
index whose bit q is 0 with the index 2^q above it and applies the
2 × 2 matrix to each pair: 2ⁿ⁻¹ pairs, every amplitude touched once.
This loop is the whole of a simulator, and the build's first
milestone; a controlled gate does the same on only the pairs whose
control bit is 1, which is half of the pairs (count them for three
qubits); CZ and why it is symmetric; SWAP as three
CNOTs; gates are **unitary**: lengths are kept, so probabilities still
add to 1, and every gate has an inverse (H, X, Z, CNOT are their own;
S's is S†): a circuit is run backwards by its inverses in reverse
order; the full matrix of a gate on n qubits is 2ⁿ × 2ⁿ with two
non-zero entries a row for a one-qubit gate: nobody builds it, and the
pair loop is why; a circuit as a drawing (wires are qubits, time runs
left to right) and as text: a short OpenQASM 3 program (version line,
`include "stdgates.inc";`, `qubit[3] q;`, gates, `measure`), every
line checked against the OpenQASM 3 specification; **width**, **depth**
and gate count, and that gates on different qubits commute and may be
drawn in one column; a universal set: any unitary can be approximated
by H, T and CNOT (name the source: Nielsen and Chuang 4.5; the
Solovay–Kitaev theorem for how many), while circuits of H, S and CNOT
alone (the Clifford gates) can be simulated efficiently on a classical
machine (Gottesman–Knill, with the source): so the T gates are where
the cost is; no cloning, in three sentences, by linearity.
Figures, for example: `qg-pairs` (three qubits: the eight amplitudes
as labelled cells with length and phase; pick a gate and a target
qubit: the four pairs it mixes are joined and the new amplitudes
computed; goals: a uniform superposition of all eight; |101⟩);
`qg-circuit` (a circuit on three wires he builds from a palette of H,
X, Z, S, T and CNOT, with undo: the statevector after each column,
amplitude by amplitude, and the width, depth and count; goals: a
stated target state such as (|000⟩ + |011⟩)/√2; a state reached and
then undone by appending the inverse); `qg-matrix` (the full matrix of
a chosen gate on a chosen qubit for n up to 5, drawn as its pattern of
non-zeros, beside the bytes of the matrix and of the vector for n up
to 40; goal: the smallest n at which the matrix would pass 1 TiB while
the vector fits his laptop); `qg-control` (a controlled gate on a
vector of eight amplitudes: which pairs move for each choice of
control and target; goal: make CNOT act on exactly the pairs he is
shown).
Calculations: amplitudes of a product state; the index paired with a
given index for qubit q; pairs touched by a controlled gate on n
qubits; bytes of the full matrix against the vector at a stated n;
depth of a given circuit.
Next: states that are not products.

## 3. entanglement.rs · `quantum.entanglement` · prefix `ent-` · "Entanglement and measurement"

Cover: a product state of n qubits is described by 2n numbers, a
general state by 2ⁿ: the states that do not factor are **entangled**,
and they are almost all of them; the Bell state (|00⟩ + |11⟩)/√2 from
H on one qubit and a CNOT, computed step by step; the test for two
qubits: the state factors exactly when a₀₀a₁₁ = a₀₁a₁₀; measuring ONE
qubit of several: its probability of 1 is the sum of |a|² over the
indices with that bit set; afterwards the other amplitudes are set to
zero and the rest divided by the square root of that probability
(collapse and renormalise: do it with numbers on three qubits); what
entanglement looks like from outside: **correlations in samples**.
Each qubit of a Bell pair alone reads 50/50, and the pair always
agrees; measured after rotations by angles α and β (a rotation before
a measurement is a measurement in another direction), they agree with
probability cos²((α − β)/2) for the convention you fix and check by
computation; that one side's statistics do not depend on what the
other side does (no signalling: compute the marginal for two choices),
so nothing travels; the CHSH quantity S from four pairs of settings:
any account in which each qubit carries its answers beforehand gives
|S| ≤ 2, the Bell state gives 2√2 ≈ 2.83 at the right angles (compute
both in a figure: the quantum one from the statevector and from
samples, the pre-agreed one by trying all 16 deterministic
strategies); the experiment, from the paper: Hensen and others at
Delft, 2015 (Nature 526, 682): two electron spins 1.3 km apart on the
TU Delft campus, with the S they measured and the number of trials,
read from the paper; GHZ states of three and more qubits; why an
infrastructure person cares: entanglement is exactly what makes the
vector impossible to store as n small pieces, and a circuit that
creates little of it can be simulated cheaply (one sentence pointing
at lesson 4); measurement in a simulator: draw a number, walk the
cumulative probabilities, collapse; measuring in the middle of a
circuit; many shots from one final state without re-running it (a
simulator can; a device cannot).
Figures, for example: `ent-bell` (the two-qubit circuit H, CNOT built
step by step with the four amplitudes; then shots from the fixed
sequence as counts of 00, 01, 10, 11, with an angle for each side;
the agreement rate against the prediction; goals: the pair that
always disagrees; agreement of about 85 %); `ent-factor` (a two-qubit
state he changes with gates: the four amplitudes, the test a₀₀a₁₁ −
a₀₁a₁₀ and whether it factors, and if so into which two qubits; goals:
a product state with all four amplitudes non-zero; a maximally
entangled state other than the first Bell state); `ent-collapse`
(three qubits in a state he picks from GHZ, W and a product: measure
one qubit with an outcome he chooses or draws: the amplitudes zeroed,
the renormalisation, and what is left of the others; goal: a
measurement that leaves the other two entangled, and one that does
not); `ent-chsh` (four angles he sets, the four correlations and S
computed from the state, and the best S of the 16 pre-agreed
strategies; goals: S above 2.8; settings at which the quantum S is
under 2).
Calculations: numbers to store a product state against a general one
at n = 30; the probability that qubit 1 reads 1 in a given
three-qubit state; an amplitude after collapse; the agreement rate at
two given angles; S at given settings.
Next: computing all this on a classical machine.

## 4. simulation.rs · `quantum.simulation` · prefix `sv-` · "Simulating a quantum computer on a classical one"

Cover: the **statevector** method: keep all 2ⁿ amplitudes and apply
each gate with the pair loop of lesson 2; memory 16 × 2ⁿ bytes with
`f64` (8 × 2ⁿ with `f32`, and what single precision costs in accuracy
over many gates, with a source or a computation); the table against
real machines: his server, a 16 GB laptop, one node and the whole of
a European machine from its operator's page, and the published
records, each from its paper: Häner and Steiger 2017 (45 qubits,
0.5 petabytes, Cori II; arXiv:1704.01127), De Raedt and others 2019
(the reading list: which machines and how many qubits, from the
paper); every added qubit doubles memory AND time; time: one gate is
one pass over the vector, reading and writing 16 × 2ⁿ bytes, so a
gate costs about the vector's size over the machine's memory
bandwidth (the tie to "Performance engineering": this is a
bandwidth-bound kernel on the flat part of the roofline; give the
arithmetic with a stated bandwidth as the model's choice); the access
pattern: for a low target qubit the two amplitudes of a pair are
neighbours in a cache line, for a high one they are 2^q × 16 bytes
apart: two streams the prefetcher follows, until 2^q × 16 bytes
reaches the page and TLB sizes; threads: the pairs are independent,
so the loop splits; splitting the index range in equal chunks is safe
when a chunk holds whole pairs (chunk length a multiple of 2^(q+1)),
and for the highest qubits one splits the two halves instead (how
`chunks_mut` and `split_at_mut` express this in safe Rust: the
build's parallel milestone); the speed-up stops at the memory
bandwidth, not at the core count (Amdahl is not the limit here: say
which is); distributed: 2ᵏ ranks each hold 2ⁿ⁻ᵏ amplitudes; a gate on
one of the low n − k ("local") qubits needs no communication; a gate
on a high ("global") qubit pairs each rank with one partner and
exchanges half or all of its memory (say which, from the paper you
cite), so the communication of one global gate is of the order of the
whole state (the tie to "Parallel programming": pairwise exchange
between ranks); what real simulators do about it, by name and source:
gate fusion, cache blocking, swapping global with local qubits,
GPUs (Qiskit Aer and its documentation; QuEST; NVIDIA cuQuantum:
each as its own documentation describes it); noise: a density matrix
has 4ⁿ entries, so it halves the qubits you can afford; other methods
and when each wins, one paragraph each with its source: stabiliser
simulation (Clifford circuits in polynomial time: Aaronson and
Gottesman 2004), tensor networks (cost set by the entanglement and
the circuit's shape, not by n alone), sum over paths (little memory,
exponential time); the 2019 "supremacy" experiment as a lesson in
reading claims: Arute and others, Nature 574, 505 (53 qubits, 200
seconds, the estimate of 10 000 years on Summit), IBM's reply the
same month (an estimate of 2.5 days using disk: an estimate, not a
run), and Pan, Chen and Zhang 2022 (Physical Review Letters 129,
090502: about 15 hours on 512 GPUs with tensor networks): read each
and state exactly what each one did and did not do; the moral: "it
cannot be simulated" always means "by the methods of that year, at
that fidelity".
Figures, for example: `sv-memory` (a slider of qubits and a toggle of
precision: the bytes, drawn against the machines of the table on a
logarithmic scale that says it is one; goals: the largest n that fits
12 GiB in double precision; the n that needs the whole of the largest
machine shown); `sv-kernel` (sixteen amplitudes in cache lines of
four; a target qubit; a step button walks the real loop: the pair
touched, its two indices, the stride, lines touched so far; goals:
the target at which every pair spans two lines; the count of pairs
after a full pass); `sv-threads` (a vector of 32 amplitudes, a target
qubit, a number of threads and a way of splitting: equal chunks, or
halves zipped: the figure runs the split and marks every pair whose
two amplitudes fall to different threads as a race; goals: a split
with no race for the highest qubit with four threads; the largest
thread count at which equal chunks are safe for qubit 2);
`sv-ranks` (n qubits on 2ᵏ ranks: a circuit of six gates on chosen
qubits: bytes exchanged gate by gate, and the same after he swaps a
global qubit with a local one; goal: under half of the first
circuit's communication).
Calculations: bytes at a given n and precision; the largest n for a
stated memory; seconds a gate at a stated bandwidth and n; bytes
exchanged for one global gate at stated n and k; the qubits a
density-matrix simulation affords in the memory of a 34-qubit
statevector.
Next: what the real machines are for.

## 5. uses.rs · `quantum.uses` · prefix `qalg-` · "What quantum computers may be good for, and what not"

Cover: what a quantum algorithm is: a circuit arranged so that the
amplitudes of wrong answers cancel and those of right answers add,
because a measurement returns ONE bit string; the 2ⁿ amplitudes are
not 2ⁿ results you can read; **Grover's search**: for one marked item
among N, the oracle flips its sign and the diffusion step reflects
all amplitudes about their mean; after k rounds the success
probability is sin²((2k + 1)θ) with sin θ = 1/√N, best near
(π/4)√N rounds, and more rounds make it WORSE: all computed in a
figure from a real statevector; the speed-up is quadratic, and it is
proved that no quantum algorithm does better for unstructured search
(Bennett, Bernstein, Brassard and Vazirani 1997, with the exact
statement); **Shor's algorithm**: factoring through period finding,
where the quantum Fourier transform turns a state that repeats with
period r into peaks at multiples of N/r (compute it in a figure on a
small register); against the best known classical method, the number
field sieve, the gain is superpolynomial (state both costs as the
sources give them, and that "best known" is not "proven best"); what
it breaks (RSA, Diffie–Hellman, elliptic curves) and what it does not
(symmetric ciphers and hashes lose at most half their security bits
to Grover); what a run needs, from the papers: Gidney and Ekerå 2021
(Quantum 5, 433: about 20 million noisy qubits and 8 hours for
RSA-2048 under stated assumptions) and Gidney 2025 (arXiv:2505.15917:
under a million, under a week): read both and quote assumptions with
the numbers; against the largest numbers factored on real hardware
with the real algorithm (find a source you trust and say plainly what
it shows; if you cannot verify a record, say the numbers are tiny and
give the oldest solid one, 15 in 2001, Vandersypen and others, Nature
414, 883); what an infrastructure person does about it today:
**post-quantum cryptography**: the NIST standards of August 2024,
FIPS 203 (ML-KEM), 204 (ML-DSA) and 205 (SLH-DSA), and "harvest now,
decrypt later" as the reason to migrate before the machine exists;
the Dutch source: "The PQC Migration Handbook" by AIVD, CWI and TNO
(check edition and date on its page); **simulating quantum systems**
(molecules, materials): the use the idea was proposed for (Feynman
1982) and the one the cited analyses find most credible; why most
other proposed uses are weak, from Hoefler, Häner and Troyer 2023
(the reading list): a logical gate is many orders of magnitude slower
than a transistor's (take their numbers), so a quadratic speed-up
pays back only at problem sizes that run for longer than anyone
waits, and reading classical data in is slow: their conclusion on
which speed-ups are worth pursuing, in their words; Babbush and
others 2021 (PRX Quantum 2, 010103) on quadratic speed-ups under
error correction; Aaronson's "Read the fine print" on quantum machine
learning; one sentence on "dequantised" algorithms (Tang 2019) as the
reason to distrust a speed-up that has no proof of a classical lower
bound; complexity in one paragraph: quantum computers are not known
or expected to solve NP-complete problems efficiently; **noise and
error correction**: physical two-qubit error rates of today's best
devices against the error rates long algorithms need (numbers from
named papers); a **logical qubit** is many physical qubits (the
surface code: about 2d² at distance d) and its error falls
exponentially with d only when the physical error is under a
threshold; the experiment: Google Quantum AI 2024 (Nature 638, 920,
"Quantum error correction below the surface code threshold"): read
what was shown, with its numbers (the distances, the factor by which
the logical error fell from one distance to the next, the logical
lifetime against the best physical qubit) and what was not (one
logical qubit as a memory, no logical gates between several);
**NISQ** (Preskill 2018): what has and has not been shown with noisy
devices, stated no more strongly than the source.
Figures, for example: `qalg-grover` (N = 16 or 32 amplitudes as bars
about a mean line; buttons oracle and diffusion, or one round; the
success probability and the round count; goals: over 95 %; a round
count at which it is back under 10 %); `qalg-period` (a register of
four or five qubits holding a state of a period he picks; a button
applies the quantum Fourier transform computed for real; the peaks
and the period read from them; goal: the period whose peaks fall on
indices he is given); `qalg-crossover` (a problem size, the kind of
speed-up (quadratic, cubic, quartic, exponential) and the two
machines' rates as the cited paper gives them, shown as the model's
inputs: the time each takes and the size at which the quantum one
wins; goals: the least speed-up that wins within two weeks at the
paper's rates); `qalg-code` (a physical error rate and a code
distance: the logical error from the standard scaling formula with
its constants named as the model's, and the physical qubits a logical
one and for a stated number of logical qubits; goals: the distance
for a logical error under 10⁻¹²; the physical error at which adding
distance stops helping).
Calculations: Grover rounds for a given N; the success probability
after k rounds; the security bits a 128-bit and a 256-bit key keep
against Grover; physical qubits for a stated number of logical ones
at a distance; the crossover time for a quadratic speed-up at stated
rates.
Next: where these machines stand, and what they need.

## 6. hardware.rs · `quantum.hardware` · prefix `qhw-` · "Quantum hardware in a computing centre"

Everything in this lesson that names a machine is read from the
operator's page on the day you write, and dated in the text. This
outline's names are from memory and some will be out of date.

Cover: the kinds of qubit a centre may be offered, each in a
paragraph with numbers from a named source (a vendor's or operator's
technical page or a review paper): superconducting circuits (in a
dilution refrigerator at around 10 to 20 millikelvin; gates of tens
of nanoseconds; coherence of the order of a hundred microseconds;
fixed neighbours on a chip), trapped ions (slower gates, much longer
coherence, any pair can interact), neutral atoms in optical tweezers,
spins in silicon or diamond (the Delft speciality), photons; and
quantum annealers as a different kind of machine that does not run
circuits; the numbers on a data sheet and how to read them: qubit
count, T1 and T2, one- and two-qubit gate fidelity, read-out
fidelity, connectivity, gate time, shots a second; a first estimate
of whether a circuit can run: the product of the fidelities of its
gates (state it as the rough model it is) and its duration against
T2; why the qubit count alone says little, and what composite
benchmarks try to add (quantum volume: its definition from the IBM
paper; name its limits); what the machine asks of the hall, from an
operator's or vendor's site-requirements page where you find one:
floor area, electrical power (mostly the cryogenics and control
electronics, not the chip), cooling water, helium, vibration and
magnetic fields, and time lost to cool-down and calibration; against
a rack of GPU servers, with both numbers sourced; **how a centre uses
it**: as an accelerator beside a supercomputer: a job's classical
part runs on the cluster and sends circuits to the quantum processor;
**hybrid** algorithms loop between the two, so the latency and the
queue between them matter (a variational loop of I iterations × S
shots: where the wall time goes); access through the centre's
scheduler or a cloud queue (how one named centre documents it);
simulators on the supercomputer as the place where the circuit is
developed first (lesson 4, and the build); **Europe**: the EuroHPC
Joint Undertaking's quantum computers: for each one on the JU's own
page as of the day you read it: name, hosting centre and country,
technology, vendor, qubit count as stated, and status (inaugurated,
installed, or announced), in a compact list. From memory, to be
checked and corrected: a first group of six hosting sites chosen in
October 2022 (IT4Innovations in Ostrava, LRZ near Munich, BSC in
Barcelona, GENCI with CEA in France, CINECA in Bologna, PSNC in
Poznań) and later ones, among them one in the Netherlands hosted by
SURF in Amsterdam, and Luxembourg; also the Jülich Supercomputing
Centre's JUNIQ, and VTT's machines connected to LUMI in Finland;
**the Netherlands**: Quantum Inspire (QuTech, a collaboration of TU
Delft and TNO): what it offers today by its own page (which
processors, of which technology and how many qubits, and the
emulator), how a circuit is submitted (its SDK or Qiskit plugin, from
the documentation of a named version), and SURF: what its page says
about quantum computing access from Snellius and about the EuroHPC
machine it is to host; what all this means for a job in
infrastructure: integrating a QPU is a scheduling, networking,
calibration-monitoring and facilities problem, and the classical
machine beside it does most of the computing.
Figures, for example: `qhw-run` (a circuit's width, depth and
two-qubit gate count against a device's fidelities and times, with
presets drawn from the sourced data sheets: the estimated success
probability and the duration against T2; goals: the deepest circuit a
preset runs with success over one half; the fidelity a 1 000-gate
circuit needs for the same); `qhw-hybrid` (a variational job:
iterations, shots, circuit time, repetition delay, queue wait an
iteration and classical time an iteration: the wall time split in a
bar, computed; goals: make the queue the largest part; halve the wall
time by changing one input); `qhw-hall` (a quantum system and a GPU
rack side by side with sourced power, area and cooling; a slider of
"logical qubits wanted" at a stated overhead turns it into physical
qubits and refrigerators as the model's arithmetic; goal: the
overhead at which a stated machine room is full); `qhw-sched` (a
small queue of hybrid and classical jobs on a cluster with one QPU
that goes away for calibration at set times: the schedule and the
QPU's utilisation, computed; goal: an order with no job waiting on
the QPU while it calibrates).
Calculations: success estimate from fidelity and gate count; gates
that fit in T2 at a gate time; wall time of a variational loop;
physical qubits and refrigerators for a stated logical count as the
model's arithmetic; the duty cycle of a QPU with stated calibration.
Next: the lab, a simulator at a terminal.

## Lab. lab.rs · `quantum.lab` · "A simulator at a terminal"

(Follow `brief-lab-data.md`; where it names a base commit, use the one
your prompt names.) Material: `learn/labs/quantum/`: a small crate
with no dependencies, outside the workspace, with its own
`Cargo.lock`: one binary of about 150 lines that he reads first. It
holds a vector of 2ⁿ amplitudes (two `f64` each), the pair loop for
H, X and CNOT, a sampler with a fixed generator, and subcommands:
`bell --shots N` (counts of the four outcomes), `ghz N` (builds a GHZ
state on N qubits, prints the two non-zero amplitudes, the norm, the
seconds a gate and the peak resident memory read from
`/proc/self/status` on Linux, with the macOS way, `/usr/bin/time -l`,
in the step), `gate N Q` (times H on qubit Q of N), and `--threads T`
for the last two.

Everything on this server stays under 2 GB and a minute: at most 26
qubits (1 GiB). Steps: (1) read the program; find the pair loop and
say which line is the stride; (2) `bell`: predict the four counts for
1 000 shots, run, and compare the spread with √(p(1 − p)/N); (3)
predict the memory of `ghz` for 20, 22, 24 and 26 qubits, then run
each and read the peak; a question on what 27 would need and why not
to run it on a shared 12 GB machine; (4) time a gate at each size:
the ratio from one size to the next, predicted first; (5) `gate 24 0`
against `gate 24 23`: predict which is slower and why, then measure;
the questions ask for the reason, not his numbers; (6) threads: 1
against 2 on the server, and on his laptop up to its core count:
where the speed-up stops and why (bandwidth); (7) from his measured
seconds a gate at 26 qubits, extrapolate to 40 and to 45, and compare
the memory with the machines of lesson 4; (8) on his own laptop only:
the largest n that fits in its memory, found by arithmetic first.
Quote this server's outputs as this server's (2 cores, 12 GB,
shared), with the date.

Part two, on his own machine, NOT RUN here: a Python virtual
environment with Qiskit and Qiskit Aer of a named version, written
from their documentation: the Bell and GHZ circuits, the statevector
compared with the lab's program (mind the bit order: the same
convention), and optionally one job sent to Quantum Inspire's
emulator or a real backend as its documentation describes, with a
plain note that an account is needed and that queue times vary. Show
no output you did not see.
Next: the build.

## Build. build.rs · "A parallel statevector simulator"

(Follow `brief-build-data.md`; base commit from your prompt.) Starter
`learn/builds/statevector/`, reference
`learn/builds/.reference/statevector/`, build id `qsim`. Standard
library only, no `unsafe` (the parallel kernel is expressible with
`chunks_mut`, `split_at_mut` and `std::thread::scope`; if you find a
case that is not, stop and report it). Conventions as at the top of
this file. A complex type of two `f64` is part of the work (given
only as a signature). The starter ships, clearly marked as given, a
small seeded generator (for example SplitMix64) so that sampling
tests are deterministic. About seven milestones:

1. the state: `|0…0⟩` on n qubits, a basis state, the norm, the
   probability of each index; refusing n that would overflow or
   exceed a stated limit with a typed error, never a panic;
2. one-qubit gates in place by the pair loop: X, Y, Z, H, S, T, their
   inverses, Rz and an arbitrary 2 × 2 matrix, on any qubit; tests on
   every qubit position of small registers, against amplitudes worked
   by hand, and that H twice is the identity to 1e-12;
3. controlled gates: CNOT, CZ, a controlled phase, SWAP, and a gate
   with any number of controls; control and target in either order;
4. known states: Bell, GHZ on n qubits, a uniform superposition, and
   the quantum Fourier transform on 3 and 4 qubits built from H and
   controlled phases (and the final swaps), tested against its closed
   form (basis state x goes to amplitudes e^{2πi·x·k/N}/√N) and
   against its inverse;
5. measurement: the probability of a qubit, sampling whole bit
   strings from the generator (the counts are exactly those the
   cumulative walk gives for the given seed), measuring one qubit
   with collapse and renormalisation, and the expectation of Z;
6. parallel: every gate with a thread count, giving bit-for-bit the
   same amplitudes as the serial kernel for every target qubit, every
   thread count from 1 to 8 (also when the vector is smaller than the
   thread count) and for controlled gates; no thread spawned for
   vectors under a stated size;
7. circuits as data: a small circuit type and a parser for a stated
   subset of OpenQASM 3 (`qubit[n] q;`, the gates of milestones 2 and
   3, `measure`), with typed errors carrying line numbers, and a
   binary `qsim` that runs a file and prints amplitudes or counts.

An example or bench target prints, for n from 16 up to a limit given
on the command line, the seconds a gate (low and high target, 1 to T
threads) and the bytes held: his measurements. Run it on this server
up to 26 qubits and at 1 and 2 threads only, and quote those numbers
in the README and the page as this server's, with the date; the
README tells him to take his own on his laptop up to the n its memory
allows, with the arithmetic to find that n first. Tests stay small
(at most about 20 qubits in any test, the whole suite well under a
minute here).
Measures (he predicts first): seconds a gate at 26 qubits, one
thread; speed-up at his core count; the largest n his laptop holds
and the peak memory there; the ratio of gate time, highest qubit to
lowest. The course's `mod.rs` calls the build "A parallel statevector
simulator"; keep the title.
