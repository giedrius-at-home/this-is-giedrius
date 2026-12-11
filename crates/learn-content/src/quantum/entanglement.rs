//! Lesson 3 of the quantum course: states that are not products, and
//! what measuring one qubit of several does.
//!
//! Its figures: two qubits changed by gates, with the test
//! a₀₀a₁₁ = a₀₁a₁₀ and the two factors when it holds; three qubits with
//! one of them measured, the collapse and the renormalisation; the Bell
//! circuit built gate by gate, with shots after a rotation on each side;
//! and the CHSH quantity from four settings, against every pre-agreed
//! strategy.
//!
//! The matrix of Ry was checked against Qiskit 2.6's documentation of
//! `RYGate`, and the Delft experiment against its paper (arXiv:1508.05949,
//! Nature 526, 682), both read on 9 December 2026. Every amplitude,
//! probability and S the lesson states is computed in the tests.

use std::f64::consts::FRAC_1_SQRT_2;
use std::ops::{Add, Mul, Sub};

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![entanglement()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ent-factor" => Box::new(Factor::new(spec)),
        "ent-collapse" => Box::new(Collapse::new(spec)),
        "ent-bell" => Box::new(Bell::new(spec)),
        "ent-chsh" => Box::new(Chsh::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn entanglement() -> Lesson {
    Lesson::new("quantum", "entanglement", "Entanglement and measurement", 30)
        .summary("Tell a product state from an entangled one by a test on its amplitudes, measure one qubit of several with collapse and renormalisation, predict how often an entangled pair agrees at two angles, and compute the CHSH quantity that no pre-agreed answers can exceed.")
        .text(
            r"
*Gates and circuits* built product states: each qubit had a state of its own, and the amplitude of a bit string was the product of its qubits' amplitudes. Count what that takes. A product state of n qubits is n pairs of amplitudes, **2n** complex numbers. A general state of n qubits is **2ⁿ** complex numbers, one for every bit string.

So most vectors of 2ⁿ amplitudes cannot be written as a product of n pairs. A state that cannot is **entangled**. For two qubits the next pages give the test: a product must satisfy one equation between its four amplitudes, and four amplitudes picked at random almost never do. For more qubits there are more such equations, and the product states are an ever thinner slice of all states. Almost every state is entangled.

The circuit that ended the last lesson, H on qubit 0 and a CNOT onto qubit 1, made one: (|000⟩ + |011⟩)/√2. This lesson is about such states, and about what a measurement of one qubit of several does, because that is where entanglement shows.
",
        )
        .number(
            "bytes",
            "A product state of 30 qubits is stored as 30 pairs of amplitudes, each amplitude two `f64`, 16 bytes. How many bytes does it take?",
            960.0,
            "bytes",
            "30 qubits × 2 amplitudes × 16 bytes = 960 bytes. The general state of 30 qubits takes 16 × 2³⁰ = 17 179 869 184 bytes, 16 GiB: about 18 million times as much.

Answering 16 GiB stores every product as an amplitude of its own, which is what a simulator does when it does not know the state is a product. The 960 bytes hold only while it stays one: the first CNOT that entangles two qubits ends that, as the next pages show.",
        )
        .hint("Each qubit is two amplitudes, each amplitude 16 bytes.")
        .text(
            r"
Build the entangled pair of two qubits step by step, with qubit 0 on the right of the ket. Write a₀₀, a₀₁, a₁₀, a₁₁ for the amplitudes of |00⟩, |01⟩, |10⟩, |11⟩, indices 0 to 3.

```
                    a₀₀      a₀₁      a₁₀      a₁₁
start, |00⟩         1        0        0        0
H on qubit 0        0.707    0.707    0        0
CNOT, 0 → 1         0.707    0        0        0.707
```

H spreads qubit 0 over 0 and 1. The CNOT flips qubit 1 where qubit 0 is 1, which moves the amplitude of |01⟩ to |11⟩. The result is the **Bell state** (|00⟩ + |11⟩)/√2, also written |Φ⁺⟩.

Now the test. If the state is a product of (u₀, u₁) on qubit 1 and (v₀, v₁) on qubit 0, every amplitude is a product, a_{jk} = u_j v_k, and so

a₀₀a₁₁ = u₀v₀u₁v₁ = a₀₁a₁₀

The converse holds too: when a₀₀a₁₁ = a₀₁a₁₀, the two rows (a₀₀, a₀₁) and (a₁₀, a₁₁) point the same way, one a multiple of the other, and that common row is qubit 0's state. So **two qubits are in a product state exactly when a₀₀a₁₁ = a₀₁a₁₀**. For the Bell state a₀₀a₁₁ = ½ and a₀₁a₁₀ = 0: it does not factor. No state of qubit 0 times one of qubit 1 gives 0 for |01⟩ and |10⟩ but not for |00⟩ and |11⟩.
",
        )
        .text(
            r"
The difference d = a₀₀a₁₁ − a₀₁a₁₀ says more than yes or no. Its length is never above ½, because |a₀₀a₁₁| ≤ (|a₀₀|² + |a₁₁|²)/2, the same for the other product, and all four squares add up to 1. The four **Bell states** reach ½:

```
|Φ⁺⟩ = (|00⟩ + |11⟩)/√2      |Ψ⁺⟩ = (|01⟩ + |10⟩)/√2
|Φ⁻⟩ = (|00⟩ − |11⟩)/√2      |Ψ⁻⟩ = (|01⟩ − |10⟩)/√2
```

States with |d| = ½ are called **maximally entangled**; between 0 and ½ lie the partly entangled ones.

A one-qubit gate cannot change |d|. A gate U on qubit 0 multiplies each row (a_{j0}, a_{j1}) by the same 2 × 2 matrix, so d is multiplied by the determinant of U, a number of length 1; on qubit 1 it does the same to the columns. So a one-qubit gate can neither make nor undo entanglement, and on a device the two-qubit gates are where it is made. Try it.
",
        )
        .figure(
            fig("ent-factor"),
            "Two qubits as a 2 × 2 table of amplitudes: rows are qubit 1, columns qubit 0. Pick a gate and a qubit and press Apply; for CNOT the qubit picked is the control and the other the target. Below the table, the two products of the test, their difference d and what it means; when the state factors, its two factors, each with its first amplitude made real. Watch |d| while you apply one-qubit gates only. And try a product state with all four amplitudes non-zero.",
        )
        .goal(
            "maxent",
            "Make a maximally entangled state other than |Φ⁺⟩ (and other than |Φ⁺⟩ times a global phase).",
            fig("ent-factor"),
            "max=1&phi_plus=0",
            "Make |Φ⁺⟩ with H on qubit 0 and a CNOT with control 0, then apply X or Z to either qubit. X on qubit 0 gives (|01⟩ + |10⟩)/√2 = |Ψ⁺⟩, Z on qubit 0 gives |Φ⁻⟩, and both together |Ψ⁻⟩ up to a global phase. Each is a one-qubit gate, so |d| stays at ½.

So the four Bell states are one entangled state seen through different one-qubit gates. Applying S or T after the CNOT also works: S on qubit 0 gives (|00⟩ + i|11⟩)/√2, still |d| = ½. What fails is any order with the CNOT first: on |00⟩ it does nothing, and the one-qubit gates after it make products.",
        )
        .hint("First make |Φ⁺⟩, then change it with one-qubit gates only: they keep |d|.")
        .text(
            r"
Now measure **one** qubit of several. The rule of *A qubit, without mysticism* still holds, read off the vector. Qubit q reads 1 with probability

P(1) = the sum of |a_i|² over the indices i whose bit q is 1

and 0 with the rest, P(0) = 1 − P(1). Afterwards the state holds only the strings that agree with what was read: every amplitude whose bit q differs is set to 0, and the ones left are divided by √P(read), so that their squares add up to 1 again. That is **collapse** and **renormalisation**, and it is all that a measurement does to the vector.

```rust
/// Reads qubit `q` of `state` with `u` drawn evenly from [0, 1):
/// returns the bit read and leaves `state` collapsed to it.
fn measure(state: &mut [C], q: usize, u: f64) -> u8 {
    let bit = 1 << q;
    let p0: f64 = state
        .iter()
        .enumerate()
        .filter(|(i, _)| i & bit == 0)
        .map(|(_, a)| a.norm_sqr())
        .sum();
    let read = u8::from(u >= p0);
    let kept = if read == 0 { p0 } else { 1.0 - p0 };
    let scale = 1.0 / kept.sqrt();
    for (i, a) in state.iter_mut().enumerate() {
        if u8::from(i & bit != 0) == read {
            *a = *a * scale;
        } else {
            *a = ZERO;
        }
    }
    read
}
```

It reads 0 when u falls below P(0), as the one-qubit version did. Measure qubit 0 of |Φ⁺⟩ and read 0: the amplitude of |11⟩ is set to 0 and that of |00⟩ divided by √½, so the state is |00⟩. Qubit 1 now reads 0 for certain. Read 1 instead and it is |11⟩.
",
        )
        .text(
            r"
With numbers on three qubits. Take the real state with these amplitudes for the indices 0 to 7:

```
index   0      1      2      3      4      5      6      7
ket     |000⟩  |001⟩  |010⟩  |011⟩  |100⟩  |101⟩  |110⟩  |111⟩
a       0.5    0.2    0.4    0.1    0.4   −0.3    0.2    0.5
```

The squares add up to 1. Qubit 2 is bit 2, set in the indices 4 to 7, so it reads 1 with probability 0.16 + 0.09 + 0.04 + 0.25 = 0.54. Say it reads 1. The amplitudes of indices 0 to 3 become 0, and the four others are divided by √0.54 = 0.735:

```
|100⟩  0.544    |101⟩ −0.408    |110⟩  0.272    |111⟩  0.680
```

Their squares add up to 1 again. Qubits 0 and 1 are left in the state these four describe, and that state can itself be a product or not: here 0.544 × 0.680 = 0.370 and −0.408 × 0.272 = −0.111, so qubits 0 and 1 are still entangled.
",
        )
        .number(
            "p1",
            "In the same three-qubit state, (0.5, 0.2, 0.4, 0.1, 0.4, −0.3, 0.2, 0.5) for the indices 0 to 7, what is the probability that qubit 1 reads 1?",
            0.46,
            "",
            "Qubit 1 is bit 1, set in the indices 2, 3, 6 and 7: |010⟩, |011⟩, |110⟩ and |111⟩. Their squares are 0.16 + 0.01 + 0.04 + 0.25 = 0.46.

The tempting sets are the wrong bit. Indices 4 to 7 belong to qubit 2 (0.54, as above), and the odd indices to qubit 0 (0.04 + 0.01 + 0.09 + 0.25 = 0.39). Reading the ket from the left as qubit 0 picks the textbook order, which this course does not use.",
        )
        .hint("Which indices from 0 to 7 have bit 1 set? Add the squares of their amplitudes.")
        .figure(
            fig("ent-collapse"),
            "Three qubits in a state you pick: GHZ = (|000⟩ + |111⟩)/√2, W = (|001⟩ + |010⟩ + |100⟩)/√3, a product, or the state of the last question. Pick the qubit to measure and the outcome, or Draw to take it from a fixed sequence of numbers, then press Measure. The top row is the state before, the lower row after: zeroed cells are greyed and the rest divided by √P. Below, what is left of the other two qubits, and the test of the last pages on it.",
        )
        .goal(
            "leftent",
            "Find a state, a qubit and an outcome such that after the measurement the other two qubits are still entangled.",
            fig("ent-collapse"),
            "measured=1&rest=entangled",
            "W, any qubit, outcome 0. Measure qubit 0 of W and read 0 (probability 2/3): |001⟩ is zeroed and the other two amplitudes, 1/√3 each, are divided by √(2/3), giving (|010⟩ + |100⟩)/√2: qubits 1 and 2 in |Ψ⁺⟩, maximally entangled. Read 1 instead (probability 1/3) and the rest is |00⟩, a product.

GHZ never leaves an entangled pair: read 0 and it is |000⟩, read 1 and it is |111⟩. One reading settles all three qubits. So two states that are both entangled behave differently when one qubit is lost or measured, and which pair is left matters for what a circuit can still do with it. The state of the last question, measured on qubit 2 and read as 1, also leaves an entangled pair, partly entangled.",
        )
        .hint("Try W: which outcome leaves two strings that differ in both remaining qubits?")
        .about(
            "after",
            "In the state of the question before, qubit 1 is measured and reads 1. What is the amplitude of |111⟩ afterwards, to three decimals?",
            0.737,
            0.0005,
            "",
            "Qubit 1 reads 1 with probability 0.46, so the four amplitudes with bit 1 set are divided by √0.46 = 0.678: |111⟩ goes from 0.5 to 0.5 / 0.678 = 0.737. The others become |010⟩ 0.590, |011⟩ 0.147 and |110⟩ 0.295, and the squares of the four add up to 1.

Dividing by 0.46 instead of its square root gives 1.087, an amplitude longer than 1: the probabilities, the squares, are what is divided by 0.46. Leaving the amplitude at 0.5 forgets the renormalisation, and the squares would add up to 0.46.",
        )
        .with(fig("ent-collapse").set("state", "given"))
        .hint("Divide by the square root of the probability of what was read.")
        .text(
            r"
A simulator measures in two ways. To measure every qubit at the end, it draws one number u and walks the cumulative probabilities of the 2ⁿ strings until the sum passes u; that string is the shot.

```rust
/// One shot of every qubit: the index whose cumulative probability
/// first passes `u`.
fn sample(state: &[C], u: f64) -> usize {
    let mut total = 0.0;
    for (i, a) in state.iter().enumerate() {
        total += a.norm_sqr();
        if u < total {
            return i;
        }
    }
    state.len() - 1
}
```

The state does not change, so a simulator runs the circuit once and draws as many shots as it likes from the same final vector; built once, the running sums can be searched by halving, n steps a shot. A device cannot do that: every shot runs the whole circuit again, because reading the qubits destroys the state, and a state cannot be copied (the last lesson).

To measure in the **middle** of a circuit, with gates after it, a simulator uses the collapse of the last pages. The state that follows depends on the bit read, so each shot runs the rest of the circuit on its own vector: mid-circuit measurements take away the shortcut of many shots from one vector.
",
        )
        .text(
            r"
What does entanglement look like from outside? Not like anything in one qubit. Each qubit of |Φ⁺⟩ alone reads 0 or 1 half the time: P(qubit 0 reads 1) = |a₀₁|² + |a₁₁|² = ½. What is there is a **correlation**: the two always agree, because only |00⟩ and |11⟩ have amplitudes.

Measurement in another direction. A gate before a measurement chooses what is asked, as *A qubit, without mysticism* showed with H. Here the gate is the rotation Ry(θ), a turn by θ about the y axis of the Bloch sphere, with the matrix that Qiskit 2.6's documentation gives:

```
Ry(θ) = | cos(θ/2)  −sin(θ/2) |
        | sin(θ/2)   cos(θ/2) |
```

Ry(θ) and then a reading is a reading along a direction at the angle θ from the z axis, in the plane of x and z. Apply Ry(α) to qubit 0 and Ry(β) to qubit 1 of |Φ⁺⟩, then read both. Working through the four amplitudes, the two agree with probability

P(agree) = cos²((α − β)/2)

Equal angles: they always agree. A difference of 180°: they never do. A difference of 45°: cos²(22.5°) = 0.854. Only the difference counts.
",
        )
        .figure(
            fig("ent-bell"),
            "The Bell circuit on two wires, built one column at a time with Next gate: H, then the CNOT, then a rotation on each side by the two sliders. The four amplitudes are those after the last column built. Under them, 1 000 shots drawn from a fixed sequence of numbers, the same each time, counted by outcome; the agreement rate against the prediction from the state.",
        )
        .goal(
            "disagree",
            "Build the whole circuit and set the two angles so that the pair disagrees in every one of the 1 000 shots.",
            fig("ent-bell"),
            "built=1&agree_max=0",
            "Any two angles 180° apart, such as α = 180° and β = 0°. Then P(agree) = cos²(90°) = 0, and the shots read only 01 and 10. Ry(180°) on qubit 0 turns |0⟩ into |1⟩ and |1⟩ into −|0⟩, so |Φ⁺⟩ becomes (|01⟩ − |10⟩)/√2: the Bell state |Ψ⁻⟩, which disagrees whenever both are read in the same direction.

Setting both angles to 180° gives agreement every time: only the difference counts. And before the rotation column is built, no angle does anything.",
        )
        .hint("P(agree) = cos²((α − β)/2). When is it 0?")
        .number(
            "agree",
            "Qubit 0 of |Φ⁺⟩ is rotated by α = 30° and qubit 1 by β = 90°, then both are read. With what probability do the two readings agree?",
            0.75,
            "",
            "cos²((30° − 90°)/2) = cos²(30°) = 0.75. Out of 1 000 shots, about 750 agree; the counts of lesson 1 apply, so 750 give or take a standard error of √(0.75 × 0.25 / 1 000) ≈ 0.014 in the rate.

cos²(60°) = 0.25 forgets the half angle. The half is the same one that put |0⟩ and |1⟩, at right angles as vectors, at opposite poles of the Bloch sphere: a turn of the measurement by 180° on the sphere is a full swap of the outcomes.",
        )
        .with(fig("ent-bell").set("steps", 3).set("alpha", 30).set("beta", 90))
        .hint("Put the difference of the angles into cos²((α − β)/2).")
        .text(
            r"
Does Bob, holding qubit 1, change what Alice sees on qubit 0 by choosing β? Compute her side alone. With α = 30°: for β = 0° the state after both rotations has P(qubit 0 reads 1) = 0.5, and for β = 90° it is 0.5 again. That is no accident: for every α and β, P(qubit 0 reads 1) = ½. What β changes is only how her readings line up with his, cos²(15°) = 0.933 agreement against cos²(30°) = 0.75, and that shows only when the two lists of readings are put side by side, which needs an ordinary channel.

So entanglement sends nothing. This is the **no-signalling** property, and it holds for every state and every gate on the far side, not only here: the probabilities of a measurement on one qubit depend only on what is done to that qubit. Popular accounts that speak of one particle 'instantly influencing' the other mislead here: no experiment on one side alone can tell what was done on the other.
",
        )
        .multi(
            "signal",
            "Alice and Bob share many copies of |Φ⁺⟩, qubit 0 with Alice and qubit 1 with Bob, far apart. Which statements hold?",
            &[
                "Whatever angle Bob chooses, Alice's qubit reads 1 half the time",
                "Bob can send Alice one bit by choosing β = 0° for a 0 and β = 180° for a 1",
                "If both choose the same angle, their readings always agree",
                "After Alice reads 0 at angle 0° and before Bob rotates, the simulator's vector holds only |00⟩",
                "Alice's counts change the moment Bob rotates his qubit",
            ],
            &[0, 2, 3],
            "Alice's marginal is ½ for every β, so the first holds and the second and fifth fail: Bob's choice changes the agreement, which Alice sees only when she compares her list with his. β = 180° turns perfect agreement into perfect disagreement, but each of her own readings is still a fair coin.

Equal angles give cos²(0) = 1. And after Alice's reading the vector has collapsed: |11⟩ is zeroed and |00⟩ renormalised to 1, so Bob's qubit will read 0. That is a statement about the joint vector, which a simulator holds and nature does not show to either side alone.",
        )
        .hint("Compute P(qubit 0 reads 1) for two values of β.")
        .text(
            r"
Could the qubits simply carry their answers from the start, agreed when the pair was made, like two sealed envelopes? Test it with Clauser, Horne, Shimony and Holt's quantity (Physical Review Letters 23, 880, 1969), called **CHSH**. Alice chooses one of two angles, a or a′, Bob one of two, b or b′, and each reading is counted as +1 or −1. The **correlation** E = P(agree) − P(disagree), and

S = E(a, b) + E(a, b′) + E(a′, b) − E(a′, b′)

If each qubit carries its answers beforehand, Alice's are two numbers A and A′, each +1 or −1, and Bob's are B and B′. Then S = A(B + B′) + A′(B − B′). One bracket is 0 and the other is ±2, so S is +2 or −2 for every one of the 16 choices, and any random mix of them averages to between −2 and 2. **|S| ≤ 2** for every account of this kind.

For |Φ⁺⟩, E = cos(α − β). At a = 0°, a′ = 90°, b = 45° and b′ = 315°, three correlations are cos 45° = 0.707 and the subtracted one is cos 225° = −0.707: S = 4 × 0.707 = 2√2 ≈ 2.83. No pre-agreed answers do that.
",
        )
        .figure(
            fig("ent-chsh"),
            "The four directions on one circle, Alice's two solid, Bob's two dashed, set by the sliders. On the right, the four correlations from the state and from 1 000 shots each, drawn from a fixed sequence; below, S from both on a scale with the limit 2 marked, and the best S of the 16 pre-agreed strategies, computed by trying them all.",
        )
        .goal(
            "above",
            "Set the four angles so that S from the state is above 2.8.",
            fig("ent-chsh"),
            "s_min=2.8",
            "a = 0°, a′ = 90°, b = 45°, b′ = 315°, or the same turned by any common angle: S = 2.83. The three added pairs are 45° apart and the subtracted pair 225°, cos 225° = −0.707, so all four terms push S up. From 1 000 shots a setting, S lands near 2.83 by its own luck, within about 0.05.

The 16 pre-agreed strategies stay at 2 whatever the angles, because their S does not depend on the angles at all. On the figure's grid of 15° no setting gives more than 2.83 for this state.",
        )
        .hint("Put Alice's two directions 90° apart and Bob's halfway between them on either side.")
        .about(
            "chsh",
            "For |Φ⁺⟩ with a = 0°, a′ = 90°, b = 30° and b′ = 330°, what is S, to two decimals?",
            2.73,
            0.005,
            "",
            "E(a, b) = cos 30° = 0.866, E(a, b′) = cos(−330°) = 0.866, E(a′, b) = cos 60° = 0.5 and E(a′, b′) = cos(−240°) = −0.5. S = 0.866 + 0.866 + 0.5 − (−0.5) = 2.73: above 2, below 2.83.

Forgetting that the last term is subtracted gives 1.73, under the limit, and taking every cosine as positive misses that cos 240° is negative.",
        )
        .with(fig("ent-chsh"))
        .hint("E = cos(α − β) for each of the four pairs, and subtract the last.")
        .text(
            r"
The experiment was done in Delft. Hensen and others (Nature 526, 682, 2015) entangled the electron spins of two nitrogen-vacancy centres in diamond, in labs 1 280 m apart on the campus of TU Delft. The distance mattered: it gave each side time to choose its setting at random and read its spin before light could carry news of the other side's choice. In 245 trials, during 220 hours of measurement, they found **S = 2.42 ± 0.20**, and the paper puts the probability that a model with pre-agreed answers, for sites that far apart, produces such data at p = 0.039. Two things in that line are this course's. The result is below 2.83 because the state and its readout were imperfect: the paper estimates its fidelity to the ideal state at 0.92 ± 0.03 and, with the readout fidelities, expected S = 2.30 ± 0.07. And the ± 0.20 is wide because 245 samples are few: the √N of the first lesson.

Entanglement is not limited to pairs. The **GHZ** state of n qubits, (|0…0⟩ + |1…1⟩)/√2, is made by H on one qubit and a chain of CNOTs, and one reading settles every qubit. It has 2 non-zero amplitudes out of 2ⁿ, so the count of non-zero amplitudes does not measure entanglement either.

For you, the point is storage. Entanglement is exactly what keeps the vector from being stored as n small pieces: a product of 30 qubits is 960 bytes, an entangled state of 30 may need all 16 GiB. And a circuit that makes little entanglement can be simulated far more cheaply than its 2ⁿ amplitudes suggest, by methods that lesson 4 names.
",
        )
        .text(
            r"
**What you can do now**

- Count the numbers a product state and a general state of n qubits take, and say why almost every state is entangled.
- Build |Φ⁺⟩ from H and a CNOT amplitude by amplitude, and test two qubits for a product with a₀₀a₁₁ = a₀₁a₁₀.
- Measure one qubit of several: its probability as a sum of squares, then collapse and renormalise.
- Draw shots from a final state, and say why a simulator can reuse it and a device cannot.
- Predict the agreement of an entangled pair at two angles, and show that one side's statistics do not depend on the other's choice.
- Compute S from four settings, and show why pre-agreed answers stay within 2.

Next: computing all this on a classical machine.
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

    /// A turn by `degrees`: length 1.
    fn turn(degrees: f64) -> Self {
        let r = degrees.to_radians();
        Self::new(r.cos(), r.sin())
    }

    fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    /// The length squared: the probability, for an amplitude.
    fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn len(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// The angle in degrees, from 0 up to 360.
    fn angle(self) -> f64 {
        let a = self.im.atan2(self.re).to_degrees();
        let a = if a < 0.0 { a + 360.0 } else { a };
        if a > 360.0 - 1e-6 { 0.0 } else { a }
    }
}

impl Add for C {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.re + o.re, self.im + o.im)
    }
}

impl Sub for C {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.re - o.re, self.im - o.im)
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
const ONE: C = C::new(1.0, 0.0);
const I: C = C::new(0.0, 1.0);

type Matrix = [[C; 2]; 2];

/// The one-qubit gates of this lesson.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum One {
    H,
    X,
    Z,
    S,
    T,
}

impl One {
    fn name(self) -> &'static str {
        match self {
            Self::H => "H",
            Self::X => "X",
            Self::Z => "Z",
            Self::S => "S",
            Self::T => "T",
        }
    }

    fn matrix(self) -> Matrix {
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        match self {
            Self::H => [[r, r], [r, r * -1.0]],
            Self::X => [[ZERO, ONE], [ONE, ZERO]],
            Self::Z => [[ONE, ZERO], [ZERO, ONE * -1.0]],
            Self::S => [[ONE, ZERO], [ZERO, I]],
            Self::T => [[ONE, ZERO], [ZERO, C::turn(45.0)]],
        }
    }
}

