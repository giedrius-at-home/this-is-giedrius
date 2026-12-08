//! Lesson 4: numbers with a fractional part (IEEE 754), and its figures:
//! the 32 bits of an f32, a toy float on a number line, the gap at one
//! magnitude in four formats, and a long sum going wrong.
//!
//! Every number shown comes from real `f32` and `f64` arithmetic. Rust has
//! no f16 or bf16, so those two are worked out from the format's sizes,
//! and a test holds the same working against real f32 and f64.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use learn_types::{FigureSpec, Lesson, fig};

use super::register::superscript;
use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, grouped, pick, slider, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![floats()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "float-bits" => Box::new(FloatBits::new(spec)),
        "float-line" => Box::new(FloatLine::new(spec)),
        "float-gap" => Box::new(FloatGap::new(spec)),
        "float-sum" => Box::new(FloatSum::new(spec)),
        _ => return None,
    })
}

fn floats() -> Lesson {
    Lesson::new("bits", "floats", "Numbers with a point", 15)
        .summary("Read an f32 from its bits, predict where a float loses precision and where a sum goes wrong, and choose between f16, bf16, f32 and f64 knowing what each one drops.")
        .text(
            "Integers cannot hold 0.1, or a learning rate of 3 × 10⁻⁴, or a count as large as 6 × 10²³. Science writes such numbers in **scientific notation**: a sign, a few digits, and a power of ten that says where the point goes.

Computers do the same in base two. After a binary point the places are worth ½, ¼, ⅛ and so on, so 0.11₂ is ½ + ¼ = 0.75. And any number can be written with a single 1 before the point: 5.75 is 101.11₂, which is 1.0111₂ × 2². The point *floats* to wherever the exponent puts it, and that is where **floating point** gets its name.",
        )
        .number(
            "sci",
            "What is 1.011₂ × 2² in decimal?",
            5.5,
            "",
            "Multiplying by 2² moves the point two places to the right: 101.1₂, which is 4 + 1 + ½ = 5.5. Or the other way round: 1.011₂ is 1 + ¼ + ⅛ = 1.375, and 1.375 × 4 = 5.5.",
        )
        .hint("Multiplying by 2² moves the binary point two places to the right.")
        .text(
            "An **f32** (`float32` in NumPy and PyTorch, `float` in C) packs that notation into 32 bits, in three fields:

- **1 sign bit**: 0 for plus, 1 for minus.
- **8 exponent bits**, read as an unsigned number from which 127 is subtracted. The 127 is called the **bias**: a field of 127 means 2⁰, 130 means 2³, 126 means 2⁻¹.
- **23 mantissa bits**: the digits after the point. A number written this way always starts with `1.`, so that 1 is not stored. It is the **implicit leading 1**.

```
value = ± 1.mantissa × 2ᵉ        e = exponent field − 127
```

This layout is the IEEE 754 standard. Every processor and GPU you will use follows it.",
        )
        .figure(
            fig("float-bits").set("value", 1),
            "The 32 bits of 1.0. Press the sign bit, then the lowest exponent bit, then the first mantissa bit, and watch which part of the value each one changes.",
        )
        .goal(
            "minus075",
            "Make −0.75.",
            fig("float-bits").set("value", 1),
            "value=-0.75",
            "0.75 is 0.11₂, which is 1.1₂ × 2⁻¹. So the sign bit is 1, the exponent field is −1 + 127 = 126 (0111 1110), and the mantissa is 1000…: only the ½ after the implicit 1. As hex the 32 bits are 0xBF400000.",
        )
        .hint("Write 0.75 in binary first: 0.11₂ = 1.1₂ × 2⁻¹. Which exponent field gives −1?")
        .text(
            "Now the catch. In decimal, 1/3 never ends: 0.333… It has no finite form because 3 does not divide any power of ten. Binary has the same trouble with more numbers. A fraction ends in binary only if its denominator is a power of two, so 0.5 and 0.375 (⅜) are exact, and 1/10 is not:

```
0.1 = 0.000110011001100110011…₂
```

The group 0011 repeats for ever. An f32 keeps 24 significant bits and rounds the rest away, so what it stores is the nearest number it *can* hold: 0.100000001490116119384765625. The same goes for 0.2, 0.3 and most decimals you type.",
        )
        .figure(
            fig("float-bits").set("value", 0.1),
            "The f32 nearest to 0.1. In the mantissa, 1001 repeats until the bits run out, and the last digit is rounded up. Step to the next float down: it is further from 0.1, not nearer.",
        )
        .choice(
            "sum",
            "Python's `float` is an f64, and 0.1, 0.2 and 0.3 each have to be rounded to fit one. What does `0.1 + 0.2 == 0.3` give?",
            &[
                "True: both sides are rounded the same way",
                "False: the left side comes out slightly larger",
                "False: the left side comes out slightly smaller",
                "It depends on the processor",
            ],
            1,
            "The f64 nearest 0.1 is a little above it, and so is the one nearest 0.2. Their sum is rounded once more and lands on 0.3000000000000000444…, which Python prints as `0.30000000000000004`. The f64 nearest 0.3 is a different one, just below it: 0.2999999999999999888… So the test is false, and false on every machine, because IEEE 754 fixes each rounding exactly. In f32 the same test happens to come out true, which is no comfort: whether rounding errors cancel is luck. Compare floats with a tolerance instead, as `math.isclose` and `np.isclose` do.",
        )
        .text(
            "Rounding raises a question: how far apart are the numbers an f32 *can* hold? There is no single distance.

Between 1 and 2 the exponent stays the same and the 23 mantissa bits count through 2²³ evenly spaced values. Between 2 and 4 there are again 2²³ values, spread over twice the width. Every stretch from one power of two to the next holds the same number of floats, so **the gap doubles at each power of two**.

For an f32 between 2ᵉ and 2ᵉ⁺¹ the gap is 2ᵉ⁻²³. It is called the **ulp**, the unit in the last place. Floats are dense near zero and sparse far out: you get about 7 significant decimal digits wherever you are.",
        )
        .figure(
            fig("float-line").set("bits", 2).set("x", 5.25),
            "A toy float with two mantissa bits, small enough to draw every value it holds. Slide x and see which float it is stored as. Then give it another mantissa bit.",
        )
        .goal(
            "eleven",
            "With two mantissa bits, 11 is stored as 12. Change the figure so that 11 is stored exactly.",
            fig("float-line").set("bits", 2).set("x", 11),
            "stored=11",
            "11 is 1011₂ = 1.011₂ × 2³: three digits after the point, so it needs three mantissa bits. With two, the floats between 8 and 16 are 8, 10, 12 and 14, and 11 lies halfway between 10 and 12. A tie goes to the neighbour whose last mantissa bit is 0, here 12 (1.10₂ × 2³). That rule, **round half to even**, is the IEEE default.",
        )
        .hint("Write 11 in binary, 1011₂, and count the digits after the leading 1.")
        .number(
            "stamp",
            "A pipeline stores Unix timestamps, in seconds, in an f32 column. Today's values are about 1.8 billion, between 2³⁰ and 2³¹. How many seconds apart are neighbouring f32 values there?",
            128.0,
            "seconds",
            "The gap between 2ᵉ and 2ᵉ⁺¹ is 2ᵉ⁻²³, so here it is 2³⁰⁻²³ = 2⁷ = 128 seconds. Every timestamp is rounded to a multiple of 128 s: events two minutes apart can get the same time, and nothing warns you. In an f64 the gap there is 2³⁰⁻⁵² seconds, about a quarter of a microsecond.",
        )
        .hint("The gap is 2ᵉ⁻²³, with e = 30.")
        .text(
            "Whole numbers are floats too, and as long as the gap is 1 or less every one of them is exact. In an f32 the gap reaches 2 at 2²⁴ = 16 777 216. From there on only even numbers exist, then only multiples of 4, and so on. For an f64 the limit is 2⁵³, about 9 × 10¹⁵.

You meet this limit in data work. JavaScript, and many JSON parsers, read every number as an f64, so 64-bit ids above 2⁵³ come back changed. And a pandas integer column that gains a missing value becomes float64 by default.

The same gap decides what an addition does. Its result is rounded to the nearest float. When one number is smaller than half the gap around the other, the sum rounds straight back to where it started: the small number is **absorbed**, as if you had added zero.",
        )
        .figure(
            fig("float-gap").set("e", 10),
            "Each bar is the stretch of binary places one format can hold at once, reaching down from the larger of x and 1. Move x: when the smaller number falls off the left end of a bar, that format loses it.",
        )
        .goal(
            "absorb",
            "Find the smallest x at which adding 1 changes nothing in an f32.",
            fig("float-gap").set("e", 10),
            "e=24",
            "At 2²⁴ = 16 777 216 the gap becomes 2. Then x + 1 lies exactly halfway between two floats, and the tie goes back to x. One step lower, at 2²³, the gap is still 1 and x + 1 is exact. A counter kept in an f32 therefore stops at 16 777 216, however long the loop runs. The f64 row has the same wall at 2⁵³.",
        )
        .hint("The 1 is lost once the gap after x is 2. The gap after 2ᵉ is 2ᵉ⁻²³.")
        .choice(
            "assoc",
            "In f32, what is (16 777 216 + 1) + 1?",
            &["16 777 218", "16 777 217", "16 777 216", "Infinity"],
            2,
            "16 777 216 + 1 rounds back to 16 777 216, and then the same thing happens again: both ones are absorbed. Add the small numbers first and it works: 16 777 216 + (1 + 1) = 16 777 218, which an f32 holds exactly. The two groupings give different answers, so float addition is **not associative**. 16 777 217 cannot come out either way: it lies between two floats.",
        )
        .text(
            "Because the grouping matters, so does the **order of a sum**. Two things follow that you will meet:

- A sum done in parallel (several threads, or a GPU) groups its terms differently from a simple loop, so the same data can give totals that differ in their last digits from one library or device to the next. For the same reason a compiler will not regroup a float sum to make it faster unless you allow it (`-ffast-math`).
- A **running sum** gets worse as it grows. The total keeps growing while the terms stay small, so each term loses more of its low bits on the way in, and in the end all of them.

There are two cures: add in pairs, so that numbers of similar size meet (NumPy's `sum` does a version of this), or keep the total in a wider type.",
        )
        .figure(
            fig("float-sum").set("stop", 2),
            "0.1 added again and again, in three ways, against the exact answer. Raise the count and watch the f32 running sum. Then try one large number and many ones, in both orders.",
        )
        .goal(
            "stall",
            "Keep adding 0.1 until the f32 running sum stops growing.",
            fig("float-sum").set("stop", 2),
            "terms=tenth&stalled=1",
            "The sum stops at 2 097 152 = 2²¹, after about 18 million additions. From there the gap is 0.25, and 0.1 is less than half of it, so every further 0.1 is absorbed. It went wrong long before: each 0.1 goes in as the nearest multiple of the gap, at first a little under or over 0.1, and from 524 288 (2¹⁹) on as 0.125. That is how ten million additions come to 1 087 937 and not 1 000 000. Summed in pairs, the same terms are never more than one f32 gap off, and in f64 they are right to nine digits.",
        )
        .hint("Raise the count to 20 million.")
        .text(
            "The exponent field has two patterns that do not mean a power of two.

**All ones** (255):

- With a zero mantissa it is **infinity**, +∞ or −∞: what you get when a result is too large, such as 10³⁸ × 10 in f32, or when a number other than zero is divided by zero.
- With any other mantissa it is **NaN**, not a number: the result of 0/0, of ∞ − ∞, of the square root of −1. Add to a NaN, or multiply by one, and you get a NaN again, so one bad value spreads through a whole computation. And a NaN compares unequal to everything, *itself included*.

**All zeros** (0): with a zero mantissa this is **zero**. The sign bit is separate, so there is a +0 and a −0, and they compare equal. With any other mantissa the implicit 1 is dropped, which gives the **subnormal** numbers: they fill the space between zero and the smallest normal float, 2⁻¹²⁶, in even steps.

> Plain Python raises an error for some of these. NumPy and PyTorch follow IEEE and return the special value.",
        )
        .multi(
            "nan",
            "`x` is a NaN. Which of these are true? (The figure shows +∞: turn on any mantissa bit and it is a NaN.)",
            &[
                "x == x",
                "x != x",
                "x < 1.0 or x >= 1.0",
                "x + 1.0 is a NaN too",
            ],
            &[1, 3],
            "Every ordered comparison with a NaN is false, and `==` is false too, even against itself. Only `!=` is true, which gives the old test for a NaN, `x != x`; `math.isnan`, `np.isnan` and `torch.isnan` say it more clearly. And arithmetic passes a NaN on. In training this is how one overflow can become a loss of `nan` a step later, and then weights that are all NaN: the first one poisons every sum it enters.",
        )
        .with(fig("float-bits").set("value", "inf"))
        .text(
            "The same three fields come in other sizes, and choosing among them is everyday work in ML:

- **f64** (double): 11 exponent bits and 52 mantissa bits. About 16 decimal digits. Python's own `float`, and NumPy's default.
- **f32**: 8 and 23. About 7 digits. PyTorch's default, and the usual type of a model's weights.
- **f16** (half): 5 and 10. About 3 digits, and its largest value is only 65 504: anything above overflows to infinity.
- **bf16** (bfloat16): 8 and 7. An f32 with its mantissa cut short, so it keeps f32's range (up to about 3.4 × 10³⁸) with 2 to 3 digits.

Half the bytes means twice the weights in the same GPU memory, and faster arithmetic. The price is the gap. **Mixed-precision training** therefore runs most of the forward and backward pass in f16 or bf16 and keeps what is sensitive in f32: the weights the optimiser updates, and long sums such as the loss, where a 16-bit total would absorb its terms. With f16 the loss is also multiplied by a large factor before the backward pass, so that small gradients do not underflow to zero; bf16 has the range not to need that.

Two habits follow. Keep a running total (the loss over an epoch, a metric) in f64, which is what `loss.item()` hands you in Python. And never test floats with `==`: compare with a tolerance that scales with the numbers, as `math.isclose`, `np.allclose` and `torch.allclose` do.",
        )
        .number(
            "bf16",
            "A weight stored in bf16 is exactly 0.5. bf16 has 7 mantissa bits. The gap to the next bf16 value above it is 1/n. What is n?",
            256.0,
            "",
            "0.5 is 2⁻¹, so the gap is 2⁻¹⁻⁷ = 2⁻⁸ = 1/256, about 0.004. An update smaller than half of that, about 0.002, is absorbed: 0.5 + 0.001 is 0.5 again. Real updates are often far smaller, a learning rate of 10⁻³ times a gradient, so weights *stored* in bf16 would ignore most of them. That is why the optimiser's copy stays in f32, where the gap at 0.5 is 2⁻²⁴, about 6 × 10⁻⁸.",
        )
        .hint("With m mantissa bits the gap between 2ᵉ and 2ᵉ⁺¹ is 2ᵉ⁻ᵐ, and 0.5 is 2⁻¹. The figure gives the gap after 1: halve it.")
        .with(fig("float-gap").set("e", -3))
        .text(
            "**What you can do now**

- Read an f32 from its sign, exponent and mantissa bits, and write one for a given value.
- Say which decimal numbers are exact in binary, and why `0.1 + 0.2 == 0.3` is false.
- Work out the gap at any size: 2ᵉ⁻²³ in f32, 2ᵉ⁻⁵² in f64, and the largest safe whole numbers, 2²⁴ and 2⁵³.
- Predict when a sum absorbs a term, and cure a drifting total by order, by pairing or by width.
- Recognise ∞, NaN and −0, and choose between f16, bf16, f32 and f64.

Next: the switches themselves, and how a few of them make a logic gate.",
        )
}

// How the figures write numbers.

/// `n` as a superscript, with its sign ("⁻²³").
fn sup(n: i32) -> String {
    let digits = superscript(n.unsigned_abs());
    if n < 0 {
        format!("⁻{digits}")
    } else {
        digits
    }
}

/// Two to the `e` as it is written: "2⁻²³".
fn pow2(e: i32) -> String {
    format!("2{}", sup(e))
}

/// Two to the `e` as a value (exact: a power of two is one bit).
fn two(e: i32) -> f64 {
    2.0_f64.powi(e)
}

/// Which power of two `value` is, for a value that is one.
fn log2(value: f64) -> i32 {
    i32::try_from(value.to_bits() >> 52 & 0x7FF).unwrap_or(0) - 1023
}

/// Every decimal digit of an f32 (a float always has finitely many).
fn exact(value: f32) -> String {
    let text = format!("{:.160}", f64::from(value));
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A number's digits with thin spaces between the thousands of its whole
/// part, and a real minus sign.
fn spaced(text: &str) -> String {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("−", rest),
        None => ("", text),
    };
    let (whole, part) = match digits.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (digits, None),
    };
    let mut out = String::from(sign);
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    if let Some(part) = part {
        out.push('.');
        out.push_str(part);
    }
    out
}

