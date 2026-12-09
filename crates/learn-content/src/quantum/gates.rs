//! Lesson 2 of the quantum course: gates on a vector of 2ⁿ amplitudes.
//!
//! Its figures: three qubits as eight amplitudes, with the pairs a
//! one-qubit gate mixes; a controlled gate and the pairs it moves; the
//! full 2ⁿ × 2ⁿ matrix of one gate against the vector it acts on; and a
//! circuit of three wires built gate by gate, with its state after every
//! column, its width, depth and gate count.
//!
//! The OpenQASM lines were checked against the OpenQASM 3.1
//! specification (openqasm.com, read on 9 December 2026); the qubit
//! order against Qiskit's guide to bit ordering (written for Qiskit
//! 2.6.2, read the same day). Every amplitude, count and size the lesson
//! states is computed in the tests.

use std::f64::consts::FRAC_1_SQRT_2;
use std::ops::{Add, Mul};

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![gates()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "qg-pairs" => Box::new(Pairs::new(spec)),
        "qg-control" => Box::new(Controlled::new(spec)),
        "qg-matrix" => Box::new(Full::new(spec)),
        "qg-circuit" => Box::new(Circuit::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn gates() -> Lesson {
    Lesson::new("quantum", "gates", "Gates and circuits", 25)
        .summary("Write down the 2ⁿ amplitudes of a state of n qubits, apply one-qubit and controlled gates with the pair loop that is the whole of a simulator, run a circuit backwards, read it in OpenQASM 3, and give its width, depth and the cost of its full matrix.")
        .text(
            r"
One qubit is two amplitudes. Two qubits are not two such pairs, four numbers that belong two to each qubit. They are **four** amplitudes, one for each string of two bits: 00, 01, 10 and 11. Three qubits have eight, and n qubits have 2ⁿ. Reading all n qubits gives one bit string, with the probability that *A qubit, without mysticism* gave: the squared length of that string's amplitude. The 2ⁿ squares add up to 1.

The amplitudes are kept in a vector indexed 0 to 2ⁿ − 1, and the index *is* the bit string, read as a binary number. This course numbers the qubits so that **qubit q is bit q of the index**: qubit 0 is the least significant bit, as in Qiskit. A ket is written like a binary number, qubit 0 on the right, so |110⟩ is index 6, with qubits 1 and 2 set and qubit 0 clear.

```
index   ket     q2 q1 q0
0       |000⟩    0  0  0
1       |001⟩    0  0  1
2       |010⟩    0  1  0
3       |011⟩    0  1  1
4       |100⟩    1  0  0
5       |101⟩    1  0  1
6       |110⟩    1  1  0
7       |111⟩    1  1  1
```

Textbooks, Nielsen and Chuang among them, put the first qubit on the *left*, as the most significant bit. Neither order is wrong, but a state carried from one to the other without care comes out with its qubits reversed: when a result looks mirrored, check this first.
",
        )
        .text(
            r"
When each qubit has a state of its own, the amplitude of a bit string is a product: for every qubit, take its amplitude for the bit it has in that string, and multiply. Such a state is a **product state**.

Take |+⟩ = (1/√2, 1/√2) on qubit 0 and |1⟩ = (0, 1) on qubit 1. In |10⟩, index 2, qubit 1 has bit 1 and qubit 0 has bit 0, so its amplitude is 1 × 1/√2:

```
index  ket    from qubit 1   from qubit 0   amplitude
0      |00⟩   0              1/√2           0
1      |01⟩   0              1/√2           0
2      |10⟩   1              1/√2           1/√2
3      |11⟩   1              1/√2           1/√2
```

The state is (|10⟩ + |11⟩)/√2: qubit 1 reads 1 every time, qubit 0 either value. The squares add up to ½ + ½ = 1, because each qubit's own squares do. Multiplying out every combination like this is what textbooks call the **tensor product**, written ⊗: this state is |1⟩ ⊗ |+⟩, qubit 1 on the left. Not every state of two qubits is a product of two one-qubit states; lesson 3 is about the ones that are not.
",
        )
        .about(
            "product",
            "Three qubits: qubit 0 is in the real state (0.6, 0.8), qubit 1 in |+⟩ and qubit 2 in |0⟩. What is the amplitude of |011⟩, to three decimals?",
            0.566,
            0.0005,
            "",
            "In |011⟩ qubit 0 has bit 1, qubit 1 has bit 1 and qubit 2 has bit 0, because qubit 0 is the rightmost bit. So the amplitude is 0.8 × 1/√2 × 1 = 0.566, and its square, 0.32, is the probability of reading index 3.

Reading the ket left to right as qubits 0, 1, 2 gives qubit 0 the bit 0 and qubit 2 the bit 1, and so 0.6 × 1/√2 × 0 = 0: the amplitude of |110⟩. Every string with qubit 2 set has amplitude 0 here, because qubit 2 is in |0⟩.",
        )
        .hint("Qubit 0 is the rightmost bit of the ket. Take each qubit's amplitude for its own bit and multiply.")
        .text(
            r"
A gate on one qubit is still a 2 × 2 matrix. Applied to qubit q of n, it acts on every **pair** of indices that differ only in bit q: an index i whose bit q is 0, and i + 2^q, the same string with bit q set. Within a pair every other qubit's bit is fixed, so the pair behaves like one qubit, and the matrix is applied to it exactly as in the last lesson. The 2ⁿ amplitudes fall into 2ⁿ⁻¹ pairs, and every amplitude is in exactly one.

```rust
/// Applies the 2 × 2 matrix `m` to qubit `q` of `state`.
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
```

`C` is a complex number with `+` and `*`. These lines are the whole of a statevector simulator: every gate in this lesson is this loop, or the variant of it the next pages give for two qubits, and it is the second milestone of this course's build. For qubit 0 the pairs are neighbours, 0 with 1 and 2 with 3; for qubit 2 of three, each index is paired with the one four above it. Lesson 4 shows what that stride does to a cache.
",
        )
        .number(
            "partner",
            "A state of four qubits has 16 amplitudes. A gate on qubit 2 acts on pairs. Which index is in the same pair as index 13?",
            9.0,
            "",
            "13 is 1101 in binary, so its bit 2 is already set: 13 is the upper index of its pair, and its partner is 13 − 4 = 9, binary 1001. In general the partner is i with bit q flipped, i XOR 2^q, which is `i ^ (1 << q)` in Rust.

Adding 4 to get 17 would be right only if bit 2 of 13 were clear; 17 is not even an index of 16 amplitudes. Counting qubit 2 from the left, as the textbook order does, flips the third digit of 1101 and gives 1111, which is 15.",
        )
        .hint("Write 13 in binary and look at bit 2, counting from 0 on the right.")
        .figure(
            fig("qg-pairs"),
            "Three qubits as their eight amplitudes, each cell with its length, its angle and a bar of its probability. Pick a gate and a qubit: the pairs it mixes are joined below the cells, and the cell shows that qubit's bit. Apply it and the changed cells are outlined.",
        )
        .goal(
            "uniform",
            "Starting from |000⟩, make all eight amplitudes equal and positive, so that every string reads with probability 1/8.",
            fig("qg-pairs"),
            "state=uniform",
            "H on each of the three qubits, in any order: three gates, each touching all 4 of its pairs. The first H, on qubit 0, gives (|000⟩ + |001⟩)/√2, the second spreads that over 4 strings and the third over 8, each amplitude 1/√8 ≈ 0.354. The result is the product state |+⟩ ⊗ |+⟩ ⊗ |+⟩: every factor is 1/√2, so every product is (1/√2)³.

H twice on the same qubit undoes itself, as the paths of the last lesson showed, so 'press H often' does not get there. Three gates make a state with 8 non-zero amplitudes; n gates make one with 2ⁿ. That is cheap to *make*, and it is not a speed-up in itself: reading it gives one random string of n bits.",
        )
        .hint("Each H on a new qubit doubles the number of non-zero amplitudes.")
        .text(
            r"
A **controlled** gate acts on a target qubit only where a control qubit is 1. CNOT, the controlled X, flips the target where the control is 1: on bit strings it is the XOR of *How bits move*, target ← target ⊕ control. In the loop it is one more test, so that only the pairs whose control bit is 1 are touched:

```rust
if i & step == 0 && i & (1 << c) != 0 {
```

Of the 4 pairs of a gate on three qubits, the control bit is 1 in exactly 2. For CNOT with control 0 and target 1 they are (1, 3) and (5, 7): |001⟩ with |011⟩, |101⟩ with |111⟩.

**CZ**, the controlled Z, multiplies the amplitude by −1 where both its qubits are 1 and changes nothing else. 'Both bits are 1' reads the same whichever you call the control, so CZ is **symmetric**, and drawings show it as two dots. CNOT is not: with control and target swapped it moves other pairs. **SWAP** exchanges two qubits, and three CNOTs make one: control a, then control b, then control a again. It is the old trick of swapping two integers with three XORs.
",
        )
        .figure(
            fig("qg-control").set("want", "4-6,5-7"),
            "Eight amplitudes and a controlled gate. Pick the control and the target: for CNOT the pairs it moves are joined by solid lines, the pairs it leaves alone by dashed ones. For CZ the cells it multiplies by −1 are marked; swap control and target and watch the marks.",
        )
        .goal(
            "match",
            "Make the CNOT move exactly the pairs (4, 6) and (5, 7), and no others.",
            fig("qg-control").set("want", "4-6,5-7"),
            "gate=cnot&pairs=4-6,5-7",
            "Control 2, target 1. The indices 4 to 7 are those with bit 2 set, so qubit 2 is the control; within them, 4 and 6 differ in bit 1, as do 5 and 7, so qubit 1 is the target.

Control 1 and target 2 moves (2, 6) and (3, 7) instead: the same two qubits, other pairs. That difference is why CNOT's two qubits must be named in order, `cx q[2], q[1]`, while CZ's need not be.",
        )
        .hint("Which bit is 1 in all of 4, 5, 6 and 7? Which bit tells 4 from 6?")
        .number(
            "ctrlpairs",
            "A CNOT acts on a state of 30 qubits. How many pairs of amplitudes does it change?",
            268_435_456.0,
            "pairs",
            "The target qubit splits the 2³⁰ amplitudes into 2²⁹ pairs, and the control bit is 1 in half of them: 2²⁸ = 268 435 456. They hold 2²⁹ amplitudes, 8 GiB of the 16 GiB vector, and a loop that skips the other half need never touch those.

Answering 2²⁹ = 536 870 912 counts the pairs of a one-qubit gate. Each pair is still swapped as a whole: CNOT moves amplitudes in pairs, never one alone.",
        )
        .hint("First the pairs of a one-qubit gate on 30 qubits, then the share of them whose control bit is 1.")
        .text(
            r"
Every gate keeps lengths: the squares of the amplitudes add up to 1 before it and after it, whatever the state. A matrix that does this is **unitary**. In the pair loop it means that each pair keeps its own sum of squares, so the whole vector does.

A unitary matrix U has an inverse, its **conjugate transpose** U†: rows and columns swapped, and every entry's angle turned to minus itself. H, X, Z, CNOT, CZ and SWAP are their own inverses. S is not: S turns a₁ by 90°, and S† = diag(1, −i) turns it back; T† turns by −45°. OpenQASM calls them `sdg` and `tdg`.

So every circuit can be run backwards: apply the inverses of its gates in **reverse order**. Nothing is lost on the way. The only step that cannot be undone is a measurement.
",
        )
        .order(
            "inverse",
            "A circuit applies, in this order, `h q[0];`, `cx q[0], q[1];`, `s q[1];` and `h q[1];`. Put in order the gates that undo it.",
            &["h q[1];", "sdg q[1];", "cx q[0], q[1];", "h q[0];"],
            "The last gate is undone first: H on qubit 1, its own inverse, then S† on qubit 1, then the CNOT, which is its own inverse too, and H on qubit 0 last. Each inverse meets the state its own gate left behind, so the circuit unwinds from the end.

The tempting answer keeps the order and only daggers each gate, starting with `h q[0];`. That applies H to qubit 0 while the CNOT that came after it is still in place, and the two share qubit 0 and do not commute. Gates on different qubits could trade places, but here each gate shares a qubit with the next, so only one order works.",
        )
        .hint("Undo the last gate first, each with its inverse.")
        .text(
            r"
As mathematics, a gate on qubit q of n is a 2ⁿ × 2ⁿ matrix that multiplies the whole vector: row i says how the new amplitude i is made from the old ones. For a one-qubit gate, row i has at most two entries that are not 0, at columns i and its partner. Stored in full with 16-byte entries it takes 16 × 4ⁿ bytes, against 16 × 2ⁿ for the vector: the matrix is 2ⁿ times the size of the state it acts on.

At 30 qubits the vector takes 16 GiB and the matrix 16 × 2⁶⁰ bytes, 16 EiB. No simulator builds it. The pair loop applies the same matrix by using each of its at most 2ⁿ⁺¹ non-zero entries once, without storing any of them: that is why the loop, and not a library's matrix product, is what lesson 4 measures.
",
        )
        .figure(
            fig("qg-matrix"),
            "The full matrix of one gate on n qubits, drawn as its pattern of non-zero entries while it fits (up to n = 5): row i, column j is filled when new amplitude i takes a share of old amplitude j. On the right, its size against the vector's, both at 16 bytes an entry, and whether each would fit 1 TiB and a laptop of 16 GB.",
        )
        .goal(
            "tib",
            "Find the smallest n at which the full matrix of a one-qubit gate would take more than 1 TiB, while the vector still fits the 16 GB of a laptop.",
            fig("qg-matrix"),
            "n=19&matrix_over_tib=1&vector_fits=1",
            "16 × 4ⁿ > 2⁴⁰ needs 4ⁿ > 2³⁶, so n > 18. At n = 18 the matrix is exactly 1 TiB, not more; at n = 19 it is 4 TiB, while the vector is 16 × 2¹⁹ bytes, 8 MiB.

The vector keeps fitting 16 GB up to n = 29, at 8 GiB; at n = 30 it takes 16 GiB, which is 17.2 GB. By then the matrix would be 16 EiB. The gap is the factor 2ⁿ, and it is the reason nobody simulates with full matrices beyond a few qubits.",
        )
        .hint("Set the slider of qubits upwards from 15 and watch both sizes.")
        .text(
            r#"
A **circuit** is a list of gates, drawn as wires: one horizontal line per qubit, time running from left to right, a box on a wire for a one-qubit gate, and for CNOT a dot on the control joined by a vertical line to a circled plus on the target. Qiskit draws qubit 0 at the top, and so does this lesson.

The same kind of circuit as text, in **OpenQASM 3**, a language for writing circuits down:

```
OPENQASM 3.1;
include "stdgates.inc";
qubit[3] q;
bit[3] c;
reset q;
h q[0];
h q[1];
t q[1];
cx q[1], q[2];
c = measure q;
```

Line by line, as the OpenQASM 3.1 specification defines them: the version, which is optional and allowed only as the first line that is not a comment; the standard library, which defines `h`, `x`, `z`, `s`, `sdg`, `t`, `tdg`, `cx`, `cz` and `swap` among others; three qubits `q[0]` to `q[2]` and three classical bits. The specification leaves a new qubit's state undefined, and `reset q;` puts each in |0⟩. Then four gates, `cx` with the control first; and `c = measure q;`, which the specification defines as `c[j] = measure q[j]` for every j. It writes bit strings with the least significant bit on the right, so `c` read as a number is this course's index.
"#,
        )
        .text(
            r"
Three numbers give a circuit's size. Its **width** is the number of qubits: 3 above. Its **gate count** is the number of gates: 4, leaving out the reset and the measurement. Its **depth** is the number of columns once each gate is moved as far left as it can go.

Gates on different qubits act on different bits of the index, so they **commute**: their order does not matter, and they may share a column. Above, `h q[0]` and `h q[1]` share column 1; `t q[1]` must wait for `h q[1]`, column 2; and `cx q[1], q[2]` must wait for `t q[1]`, column 3. Depth 3. Gates that share a qubit do not commute in general: H then S is not S then H.

On a device, depth, once the circuit is compiled to the device's own gates, is a rough measure of how long a run takes, while the qubits lose their state as time passes (lesson 6). In a simulator, every gate is one pass of the loop over the vector, so the count is what costs.
",
        )
        .figure(
            fig("qg-circuit"),
            "A circuit on three wires, qubit 0 at the top. Choose a qubit under the drawing and press a gate in the palette to append it; CNOT uses the qubit chosen as control. Each gate goes to the first column it can. Press a column to see the eight amplitudes after it, each as a length and an angle.",
        )
        .goal(
            "target",
            "Build a circuit that ends in (|000⟩ + |011⟩)/√2.",
            fig("qg-circuit"),
            "kets=000+011",
            "H on qubit 0, then CNOT with control 0 and target 1: width 3, depth 2, 2 gates. H makes (|000⟩ + |001⟩)/√2. The CNOT flips qubit 1 only where qubit 0 is 1, so |001⟩ becomes |011⟩ and |000⟩ stays.

CNOT with control 1 and target 0 does nothing here, because qubit 1 is 0 in both strings. H on qubits 0 and 1 gives four strings, not two. And the state you built is not a product state: no amplitude for qubit 0 times one for qubit 1 gives 0 for |001⟩ and |010⟩ but not for |000⟩ and |011⟩. That is the subject of lesson 3.",
        )
        .hint("Start with H on one qubit, then let a CNOT copy that qubit's bit into another.")
        .number(
            "depth",
            "What is the depth of this circuit on three qubits?

```
h q[0];
h q[1];
h q[2];
cx q[0], q[1];
t q[2];
cx q[1], q[2];
s q[0];
```",
            3.0,
            "",
            "Column 1 holds the three H gates. Column 2 holds `cx q[0], q[1]` and `t q[2]`, which share no qubit. `cx q[1], q[2]` needs qubit 1 after the first CNOT and qubit 2 after T, so column 3; `s q[0]` needs qubit 0 after the first CNOT, also column 3, and shares no qubit with the second CNOT. Depth 3, 7 gates, width 3.

7 is the gate count, which is the depth only when every gate waits for the one before. 4 comes from giving `s q[0]` a column of its own because it was written last: the text order is not the column order.",
        )
        .with(fig("qg-circuit"))
        .hint("Place each gate in the column after the last gate on any of its qubits.")
        .text(
            r"
Which gates does a quantum computer need? Not every unitary as a gate of its own: a small set gets as close as you like to any of them. H, T and CNOT form such a **universal** set: every unitary on any number of qubits can be approximated to any accuracy by a circuit of these three (Nielsen and Chuang, section 4.5). How long the circuit for one gate must be is the subject of the Solovay–Kitaev theorem. Dawson and Nielsen's form of its algorithm (2005) approximates a gate to within ε with O(log^3.97 (1/ε)) gates: from ε = 10⁻³ to 10⁻⁴ that bound grows by (4/3)^3.97 ≈ 3.1 times, and from 10⁻⁹ to 10⁻¹⁰ by about 1.5. The length grows far more slowly than the accuracy.

Take T away and something else happens. Circuits of H, S and CNOT alone, the **Clifford** circuits, can be simulated efficiently on a classical computer, at any number of qubits: the Gottesman–Knill theorem, as Aaronson and Gottesman state it (Physical Review A 70, 052328, 2004). Such circuits make states spread over all 2ⁿ strings, and a laptop still follows them by another method than the vector (lesson 4). What a classical machine cannot shortcut comes from the gates outside this set, T among them.
",
        )
        .multi(
            "clifford",
            "By the Gottesman–Knill theorem, which of these kinds of circuit can a classical computer simulate efficiently at any number of qubits?",
            &[
                "H, S and CNOT gates only",
                "H and CNOT gates only",
                "X, Z, CZ and SWAP gates only",
                "H, T and CNOT gates",
                "H, S, T and CNOT, where the T gates come in adjacent pairs on the same qubit",
            ],
            &[0, 1, 2, 4],
            "The theorem covers every circuit whose gates are built from H, S and CNOT. H and CNOT alone is a subset. X = H S S H and Z = S S; CZ is CNOT with H on the target before and after; SWAP is three CNOTs: all four are Clifford circuits in disguise. T followed at once by T is S, so the last circuit is one too.

H, T and CNOT is the universal set: it reaches every unitary as closely as you like, so if it were efficient to simulate, every quantum computation would be.",
        )
        .hint("Can each gate in the option be written with H, S and CNOT only?")
        .text(
            r"
One last consequence of gates being matrices: no circuit copies an unknown state. A circuit that turns |0⟩|0⟩ into |0⟩|0⟩ and |1⟩|0⟩ into |1⟩|1⟩, as a CNOT onto a fresh qubit does, must by linearity turn |+⟩|0⟩ into (|00⟩ + |11⟩)/√2, which is not the copy |+⟩|+⟩ = (|00⟩ + |01⟩ + |10⟩ + |11⟩)/2. This is the no-cloning theorem (Wootters and Zurek, Nature 299, 802, 1982). For you it means that a quantum register cannot be checkpointed or replicated like a process's memory: a simulator can copy its vector, a device cannot copy its qubits.
",
        )
        .text(
            r"
**What you can do now**

- Write down the 2ⁿ amplitudes of a product state, with qubit 0 as the least significant bit.
- Find the pairs a one-qubit gate on qubit q mixes, and the partner of any index: i XOR 2^q.
- Apply a gate to a vector with the pair loop, and a controlled gate on the half of the pairs whose control bit is 1.
- Undo a circuit with its inverses in reverse order.
- Compare the bytes of a gate's full matrix with those of its vector.
- Read and write a short OpenQASM 3 program, and give a circuit's width, depth and gate count.
- Say which gate sets are universal and which a classical machine follows cheaply.

Next: states that are not products.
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

    #[cfg(test)]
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

    fn near(self, o: Self) -> bool {
        (self.re - o.re).abs() < 1e-9 && (self.im - o.im).abs() < 1e-9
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
    Sdg,
    T,
    Tdg,
}

impl One {
    fn name(self) -> &'static str {
        match self {
            Self::H => "H",
            Self::X => "X",
            Self::Z => "Z",
            Self::S => "S",
            Self::Sdg => "S†",
            Self::T => "T",
            Self::Tdg => "T†",
        }
    }

    /// The name in OpenQASM's standard library.
    #[cfg(test)]
    fn qasm(self) -> &'static str {
        match self {
            Self::H => "h",
            Self::X => "x",
            Self::Z => "z",
            Self::S => "s",
            Self::Sdg => "sdg",
            Self::T => "t",
            Self::Tdg => "tdg",
        }
    }

    fn matrix(self) -> Matrix {
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        let phase = |d: f64| [[ONE, ZERO], [ZERO, C::turn(d)]];
        match self {
            Self::H => [[r, r], [r, r * -1.0]],
            Self::X => [[ZERO, ONE], [ONE, ZERO]],
            Self::Z => [[ONE, ZERO], [ZERO, ONE * -1.0]],
            Self::S => [[ONE, ZERO], [ZERO, I]],
            Self::Sdg => [[ONE, ZERO], [ZERO, I * -1.0]],
            Self::T => phase(45.0),
            Self::Tdg => phase(-45.0),
        }
    }

    #[cfg(test)]
    fn inverse(self) -> Self {
        match self {
            Self::S => Self::Sdg,
            Self::Sdg => Self::S,
            Self::T => Self::Tdg,
            Self::Tdg => Self::T,
            other => other,
        }
    }

    /// The text of the matrix, for a figure.
    fn shown(self) -> &'static str {
        match self {
            Self::H => "H = 1/√2 × [1, 1; 1, −1]",
            Self::X => "X = [0, 1; 1, 0]",
            Self::Z => "Z = [1, 0; 0, −1]",
            Self::S => "S = [1, 0; 0, i]",
            Self::Sdg => "S† = [1, 0; 0, −i]",
            Self::T => "T = [1, 0; 0, e^{iπ/4}]",
            Self::Tdg => "T† = [1, 0; 0, e^{−iπ/4}]",
        }
    }
}

/// Applies the 2 × 2 matrix `m` to qubit `q` of `state`: the loop of the
/// lesson, as it is written there.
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

/// The same, only on the pairs whose control bit `c` is 1.
fn apply_controlled(state: &mut [C], c: usize, q: usize, m: Matrix) {
    let step = 1 << q;
    for i in 0..state.len() {
        if i & step == 0 && i & (1 << c) != 0 {
            let j = i | step;
            let (a, b) = (state[i], state[j]);
            state[i] = m[0][0] * a + m[0][1] * b;
            state[j] = m[1][0] * a + m[1][1] * b;
        }
    }
}

/// The pairs a gate on qubit `q` of `n` mixes, lower index first.
fn pairs(n: usize, q: usize) -> Vec<(usize, usize)> {
    (0..1_usize << n)
        .filter(|i| i & (1 << q) == 0)
        .map(|i| (i, i | (1 << q)))
        .collect()
}

/// The pairs a gate controlled by `c` moves on target `q`.
fn controlled_pairs(n: usize, c: usize, q: usize) -> Vec<(usize, usize)> {
    pairs(n, q)
        .into_iter()
        .filter(|(i, _)| c != q && i & (1 << c) != 0)
        .collect()
}

/// |0…0⟩ of `n` qubits.
fn ground(n: usize) -> Vec<C> {
    let mut s = vec![ZERO; 1 << n];
    s[0] = ONE;
    s
}

/// Index `i` as a ket of `n` qubits, qubit 0 on the right: "|101⟩".
fn ket(i: usize, n: usize) -> String {
    format!("|{i:0n$b}⟩")
}

/// The pairs as text: "(1, 3) and (5, 7)".
fn listed(p: &[(usize, usize)]) -> String {
    let parts: Vec<String> = p.iter().map(|(a, b)| format!("({a}, {b})")).collect();
    match parts.len() {
        0 => "none".to_owned(),
        1 => parts[0].clone(),
        k => format!("{} and {}", parts[..k - 1].join(", "), parts[k - 1]),
    }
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
    } else {
        format!("{} at {}°", tidy(a.len(), 3), tidy(a.angle(), 1))
    }
}