/// Ry(θ) for θ in degrees, as Qiskit 2.6 documents `RYGate`.
fn ry(degrees: f64) -> Matrix {
    let half = (degrees / 2.0).to_radians();
    let (c, s) = (C::new(half.cos(), 0.0), C::new(half.sin(), 0.0));
    [[c, s * -1.0], [s, c]]
}

/// Applies the 2 × 2 matrix `m` to qubit `q` of `state`: the pair loop
/// of the last lesson.
fn apply(state: &mut [C], q: usize, m: Matrix) {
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

/// CNOT with control `c` and target `t`.
fn cnot(state: &mut [C], c: usize, t: usize) {
    let step = 1 << t;
    for i in 0..state.len() {
        if i & step == 0 && i & (1 << c) != 0 {
            state.swap(i, i | step);
        }
    }
}

/// |0…0⟩ of `n` qubits.
fn ground(n: usize) -> Vec<C> {
    let mut s = vec![ZERO; 1 << n];
    s[0] = ONE;
    s
}

/// A real state from its amplitudes.
fn real(a: &[f64]) -> Vec<C> {
    a.iter().map(|x| C::new(*x, 0.0)).collect()
}

/// Reads qubit `q` of `state` with `u` drawn evenly from [0, 1):
/// returns the bit read and leaves `state` collapsed to it. As the
/// lesson writes it.
fn measure(state: &mut [C], q: usize, u: f64) -> u8 {
    let bit = 1 << q;
    let p0: f64 = state
        .iter()
        .enumerate()
        .filter(|(i, _)| i & bit == 0)
        .map(|(_, a)| a.norm_sqr())
        .sum();
    let read = u8::from(u >= p0);
    let kept = if read == 0 { p0 } else { 1.0 - p0 };
    let scale = 1.0 / kept.sqrt();
    for (i, a) in state.iter_mut().enumerate() {
        if u8::from(i & bit != 0) == read {
            *a = *a * scale;
        } else {
            *a = ZERO;
        }
    }
    read
}

/// The probability that qubit `q` of `state` reads 1.
fn prob_one(state: &[C], q: usize) -> f64 {
    state
        .iter()
        .enumerate()
        .filter(|(i, _)| i & (1 << q) != 0)
        .map(|(_, a)| a.norm_sqr())
        .sum()
}

/// `state` collapsed to qubit `q` reading `read`, with the probability of
/// that reading; `None` when it cannot be read.
fn collapse(state: &[C], q: usize, read: u8) -> Option<(Vec<C>, f64)> {
    let p1 = prob_one(state, q);
    let p = if read == 1 { p1 } else { 1.0 - p1 };
    if p < 1e-12 {
        return None;
    }
    let scale = 1.0 / p.sqrt();
    let after = state
        .iter()
        .enumerate()
        .map(|(i, a)| {
            if u8::from(i & (1 << q) != 0) == read {
                *a * scale
            } else {
                ZERO
            }
        })
        .collect();
    Some((after, p))
}

/// One shot of every qubit: the index whose cumulative probability first
/// passes `u`. As the lesson writes it.
fn sample(state: &[C], u: f64) -> usize {
    let mut total = 0.0;
    for (i, a) in state.iter().enumerate() {
        total += a.norm_sqr();
        if u < total {
            return i;
        }
    }
    state.len() - 1
}

/// a₀₀a₁₁ − a₀₁a₁₀ of a state of two qubits.
fn det(a: &[C]) -> C {
    a[0] * a[3] - a[1] * a[2]
}

/// The two factors of a product state of two qubits, qubit 1 then qubit
/// 0, with qubit 0's first non-zero amplitude made real and positive;
/// `None` when it does not factor.
fn factors(a: &[C]) -> Option<([C; 2], [C; 2])> {
    if det(a).len() > 1e-9 {
        return None;
    }
    let rows = [[a[0], a[1]], [a[2], a[3]]];
    let norm = |r: [C; 2]| (r[0].norm_sqr() + r[1].norm_sqr()).sqrt();
    let row = if norm(rows[0]) >= norm(rows[1]) {
        rows[0]
    } else {
        rows[1]
    };
    let n = norm(row);
    let mut v = [row[0] * (1.0 / n), row[1] * (1.0 / n)];
    let first = if v[0].len() > 1e-9 { v[0] } else { v[1] };
    let phase = first * (1.0 / first.len());
    v = [v[0] * phase.conj(), v[1] * phase.conj()];
    let u = [
        rows[0][0] * v[0].conj() + rows[0][1] * v[1].conj(),
        rows[1][0] * v[0].conj() + rows[1][1] * v[1].conj(),
    ];
    Some((u, v))
}

/// The six named one-qubit states.
fn named_one(w: [C; 2]) -> Option<&'static str> {
    let r = FRAC_1_SQRT_2;
    let named: [(&str, [C; 2]); 6] = [
        ("|0⟩", [ONE, ZERO]),
        ("|1⟩", [ZERO, ONE]),
        ("|+⟩", [C::new(r, 0.0), C::new(r, 0.0)]),
        ("|−⟩", [C::new(r, 0.0), C::new(-r, 0.0)]),
        ("|+i⟩", [C::new(r, 0.0), C::new(0.0, r)]),
        ("|−i⟩", [C::new(r, 0.0), C::new(0.0, -r)]),
    ];
    named.iter().find_map(|(name, n)| {
        let overlap = n[0].conj() * w[0] + n[1].conj() * w[1];
        ((overlap.len() - 1.0).abs() < 1e-9).then_some(*name)
    })
}