/// `value` to `digits` significant digits: plain where that reads well,
/// with a power of ten where it does not.
fn short(value: f64, digits: usize) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let trimmed = |text: &str| {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_owned()
        } else {
            text.to_owned()
        }
    };
    let sign = if value < 0.0 { "−" } else { "" };
    let scientific = format!("{:.*e}", digits.saturating_sub(1), value.abs());
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if (-5..12).contains(&exponent) {
        let wanted = i32::try_from(digits).unwrap_or(0) - 1 - exponent;
        let decimals = usize::try_from(wanted).unwrap_or(0);
        let plain = format!("{:.decimals$}", value.abs());
        format!("{sign}{}", spaced(&trimmed(&plain)))
    } else {
        format!("{sign}{} × 10{}", trimmed(mantissa), sup(exponent))
    }
}

/// A gap of two to the `g`, as it is written: "2", "2⁻⁷ = 0.0078125" or
/// "2⁻²³ ≈ 1.19 × 10⁻⁷".
fn gap_text(g: i32) -> String {
    match u32::try_from(g) {
        Ok(g) => grouped(1_u128 << g),
        Err(_) => {
            let digits = two(g).to_string();
            if digits.len() <= 9 {
                format!("{} = {digits}", pow2(g))
            } else {
                format!("{} ≈ {}", pow2(g), short(two(g), 3))
            }
        }
    }
}

// The bits of an f32.

/// What an f32's bits are, going by its exponent field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Zero,
    Subnormal,
    Normal,
    Infinity,
    Nan,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::Subnormal => "subnormal",
            Self::Normal => "normal",
            Self::Infinity => "infinity",
            Self::Nan => "nan",
        }
    }
}

/// Floats worth starting from.
const BIT_PRESETS: [(&str, f32); 6] = [
    ("1", 1.0),
    ("0.1", 0.1),
    ("16 777 216", 16_777_216.0),
    ("Largest", f32::MAX),
    ("Infinity", f32::INFINITY),
    ("Smallest", f32::from_bits(1)),
];

/// The 32 bits of an f32, each to press: sign, exponent and mantissa, and
/// the value they make.
#[derive(Clone, Debug)]
pub struct FloatBits {
    bits: u32,
}

impl FloatBits {
    /// `value` is the float to start from ("0.1", "-2", "inf", "nan");
    /// `bits`, as hex, sets the pattern itself.
    pub fn new(spec: &FigureSpec) -> Self {
        let value = spec.text("value", "1").parse::<f32>().unwrap_or(1.0);
        let bits = u32::from_str_radix(spec.text("bits", "").trim_start_matches("0x"), 16)
            .unwrap_or(value.to_bits());
        Self { bits }
    }

    fn value(&self) -> f32 {
        f32::from_bits(self.bits)
    }

    fn sign(&self) -> u32 {
        self.bits >> 31
    }

    /// The exponent field as it is stored, bias and all.
    fn field(&self) -> u32 {
        self.bits >> 23 & 0xFF
    }

    fn mantissa(&self) -> u32 {
        self.bits & 0x7F_FFFF
    }

    fn kind(&self) -> Kind {
        match (self.field(), self.mantissa()) {
            (0, 0) => Kind::Zero,
            (0, _) => Kind::Subnormal,
            (255, 0) => Kind::Infinity,
            (255, _) => Kind::Nan,
            _ => Kind::Normal,
        }
    }

    /// The power of two the digits are scaled by.
    fn exponent(&self) -> i32 {
        i32::try_from(self.field().max(1)).unwrap_or(1) - 127
    }

    /// The digits: 1.mantissa, or 0.mantissa for a subnormal. Exact, as
    /// 24 bits fit an f32.
    fn digits(&self) -> f32 {
        let hidden = if self.field() == 0 { 0 } else { 1 << 23 };
        f32_two(-23) * (hidden + self.mantissa()) as f32
    }

