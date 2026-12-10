//! Lesson 1 of the quantum course: a qubit as two amplitudes.
//!
//! Its figures: a real state as a point on a circle, moved by X, Z and H;
//! a coin and a qubit mixed side by side, with every path and its
//! weight; the Bloch sphere with the two complex amplitudes as arrows;
//! and a probability estimated from shots drawn from a fixed sequence.
//!
//! The matrices of X, Y, Z, H, S and T were checked against the API
//! documentation of Qiskit 2.6 on 9 December 2026; every amplitude,
//! angle and probability the lesson states is computed in the tests.

use std::f64::consts::FRAC_1_SQRT_2;
use std::ops::{Add, Mul, Sub};

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, grouped, slider};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![qubit()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "qb-circle" => Box::new(Circle::new(spec)),
        "qb-paths" => Box::new(Paths::new(spec)),
        "qb-sphere" => Box::new(Sphere::new(spec)),
        "qb-shots" => Box::new(Shots::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn qubit() -> Lesson {
    Lesson::new("quantum", "qubit", "A qubit, without mysticism", 25)
        .summary("Compute what reading a qubit gives from its two amplitudes, follow X, Z, H, S and T on the circle and on the Bloch sphere, explain interference as paths that cancel, and work out how many shots a wanted precision costs.")
        .text(
            r"
Three things that hold one binary choice, side by side.

A **bit**, from *How bits move*, holds 0 or 1, and reading it tells you which. Read it twice and you get the same answer.

A **probabilistic bit** is a bit you do not know yet: a coin in a closed hand. It is described by two probabilities, p₀ and p₁, that are never negative and add up to 1. The coin is heads or tails all along; the two numbers describe what you know about it.

A **qubit** is described by two numbers as well, a₀ and a₁, called **amplitudes**. They differ from probabilities in two ways. They may be negative, and later in this lesson complex. And it is the sum of their *squares* that is 1:

|a₀|² + |a₁|² = 1

Write the pair as a vector. The state (1, 0) is called |0⟩ and the state (0, 1) is called |1⟩, so every state is a₀|0⟩ + a₁|1⟩. The bracket is only a label for a vector: |0⟩ is (1, 0), nothing more.

```
bit                 0 or 1
probabilistic bit   (p₀, p₁)    p₀ + p₁ = 1, both at least 0
qubit               (a₀, a₁)    |a₀|² + |a₁|² = 1, signs and angles allowed
```
",
        )
        .text(
            r"
Reading a qubit is called a **measurement**, and it follows one rule. You get 0 with probability |a₀|² and 1 with probability |a₁|². Afterwards the qubit *is* what you read: (1, 0) after a 0, (0, 1) after a 1. A second reading gives the same answer, and the amplitudes it had before are gone.

So a measurement is a sample. As code, with `u` a number drawn evenly from [0, 1) and real amplitudes:

```rust
fn measure(a: [f64; 2], u: f64) -> (u8, [f64; 2]) {
    if u < a[0] * a[0] {
        (0, [1.0, 0.0])
    } else {
        (1, [0.0, 1.0])
    }
}
```

You will read that a qubit 'is 0 and 1 at the same time'. That misleads twice. A reading always gives exactly one of them. And the state is not a list of two answers but a pair of numbers whose signs matter, as the next pages show. The state with a₀ = a₁ = 1/√2 is as definite as |0⟩; it just gives each answer half the time when it is read.
",
        )
        .number(
            "probs",
            "A qubit has the amplitudes a₀ = 0.6 and a₁ = −0.8. What is the probability that reading it gives 1?",
            0.64,
            "",
            "|a₁|² = (−0.8)² = 0.64, and |a₀|² = 0.36: together 1, as they must be. The minus sign plays no part in this reading, because squaring removes it.

Answering 0.8 treats an amplitude as a probability. It is not one: the amplitudes here add up to −0.2, and their squares to 1. The sign comes back as soon as a gate acts before the reading.",
        )
        .hint("Square the amplitude that belongs to 1.")
        .text(
            r"
For a while, keep the amplitudes real. Then a₀² + a₁² = 1 says that the point (a₀, a₁) lies on a circle of radius 1: every state is (cos θ, sin θ) for some angle θ, and the two probabilities are the squares of its shadows on the two axes.

A **gate** changes the state. The state is a vector of two numbers, so a gate is a 2 × 2 matrix, and three of them do all the work on this circle:

```
X = | 0  1 |    Z = | 1   0 |    H = 1/√2 × | 1   1 |
    | 1  0 |        | 0  −1 |               | 1  −1 |
```

- **X** swaps the two amplitudes: |0⟩ becomes |1⟩ and |1⟩ becomes |0⟩. It is the NOT of *How bits move*. On the circle it is a mirror in the line at 45°.
- **Z** flips the sign of a₁ and leaves a₀ alone: a mirror in the horizontal axis. It leaves |0⟩ as it is and turns |1⟩ into −|1⟩.
- **H**, the Hadamard gate, is a mirror in the line at 22.5°. It takes |0⟩ to (1/√2, 1/√2) and |1⟩ to (1/√2, −1/√2). These two states have names of their own: **|+⟩** and **|−⟩**.

A gate keeps the point on the circle, so the probabilities still add up to 1. And a mirror applied twice undoes itself: X X, Z Z and H H change nothing.
",
        )
        .figure(
            fig("qb-circle"),
            "The state as a point on the circle, a₀ across and a₁ up. The dashed lines are its two amplitudes, and their squares are the probabilities on the right. Press X, Z and H and find the mirror each one is. Then try to come back to |0⟩ by a path of four gates or more.",
        )
        .goal(
            "minus",
            "Starting from |0⟩, bring the qubit to |−⟩ = (1/√2, −1/√2).",
            fig("qb-circle"),
            "state=minus",
            "Two gates do it. X then H: X makes |1⟩, and H takes |1⟩ to |−⟩. Or H then Z: H makes |+⟩, and Z flips the sign of its a₁.

The same gates in the other order fail, which is worth seeing. H then X gives X|+⟩, and swapping two equal amplitudes leaves |+⟩. Z then H gives H|0⟩ = |+⟩, because Z does nothing to |0⟩. Gates do not commute in general.

Note what the probabilities say: |+⟩ and |−⟩ both read 0 and 1 half the time each. The bars cannot tell them apart; the point on the circle can.",
        )
        .hint("Which state does H take to |−⟩? Or: what does Z do to |+⟩?")
        .text(
            r"
Applying a gate is a matrix times a vector. For H on (a₀, a₁):

a₀′ = (a₀ + a₁)/√2,    a₁′ = (a₀ − a₁)/√2

```rust
fn h(a: [f64; 2]) -> [f64; 2] {
    let r = std::f64::consts::FRAC_1_SQRT_2;
    [r * (a[0] + a[1]), r * (a[0] - a[1])]
}
```

That is a whole simulator for one qubit and one gate. On |+⟩ it gives ((1/√2 + 1/√2)/√2, (1/√2 − 1/√2)/√2) = (1, 0): H turns |+⟩ back into |0⟩. The next lesson shows that a simulator of many qubits runs these same two lines on pairs of amplitudes, again and again.
",
        )
        .about(
            "afterh",
            "A qubit has the real amplitudes a₀ = 0.6 and a₁ = 0.8. You apply H. What is a₁ afterwards, to three decimals?",
            -0.141,
            0.001,
            "",
            "a₁′ = (0.6 − 0.8)/√2 = −0.2 × 0.7071 = −0.141, and a₀′ = (0.6 + 0.8)/√2 = 1.4 × 0.7071 = 0.990.

Before H, a reading gave 1 with probability 0.64. After it, with 0.02, and 0 with 0.98. The point was at about 53° on the circle; H mirrors it in the line at 22.5° to about −8°, just below the axis and close to |0⟩. The minus sign is part of the answer: it is where the point is.",
        )
        .hint("a₁′ = (a₀ − a₁)/√2.")
        .text(
            r"
Now the difference from a coin. Take a coin showing 0 and **mix** it: toss it, so that it shows 0 or 1 with probability ½ each. Mix it again, and it is still ½ and ½. A mixed coin stays mixed.

Take a qubit in |0⟩ and apply H, the qubit's counterpart of a toss. It reads 0 or 1 with probability ½ each, like the coin. Apply H again and it reads 0 every time.

To see why, follow the **paths**. H takes a value to 0 with amplitude 1/√2 and to 1 with amplitude 1/√2, except from 1 to 1, where the amplitude is −1/√2: those are the four entries of its matrix. The amplitude of a path is the product of the amplitudes along it, and the amplitude of an outcome is the *sum* over the paths that end in it:

```
path         coin   qubit
0 → 0 → 0    ¼      +½   (1/√2 × 1/√2)
0 → 1 → 0    ¼      +½   (1/√2 × 1/√2)
0 → 0 → 1    ¼      +½   (1/√2 × 1/√2)
0 → 1 → 1    ¼      −½   (1/√2 × −1/√2)

ends in 0    ½      +½ + ½ = 1   probability 1
ends in 1    ½      +½ − ½ = 0   probability 0
```

The coin adds probabilities, which are never negative, so its paths can only pile up. The qubit adds amplitudes, and two paths with opposite signs cancel. That is **interference**. Lesson 5 shows algorithms arranged to do exactly this: the paths to wrong answers cancel and the paths to the right one add up.
",
        )
        .figure(
            fig("qb-paths"),
            "A coin and a qubit side by side, both starting at 0. Mix tosses the coin and applies H to the qubit; Turn over flips the coin and applies X; Flip the sign leaves the coin alone and applies Z. Every path is listed with its probability for the coin and its amplitude for the qubit, and the sums are at the bottom.",
        )
        .goal(
            "certain1",
            "After exactly two mixes the coin reads 1 with probability ½, whatever else you do. Make the qubit read 1 with certainty after exactly two mixes.",
            fig("qb-paths"),
            "mixes=2&qubit_p1=1",
            "One way is Mix, Flip the sign, Mix: H, Z, H. The sign flip turns over the sign of every path that passes through 1. The two paths to 0 now carry +½ and −½ and cancel, and the two paths to 1 carry +½ and +½ and add up to 1. Turn over before the two mixes, or after them, works as well.

Do the same to the coin and it reads 1 half the time after every one of these. A coin has no sign to flip, and its paths only add, so nothing done between two tosses can make it certain.",
        )
        .hint("Two mixes alone give 0 for certain. Which move turns over the sign of the paths through 1?")
        .text(
            r"
|+⟩ and |−⟩ differ only in the sign of a₁. Read either and you get 0 or 1 half the time each, so no number of readings of copies of |+⟩ looks different from the same number of readings of |−⟩. Yet after one H, |+⟩ reads 0 every time and |−⟩ reads 1 every time.

The sign was invisible to a measurement and decisive for the next gate. That is the general case. A measurement shows you only |a₀|² and |a₁|²; a gate before it mixes the amplitudes, signs and all, so that what you read depends on them. Choosing the gate before a measurement is choosing what you ask the qubit.
",
        )
        .choice(
            "sign",
            "You are handed one qubit, prepared either as |+⟩ or as |−⟩. Which procedure tells you which, with certainty?",
            &[
                "Measure it once: 0 means |+⟩",
                "Measure it many times and compare the counts of 0 and 1",
                "Apply H, then measure: 0 means |+⟩ and 1 means |−⟩",
                "Apply Z, then measure: Z flips the sign, so the reading changes",
            ],
            2,
            "H takes |+⟩ to |0⟩ and |−⟩ to |1⟩, as the paths showed, so one reading after H settles it.

Measuring at once gives 0 or 1 with probability ½ from either state. Measuring many times does not help: after the first reading the qubit is |0⟩ or |1⟩ and the sign is gone, and even with many copies the counts are ½ and ½ for both. Z turns |+⟩ into |−⟩ and back. That changes the sign but not the squares, so the reading is still ½ and ½.",
        )
        .text(
            r"
So far the amplitudes were real: a length and a sign. In general an amplitude is a **complex number**, and one picture of it is enough: an arrow in the plane, with a **length** and an **angle**. A positive real number points at 0°, a negative one at 180°. The angle is the amplitude's **phase**, and the probability is its length squared.

e^{iφ} is the arrow of length 1 at angle φ: read it as 'a turn by φ'. Multiplying two complex numbers multiplies their lengths and adds their angles, so multiplying an amplitude by e^{iφ} turns it by φ and keeps its length. i is a quarter turn, e^{i·90°}; −1 is a half turn; and i × i = −1.

Two gates turn the phase of a₁ and leave a₀ alone:

```
S = | 1  0 |    T = | 1  0        |
    | 0  i |        | 0  e^{iπ/4} |
```

π/4 is 45° in radians. S turns a₁ by a quarter turn, 90°, and T by an eighth, 45°. So T T = S, and S S = Z: two quarter turns are the half turn that flips the sign. One more gate swaps the amplitudes like X and also turns them, the new a₀ by −90° and the new a₁ by +90°:

```
Y = | 0  −i |
    | i   0 |
```

These are the matrices that Qiskit's documentation (version 2.6) gives for these gates.
",
        )
        .text(
            r"
Turn both amplitudes by the same angle and nothing you can measure changes, now or after any gate: every gate is a matrix, so the common turn rides along to the end, and the reading squares it away. Such a turn is a **global phase**, and two states that differ only by one are the same state: −|0⟩ is |0⟩. A turn of a₁ against a₀ is a **relative phase**, and it is real: it is what makes |−⟩ differ from |+⟩.

Drop the global phase by turning a₀ to angle 0. Two numbers are left: how the length is shared between the amplitudes, and the angle of a₁. Every state can be written

cos(θ/2)|0⟩ + e^{iφ} sin(θ/2)|1⟩,  θ from 0° to 180°, φ from 0° up to 360°

and θ and φ are the two angles of a point on a sphere, the **Bloch sphere**. |0⟩ is the north pole and |1⟩ the south pole. The height of the point gives the probabilities: P(0) = cos²(θ/2). On the equator both readings are equally likely, and φ says where: |+⟩ at 0°, **|+i⟩** = (|0⟩ + i|1⟩)/√2 at 90°, |−⟩ at 180°, |−i⟩ at 270°. The half angle is why |0⟩ and |1⟩, at right angles as vectors, sit at opposite poles.

Every one-qubit gate is a rotation of this sphere. X, Y and Z are half turns about the x, y and z axes. H is a half turn about the axis halfway between x and z, which swaps the poles with |+⟩ and |−⟩. S and T are a quarter and an eighth turn about z. The sphere is a map of *one* qubit: two qubits are not two spheres, as lesson 3 shows.
",
        )
        .figure(
            fig("qb-sphere"),
            "The Bloch sphere seen from a little above, with the state's point (hollow when it is behind the sphere). On the right, the two amplitudes as arrows with their lengths, angles and probabilities. Press the gates under the drawing. Turn both by 90° multiplies both amplitudes by i: watch both arrows turn while the point stays. Pin a point, then look for another point with the same probabilities.",
        )
        .goal(
            "plusi",
            "From |0⟩, bring the point to |+i⟩ = (|0⟩ + i|1⟩)/√2, on the equator at φ = 90°.",
            fig("qb-sphere"),
            "state=plusi",
            "H then S. H takes the north pole to |+⟩ on the equator; S turns it a quarter turn about the z axis, to φ = 90°. T twice in place of S does the same.

S first does nothing you can see: |0⟩ lies on the z axis, which a turn about z leaves where it is, and S changes only a₁, which is 0. Y on |+⟩ fails too: Y is a half turn about the y axis, and it takes |+⟩ to |−⟩.",
        )
        .hint("First get to the equator, then turn about the z axis.")
        .number(
            "phase",
            "A qubit is in |+⟩. You apply S, then T. What is the angle of a₁ now, in degrees from 0 to 360?",
            135.0,
            "°",
            "S turns a₁ by 90° and T by 45° more: 135°. a₀ is untouched at 0°, so the point is on the equator at φ = 135°, between |+i⟩ and |−⟩.

The probabilities are still ½ and ½: a phase gate never changes them. It changes only what a later gate makes of the amplitudes, as the sign did for |+⟩ and |−⟩.",
        )
        .with(fig("qb-sphere").set("start", "plus"))
        .multi(
            "global",
            "Which pairs are the same state, giving the same results in every experiment you could run (any gates, then a reading)?",
            &[
                "|0⟩ and −|0⟩",
                "|+⟩ and |−⟩",
                "(|0⟩ + |1⟩)/√2 and (i|0⟩ + i|1⟩)/√2",
                "|+⟩ and |+i⟩",
                "(|0⟩ − i|1⟩)/√2 and (i|0⟩ + |1⟩)/√2",
            ],
            &[0, 2, 4],
            "The first, third and fifth pairs differ by a global phase. −|0⟩ is |0⟩ turned by 180°. In the third pair the second state is the first times i. In the fifth, (i|0⟩ + |1⟩)/√2 = i × (|0⟩ − i|1⟩)/√2, since i × (−i) = 1. A common turn rides through every gate and is squared away by the reading.

|+⟩ and |−⟩ differ by a relative phase of 180°, and H tells them apart. |+⟩ and |+i⟩ also read ½ and ½, but they sit 90° apart on the equator: after H, |+⟩ reads 0 every time and |+i⟩ only half the time.",
        )
        .hint("Can you get the second state of the pair by multiplying the whole first state by one number of length 1?")
        .text(
            r"
A simulator hands you the amplitudes. A real device does not. You run the circuit, read the qubits and get one result, a **shot**; then you run it again. Everything you learn about the amplitudes comes from counting shots.

Estimating a probability p from N shots is the problem of *Where the time goes*, in *Performance engineering*, where a profiler's samples estimated a function's share of the time. Each shot reads 1 with probability p, independently, so the estimate, the count of ones divided by N, has the **standard error**

SE = √(p(1 − p)/N)

It shrinks with √N, not with N. For p = 0.5, 100 shots give an SE of 0.05, and 10 000 shots give 0.005. Each further decimal of the estimate costs a hundred times the shots.
",
        )
        .figure(
            fig("qb-shots"),
            "A qubit that reads 1 with probability p, read N times. The shots are drawn from a fixed sequence of pseudo-random numbers, the same each time, so a setting always gives the same counts. The line is the estimate after each number of shots; the shaded funnel is p ± one standard error, narrowing as √N grows.",
        )
        .goal(
            "fewest",
            "Set p to 0.2, and find the fewest shots (the slider moves in hundreds) at which the standard error is 0.01 or less.",
            fig("qb-shots"),
            "p1=0.2&se_max=0.01&shots_max=1600",
            "√(0.2 × 0.8 / N) ≤ 0.01 needs N ≥ 0.16 / 0.0001 = 1 600. At 1 500 shots the SE is 0.0103.

At p = 0.5 the same precision needs 2 500 shots: p(1 − p) is largest at ½, so a qubit that reads each value half the time is the hardest to pin down. And the SE is the typical size of the error, not the error of one run: the fixed sequence at 1 600 shots lands a little off p by its own luck, as a real device would.",
        )
        .hint("Solve √(p(1 − p)/N) = 0.01 for N with p = 0.2.")
        .number(
            "shots",
            "You want the probability of an outcome that is near 0.5 to within a standard error of 0.001. How many shots does that take?",
            250_000.0,
            "shots",
            "N = p(1 − p)/SE² = 0.25 / 0.000001 = 250 000. For an SE of 0.01 it took 2 500: one more decimal, a hundred times the shots.

Every quantity a device reports, a probability, a fidelity, an expectation value, is estimated this way, and the bill grows with the square of the precision you want.",
        )
        .hint("Solve SE = √(p(1 − p)/N) for N.")
        .text(
            r"
What is a qubit, physically? Any system with two levels that can be kept isolated from everything around it, so that its amplitudes survive, and can still be steered from outside, so that gates can be applied. Two energy levels of a small superconducting circuit, the spin of an electron, two levels of a trapped ion or of a neutral atom, and photons have all been used. Isolation and control pull against each other: every wire that steers the qubit is also a way in for noise. Lesson 6 takes the kinds one by one, with their numbers and sources.
",
        )
        .text(
            r"
**What you can do now**

- Give the probabilities of a reading from two amplitudes, real or complex, and the state after it.
- Apply X, Z and H to a real state by hand or in a few lines of Rust, and say which mirror of the circle each is.
- Explain interference as paths whose amplitudes add or cancel, and why a coin cannot do it.
- Tell a global phase, which changes nothing, from a relative phase, which a later gate can reveal.
- Place a state on the Bloch sphere from θ and φ, and follow X, Y, Z, H, S and T as rotations of it.
- Work out the shots a wanted standard error costs.

Next: more than one qubit, and gates between them.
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

    /// A turn by `degrees`: e^{i·degrees}, length 1.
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
        if a > 360.0 - 1e-9 { 0.0 } else { a }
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

/// One qubit: the amplitudes of 0 and of 1.
type Qubit = [C; 2];

/// The gates of this lesson.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    X,
    Y,
    Z,
    H,
    S,
    T,
}

const GATES: [Gate; 6] = [Gate::X, Gate::Y, Gate::Z, Gate::H, Gate::S, Gate::T];

impl Gate {
    fn name(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::H => "H",
            Self::S => "S",
            Self::T => "T",
        }
    }

    /// The matrix, as Qiskit 2.6's documentation gives it.
    fn matrix(self) -> [[C; 2]; 2] {
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        match self {
            Self::X => [[ZERO, ONE], [ONE, ZERO]],
            Self::Y => [[ZERO, I * -1.0], [I, ZERO]],
            Self::Z => [[ONE, ZERO], [ZERO, ONE * -1.0]],
            Self::H => [[r, r], [r, r * -1.0]],
            Self::S => [[ONE, ZERO], [ZERO, I]],
            Self::T => [[ONE, ZERO], [ZERO, C::turn(45.0)]],
        }
    }

    /// The gate applied to a state: a matrix times a vector.
    fn apply(self, a: Qubit) -> Qubit {
        let m = self.matrix();
        [
            m[0][0] * a[0] + m[0][1] * a[1],
            m[1][0] * a[0] + m[1][1] * a[1],
        ]
    }
}

/// A gate on a real state.
type RealGate = fn([f64; 2]) -> [f64; 2];

/// X on a real state.
fn x(a: [f64; 2]) -> [f64; 2] {
    [a[1], a[0]]
}

/// Z on a real state.
fn z(a: [f64; 2]) -> [f64; 2] {
    [a[0], -a[1]]
}

/// H on a real state, as the lesson writes it.
fn h(a: [f64; 2]) -> [f64; 2] {
    let r = std::f64::consts::FRAC_1_SQRT_2;
    [r * (a[0] + a[1]), r * (a[0] - a[1])]
}

/// One reading of a real state, as the lesson writes it: `u` is drawn
/// evenly from [0, 1).
fn measure(a: [f64; 2], u: f64) -> (u8, [f64; 2]) {
    if u < a[0] * a[0] {
        (0, [1.0, 0.0])
    } else {
        (1, [0.0, 1.0])
    }
}

/// The point of a state on the Bloch sphere: (x, y, z).
fn bloch(a: Qubit) -> [f64; 3] {
    let c = a[0].conj() * a[1];
    [2.0 * c.re, 2.0 * c.im, a[0].norm_sqr() - a[1].norm_sqr()]
}

/// θ and φ of a state, in degrees. φ is 0 at the poles, where it does
/// not matter.
fn angles(a: Qubit) -> (f64, f64) {
    let [x, y, z] = bloch(a);
    let theta = z.clamp(-1.0, 1.0).acos().to_degrees();
    let phi = if x.hypot(y) < 1e-9 {
        0.0
    } else {
        C::new(x, y).angle()
    };
    (theta, phi)
}

/// The six named points of the sphere: goal key, label, place.
const POINTS: [(&str, &str, [f64; 3]); 6] = [
    ("zero", "|0⟩", [0.0, 0.0, 1.0]),
    ("one", "|1⟩", [0.0, 0.0, -1.0]),
    ("plus", "|+⟩", [1.0, 0.0, 0.0]),
    ("minus", "|−⟩", [-1.0, 0.0, 0.0]),
    ("plusi", "|+i⟩", [0.0, 1.0, 0.0]),
    ("minusi", "|−i⟩", [0.0, -1.0, 0.0]),
];

/// Which named point `p` is, if any.
fn named(p: [f64; 3]) -> Option<usize> {
    POINTS.iter().position(|(_, _, q)| {
        (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6 && (p[2] - q[2]).abs() < 1e-6
    })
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

/// An amplitude with its sign always written: "+0.5", "−0.354".
fn signed(value: f64) -> String {
    let text = tidy(value, 3);
    if text.starts_with('−') {
        text
    } else {
        format!("+{text}")
    }
}

/// An angle in degrees: "135°".
fn degrees(value: f64) -> String {
    format!("{}°", tidy(value, 1))
}

/// A fixed scramble of 64 bits (SplitMix64): the figures' only source
/// of disorder, the same on every run.
fn mix(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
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

// A real state on the circle.

/// The eight points X, Z and H reach from |0⟩, every 45° from 0°: goal
/// key and label.
const RING: [(&str, &str); 8] = [
    ("zero", "|0⟩"),
    ("plus", "|+⟩"),
    ("one", "|1⟩"),
    ("neg_minus", "−|−⟩"),
    ("neg_zero", "−|0⟩"),
    ("neg_plus", "−|+⟩"),
    ("neg_one", "−|1⟩"),
    ("minus", "|−⟩"),
];

/// Which of [`RING`] the real state `a` is.
fn on_ring(a: [f64; 2]) -> Option<usize> {
    (0..RING.len()).find(|k| {
        let t = (*k as f64 * 45.0).to_radians();
        (a[0] - t.cos()).abs() < 1e-9 && (a[1] - t.sin()).abs() < 1e-9
    })
}

/// A real state as a point on the circle, moved by X, Z and H.
#[derive(Clone, Debug)]
pub struct Circle {
    start: [f64; 2],
    a: [f64; 2],
    /// The gates applied since the start, first to last.
    gates: Vec<&'static str>,
}

/// The most gates a figure keeps.
const MOST_GATES: usize = 60;

impl Circle {
    /// Starts at (`a0`, `a1`), made length 1; at |0⟩ by default.
    pub fn new(spec: &FigureSpec) -> Self {
        let (a0, a1) = (spec.number("a0", 1.0), spec.number("a1", 0.0));
        let n = a0.hypot(a1);
        let start = if n.is_finite() && n > 1e-12 {
            [a0 / n, a1 / n]
        } else {
            [1.0, 0.0]
        };
        Self {
            start,
            a: start,
            gates: Vec::new(),
        }
    }

    fn name(&self) -> Option<&'static str> {
        on_ring(self.a).map(|k| RING[k].1)
    }
}

impl Figure for Circle {
    fn size(&self) -> (u32, u32) {
        (400, 276)
    }

    fn draw(&self) -> String {
        const CX: f64 = 130.0;
        const CY: f64 = 146.0;
        const R: f64 = 90.0;
        let mut svg = Svg::new();
        svg.text((8.0, 16.0), "lf-small lf-muted", "a₀ across, a₁ up");
        svg.line((CX - R - 8.0, CY), (CX + R + 8.0, CY), "lf-rule");
        svg.line((CX, CY - R - 8.0), (CX, CY + R + 8.0), "lf-rule");
        svg.circle((CX, CY), R, "lf-line lf-none");
        for (k, (_, label)) in RING.iter().enumerate() {
            let t = (k as f64 * 45.0).to_radians();
            svg.circle((CX + R * t.cos(), CY - R * t.sin()), 2.5, "lf-dot");
            svg.text(
                (CX + (R + 18.0) * t.cos(), CY - (R + 18.0) * t.sin() + 4.0),
                "lf-mid lf-small",
                label,
            );
        }
        let (px, py) = (CX + R * self.a[0], CY - R * self.a[1]);
        svg.line((px, py), (px, CY), "lf-accent-line lf-thin lf-dash");
        svg.line((px, py), (CX, py), "lf-accent-line lf-thin lf-dash");
        if self.a[0].hypot(self.a[1]) > 0.0 {
            svg.arrow((CX, CY), (px, py), "lf-accent-line");
        }
        svg.circle((px, py), 5.0, "lf-on");

        const X0: f64 = 262.0;
        const BAR: f64 = 128.0;
        svg.text((X0, 40.0), "", &format!("a₀ = {}", tidy(self.a[0], 3)));
        svg.text((X0, 60.0), "", &format!("a₁ = {}", tidy(self.a[1], 3)));
        for (i, (y, label)) in [(92.0, "P(0) = a₀²"), (128.0, "P(1) = a₁²")]
            .into_iter()
            .enumerate()
        {
            let p = self.a[i] * self.a[i];
            svg.text((X0, y), "lf-small", &format!("{label} = {}", tidy(p, 3)));
            svg.rect((X0, y + 6.0, BAR, 10.0), 2.0, "lf-box");
            if p > 1e-9 {
                svg.rect((X0, y + 6.0, BAR * p, 10.0), 2.0, "lf-on");
            }
        }
        svg.text((X0, 172.0), "lf-small lf-muted", "the state");
        svg.text(
            (X0, 190.0),
            "lf-bold",
            self.name().unwrap_or("between the named points"),
        );
        svg.text((X0, 222.0), "lf-small lf-muted", "gates, first to last");
        let shown = if self.gates.is_empty() {
            "none yet".to_owned()
        } else if self.gates.len() > 10 {
            format!("… {}", self.gates[self.gates.len() - 10..].join(" "))
        } else {
            self.gates.join(" ")
        };
        svg.text((X0, 240.0), "lf-mono lf-small", &shown);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("x", "X", true),
            button("z", "Z", true),
            button("h", "H", true),
            button("reset", "Reset", !self.gates.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        let (gate, name): (RealGate, &'static str) = match action.pressed() {
            Some("x") => (x, "X"),
            Some("z") => (z, "Z"),
            Some("h") => (h, "H"),
            Some("reset") => {
                self.a = self.start;
                self.gates.clear();
                return;
            }
            _ => return,
        };
        self.a = gate(self.a);
        if self.gates.len() < MOST_GATES {
            self.gates.push(name);
        }
    }

    fn readout(&self) -> String {
        let state = match self.name() {
            Some(name) => format!("The state is {name}"),
            None => "The state is not one of the eight named points".to_owned(),
        };
        let gates = if self.gates.is_empty() {
            "with no gate applied yet".to_owned()
        } else {
            format!(
                "after {} ({})",
                counted(self.gates.len(), "gate", "gates"),
                self.gates.join(", ")
            )
        };
        format!(
            "{state}: a₀ = {} and a₁ = {}, so a reading gives 0 with probability {} and 1 with probability {}, {gates}.",
            tidy(self.a[0], 3),
            tidy(self.a[1], 3),
            tidy(self.a[0] * self.a[0], 3),
            tidy(self.a[1] * self.a[1], 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" => on_ring(self.a).is_some_and(|k| RING[k].0 == want),
            "gates" => is(want, self.gates.len() as f64),
            "gates_min" => at_least(want, self.gates.len() as f64),
            _ => false,
        })
    }
}

// A coin and a qubit, mixed side by side.

/// What can be done to both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Move {
    /// The coin is tossed; the qubit gets H.
    Mix,
    /// The coin is turned over; the qubit gets X.
    Over,
    /// The coin is left alone; the qubit gets Z.
    Sign,
}

impl Move {
    fn word(self) -> &'static str {
        match self {
            Self::Mix => "mix",
            Self::Over => "turn over",
            Self::Sign => "flip the sign",
        }
    }
}

/// The most moves, and the most mixes among them.
const MOST_MOVES: usize = 5;
const MOST_MIXES: usize = 3;

/// One path: the value after each move, the coin's probability of it
/// and the qubit's amplitude of it.
#[derive(Clone, Debug, PartialEq)]
struct Path {
    values: Vec<u8>,
    coin: f64,
    amp: f64,
}

/// Every path from `start` through `moves`.
fn paths(start: u8, moves: &[Move]) -> Vec<Path> {
    let r = FRAC_1_SQRT_2;
    let mut all = vec![Path {
        values: vec![start],
        coin: 1.0,
        amp: 1.0,
    }];
    for m in moves {
        all = all
            .into_iter()
            .flat_map(|p| {
                let last = p.values.last().copied().unwrap_or(0);
                let next: Vec<(u8, f64, f64)> = match m {
                    Move::Mix => vec![(0, 0.5, r), (1, 0.5, if last == 1 { -r } else { r })],
                    Move::Over => vec![(1 - last, 1.0, 1.0)],
                    Move::Sign => vec![(last, 1.0, if last == 1 { -1.0 } else { 1.0 })],
                };
                next.into_iter().map(move |(v, coin, amp)| {
                    let mut values = p.values.clone();
                    values.push(v);
                    Path {
                        values,
                        coin: p.coin * coin,
                        amp: p.amp * amp,
                    }
                })
            })
            .collect();
    }
    all
}

/// A coin and a qubit given the same moves, with every path summed.
#[derive(Clone, Debug)]
pub struct Paths {
    start: u8,
    moves: Vec<Move>,
}

impl Paths {
    /// `start` 0 or 1, and `moves` as letters: m (mix), o (turn over),
    /// s (flip the sign).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            start: u8::from(spec.whole("start", 0) == 1),
            moves: Vec::new(),
        };
        for c in spec.text("moves", "").chars() {
            match c {
                'm' => f.push(Move::Mix),
                'o' => f.push(Move::Over),
                's' => f.push(Move::Sign),
                _ => {}
            }
        }
        f
    }

    fn mixes(&self) -> usize {
        self.moves.iter().filter(|m| **m == Move::Mix).count()
    }

    fn push(&mut self, m: Move) {
        if self.moves.len() < MOST_MOVES && (m != Move::Mix || self.mixes() < MOST_MIXES) {
            self.moves.push(m);
        }
    }

    fn paths(&self) -> Vec<Path> {
        paths(self.start, &self.moves)
    }

    /// The paths that end in `v`.
    fn ending(&self, v: u8) -> Vec<Path> {
        self.paths()
            .into_iter()
            .filter(|p| p.values.last() == Some(&v))
            .collect()
    }

    fn coin(&self, v: u8) -> f64 {
        self.ending(v).iter().map(|p| p.coin).sum()
    }

    fn amp(&self, v: u8) -> f64 {
        self.ending(v).iter().map(|p| p.amp).sum()
    }

    fn qubit(&self, v: u8) -> f64 {
        self.amp(v).powi(2)
    }

    fn sum_line(&self, v: u8) -> (String, String) {
        let ends = self.ending(v);
        if ends.is_empty() {
            return (
                format!("Ends in {v}. Coin: no path, 0."),
                format!("Qubit: no path, so P({v}) = 0."),
            );
        }
        let coins: Vec<String> = ends.iter().map(|p| tidy(p.coin, 3)).collect();
        let mut amps = String::new();
        for (i, p) in ends.iter().enumerate() {
            let s = signed(p.amp);
            if i == 0 {
                amps.push_str(&s);
            } else {
                let (sign, rest) = s.split_at(s.chars().next().map_or(0, char::len_utf8));
                amps.push_str(&format!(" {sign} {rest}"));
            }
        }
        let coin = if ends.len() == 1 {
            format!("Ends in {v}. Coin: {}.", tidy(self.coin(v), 3))
        } else {
            format!(
                "Ends in {v}. Coin: {} = {}.",
                coins.join(" + "),
                tidy(self.coin(v), 3)
            )
        };
        let qubit = format!(
            "Qubit: {amps} = {}, so P({v}) = {}.",
            tidy(self.amp(v), 3),
            tidy(self.qubit(v), 3)
        );
        (coin, qubit)
    }

    fn list(&self) -> String {
        self.moves
            .iter()
            .map(|m| m.word())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl Figure for Paths {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let head = if self.moves.is_empty() {
            format!("Start at {}, no moves yet.", self.start)
        } else {
            format!("Start at {}, then: {}.", self.start, self.list())
        };
        svg.text((8.0, 16.0), "lf-small", &head);
        svg.text(
            (8.0, 40.0),
            "lf-small lf-muted",
            "path: the value after each move",
        );
        svg.text((280.0, 40.0), "lf-end lf-small lf-muted", "coin");
        svg.text((392.0, 40.0), "lf-end lf-small lf-muted", "qubit");
        for (i, p) in self.paths().iter().enumerate() {
            let y = 60.0 + 18.0 * i as f64;
            let path = p
                .values
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(" → ");
            svg.text((8.0, y), "lf-mono lf-small", &path);
            svg.text((280.0, y), "lf-end lf-mono lf-small", &tidy(p.coin, 3));
            let class = if p.amp < 0.0 {
                "lf-end lf-mono lf-small lf-bad"
            } else {
                "lf-end lf-mono lf-small"
            };
            svg.text((392.0, y), class, &signed(p.amp));
        }
        svg.line((8.0, 196.0), (392.0, 196.0), "lf-rule");
        for (v, y) in [(0_u8, 214.0), (1, 254.0)] {
            let (coin, qubit) = self.sum_line(v);
            svg.text((8.0, y), "lf-small", &coin);
            svg.text((8.0, y + 18.0), "lf-small", &qubit);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let room = self.moves.len() < MOST_MOVES;
        vec![
            button("mix", "Mix", room && self.mixes() < MOST_MIXES),
            button("over", "Turn over", room),
            button("sign", "Flip the sign", room),
            button("reset", "Reset", !self.moves.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("mix") => self.push(Move::Mix),
            Some("over") => self.push(Move::Over),
            Some("sign") => self.push(Move::Sign),
            Some("reset") => self.moves.clear(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let after = if self.moves.is_empty() {
            "with no moves yet".to_owned()
        } else {
            format!("after {}", self.list())
        };
        format!(
            "From {}, {after}, the coin reads 1 with probability {} and the qubit with probability {}; the qubit's {} add up to {} for 0 and {} for 1.",
            self.start,
            tidy(self.coin(1), 3),
            tidy(self.qubit(1), 3),
            counted(self.paths().len(), "path", "paths"),
            tidy(self.amp(0), 3),
            tidy(self.amp(1), 3),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "mixes" => is(want, self.mixes() as f64),
            "qubit_p1" => is(want, self.qubit(1)),
            "qubit_p0" => is(want, self.qubit(0)),
            "coin_p1" => is(want, self.coin(1)),
            "moves_max" => at_most(want, self.moves.len() as f64),
            _ => false,
        })
    }
}

// The Bloch sphere.

/// Where a point of the sphere lands in the drawing: across, up, and
/// towards the viewer. The view is from 30° round from the x axis and
/// 20° above the equator.
fn project([x, y, z]: [f64; 3]) -> (f64, f64, f64) {
    let (sa, ca) = 30_f64.to_radians().sin_cos();
    let (se, ce) = 20_f64.to_radians().sin_cos();
    let across = -x * sa + y * ca;
    let level = x * ca + y * sa;
    let up = z * ce - level * se;
    let near = level * ce + z * se;
    (across, up, near)
}

/// One qubit on the Bloch sphere, moved by the six gates.
#[derive(Clone, Debug)]
pub struct Sphere {
    start: Qubit,
    a: Qubit,
    /// What was done since the start, first to last.
    done: Vec<&'static str>,
    pinned: Option<Qubit>,
}

impl Sphere {
    /// `start`: a name of [`POINTS`] among zero, one, plus; |0⟩ by default.
    pub fn new(spec: &FigureSpec) -> Self {
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        let start = match spec.text("start", "zero") {
            "one" => [ZERO, ONE],
            "plus" => [r, r],
            _ => [ONE, ZERO],
        };
        Self {
            start,
            a: start,
            done: Vec::new(),
            pinned: None,
        }
    }

    fn gate(&mut self, g: Gate) {
        self.a = g.apply(self.a);
        if self.done.len() < MOST_GATES {
            self.done.push(g.name());
        }
    }

    fn point(&self) -> [f64; 3] {
        bloch(self.a)
    }

    /// The pin and the point differ but read alike.
    fn same_probs(&self) -> bool {
        self.pinned.is_some_and(|pin| {
            let (p, q) = (bloch(pin), self.point());
            let apart = (p[0] - q[0]).hypot(p[1] - q[1]).hypot(p[2] - q[2]);
            (p[2] - q[2]).abs() < 1e-9 && apart > 0.1
        })
    }

    fn name(&self) -> Option<&'static str> {
        named(self.point()).map(|k| POINTS[k].1)
    }
}

impl Figure for Sphere {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        const CX: f64 = 108.0;
        const CY: f64 = 132.0;
        const R: f64 = 86.0;
        let mut svg = Svg::new();
        let at = |p: [f64; 3], k: f64| {
            let (u, v, _) = project(p);
            (CX + k * R * u, CY - k * R * v)
        };
        svg.circle((CX, CY), R, "lf-line lf-none");
        // The equator, dashed where it is behind.
        let steps = 48;
        for s in 0..steps {
            let t = |s: i32| f64::from(s) * 360.0 / f64::from(steps);
            let p = |deg: f64| {
                let r = deg.to_radians();
                [r.cos(), r.sin(), 0.0]
            };
            let (a, b) = (p(t(s)), p(t(s + 1)));
            let (_, _, near) = project(p(t(s) + 180.0 / f64::from(steps)));
            let class = if near < 0.0 {
                "lf-rule lf-dash"
            } else {
                "lf-rule"
            };
            svg.line(at(a, 1.0), at(b, 1.0), class);
        }
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            let back = [-axis[0], -axis[1], -axis[2]];
            svg.line(at(back, 1.0), at(axis, 1.0), "lf-rule lf-dash");
        }
        for (_, label, p) in POINTS {
            svg.circle(at(p, 1.0), 2.5, "lf-dot");
            let (lx, ly) = at(p, 1.2);
            svg.text((lx, ly + 4.0), "lf-mid lf-small", label);
        }
        if let Some(pin) = self.pinned {
            let (px, py) = at(bloch(pin), 1.0);
            svg.circle((px, py), 7.0, "lf-soft lf-chosen");
            svg.text((px + 10.0, py - 6.0), "lf-small lf-muted", "pin");
        }
        let point = self.point();
        let (_, _, near) = project(point);
        let (px, py) = at(point, 1.0);
        if (px - CX).hypot(py - CY) > 8.0 {
            svg.arrow((CX, CY), (px, py), "lf-accent-line");
        }
        svg.circle((px, py), 6.0, if near < -1e-9 { "lf-box" } else { "lf-on" });

        // The amplitudes as arrows.
        const X0: f64 = 215.0;
        const DIAL: f64 = 26.0;
        for (i, cy) in [(0_usize, 52.0), (1, 128.0)] {
            let amp = self.a[i];
            let cx = X0 + DIAL + 2.0;
            svg.circle((cx, cy), DIAL, "lf-box");
            svg.line((cx, cy), (cx + DIAL, cy), "lf-rule");
            let len = amp.len();
            if len > 0.05 {
                let t = amp.angle().to_radians();
                let tip = (cx + DIAL * len * t.cos(), cy - DIAL * len * t.sin());
                svg.arrow((cx, cy), tip, "lf-accent-line");
            } else {
                svg.circle((cx, cy), 2.5, "lf-dot");
            }
            let tx = X0 + 2.0 * DIAL + 10.0;
            let sub = if i == 0 { "₀" } else { "₁" };
            svg.text(
                (tx, cy - 12.0),
                "lf-small",
                &format!("a{sub}: length {}", tidy(len, 3)),
            );
            let angle = if len < 1e-9 {
                "angle: none".to_owned()
            } else {
                format!("angle {}", degrees(amp.angle()))
            };
            svg.text((tx, cy + 4.0), "lf-small", &angle);
            svg.text(
                (tx, cy + 20.0),
                "lf-small",
                &format!("P({i}) = {}", tidy(amp.norm_sqr(), 3)),
            );
        }
        let (theta, phi) = angles(self.a);
        svg.text(
            (X0, 184.0),
            "lf-small",
            &format!("θ = {}, φ = {}", degrees(theta), degrees(phi)),
        );
        svg.text(
            (X0, 202.0),
            "lf-small",
            &format!(
                "the point: {}",
                self.name().unwrap_or("between named points")
            ),
        );
        if near < -1e-9 {
            svg.text(
                (X0, 220.0),
                "lf-small lf-muted",
                "behind the sphere (hollow)",
            );
        }
        let shown = if self.done.is_empty() {
            "nothing yet".to_owned()
        } else if self.done.len() > 8 {
            format!("… {}", self.done[self.done.len() - 8..].join(" "))
        } else {
            self.done.join(" ")
        };
        svg.text((X0, 238.0), "lf-small lf-muted", &format!("done: {shown}"));
        for (k, g) in GATES.iter().enumerate() {
            let x0 = 8.0 + 65.0 * k as f64;
            svg.hit(
                &format!("gate:{}", g.name()),
                &format!("Apply {}", g.name()),
                |s| {
                    s.rect((x0, 266.0, 58.0, 32.0), 6.0, "lf-bit");
                    s.text((x0 + 29.0, 287.0), "lf-mid lf-bold", g.name());
                },
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("turn", "Turn both by 90°", true),
            button("pin", "Pin this point", true),
            button(
                "reset",
                "Reset",
                !self.done.is_empty() || self.pinned.is_some(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(name) = action.hit("gate:") {
            if let Some(g) = GATES.iter().find(|g| g.name() == name) {
                self.gate(*g);
            }
            return;
        }
        match action.pressed() {
            Some("turn") => {
                self.a = [self.a[0] * I, self.a[1] * I];
                if self.done.len() < MOST_GATES {
                    self.done.push("×i");
                }
            }
            Some("pin") => self.pinned = Some(self.a),
            Some("reset") => {
                self.a = self.start;
                self.done.clear();
                self.pinned = None;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (theta, phi) = angles(self.a);
        let place = match self.name() {
            Some(name) => format!(" ({name})"),
            None => String::new(),
        };
        let arrow = |amp: C| {
            if amp.len() < 1e-9 {
                "length 0".to_owned()
            } else {
                format!(
                    "length {} at angle {}",
                    tidy(amp.len(), 3),
                    degrees(amp.angle())
                )
            }
        };
        let mut said = format!(
            "The point is at θ = {} and φ = {}{place}: a₀ has {}, a₁ has {}, so a reading gives 0 with probability {} and 1 with probability {}.",
            degrees(theta),
            degrees(phi),
            arrow(self.a[0]),
            arrow(self.a[1]),
            tidy(self.a[0].norm_sqr(), 3),
            tidy(self.a[1].norm_sqr(), 3),
        );
        if let Some(pin) = self.pinned {
            let (t, p) = angles(pin);
            said.push_str(&format!(
                " The pin is at θ = {} and φ = {}{}.",
                degrees(t),
                degrees(p),
                if self.same_probs() {
                    ", a different point with the same probabilities"
                } else {
                    ""
                }
            ));
        }
        said
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "state" => named(self.point()).is_some_and(|k| POINTS[k].0 == want),
            "same_probs" => (want == "1") == self.same_probs(),
            "phase1" => self.a[1].len() > 1e-9 && is(want, self.a[1].angle()),
            "gates_min" => at_least(want, self.done.len() as f64),
            _ => false,
        })
    }
}

// Shots.

/// The seed of the shots.
const SHOT_SEED: u64 = 0x5107_5EED;
/// The most shots the slider offers.
const MOST_SHOTS: u32 = 20_000;

/// The `i`th number of the fixed sequence, evenly in [0, 1).
fn uniform(i: u64) -> f64 {
    (mix(SHOT_SEED.wrapping_add(i)) >> 11) as f64 / (1_u64 << 53) as f64
}

/// A count with its noun, the count grouped: "1 600 shots".
fn many(n: u32, one: &str, more: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { more }
    )
}

/// The standard error of an estimate of `p` from `n` shots.
fn standard_error(p: f64, n: u32) -> f64 {
    (p * (1.0 - p) / f64::from(n)).sqrt()
}

/// A qubit read again and again, and the probability of 1 estimated
/// from the counts.
#[derive(Clone, Debug)]
pub struct Shots {
    /// The probability of 1, in twentieths.
    twentieths: u32,
    shots: u32,
}

impl Shots {
    /// `p1` (in steps of 0.05) and `shots` (in hundreds).
    pub fn new(spec: &FigureSpec) -> Self {
        let mut f = Self {
            twentieths: 10,
            shots: 100,
        };
        f.set_p(spec.number("p1", 0.5));
        f.set_shots(spec.number("shots", 100.0));
        f
    }

    fn set_p(&mut self, p: f64) {
        if p.is_finite() {
            self.twentieths = (p * 20.0).round().clamp(0.0, 20.0) as u32;
        }
    }

    fn set_shots(&mut self, n: f64) {
        if n.is_finite() {
            let hundreds = (n / 100.0).round().clamp(1.0, f64::from(MOST_SHOTS / 100));
            self.shots = hundreds as u32 * 100;
        }
    }

    fn p(&self) -> f64 {
        f64::from(self.twentieths) / 20.0
    }

    fn state(&self) -> [f64; 2] {
        let p = self.p();
        [(1.0 - p).sqrt(), p.sqrt()]
    }

    /// Ones among the first `n` shots.
    fn ones(&self, n: u32) -> u32 {
        let a = self.state();
        (0..u64::from(n))
            .filter(|i| measure(a, uniform(*i)).0 == 1)
            .count() as u32
    }

    fn estimate(&self) -> f64 {
        f64::from(self.ones(self.shots)) / f64::from(self.shots)
    }

    fn se(&self) -> f64 {
        standard_error(self.p(), self.shots)
    }
}

impl Figure for Shots {
    fn size(&self) -> (u32, u32) {
        (400, 288)
    }

    fn draw(&self) -> String {
        const X0: f64 = 44.0;
        const X1: f64 = 388.0;
        const Y0: f64 = 28.0;
        const Y1: f64 = 178.0;
        const HALF: f64 = 0.25;
        let mut svg = Svg::new();
        let p = self.p();
        let mid = p.clamp(HALF, 1.0 - HALF);
        let top_log = f64::from(MOST_SHOTS).log10();
        let xs = |n: f64| X0 + (X1 - X0) * (n.log10() - 1.0) / (top_log - 1.0);
        let ys = |v: f64| {
            let y = (Y0 + Y1) / 2.0 - (v - mid) / HALF * (Y1 - Y0) / 2.0;
            y.clamp(Y0, Y1)
        };
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            "estimate against shots (log scale); shaded: p ± 1 SE",
        );
        svg.rect((X0, Y0, X1 - X0, Y1 - Y0), 0.0, "lf-box");
        // The funnel.
        let marks: Vec<f64> = (0..=60)
            .map(|k| 10_f64.powf(1.0 + f64::from(k) * (top_log - 1.0) / 60.0))
            .collect();
        let mut d = String::new();
        for (k, n) in marks.iter().enumerate() {
            let se = (p * (1.0 - p) / n).sqrt();
            let c = if k == 0 { 'M' } else { 'L' };
            d.push_str(&format!("{c}{:.1} {:.1} ", xs(*n), ys(p + se)));
        }
        for n in marks.iter().rev() {
            let se = (p * (1.0 - p) / n).sqrt();
            d.push_str(&format!("L{:.1} {:.1} ", xs(*n), ys(p - se)));
        }
        d.push('Z');
        svg.path(&d, "lf-soft");
        svg.line((X0, ys(p)), (X1, ys(p)), "lf-line lf-thin");
        for v in [mid - HALF, mid, mid + HALF] {
            svg.text((X0 - 4.0, ys(v) + 4.0), "lf-end lf-tiny", &tidy(v, 2));
        }
        for n in [10_u32, 100, 1000, 10_000] {
            let x = xs(f64::from(n));
            svg.line((x, Y1), (x, Y1 + 4.0), "lf-rule");
            svg.text((x, Y1 + 14.0), "lf-mid lf-tiny", &grouped(u128::from(n)));
        }
        // The running estimate, from 10 shots on.
        let a = self.state();
        let mut ones = 0_u32;
        let mut checks = marks.iter().map(|n| n.round() as u32).peekable();
        let mut line = String::new();
        for i in 0..self.shots {
            if measure(a, uniform(u64::from(i))).0 == 1 {
                ones += 1;
            }
            let n = i + 1;
            let mut due = false;
            while checks.peek().is_some_and(|c| *c <= n) {
                due |= checks.next() == Some(n);
            }
            if due || n == self.shots {
                let c = if line.is_empty() { 'M' } else { 'L' };
                let v = f64::from(ones) / f64::from(n);
                line.push_str(&format!("{c}{:.1} {:.1} ", xs(f64::from(n)), ys(v)));
            }
        }
        svg.path(&line, "lf-accent-line lf-none");
        let x = xs(f64::from(self.shots));
        svg.line((x, Y0), (x, Y1), "lf-rule lf-dash");
        svg.circle((x, ys(self.estimate())), 4.0, "lf-on");

        let estimate = self.estimate();
        svg.text(
            (8.0, 214.0),
            "lf-small",
            &format!(
                "true p = {}; estimate = {} / {} = {}",
                tidy(p, 2),
                grouped(u128::from(self.ones(self.shots))),
                grouped(u128::from(self.shots)),
                tidy(estimate, 4)
            ),
        );
        svg.text(
            (8.0, 234.0),
            "lf-small",
            &format!("standard error √(p(1 − p)/N) = {}", tidy(self.se(), 4)),
        );
        let off = if self.se() > 0.0 {
            format!(
                "the estimate is {} standard errors from p",
                tidy((estimate - p).abs() / self.se(), 2)
            )
        } else {
            "every shot reads the same: the estimate is exact".to_owned()
        };
        svg.text((8.0, 254.0), "lf-small", &off);
        svg.text(
            (8.0, 274.0),
            "lf-small lf-muted",
            &format!(
                "a tenth of this SE would take {} shots",
                grouped(u128::from(self.shots) * 100)
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "p1",
                "Probability of 1",
                (0.0, 1.0, 0.05),
                self.p(),
                tidy(self.p(), 2),
            ),
            slider(
                "shots",
                "Shots",
                (100.0, f64::from(MOST_SHOTS), 100.0),
                f64::from(self.shots),
                grouped(u128::from(self.shots)),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(p) = action.set("p1") {
            self.set_p(p);
        }
        if let Some(n) = action.set("shots") {
            self.set_shots(n);
        }
    }

    fn readout(&self) -> String {
        let estimate = self.estimate();
        let off = if self.se() > 0.0 {
            format!(
                ", and the estimate is {} standard errors from the true value",
                tidy((estimate - self.p()).abs() / self.se(), 2)
            )
        } else {
            ", and since every shot reads the same the estimate is exact".to_owned()
        };
        format!(
            "With p = {} and {} the fixed sequence gives {}, an estimate of {}; the standard error is {}{off}.",
            tidy(self.p(), 2),
            many(self.shots, "shot", "shots"),
            many(self.ones(self.shots), "one", "ones"),
            tidy(estimate, 4),
            tidy(self.se(), 4),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p1" => is(want, self.p()),
            "shots" => is(want, f64::from(self.shots)),
            "shots_max" => at_most(want, f64::from(self.shots)),
            "se_max" => at_most(want, self.se()),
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

    fn set(id: &str, value: f64) -> Action {
        Action::Set(id.to_owned(), value)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    fn same(a: Qubit, b: Qubit) -> bool {
        (0..2).all(|i| close(a[i].re, b[i].re) && close(a[i].im, b[i].im))
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("quantum.qubit.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    fn tolerance(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { tolerance, .. } => *tolerance,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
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

    fn real(a: [f64; 2]) -> Qubit {
        [C::new(a[0], 0.0), C::new(a[1], 0.0)]
    }

    /// A few states that are not special, to test gates on.
    fn samples() -> Vec<Qubit> {
        let mut out = Vec::new();
        for k in 0..12_u64 {
            let t = 180.0 * uniform(k);
            let p = 360.0 * uniform(k + 100);
            let g = 360.0 * uniform(k + 200);
            let (s, c) = (t / 2.0).to_radians().sin_cos();
            out.push([C::turn(g) * c, C::turn(g + p) * s]);
        }
        out
    }

    /// `v` turned by `degrees` about the unit `axis` (right hand).
    fn rotate(v: [f64; 3], axis: [f64; 3], degrees: f64) -> [f64; 3] {
        let (s, c) = degrees.to_radians().sin_cos();
        let dot = axis[0] * v[0] + axis[1] * v[1] + axis[2] * v[2];
        let cross = [
            axis[1] * v[2] - axis[2] * v[1],
            axis[2] * v[0] - axis[0] * v[2],
            axis[0] * v[1] - axis[1] * v[0],
        ];
        [0_usize, 1, 2].map(|i| v[i] * c + cross[i] * s + axis[i] * dot * (1.0 - c))
    }

    #[test]
    fn the_gates_are_the_matrices_and_keep_length() {
        for g in GATES {
            for a in samples() {
                let b = g.apply(a);
                let n = b[0].norm_sqr() + b[1].norm_sqr();
                assert!((n - 1.0).abs() < 1e-12, "{g:?}");
            }
        }
        let twice = |g: Gate, h: Gate, a: Qubit| h.apply(g.apply(a));
        for a in samples() {
            // Mirrors undo themselves; T T = S and S S = Z.
            for g in [Gate::X, Gate::Y, Gate::Z, Gate::H] {
                assert!(same(twice(g, g, a), a), "{g:?}");
            }
            assert!(same(twice(Gate::T, Gate::T, a), Gate::S.apply(a)));
            assert!(same(twice(Gate::S, Gate::S, a), Gate::Z.apply(a)));
        }
        // The real helpers are the complex gates on real states.
        for k in 0..8 {
            let t = (f64::from(k) * 37.0 + 11.0).to_radians();
            let a = [t.cos(), t.sin()];
            assert!(same(real(x(a)), Gate::X.apply(real(a))));
            assert!(same(real(z(a)), Gate::Z.apply(real(a))));
            assert!(same(real(h(a)), Gate::H.apply(real(a))));
        }
        // Each real gate is a mirror in the line at an angle: X at 45°,
        // Z at 0°, H at 22.5°.
        for (gate, line) in [(x as RealGate, 45.0), (z, 0.0), (h, 22.5)] {
            for k in 0..8 {
                let t = f64::from(k) * 41.0 + 3.0;
                let a = [t.to_radians().cos(), t.to_radians().sin()];
                let m = (2.0 * line - t).to_radians();
                let b = gate(a);
                assert!(close(b[0], m.cos()) && close(b[1], m.sin()), "{line}");
            }
        }
    }

    #[test]
    fn the_named_states_are_where_the_lesson_says() {
        let r = FRAC_1_SQRT_2;
        let zero = [1.0, 0.0];
        let one = [0.0, 1.0];
        let plus = [r, r];
        let minus = [r, -r];
        assert!(same(real(h(zero)), real(plus)));
        assert!(same(real(h(one)), real(minus)));
        assert!(same(real(h(plus)), real(zero)));
        assert!(same(real(h(minus)), real(one)));
        // X leaves |+⟩, Z leaves |0⟩.
        assert!(same(real(x(plus)), real(plus)));
        assert!(same(real(z(zero)), real(zero)));
        assert!(same(real(z(one)), real([0.0, -1.0])));
        // The ring: 0°, 45°, ... 315°.
        assert_eq!(on_ring(zero), Some(0));
        assert_eq!(on_ring(plus), Some(1));
        assert_eq!(on_ring(minus), Some(7));
        assert_eq!(on_ring([-r, r]), Some(3));
        // On the sphere.
        let ri = C::new(0.0, r);
        let rr = C::new(r, 0.0);
        for (state, key) in [
            ([ONE, ZERO], "zero"),
            ([ZERO, ONE], "one"),
            ([rr, rr], "plus"),
            ([rr, rr * -1.0], "minus"),
            ([rr, ri], "plusi"),
            ([rr, ri * -1.0], "minusi"),
        ] {
            let k = named(bloch(state)).expect("a named point");
            assert_eq!(POINTS[k].0, key);
        }
        // φ of |+⟩, |+i⟩, |−⟩, |−i⟩.
        let phis: Vec<f64> = [[rr, rr], [rr, ri], [rr, rr * -1.0], [rr, ri * -1.0]]
            .iter()
            .map(|s| angles(*s).1.round())
            .collect();
        assert_eq!(phis, [0.0, 90.0, 180.0, 270.0]);
    }

    #[test]
    fn the_sphere_is_theta_and_phi_and_gates_turn_it() {
        // cos(θ/2)|0⟩ + e^{iφ} sin(θ/2)|1⟩ gives back the state, up to a
        // global phase, and P(0) = cos²(θ/2).
        for a in samples() {
            let (theta, phi) = angles(a);
            let (s, c) = (theta / 2.0).to_radians().sin_cos();
            let back = [C::new(c, 0.0), C::turn(phi) * s];
            let g = C::turn(a[0].angle());
            let turned = [back[0] * g, back[1] * g];
            for i in 0..2 {
                assert!((turned[i].re - a[i].re).abs() < 1e-9);
                assert!((turned[i].im - a[i].im).abs() < 1e-9);
            }
            assert!((c * c - a[0].norm_sqr()).abs() < 1e-12);
            // A global turn moves no point.
            let b = bloch([a[0] * I, a[1] * I]);
            let p = bloch(a);
            assert!((0..3).all(|i| (b[i] - p[i]).abs() < 1e-12));
        }
        // X, Y, Z: half turns about their axes; H: about (x + z)/√2; S
        // and T: a quarter and an eighth turn about z.
        let r = FRAC_1_SQRT_2;
        let turns = [
            (Gate::X, [1.0, 0.0, 0.0], 180.0),
            (Gate::Y, [0.0, 1.0, 0.0], 180.0),
            (Gate::Z, [0.0, 0.0, 1.0], 180.0),
            (Gate::H, [r, 0.0, r], 180.0),
            (Gate::S, [0.0, 0.0, 1.0], 90.0),
            (Gate::T, [0.0, 0.0, 1.0], 45.0),
        ];
        for (g, axis, angle) in turns {
            for a in samples() {
                let want = rotate(bloch(a), axis, angle);
                let have = bloch(g.apply(a));
                assert!((0..3).all(|i| (want[i] - have[i]).abs() < 1e-12), "{g:?}");
            }
        }
    }

    #[test]
    fn measuring_gives_what_the_squares_say() {
        let a = [0.6, -0.8];
        let n = 100_000_u64;
        let ones = (0..n).filter(|i| measure(a, uniform(*i)).0 == 1).count() as f64;
        assert!((ones / n as f64 - 0.64).abs() < 0.005);
        // Afterwards the qubit is what was read.
        assert_eq!(measure(a, 0.1), (0, [1.0, 0.0]));
        assert_eq!(measure(a, 0.9), (1, [0.0, 1.0]));
        assert_eq!(measure([1.0, 0.0], 0.999_999), (0, [1.0, 0.0]));
    }

    #[test]
    fn the_circle_reaches_its_goals() {
        let mut f = Circle::new(&fig("qb-circle"));
        assert!(!f.reached("state=minus") && f.reached("state=zero&gates=0"));
        for id in ["x", "h"] {
            f.act(&press(id));
        }
        assert!(f.reached("state=minus"));
        assert!(f.readout().contains("|−⟩") && f.readout().contains("−0.707"));
        let mut f = Circle::new(&fig("qb-circle"));
        f.act(&press("h"));
        f.act(&press("z"));
        assert!(f.reached("state=minus"));
        // The wrong orders.
        let mut f = Circle::new(&fig("qb-circle"));
        f.act(&press("h"));
        f.act(&press("x"));
        assert!(f.reached("state=plus"));
        // Back to |0⟩ by four gates.
        let mut f = Circle::new(&fig("qb-circle"));
        assert!(!f.reached("state=zero&gates_min=4"));
        for id in ["h", "z", "h", "x"] {
            f.act(&press(id));
        }
        assert!(f.reached("state=zero&gates_min=4"));
        // H Z H is X: the other way to |1⟩.
        let mut f = Circle::new(&fig("qb-circle"));
        for id in ["h", "z", "h"] {
            f.act(&press(id));
        }
        assert!(f.reached("state=one"));
        // −|0⟩ is reached and named.
        let mut f = Circle::new(&fig("qb-circle"));
        for id in ["x", "z", "x"] {
            f.act(&press(id));
        }
        assert!(f.reached("state=neg_zero"));
        f.act(&press("reset"));
        assert!(f.reached("state=zero&gates=0"));
        // A start from parameters, made length 1.
        let f = Circle::new(&fig("qb-circle").set("a0", 3).set("a1", 4));
        assert!(close(f.a[0], 0.6) && close(f.a[1], 0.8));
        assert!(f.name().is_none());
        let drawn = f.draw();
        for label in ["|0⟩", "|+⟩", "|−⟩", "−|0⟩", "P(1) = a₁² = 0.64", "a₀ = 0.6"]
        {
            assert!(drawn.contains(label), "{label}");
        }
    }

    #[test]
    fn the_paths_sum_to_the_matrices() {
        // Every sequence of up to five moves with at most three mixes,
        // from 0 and from 1: the sums of the paths are the amplitudes the
        // matrices give, and the coin's are the probabilities a stochastic
        // matrix gives.
        let all = [Move::Mix, Move::Over, Move::Sign];
        for length in 0..=MOST_MOVES {
            for code in 0..3_usize.pow(length as u32) {
                let moves: Vec<Move> = (0..length)
                    .map(|i| all[code / 3_usize.pow(i as u32) % 3])
                    .collect();
                if moves.iter().filter(|m| **m == Move::Mix).count() > MOST_MIXES {
                    continue;
                }
                for start in [0_u8, 1] {
                    let mut a = if start == 0 { [1.0, 0.0] } else { [0.0, 1.0] };
                    let mut coin = a;
                    for m in &moves {
                        match m {
                            Move::Mix => {
                                a = h(a);
                                coin = [0.5 * (coin[0] + coin[1]); 2];
                            }
                            Move::Over => {
                                a = x(a);
                                coin = [coin[1], coin[0]];
                            }
                            Move::Sign => a = z(a),
                        }
                    }
                    let f = Paths {
                        start,
                        moves: moves.clone(),
                    };
                    for v in [0_u8, 1] {
                        assert!(close(f.amp(v), a[v as usize]), "{moves:?}");
                        assert!(close(f.coin(v), coin[v as usize]), "{moves:?}");
                    }
                    assert_eq!(f.paths().len(), 1 << f.mixes());
                }
            }
        }
    }

    #[test]
    fn the_paths_figure_reaches_its_goal() {
        let mut f = Paths::new(&fig("qb-paths"));
        assert!(!f.reached("mixes=2&qubit_p1=1"));
        f.act(&press("mix"));
        f.act(&press("mix"));
        // H H: certain 0; the coin ½.
        assert!(f.reached("mixes=2&qubit_p0=1&coin_p1=0.5"));
        assert!(!f.reached("mixes=2&qubit_p1=1"));
        // The table of the lesson: +½, +½, +½, −½.
        let amps: Vec<f64> = f.paths().iter().map(|p| p.amp).collect();
        assert!(
            amps.iter()
                .zip([0.5, 0.5, 0.5, -0.5])
                .all(|(a, b)| close(*a, b))
        );
        let drawn = f.draw();
        assert!(
            drawn.contains("Qubit: +0.5 + 0.5 = 1, so P(0) = 1."),
            "{drawn}"
        );
        assert!(
            drawn.contains("Qubit: +0.5 − 0.5 = 0, so P(1) = 0."),
            "{drawn}"
        );
        assert!(drawn.contains("Coin: 0.25 + 0.25 = 0.5."));
        // Mix, sign, mix.
        let mut f = Paths::new(&fig("qb-paths"));
        for id in ["mix", "sign", "mix"] {
            f.act(&press(id));
        }
        assert!(f.reached("mixes=2&qubit_p1=1&coin_p1=0.5"));
        let to_one: Vec<f64> = f.ending(1).iter().map(|p| p.amp).collect();
        assert!(to_one.iter().all(|a| close(*a, 0.5)));
        let to_zero: Vec<f64> = f.ending(0).iter().map(|p| p.amp).collect();
        assert!(close(to_zero[0], 0.5) && close(to_zero[1], -0.5));
        // Turn over first, or last.
        for moves in ["omm", "mmo"] {
            let f = Paths::new(&fig("qb-paths").set("moves", moves));
            assert!(f.reached("mixes=2&qubit_p1=1&coin_p1=0.5"), "{moves}");
        }
        // No more than three mixes or five moves.
        let mut f = Paths::new(&fig("qb-paths"));
        for _ in 0..6 {
            f.act(&press("mix"));
        }
        assert_eq!(f.mixes(), 3);
        assert_eq!(f.paths().len(), 8);
        for _ in 0..4 {
            f.act(&press("sign"));
        }
        assert_eq!(f.moves.len(), MOST_MOVES);
        assert!(f.readout().ends_with('.'));
        f.act(&press("reset"));
        assert!(f.moves.is_empty());
    }

    #[test]
    fn the_sphere_reaches_its_goals() {
        let mut f = Sphere::new(&fig("qb-sphere"));
        assert!(!f.reached("state=plusi"));
        f.act(&hit("gate:H"));
        f.act(&hit("gate:S"));
        assert!(f.reached("state=plusi"));
        assert!(f.readout().contains("φ = 90°"));
        // T twice does the same; S first does nothing visible.
        let mut f = Sphere::new(&fig("qb-sphere"));
        for g in ["S", "H", "T", "T"] {
            f.act(&hit(&format!("gate:{g}")));
        }
        assert!(f.reached("state=plusi"));
        // Y on |+⟩ gives |−⟩.
        let mut f = Sphere::new(&fig("qb-sphere").set("start", "plus"));
        f.act(&hit("gate:Y"));
        assert!(f.reached("state=minus"));
        // S then T from |+⟩: a₁ at 135°, probabilities unchanged.
        let mut f = Sphere::new(&fig("qb-sphere").set("start", "plus"));
        assert!(!f.reached("phase1=135"));
        f.act(&hit("gate:S"));
        f.act(&hit("gate:T"));
        assert!(f.reached("phase1=135"));
        assert!(close(f.a[1].norm_sqr(), 0.5));
        assert!((angles(f.a).1 - 135.0).abs() < 1e-9);
        // The turn moves both arrows by 90° and leaves the point.
        let before = f.point();
        f.act(&press("turn"));
        assert!((f.a[0].angle() - 90.0).abs() < 1e-9);
        assert!((f.a[1].angle() - 225.0).abs() < 1e-9);
        assert!((0..3).all(|i| (f.point()[i] - before[i]).abs() < 1e-12));
        // Two points with the same probabilities.
        let mut f = Sphere::new(&fig("qb-sphere"));
        assert!(!f.reached("same_probs=1"));
        f.act(&hit("gate:H"));
        f.act(&press("pin"));
        assert!(!f.reached("same_probs=1"));
        f.act(&press("turn"));
        assert!(
            !f.reached("same_probs=1"),
            "a global turn is the same point"
        );
        f.act(&hit("gate:S"));
        assert!(f.reached("same_probs=1"));
        assert!(f.readout().contains("same probabilities"));
        f.act(&press("reset"));
        assert!(f.reached("state=zero") && f.pinned.is_none());
        // The drawing holds the gates to press and the six names.
        let drawn = f.draw();
        for g in GATES {
            assert!(drawn.contains(&format!(r#"data-hit="gate:{}""#, g.name())));
        }
        for (_, label, _) in POINTS {
            assert!(drawn.contains(label), "{label}");
        }
        // Behind the sphere: |−⟩ is on the far side of this view.
        let mut f = Sphere::new(&fig("qb-sphere").set("start", "one"));
        f.act(&hit("gate:H"));
        assert!(f.reached("state=minus"));
        assert!(f.draw().contains("behind the sphere"));
    }

    #[test]
    fn the_view_is_a_rotation() {
        // Lengths are kept, so the sphere's outline is the circle drawn.
        for p in [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [0.6, 0.0, 0.8],
        ] {
            let (u, v, w) = project(p);
            assert!(((u * u + v * v + w * w) - 1.0).abs() < 1e-12);
        }
        // x comes towards the viewer, down and to the left.
        let (u, v, w) = project([1.0, 0.0, 0.0]);
        assert!(u < 0.0 && v < 0.0 && w > 0.0);
    }

    #[test]
    fn shots_estimate_with_the_standard_error() {
        // The lesson's numbers.
        assert!(close(standard_error(0.5, 100), 0.05));
        assert!(close(standard_error(0.5, 10_000), 0.005));
        assert!(close(standard_error(0.5, 2_500), 0.01));
        assert!((standard_error(0.2, 1_600) - 0.01).abs() < 1e-15);
        assert!(standard_error(0.2, 1_500) > 0.01);
        assert_eq!(tidy(standard_error(0.2, 1_500), 4), "0.0103");
        assert!((0.25_f64 / 0.001_f64.powi(2) - 250_000.0).abs() < 1e-6);
        // The spread of the fixed sequence's estimates is the standard
        // error: 400 batches of 400 shots at p = 0.2.
        let a = [0.8_f64.sqrt(), 0.2_f64.sqrt()];
        let estimates: Vec<f64> = (0..400_u64)
            .map(|b| {
                let ones = (0..400_u64)
                    .filter(|i| measure(a, uniform(b * 400 + i)).0 == 1)
                    .count();
                ones as f64 / 400.0
            })
            .collect();
        let mean = estimates.iter().sum::<f64>() / 400.0;
        let sd = (estimates.iter().map(|e| (e - mean).powi(2)).sum::<f64>() / 399.0).sqrt();
        let se = standard_error(0.2, 400);
        assert!((mean - 0.2).abs() < 0.005, "{mean}");
        assert!((sd / se - 1.0).abs() < 0.1, "{sd} against {se}");
    }

    #[test]
    fn the_shots_figure_reaches_its_goal() {
        let mut f = Shots::new(&fig("qb-shots"));
        let want = "p1=0.2&se_max=0.01&shots_max=1600";
        assert!(!f.reached(want));
        f.act(&set("p1", 0.2));
        f.act(&set("shots", 1500.0));
        assert!(!f.reached(want));
        f.act(&set("shots", 1600.0));
        assert!(f.reached(want));
        f.act(&set("shots", 1700.0));
        assert!(!f.reached(want));
        // At 1 600 shots the estimate is near, not on, 0.2.
        f.act(&set("shots", 1600.0));
        let e = f.estimate();
        assert!(
            (e - 0.2).abs() < 3.0 * f.se() && (e - 0.2).abs() > 1e-9,
            "{e}"
        );
        let said = f.readout().replace('\u{202f}', " ");
        assert!(said.contains("1 600 shots"), "{said}");
        // At p = 0.5, 2 500.
        f.act(&set("p1", 0.5));
        f.act(&set("shots", 2500.0));
        assert!(f.reached("se_max=0.01"));
        f.act(&set("shots", 2400.0));
        assert!(!f.reached("se_max=0.01"));
        // Certain outcomes.
        f.act(&set("p1", 1.0));
        assert_eq!(f.ones(f.shots), f.shots);
        assert!(f.readout().contains("exact"));
        f.act(&set("p1", 0.0));
        assert_eq!(f.ones(f.shots), 0);
        assert!(f.draw().contains("every shot reads the same"));
    }

    #[test]
    fn the_lesson_has_its_shape_and_its_numbers() {
        let lesson = qubit();
        assert_eq!(lesson.id, "quantum.qubit");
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
        assert_eq!(figures, ["qb-circle", "qb-paths", "qb-sphere", "qb-shots"]);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert_eq!((goals, numbers), (4, 4));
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
        assert!(body.ends_with("Next: more than one qubit, and gates between them."));
        for q in lesson.questions() {
            assert!(q.id.starts_with("quantum.qubit."));
            if let Some(spec) = &q.figure {
                assert!(spec.id.starts_with("qb-"));
            }
        }

        // Every goal is reached by the moves its explanation names.
        let moves: [(&str, &[&str]); 4] = [
            ("minus", &["x", "h"]),
            ("certain1", &["mix", "sign", "mix"]),
            ("plusi", &["gate:H", "gate:S"]),
            ("fewest", &[]),
        ];
        for (key, presses) in moves {
            let (mut f, want) = goal(&lesson, key);
            assert!(!f.reached(&want), "{key}");
            for p in presses {
                f.act(&if p.starts_with("gate:") {
                    hit(p)
                } else {
                    press(p)
                });
            }
            if key == "fewest" {
                f.act(&set("p1", 0.2));
                f.act(&set("shots", 1600.0));
            }
            assert!(f.reached(&want), "{key}");
        }

        // probs: (−0.8)².
        assert!(close(asked(&lesson, "probs"), 0.64));
        // afterh: (0.6 − 0.8)/√2.
        let after = h([0.6, 0.8]);
        assert!((asked(&lesson, "afterh") - after[1]).abs() <= tolerance(&lesson, "afterh"));
        assert_eq!(tidy(after[1], 3), "−0.141");
        assert_eq!(tidy(after[0], 3), "0.99");
        assert!(close(after[0] * after[0], 0.98) && close(after[1] * after[1], 0.02));
        // The point at about 53°, mirrored to about −8°.
        assert_eq!(0.8_f64.atan2(0.6).to_degrees().round(), 53.0);
        assert_eq!(after[1].atan2(after[0]).to_degrees().round(), -8.0);
        // phase: S then T on |+⟩.
        let r = C::new(FRAC_1_SQRT_2, 0.0);
        let st = Gate::T.apply(Gate::S.apply([r, r]));
        assert!((st[1].angle() - asked(&lesson, "phase")).abs() < 1e-9);
        assert!(close(st[0].angle(), 0.0));
        // global: the pairs that differ by one factor of length 1.
        let Answer::Multi { options, correct } = &question(&lesson, "global").answer else {
            panic!("global is a multi");
        };
        assert_eq!(options.len(), 5);
        let ri = C::new(0.0, FRAC_1_SQRT_2);
        let pairs: [(Qubit, Qubit); 5] = [
            ([ONE, ZERO], [ONE * -1.0, ZERO]),
            ([r, r], [r, r * -1.0]),
            ([r, r], [ri, ri]),
            ([r, r], [r, ri]),
            ([r, ri * -1.0], [ri, r]),
        ];
        let global: Vec<usize> = (0..5)
            .filter(|k| {
                let (a, b) = pairs[*k];
                // b = f·a with |f| = 1, f being the overlap of a and b.
                let f = b[0] * a[0].conj() + b[1] * a[1].conj();
                (f.len() - 1.0).abs() < 1e-9 && same([a[0] * f, a[1] * f], b)
            })
            .collect();
        assert_eq!(&global, correct);
        // H tells |+⟩ from |+i⟩: 1 against ½.
        assert!(close(Gate::H.apply([r, r])[0].norm_sqr(), 1.0));
        assert!(close(Gate::H.apply([r, ri])[0].norm_sqr(), 0.5));
        // shots: 0.25 / 0.001².
        assert!((asked(&lesson, "shots") - 0.25 / 1e-6).abs() < 1e-6);
        // sign: the right option is the one with H.
        let Answer::Choice { options, correct } = &question(&lesson, "sign").answer else {
            panic!("sign is a choice");
        };
        assert!(options[*correct].starts_with("Apply H"));

        let text = words(&lesson);
        assert!(text.contains("100 shots give an SE of 0.05, and 10 000 shots give 0.005"));
        assert!(text.contains("needs N ≥ 0.16 / 0.0001 = 1 600"));
    }

    #[test]
    fn the_text_keeps_the_house_rules() {
        let lesson = qubit();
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
        for id in ["qb-circle", "qb-paths", "qb-sphere", "qb-shots"] {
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
                    Control::Pick { .. } => {}
                }
            }
            for g in GATES {
                f.act(&hit(&format!("gate:{}", g.name())));
                check(f.as_ref());
            }
        }
        assert!(figure(&fig("qb-nothing")).is_none());
    }
}