/// Index `i` as a ket of `n` qubits, qubit 0 on the right: "|101⟩".
fn ket(i: usize, n: usize) -> String {
    format!("|{i:0n$b}⟩")
}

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

/// An amplitude in words: "0.707 at 180°", or "0".
fn amp_text(a: C) -> String {
    if a.len() < 1e-9 {
        "0".to_owned()
    } else if a.im.abs() < 1e-9 {
        tidy(a.re, 3)
    } else {
        format!("{} at {}°", tidy(a.len(), 3), tidy(a.angle(), 1))
    }
}

/// A state as a sum of kets with their amplitudes, zeros left out.
fn sum_text(state: &[C], n: usize) -> String {
    let mut out = String::new();
    for (i, a) in state.iter().enumerate() {
        if a.len() < 1e-9 {
            continue;
        }
        let real = a.im.abs() < 1e-9;
        let (sign, body) = if real && a.re < 0.0 {
            ("−", tidy(-a.re, 3))
        } else if real {
            ("+", tidy(a.re, 3))
        } else {
            ("+", format!("({})", amp_text(*a)))
        };
        if out.is_empty() {
            if sign == "−" {
                out.push('−');
            }
        } else {
            out.push_str(&format!(" {sign} "));
        }
        out.push_str(&body);
        out.push_str(&ket(i, n));
    }
    if out.is_empty() { "0".to_owned() } else { out }
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source of
/// disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The `i`th number of the fixed sequence `seed`, evenly in [0, 1).
fn uniform(seed: u64, i: u64) -> f64 {
    (mix(seed.wrapping_add(i)) >> 11) as f64 / (1_u64 << 53) as f64
}

/// Shots drawn from `state`: the count of each index.
fn counts(state: &[C], seed: u64, shots: u64) -> Vec<u64> {
    let mut out = vec![0; state.len()];
    for i in 0..shots {
        out[sample(state, uniform(seed, i))] += 1;
    }
    out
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

/// The shots of the figures that sample.
const SHOTS: u64 = 1000;

// Two qubits, and whether they factor.

/// The gates the factor figure offers; the last is CNOT.
const FACTOR_GATES: [&str; 6] = ["H", "X", "Z", "S", "T", "CNOT"];
const ONES: [One; 5] = [One::H, One::X, One::Z, One::S, One::T];
/// The most gates a figure keeps.
const MOST_GATES: usize = 16;

/// Two qubits changed by gates, with the test for a product.
#[derive(Clone, Debug)]
pub struct Factor {
    a: Vec<C>,
    gate: usize,
    qubit: usize,
    done: Vec<String>,
}

impl Factor {
    /// Starts at |00⟩, with `gate` and `qubit` picked.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            a: ground(2),
            gate: usize::try_from(spec.whole("gate", 0)).unwrap_or(0) % FACTOR_GATES.len(),
            qubit: usize::try_from(spec.whole("qubit", 0)).unwrap_or(0) % 2,
            done: Vec::new(),
        }
    }

    fn apply(&mut self) {
        if self.done.len() >= MOST_GATES {
            return;
        }
        let q = self.qubit;
        if self.gate == ONES.len() {
            cnot(&mut self.a, q, 1 - q);
            self.done.push(format!("CNOT {q}→{}", 1 - q));
        } else {
            let g = ONES[self.gate];
            apply(&mut self.a, q, g.matrix());
            self.done.push(format!("{} q{q}", g.name()));
        }
    }

    fn d(&self) -> f64 {
        det(&self.a).len()
    }

    fn product(&self) -> bool {
        self.d() < 1e-9
    }

    fn max(&self) -> bool {
        (self.d() - 0.5).abs() < 1e-9
    }

    fn nonzero(&self) -> usize {
        self.a.iter().filter(|a| a.len() > 1e-9).count()
    }

    /// Whether the state is |Φ⁺⟩ up to a global phase.
    fn phi_plus(&self) -> bool {
        let r = FRAC_1_SQRT_2;
        let overlap = (self.a[0] + self.a[3]) * r;
        (overlap.len() - 1.0).abs() < 1e-9
    }

    fn verdict(&self) -> &'static str {
        if self.product() {
            "a product state"
        } else if self.max() {
            "maximally entangled"
        } else {
            "entangled, partly"
        }
    }

    fn factor_text(&self) -> (String, String) {
        match factors(&self.a) {
            Some((u, v)) => {
                let one = |w: [C; 2]| match named_one(w) {
                    Some(name) => format!("({}, {}), {name}", amp_text(w[0]), amp_text(w[1])),
                    None => format!("({}, {})", amp_text(w[0]), amp_text(w[1])),
                };
                (
                    format!("qubit 1: {}", one(u)),
                    format!("qubit 0: {}", one(v)),
                )
            }
            None => (
                "no state of qubit 0 times one of qubit 1".to_owned(),
                "gives these four amplitudes".to_owned(),
            ),
        }
    }
}