    fn sign_text(&self) -> &'static str {
        if self.sign() == 1 { "−" } else { "+" }
    }

    /// The value as it is written, with "=" when every digit is shown.
    fn shown(&self) -> String {
        let minus = if self.sign() == 1 { "−" } else { "" };
        match self.kind() {
            Kind::Nan => "NaN, not a number".to_owned(),
            Kind::Infinity => format!("= {}∞", self.sign_text()),
            Kind::Zero => format!("= {minus}0"),
            Kind::Normal | Kind::Subnormal => {
                let size = self.value().abs();
                let digits = exact(size);
                if digits.len() <= 30 {
                    format!("= {minus}{}", spaced(&digits))
                } else {
                    format!("≈ {minus}{}", short(f64::from(size), 8))
                }
            }
        }
    }

    /// How the fields make the value, in a line.
    fn working(&self) -> String {
        match self.kind() {
            Kind::Normal | Kind::Subnormal => format!(
                "{} {} × {}",
                self.sign_text(),
                exact(self.digits()),
                pow2(self.exponent())
            ),
            Kind::Zero => "every other bit is 0".to_owned(),
            Kind::Infinity => "exponent all ones, mantissa zero".to_owned(),
            Kind::Nan => "exponent all ones, mantissa not zero".to_owned(),
        }
    }

    fn fields(&self) -> String {
        let exponent = match self.kind() {
            Kind::Normal => format!(
                "exponent {} − 127 = {}",
                self.field(),
                spaced(&self.exponent().to_string())
            ),
            Kind::Subnormal => "exponent field 0: subnormal".to_owned(),
            Kind::Zero => "exponent field 0".to_owned(),
            Kind::Infinity | Kind::Nan => "exponent field 255: special".to_owned(),
        };
        format!(
            "sign {} → {}  ·  {exponent}  ·  0x{:08X}",
            self.sign(),
            self.sign_text(),
            self.bits
        )
    }

    /// One bit: what it is worth above it, and the cell to press.
    fn cell(&self, svg: &mut Svg, bit: u32, (x, y, w): (f64, f64, f64), worth: &str, name: &str) {
        let on = self.bits >> bit & 1 == 1;
        svg.text((x + w / 2.0, y - 4.0), "lf-mid lf-tiny lf-muted", worth);
        let label = format!("{name}: {}", u8::from(on));
        svg.hit(&format!("bit:{bit}"), &label, |s| {
            s.rect(
                (x + 1.5, y, w - 3.0, 30.0),
                5.0,
                if on { "lf-bit lf-on" } else { "lf-bit" },
            );
            s.text(
                (x + w / 2.0, y + 22.0),
                if on {
                    "lf-mid lf-digit lf-on-ink"
                } else {
                    "lf-mid lf-digit"
                },
                if on { "1" } else { "0" },
            );
        });
    }
}