/// A whole number as superscript digits: "⁴⁰".
fn sup(n: u32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    n.to_string()
        .chars()
        .filter_map(|c| c.to_digit(10).map(|d| DIGITS[d as usize]))
        .collect()
}

/// A size in bytes, as people say it, up to YiB: "16 EiB".
fn size(count: u128) -> String {
    const UNITS: [&str; 9] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB", "ZiB", "YiB"];
    let mut unit = 0;
    while unit < UNITS.len() - 1 && count >= 1_u128 << (10 * (unit + 1)) {
        unit += 1;
    }
    let value = count as f64 / (1_u128 << (10 * unit)) as f64;
    format!("{} {}", tidy(value, 1), UNITS[unit])
}

/// The non-zero amplitudes of a state, in words.
fn nonzero(state: &[C], n: usize) -> String {
    let parts: Vec<String> = state
        .iter()
        .enumerate()
        .filter(|(_, a)| a.len() > 1e-9)
        .map(|(i, a)| format!("{} for {}", amp_text(*a), ket(i, n)))
        .collect();
    match parts.len() {
        0 => "none".to_owned(),
        1 => parts[0].clone(),
        k if k > 4 => format!("{} non-zero amplitudes, the first {}", k, parts[0]),
        k => format!("{} and {}", parts[..k - 1].join(", "), parts[k - 1]),
    }
}