impl Figure for Factor {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "rows: qubit 1; columns: qubit 0",
        );
        let cx = |k: usize| 70.0 + 124.0 * k as f64;
        let cy = |j: usize| 40.0 + 54.0 * j as f64;
        for k in 0..2 {
            svg.text(
                (cx(k) + 58.0, 32.0),
                "lf-mid lf-small lf-muted",
                &format!("q0 = {k}"),
            );
        }
        for j in 0..2 {
            svg.text(
                (8.0, cy(j) + 30.0),
                "lf-small lf-muted",
                &format!("q1 = {j}"),
            );
            for k in 0..2 {
                let i = 2 * j + k;
                let a = self.a[i];
                svg.rect(
                    (cx(k), cy(j), 116.0, 48.0),
                    4.0,
                    if a.len() > 1e-9 {
                        "lf-box lf-c1"
                    } else {
                        "lf-box"
                    },
                );
                svg.text(
                    (cx(k) + 58.0, cy(j) + 18.0),
                    "lf-mid lf-small lf-mono",
                    &format!("a{}{} {}", sub(j), sub(k), ket(i, 2)),
                );
                svg.text(
                    (cx(k) + 58.0, cy(j) + 38.0),
                    "lf-mid lf-small",
                    &amp_text(a),
                );
            }
        }
        // A gauge of |d| from 0 to ½.
        let (gx, top, bottom) = (340.0, 40.0, 142.0);
        svg.text((gx + 10.0, 32.0), "lf-mid lf-small lf-muted", "|d|");
        svg.rect((gx, top, 20.0, bottom - top), 3.0, "lf-box");
        let h = (bottom - top) * (self.d() / 0.5).min(1.0);
        if h > 0.5 {
            svg.rect((gx, bottom - h, 20.0, h), 3.0, "lf-on");
        }
        svg.text((gx + 26.0, top + 8.0), "lf-small", "½");
        svg.text((gx + 26.0, bottom), "lf-small", "0");

        let d = det(&self.a);
        svg.text(
            (8.0, 170.0),
            "lf-small",
            &format!(
                "a₀₀a₁₁ = {}    a₀₁a₁₀ = {}",
                amp_text(self.a[0] * self.a[3]),
                amp_text(self.a[1] * self.a[2])
            ),
        );
        svg.text(
            (8.0, 188.0),
            "lf-small",
            &format!(
                "d = a₀₀a₁₁ − a₀₁a₁₀ = {}, |d| = {} of at most 0.5",
                amp_text(d),
                tidy(d.len(), 3)
            ),
        );
        svg.text(
            (8.0, 210.0),
            "lf-bold",
            &format!("The state is {}.", self.verdict()),
        );
        let (first, second) = self.factor_text();
        svg.text((8.0, 230.0), "lf-small", &first);
        svg.text((8.0, 248.0), "lf-small", &second);
        let shown = if self.done.is_empty() {
            "none yet".to_owned()
        } else if self.done.len() > 6 {
            format!("… {}", self.done[self.done.len() - 6..].join(", "))
        } else {
            self.done.join(", ")
        };
        svg.text(
            (8.0, 276.0),
            "lf-small lf-muted",
            &format!("applied: {shown}"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("gate", "Gate", &FACTOR_GATES, self.gate),
            pick("qubit", "On qubit (CNOT: control)", &["0", "1"], self.qubit),
            button("apply", "Apply", self.done.len() < MOST_GATES),
            button("reset", "Reset", !self.done.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(g) = action.picked("gate") {
            self.gate = g.min(FACTOR_GATES.len() - 1);
        } else if let Some(q) = action.picked("qubit") {
            self.qubit = q.min(1);
        } else {
            match action.pressed() {
                Some("apply") => self.apply(),
                Some("reset") => {
                    self.a = ground(2);
                    self.done.clear();
                }
                _ => {}
            }
        }
    }

    fn readout(&self) -> String {
        let after = if self.done.is_empty() {
            "with no gate applied yet".to_owned()
        } else {
            format!(
                "after {} ({})",
                counted(self.done.len(), "gate", "gates"),
                self.done.join(", ")
            )
        };
        let (first, second) = self.factor_text();
        let factored = if self.product() {
            format!("; it factors as {first} and {second}")
        } else {
            String::new()
        };
        format!(
            "The state is {}, {after}: |d| = |a₀₀a₁₁ − a₀₁a₁₀| = {}, so it is {}{factored}.",
            sum_text(&self.a, 2),
            tidy(self.d(), 3),
            self.verdict(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "product" => yes(want, self.product()),
            "entangled" => yes(want, !self.product()),
            "max" => yes(want, self.max()),
            "phi_plus" => yes(want, self.phi_plus()),
            "nonzero" => is(want, self.nonzero() as f64),
            _ => false,
        })
    }
}

/// Digits as subscripts: 1 gives "₁".
fn sub(d: usize) -> char {
    ['₀', '₁', '₂', '₃'][d.min(3)]
}

// Three qubits, one of them measured.

/// The states the collapse figure offers: goal key, name, amplitudes.
const STATES: [&str; 4] = ["ghz", "w", "product", "given"];
const STATE_NAMES: [&str; 4] = ["GHZ", "W", "Product", "Given"];
/// The state of the lesson's worked example and questions.
const GIVEN: [f64; 8] = [0.5, 0.2, 0.4, 0.1, 0.4, -0.3, 0.2, 0.5];
/// The seed of the draws.
const DRAW_SEED: u64 = 0xC011_A95E;

fn three(which: usize) -> Vec<C> {
    let r = FRAC_1_SQRT_2;
    let t = 1.0 / 3.0_f64.sqrt();
    match which {
        0 => real(&[r, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, r]),
        1 => real(&[0.0, t, t, 0.0, t, 0.0, 0.0, 0.0]),
        // Qubit 0 in (0.6, 0.8), qubit 1 in |+⟩, qubit 2 in |0⟩.
        2 => real(&[0.6 * r, 0.8 * r, 0.6 * r, 0.8 * r, 0.0, 0.0, 0.0, 0.0]),
        _ => real(&GIVEN),
    }
}

/// The two qubits other than `q` of a state of three in which qubit `q`
/// is settled: their four amplitudes, the higher qubit first.
fn rest(state: &[C], q: usize, read: u8) -> Vec<C> {
    (0..4)
        .map(|k: usize| {
            let low = k & ((1 << q) - 1);
            let high = (k >> q) << (q + 1);
            state[high | low | (usize::from(read) << q)]
        })
        .collect()
}

/// Three qubits in a chosen state, one of them measured.
#[derive(Clone, Debug)]
pub struct Collapse {
    which: usize,
    qubit: usize,
    /// 0 or 1 chosen, or 2 to draw.
    outcome: usize,
    /// The bit read and the probability it had, once measured.
    measured: Option<(u8, f64)>,
    /// How many numbers have been drawn.
    draws: u64,
    /// Whether the last press asked for an outcome that cannot be read.
    refused: bool,
}

impl Collapse {
    /// `state` (ghz, w, product or given), `qubit` and `outcome` (0, 1 or
    /// 2 to draw) as it starts.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            which: STATES
                .iter()
                .position(|s| *s == spec.text("state", "ghz"))
                .unwrap_or(0),
            qubit: usize::try_from(spec.whole("qubit", 0)).unwrap_or(0) % 3,
            outcome: usize::try_from(spec.whole("outcome", 0)).unwrap_or(0) % 3,
            measured: None,
            draws: 0,
            refused: false,
        }
    }

    fn before(&self) -> Vec<C> {
        three(self.which)
    }

    fn after(&self) -> Option<Vec<C>> {
        let (read, _) = self.measured?;
        collapse(&self.before(), self.qubit, read).map(|(a, _)| a)
    }

    fn rest(&self) -> Option<Vec<C>> {
        let (read, _) = self.measured?;
        self.after().map(|a| rest(&a, self.qubit, read))
    }

    fn rest_entangled(&self) -> Option<bool> {
        self.rest().map(|r| det(&r).len() > 1e-9)
    }

    fn measure(&mut self) {
        self.refused = false;
        let read = if self.outcome == 2 {
            let mut state = self.before();
            let u = uniform(DRAW_SEED, self.draws);
            self.draws += 1;
            measure(&mut state, self.qubit, u)
        } else {
            self.outcome as u8
        };
        match collapse(&self.before(), self.qubit, read) {
            Some((_, p)) => self.measured = Some((read, p)),
            None => self.refused = true,
        }
    }

    fn others(&self) -> (usize, usize) {
        let o: Vec<usize> = (0..3).filter(|k| *k != self.qubit).collect();
        (o[1], o[0])
    }
}

