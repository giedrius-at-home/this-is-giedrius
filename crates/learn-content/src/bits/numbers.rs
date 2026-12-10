//! The first three lessons: bits as numbers, bytes in memory, negatives.

use learn_types::{Lesson, fig};

pub fn binary() -> Lesson {
    Lesson::new("bits", "binary", "Two symbols are enough", 12)
        .summary("Read and write any whole number with switches, and know at a glance how many bits a thing needs.")
        .text(
            "A computer is built from **switches**. Each one is a transistor that either lets current through or does not. That is all the hardware can hold: on or off, which we write as `1` and `0`. One switch is one **bit**.

Everything else, numbers, text, model weights, this sentence, is a way of *reading* rows of switches. This lesson is about the first reading: whole numbers.",
        )
        .figure(
            fig("bit-register").set("bits", 3),
            "Three switches. Press them, and count how many different patterns you can make.",
        )
        .number(
            "three",
            "How many different patterns can three bits make?",
            8.0,
            "patterns",
            "Each bit has two states, and the bits are independent: 2 × 2 × 2 = 8. The patterns are 000, 001, 010, 011, 100, 101, 110, 111.",
        )
        .text(
            "Every bit you add **doubles** the number of patterns: each old pattern now exists twice, once with the new bit off and once with it on. So *n* bits make 2ⁿ patterns.

This one fact answers most sizing questions you will meet. Slide to see how fast it grows.",
        )
        .figure(
            fig("patterns").set("bits", 3),
            "Each level of the tree is one more bit. Find how many bits it takes to pass a million.",
        )
        .number(
            "gpus",
            "A cluster has 1 000 GPUs and each needs its own id. What is the smallest number of bits an id can have?",
            10.0,
            "bits",
            "9 bits make 512 patterns, which is too few. 10 bits make 1 024, which is enough. In general you need the smallest n with 2ⁿ ≥ the count.",
        )
        .hint("Find the smallest n where 2ⁿ is at least 1 000.")
        .text(
            "Patterns become **numbers** by place value, exactly as in decimal. In 507, the digits are worth 100, 10 and 1: powers of ten. In binary each place is worth a power of **two**: 1, 2, 4, 8, 16, …

The number is the sum of the places that are on.",
        )
        .figure(
            fig("bit-register").set("bits", 8).set("value", 5),
            "Each bit shows what it is worth. Turn some on and watch the sum.",
        )
        .goal(
            "make37",
            "Make the register hold 37.",
            fig("bit-register").set("bits", 8),
            "value=37",
            "37 = 32 + 4 + 1, so the bits worth 32, 4 and 1 are on: 0010 0101. To convert by hand, take the largest power of two that fits, subtract, and repeat.",
        )
        .hint("Start from the largest place that fits into 37, which is 32. What is left?")
        .goal(
            "make200",
            "Now make 200.",
            fig("bit-register").set("bits", 8),
            "value=200",
            "200 = 128 + 64 + 8: 1100 1000.",
        )
        .number(
            "max8",
            "What is the largest number eight bits can hold?",
            255.0,
            "",
            "All eight on: 128 + 64 + 32 + 16 + 8 + 4 + 2 + 1 = 255. There are 2⁸ = 256 patterns, and one of them is zero, so the largest is 2⁸ − 1. The same holds for any width: n bits reach 2ⁿ − 1.",
        )
        .text(
            "**Counting** in binary works like an odometer. Add one to the last place; if it was already 1 it goes back to 0 and **carries** into the next place, which may carry again.

Press + 1 below and watch which bits change.",
        )
        .figure(
            fig("bit-register").set("bits", 4).set("value", 5).set("count", 1),
            "Count up from 5. The bits that changed on the last step are outlined.",
        )
        .choice(
            "ripple",
            "The register holds 0111. You add one. How many bits change?",
            &["1", "2", "3", "4"],
            3,
            "0111 + 1 = 1000. The carry runs through every 1 on its way up, so all four bits flip. That run is called a carry ripple, and in a later lesson it decides how fast a processor can add.",
        )
        .text(
            "Widths you will meet every day:

- **8 bits** are a **byte**. Memory is counted and addressed in bytes.
- Integer types come in 8, 16, 32 and 64 bits: `u8`, `u16`, `u32`, `u64` in Rust; `uint8` … `uint64` in NumPy.
- 2¹⁰ = 1 024, close to a thousand. So 2²⁰ is about a million, 2³⁰ about a billion, 2⁴⁰ about a trillion. This is where KiB, MiB, GiB come from.
- 2³² is about 4.3 billion. A 32-bit address can name 4 GiB of bytes and no more, which is why machines moved to 64 bits.",
        )
        .choice(
            "vocab",
            "A tokenizer has 50 000 tokens. What is the smallest unsigned integer type that can hold any token id?",
            &["u8", "u16", "u32", "u64"],
            1,
            "u8 stops at 255. u16 reaches 2¹⁶ − 1 = 65 535, which covers 50 000. Storing ids as u16 in place of u64 makes a tokenized dataset four times smaller, and that is the kind of choice the Data systems stage is about.",
        )
        .about(
            "billion",
            "A model has 2³³ parameters. About how many billion is that?",
            8.0,
            0.7,
            "billion",
            "2³⁰ is about a billion, and 2³³ = 2³ × 2³⁰ = 8 × 2³⁰, so about 8 billion (8.59 billion exactly). Splitting an exponent into tens and a remainder is the fastest way to size anything.",
        )
        .hint("2³³ = 2³ × 2³⁰, and 2³⁰ is about a billion.")
        .text(
            "**What you can do now**

- Read a binary number as a sum of powers of two, and write one by taking the largest power that fits.
- Say how many values n bits hold (2ⁿ) and the largest of them (2ⁿ − 1).
- Estimate powers of two from 2¹⁰ ≈ 10³.

Next: how these bits are grouped into bytes and laid out in memory.",
        )
}