impl Figure for FloatBits {
    fn size(&self) -> (u32, u32) {
        (400, 274)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // Each field in a frame of its own tint, and named.
        svg.text((26.0, 11.0), "lf-mid lf-small lf-muted", "sign");
        svg.text(
            (192.0, 11.0),
            "lf-mid lf-small lf-muted",
            "exponent, 8 bits",
        );
        svg.rect((7.0, 16.0, 38.0, 54.0), 6.0, "lf-c1");
        svg.rect((60.0, 16.0, 264.0, 54.0), 6.0, "lf-c2");
        self.cell(&mut svg, 31, (11.0, 34.0, 30.0), "±", "Sign bit");
        for i in 0..8_u32 {
            let worth = (128_u32 >> i).to_string();
            self.cell(
                &mut svg,
                30 - i,
                (64.0 + 32.0 * f64::from(i), 34.0, 32.0),
                &worth,
                &format!("Exponent bit worth {worth}"),
            );
        }
        svg.text(
            (362.0, 56.0),
            "lf-mid lf-mono",
            &format!("= {}", self.field()),
        );
        svg.text(
            (200.0, 86.0),
            "lf-mid lf-small lf-muted",
            "mantissa, 23 bits: the digits after the point",
        );
        svg.rect((16.0, 92.0, 368.0, 102.0), 6.0, "lf-c4");
        for i in 0..23_u32 {
            let (row, column) = (i / 12, i % 12);
            let worth = pow2(-i32::try_from(i + 1).unwrap_or(0));
            self.cell(
                &mut svg,
                22 - i,
                (
                    20.0 + 30.0 * f64::from(column),
                    110.0 + 48.0 * f64::from(row),
                    30.0,
                ),
                &worth,
                &format!("Mantissa bit worth {worth}"),
            );
        }
        svg.text((200.0, 214.0), "lf-mid lf-small lf-muted", &self.fields());
        svg.text((200.0, 236.0), "lf-mid", &self.working());
        svg.text((200.0, 262.0), "lf-mid lf-big", &self.shown());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let labels: Vec<&str> = BIT_PRESETS.iter().map(|(label, _)| *label).collect();
        let chosen = BIT_PRESETS
            .iter()
            .position(|(_, value)| value.to_bits() == self.bits);
        let value = self.value();
        vec![
            pick(
                "preset",
                "Start from",
                &labels,
                chosen.unwrap_or(usize::MAX),
            ),
            button(
                "down",
                "Next float down",
                !value.is_nan() && value != f32::NEG_INFINITY,
            ),
            button(
                "up",
                "Next float up",
                !value.is_nan() && value != f32::INFINITY,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bit) = action.hit("bit:").and_then(|bit| bit.parse::<u32>().ok())
            && bit < 32
        {
            self.bits ^= 1 << bit;
        }
        if let Some(preset) = action.picked("preset") {
            self.bits = BIT_PRESETS[preset.min(BIT_PRESETS.len() - 1)].1.to_bits();
        }
        let value = self.value();
        match action.pressed() {
            Some("up") if !value.is_nan() => self.bits = value.next_up().to_bits(),
            Some("down") if !value.is_nan() => self.bits = value.next_down().to_bits(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        format!(
            "Bits {} {:08b} {:023b} (0x{:08X}): {}, so the value is {}.",
            self.sign(),
            self.field(),
            self.mantissa(),
            self.bits,
            match self.kind() {
                Kind::Normal => format!(
                    "sign {}, exponent {} − 127 = {}, digits {}",
                    self.sign_text(),
                    self.field(),
                    spaced(&self.exponent().to_string()),
                    exact(self.digits())
                ),
                Kind::Subnormal => format!(
                    "sign {}, exponent field 0 (a subnormal, scaled by 2⁻¹²⁶), digits {}",
                    self.sign_text(),
                    exact(self.digits())
                ),
                Kind::Zero => format!("sign {}, every other bit 0", self.sign_text()),
                Kind::Infinity => format!(
                    "sign {}, exponent all ones, mantissa zero",
                    self.sign_text()
                ),
                Kind::Nan => "exponent all ones, mantissa not zero".to_owned(),
            },
            self.shown()
                .trim_start_matches("= ")
                .replace("≈ ", "about ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let value = self.value();
        all_wanted(goal, |key, want| match key {
            "value" => want.parse::<f32>().is_ok_and(|w| {
                if w.is_nan() {
                    value.is_nan()
                } else {
                    w == value
                }
            }),
            "bits" => u32::from_str_radix(want.trim_start_matches("0x"), 16) == Ok(self.bits),
            "kind" => want == self.kind().name(),
            "sign" => want.parse() == Ok(self.sign()),
            "exponent" => want.parse() == Ok(self.exponent()),
            _ => false,
        })
    }
}

// A toy float on a number line.

/// The toy's exponents run from 0 to 3, so its floats lie from 1 to 16.
const LINE_EXPONENTS: i32 = 4;
const LINE_TOP: f64 = 16.0;

/// A float with one to three mantissa bits, every value of it drawn on a
/// number line, and a number `x` rounded to the nearest of them.
#[derive(Clone, Debug)]
pub struct FloatLine {
    bits: u32,
    x: f64,
    /// Also the subnormals, between zero and one.
    sub: bool,
}

impl FloatLine {
    /// `bits` mantissa bits (1 to 3), the number `x` (0 to 16), and `sub`
    /// to draw the subnormals.
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            bits: u32::try_from(spec.whole("bits", 2).clamp(1, 3)).unwrap_or(2),
            x: snapped(spec.number("x", 5.25)),
            sub: spec.flag("sub"),
        }
    }

    /// Floats in each stretch from a power of two to the next.
    fn per(&self) -> u32 {
        1 << self.bits
    }

    /// Every value the toy holds, smallest first, each with its digits as
    /// a whole number (ties go to an even one).
    fn floats(&self) -> Vec<(f64, u32)> {
        let per = self.per();
        let mut all = vec![(0.0, 0)];
        if self.sub {
            all.extend((1..per).map(|k| (f64::from(k) / f64::from(per), k)));
        }
        for e in 0..LINE_EXPONENTS {
            all.extend((0..per).map(|k| ((1.0 + f64::from(k) / f64::from(per)) * two(e), per + k)));
        }
        all
    }

    /// What `x` is stored as: the nearest float, a tie going to the even
    /// one. `None` when it rounds past the largest, which is infinity.
    fn stored(&self) -> Option<f64> {
        let mut all = self.floats();
        all.push((LINE_TOP, 0));
        let mut best = all[0];
        for candidate in all.into_iter().skip(1) {
            let (near, far) = ((candidate.0 - self.x).abs(), (best.0 - self.x).abs());
            if near < far || (near == far && best.1 % 2 == 1) {
                best = candidate;
            }
        }
        (best.0 < LINE_TOP).then_some(best.0)
    }

    /// The gap between neighbours from 2ᵉ to 2ᵉ⁺¹, as a power of two.
    fn gap(&self, e: i32) -> i32 {
        e - i32::try_from(self.bits).unwrap_or(0)
    }
}

/// `x` on the slider's grid of eighths, within the line.
fn snapped(x: f64) -> f64 {
    if x.is_finite() {
        (x.clamp(0.0, LINE_TOP) * 8.0).round() / 8.0
    } else {
        0.0
    }
}

/// Where a value sits along the line.
fn along(value: f64) -> f64 {
    16.0 + 23.0 * value
}

/// A gap of two to the `g` as a fraction a line has room for.
fn fraction(g: i32) -> String {
    match g {
        -3 => "⅛".to_owned(),
        -2 => "¼".to_owned(),
        -1 => "½".to_owned(),
        _ => two(g).to_string(),
    }
}

impl Figure for FloatLine {
    fn size(&self) -> (u32, u32) {
        (400, 200)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let stored = self.stored();
        svg.text(
            (200.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "a toy float: 1.{} × 2ᵉ, with e from 0 to 3",
                "m".repeat(self.bits as usize)
            ),
        );
        let (headline, note, class) = match stored {
            Some(s) if s == self.x => (
                format!("x = {} is stored exactly", self.x),
                "this is one of its floats".to_owned(),
                "lf-good",
            ),
            Some(s) => (
                format!("x = {} → stored as {s}", self.x),
                format!("off by {}", (s - self.x).abs()),
                "lf-bad",
            ),
            None => (
                format!("x = {} → stored as infinity", self.x),
                "past the largest float: overflow".to_owned(),
                "lf-warn",
            ),
        };
        svg.text((200.0, 36.0), "lf-mid lf-big", &headline);
        svg.text((200.0, 54.0), &format!("lf-mid lf-small {class}"), &note);
        // Every other stretch between powers of two is shaded.
        for e in (0..LINE_EXPONENTS).step_by(2) {
            let (from, to) = (along(two(e)), along(two(e + 1)));
            svg.rect((from, 102.0, to - from, 20.0), 0.0, "lf-soft");
        }
        svg.line((along(0.0), 122.0), (along(LINE_TOP), 122.0), "lf-line");
        for (value, digits) in self.floats() {
            let power = value == 0.0 || digits == self.per();
            let here = stored == Some(value);
            let top = if power || here { 102.0 } else { 110.0 };
            let class = match (here, value > 0.0 && value < 1.0) {
                (true, _) => "lf-accent-line",
                (false, true) => "lf-line lf-thin lf-dash",
                (false, false) => "lf-line lf-thin",
            };
            svg.line((along(value), top), (along(value), 122.0), class);
            if power {
                svg.text((along(value), 138.0), "lf-mid lf-small", &value.to_string());
            }
        }
        svg.line(
            (along(LINE_TOP), 102.0),
            (along(LINE_TOP), 122.0),
            "lf-line lf-thin lf-dash",
        );
        svg.text((along(LINE_TOP), 138.0), "lf-mid lf-small lf-muted", "16");
        // x above the line, and where it lands.
        let x = along(self.x);
        svg.text((x, 72.0), "lf-mid lf-small lf-accent", "x");
        svg.circle((x, 80.0), 4.0, "lf-fill-accent");
        if let Some(s) = stored {
            svg.arrow((x, 84.0), (along(s), 100.0), "lf-accent-line");
        }
        for e in 0..LINE_EXPONENTS {
            let middle = (along(two(e)) + along(two(e + 1))) / 2.0;
            svg.text((middle, 158.0), "lf-mid lf-bold", &fraction(self.gap(e)));
        }
        if self.sub {
            svg.text(
                (along(0.5), 158.0),
                "lf-mid lf-bold",
                &fraction(self.gap(0)),
            );
        }
        svg.text(
            (200.0, 176.0),
            "lf-mid lf-small lf-muted",
            "the gap between neighbours, stretch by stretch",
        );
        svg.text(
            (200.0, 194.0),
            "lf-mid lf-small",
            &format!("{} floats from each power of two to the next", self.per()),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "bits",
                "Mantissa bits",
                (1.0, 3.0, 1.0),
                f64::from(self.bits),
                self.bits.to_string(),
            ),
            slider("x", "x", (0.0, LINE_TOP, 0.125), self.x, self.x.to_string()),
            toggle("sub", "Subnormals", self.sub),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(bits) = action.set("bits")
            && bits.is_finite()
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                self.bits = bits.round().clamp(1.0, 3.0) as u32;
            }
        }
        if let Some(x) = action.set("x") {
            self.x = snapped(x);
        }
        if action.pressed() == Some("sub") {
            self.sub = !self.sub;
        }
    }

    fn readout(&self) -> String {
        let gaps: Vec<String> = (0..LINE_EXPONENTS)
            .map(|e| format!("{} from {} to {}", two(self.gap(e)), two(e), two(e + 1)))
            .collect();
        let stored = match self.stored() {
            Some(s) if s == self.x => format!("x = {} is one of them, stored exactly", self.x),
            Some(s) => format!(
                "x = {} is stored as {s}, off by {}",
                self.x,
                (s - self.x).abs()
            ),
            None => format!(
                "x = {} is past the largest and is stored as infinity",
                self.x
            ),
        };
        format!(
            "A toy float with {} mantissa {} holds {} floats from each power of two to the next, so the gap is {}{}. {stored}.",
            self.bits,
            if self.bits == 1 { "bit" } else { "bits" },
            self.per(),
            gaps.join(", "),
            if self.sub {
                ", and the subnormals carry the smallest gap down to zero"
            } else {
                ""
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let stored = self.stored();
        all_wanted(goal, |key, want| match key {
            "bits" => want.parse() == Ok(self.bits),
            "x" => want.parse() == Ok(self.x),
            "stored" => match stored {
                Some(s) => want.parse() == Ok(s),
                None => want == "inf",
            },
            "exact" => (want == "1") == (stored == Some(self.x)),
            "sub" => (want == "1") == self.sub,
            _ => false,
        })
    }
}

// The gap at one magnitude, in four formats.

/// A binary float format, by its sizes.
#[derive(Clone, Copy, Debug)]
struct Format {
    name: &'static str,
    mantissa: i32,
    /// The smallest and the largest power of two a normal number has.
    least: i32,
    most: i32,
}

const FORMATS: [Format; 4] = [
    Format {
        name: "f16",
        mantissa: 10,
        least: -14,
        most: 15,
    },
    Format {
        name: "bf16",
        mantissa: 7,
        least: -126,
        most: 127,
    },
    Format {
        name: "f32",
        mantissa: 23,
        least: -126,
        most: 127,
    },
    Format {
        name: "f64",
        mantissa: 52,
        least: -1022,
        most: 1023,
    },
];

/// What x + 1 comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Added {
    Exact,
    /// x + 1 = x.
    OneLost,
    /// x + 1 = 1.
    XLost,
    /// x itself is past the format's largest value.
    TooLarge,
}

impl Format {
    /// The gap above 2ᵉ, as a power of two.
    fn gap(&self, e: i32) -> i32 {
        e.max(self.least) - self.mantissa
    }

    /// What 2ᵉ + 1 comes to. The sum needs every binary place from the
    /// larger number down to the smaller; a format holds its mantissa's
    /// width of them below the top one. One place too many is a tie, and
    /// the tie goes to the larger number alone (its last bit is 0).
    fn plus_one(&self, e: i32) -> Added {
        if e > self.most {
            Added::TooLarge
        } else if e.abs() <= self.mantissa {
            Added::Exact
        } else if e > 0 {
            Added::OneLost
        } else {
            Added::XLost
        }
    }

    /// The largest value it holds.
    fn largest(&self) -> f64 {
        (2.0 - two(-self.mantissa)) * two(self.most)
    }
}

/// What a sum came to, told from how it compares.
fn judged(e: i32, sum_is_x: bool, sum_is_one: bool) -> Added {
    if e > 0 && sum_is_x {
        Added::OneLost
    } else if e < 0 && sum_is_one {
        Added::XLost
    } else {
        Added::Exact
    }
}

/// 2ᵉ as a real f32 (for the powers a figure uses).
fn f32_two(e: i32) -> f32 {
    f32::from_bits(u32::try_from(e + 127).unwrap_or(127) << 23)
}

/// 2ᵉ as a real f64.
fn f64_two(e: i32) -> f64 {
    f64::from_bits(u64::try_from(e + 1023).unwrap_or(1023) << 52)
}

/// The gap above 2ᵉ and what 2ᵉ + 1 comes to, measured in real f32.
fn measured_f32(at: i32, e: i32) -> (i32, Added) {
    let (top, x) = (f32_two(at), f32_two(e));
    let gap = f64::from(top.next_up()) - f64::from(top);
    let sum = x + 1.0;
    (log2(gap), judged(e, sum == x, sum == 1.0))
}

/// The same, measured in real f64.
fn measured_f64(at: i32, e: i32) -> (i32, Added) {
    let (top, x) = (f64_two(at), f64_two(e));
    let gap = top.next_up() - top;
    let sum = x + 1.0;
    (log2(gap), judged(e, sum == x, sum == 1.0))
}

const GAP_LEAST: i32 = -24;
const GAP_MOST: i32 = 60;

/// x = 2ᵉ and the number 1, added in f16, bf16, f32 and f64: the gap
/// after the larger of the two, and whether the smaller survives.
#[derive(Clone, Debug)]
pub struct FloatGap {
    e: i32,
}

impl FloatGap {
    /// `e` is the power of two x starts at (−24 to 60).
    pub fn new(spec: &FigureSpec) -> Self {
        Self {
            e: i32::try_from(spec.whole("e", 0).clamp(GAP_LEAST.into(), GAP_MOST.into()))
                .unwrap_or(0),
        }
    }

    /// The larger of x and 1, as a power of two.
    fn top(&self) -> i32 {
        self.e.max(0)
    }

    /// For one format: the gap after the larger number, as a power of
    /// two, and what the sum comes to. f32 and f64 are measured.
    fn row(&self, format: &Format) -> (i32, Added) {
        match format.name {
            "f32" => measured_f32(self.top(), self.e),
            "f64" => measured_f64(self.top(), self.e),
            _ => (format.gap(self.top()), format.plus_one(self.e)),
        }
    }

    fn x_text(&self) -> String {
        match u32::try_from(self.e) {
            Ok(e) => format!("x = {} = {}", pow2(self.e), grouped(1_u128 << e)),
            Err(_) => {
                let digits = two(self.e).to_string();
                if digits.len() <= 12 {
                    format!("x = {} = {digits}", pow2(self.e))
                } else {
                    format!("x = {} ≈ {}", pow2(self.e), short(two(self.e), 3))
                }
            }
        }
    }

    /// Which of the two the gap is taken after.
    fn larger(&self) -> &'static str {
        if self.e < 0 { "1" } else { "x" }
    }

    fn set(&mut self, e: i32) {
        self.e = e.clamp(GAP_LEAST, GAP_MOST);
    }
}

/// Where a binary place sits along the figure's axis.
fn place(k: i32) -> f64 {
    58.0 + 2.0 * f64::from(k + 56)
}

impl Figure for FloatGap {
    fn size(&self) -> (u32, u32) {
        (400, 246)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((200.0, 18.0), "lf-mid lf-big", &self.x_text());
        // The two numbers, as lines through every row.
        svg.line(
            (place(0), 36.0),
            (place(0), 222.0),
            "lf-line lf-thin lf-dash",
        );
        svg.line(
            (place(self.e), 36.0),
            (place(self.e), 222.0),
            "lf-accent-line lf-thin",
        );
        svg.text(
            (place(self.e), 32.0),
            "lf-mid lf-small lf-accent",
            if self.e == 0 { "x = 1" } else { "x" },
        );
        let (top, low) = (self.top(), self.e.min(0));
        for (i, format) in FORMATS.iter().enumerate() {
            let y = 46.0 + 44.0 * i as f64;
            let (gap, added) = self.row(format);
            svg.line((0.0, y - 6.0), (400.0, y - 6.0), "lf-rule");
            svg.text((6.0, y + 12.0), "lf-bold", format.name);
            svg.text(
                (6.0, y + 25.0),
                "lf-tiny lf-muted",
                &format!("{} bits", format.mantissa),
            );
            let (text, class) = match added {
                Added::Exact => ("x + 1 is exact", "lf-good"),
                Added::OneLost => ("x + 1 = x", "lf-bad"),
                Added::XLost => ("x + 1 = 1", "lf-bad"),
                Added::TooLarge => ("x is too large", "lf-warn"),
            };
            svg.text((306.0, y + 10.0), &format!("lf-small {class}"), text);
            if added == Added::TooLarge {
                svg.text(
                    (306.0, y + 24.0),
                    "lf-tiny lf-muted",
                    &format!("largest {}", short(format.largest(), 6)),
                );
                continue;
            }
            svg.text(
                (306.0, y + 24.0),
                "lf-tiny lf-muted",
                &format!("gap after {}: {}", self.larger(), pow2(gap)),
            );
            // The places it holds: the top one and its mantissa below.
            svg.rect(
                (
                    place(top - format.mantissa) - 1.0,
                    y + 4.0,
                    2.0 * f64::from(format.mantissa + 1),
                    14.0,
                ),
                3.0,
                "lf-c2",
            );
            if low != top {
                svg.circle(
                    (place(low), y + 11.0),
                    3.0,
                    if added == Added::Exact {
                        "lf-fill-good"
                    } else {
                        "lf-fill-bad"
                    },
                );
            }
            svg.circle((place(top), y + 11.0), 3.0, "lf-dot lf-on");
        }
        svg.line((place(-56), 222.0), (place(64), 222.0), "lf-line");
        for k in (-40..=60).step_by(20) {
            svg.line((place(k), 222.0), (place(k), 226.0), "lf-line");
            let label = if k == 0 { "1".to_owned() } else { pow2(k) };
            svg.text((place(k), 239.0), "lf-mid lf-tiny lf-muted", &label);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            slider(
                "e",
                "x, a power of two",
                (f64::from(GAP_LEAST), f64::from(GAP_MOST), 1.0),
                f64::from(self.e),
                pow2(self.e),
            ),
            button("half", "x ÷ 2", self.e > GAP_LEAST),
            button("double", "x × 2", self.e < GAP_MOST),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(e) = action.set("e")
            && e.is_finite()
        {
            #[allow(clippy::cast_possible_truncation)]
            self.set(e.round().clamp(f64::from(GAP_LEAST), f64::from(GAP_MOST)) as i32);
        }
        match action.pressed() {
            Some("half") => self.set(self.e - 1),
            Some("double") => self.set(self.e + 1),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let rows: Vec<String> = FORMATS
            .iter()
            .map(|format| {
                let (gap, added) = self.row(format);
                let after = format!(
                    "the gap after {} is {}, so x + 1",
                    self.larger(),
                    gap_text(gap)
                );
                match added {
                    Added::Exact => format!("{}: {after} is exact", format.name),
                    Added::OneLost => format!("{}: {after} = x, the 1 is lost", format.name),
                    Added::XLost => format!("{}: {after} = 1, x is lost", format.name),
                    Added::TooLarge => format!(
                        "{}: x is past its largest value, {}",
                        format.name,
                        short(format.largest(), 6)
                    ),
                }
            })
            .collect();
        format!("{}. {}.", self.x_text(), rows.join("; "))
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| {
            if key == "e" {
                return want.parse() == Ok(self.e);
            }
            FORMATS.iter().find(|f| f.name == key).is_some_and(|f| {
                want == match self.row(f).1 {
                    Added::Exact => "exact",
                    Added::OneLost | Added::XLost => "lost",
                    Added::TooLarge => "overflow",
                }
            })
        })
    }
}

// A long sum.

/// How many terms a sum can have.
const SUM_COUNTS: [u64; 9] = [
    10, 100, 1_000, 10_000, 100_000, 1_000_000, 10_000_000, 20_000_000, 40_000_000,
];

/// The large term: 2²⁴, where an f32's gap becomes 2.
const BIG: f32 = 16_777_216.0;

/// The large term as it is written.
fn big_text() -> String {
    spaced(&BIG.to_string())
}

/// What is summed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Terms {
    /// 0.1, n times.
    Tenth,
    /// 2²⁴, then n ones.
    BigFirst,
    /// n ones, then 2²⁴.
    BigLast,
}

impl Terms {
    const ALL: [Self; 3] = [Self::Tenth, Self::BigFirst, Self::BigLast];