/// Whether `state` is an even sum of the kets `want` names ("000+011"),
/// every amplitude real and positive.
fn even_over(state: &[C], want: &str) -> bool {
    let n = state.len().trailing_zeros() as usize;
    let mut kets = Vec::new();
    for part in want.split('+') {
        match usize::from_str_radix(part, 2) {
            Ok(i) if part.len() == n && i < state.len() => kets.push(i),
            _ => return false,
        }
    }
    let each = 1.0 / (kets.len() as f64).sqrt();
    state.iter().enumerate().all(|(i, a)| {
        if kets.contains(&i) {
            a.near(C::new(each, 0.0))
        } else {
            a.near(ZERO)
        }
    })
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

/// The most gates a figure keeps.
const MOST_GATES: usize = 12;

// Eight amplitudes and the pairs of one gate.

const PAIR_GATES: [One; 5] = [One::H, One::X, One::Z, One::S, One::T];

/// Three qubits as eight amplitudes, and the pairs a gate mixes.
#[derive(Clone, Debug)]
pub struct Pairs {
    a: Vec<C>,
    before: Vec<C>,
    gate: usize,
    qubit: usize,
    done: Vec<String>,
}

impl Pairs {
    /// `qubit` and `gate` (an index of H, X, Z, S, T) as it starts.
    pub fn new(spec: &FigureSpec) -> Self {
        let a = ground(3);
        Self {
            before: a.clone(),
            a,
            gate: usize::try_from(spec.whole("gate", 0)).unwrap_or(0) % PAIR_GATES.len(),
            qubit: usize::try_from(spec.whole("qubit", 0)).unwrap_or(0) % 3,
            done: Vec::new(),
        }
    }

    fn one(&self) -> One {
        PAIR_GATES[self.gate]
    }

    fn apply(&mut self) {
        if self.done.len() >= MOST_GATES {
            return;
        }
        self.before = self.a.clone();
        let m = self.one().matrix();
        apply(&mut self.a, self.qubit, m);
        self.done
            .push(format!("{} q{}", self.one().name(), self.qubit));
    }

    fn name(&self) -> String {
        if even_over(&self.a, "000+001+010+011+100+101+110+111") {
            return "uniform over all eight".to_owned();
        }
        let on: Vec<usize> = (0..8).filter(|i| self.a[*i].len() > 1e-9).collect();
        if on.len() == 1 && (self.a[on[0]].len() - 1.0).abs() < 1e-9 {
            ket(on[0], 3)
        } else {
            format!("spread over {}", counted(on.len(), "string", "strings"))
        }
    }
}

impl Figure for Pairs {
    fn size(&self) -> (u32, u32) {
        (400, 300)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let q = self.qubit;
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "index above, ket inside: q2 q1 q0, qubit 0 on the right",
        );
        let x = |k: usize| 8.0 + 48.0 * k as f64;
        for k in 0..8 {
            let x0 = x(k);
            let cx = x0 + 22.0;
            let a = self.a[k];
            svg.text((cx, 32.0), "lf-mid lf-small lf-muted", &k.to_string());
            let changed = !a.near(self.before[k]);
            svg.rect(
                (x0, 38.0, 44.0, 86.0),
                4.0,
                if changed { "lf-box lf-flash" } else { "lf-box" },
            );
            svg.text((cx, 54.0), "lf-mid lf-mono lf-small", &ket(k, 3));
            let muted = if a.len() < 1e-9 { " lf-muted" } else { "" };
            svg.text(
                (cx, 72.0),
                &format!("lf-mid lf-small{muted}"),
                &tidy(a.len(), 3),
            );
            let angle = if a.len() < 1e-9 {
                String::new()
            } else {
                format!("{}°", tidy(a.angle(), 0))
            };
            svg.text((cx, 88.0), "lf-mid lf-small", &angle);
            let p = a.norm_sqr();
            svg.rect((x0 + 4.0, 94.0, 36.0, 6.0), 1.0, "lf-soft");
            if p > 1e-9 {
                svg.rect((x0 + 4.0, 94.0, 36.0 * p, 6.0), 1.0, "lf-on");
            }
            svg.text(
                (cx, 117.0),
                "lf-mid lf-small",
                &format!("q{q}={}", (k >> q) & 1),
            );
        }
        for (p, (i, j)) in pairs(3, q).into_iter().enumerate() {
            let level = 136.0 + 10.0 * p as f64;
            let (xi, xj) = (x(i) + 22.0, x(j) + 22.0);
            svg.path(
                &format!("M{xi} 124 V{level} H{xj} V124"),
                "lf-none lf-accent-line",
            );
        }
        svg.text(
            (8.0, 190.0),
            "lf-small",
            &format!(
                "{} on qubit {q} mixes each index with the one {} above:",
                self.one().name(),
                1 << q
            ),
        );
        svg.text((8.0, 207.0), "lf-small lf-mono", &listed(&pairs(3, q)));
        svg.text((8.0, 230.0), "lf-small", self.one().shown());
        let total: f64 = self.a.iter().map(|a| a.norm_sqr()).sum();
        svg.text(
            (8.0, 252.0),
            "lf-small",
            &format!(
                "sum of probabilities {}; state: {}",
                tidy(total, 3),
                self.name()
            ),
        );
        let shown = if self.done.is_empty() {
            "none yet".to_owned()
        } else {
            self.done.join(", ")
        };
        svg.text(
            (8.0, 274.0),
            "lf-small lf-muted",
            &format!("applied: {shown}"),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = PAIR_GATES.iter().map(|g| g.name()).collect();
        vec![
            pick("gate", "Gate", &names, self.gate),
            pick("qubit", "On qubit", &["0", "1", "2"], self.qubit),
            button("apply", "Apply", self.done.len() < MOST_GATES),
            button("reset", "Reset", !self.done.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(g) = action.picked("gate") {
            self.gate = g.min(PAIR_GATES.len() - 1);
        } else if let Some(q) = action.picked("qubit") {
            self.qubit = q.min(2);
        } else {
            match action.pressed() {
                Some("apply") => self.apply(),
                Some("reset") => {
                    self.a = ground(3);
                    self.before = self.a.clone();
                    self.done.clear();
                }
                _ => {}
            }
        }
    }

    fn readout(&self) -> String {
        let after = if self.done.is_empty() {
            "no gate applied yet".to_owned()
        } else {
            format!(
                "after {} ({})",
                counted(self.done.len(), "gate", "gates"),
                self.done.join(", ")
            )
        };
        format!(
            "{} on qubit {} would mix the pairs {}; with {after}, the state is {}, with non-zero amplitudes {}.",
            self.one().name(),
            self.qubit,
            listed(&pairs(3, self.qubit)),
            self.name(),
            nonzero(&self.a, 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" if want == "uniform" => even_over(&self.a, "000+001+010+011+100+101+110+111"),
            "state" => even_over(&self.a, want),
            "gates" => is(want, self.done.len() as f64),
            _ => false,
        })
    }
}

// A controlled gate on eight amplitudes.

/// Which pairs a CNOT moves, or which cells a CZ flips, for a control
/// and a target.
#[derive(Clone, Debug)]
pub struct Controlled {
    control: usize,
    target: usize,
    /// 0 for CNOT, 1 for CZ.
    gate: usize,
    want: Vec<(usize, usize)>,
}

impl Controlled {
    /// `want`: the pairs asked for, as "4-6,5-7"; `control` and `target`
    /// as it starts (0 and 1 by default).
    pub fn new(spec: &FigureSpec) -> Self {
        let want = parse_pairs(spec.text("want", ""));
        Self {
            control: usize::try_from(spec.whole("control", 0)).unwrap_or(0) % 3,
            target: usize::try_from(spec.whole("target", 1)).unwrap_or(1) % 3,
            gate: 0,
            want,
        }
    }

    fn moved(&self) -> Vec<(usize, usize)> {
        controlled_pairs(3, self.control, self.target)
    }

    fn still(&self) -> Vec<(usize, usize)> {
        if self.control == self.target {
            return Vec::new();
        }
        pairs(3, self.target)
            .into_iter()
            .filter(|(i, _)| i & (1 << self.control) == 0)
            .collect()
    }

    /// The cells CZ multiplies by −1.
    fn flipped(&self) -> Vec<usize> {
        if self.control == self.target {
            return Vec::new();
        }
        let both = (1 << self.control) | (1 << self.target);
        (0..8).filter(|i| i & both == both).collect()
    }

    fn matches(&self) -> bool {
        self.gate == 0 && !self.want.is_empty() && self.moved() == self.want
    }
}

/// "4-6,5-7" as pairs, sorted.
fn parse_pairs(text: &str) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = text
        .split(',')
        .filter_map(|p| {
            let (a, b) = p.split_once('-')?;
            let (a, b) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
            Some(if a < b { (a, b) } else { (b, a) })
        })
        .collect();
    out.sort_unstable();
    out
}

impl Figure for Controlled {
    fn size(&self) -> (u32, u32) {
        (400, 270)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (c, t) = (self.control, self.target);
        let x = |k: usize| 8.0 + 48.0 * k as f64;
        let flipped = self.flipped();
        for k in 0..8 {
            let x0 = x(k);
            svg.text(
                (x0 + 22.0, 30.0),
                "lf-mid lf-small lf-muted",
                &k.to_string(),
            );
            let class = if self.gate == 1 && flipped.contains(&k) {
                "lf-c2"
            } else {
                "lf-box"
            };
            svg.rect((x0, 36.0, 44.0, 40.0), 4.0, class);
            svg.text((x0 + 22.0, 61.0), "lf-mid lf-mono lf-small", &ket(k, 3));
        }
        let head;
        let mut lines: Vec<(String, &str)> = Vec::new();
        if c == t {
            head = "Control and target must be different qubits.".to_owned();
        } else if self.gate == 0 {
            head = format!("CNOT, control q{c}, target q{t}");
            let all: Vec<((usize, usize), bool)> = pairs(3, t)
                .into_iter()
                .map(|p| (p, p.0 & (1 << c) != 0))
                .collect();
            for (n, ((i, j), moves)) in all.into_iter().enumerate() {
                let level = 90.0 + 10.0 * n as f64;
                let (xi, xj) = (x(i) + 22.0, x(j) + 22.0);
                let class = if moves {
                    "lf-none lf-accent-line"
                } else {
                    "lf-none lf-rule lf-dash"
                };
                svg.path(&format!("M{xi} 76 V{level} H{xj} V76"), class);
            }
            lines.push((
                format!("swaps (solid): {}, where q{c} is 1", listed(&self.moved())),
                "lf-small",
            ));
            lines.push((
                format!(
                    "leaves (dashed): {}, where q{c} is 0",
                    listed(&self.still())
                ),
                "lf-small lf-muted",
            ));
        } else {
            head = format!("CZ on q{c} and q{t}");
            for k in &flipped {
                svg.text((x(*k) + 22.0, 96.0), "lf-mid lf-small lf-bad", "×(−1)");
            }
            let kets: Vec<String> = flipped.iter().map(|k| ket(*k, 3)).collect();
            lines.push((
                format!("multiplies by −1: {}, where both are 1", kets.join(" and ")),
                "lf-small",
            ));
            lines.push((
                "the same cells with the two qubits swapped".to_owned(),
                "lf-small lf-muted",
            ));
        }
        svg.text((8.0, 150.0), "lf-bold", &head);
        for (n, (line, class)) in lines.iter().enumerate() {
            svg.text((8.0, 172.0 + 20.0 * n as f64), class, line);
        }
        if !self.want.is_empty() {
            svg.line((8.0, 220.0), (392.0, 220.0), "lf-rule");
            svg.text(
                (8.0, 240.0),
                "lf-small",
                &format!("wanted for CNOT: {}", listed(&self.want)),
            );
            let (verdict, class) = if self.matches() {
                ("matches", "lf-small lf-good")
            } else {
                ("does not match yet", "lf-small lf-muted")
            };
            svg.text((8.0, 260.0), class, verdict);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("gate", "Gate", &["CNOT", "CZ"], self.gate),
            pick("control", "Control", &["q0", "q1", "q2"], self.control),
            pick("target", "Target", &["q0", "q1", "q2"], self.target),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(g) = action.picked("gate") {
            self.gate = g.min(1);
        } else if let Some(q) = action.picked("control") {
            self.control = q.min(2);
        } else if let Some(q) = action.picked("target") {
            self.target = q.min(2);
        }
    }

    fn readout(&self) -> String {
        let (c, t) = (self.control, self.target);
        let now = if c == t {
            "Control and target are the same qubit, which no controlled gate allows".to_owned()
        } else if self.gate == 0 {
            format!(
                "CNOT with control {c} and target {t} swaps the pairs {} and leaves {}",
                listed(&self.moved()),
                listed(&self.still())
            )
        } else {
            let kets: Vec<String> = self.flipped().iter().map(|k| ket(*k, 3)).collect();
            format!(
                "CZ on qubits {c} and {t} multiplies {} by −1, whichever is the control",
                kets.join(" and ")
            )
        };
        if self.want.is_empty() {
            format!("{now}.")
        } else {
            format!(
                "{now}; the pairs wanted are {}, which this {}.",
                listed(&self.want),
                if self.matches() {
                    "matches"
                } else {
                    "does not match"
                }
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "gate" => (want == "cnot") == (self.gate == 0),
            "pairs" => self.gate == 0 && c_ne_t(self) && self.moved() == parse_pairs(want),
            "control" => is(want, self.control as f64),
            "target" => is(want, self.target as f64),
            _ => false,
        })
    }
}

fn c_ne_t(f: &Controlled) -> bool {
    f.control != f.target
}

// The full matrix against the vector.

const FULL_GATES: [One; 3] = [One::H, One::X, One::T];
/// The most qubits the figure offers, and the most it draws.
const MOST_QUBITS: u32 = 40;
const MOST_DRAWN: u32 = 5;
/// The laptop: 16 GB.
const LAPTOP: u128 = 16_000_000_000;
const TIB: u128 = 1 << 40;

/// The full 2ⁿ × 2ⁿ matrix of a one-qubit gate, beside its vector.
#[derive(Clone, Debug)]
pub struct Full {
    n: u32,
    q: u32,
    gate: usize,
}

impl Full {
    /// `n` qubits (3 by default), `q` the target, `gate` an index of H,
    /// X, T.
    pub fn new(spec: &FigureSpec) -> Self {
        let n = u32::try_from(spec.whole("n", 3))
            .unwrap_or(3)
            .clamp(1, MOST_QUBITS);
        let q = u32::try_from(spec.whole("q", 0)).unwrap_or(0).min(n - 1);
        Self {
            n,
            q,
            gate: usize::try_from(spec.whole("gate", 0)).unwrap_or(0) % FULL_GATES.len(),
        }
    }

    fn one(&self) -> One {
        FULL_GATES[self.gate]
    }

    fn matrix_bytes(&self) -> u128 {
        16 << (2 * self.n)
    }

    fn vector_bytes(&self) -> u128 {
        16 << self.n
    }

    /// Non-zero entries in a row: 2 for a gate that mixes, 1 for one
    /// that swaps or turns.
    fn per_row(&self) -> u32 {
        if self.one() == One::H { 2 } else { 1 }
    }

    fn nonzeros(&self) -> u128 {
        u128::from(self.per_row()) << self.n
    }
}

/// The full matrix of `m` on qubit `q` of `n`, built column by column by
/// applying the pair loop to each basis vector.
fn full_matrix(n: usize, q: usize, m: Matrix) -> Vec<Vec<C>> {
    let size = 1 << n;
    let mut rows = vec![vec![ZERO; size]; size];
    for j in 0..size {
        let mut col = vec![ZERO; size];
        col[j] = ONE;
        apply(&mut col, q, m);
        for (row, v) in rows.iter_mut().zip(col) {
            row[j] = v;
        }
    }
    rows
}

impl Figure for Full {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        const SIDE: f64 = 196.0;
        let mut svg = Svg::new();
        let (n, q) = (self.n, self.q);
        svg.text(
            (8.0, 16.0),
            "lf-small lf-muted",
            "rows: new amplitude, columns: old",
        );
        svg.rect((8.0, 26.0, SIDE, SIDE), 2.0, "lf-box");
        if n <= MOST_DRAWN {
            let m = full_matrix(n as usize, q as usize, self.one().matrix());
            let cell = SIDE / f64::from(1_u32 << n);
            for (i, row) in m.iter().enumerate() {
                for (j, v) in row.iter().enumerate() {
                    if v.len() > 1e-12 {
                        svg.rect(
                            (
                                8.0 + cell * j as f64 + 0.5,
                                26.0 + cell * i as f64 + 0.5,
                                cell - 1.0,
                                cell - 1.0,
                            ),
                            0.5,
                            "lf-on",
                        );
                    }
                }
            }
        } else {
            svg.text((106.0, 110.0), "lf-mid lf-small", "too large to draw:");
            svg.text(
                (106.0, 128.0),
                "lf-mid lf-small",
                &format!("2{} rows of 2{} entries", sup(n), sup(n)),
            );
        }
        let x0 = 218.0;
        let over = self.matrix_bytes() > TIB;
        let fits = self.vector_bytes() <= LAPTOP;
        let rows = if n <= 20 {
            grouped(1_u128 << n)
        } else {
            format!("2{}", sup(n))
        };
        let nz = if n <= 20 {
            grouped(self.nonzeros())
        } else {
            format!("{} × 2{}", self.per_row(), sup(n))
        };
        let lines: [(String, &str); 8] = [
            (
                format!("{} on qubit {q} of {n}", self.one().name()),
                "lf-bold",
            ),
            (format!("rows and columns: {rows}"), "lf-small"),
            (format!("non-zero entries: {nz}"), "lf-small"),
            (format!("matrix: {}", size(self.matrix_bytes())), "lf-small"),
            (format!("vector: {}", size(self.vector_bytes())), "lf-small"),
            (
                format!("the matrix is 2{} times larger", sup(n)),
                "lf-small",
            ),
            (
                format!("matrix over 1 TiB: {}", if over { "yes" } else { "no" }),
                if over { "lf-small lf-bad" } else { "lf-small" },
            ),
            (
                format!("vector fits 16 GB: {}", if fits { "yes" } else { "no" }),
                if fits {
                    "lf-small lf-good"
                } else {
                    "lf-small lf-bad"
                },
            ),
        ];
        for (k, (line, class)) in lines.iter().enumerate() {
            svg.text((x0, 36.0 + 24.0 * k as f64), class, line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = FULL_GATES.iter().map(|g| g.name()).collect();
        vec![
            slider(
                "n",
                "Qubits",
                (1.0, f64::from(MOST_QUBITS), 1.0),
                f64::from(self.n),
                format!("{} qubits", self.n),
            ),
            slider(
                "q",
                "Target qubit",
                (0.0, f64::from(MOST_QUBITS - 1), 1.0),
                f64::from(self.q),
                format!("qubit {}", self.q),
            ),
            pick("gate", "Gate", &names, self.gate),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(v) = action.set("n") {
            self.n = (v.round().max(1.0) as u32).min(MOST_QUBITS);
            self.q = self.q.min(self.n - 1);
        } else if let Some(v) = action.set("q") {
            self.q = (v.round().max(0.0) as u32).min(self.n - 1);
        } else if let Some(g) = action.picked("gate") {
            self.gate = g.min(FULL_GATES.len() - 1);
        }
    }

    fn readout(&self) -> String {
        format!(
            "{} on qubit {} of {} qubits is a matrix of 2{} by 2{} entries with {} non-zero ones a row, {} in full, against {} for the vector, which {} 16 GB.",
            self.one().name(),
            self.q,
            self.n,
            sup(self.n),
            sup(self.n),
            self.per_row(),
            size(self.matrix_bytes()),
            size(self.vector_bytes()),
            if self.vector_bytes() <= LAPTOP {
                "fits"
            } else {
                "does not fit"
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "n" => is(want, f64::from(self.n)),
            "matrix_over_tib" => yes(want, self.matrix_bytes() > TIB),
            "vector_fits" => yes(want, self.vector_bytes() <= LAPTOP),
            _ => false,
        })
    }
}

// A circuit on three wires.

/// One gate of a circuit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    One(One, usize),
    /// CNOT: control, target.
    Cx(usize, usize),
}

impl Op {
    fn qubits(self) -> Vec<usize> {
        match self {
            Self::One(_, q) => vec![q],
            Self::Cx(c, t) => vec![c, t],
        }
    }

    fn run(self, state: &mut [C]) {
        match self {
            Self::One(g, q) => apply(state, q, g.matrix()),
            Self::Cx(c, t) => apply_controlled(state, c, t, One::X.matrix()),
        }
    }

    #[cfg(test)]
    fn inverse(self) -> Self {
        match self {
            Self::One(g, q) => Self::One(g.inverse(), q),
            cx @ Self::Cx(..) => cx,
        }
    }

    #[cfg(test)]
    fn qasm(self) -> String {
        match self {
            Self::One(g, q) => format!("{} q[{q}];", g.qasm()),
            Self::Cx(c, t) => format!("cx q[{c}], q[{t}];"),
        }
    }

    fn short(self) -> String {
        match self {
            Self::One(g, q) => format!("{} q{q}", g.name()),
            Self::Cx(c, t) => format!("CNOT q{c}→q{t}"),
        }
    }
}

/// The column of each gate, each as far left as its qubits allow.
fn columns(ops: &[Op]) -> Vec<usize> {
    let mut free = [0_usize; 3];
    ops.iter()
        .map(|op| {
            let qs = op.qubits();
            let col = qs.iter().map(|q| free[*q]).max().unwrap_or(0);
            for q in qs {
                free[q] = col + 1;
            }
            col
        })
        .collect()
}

fn depth(ops: &[Op]) -> usize {
    columns(ops).iter().map(|c| c + 1).max().unwrap_or(0)
}

/// The state of three qubits after the gates of the first `cols` columns.
fn state_after(ops: &[Op], cols: usize) -> Vec<C> {
    let mut s = ground(3);
    for (op, col) in ops.iter().zip(columns(ops)) {
        if col < cols {
            op.run(&mut s);
        }
    }
    s
}

const PALETTE: [(&str, Option<One>); 8] = [
    ("H", Some(One::H)),
    ("X", Some(One::X)),
    ("Z", Some(One::Z)),
    ("S", Some(One::S)),
    ("S†", Some(One::Sdg)),
    ("T", Some(One::T)),
    ("T†", Some(One::Tdg)),
    ("CNOT", None),
];

/// A circuit on three wires, built from a palette.
#[derive(Clone, Debug)]
pub struct Circuit {
    ops: Vec<Op>,
    qubit: usize,
    control: usize,
    /// The column whose state is shown, counted from 1; `None` for the
    /// last.
    shown: Option<usize>,
    note: String,
}

impl Circuit {
    /// Starts empty, the gate on qubit 0 and the control on qubit 1.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            ops: Vec::new(),
            qubit: usize::try_from(spec.whole("qubit", 0)).unwrap_or(0) % 3,
            control: usize::try_from(spec.whole("control", 1)).unwrap_or(1) % 3,
            shown: None,
            note: String::new(),
        }
    }

    fn push(&mut self, op: Op) {
        if self.ops.len() >= MOST_GATES {
            self.note = format!("At most {MOST_GATES} gates.");
            return;
        }
        self.ops.push(op);
        self.shown = None;
        self.note = format!("Appended {}.", op.short());
    }

    fn column(&self) -> usize {
        let d = depth(&self.ops);
        self.shown.map_or(d, |c| c.min(d))
    }

    fn state(&self) -> Vec<C> {
        state_after(&self.ops, self.column())
    }

    fn list(&self) -> String {
        self.ops
            .iter()
            .map(|op| op.short())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Circuit {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        const X0: f64 = 52.0;
        const DX: f64 = 28.0;
        let wire = |q: usize| 52.0 + 38.0 * q as f64;
        let mut svg = Svg::new();
        let d = depth(&self.ops);
        svg.text(
            (8.0, 16.0),
            "lf-small",
            &format!(
                "width 3, depth {d}, {}",
                counted(self.ops.len(), "gate", "gates")
            ),
        );
        let col = self.column();
        if d > 0 && col > 0 {
            let cx = X0 + DX * (col - 1) as f64;
            svg.rect((cx - 14.0, 30.0, 28.0, 120.0), 3.0, "lf-soft");
        }
        for q in 0..3 {
            svg.text((8.0, wire(q) + 4.0), "lf-small", &format!("q{q}"));
            svg.line((32.0, wire(q)), (392.0, wire(q)), "lf-line");
        }
        let cols = columns(&self.ops);
        for (op, c) in self.ops.iter().zip(&cols) {
            let cx = X0 + DX * *c as f64;
            match op {
                Op::One(g, q) => {
                    let y = wire(*q);
                    svg.rect((cx - 11.0, y - 11.0, 22.0, 22.0), 3.0, "lf-c1");
                    svg.text((cx, y + 4.0), "lf-mid lf-small", g.name());
                }
                Op::Cx(ctl, t) => {
                    let (yc, yt) = (wire(*ctl), wire(*t));
                    let (lo, hi) = if yc < yt { (yc, yt) } else { (yt, yc) };
                    // Break the line around a box on the wire between.
                    let mid = wire(1);
                    let busy = lo < mid
                        && mid < hi
                        && self
                            .ops
                            .iter()
                            .zip(&cols)
                            .any(|(o, k)| *k == *c && matches!(o, Op::One(_, 1)));
                    if busy {
                        svg.line((cx, lo), (cx, mid - 11.0), "lf-line");
                        svg.line((cx, mid + 11.0), (cx, hi), "lf-line");
                    } else {
                        svg.line((cx, lo), (cx, hi), "lf-line");
                    }
                    svg.circle((cx, yc), 4.0, "lf-on");
                    svg.circle((cx, yt), 9.0, "lf-box");
                    svg.line((cx - 9.0, yt), (cx + 9.0, yt), "lf-line");
                    svg.line((cx, yt - 9.0), (cx, yt + 9.0), "lf-line");
                }
            }
        }
        for k in 0..d {
            let cx = X0 + DX * k as f64;
            svg.hit(
                &format!("col:{}", k + 1),
                &format!("Show the state after column {}", k + 1),
                |s| {
                    s.rect((cx - 14.0, 30.0, 28.0, 120.0), 3.0, "lf-clear");
                },
            );
        }
        let head = if d == 0 {
            "the state before any gate".to_owned()
        } else {
            format!("the state after column {col} of {d}")
        };
        svg.text((8.0, 170.0), "lf-small lf-muted", &head);
        let state = self.state();
        for (i, a) in state.iter().enumerate() {
            let x = 8.0 + 97.0 * (i % 4) as f64;
            let y = 178.0 + 38.0 * (i / 4) as f64;
            svg.rect((x, y, 92.0, 34.0), 3.0, "lf-box");
            svg.text((x + 6.0, y + 14.0), "lf-mono lf-small", &ket(i, 3));
            let class = if a.len() < 1e-9 {
                "lf-small lf-muted"
            } else {
                "lf-small"
            };
            svg.text((x + 6.0, y + 28.0), class, &amp_text(*a));
        }
        for (k, (label, _)) in PALETTE.iter().enumerate() {
            let x = 8.0 + 48.0 * k as f64;
            let what = if *label == "CNOT" {
                format!(
                    "Append CNOT, control q{}, target q{}",
                    self.control, self.qubit
                )
            } else {
                format!("Append {label} on q{}", self.qubit)
            };
            svg.hit(&format!("gate:{label}"), &what, |s| {
                s.rect((x, 260.0, 44.0, 30.0), 5.0, "lf-bit");
                s.text((x + 22.0, 280.0), "lf-mid lf-small lf-bold", label);
            });
        }
        let note = if self.note.is_empty() {
            format!(
                "gates go on q{}; CNOT: control q{}, target q{}",
                self.qubit, self.control, self.qubit
            )
        } else {
            self.note.clone()
        };
        svg.text((8.0, 312.0), "lf-small lf-muted", &note);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("qubit", "Gate on", &["q0", "q1", "q2"], self.qubit),
            pick("control", "CNOT control", &["q0", "q1", "q2"], self.control),
            button("undo", "Undo", !self.ops.is_empty()),
            button("reset", "Reset", !self.ops.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(q) = action.picked("qubit") {
            self.qubit = q.min(2);
            return;
        }
        if let Some(q) = action.picked("control") {
            self.control = q.min(2);
            return;
        }
        if let Some(c) = action.hit("col:") {
            if let Ok(c) = c.parse::<usize>() {
                self.shown = Some(c.max(1));
            }
            return;
        }
        if let Some(name) = action.hit("gate:") {
            match PALETTE.iter().find(|(label, _)| *label == name) {
                Some((_, Some(g))) => self.push(Op::One(*g, self.qubit)),
                Some((_, None)) => {
                    if self.control == self.qubit {
                        self.note = "CNOT needs a control other than its target.".to_owned();
                    } else {
                        self.push(Op::Cx(self.control, self.qubit));
                    }
                }
                None => {}
            }
            return;
        }
        match action.pressed() {
            Some("undo") => {
                if let Some(op) = self.ops.pop() {
                    self.note = format!("Took off {}.", op.short());
                }
                self.shown = None;
            }
            Some("reset") => {
                self.ops.clear();
                self.shown = None;
                self.note.clear();
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let d = depth(&self.ops);
        let gates = if self.ops.is_empty() {
            "no gates yet".to_owned()
        } else {
            format!(
                "{} ({})",
                counted(self.ops.len(), "gate", "gates"),
                self.list()
            )
        };
        let when = if d == 0 {
            "before any gate".to_owned()
        } else {
            format!("after column {} of {d}", self.column())
        };
        format!(
            "Width 3, depth {d}, {gates}; {when} the non-zero amplitudes are {}.",
            nonzero(&self.state(), 3)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let last = state_after(&self.ops, depth(&self.ops));
        all_wanted(goal, |key, want| match key {
            "kets" => even_over(&last, want),
            "depth" => is(want, depth(&self.ops) as f64),
            "depth_max" => at_most(want, depth(&self.ops) as f64),
            "gates" => is(want, self.ops.len() as f64),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn choose(id: &str, k: usize) -> Action {
        Action::Pick(id.to_owned(), k)
    }

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn same(a: &[C], b: &[C]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.near(*y))
    }

    /// The same up to one factor of length 1.
    fn same_up_to_phase(a: &[C], b: &[C]) -> bool {
        let overlap = a.iter().zip(b).fold(ZERO, |s, (x, y)| s + x.conj() * *y);
        (overlap.len() - 1.0).abs() < 1e-9
    }

    /// A few states of `n` qubits that are not special, length 1.
    fn samples(n: usize) -> Vec<Vec<C>> {
        (0..6_u64)
            .map(|k| {
                let raw: Vec<C> = (0..1_u64 << n)
                    .map(|i| {
                        let t = (k * 97 + i * 31 + 7) as f64;
                        C::new((t * 0.37).sin(), (t * 0.61).cos())
                    })
                    .collect();
                let norm = raw.iter().map(|a| a.norm_sqr()).sum::<f64>().sqrt();
                raw.into_iter().map(|a| a * (1.0 / norm)).collect()
            })
            .collect()
    }

    fn norm(s: &[C]) -> f64 {
        s.iter().map(|a| a.norm_sqr()).sum()
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("quantum.gates.{key}");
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

    /// A one-qubit state as a vector of one qubit.
    fn product(qubits: &[[C; 2]]) -> Vec<C> {
        // qubits[q] is qubit q.
        let n = qubits.len();
        (0..1_usize << n)
            .map(|i| (0..n).fold(ONE, |p, q| p * qubits[q][(i >> q) & 1]))
            .collect()
    }

    #[test]
    fn the_pair_loop_is_the_full_matrix() {
        for n in 1..=4 {
            for q in 0..n {
                for g in [One::H, One::X, One::Z, One::S, One::Sdg, One::T, One::Tdg] {
                    let m = full_matrix(n, q, g.matrix());
                    for s in samples(n) {
                        let mut by_loop = s.clone();
                        apply(&mut by_loop, q, g.matrix());
                        let by_matrix: Vec<C> = m
                            .iter()
                            .map(|row| row.iter().zip(&s).fold(ZERO, |t, (x, y)| t + *x * *y))
                            .collect();
                        assert!(same(&by_loop, &by_matrix), "{g:?} {n} {q}");
                        // Unitary: the length is kept.
                        assert!((norm(&by_loop) - 1.0).abs() < 1e-12);
                    }
                    // Non-zeros: 2 a row for H, 1 for the others.
                    let nz = m.iter().flatten().filter(|v| v.len() > 1e-12).count();
                    let per = if g == One::H { 2 } else { 1 };
                    assert_eq!(nz, per << n);
                }
                // 2ⁿ⁻¹ pairs, every index once.
                let p = pairs(n, q);
                assert_eq!(p.len(), 1 << (n - 1));
                let mut seen: Vec<usize> = p.iter().flat_map(|(a, b)| [*a, *b]).collect();
                seen.sort_unstable();
                assert_eq!(seen, (0..1 << n).collect::<Vec<_>>());
                for (a, b) in p {
                    assert_eq!(a ^ (1 << q), b);
                }
            }
        }
        // A gate on qubit q of a product state acts on that qubit alone.
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        let mut s = product(&[[ONE, ZERO], [ZERO, ONE], [r, r]]);
        apply(&mut s, 0, One::H.matrix());
        assert!(same(&s, &product(&[[r, r], [ZERO, ONE], [r, r]])));
    }

    #[test]
    fn inverses_and_controlled_gates() {
        let all = [One::H, One::X, One::Z, One::S, One::Sdg, One::T, One::Tdg];
        for g in all {
            for s in samples(2) {
                let mut t = s.clone();
                apply(&mut t, 1, g.matrix());
                apply(&mut t, 1, g.inverse().matrix());
                assert!(same(&t, &s), "{g:?}");
            }
        }
        // The inverse is the conjugate transpose.
        for g in all {
            let m = g.matrix();
            let inv = g.inverse().matrix();
            for (i, j) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                assert!(inv[i][j].near(m[j][i].conj()), "{g:?}");
            }
        }
        // H, X, Z are their own inverses; S and T are not.
        for g in [One::H, One::X, One::Z] {
            assert_eq!(g.inverse(), g);
        }
        assert_ne!(One::S.inverse(), One::S);
        // CZ is symmetric; CNOT is not.
        for s in samples(3) {
            let mut a = s.clone();
            let mut b = s.clone();
            apply_controlled(&mut a, 0, 2, One::Z.matrix());
            apply_controlled(&mut b, 2, 0, One::Z.matrix());
            assert!(same(&a, &b));
            let mut a = s.clone();
            let mut b = s.clone();
            apply_controlled(&mut a, 0, 2, One::X.matrix());
            apply_controlled(&mut b, 2, 0, One::X.matrix());
            assert!(!same(&a, &b));
            // SWAP as three CNOTs: qubits 0 and 2 exchanged.
            let mut w = s.clone();
            for (c, t) in [(0, 2), (2, 0), (0, 2)] {
                apply_controlled(&mut w, c, t, One::X.matrix());
            }
            for (i, a) in s.iter().enumerate() {
                let j = (i & 0b010) | ((i & 1) << 2) | ((i >> 2) & 1);
                assert!(w[j].near(*a));
            }
            // CNOT keeps the length too.
            assert!((norm(&a) - 1.0).abs() < 1e-12);
        }
        // Controlled pairs: half of the pairs, and the lesson's examples.
        assert_eq!(controlled_pairs(3, 0, 1), vec![(1, 3), (5, 7)]);
        assert_eq!(controlled_pairs(3, 2, 1), vec![(4, 6), (5, 7)]);
        assert_eq!(controlled_pairs(3, 1, 2), vec![(2, 6), (3, 7)]);
        for c in 0..3 {
            for t in 0..3 {
                let k = controlled_pairs(3, c, t).len();
                assert_eq!(k, if c == t { 0 } else { 2 });
            }
        }
        assert_eq!(controlled_pairs(5, 4, 0).len(), 1 << 3);
        // H then S is not S then H.
        let mut a = ground(1);
        let mut b = ground(1);
        apply(&mut a, 0, One::H.matrix());
        apply(&mut a, 0, One::S.matrix());
        apply(&mut b, 0, One::S.matrix());
        apply(&mut b, 0, One::H.matrix());
        assert!(!same_up_to_phase(&a, &b));
    }

    #[test]
    fn the_clifford_disguises_and_no_cloning() {
        let run = |gates: &[One], s: &[C]| {
            let mut t = s.to_vec();
            for g in gates {
                apply(&mut t, 0, g.matrix());
            }
            t
        };
        for s in samples(1) {
            // X = H S S H, Z = S S, S = T T.
            assert!(same(
                &run(&[One::H, One::S, One::S, One::H], &s),
                &run(&[One::X], &s)
            ));
            assert!(same(&run(&[One::S, One::S], &s), &run(&[One::Z], &s)));
            assert!(same(&run(&[One::T, One::T], &s), &run(&[One::S], &s)));
        }
        // CZ = H on the target, CNOT, H on the target.
        for s in samples(2) {
            let mut a = s.clone();
            apply_controlled(&mut a, 0, 1, One::Z.matrix());
            let mut b = s.clone();
            apply(&mut b, 1, One::H.matrix());
            apply_controlled(&mut b, 0, 1, One::X.matrix());
            apply(&mut b, 1, One::H.matrix());
            assert!(same(&a, &b));
        }
        // CNOT copies |0⟩ and |1⟩ but not |+⟩.
        let r = FRAC_1_SQRT_2;
        let mut s = ground(2);
        apply(&mut s, 0, One::H.matrix());
        apply_controlled(&mut s, 0, 1, One::X.matrix());
        assert!(even_over(&s, "00+11"));
        let copy = product(&[[C::new(r, 0.0); 2], [C::new(r, 0.0); 2]]);
        assert!(even_over(&copy, "00+01+10+11"));
        assert!(!same_up_to_phase(&s, &copy));
    }

    #[test]
    fn the_pairs_figure_reaches_its_goals() {
        let mut f = Pairs::new(&fig("qg-pairs"));
        assert!(!f.reached("state=uniform") && f.reached("state=000"));
        for q in 0..3 {
            f.act(&choose("qubit", q));
            f.act(&press("apply"));
        }
        assert!(f.reached("state=uniform&gates=3"));
        assert!(f.readout().contains("uniform"));
        assert!(f.draw().contains("0.354"));
        // H twice undoes itself.
        f.act(&press("apply"));
        assert!(!f.reached("state=uniform"));
        f.act(&press("reset"));
        // |101⟩ by X on qubits 0 and 2.
        f.act(&choose("gate", 1));
        for q in [0, 2] {
            f.act(&choose("qubit", q));
            f.act(&press("apply"));
        }
        assert!(f.reached("state=101"));
        assert_eq!(f.name(), "|101⟩");
        // The pairs drawn for qubit 2.
        f.act(&choose("qubit", 2));
        let drawn = f.draw();
        assert!(drawn.contains("(0, 4), (1, 5), (2, 6) and (3, 7)"));
        assert!(drawn.contains("q2=1") && drawn.contains("|101⟩"));
    }

    #[test]
    fn the_control_figure_reaches_its_goal() {
        let spec = fig("qg-control").set("want", "4-6,5-7");
        let mut f = Controlled::new(&spec);
        assert!(!f.reached("gate=cnot&pairs=4-6,5-7"));
        assert!(f.readout().contains("(1, 3) and (5, 7)"));
        // The tempting one: control 1, target 2.
        f.act(&choose("control", 1));
        f.act(&choose("target", 2));
        assert!(!f.reached("gate=cnot&pairs=4-6,5-7"));
        assert!(f.readout().contains("(2, 6) and (3, 7)"));
        f.act(&choose("control", 2));
        f.act(&choose("target", 1));
        assert!(f.reached("gate=cnot&pairs=4-6,5-7"));
        assert!(f.draw().contains("matches"));
        // CZ marks |110⟩ and |111⟩ both ways round.
        f.act(&choose("gate", 1));
        assert!(!f.reached("gate=cnot&pairs=4-6,5-7"));
        assert_eq!(f.flipped(), vec![6, 7]);
        f.act(&choose("control", 1));
        f.act(&choose("target", 2));
        assert_eq!(f.flipped(), vec![6, 7]);
        assert!(f.draw().contains("×(−1)"));
        // Control equal to target moves nothing.
        f.act(&choose("gate", 0));
        f.act(&choose("control", 2));
        assert!(f.moved().is_empty() && f.readout().contains("same qubit"));
    }

    #[test]
    fn the_matrix_figure_reaches_its_goal() {
        let goal = "n=19&matrix_over_tib=1&vector_fits=1";
        let mut f = Full::new(&fig("qg-matrix"));
        assert!(!f.reached(goal));
        f.act(&set("n", 18.0));
        assert_eq!(f.matrix_bytes(), TIB);
        assert!(!f.reached("matrix_over_tib=1"));
        f.act(&set("n", 19.0));
        assert!(f.reached(goal));
        assert_eq!(size(f.matrix_bytes()), "4 TiB");
        assert_eq!(size(f.vector_bytes()), "8 MiB");
        // The vector fits up to 29 qubits.
        f.act(&set("n", 29.0));
        assert!(f.reached("vector_fits=1"));
        assert_eq!(size(f.vector_bytes()), "8 GiB");
        f.act(&set("n", 30.0));
        assert!(f.reached("vector_fits=0"));
        assert_eq!(size(f.vector_bytes()), "16 GiB");
        assert_eq!(size(f.matrix_bytes()), "16 EiB");
        assert_eq!(f.vector_bytes(), 17_179_869_184);
        f.act(&set("n", 40.0));
        assert_eq!(size(f.matrix_bytes()), "16 YiB");
        assert_eq!(size(f.vector_bytes()), "16 TiB");
        assert!(f.draw().contains("too large"));
        // The pattern at n = 3.
        let mut f = Full::new(&fig("qg-matrix"));
        f.act(&set("q", 2.0));
        assert_eq!(f.draw().matches("lf-on").count(), 16);
        f.act(&choose("gate", 2));
        assert_eq!(f.draw().matches("lf-on").count(), 8);
        // q follows n down.
        f.act(&set("n", 1.0));
        assert_eq!(f.q, 0);
    }

    #[test]
    fn the_circuit_figure_builds_and_schedules() {
        let mut f = Circuit::new(&fig("qg-circuit"));
        assert!(!f.reached("kets=000+011"));
        // H q0, then CNOT control 0, target 1.
        f.act(&hit("gate:H"));
        f.act(&choose("qubit", 1));
        f.act(&choose("control", 0));
        f.act(&hit("gate:CNOT"));
        assert!(f.reached("kets=000+011&depth=2&gates=2"));
        assert!(
            f.readout()
                .contains("0.707 at 0° for |000⟩ and 0.707 at 0° for |011⟩")
        );
        // The state after column 1.
        f.act(&hit("col:1"));
        assert!(even_over(&f.state(), "000+001"));
        assert!(f.reached("kets=000+011"), "the goal reads the end");
        // The wrong control does nothing.
        let mut g = Circuit::new(&fig("qg-circuit"));
        g.act(&hit("gate:H"));
        g.act(&hit("gate:CNOT"));
        assert!(g.reached("kets=000+001"));
        // CNOT on itself is refused.
        g.act(&choose("control", 0));
        g.act(&hit("gate:CNOT"));
        assert_eq!(g.ops.len(), 2);
        g.act(&press("undo"));
        assert_eq!(g.ops.len(), 1);
        // Undo by appending inverses.
        let mut h = Circuit::new(&fig("qg-circuit"));
        for id in ["gate:H", "gate:S", "gate:T"] {
            h.act(&hit(id));
        }
        for id in ["gate:T†", "gate:S†", "gate:H"] {
            h.act(&hit(id));
        }
        assert!(same(&state_after(&h.ops, depth(&h.ops)), &ground(3)));
        // A full circuit draws within bounds.
        for _ in 0..20 {
            h.act(&hit("gate:X"));
        }
        assert_eq!(h.ops.len(), MOST_GATES);
        assert!(depth(&h.ops) <= MOST_GATES);
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = gates();
        let steps = lesson.steps.len();
        assert!((22..=25).contains(&steps), "{steps} steps");
        let questions = lesson.questions().count();
        assert_eq!(questions, 10);
        let figures: Vec<usize> = lesson
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, Step::Figure { .. }))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(figures.len(), 4);
        for at in figures {
            assert!(matches!(lesson.steps[at + 1], Step::Question(_)));
        }
        let mut run = 0;
        for s in &lesson.steps {
            run = if matches!(s, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2, "three text steps in a row");
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.ends_with("Next: states that are not products."));
        for q in lesson.questions() {
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("qg-"));
            }
        }

        // Every goal is reached by the moves its explanation names.
        let (mut f, want) = goal(&lesson, "uniform");
        for q in 0..3 {
            f.act(&choose("qubit", q));
            f.act(&press("apply"));
        }
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "match");
        f.act(&choose("control", 2));
        f.act(&choose("target", 1));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "tib");
        f.act(&set("n", 19.0));
        assert!(f.reached(&want));
        let (mut f, want) = goal(&lesson, "target");
        f.act(&hit("gate:H"));
        f.act(&choose("qubit", 1));
        f.act(&choose("control", 0));
        f.act(&hit("gate:CNOT"));
        assert!(f.reached(&want));

        // product: 0.8 × 1/√2 × 1, and the example of the text.
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        let s = product(&[[C::new(0.6, 0.0), C::new(0.8, 0.0)], [r, r], [ONE, ZERO]]);
        let (v, tol) = asked(&lesson, "product");
        assert!((s[0b011].re - v).abs() <= tol);
        assert!((s[0b011].norm_sqr() - 0.32).abs() < 1e-12);
        assert!(s[0b110].near(ZERO));
        let ex = product(&[[r, r], [ZERO, ONE]]);
        assert!(even_over(&ex, "10+11"));
        // partner: 13 with qubit 2.
        assert_eq!(asked(&lesson, "partner").0, f64::from(13_u32 ^ 4));
        assert_eq!(13_u32 ^ (1 << 1), 15);
        // uniform: 1/√8.
        assert_eq!(tidy((1.0_f64 / 8.0).sqrt(), 3), "0.354");
        // ctrlpairs: half of the 2²⁹ pairs.
        assert_eq!(asked(&lesson, "ctrlpairs").0, f64::from(1_u32 << 28));
        assert_eq!(size(16 << 29), "8 GiB");
        // inverse: the circuit then the listed order gives back the state.
        let fwd = [
            Op::One(One::H, 0),
            Op::Cx(0, 1),
            Op::One(One::S, 1),
            Op::One(One::H, 1),
        ];
        let back: Vec<Op> = fwd.iter().rev().map(|op| op.inverse()).collect();
        let Answer::Order { items, .. } = &question(&lesson, "inverse").answer else {
            panic!("inverse is an order");
        };
        let texts: Vec<String> = back.iter().map(|op| op.qasm()).collect();
        assert_eq!(items, &texts);
        for op in fwd {
            let shown = format!("`{}`", op.qasm());
            assert!(question(&lesson, "inverse").prompt.contains(&shown));
        }
        // Each neighbour pair shares a qubit and does not commute.
        let daggered: Vec<Op> = fwd.iter().map(|op| op.inverse()).collect();
        for w in back.windows(2) {
            for s in samples(2) {
                let (mut a, mut b) = (s.clone(), s.clone());
                w[0].run(&mut a);
                w[1].run(&mut a);
                w[1].run(&mut b);
                w[0].run(&mut b);
                assert!(!same(&a, &b), "{w:?}");
            }
        }
        for s in samples(3) {
            let mut t = s.clone();
            for op in fwd.iter().chain(&back) {
                op.run(&mut t);
            }
            assert!(same(&t, &s));
            // Daggering in place, without reversing, fails.
            let mut u = s.clone();
            for op in fwd.iter().chain(&daggered) {
                op.run(&mut u);
            }
            assert!(!same(&u, &s));
        }
        // The text's circuit: depth 3, 4 gates.
        let text_circuit = [
            Op::One(One::H, 0),
            Op::One(One::H, 1),
            Op::One(One::T, 1),
            Op::Cx(1, 2),
        ];
        assert_eq!(depth(&text_circuit), 3);
        // depth: the question's circuit.
        let q_circuit = [
            Op::One(One::H, 0),
            Op::One(One::H, 1),
            Op::One(One::H, 2),
            Op::Cx(0, 1),
            Op::One(One::T, 2),
            Op::Cx(1, 2),
            Op::One(One::S, 0),
        ];
        assert_eq!(asked(&lesson, "depth").0, depth(&q_circuit) as f64);
        assert_eq!(columns(&q_circuit), vec![0, 0, 0, 1, 1, 2, 2]);
        let listing: Vec<String> = q_circuit.iter().map(|op| op.qasm()).collect();
        assert!(
            question(&lesson, "depth")
                .prompt
                .contains(&listing.join("\n"))
        );
        // Solovay–Kitaev ratios.
        assert_eq!(tidy((4.0_f64 / 3.0).powf(3.97), 1), "3.1");
        assert_eq!(tidy((10.0_f64 / 9.0).powf(3.97), 1), "1.5");
        // Sizes in the text.
        assert_eq!(size(16 << 60), "16 EiB");
        assert_eq!(size(16 << 30), "16 GiB");
        assert_eq!(tidy(17_179_869_184.0 / 1e9, 1), "17.2");

        let text = words(&lesson);
        for needle in [
            "2²⁸ = 268 435 456",
            "16 × 2⁶⁰ bytes, 16 EiB",
            "at n = 19 it is 4 TiB",
            "(4/3)^3.97 ≈ 3.1",
            "1/√8 ≈ 0.354",
            "|110⟩ is index 6",
        ] {
            assert!(text.contains(needle), "{needle}");
        }
        assert_eq!(usize::from_str_radix("110", 2), Ok(6));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = gates();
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
        let specs = [
            fig("qg-pairs"),
            fig("qg-control").set("want", "4-6,5-7"),
            fig("qg-matrix"),
            fig("qg-circuit"),
        ];
        for spec in specs {
            let id = spec.id.clone();
            let mut f = figure(&spec).expect("the figure exists");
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
                        for value in [max, min, max] {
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
                        }
                    }
                }
            }
            for (label, _) in PALETTE {
                f.act(&hit(&format!("gate:{label}")));
                check(f.as_ref());
            }
            f.act(&hit("col:1"));
            check(f.as_ref());
        }
        assert!(figure(&fig("qg-nothing")).is_none());
    }
}