pub fn bytes() -> Lesson {
    Lesson::new("bits", "bytes", "Hex, bytes and what memory looks like", 13)
        .summary("Read hex, find a value's bytes in memory, and see why the same bytes can be a number, a float or text.")
        .text(
            "Binary is exact but long: a 64-bit address is 64 digits. People use **hexadecimal** (hex) as shorthand. One hex digit stands for exactly **four bits**, so it has 16 values: `0`–`9`, then `A`–`F` for ten to fifteen.

Because four bits map to one digit, converting is a lookup, not arithmetic. Hex is written with a `0x` in front.",
        )
        .figure(
            fig("bit-register").set("bits", 8).set("hex", 1).set("value", 165),
            "Each group of four bits has its hex digit beneath. Change bits and watch only that group's digit move.",
        )
        .goal(
            "makec3",
            "Make the register hold 0xC3.",
            fig("bit-register").set("bits", 8).set("hex", 1),
            "hex=C3",
            "C is twelve, 1100. 3 is 0011. So 0xC3 is 1100 0011. Each digit is converted by itself, which is the whole point of hex.",
        )
        .hint("Convert each digit by itself: C is 12, which is 8 + 4.")
        .word(
            "f0",
            "Write 1111 0000 in hex.",
            &["0xF0", "F0"],
            "1111 is fifteen, F. 0000 is 0. So 0xF0. Two hex digits always make one byte, which is why bytes are nearly always printed as two hex digits.",
        )
        .number(
            "ff",
            "What is 0xFF in decimal?",
            255.0,
            "",
            "F F is 1111 1111: all eight bits on, 255. You will see 0xFF constantly as \"the largest byte\" and as a mask that keeps the lowest eight bits.",
        )
        .text(
            "**Memory** is one long row of bytes. Each byte has a number, its **address**, and the processor reads or writes memory by address. A pointer in C or Rust, a reference in Python: underneath, each is an address.

A 32-bit number needs four bytes, so it takes four addresses in a row. That raises a question with no natural answer: which end of the number goes at the lowest address?",
        )
        .figure(
            fig("byte-order"),
            "Switch the byte order and watch where each byte lands. Try the number 1.",
        )
        .text(
            "**Little-endian** puts the *least* significant byte first. x86 and ARM machines, so nearly every server and laptop, work this way. **Big-endian** puts the most significant byte first, as you would write it. Network protocols use big-endian, which is why it is also called network byte order.

It matters whenever bytes leave one program: files, sockets, a hex dump. Parquet and Arrow, for instance, fix little-endian in their specifications so any reader agrees.",
        )
        .word(
            "first",
            "On your x86 laptop, a `u32` holding 0x0A0B0C0D sits at address 0x2000. What byte is at address 0x2000? Answer in hex.",
            &["0x0D", "0D", "D", "0xD"],
            "x86 is little-endian, so the least significant byte, 0x0D, comes first. Address 0x2001 holds 0x0C, 0x2002 holds 0x0B and 0x2003 holds 0x0A.",
        )
        .hint("Little-endian: the least significant byte goes to the lowest address.")
        .text(
            "Now the most important idea in this lesson. **Bytes carry no meaning.** Memory does not record whether four bytes are an integer, a float or text. The program reading them decides, and a different reader gets a different answer from the same bytes.",
        )
        .figure(
            fig("reinterpret"),
            "The same four bytes, read four ways. Press a hex digit and give it a new value, or pick another starting point.",
        )
        .choice(
            "allones",
            "These bytes are FF FF FF FF. As a u32 they read 4 294 967 295. What do they read as an i32?",
            &["4 294 967 295", "−1", "−2 147 483 648", "0"],
            1,
            "As a signed 32-bit integer, all ones is −1. The next lesson shows why. The bytes did not change; the reading did. This is exactly what happens when a NumPy array is viewed with another dtype, or a file is read with the wrong schema.",
        )
        .with(fig("reinterpret").set("preset", 2))
        .goal(
            "ok",
            "Make the bytes read as the text \"OK\" (then zeros). In ASCII, O is 0x4F and K is 0x4B.",
            fig("reinterpret").set("preset", 3),
            "text=OK",
            "Text is bytes read through a table. ASCII gives each English letter one byte: 0x41 is A, 0x61 is a, 0x30 is the character 0. UTF-8 extends the same table to every script by using more bytes for other characters.",
        )
        .hint("The first byte must be 4F, the second 4B, and the last two 00. Press a digit in the drawing, then its new value.")
        .text(
            "Sizes follow from widths. An array of a million `f32` values takes four million bytes, because each `f32` is four bytes; as `f64` it takes eight million. This is the arithmetic behind every out-of-memory error you will debug.",
        )
        .about(
            "weights",
            "A model has 7 billion parameters stored as 16-bit floats. How many gigabytes do the weights take? (Use 1 GB = 10⁹ bytes.)",
            14.0,
            0.5,
            "GB",
            "16 bits are 2 bytes. 7 × 10⁹ parameters × 2 bytes = 14 × 10⁹ bytes = 14 GB. In 32-bit floats it would be 28 GB, which is the whole reason half precision matters on a GPU with 24 GB of memory.",
        )
        .hint("Sixteen bits are two bytes.")
        .text(
            "**What you can do now**

- Convert between binary and hex four bits at a time.
- Lay a multi-byte value into memory in little-endian order, and say where the order matters.
- Explain why the same bytes can be read as an integer, a float or text.
- Turn a count and a width into bytes.

Next: how a row of bits holds a negative number.",
        )
}