    fn name(self) -> &'static str {
        match self {
            Self::Tenth => "tenth",
            Self::BigFirst => "big-first",
            Self::BigLast => "big-last",
        }
    }
}

/// One sum, worked four ways.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Sums {
    /// What the terms come to as written.
    exact: f64,
    /// f32, one term at a time.
    single: f32,
    /// The f32 running sum before its last addition, and the term added.
    before: f32,
    term: f32,
    /// f32, by halves.
    pairs: f32,
    /// f64, one term at a time.
    double: f64,
}

impl Sums {
    /// Whether the last addition to the f32 running sum changed nothing.
    fn stalled(&self) -> bool {
        self.single == self.before
    }
}

/// `start` with `term` added `n` times in f32, one at a time, and the
/// sum before the last addition. It stops once an addition changes
/// nothing, because every later one is that same addition.
fn run_f32(start: f32, term: f32, n: u64) -> (f32, f32) {
    let (mut sum, mut before) = (start, start);
    // A plain counter: millions of turns, and an unoptimised build pays
    // for every call a range makes.
    let mut left = n;
    while left > 0 {
        before = sum;
        sum += term;
        if sum == before {
            break;
        }
        left -= 1;
    }
    (sum, before)
}

/// `start` with `term` added `n` times in f64, one at a time.
fn run_f64(start: f64, term: f64, n: u64) -> f64 {
    let mut sum = start;
    let mut left = n;
    while left > 0 {
        sum += term;
        left -= 1;
    }
    sum
}

/// `n` copies of `term` summed in f32 by halves: each half is summed the
/// same way, then the two are added. `known` remembers a length's sum.
fn in_pairs(n: u64, term: f32, known: &mut BTreeMap<u64, f32>) -> f32 {
    match n {
        0 => return 0.0,
        1 => return term,
        _ => {}
    }
    if let Some(sum) = known.get(&n) {
        return *sum;
    }
    let half = n / 2;
    let sum = in_pairs(half, term, known) + in_pairs(n - half, term, known);
    known.insert(n, sum);
    sum
}

/// The same for `n` terms that are all `term` but the one at `at`, which
/// is `big`.
fn in_pairs_with(n: u64, at: u64, (term, big): (f32, f32), known: &mut BTreeMap<u64, f32>) -> f32 {
    if n <= 1 {
        return big;
    }
    let half = n / 2;
    if at < half {
        in_pairs_with(half, at, (term, big), known) + in_pairs(n - half, term, known)
    } else {
        in_pairs(half, term, known) + in_pairs_with(n - half, at - half, (term, big), known)
    }
}

/// Sums already worked out. The longest takes tens of millions of
/// additions, and its answer never changes.
static SUMMED: Mutex<BTreeMap<(Terms, u64), Sums>> = Mutex::new(BTreeMap::new());

/// `terms` of length `n`, summed every way (worked out once).
fn summed(terms: Terms, n: u64) -> Sums {
    let known = |sums: Option<Sums>| {
        let mut all = SUMMED.lock().unwrap_or_else(PoisonError::into_inner);
        match sums {
            Some(sums) => all.insert((terms, n), sums),
            None => all.get(&(terms, n)).copied(),
        }
    };
    known(None).unwrap_or_else(|| {
        let sums = work_out(terms, n);
        known(Some(sums));
        sums
    })
}

/// `terms` of length `n`, summed every way.
fn work_out(terms: Terms, n: u64) -> Sums {
    let mut known = BTreeMap::new();
    let count = n as f64;
    match terms {
        Terms::Tenth => {
            let (single, before) = run_f32(0.0, 0.1, n);
            Sums {
                exact: count / 10.0,
                single,
                before,
                term: 0.1,
                pairs: in_pairs(n, 0.1, &mut known),
                double: run_f64(0.0, 0.1, n),
            }
        }
        Terms::BigFirst => {
            let (single, before) = run_f32(BIG, 1.0, n);
            Sums {
                exact: f64::from(BIG) + count,
                single,
                before,
                term: 1.0,
                pairs: in_pairs_with(n + 1, 0, (1.0, BIG), &mut known),
                double: run_f64(f64::from(BIG), 1.0, n),
            }
        }
        Terms::BigLast => {
            let (ones, _) = run_f32(0.0, 1.0, n);
            Sums {
                exact: f64::from(BIG) + count,
                single: ones + BIG,
                before: ones,
                term: BIG,
                pairs: in_pairs_with(n + 1, n, (1.0, BIG), &mut known),
                double: run_f64(0.0, 1.0, n) + f64::from(BIG),
            }
        }
    }
}

/// A long sum in f32, one term at a time and in pairs, and in f64,
/// against the exact answer.
#[derive(Clone, Debug)]
pub struct FloatSum {
    terms: Terms,
    /// Which of [`SUM_COUNTS`].
    stop: usize,
    sums: Sums,
}

impl FloatSum {
    /// `terms` (0: 0.1 repeated, 1: 2²⁴ then ones, 2: ones then 2²⁴) and
    /// `stop`, which of the counts from 10 (0) to 40 million (8).
    pub fn new(spec: &FigureSpec) -> Self {
        let terms = Terms::ALL[usize::try_from(spec.whole("terms", 0).clamp(0, 2)).unwrap_or(0)];
        let stop = usize::try_from(spec.whole("stop", 2).clamp(0, 8)).unwrap_or(2);
        Self {
            terms,
            stop,
            sums: summed(terms, SUM_COUNTS[stop]),
        }
    }

    fn count(&self) -> u64 {
        SUM_COUNTS[self.stop]
    }

    fn title(&self) -> String {
        let (n, big) = (grouped(u128::from(self.count())), big_text());
        match self.terms {
            Terms::Tenth => format!("0.1 added {n} times"),
            Terms::BigFirst => format!("{big}, then 1 added {n} times"),
            Terms::BigLast => format!("1 added {n} times, then {big}"),
        }
    }