impl Figure for Collapse {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let q = self.qubit;
        let x = |k: usize| 8.0 + 48.0 * k as f64;
        let before = self.before();
        let row = |svg: &mut Svg, y: f64, a: &[C], kept: Option<u8>| {
            for (k, amp) in a.iter().enumerate() {
                let cx = x(k) + 22.0;
                let zeroed = kept.is_some_and(|r| u8::from(k & (1 << q) != 0) != r);
                let class = match kept {
                    Some(_) if zeroed => "lf-soft",
                    Some(_) => "lf-box lf-flash",
                    None => "lf-box",
                };
                svg.rect((x(k), y, 44.0, 42.0), 4.0, class);
                svg.text((cx, y + 16.0), "lf-mid lf-mono lf-small", &ket(k, 3));
                let muted = if amp.len() < 1e-9 { " lf-muted" } else { "" };
                svg.text(
                    (cx, y + 34.0),
                    &format!("lf-mid lf-small{muted}"),
                    &amp_text(*amp),
                );
            }
        };
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!(
                "before: {}; the cells of qubit {q} = 1 are underlined",
                STATE_NAMES[self.which]
            ),
        );
        row(&mut svg, 22.0, &before, None);
        for k in 0..8 {
            if k & (1 << q) != 0 {
                svg.line((x(k) + 6.0, 68.0), (x(k) + 38.0, 68.0), "lf-accent-line");
            }
        }
        let p1 = prob_one(&before, q);
        match (self.measured, self.after()) {
            (Some((read, p)), Some(after)) => {
                svg.text(
                    (8.0, 90.0),
                    "lf-small lf-muted",
                    &format!("after qubit {q} reads {read}: zeroed cells greyed"),
                );
                row(&mut svg, 98.0, &after, Some(read));
                svg.text(
                    (8.0, 160.0),
                    "lf-small",
                    &format!(
                        "P(qubit {q} reads {read}) = {}; the rest divided by √{} = {}",
                        tidy(p, 3),
                        tidy(p, 3),
                        tidy(p.sqrt(), 3)
                    ),
                );
            }
            _ => {
                svg.text(
                    (8.0, 90.0),
                    "lf-small lf-muted",
                    "not measured yet: pick a qubit and an outcome, then Measure",
                );
                svg.rect((8.0, 98.0, 380.0, 42.0), 4.0, "lf-soft");
                svg.text(
                    (8.0, 160.0),
                    "lf-small",
                    &format!(
                        "P(qubit {q} reads 1) = sum of |a|² where bit {q} is 1 = {}",
                        tidy(p1, 3)
                    ),
                );
            }
        }
        let (hi, lo) = self.others();
        match (self.rest(), self.rest_entangled()) {
            (Some(r), Some(ent)) => {
                svg.text(
                    (8.0, 184.0),
                    "lf-small",
                    &format!("qubits {hi} and {lo} are left in (ket q{hi} q{lo}):"),
                );
                svg.text((8.0, 202.0), "lf-small lf-mono", &sum_text(&r, 2));
                svg.text(
                    (8.0, 220.0),
                    "lf-small",
                    &format!(
                        "|a₀₀a₁₁ − a₀₁a₁₀| = {}: {}",
                        tidy(det(&r).len(), 3),
                        if ent { "still entangled" } else { "a product" }
                    ),
                );
            }
            _ => {
                svg.text(
                    (8.0, 184.0),
                    "lf-small lf-muted",
                    &format!("qubits {hi} and {lo} are shown here after the measurement"),
                );
            }
        }
        if self.refused {
            svg.text(
                (8.0, 240.0),
                "lf-small lf-warn",
                "That outcome has probability 0 here: it is never read.",
            );
        }
        svg.text(
            (8.0, 260.0),
            "lf-small lf-muted",
            &format!(
                "numbers drawn from the fixed sequence so far: {}",
                self.draws
            ),
        );
        svg.text(
            (8.0, 280.0),
            "lf-small lf-muted",
            &format!(
                "P(1) for qubits 0, 1, 2: {}, {}, {}",
                tidy(prob_one(&before, 0), 3),
                tidy(prob_one(&before, 1), 3),
                tidy(prob_one(&before, 2), 3)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("state", "State", &STATE_NAMES, self.which),
            pick("qubit", "Measure qubit", &["0", "1", "2"], self.qubit),
            pick(
                "outcome",
                "Outcome",
                &["Read 0", "Read 1", "Draw"],
                self.outcome,
            ),
            button(
                "measure",
                if self.measured.is_some() {
                    "Undo"
                } else {
                    "Measure"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(s) = action.picked("state") {
            self.which = s.min(STATES.len() - 1);
            self.measured = None;
            self.refused = false;
        } else if let Some(q) = action.picked("qubit") {
            self.qubit = q.min(2);
            self.measured = None;
            self.refused = false;
        } else if let Some(o) = action.picked("outcome") {
            self.outcome = o.min(2);
            self.measured = None;
            self.refused = false;
        } else if action.pressed() == Some("measure") {
            if self.measured.is_some() {
                self.measured = None;
            } else {
                self.measure();
            }
        }
    }

    fn readout(&self) -> String {
        let q = self.qubit;
        let name = STATE_NAMES[self.which];
        match (
            self.measured,
            self.after(),
            self.rest(),
            self.rest_entangled(),
        ) {
            (Some((read, p)), Some(after), Some(r), Some(ent)) => {
                let (hi, lo) = self.others();
                format!(
                    "In the {name} state, qubit {q} read {read} with probability {}; the state is now {}, and qubits {hi} and {lo} are left in {}, {}.",
                    tidy(p, 3),
                    sum_text(&after, 3),
                    sum_text(&r, 2),
                    if ent { "still entangled" } else { "a product" }
                )
            }
            _ => {
                let refused = if self.refused {
                    " The outcome picked has probability 0 and cannot be read."
                } else {
                    ""
                };
                format!(
                    "The {name} state, {}, is not measured yet; qubit {q} would read 1 with probability {}.{refused}",
                    sum_text(&self.before(), 3),
                    tidy(prob_one(&self.before(), q), 3)
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "measured" => yes(want, self.measured.is_some()),
            "state" => STATES[self.which] == want,
            "qubit" => is(want, self.qubit as f64),
            "read" => self.measured.is_some_and(|(r, _)| is(want, f64::from(r))),
            "rest" => match self.rest_entangled() {
                Some(true) => want == "entangled",
                Some(false) => want == "product",
                None => false,
            },
            _ => false,
        })
    }
}

// The Bell circuit, and shots at two angles.

/// The seed of the Bell figure's shots.
const BELL_SEED: u64 = 0xBE11_5EED;

/// The state after the first `steps` columns: H on qubit 0, CNOT from 0
/// to 1, then Ry(α) on qubit 0 and Ry(β) on qubit 1.
fn bell_state(steps: usize, alpha: f64, beta: f64) -> Vec<C> {
    let mut s = ground(2);
    if steps >= 1 {
        apply(&mut s, 0, One::H.matrix());
    }
    if steps >= 2 {
        cnot(&mut s, 0, 1);
    }
    if steps >= 3 {
        apply(&mut s, 0, ry(alpha));
        apply(&mut s, 1, ry(beta));
    }
    s
}

/// P(agree) of a state of two qubits: |a₀₀|² + |a₁₁|².
fn agreement(s: &[C]) -> f64 {
    s[0].norm_sqr() + s[3].norm_sqr()
}

/// An angle slider's value, kept to 0 to 345 in steps of 15.
fn angle(value: f64) -> f64 {
    if value.is_finite() {
        ((value / 15.0).round() * 15.0).rem_euclid(360.0)
    } else {
        0.0
    }
}

/// The Bell circuit, built gate by gate, read at two angles.
#[derive(Clone, Debug)]
pub struct Bell {
    steps: usize,
    alpha: f64,
    beta: f64,
}

impl Bell {
    /// `steps` (0 to 3 columns built), `alpha` and `beta` in degrees.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            steps: usize::try_from(spec.whole("steps", 0)).unwrap_or(0).min(3),
            alpha: angle(spec.number("alpha", 0.0)),
            beta: angle(spec.number("beta", 0.0)),
        }
    }

    fn state(&self) -> Vec<C> {
        bell_state(self.steps, self.alpha, self.beta)
    }

    fn counts(&self) -> Vec<u64> {
        counts(&self.state(), BELL_SEED, SHOTS)
    }

    fn agreed(&self) -> u64 {
        let c = self.counts();
        c[0] + c[3]
    }

    fn predicted(&self) -> f64 {
        agreement(&self.state())
    }

    fn built(&self) -> bool {
        self.steps == 3
    }
}

impl Figure for Bell {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (y0, y1) = (24.0, 58.0);
        svg.text((8.0, y0 + 4.0), "lf-small lf-mono", "q0");
        svg.text((8.0, y1 + 4.0), "lf-small lf-mono", "q1");
        svg.line((32.0, y0), (380.0, y0), "lf-line");
        svg.line((32.0, y1), (380.0, y1), "lf-line");
        let class = |col: usize| {
            if self.steps >= col {
                "lf-box lf-c1"
            } else {
                "lf-box lf-dash"
            }
        };
        let text = |col: usize| {
            if self.steps >= col {
                "lf-mid lf-small"
            } else {
                "lf-mid lf-small lf-muted"
            }
        };
        // Column 1: H.
        svg.rect((62.0, y0 - 12.0, 28.0, 24.0), 3.0, class(1));
        svg.text((76.0, y0 + 4.0), text(1), "H");
        // Column 2: CNOT.
        let line = if self.steps >= 2 {
            "lf-line"
        } else {
            "lf-line lf-dash"
        };
        svg.line((140.0, y0), (140.0, y1 + 9.0), line);
        svg.circle(
            (140.0, y0),
            4.0,
            if self.steps >= 2 { "lf-on" } else { "lf-dot" },
        );
        svg.circle((140.0, y1), 9.0, &format!("{line} lf-none"));
        svg.line((131.0, y1), (149.0, y1), line);
        // Column 3: the rotations.
        for (y, a) in [(y0, self.alpha), (y1, self.beta)] {
            svg.rect((186.0, y - 12.0, 70.0, 24.0), 3.0, class(3));
            svg.text((221.0, y + 4.0), text(3), &format!("Ry({}°)", tidy(a, 0)));
        }
        // The readings.
        for y in [y0, y1] {
            svg.rect((300.0, y - 12.0, 50.0, 24.0), 3.0, "lf-box");
            svg.text((325.0, y + 4.0), "lf-mid lf-small", "read");
        }
        let names = ["H", "CNOT", "rotations"];
        let after = if self.steps == 0 {
            "no column built: the state is |00⟩".to_owned()
        } else {
            format!(
                "amplitudes after column {} ({})",
                self.steps,
                names[self.steps - 1]
            )
        };
        svg.text((8.0, 92.0), "lf-small lf-muted", &after);
        let state = self.state();
        for (k, a) in state.iter().enumerate() {
            let x = 8.0 + 97.0 * k as f64;
            svg.rect((x, 98.0, 90.0, 40.0), 4.0, "lf-box");
            svg.text((x + 45.0, 113.0), "lf-mid lf-small lf-mono", &ket(k, 2));
            svg.text((x + 45.0, 130.0), "lf-mid lf-small", &amp_text(*a));
        }
        let c = self.counts();
        svg.text(
            (8.0, 158.0),
            "lf-small lf-muted",
            &format!("{} shots, counted by outcome", grouped(u128::from(SHOTS))),
        );
        for (k, n) in c.iter().enumerate() {
            let y = 166.0 + 20.0 * k as f64;
            let agree = k == 0 || k == 3;
            svg.text(
                (8.0, y + 11.0),
                "lf-small lf-mono",
                &format!("{} {}", ket(k, 2), if agree { "agree" } else { "differ" }),
            );
            svg.text((150.0, y + 11.0), "lf-small lf-end", &n.to_string());
            svg.rect((158.0, y + 2.0, 230.0, 10.0), 2.0, "lf-soft");
            let w = 230.0 * *n as f64 / SHOTS as f64;
            if w > 0.0 {
                svg.rect(
                    (158.0, y + 2.0, w, 10.0),
                    2.0,
                    if agree { "lf-on" } else { "lf-fill-accent" },
                );
            }
        }
        let rate = self.agreed() as f64 / SHOTS as f64;
        svg.text(
            (8.0, 264.0),
            "lf-small",
            &format!(
                "agreement in the shots: {} of {} = {}",
                self.agreed(),
                grouped(u128::from(SHOTS)),
                tidy(rate, 3)
            ),
        );
        let predicted = if self.built() {
            format!(
                "from the state: {}; cos²((α − β)/2) = {}",
                tidy(self.predicted(), 3),
                tidy(
                    ((self.alpha - self.beta) / 2.0).to_radians().cos().powi(2),
                    3
                )
            )
        } else {
            format!("from the state: {}", tidy(self.predicted(), 3))
        };
        svg.text((8.0, 284.0), "lf-small", &predicted);
        svg.text(
            (8.0, 304.0),
            "lf-small",
            &format!(
                "alone, qubit 0 read 1 in {} shots, qubit 1 in {}",
                c[1] + c[3],
                c[2] + c[3]
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("next", "Next gate", self.steps < 3),
            button("reset", "Reset", self.steps > 0),
            slider(
                "alpha",
                "α, qubit 0",
                (0.0, 345.0, 15.0),
                self.alpha,
                format!("{}°", tidy(self.alpha, 0)),
            ),
            slider(
                "beta",
                "β, qubit 1",
                (0.0, 345.0, 15.0),
                self.beta,
                format!("{}°", tidy(self.beta, 0)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("alpha") {
            self.alpha = angle(v);
        } else if let Some(v) = action.set("beta") {
            self.beta = angle(v);
        } else {
            match action.pressed() {
                Some("next") => self.steps = (self.steps + 1).min(3),
                Some("reset") => self.steps = 0,
                _ => {}
            }
        }
    }

    fn readout(&self) -> String {
        let built = if self.built() {
            format!(
                "The whole circuit is built, with α = {}° and β = {}°",
                tidy(self.alpha, 0),
                tidy(self.beta, 0)
            )
        } else {
            format!("{} of the circuit's 3 columns are built", self.steps)
        };
        let c = self.counts();
        format!(
            "{built}: the state is {}, and of {} shots {} read 00, {} read 01, {} read 10 and {} read 11, so the two agree in {} against {} predicted.",
            sum_text(&self.state(), 2),
            grouped(u128::from(SHOTS)),
            c[0],
            c[1],
            c[2],
            c[3],
            tidy(self.agreed() as f64 / SHOTS as f64, 3),
            tidy(self.predicted(), 3)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let rate = self.agreed() as f64 / SHOTS as f64;
        all_wanted(goal, |key, want| match key {
            "built" => yes(want, self.built()),
            "agree_max" => at_most(want, rate),
            "agree_min" => at_least(want, rate),
            "predicted_min" => at_least(want, self.predicted()),
            "predicted_max" => at_most(want, self.predicted()),
            _ => false,
        })
    }
}

// CHSH from four settings.

/// The seed of the CHSH figure's shots; each setting adds its own offset.
const CHSH_SEED: u64 = 0xC45B_5EED;

/// The correlation E = P(agree) − P(disagree) of |Φ⁺⟩ read after Ry(`a`)
/// on qubit 0 and Ry(`b`) on qubit 1, from the state.
fn correlation(a: f64, b: f64) -> f64 {
    let s = bell_state(3, a, b);
    2.0 * agreement(&s) - 1.0
}

/// The same from `SHOTS` shots of the fixed sequence `seed`.
fn sampled_correlation(a: f64, b: f64, seed: u64) -> f64 {
    let c = counts(&bell_state(3, a, b), seed, SHOTS);
    (c[0] + c[3]) as f64 / SHOTS as f64 * 2.0 - 1.0
}

/// S = E(a, b) + E(a, b′) + E(a′, b) − E(a′, b′) from four correlations.
fn chsh(e: [f64; 4]) -> f64 {
    e[0] + e[1] + e[2] - e[3]
}

/// S of each of the 16 pre-agreed strategies: A, A′, B, B′ each ±1.
fn strategies() -> Vec<f64> {
    (0..16_u32)
        .map(|k| {
            let v = |bit: u32| if k & (1 << bit) != 0 { -1.0 } else { 1.0 };
            let (a, a2, b, b2) = (v(0), v(1), v(2), v(3));
            chsh([a * b, a * b2, a2 * b, a2 * b2])
        })
        .collect()
}

/// Four settings, the correlations and S, against pre-agreed answers.
#[derive(Clone, Debug)]
pub struct Chsh {
    /// a, a′, b, b′ in degrees.
    angles: [f64; 4],
}

const CHSH_SLIDERS: [(&str, &str); 4] = [
    ("a", "Alice a"),
    ("a2", "Alice a′"),
    ("b", "Bob b"),
    ("b2", "Bob b′"),
];

impl Chsh {
    /// `a`, `a2`, `b`, `b2` in degrees; all 0 by default.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut angles = [0.0; 4];
        for (k, (id, _)) in CHSH_SLIDERS.iter().enumerate() {
            angles[k] = angle(spec.number(id, 0.0));
        }
        Self { angles }
    }

    /// The four pairs of settings, in the order of S.
    fn pairs(&self) -> [(f64, f64); 4] {
        let [a, a2, b, b2] = self.angles;
        [(a, b), (a, b2), (a2, b), (a2, b2)]
    }

    fn e_state(&self) -> [f64; 4] {
        self.pairs().map(|(x, y)| correlation(x, y))
    }

    fn e_shots(&self) -> [f64; 4] {
        let p = self.pairs();
        std::array::from_fn(|k| {
            sampled_correlation(p[k].0, p[k].1, CHSH_SEED + 1_000_003 * k as u64)
        })
    }

    fn s(&self) -> f64 {
        chsh(self.e_state())
    }

    fn s_shots(&self) -> f64 {
        chsh(self.e_shots())
    }

    fn best_agreed() -> f64 {
        strategies().into_iter().map(f64::abs).fold(0.0, f64::max)
    }
}

impl Figure for Chsh {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The four directions, angle from the top, clockwise.
        let (cx, cy, r) = (78.0, 96.0, 52.0);
        svg.text((8.0, 14.0), "lf-small lf-muted", "directions, 0° up");
        svg.circle((cx, cy), r, "lf-line lf-none");
        let labels = ["a", "a′", "b", "b′"];
        for (k, deg) in self.angles.iter().enumerate() {
            let t = deg.to_radians();
            // Equal directions are drawn a little longer or shorter.
            let len = r - 4.0 + 6.0 * (k % 2) as f64 - 10.0 * (k / 2) as f64;
            let (px, py) = (cx + len * t.sin(), cy - len * t.cos());
            let class = if k < 2 {
                "lf-accent-line"
            } else {
                "lf-line lf-dash"
            };
            svg.arrow((cx, cy), (px, py), class);
            // Labels of equal directions are spread along the circle,
            // 14 apart, so that none sits on another.
            let same: Vec<usize> = (0..4)
                .filter(|&j| (self.angles[j] - deg).abs() < 1e-9)
                .collect();
            let place = same.iter().position(|&j| j == k).unwrap_or(0) as f64;
            let along = 14.0 * (place - (same.len() as f64 - 1.0) / 2.0);
            let (lx, ly) = (
                cx + (r + 14.0) * t.sin() + along * t.cos(),
                cy - (r + 14.0) * t.cos() + along * t.sin() + 4.0,
            );
            svg.text((lx, ly), "lf-mid lf-small", labels[k]);
        }
        svg.text((8.0, 180.0), "lf-small lf-muted", "Alice solid, Bob dashed");

        // The table of correlations.
        let x0 = 168.0;
        svg.text((x0, 18.0), "lf-small lf-muted", "pair");
        svg.text((300.0, 18.0), "lf-small lf-muted lf-end", "E state");
        svg.text((390.0, 18.0), "lf-small lf-muted lf-end", "E shots");
        let names = ["+ E(a, b)", "+ E(a, b′)", "+ E(a′, b)", "− E(a′, b′)"];
        let (es, eh) = (self.e_state(), self.e_shots());
        for k in 0..4 {
            let y = 40.0 + 22.0 * k as f64;
            svg.text((x0, y), "lf-small lf-mono", names[k]);
            svg.text((300.0, y), "lf-small lf-end", &tidy(es[k], 3));
            svg.text((390.0, y), "lf-small lf-end", &tidy(eh[k], 3));
        }
        svg.line((x0, 128.0), (392.0, 128.0), "lf-rule");
        svg.text((x0, 146.0), "lf-small lf-bold", "S");
        svg.text(
            (300.0, 146.0),
            "lf-small lf-bold lf-end",
            &tidy(self.s(), 3),
        );
        svg.text(
            (390.0, 146.0),
            "lf-small lf-bold lf-end",
            &tidy(self.s_shots(), 3),
        );

        // S on a scale from −3 to 3 would waste half; 0 to 3 with |S|.
        let (left, right, y) = (20.0, 380.0, 222.0);
        let at = |s: f64| left + (right - left) * (s.abs().min(3.0) / 3.0);
        svg.text(
            (8.0, 200.0),
            "lf-small lf-muted",
            "|S| on a scale from 0 to 3",
        );
        svg.line((left, y), (right, y), "lf-line");
        for (v, label) in [(0.0, "0"), (1.0, "1"), (2.0, "2"), (3.0, "3")] {
            svg.line((at(v), y - 4.0), (at(v), y + 4.0), "lf-line");
            svg.text((at(v), y + 18.0), "lf-mid lf-small", label);
        }
        svg.rect((at(2.0), y - 8.0, at(3.0) - at(2.0), 16.0), 0.0, "lf-soft");
        // Ends under the end of the band, inside the figure.
        svg.text(
            (at(3.0) + 8.0, y + 32.0),
            "lf-small lf-muted lf-end",
            "beyond any pre-agreed answers",
        );
        svg.circle((at(self.s()), y), 6.0, "lf-on");
        svg.circle((at(self.s_shots()), y), 4.0, "lf-dot");
        svg.text(
            (8.0, 276.0),
            "lf-small",
            &format!(
                "best |S| of the 16 pre-agreed strategies: {} (each gives +2 or −2)",
                tidy(Self::best_agreed(), 3)
            ),
        );
        svg.text(
            (8.0, 294.0),
            "lf-small lf-muted",
            "large dot: S from the state; small dot: from the shots",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        CHSH_SLIDERS
            .iter()
            .enumerate()
            .map(|(k, (id, label))| {
                slider(
                    id,
                    label,
                    (0.0, 345.0, 15.0),
                    self.angles[k],
                    format!("{}°", tidy(self.angles[k], 0)),
                )
            })
            .collect()
    }

    fn act(&mut self, action: &Action) {
        for (k, (id, _)) in CHSH_SLIDERS.iter().enumerate() {
            if let Some(v) = action.set(id) {
                self.angles[k] = angle(v);
            }
        }
    }

    fn readout(&self) -> String {
        let [a, a2, b, b2] = self.angles.map(|d| tidy(d, 0));
        let e = self.e_state();
        format!(
            "With a = {a}°, a′ = {a2}°, b = {b}° and b′ = {b2}°, the correlations from the state are {}, {}, {} and {}, so S = {} (from {} shots a setting, {}), against at most 2 for any pre-agreed answers.",
            tidy(e[0], 3),
            tidy(e[1], 3),
            tidy(e[2], 3),
            tidy(e[3], 3),
            tidy(self.s(), 3),
            grouped(u128::from(SHOTS)),
            tidy(self.s_shots(), 3)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "s_min" => at_least(want, self.s()),
            "s_below" => want.parse::<f64>().is_ok_and(|w| self.s() < w - 1e-9),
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

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    fn same(a: &[C], b: &[C]) -> bool {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(x, y)| (x.re - y.re).abs() < 1e-12 && (x.im - y.im).abs() < 1e-12)
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("quantum.entanglement.{key}");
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
                }
            }
            all.push('\n');
        }
        all
    }

    /// A one-qubit state of a few kinds, to build products from.
    fn qubits() -> Vec<[C; 2]> {
        let r = FRAC_1_SQRT_2;
        vec![
            [ONE, ZERO],
            [C::new(0.6, 0.0), C::new(0.8, 0.0)],
            [C::new(r, 0.0), C::new(0.0, r)],
            [C::new(0.28, 0.0), C::turn(130.0) * 0.96],
            [ZERO, C::turn(40.0)],
        ]
    }

    fn product(u: [C; 2], v: [C; 2]) -> Vec<C> {
        vec![u[0] * v[0], u[0] * v[1], u[1] * v[0], u[1] * v[1]]
    }

    #[test]
    fn products_pass_the_test_and_factor_back() {
        for u in qubits() {
            for v in qubits() {
                let s = product(u, v);
                assert!(det(&s).len() < 1e-12);
                let (fu, fv) = factors(&s).expect("a product factors");
                assert!(same(&product(fu, fv), &s));
            }
        }
        let r = FRAC_1_SQRT_2;
        let phi = real(&[r, 0.0, 0.0, r]);
        assert!(factors(&phi).is_none());
        assert!(close(det(&phi).re, 0.5));
        // |d| ≤ ½ for many states, built from gates.
        let mut s = ground(2);
        let mut most: f64 = 0.0;
        for k in 0..400_usize {
            match k % 7 {
                0 => apply(&mut s, k % 2, One::H.matrix()),
                1 => apply(&mut s, (k / 3) % 2, One::T.matrix()),
                2 => cnot(&mut s, k % 2, 1 - k % 2),
                3 => apply(&mut s, 0, ry(15.0 * k as f64)),
                4 => apply(&mut s, 1, One::S.matrix()),
                5 => cnot(&mut s, 0, 1),
                _ => apply(&mut s, 1, ry(7.0 * k as f64)),
            }
            most = most.max(det(&s).len());
        }
        assert!(most <= 0.5 + 1e-12);
    }

    #[test]
    fn one_qubit_gates_keep_d() {
        let mut s = bell_state(2, 0.0, 0.0);
        apply(&mut s, 0, One::H.matrix());
        apply(&mut s, 1, ry(30.0));
        cnot(&mut s, 1, 0);
        let d = det(&s).len();
        assert!(d > 1e-3 && d < 0.5 - 1e-3, "{d}");
        for g in [One::H, One::X, One::Z, One::S, One::T] {
            for q in 0..2 {
                let mut t = s.clone();
                apply(&mut t, q, g.matrix());
                apply(&mut t, q, ry(75.0));
                assert!((det(&t).len() - d).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn the_bell_state_is_built_as_the_table_says() {
        let r = FRAC_1_SQRT_2;
        assert!(same(&bell_state(0, 0.0, 0.0), &real(&[1.0, 0.0, 0.0, 0.0])));
        assert!(same(&bell_state(1, 0.0, 0.0), &real(&[r, r, 0.0, 0.0])));
        assert!(same(&bell_state(2, 0.0, 0.0), &real(&[r, 0.0, 0.0, r])));
        assert_eq!(tidy(r, 3), "0.707");
        let phi = bell_state(2, 0.0, 0.0);
        assert!(close((phi[0] * phi[3]).re, 0.5) && close((phi[1] * phi[2]).re, 0.0));
        assert!(close(prob_one(&phi, 0), 0.5) && close(prob_one(&phi, 1), 0.5));
        // Ry(180°) on qubit 0 gives (|01⟩ − |10⟩)/√2, |Ψ⁻⟩.
        let flipped = bell_state(3, 180.0, 0.0);
        assert!((flipped[1].re - r).abs() < 1e-12 && (flipped[2].re + r).abs() < 1e-12);
        assert!(flipped[0].len() < 1e-12 && flipped[3].len() < 1e-12);
    }

    #[test]
    fn agreement_is_cos_squared_of_half_the_difference() {
        for a in (0..24).map(|k| 15.0 * f64::from(k)) {
            for b in (0..24).map(|k| 15.0 * f64::from(k)) {
                let s = bell_state(3, a, b);
                let want = ((a - b) / 2.0).to_radians().cos().powi(2);
                assert!((agreement(&s) - want).abs() < 1e-12);
                // No signalling: each side alone is ½.
                assert!((prob_one(&s, 0) - 0.5).abs() < 1e-12);
                assert!((prob_one(&s, 1) - 0.5).abs() < 1e-12);
                assert!((correlation(a, b) - (a - b).to_radians().cos()).abs() < 1e-12);
            }
        }
        assert_eq!(tidy(agreement(&bell_state(3, 45.0, 0.0)), 3), "0.854");
        assert_eq!(tidy(agreement(&bell_state(3, 30.0, 0.0)), 3), "0.933");
        assert!(close(agreement(&bell_state(3, 30.0, 90.0)), 0.75));
        assert!(close(prob_one(&bell_state(3, 30.0, 0.0), 0), 0.5));
        assert!(close(prob_one(&bell_state(3, 30.0, 90.0), 0), 0.5));
    }

    #[test]
    fn measuring_one_qubit_collapses_and_renormalises() {
        let given = real(&GIVEN);
        let total: f64 = given.iter().map(|a| a.norm_sqr()).sum();
        assert!(close(total, 1.0));
        assert!(close(prob_one(&given, 2), 0.54));
        assert!(close(prob_one(&given, 1), 0.46));
        assert!(close(prob_one(&given, 0), 0.39));
        let (after, p) = collapse(&given, 2, 1).expect("can read 1");
        assert!(close(p, 0.54));
        assert_eq!(tidy(0.54_f64.sqrt(), 3), "0.735");
        let shown: Vec<String> = after[4..].iter().map(|a| tidy(a.re, 3)).collect();
        assert_eq!(shown, ["0.544", "−0.408", "0.272", "0.68"]);
        assert!(after[..4].iter().all(|a| a.len() == 0.0));
        let left = rest(&after, 2, 1);
        assert_eq!(format!("{:.3}", left[0].re * left[3].re), "0.370");
        assert_eq!(format!("{:.3}", left[1].re * left[2].re), "-0.111");
        assert!(det(&left).len() > 1e-3);
        // after: qubit 1 reads 1.
        let (after, _) = collapse(&given, 1, 1).expect("can read 1");
        assert_eq!(tidy(after[7].re, 3), "0.737");
        assert_eq!(tidy(0.46_f64.sqrt(), 3), "0.678");
        let others: Vec<String> = [2, 3, 6].iter().map(|i| tidy(after[*i].re, 3)).collect();
        assert_eq!(others, ["0.59", "0.147", "0.295"]);
        assert_eq!(tidy(0.5 / 0.46, 3), "1.087");
        // The lesson's measure agrees with collapse, for many draws.
        for k in 0..200 {
            let u = uniform(DRAW_SEED, k);
            for q in 0..3 {
                let mut s = given.clone();
                let read = measure(&mut s, q, u);
                let (want, _) = collapse(&given, q, read).expect("it was read");
                assert!(same(&s, &want));
                assert_eq!(read == 1, u >= 1.0 - prob_one(&given, q) - 1e-15);
            }
        }
        // |Φ⁺⟩: reading 0 on qubit 0 leaves |00⟩.
        let mut phi = bell_state(2, 0.0, 0.0);
        assert_eq!(measure(&mut phi, 0, 0.1), 0);
        assert!(same(&phi, &real(&[1.0, 0.0, 0.0, 0.0])));
    }

    #[test]
    fn w_and_ghz_leave_what_the_lesson_says() {
        let ghz = three(0);
        let w = three(1);
        for q in 0..3 {
            for read in 0..2 {
                let (after, _) = collapse(&ghz, q, read).expect("both readable");
                assert!(det(&rest(&after, q, read)).len() < 1e-12);
            }
            let (after, p) = collapse(&w, q, 0).expect("readable");
            assert!(close(p, 2.0 / 3.0));
            assert!(close(det(&rest(&after, q, 0)).len(), 0.5));
            let (after, p) = collapse(&w, q, 1).expect("readable");
            assert!(close(p, 1.0 / 3.0));
            assert!(det(&rest(&after, q, 1)).len() < 1e-12);
        }
        let (after, _) = collapse(&w, 0, 0).expect("readable");
        let r = FRAC_1_SQRT_2;
        assert!(same(&after, &real(&[0.0, 0.0, r, 0.0, r, 0.0, 0.0, 0.0])));
        // The product option is qubit 0 in (0.6, 0.8), qubit 1 in |+⟩.
        let p = three(2);
        assert!(close(prob_one(&p, 0), 0.64) && close(prob_one(&p, 1), 0.5));
        assert!(collapse(&p, 2, 1).is_none());
    }

    #[test]
    fn sampling_walks_the_running_sums() {
        let s = bell_state(3, 45.0, 0.0);
        let c = counts(&s, BELL_SEED, SHOTS);
        assert_eq!(c.iter().sum::<u64>(), SHOTS);
        let rate = (c[0] + c[3]) as f64 / SHOTS as f64;
        // Within four standard errors of 0.854.
        let se = (0.854 * 0.146 / SHOTS as f64).sqrt();
        assert!((rate - 0.854).abs() < 4.0 * se, "{rate}");
        assert_eq!(sample(&real(&[0.0, 1.0]), 0.999), 1);
        assert_eq!(sample(&real(&[0.6, 0.8]), 0.35), 0);
        assert_eq!(sample(&real(&[0.6, 0.8]), 0.37), 1);
    }

    #[test]
    fn chsh_beats_every_pre_agreed_strategy() {
        let all = strategies();
        assert_eq!(all.len(), 16);
        assert!(all.iter().all(|s| close(s.abs(), 2.0)));
        assert_eq!(all.iter().filter(|s| **s > 0.0).count(), 8);
        let best = chsh([
            correlation(0.0, 45.0),
            correlation(0.0, 315.0),
            correlation(90.0, 45.0),
            correlation(90.0, 315.0),
        ]);
        assert!((best - 2.0 * 2.0_f64.sqrt()).abs() < 1e-12);
        assert_eq!(tidy(best, 2), "2.83");
        assert!((correlation(90.0, 315.0) - 225.0_f64.to_radians().cos()).abs() < 1e-12);
        // Nothing on the 15° grid beats 2√2, for this state.
        let grid: Vec<f64> = (0..24).map(|k| 15.0 * f64::from(k)).collect();
        let mut most: f64 = 0.0;
        for a in &grid {
            for a2 in &grid {
                for b in &grid {
                    for b2 in &grid {
                        let e = [
                            (a - b).to_radians().cos(),
                            (a - b2).to_radians().cos(),
                            (a2 - b).to_radians().cos(),
                            (a2 - b2).to_radians().cos(),
                        ];
                        most = most.max(chsh(e).abs());
                    }
                }
            }
        }
        assert!(most <= 2.0 * 2.0_f64.sqrt() + 1e-12);
    }

    #[test]
    fn the_factor_figure_reaches_its_goals() {
        let mut f = Factor::new(&fig("ent-factor"));
        assert!(f.product() && !f.reached("max=1&phi_plus=0"));
        // H q0, CNOT 0→1, X q0: |Ψ⁺⟩.
        f.act(&press("apply"));
        f.act(&choose("gate", 5));
        f.act(&press("apply"));
        assert!(f.reached("max=1&phi_plus=1"));
        assert!(f.draw().contains("maximally entangled"));
        f.act(&choose("gate", 1));
        f.act(&press("apply"));
        assert!(f.reached("max=1&phi_plus=0"));
        assert!(f.readout().contains("0.707|01⟩ + 0.707|10⟩"));
        // A product with four non-zero amplitudes: H on both.
        f.act(&press("reset"));
        assert!(!f.reached("product=1&nonzero=4"));
        f.act(&choose("gate", 0));
        f.act(&press("apply"));
        f.act(&choose("qubit", 1));
        f.act(&press("apply"));
        assert!(f.reached("product=1&nonzero=4"));
        assert!(f.draw().contains("qubit 1: (0.707, 0.707), |+⟩"));
        // S on qubit 0 of |Φ⁺⟩ is also an answer to maxent.
        let mut g = Factor::new(&fig("ent-factor"));
        g.act(&press("apply"));
        g.act(&choose("gate", 5));
        g.act(&press("apply"));
        g.act(&choose("gate", 3));
        g.act(&press("apply"));
        assert!(g.reached("max=1&phi_plus=0"));
        // CNOT first does nothing.
        let mut h = Factor::new(&fig("ent-factor").set("gate", 5));
        h.act(&press("apply"));
        assert!(same(&h.a, &ground(2)));
    }

    #[test]
    fn the_collapse_figure_reaches_its_goals() {
        let mut f = Collapse::new(&fig("ent-collapse"));
        assert!(!f.reached("measured=1&rest=entangled"));
        f.act(&press("measure"));
        assert!(f.reached("measured=1&rest=product&state=ghz"));
        f.act(&choose("state", 1));
        f.act(&press("measure"));
        assert!(f.reached("measured=1&rest=entangled"));
        assert!(f.readout().contains("0.707|01⟩ + 0.707|10⟩"));
        f.act(&press("measure"));
        assert!(!f.reached("measured=1"));
        // A drawn outcome, and an outcome that cannot be read.
        f.act(&choose("state", 2));
        f.act(&choose("qubit", 2));
        f.act(&choose("outcome", 1));
        f.act(&press("measure"));
        assert!(f.refused && f.measured.is_none());
        assert!(f.draw().contains("probability 0"));
        f.act(&choose("outcome", 2));
        f.act(&press("measure"));
        assert!(f.reached("measured=1&read=0&rest=product"));
        assert_eq!(f.draws, 1);
        // The given state, qubit 2 read as 1, leaves a partly entangled pair.
        let mut g = Collapse::new(
            &fig("ent-collapse")
                .set("state", "given")
                .set("qubit", 2)
                .set("outcome", 1),
        );
        g.act(&press("measure"));
        assert!(g.reached("measured=1&rest=entangled"));
        assert!(g.draw().contains("0.68"));
    }

    #[test]
    fn the_bell_figure_reaches_its_goals() {
        let mut f = Bell::new(&fig("ent-bell"));
        assert!(!f.reached("built=1&agree_max=0"));
        // Before the rotations are built, the angles do nothing.
        f.act(&set("alpha", 180.0));
        assert!(!f.reached("built=1&agree_max=0"));
        assert_eq!(f.agreed(), SHOTS);
        for _ in 0..3 {
            f.act(&press("next"));
        }
        assert!(f.reached("built=1&agree_max=0"));
        let c = f.counts();
        assert_eq!(c[0] + c[3], 0);
        f.act(&set("beta", 180.0));
        assert!(f.reached("built=1&agree_min=1"));
        f.act(&set("beta", 135.0));
        assert!(f.reached("built=1&predicted_min=0.84&predicted_max=0.87"));
        let rate = f.agreed() as f64 / SHOTS as f64;
        assert!((rate - 0.854).abs() < 0.05, "{rate}");
        f.act(&press("reset"));
        assert_eq!(f.steps, 0);
        assert!(close(angle(-15.0), 345.0) && close(angle(360.0), 0.0));
    }

    #[test]
    fn the_chsh_figure_reaches_its_goals() {
        let mut f = Chsh::new(&fig("ent-chsh"));
        assert!(close(f.s(), 2.0));
        assert!(!f.reached("s_min=2.8") && !f.reached("s_below=2"));
        f.act(&set("a2", 90.0));
        f.act(&set("b", 45.0));
        f.act(&set("b2", 315.0));
        assert!(f.reached("s_min=2.8"));
        assert!((f.s_shots() - f.s()).abs() < 0.15, "{}", f.s_shots());
        let mut g = Chsh::new(&fig("ent-chsh"));
        g.act(&set("a", 90.0));
        assert!(close(g.s(), 0.0));
        assert!(g.reached("s_below=2"));
        assert!(close(Chsh::best_agreed(), 2.0));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = entanglement();
        assert_eq!(lesson.id, "quantum.entanglement");
        assert!(
            (22..=25).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|step| match step {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            figures,
            ["ent-factor", "ent-collapse", "ent-bell", "ent-chsh"]
        );
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 5));
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2);
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: computing all this on a classical machine."));
        for q in lesson.questions() {
            assert!(q.id.starts_with("quantum.entanglement."));
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("ent-"));
            }
        }

        // Every goal is reached by the moves its explanation names.
        let (mut f, want) = goal(&lesson, "maxent");
        assert!(!f.reached(&want));
        for a in [
            press("apply"),
            choose("gate", 5),
            press("apply"),
            choose("gate", 1),
            press("apply"),
        ] {
            f.act(&a);
        }
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "leftent");
        assert!(!f.reached(&want));
        for a in [choose("state", 1), press("measure")] {
            f.act(&a);
        }
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "disagree");
        assert!(!f.reached(&want));
        for a in [
            press("next"),
            press("next"),
            press("next"),
            set("alpha", 180.0),
        ] {
            f.act(&a);
        }
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "above");
        assert!(!f.reached(&want));
        for a in [set("a2", 90.0), set("b", 45.0), set("b2", 315.0)] {
            f.act(&a);
        }
        assert!(f.reached(&want));

        // bytes: 30 × 2 × 16, against 16 × 2³⁰.
        assert!(close(asked(&lesson, "bytes").0, 30.0 * 2.0 * 16.0));
        assert_eq!(grouped(16 << 30), "17\u{202f}179\u{202f}869\u{202f}184");
        assert_eq!(((16_u64 << 30) as f64 / 960.0 / 1e6).round(), 18.0);
        // p1 and after.
        let given = real(&GIVEN);
        assert!(close(asked(&lesson, "p1").0, prob_one(&given, 1)));
        let (after, _) = collapse(&given, 1, 1).expect("readable");
        let (value, tol) = asked(&lesson, "after");
        assert!((value - after[7].re).abs() <= tol);
        // agree: α = 30°, β = 90°, and the question's figure shows it.
        assert!(close(
            asked(&lesson, "agree").0,
            agreement(&bell_state(3, 30.0, 90.0))
        ));
        let spec = question(&lesson, "agree").figure.clone().expect("a figure");
        let b = Bell::new(&spec);
        assert!(b.built() && close(b.predicted(), 0.75));
        assert_eq!(tidy((0.75_f64 * 0.25 / 1000.0).sqrt(), 3), "0.014");
        // chsh: a = 0, a′ = 90, b = 30, b′ = 330.
        let s = chsh([
            correlation(0.0, 30.0),
            correlation(0.0, 330.0),
            correlation(90.0, 30.0),
            correlation(90.0, 330.0),
        ]);
        let (value, tol) = asked(&lesson, "chsh");
        assert!((value - s).abs() <= tol, "{s}");
        assert!((correlation(90.0, 330.0) + 0.5).abs() < 1e-12);
        let wrong = correlation(0.0, 30.0)
            + correlation(0.0, 330.0)
            + correlation(90.0, 30.0)
            + correlation(90.0, 330.0);
        assert_eq!(tidy(wrong, 2), "1.73");
        // signal: the statements that hold.
        let Answer::Multi { correct, .. } = &question(&lesson, "signal").answer else {
            panic!("signal is a multi");
        };
        assert_eq!(correct, &[0, 2, 3]);

        let text = words(&lesson);
        assert!(text.contains("cos²(22.5°) = 0.854"));
        assert!(text.contains("cos²(15°) = 0.933"));
        assert!(text.contains("divided by √0.54 = 0.735"));
        assert!(text.contains("S = 4 × 0.707 = 2√2 ≈ 2.83"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = entanglement();
        let mut all = vec![lesson.summary.clone(), lesson.title.clone()];
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => all.push(body.clone()),
                Step::Figure { caption, .. } => all.push(caption.clone()),
                Step::Question(q) => {
                    all.push(q.prompt.clone());
                    all.push(q.explain.clone());
                    all.push(q.hint.clone());
                }
            }
        }
        for text in &all {
            assert!(!text.contains('—'), "an em dash in: {text}");
            assert!(
                !text.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                "a combining mark in: {text}"
            );
            assert_eq!(text.matches("```").count() % 2, 0, "{text}");
        }
        assert!(!lesson.summary.contains('`') && !lesson.title.contains('`'));
        for id in ["ent-factor", "ent-collapse", "ent-bell", "ent-chsh"] {
            let mut f = figure(&fig(id)).expect("the figure exists");
            let (width, height) = f.size();
            assert!(width <= 400 && height <= 340, "{id}");
            assert!(f.controls().len() <= 4, "{id}");
            let check = |f: &dyn Figure| {
                let said = f.readout();
                assert!(said.ends_with('.') && !said.contains('—'), "{said}");
                let drawn = f.draw();
                assert!(
                    !drawn.contains('—') && !drawn.contains("NaN") && !drawn.contains("inf"),
                    "{id}"
                );
                assert!(
                    !drawn.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)),
                    "{id}"
                );
            };
            check(f.as_ref());
            for control in f.controls() {
                match control {
                    Control::Slider {
                        id: s, min, max, ..
                    } => {
                        for value in [min, max] {
                            f.act(&set(s, value));
                            check(f.as_ref());
                        }
                    }
                    Control::Toggle { id: p, .. } | Control::Button { id: p, .. } => {
                        f.act(&press(p));
                        check(f.as_ref());
                    }
                    Control::Pick { id: p, options, .. } => {
                        for k in 0..options.len() {
                            f.act(&choose(p, k));
                            check(f.as_ref());
                            f.act(&press("apply"));
                            f.act(&press("measure"));
                            check(f.as_ref());
                        }
                    }
                }
            }
        }
        assert!(figure(&fig("ent-nothing")).is_none());
    }
}