pub fn signed() -> Lesson {
    Lesson::new("bits", "signed", "Negative numbers", 14)
        .summary("Read and write two's complement, find where an integer overflows, and know what each language does when it happens.")
        .text(
            "So far every pattern has been zero or more. Bits have no minus sign, so a negative number has to be one of the same patterns, read differently.

Start with what the hardware does when a number gets too big. Four bits hold 0 to 15. Add one to 15 and the carry falls off the end: the result is 0. The numbers sit on a **wheel**.",
        )
        .figure(
            fig("number-wheel").set("value", 13).set("fixed", 1),
            "Step round with + 1. Watch what happens after 15, at the red mark.",
        )
        .number(
            "wrap",
            "In four unsigned bits, what is 14 + 5?",
            3.0,
            "",
            "14 + 5 = 19, and 19 does not fit in four bits. The wheel has 16 places, so the result is 19 − 16 = 3. Arithmetic in n bits is arithmetic modulo 2ⁿ.",
        )
        .hint("The wheel has 16 places. Count five steps on from 14.")
        .text(
            "Here is the trick. On the wheel, stepping back one from 0 lands on 1111. So 1111 behaves like **−1**: add one to it and you get 0. Likewise 1110 behaves like −2.

**Two's complement** makes that official: the half of the wheel whose top bit is 1 is read as negative. Nothing about the hardware changes. The adder still just steps round the wheel. Only the labels move.",
        )
        .figure(
            fig("number-wheel").set("value", 0),
            "Switch to two's complement and step back from 0. Then find where the wheel wraps now.",
        )
        .choice(
            "seam",
            "In four-bit two's complement, what is 7 + 1?",
            &["8", "0", "−8", "−7"],
            2,
            "0111 + 1 = 1000, and 1000 is read as −8. The wheel still wraps, only now the seam is between 7 and −8 instead of between 15 and 0. A sum that crosses it is a signed overflow.",
        )
        .with(fig("number-wheel").set("value", 6).set("signed", 1))
        .text(
            "There is a simple way to read any two's complement number: the **top bit is worth minus** its usual value. In eight bits the places are −128, 64, 32, 16, 8, 4, 2, 1.

So 1000 0000 is −128, and 1111 1111 is −128 + 127 = −1.",
        )
        .goal(
            "minus3",
            "Make −3 in eight bits.",
            fig("bit-register").set("bits", 8).set("signed", 1),
            "signed=-3",
            "−3 = −128 + 125, and 125 = 64 + 32 + 16 + 8 + 4 + 1. So −3 is 1111 1101. Small negative numbers are mostly ones, just as small positive numbers are mostly zeros.",
        )
        .hint("Turn on the −128 bit, then add back 125 with the others.")
        .number(
            "range",
            "What is the smallest (most negative) number a 16-bit two's complement integer can hold?",
            -32768.0,
            "",
            "Only the top bit on: −2¹⁵ = −32 768. The largest is every other bit on, 2¹⁵ − 1 = 32 767. The range is lopsided by one because zero takes one of the non-negative patterns.",
        )
        .text(
            "To **negate** a number, flip every bit and add one.

Why it works: a number plus its flipped self is all ones, because every place has exactly one 1 between them. All ones is −1. So x + flip(x) = −1, which rearranges to −x = flip(x) + 1.",
        )
        .goal(
            "negate",
            "The register holds 5. Turn it into −5 using only the two buttons.",
            fig("bit-register").set("bits", 8).set("signed", 1).set("value", 5).set("flip", 1).set("count", 1),
            "signed=-5",
            "0000 0101 flipped is 1111 1010, which is −6. Add one: 1111 1011, which is −5. The processor subtracts this way: a − b is computed as a + flip(b) + 1, on the same adder.",
        )
        .hint("Flip every bit, then press + 1.")
        .text(
            "**Overflow** is the part that causes real bugs, and languages disagree about it:

- **Python** integers grow as needed and never overflow.
- **NumPy** and **PyTorch** integers have fixed width and wrap silently.
- **Rust** panics on overflow in a debug build and wraps in a release build, unless you say what you want: `wrapping_add`, `checked_add`, `saturating_add`.
- **C and C++**: unsigned wraps; signed overflow is *undefined behaviour*, and the compiler may assume it never happens.",
        )
        .choice(
            "numpy",
            "What does `np.array([127], dtype=np.int8) + 1` give?",
            &["[128]", "[-128]", "[127]", "It raises an error"],
            1,
            "An int8 holds −128 to 127. 0111 1111 + 1 = 1000 0000, which reads as −128. NumPy does not warn for arrays. A column of counts stored too narrow goes wrong this way without a single error.",
        )
        .choice(
            "offset",
            "A data loader keeps a file offset in an `i32`. The file is 3 GB. What happens when it seeks past 2 147 483 647 bytes?",
            &[
                "Nothing: an i32 holds up to about 4 billion",
                "The offset wraps to a negative number",
                "The offset stops at the largest value",
            ],
            1,
            "An i32 reaches 2³¹ − 1, about 2.1 billion: the 2 GiB line. Past it the offset turns negative. The \"file larger than 2 GB\" bug has hit most storage and data libraries at some point, and it is why offsets and sizes are 64-bit.",
        )
        .text(
            "One last operation. To move a number into a wider type, the new high bits must keep its value. For an unsigned number they are zeros. For a signed one they copy the top bit, which is called **sign extension**: −3 as i8 is `1111 1101`, and as i16 it is `1111 1111 1111 1101`.",
        )
        .word(
            "extend",
            "The byte 0xFE is an `i8`. Converted to an `i16`, what is it in hex?",
            &["0xFFFE", "FFFE"],
            "0xFE as an i8 is −2. Its top bit is 1, so the new byte is filled with ones: 0xFFFE, which is −2 as an i16. Had the byte been a u8 (254), the result would be 0x00FE. Same bits in, different bits out, because the type differs.",
        )
        .hint("0xFE has its top bit set, so the new high byte is all ones.")
        .text(
            "**What you can do now**

- Read a two's complement number by giving the top bit a minus sign.
- Negate by flipping and adding one, and say why that works.
- Give the range of an n-bit signed integer: −2ⁿ⁻¹ to 2ⁿ⁻¹ − 1.
- Predict what your language does on overflow.

Next: numbers with a fractional part, and why 0.1 + 0.2 is not 0.3.",
        )
}