    /// Each way of summing: its name, its result as text and as a value.
    fn rows(&self) -> [(&'static str, String, f64); 4] {
        let s = &self.sums;
        [
            ("exact answer", spaced(&s.exact.to_string()), s.exact),
            (
                "f32, one at a time",
                spaced(&s.single.to_string()),
                f64::from(s.single),
            ),
            (
                "f32, in pairs",
                spaced(&s.pairs.to_string()),
                f64::from(s.pairs),
            ),
            (
                "f64, one at a time",
                spaced(&s.double.to_string()),
                s.double,
            ),
        ]
    }

    /// How far `value` is from the exact answer, in words, and how bad
    /// that is.
    fn off(&self, value: f64) -> (String, &'static str) {
        let by = value - self.sums.exact;
        if by == 0.0 {
            return ("exact".to_owned(), "good");
        }
        let text = format!("off by {}{}", if by > 0.0 { "+" } else { "" }, short(by, 3));
        let class = if (by / self.sums.exact).abs() < 1e-4 {
            "warn"
        } else {
            "bad"
        };
        (text, class)
    }

    /// Why the f32 running sum does what it does, in two short lines.
    fn why(&self) -> (String, String) {
        let s = &self.sums;
        if self.terms == Terms::BigLast {
            return if f64::from(s.single) == s.exact {
                (
                    "the ones meet while the sum is small, and add up exactly".to_owned(),
                    format!("then one addition of {}, which also fits", big_text()),
                )
            } else {
                (
                    format!("even the ones stop at {}: the gap there is 2", big_text()),
                    "so the last of them were lost before the large term".to_owned(),
                )
            };
        }
        let gap = f64::from(s.before.next_up()) - f64::from(s.before);
        let landed = f64::from(s.single) - f64::from(s.before);
        let landed = if landed == 0.0 {
            "nothing".to_owned()
        } else if landed.to_string().len() <= 10 {
            landed.to_string()
        } else {
            format!("about {}", short(landed, 4))
        };
        (
            format!(
                "near {} the f32 gap is {}",
                spaced(&s.before.to_string()),
                gap_text(log2(gap))
            ),
            format!("so the last + {} added {landed}", s.term),
        )
    }
}

impl Figure for FloatSum {
    fn size(&self) -> (u32, u32) {
        (400, 246)
    }

    fn draw(&self) -> String {
        // Each bar is a sum against the exact answer, which ends at the
        // dashed line.
        const FULL: f64 = 230.0;
        let mut svg = Svg::new();
        svg.text((200.0, 16.0), "lf-mid lf-muted", &self.title());
        svg.line(
            (8.0 + FULL, 30.0),
            (8.0 + FULL, 200.0),
            "lf-line lf-thin lf-dash",
        );
        for (i, (label, text, value)) in self.rows().into_iter().enumerate() {
            let y = 44.0 + 46.0 * i as f64;
            svg.text((8.0, y), "lf-small", label);
            svg.text((392.0, y), "lf-end lf-mono lf-bold", &text);
            let share = (value / self.sums.exact).clamp(0.0, 1.25);
            let (off, class) = self.off(value);
            let fill = if i == 0 {
                "lf-soft".to_owned()
            } else {
                format!("lf-fill-{class}")
            };
            svg.rect((8.0, y + 7.0, FULL * share, 9.0), 2.0, &fill);
            if i > 0 {
                svg.text(
                    (392.0, y + 17.0),
                    &format!("lf-end lf-small lf-{class}"),
                    &off,
                );
            }
        }
        let (first, second) = self.why();
        svg.text((200.0, 220.0), "lf-mid lf-small lf-muted", &first);
        svg.text((200.0, 236.0), "lf-mid lf-small", &second);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "terms",
                "Add",
                &["0.1 × n", "2²⁴ + ones", "ones + 2²⁴"],
                Terms::ALL
                    .iter()
                    .position(|t| *t == self.terms)
                    .unwrap_or(0),
            ),
            slider(
                "n",
                "How many",
                (0.0, 8.0, 1.0),
                self.stop as f64,
                grouped(u128::from(self.count())),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        let was = (self.terms, self.stop);
        if let Some(terms) = action.picked("terms") {
            self.terms = Terms::ALL[terms.min(2)];
        }
        if let Some(n) = action.set("n")
            && n.is_finite()
        {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                self.stop = n.round().clamp(0.0, 8.0) as usize;
            }
        }
        if was != (self.terms, self.stop) {
            self.sums = summed(self.terms, self.count());
        }
    }

    fn readout(&self) -> String {
        let rows = self.rows();
        let told: Vec<String> = rows[1..]
            .iter()
            .map(|(label, text, value)| format!("{label} gives {text} ({})", self.off(*value).0))
            .collect();
        format!(
            "{}: the exact answer is {}; {}.{}",
            self.title(),
            rows[0].1,
            told.join("; "),
            if self.sums.stalled() {
                " The f32 running sum has stopped growing: adding another term changes nothing."
            } else {
                ""
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "terms" => want == self.terms.name(),
            "n" => want.parse() == Ok(self.count()),
            "stalled" => (want == "1") == self.sums.stalled(),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use learn_types::{Answer, Step};

    use super::*;

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn slide(id: &str, to: f64) -> Action {
        Action::Set(id.to_owned(), to)
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The figure and the goal of the lesson's question `key`.
    fn goal(key: &str) -> (Box<dyn Figure>, String) {
        let lesson = floats();
        let question = lesson
            .questions()
            .find(|q| q.id == format!("bits.floats.{key}"))
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    #[test]
    fn the_lesson_is_the_shape_the_rules_ask() {
        let lesson = floats();
        assert_eq!(lesson.id, "bits.floats");
        assert!(
            (16..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((7..=10).contains(&questions.len()), "{}", questions.len());
        let goals = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(
            goals >= 2 && numbers >= 3,
            "{goals} goals, {numbers} numbers"
        );
        // Never three texts in a row, a figure is followed by something to
        // do, and it ends on what he can do now.
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {at}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(at + 1), Some(Step::Question(_))));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        let mut figures: Vec<&str> = lesson
            .steps
            .iter()
            .filter_map(|s| match s {
                Step::Figure { figure, .. } => Some(figure.id.as_str()),
                _ => None,
            })
            .collect();
        figures.sort_unstable();
        figures.dedup();
        assert_eq!(
            figures,
            ["float-bits", "float-gap", "float-line", "float-sum"]
        );
        assert!(figure(&fig("float-nothing")).is_none());
    }

    /// The numbers the lesson's text states, each from real arithmetic.
    #[test]
    fn the_text_states_true_numbers() {
        let lesson = floats();
        let all: String = lesson
            .steps
            .iter()
            .map(|s| match s {
                Step::Text { body } => body.clone(),
                Step::Question(q) => format!("{} {}", q.prompt, q.explain),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Do { body } => body.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let says = |text: &str| assert!(all.contains(text), "the lesson does not say {text}");
        // 0.1 in f32, to the last digit, and its neighbour below is worse.
        says(&exact(0.1_f32));
        assert_eq!(exact(0.1), "0.100000001490116119384765625");
        let (above, below) = (
            f64::from(0.1_f32) - 0.1,
            0.1 - f64::from(0.1_f32.next_down()),
        );
        assert!(above > 0.0 && below > above);
        assert_eq!(
            format!("{:023b}", 0.1_f32.to_bits() & 0x7F_FFFF),
            "10011001100110011001101"
        );
        // −0.75 and its hex.
        assert_eq!((-0.75_f32).to_bits(), 0xBF40_0000);
        says("0xBF400000");
        assert_eq!((-0.75_f32).to_bits() >> 23 & 0xFF, 126);
        // 0.1 + 0.2 in f64, and the f32 that happens to agree.
        assert_eq!((0.1_f64 + 0.2).to_string(), "0.30000000000000004");
        // The same nineteen digits of each as the text gives, cut short.
        let (sum, three) = (0.1_f64 + 0.2, 0.3_f64);
        assert!(sum > three && sum == three.next_up());
        says(&format!("{}…", &format!("{sum:.25}")[..21]));
        says(&format!("{}…", &format!("{three:.25}")[..21]));
        says("0.3000000000000000444…");
        says("0.2999999999999999888…");
        assert!(format!("{:.25}", 0.1_f64).starts_with("0.1000000000000000055"));
        assert!(format!("{:.25}", 0.2_f64).starts_with("0.2000000000000000111"));
        let (a, b, c) = (0.1_f32, 0.2_f32, 0.3_f32);
        assert_eq!(a + b, c);
        // The gaps: 128 s at today's timestamps, 2 at 2²⁴, and in f64.
        let stamp = 1.8e9_f32;
        assert!(stamp > f32_two(30) && stamp < f32_two(31));
        assert_eq!(stamp.next_up() - stamp, 128.0);
        let wide = 1.8e9_f64;
        assert_eq!(wide.next_up() - wide, two(30 - 52));
        assert!(
            (two(30 - 52) * 1e6 - 0.25).abs() < 0.02,
            "a quarter of a microsecond"
        );
        assert_eq!(BIG, f32_two(24));
        assert_eq!(BIG + 1.0, BIG);
        assert_eq!((BIG + 1.0) + 1.0, BIG);
        assert_eq!(BIG + (1.0 + 1.0), 16_777_218.0);
        assert_eq!(f64_two(53) + 1.0, f64_two(53));
        assert_eq!(f64_two(53), 9_007_199_254_740_992.0);
        // Special values.
        let (large, ten) = (1e38_f32, 10.0_f32);
        assert_eq!(large * ten, f32::INFINITY);
        let (nan, same) = (f32::from_bits(0x7FC0_0000), f32::from_bits(0x7FC0_0000));
        let ordered = nan < 1.0 || nan >= 1.0;
        assert!(nan != same && !ordered && (nan + 1.0).is_nan());
        let (zero, minus_zero) = (0.0_f32, -0.0_f32);
        assert!(zero == minus_zero && zero.to_bits() != minus_zero.to_bits());
        assert_eq!(f32::MIN_POSITIVE, f32_two(-126));
        // The formats.
        assert_eq!(FORMATS[0].largest(), 65_504.0);
        assert!((FORMATS[1].largest() / 3.4e38 - 1.0).abs() < 0.01);
        assert_eq!(FORMATS[2].largest(), f64::from(f32::MAX));
        assert_eq!(FORMATS[3].largest(), f64::MAX);
        assert_eq!(two(FORMATS[1].gap(0)), 1.0 / 128.0);
        assert_eq!(two(FORMATS[1].gap(-1)), 1.0 / 256.0);
        assert_eq!(f64::from(0.5_f32.next_up() - 0.5), two(-24));
        assert!((two(-24) / 6e-8 - 1.0).abs() < 0.01);
        // The running sum of 0.1: what each 0.1 goes in as, and from where.
        for power in [19, 20] {
            let at = f32_two(power);
            assert_eq!((at + 0.1) - at, 0.125, "from 2^{power}");
        }
        assert_eq!(f32_two(19), 524_288.0);
        assert_eq!(f32_two(21) + 0.1, 2_097_152.0);
        let (over, under) = (f32_two(16), f32_two(17));
        assert_eq!((over + 0.1) - over, 0.101_562_5);
        assert_eq!((under + 0.1) - under, 0.093_75);
    }

    #[test]
    fn numbers_are_written_right() {
        assert_eq!(sup(-23), "⁻²³");
        assert_eq!(pow2(24), "2²⁴");
        assert_eq!(log2(two(-7)), -7);
        assert_eq!(log2(4.0), 2);
        assert_eq!(spaced("-1087937.5"), "−1\u{202f}087\u{202f}937.5");
        assert_eq!(spaced("999"), "999");
        assert_eq!(short(958.34, 3), "958");
        assert_eq!(short(0.000_976_562_5, 3), "0.000977");
        assert_eq!(short(-1.332_88e-6, 3), "−1.33 × 10⁻⁶");
        assert_eq!(short(f64::from(f32::MAX), 8), "3.4028235 × 10³⁸");
        assert_eq!(short(0.0, 3), "0");
        assert_eq!(gap_text(1), "2");
        assert_eq!(gap_text(-7), "2⁻⁷ = 0.0078125");
        assert_eq!(gap_text(-23), "2⁻²³ ≈ 1.19 × 10⁻⁷");
    }

    #[test]
    fn the_bits_of_an_f32_read_as_its_value() {
        let one = FloatBits::new(&fig("float-bits"));
        assert_eq!(one.bits, 0x3F80_0000);
        assert_eq!((one.sign(), one.field(), one.mantissa()), (0, 127, 0));
        assert!(one.reached("value=1&exponent=0&kind=normal&bits=0x3F800000"));
        assert!(one.readout().contains("0x3F800000"));
        let tenth = FloatBits::new(&fig("float-bits").set("value", 0.1));
        assert_eq!(tenth.bits, 0x3DCC_CCCD);
        assert_eq!(tenth.exponent(), -4);
        assert_eq!(tenth.shown(), "= 0.100000001490116119384765625");
        assert_eq!(tenth.working(), "+ 1.60000002384185791015625 × 2⁻⁴");
        assert_eq!(
            f64::from(tenth.digits()) * two(tenth.exponent()),
            f64::from(0.1_f32)
        );
        let drawn = tenth.draw();
        assert!(drawn.contains("data-hit=\"bit:31\"") && drawn.contains("data-hit=\"bit:0\""));
        assert!(drawn.contains("0x3DCCCCCD") && drawn.contains("exponent 123 − 127 = −4"));
        assert_eq!(drawn.matches("data-hit").count(), 32);
        let hex = FloatBits::new(&fig("float-bits").set("bits", "0x40490FDB"));
        assert!(hex.reached("value=3.1415927"));
    }

    #[test]
    fn minus_three_quarters_is_three_presses_from_one() {
        let (mut f, goal) = goal("minus075");
        assert!(!f.reached(&goal));
        // The sign, the exponent 127 → 126, the mantissa's ½.
        for bit in ["bit:31", "bit:23", "bit:22"] {
            f.act(&hit(bit));
        }
        assert!(f.reached(&goal), "{}", f.readout());
        assert!(f.reached("bits=BF400000&sign=1&exponent=-1"));
        assert!(f.readout().contains("−0.75"));
    }

    #[test]
    fn the_special_values_are_read_from_the_fields() {
        let mut f = FloatBits::new(&fig("float-bits"));
        // 2.5 and 6.5 by their bits: exponent 128 and 129.
        for bit in (23..=30).map(|b| format!("bit:{b}")) {
            f.act(&hit(&bit));
        }
        f.act(&hit("bit:21"));
        assert!(f.reached("value=2.5"), "{}", f.readout());
        for bit in ["bit:23", "bit:22", "bit:21", "bit:20"] {
            f.act(&hit(bit));
        }
        assert!(f.reached("value=6.5"), "{}", f.readout());
        // All ones in the exponent: infinity, and with a mantissa bit NaN.
        let mut f = FloatBits::new(&fig("float-bits").set("value", "inf"));
        assert!(f.reached("kind=infinity&value=inf") && f.shown() == "= +∞");
        assert!(
            !f.controls()
                .iter()
                .any(|c| matches!(c, Control::Button { id: "up", enabled, .. } if *enabled))
        );
        f.act(&hit("bit:5"));
        assert!(f.reached("kind=nan&value=nan"), "{}", f.readout());
        f.act(&press("up"));
        assert!(f.reached("kind=nan"));
        // Zero, minus zero, and the subnormals beside them.
        f.act(&choose("preset", 5));
        assert!(f.reached("kind=subnormal&bits=1"));
        assert_eq!(f.shown(), "≈ 1.4012985 × 10⁻⁴⁵");
        f.act(&press("down"));
        assert!(f.reached("kind=zero&sign=0") && f.shown() == "= 0");
        f.act(&press("down"));
        assert!(f.reached("kind=subnormal&sign=1"));
        f.act(&press("up"));
        assert!(f.reached("kind=zero&sign=1&value=0") && f.shown() == "= −0");
        // Neighbours: the float after 2²⁴ is two further on.
        f.act(&choose("preset", 2));
        assert_eq!(f.shown(), "= 16\u{202f}777\u{202f}216");
        f.act(&press("up"));
        assert!(f.reached("value=16777218"));
        f.act(&choose("preset", 3));
        assert_eq!(f.shown(), "≈ 3.4028235 × 10³⁸");
        f.act(&press("up"));
        assert!(f.reached("kind=infinity"));
        f.act(&choose("preset", 1));
        f.act(&press("down"));
        assert!(f.reached("bits=3DCCCCCC"));
        assert_eq!(f.shown(), "= 0.0999999940395355224609375");
    }

    #[test]
    fn a_toy_float_doubles_its_gap() {
        let line = FloatLine::new(&fig("float-line"));
        let values: Vec<f64> = line.floats().into_iter().map(|(v, _)| v).collect();
        assert_eq!(
            values,
            [
                0.0, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 12.0,
                14.0
            ]
        );
        assert_eq!(
            (0..4).map(|e| two(line.gap(e))).collect::<Vec<_>>(),
            [0.25, 0.5, 1.0, 2.0]
        );
        assert!(
            line.reached("stored=5&exact=0&bits=2"),
            "{}",
            line.readout()
        );
        assert!(line.readout().contains("0.25 from 1 to 2"));
        assert!(
            line.readout()
                .contains("x = 5.25 is stored as 5, off by 0.25")
        );
        let drawn = line.draw();
        assert!(drawn.contains("stored as 5") && drawn.contains("¼") && drawn.contains("½"));
    }

    #[test]
    fn eleven_needs_a_third_mantissa_bit() {
        let (mut f, goal) = goal("eleven");
        // Halfway between 10 and 12: the tie goes to the even one.
        assert!(f.reached("stored=12") && !f.reached(&goal));
        f.act(&slide("bits", 1.0));
        assert!(f.reached("stored=12"));
        f.act(&slide("bits", 3.0));
        assert!(f.reached(&goal) && f.reached("exact=1"), "{}", f.readout());
        assert!(f.draw().contains("stored exactly"));
    }

    #[test]
    fn a_toy_float_rounds_overflows_and_has_subnormals() {
        let mut line = FloatLine::new(&fig("float-line").set("bits", 2).set("x", 5.5));
        assert!(line.reached("stored=6"), "5.5 ties to 6 = 1.10 × 4");
        line.act(&slide("x", 6.5));
        assert!(line.reached("stored=6"), "6.5 ties to 6 as well");
        line.act(&slide("x", 14.875));
        assert!(line.reached("stored=14"));
        line.act(&slide("x", 15.0));
        assert!(
            line.reached("stored=inf"),
            "halfway to 16 rounds up and out"
        );
        assert!(line.draw().contains("infinity") && line.readout().contains("infinity"));
        // Below 1 there is nothing but zero, until the subnormals fill it.
        line.act(&slide("x", 0.375));
        assert!(line.reached("stored=0&sub=0"));
        line.act(&press("sub"));
        assert!(line.reached("stored=0.5&sub=1"), "0.375 ties to 0.5 = 0.10");
        line.act(&slide("x", 0.25));
        assert!(line.reached("stored=0.25&exact=1"));
        assert_eq!(line.floats().len(), 20);
        line.act(&slide("x", 99.0));
        assert!(line.reached("x=16"));
    }

    #[test]
    fn the_formats_are_worked_out_as_the_real_ones_are() {
        for e in GAP_LEAST..=GAP_MOST {
            let top = e.max(0);
            let (single, double) = (&FORMATS[2], &FORMATS[3]);
            assert_eq!(
                measured_f32(top, e),
                (single.gap(top), single.plus_one(e)),
                "f32 at 2^{e}"
            );
            assert_eq!(
                measured_f64(top, e),
                (double.gap(top), double.plus_one(e)),
                "f64 at 2^{e}"
            );
            assert_eq!(f64::from(f32_two(e)), two(e));
            assert_eq!(f64_two(e), two(e));
        }
        // f32's gap formula, 2^(e−23), wherever x is.
        for x in [1.0_f32, 3.0, 1000.0, 1.8e9, 0.1] {
            let e = log2(f64::from(x));
            assert_eq!(f64::from(x.next_up() - x), two(FORMATS[2].gap(e)), "{x}");
        }
        // Whole numbers are exact up to 2^(mantissa + 1): 2048 for f16.
        let (half, brain) = (&FORMATS[0], &FORMATS[1]);
        assert_eq!(half.plus_one(10), Added::Exact);
        assert_eq!(half.plus_one(11), Added::OneLost);
        assert_eq!(half.plus_one(15), Added::OneLost);
        assert_eq!(half.plus_one(16), Added::TooLarge);
        assert_eq!(half.plus_one(-10), Added::Exact);
        assert_eq!(half.plus_one(-11), Added::XLost);
        assert_eq!(two(half.gap(0)), 1.0 / 1024.0);
        assert_eq!(
            two(half.gap(-20)),
            two(-24),
            "subnormals keep the smallest gap"
        );
        assert_eq!(brain.plus_one(7), Added::Exact);
        assert_eq!(brain.plus_one(8), Added::OneLost);
        assert_eq!(brain.plus_one(-8), Added::XLost);
        assert_eq!(brain.plus_one(60), Added::OneLost);
    }

    #[test]
    fn adding_one_is_lost_at_two_to_the_24() {
        let (mut f, goal) = goal("absorb");
        assert!(f.reached("e=10&f16=exact&bf16=lost&f32=exact&f64=exact"));
        assert!(!f.reached(&goal));
        f.act(&slide("e", 23.0));
        assert!(f.reached("f32=exact"));
        f.act(&press("double"));
        assert!(f.reached(&goal) && f.reached("f32=lost&f64=exact&f16=overflow"));
        let told = f.readout();
        assert!(
            told.contains("x = 2²⁴ = 16\u{202f}777\u{202f}216"),
            "{told}"
        );
        assert!(
            told.contains("f32: the gap after x is 2, so x + 1 = x"),
            "{told}"
        );
        assert!(
            told.contains("f16: x is past its largest value, 65\u{202f}504"),
            "{told}"
        );
        let drawn = f.draw();
        assert!(drawn.contains("x + 1 = x") && drawn.contains("x is too large"));
        assert!(drawn.contains("gap after x: 2¹"));
        // And the other way: a small x added to 1.
        f.act(&slide("e", -8.0));
        assert!(f.reached("bf16=lost&f16=exact&f32=exact"));
        assert!(f.draw().contains("x + 1 = 1") && f.draw().contains("gap after 1: 2⁻⁷"));
        assert!(f.readout().contains("x = 2⁻⁸ = 0.00390625"));
        f.act(&slide("e", -24.0));
        assert!(f.reached("f32=lost&f64=exact") && f.readout().contains("≈ 5.96 × 10⁻⁸"));
        f.act(&press("half"));
        assert!(f.reached("e=-24"));
        f.act(&slide("e", 53.0));
        assert!(f.reached("f64=lost"));
        f.act(&press("half"));
        assert!(f.reached("f64=exact&e=52"));
    }

    #[test]
    fn a_long_sum_drifts_and_then_stops() {
        let all: Vec<Sums> = SUM_COUNTS
            .iter()
            .map(|n| summed(Terms::Tenth, *n))
            .collect();
        let at = |stop: usize| all[stop];
        assert_eq!(at(0).single, 1.000_000_1);
        assert_eq!(at(0).double, 0.999_999_999_999_999_9);
        assert_eq!(at(5).single, 100_958.34);
        assert_eq!(at(5).exact, 100_000.0);
        assert_eq!(
            f64::from(at(5).single) - f64::from(at(5).before),
            0.101_562_5
        );
        assert_eq!(at(6).single, 1_087_937.0);
        assert!(!at(6).stalled());
        assert_eq!(at(7).single, 2_097_152.0);
        assert_eq!(at(7).single, f32_two(21));
        assert!(at(7).stalled() && at(8).stalled());
        assert_eq!(at(8).single, at(7).single);
        // In pairs it is never more than one f32 gap off, and in f64 it
        // is right to nine digits.
        for stop in 0..SUM_COUNTS.len() {
            let s = at(stop);
            let nearest = s.exact as f32;
            let gap = f64::from(nearest.next_up()) - f64::from(nearest);
            assert!((f64::from(s.pairs) - s.exact).abs() <= gap, "{stop}");
            assert!((s.double / s.exact - 1.0).abs() < 1e-9, "{stop}");
        }
        // The early stop gives what the whole loop gives.
        let mut whole = 0.0_f32;
        let mut stalled_at = 0_u64;
        for n in 1..=20_000_000_u64 {
            let before = whole;
            whole += 0.1;
            if whole == before && stalled_at == 0 {
                stalled_at = n;
            }
        }
        assert_eq!(whole, at(7).single);
        assert!(
            (18_000_000..18_100_000).contains(&stalled_at),
            "{stalled_at}"
        );
    }

    #[test]
    fn sums_in_pairs_are_the_sums_by_halves() {
        fn halves(terms: &[f32]) -> f32 {
            match terms {
                [] => 0.0,
                [one] => *one,
                _ => {
                    let (left, right) = terms.split_at(terms.len() / 2);
                    halves(left) + halves(right)
                }
            }
        }
        for n in [1_u64, 2, 3, 10, 1_000, 4_097] {
            let mut known = BTreeMap::new();
            let length = usize::try_from(n).expect("small");
            assert_eq!(in_pairs(n, 0.1, &mut known), halves(&vec![0.1; length]));
            let mut first = vec![1.0; length + 1];
            first[0] = BIG;
            assert_eq!(
                in_pairs_with(n + 1, 0, (1.0, BIG), &mut BTreeMap::new()),
                halves(&first)
            );
            let mut last = vec![1.0; length + 1];
            last[length] = BIG;
            assert_eq!(
                in_pairs_with(n + 1, n, (1.0, BIG), &mut BTreeMap::new()),
                halves(&last)
            );
        }
    }

    #[test]
    fn the_running_sum_stops_at_twenty_million() {
        let (mut f, goal) = goal("stall");
        assert!(f.reached("n=1000&terms=tenth&stalled=0") && !f.reached(&goal));
        assert!(
            f.readout()
                .contains("f32, one at a time gives 99.99905 (off by −0.000954)")
        );
        f.act(&slide("n", 5.0));
        assert!(f.reached("n=1000000&stalled=0"));
        let drawn = f.draw();
        assert!(drawn.contains("100\u{202f}958.34") && drawn.contains("off by +958"));
        assert!(drawn.contains("the f32 gap is 2⁻⁷ = 0.0078125"));
        assert!(drawn.contains("so the last + 0.1 added 0.1015625"));
        f.act(&slide("n", 7.0));
        assert!(f.reached(&goal), "{}", f.readout());
        assert!(
            f.readout().contains("2\u{202f}097\u{202f}152")
                && f.readout().contains("stopped growing")
        );
        assert!(f.draw().contains("so the last + 0.1 added nothing"));
    }

    #[test]
    fn the_order_of_a_sum_matters() {
        let mut f = FloatSum::new(&fig("float-sum").set("terms", 1).set("stop", 0));
        // The large number first: every 1 after it is absorbed.
        assert!(f.reached("terms=big-first&stalled=1&n=10"));
        assert_eq!(f.sums.single, BIG);
        assert_eq!(f.sums.exact, 16_777_226.0);
        assert!(f.draw().contains("the f32 gap is 2") && f.draw().contains("added nothing"));
        // The ones first: they add up, and the total fits.
        f.act(&choose("terms", 2));
        assert!(f.reached("terms=big-last&stalled=0"));
        assert_eq!(f64::from(f.sums.single), f.sums.exact);
        assert!(
            f.readout()
                .contains("f32, one at a time gives 16\u{202f}777\u{202f}226 (exact)")
        );
        f.act(&slide("n", 6.0));
        assert_eq!(f64::from(f.sums.single), f.sums.exact);
        assert_eq!(f.sums.double, f.sums.exact);
        // Past 2²⁴ ones, even they stop adding up.
        f.act(&slide("n", 7.0));
        assert_eq!(f.sums.single, 2.0 * BIG);
        assert!(
            f.draw()
                .contains("even the ones stop at 16\u{202f}777\u{202f}216")
        );
        f.act(&choose("terms", 0));
        assert!(f.reached("terms=tenth&n=20000000&stalled=1"));
    }

    /// Every number the attribute `name` has in a drawing.
    fn attribute(drawing: &str, name: &str) -> Vec<f64> {
        drawing
            .split(&format!(" {name}=\""))
            .skip(1)
            .filter_map(|rest| rest.split('"').next()?.parse().ok())
            .collect()
    }

    /// About how wide a text is drawn, from its size class.
    fn width(class: &str, text: &str) -> f64 {
        let each = if class.contains("lf-digit") {
            12.0
        } else if class.contains("lf-big") {
            9.2
        } else if class.contains("lf-small") {
            5.8
        } else if class.contains("lf-tiny") {
            5.0
        } else {
            6.9
        };
        let mono = if class.contains("lf-mono") { 1.15 } else { 1.0 };
        text.chars().count() as f64 * each * mono
    }

    /// No browser draws these in a test, so this holds every drawing to
    /// its box by its numbers: each point, each box, and each text by
    /// its likely width.
    #[test]
    fn every_drawing_stays_inside_its_box() {
        let mut specs = vec![fig("float-sum").set("stop", 8)];
        for value in ["1", "0.1", "-0.75", "inf", "nan", "3.4028235e38", "1e-45"] {
            specs.push(fig("float-bits").set("value", value));
        }
        for bits in ["807FFFFF", "FFFFFFFF", "00800000", "3FFFFFFF"] {
            specs.push(fig("float-bits").set("bits", bits));
        }
        for bits in 1..=3 {
            for x in [0.0, 0.375, 5.25, 11.0, 14.875, 16.0] {
                let line = fig("float-line").set("bits", bits).set("x", x);
                specs.push(line.clone().set("sub", 1));
                specs.push(line);
            }
        }
        for e in GAP_LEAST..=GAP_MOST {
            specs.push(fig("float-gap").set("e", e));
        }
        for terms in 0..3 {
            for stop in 0..=5 {
                specs.push(fig("float-sum").set("terms", terms).set("stop", stop));
            }
        }
        for spec in specs {
            let f = figure(&spec).expect("the figure exists");
            let (w, h) = f.size();
            let (w, h) = (f64::from(w), f64::from(h));
            let drawn = f.draw();
            let said = format!("{spec:?}");
            for name in ["x", "x1", "x2", "cx"] {
                for at in attribute(&drawn, name) {
                    assert!((0.0..=w).contains(&at), "{said}: {name} = {at}");
                }
            }
            for name in ["y", "y1", "y2", "cy"] {
                for at in attribute(&drawn, name) {
                    assert!((0.0..=h).contains(&at), "{said}: {name} = {at}");
                }
            }
            for rect in drawn.split("<rect").skip(1) {
                let of = |name: &str| attribute(rect, name).first().copied().unwrap_or(0.0);
                assert!(of("x") + of("width") <= w, "{said}: a box is too wide");
                assert!(of("y") + of("height") <= h, "{said}: a box is too tall");
                assert!(of("width") >= 0.0 && of("height") >= 0.0, "{said}");
            }
            for text in drawn.split("<text").skip(1) {
                let x = attribute(text, "x")[0];
                let class = text.split('"').nth(5).expect("a class");
                let body = text
                    .split_once('>')
                    .and_then(|(_, rest)| rest.split_once("</text>"))
                    .map_or("", |(body, _)| body);
                let wide = width(class, body);
                let (left, right) = if class.contains("lf-mid") {
                    (x - wide / 2.0, x + wide / 2.0)
                } else if class.contains("lf-end") {
                    (x - wide, x)
                } else {
                    (x, x + wide)
                };
                assert!(
                    left >= -4.0 && right <= w + 4.0,
                    "{said}: \"{body}\" runs from {left} to {right}"
                );
            }
        }
    }

    #[test]
    fn every_goal_starts_unreached_and_every_figure_fits() {
        let lesson = floats();
        for question in lesson.questions() {
            if let Answer::Goal { goal } = &question.answer {
                let spec = question.figure.as_ref().expect("a goal has a figure");
                let start = figure(spec).expect("the figure exists");
                assert!(!start.reached(goal), "{}", question.id);
            }
        }
        for id in ["float-bits", "float-line", "float-gap", "float-sum"] {
            let f = figure(&fig(id)).expect("the figure exists");
            let (w, h) = f.size();
            assert!(w <= 400 && h <= 340, "{id} is {w} by {h}");
            assert!(f.controls().len() <= 4, "{id}");
            assert!(f.readout().ends_with('.'), "{id}: {}", f.readout());
            assert!(f.ticking().is_none());
        }
    }
}
