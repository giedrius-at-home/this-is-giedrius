//! Lesson 5: Unsafe Rust and the rules it has to keep.
//!
//! Its figures model unsafe operations in safe Rust (this crate forbids
//! `unsafe`): a raw pointer walked over a block of bytes, a hand-made
//! vector whose invariant can be broken, and a borrow stack per element
//! of an array.

use std::ops::Range;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![unsafe_rust()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "unsafe-ptr" => Box::new(PtrWalk::new(spec)),
        "unsafe-vec" => Box::new(RawVec::new(spec)),
        "unsafe-alias" => Box::new(Borrows::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn unsafe_rust() -> Lesson {
    Lesson::new("rust", "unsafe", "Unsafe Rust and the rules it must keep", 18)
        .summary("Decide whether a raw read is defined, state the invariant an unsafe block leans on, and wrap unsafe code in an interface that safe code cannot misuse.")
        .text(
            r#"Safe Rust makes one promise: whatever you write, the program has no **undefined behaviour**. No use after free, no read past the end of a buffer, no data race. The compiler keeps the promise by refusing every program it cannot prove.

Some correct programs cannot be proved. A `Vec` owns a block of memory of which only a part holds values yet. A call into CUDA or BLAS runs code the compiler never saw. The keyword `unsafe` is for those. Inside code it allows five things that are refused everywhere else:

1. dereference a raw pointer;
2. call an `unsafe` function;
3. read or write a mutable static (`static mut`);
4. implement an `unsafe` trait;
5. read a field of a `union`.

(Edition 2024 also asks for the word on `extern` blocks and on attributes such as `#[unsafe(no_mangle)]`, which the lesson on calling C meets.)

It switches nothing off. Types are still checked, and so are borrows:

```rust
let mut v = vec![1, 2, 3];
let first = &v[0];
unsafe {
    v.push(4);
}
println!("{first}");
```

```
error[E0502]: cannot borrow `v` as mutable because it is also borrowed as immutable
```"#,
        )
        .multi(
            "five",
            "`p` is a `*const u32`, `v` is a `Vec<u32>` and `COUNTER` is a `static mut COUNTER: u32`. Which of these lines compile only inside `unsafe`?",
            &[
                "`let x = *p;`",
                "`let p = v.as_ptr();`",
                "`let x = v[10];`",
                "`let x = *v.get_unchecked(10);`",
                "`COUNTER += 1;`",
                "`let n = 300_u32 as u8;`",
            ],
            &[0, 3, 4],
            "Dereferencing a raw pointer, calling an unsafe function (`get_unchecked` skips the bounds check, so its caller must do it) and touching a mutable static are three of the five. Making a raw pointer is safe: `v.as_ptr()` only produces an address, and nothing can go wrong until it is used. `v[10]` on a short vector panics, and a panic is defined behaviour: the program stops in an orderly way, as the errors lesson showed. The cast `300_u32 as u8` is defined too: it keeps the low eight bits, 44. Surprising is not the same as undefined.",
        )
        .hint("Ask of each line: can it touch memory the compiler has not checked? A panic and a truncation are both fully defined.")
        .text(
            r#"What changes is who checks. A safe function's requirements are in its types, and the compiler checks them. An unsafe operation's requirements are written in its documentation, and you check them. Break one and the program has **undefined behaviour** (UB): the language no longer says anything about what it does.

The list that matters:

- reading or writing through a pointer that is **dangling** (its memory was freed), **out of bounds** or **unaligned**;
- reading **uninitialised** memory;
- making an **invalid value**: a `bool` that is not 0 or 1, a null reference, an enum with a tag no variant has;
- breaking the **aliasing rule**: while a `&mut T` is live nothing else may read or write what it points to, and nothing may write through a `&T` (outside an `UnsafeCell`, which `Cell`, `RefCell` and `Mutex` are built on);
- a **data race**: two threads using the same memory at once, at least one of them writing, with nothing to order them.

UB is worse than a crash, because a crash is only one of the things it can do. The compiler *assumes* UB never happens and optimises on that assumption. Save this as `both.rs`. It hands `both` the same `i32` twice:

```rust
#[inline(never)]
fn both(a: &mut i32, b: &mut i32) -> i32 {
    *a = 1;
    *b = 2;
    *a
}

fn main() {
    let mut x = 0;
    let p: *mut i32 = &mut x;
    let got = unsafe { both(&mut *p, &mut *p) };
    println!("{got}");
}
```"#,
        )
        .choice(
            "release",
            "`rustc both.rs && ./both` prints 2: the last write was `*b = 2`, and `a` points at the same place. What does the optimised build, `rustc -O both.rs && ./both`, print on the course's server?",
            &[
                "2: optimising never changes what a program prints",
                "1",
                "0",
                "Nothing: with `-O` the compiler refuses the program",
            ],
            1,
            "It prints 1 (rustc 1.99 on ARM64). Two `&mut` can never point at the same thing, so the optimiser concludes that the write through `b` cannot have changed `*a`, and returns the 1 it has just stored without reading it back.

Neither 1 nor 2 is the right answer, because the program has none: it broke the aliasing rule on the line with `unsafe`, and from there the language promises nothing. Notice where the strange number appears: inside `both`, a safe function with no mistake in it. UB does not stay where it was made. The first option is true of every program *without* UB, which is exactly why the optimiser may assume there is none.",
        )
        .hint("`a` and `b` are both `&mut`. What is the compiler entitled to believe about two of those?")
        .text(
            r#"A wrong number leaves no stack trace. Three tools make UB loud.

A **debug build** checks a little at run time: each `*p` on a raw pointer is tested for null and for alignment, and some library functions such as `slice::from_raw_parts` test their own preconditions. (`p.read()` is not tested.) A misaligned `*p` stopped here with

```
misaligned pointer dereference: address must be a multiple of 0x4 but is 0xffffc924d85d
```

while the release build of the same program printed a number and exited with status 0.

**Miri** interprets your program one operation at a time and checks nearly the whole list: bounds, alignment, initialisation, validity, aliasing. It needs the nightly toolchain:

```bash
rustup +nightly component add miri
```

```bash
cargo +nightly miri test
```

It is much slower than a normal run, it does not run foreign code such as a C library, and it sees only the paths your tests take. Every crate with `unsafe` in it should have its tests run under Miri.

**AddressSanitizer** compiles its checks into the real binary, so the program runs with the C you link to, and when that C is compiled with `-fsanitize=address` as well it is checked too: reads and writes out of bounds, use after free, double free. It is a nightly flag too, `-Zsanitizer=address`.

None of them proves that UB is absent. They find the UB that a run actually commits."#,
        )
        .text(
            r#"Now the first of the five. A **raw pointer** is an address with a type: `*const T` to read through, `*mut T` to write through. Unlike a reference it has no lifetime and makes no promise: it may be null, it may dangle, it may be unaligned. So *making* one is safe, and only using it is not.

```rust
let a: [u32; 4] = [0x1122_3344, 2, 3, 4];
let p: *const u32 = a.as_ptr();   // safe
let q = unsafe { p.add(3) };      // three elements on
let last = unsafe { q.read() };   // the same as *q: 4
```

`p.add(n)` counts in elements: it moves the address by n × `size_of::<T>()` bytes. Printed with `{:p}` on the server, `p` was `0xfffffb459920` and `q` was `0xfffffb45992c`, 12 bytes on. `add` is itself unsafe, because the result must stay inside the same allocation or exactly one past its end.

`ptr.read()` copies a `T` out. `ptr.write(v)` puts one in, without reading or dropping what was there. A cast, `p as *const u8` or `p.cast::<u8>()`, keeps the address and changes the type, so the step of `add` changes with it.

A read through a `*const T` is defined only if three things hold:

1. **in bounds**: all `size_of::<T>()` bytes lie inside one live allocation;
2. **aligned**: the address is a multiple of `align_of::<T>()`;
3. **initialised**: the bytes have been written, and they form a valid `T`."#,
        )
        .word(
            "add3",
            "`p` is a `*const u32` holding the address 0x1000. What address does `p.add(3)` hold? Answer in hex.",
            &["0x100C", "100C"],
            "Three elements of 4 bytes are 12 bytes, and 12 is 0xC: 0x100C. The same call on a `*const u8` gives 0x1003, and on a `*const u64` it gives 0x1018. This is the arithmetic behind every array index, `a[i]` is `*a.as_ptr().add(i)` with a bounds check in front, and behind the strides of a NumPy array.",
        )
        .hint("`add` counts elements, not bytes. How large is a `u32`?")
        .figure(
            fig("unsafe-ptr"),
            "A block of 16 bytes with room for four `u32`, of which the first three were written. Move `p` with add and sub, cast it, and watch the three checks. Find a read that fails each of them.",
        )
        .goal(
            "high",
            "Slot [0] holds 0x11223344. Bring `p` to where a read gives its high half, 0x1122, as a `u16`.",
            fig("unsafe-ptr"),
            "value=0x1122&ok=1",
            "The server is little-endian, as your Mac is: the lowest byte, 0x44, sits at 0x1000, then 33, 22, 11. The high half is the two bytes at 0x1002. Cast `p` to `*const u16`, which keeps the address 0x1000, then `add(1)`, which now moves 2 bytes. In code that is `(p as *const u16).add(1).read()`, and it printed `0x1122` on the server.

On a big-endian machine the same line gives 0x3344. A cast reads memory as it happens to be laid out, which is why a file format fixes its byte order and why `u32::from_le_bytes` is the portable way to read one.",
        )
        .hint("Which two of the bytes 44 33 22 11 make 0x1122, and at which address does the first of them sit? A cast changes how far add(1) moves.")
        .number(
            "aligned",
            "A parser holds a `*const u8` at 0x1005 inside a byte buffer and wants to read a `u64` from it. How many bytes forward is the first address that is aligned for a `u64`?",
            3.0,
            "bytes",
            "A `u64` has an alignment of 8 on ARM64 and x86-64, so its address must be a multiple of 8. 0x1005 mod 8 is 5, and 8 − 5 = 3: the next aligned address is 0x1008. In general the distance is (align − address mod align) mod align, and `ptr.align_offset(8)` computes it.

In the figure the read at 0x1008 passes two checks and fails the third: it is aligned and in bounds, and it takes in the slot nobody wrote.

A misaligned read is the UB that seems to work: both architectures can load from any address, so the release build runs until the day the compiler picks an instruction that cannot, or optimises on the alignment it was promised. When the data is unaligned by nature, a packed file header or bytes off a socket, read it with `ptr.read_unaligned()` or `u64::from_le_bytes`.",
        )
        .with(fig("unsafe-ptr").set("type", "u8").set("at", 5))
        .hint("Which is the next multiple of 8 after 0x1005?")
        .text(
            r#"The third check needs more words. Fresh memory from the allocator, like a new slot on the stack, is **uninitialised**. That does not mean "holds some leftover number". To the compiler it is a state of its own, and reading it as an integer is UB although every bit pattern is a valid `u32`. (The nearest thing in Python is `np.empty`, which hands you whatever bytes were there.)

Three library types carry these rules:

- **`MaybeUninit<T>`** has the size and alignment of a `T` and is allowed to be uninitialised. `slot.write(7)` fills it, and `unsafe { slot.assume_init() }` is your claim that it has been filled.
- **`NonNull<T>`** is a `*mut T` that is never null. The forbidden value gives the compiler a niche, as in the layout lesson: `Option<NonNull<u32>>` is 8 bytes where `Option<*const u32>` is 16. It may still dangle.
- **`slice::from_raw_parts(ptr, len)`** turns a pointer and a count into a `&[T]`. You promise that `len × size_of::<T>()` bytes from `ptr` lie in one allocation, are aligned and initialised, and are written by nobody for as long as the slice lives.

```rust
let words: [u16; 6] = [10, 11, 12, 13, 14, 15];
let w = words.as_ptr();
let part: &[u16] = unsafe { std::slice::from_raw_parts(w.add(1), 4) };
// [11, 12, 13, 14]
```"#,
        )
        .number(
            "parts",
            "In that snippet say `w` holds the address 0x2000. How many bytes of memory does the slice `from_raw_parts(w.add(1), 4)` cover?",
            8.0,
            "bytes",
            "Four `u16` of 2 bytes each: 8 bytes, from 0x2002 to 0x2009. The `add(1)` moved the start by 2 bytes and did not change the size. The array `words` is 12 bytes, 0x2000 to 0x200B, so the slice lies inside it.

Ask for 6 elements and it would run 2 bytes past the end. Nothing would stop you, and the slice would hand safe code a view of its neighbour. The whole check is in your arithmetic. `np.frombuffer(buf, dtype=np.uint16, count=4, offset=2)` is this operation with the check done for you.",
        )
        .hint("The count is in elements. How large is one `u16`?")
        .text(
            r#"Those were the rules for one operation. Now the rule for an interface. A function that is not marked `unsafe` promises every caller: *nothing you can pass from safe code will cause UB*. A function that keeps the promise is **sound**. This one is not:

```rust
pub fn get(v: &[u32], i: usize) -> u32 {
    unsafe { *v.as_ptr().add(i) }
}
```

It compiles, and `get(&a, 9)` on four elements reads past the end from code with no `unsafe` in sight. There are two honest repairs. Check, so that no input can go wrong:

```rust
pub fn get(v: &[u32], i: usize) -> Option<u32> {
    if i < v.len() {
        // SAFETY: i < v.len() was checked on the line above.
        Some(unsafe { *v.as_ptr().add(i) })
    } else {
        None
    }
}
```

Or pass the duty on, in the open:

```rust
/// # Safety
///
/// `i` must be less than `v.len()`.
pub unsafe fn get_unchecked(v: &[u32], i: usize) -> u32 {
    // SAFETY: the caller promises i < v.len().
    unsafe { *v.as_ptr().add(i) }
}
```

Two conventions make unsafe code possible to review. Every `unsafe fn` states its contract under `# Safety`. Every `unsafe` block carries a `// SAFETY:` comment saying why the contract holds *here*. Clippy can insist on the comment, with its lint `undocumented_unsafe_blocks`."#,
        )
        .choice(
            "sound",
            "Which of these functions is sound as written?",
            &[
                "`pub fn first(v: &[u32]) -> u32 { unsafe { *v.as_ptr() } }`",
                "`pub fn as_bool(byte: u8) -> bool { unsafe { std::mem::transmute(byte) } }`",
                "`pub fn low_byte(x: &u32) -> u8 { unsafe { *(x as *const u32 as *const u8) } }`",
                "`pub fn zeroed<T>() -> T { unsafe { std::mem::zeroed() } }`",
            ],
            2,
            "`low_byte` cannot be misused. A `&u32` always points at 4 live, initialised bytes, a `u8` may sit at any address, and every byte is a valid `u8`: all three checks hold for every argument safe code can make. (It returns the byte at the lowest address, 0x44 of 0x11223344 on a little-endian machine.)

The others each have an input that breaks them. `first(&[])` reads through the pointer of an empty slice, which points at no element. `as_bool(3)` makes a `bool` that is neither 0 nor 1, an invalid value. `zeroed::<&u32>()` makes a null reference: all-zero bits look harmless and are invalid for references, `Box` and `NonZeroU32`. Soundness is judged over *every* input, not the ones you had in mind.",
        )
        .hint("For each one, look for a single argument, or a single type, that makes the unsafe line break a rule.")
        .text(
            r#"An `unsafe` block is only as right as the values it is handed, and safe code sets those. Here is the core of a vector of `u32`:

```rust
/// Invariant: `ptr` points to a block with room for `cap` values,
/// `len <= cap`, and the first `len` values are initialised.
pub struct MyVec {
    ptr: NonNull<u32>,
    cap: usize,
    len: usize,
}

impl MyVec {
    pub fn push(&mut self, value: u32) {
        if self.len == self.cap {
            self.grow();
        }
        // SAFETY: len < cap now, so the slot is inside the block and
        // aligned. `write` does not read what was there.
        unsafe { self.ptr.as_ptr().add(self.len).write(value) };
        self.len += 1;
    }

    pub fn pop(&mut self) -> Option<u32> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        // SAFETY: the slot was one of the first `len`, so it is initialised.
        Some(unsafe { self.ptr.as_ptr().add(self.len).read() })
    }
}
```

Every `SAFETY` comment leans on the **invariant**, the sentence above the struct. And the invariant can be broken with no `unsafe` at all: a method in this module that did `self.len += 1` and nothing else would compile, and the next `pop` would read a slot nobody wrote.

So what you audit is not the block. It is the **module**: everything that can reach the private fields. Privacy is what makes that enough. Code outside cannot touch `len`, so if every function inside keeps the invariant, no caller can break it. The standard `Vec` is this at heart: a pointer, a capacity and a length, under the same invariant.

`grow` asks the allocator for a bigger block. The request is a `Layout`, a size and an alignment: `Layout::array::<u32>(cap)` is cap × 4 bytes, aligned to 4. `realloc` returns a block of the new size holding the old bytes, at the same address or a new one, and the old block is gone. (If it fails it returns null and the old block stays as it was.)"#,
        )
        .number(
            "grow",
            "A `MyVec` holds 4 values in a capacity of 4. `push(50)` finds it full and doubles the capacity. How many bytes does it ask the allocator for? Work it out, then press push in the figure.",
            32.0,
            "bytes",
            "`Layout::array::<u32>(8)` is 8 × 4 = 32 bytes, aligned to 4. The 16 bytes of the old block are carried over and the new value goes in slot 4, at byte 16 of the new block.

`Layout::array` returns a `Result`: it refuses a count whose size in bytes would overflow, which is the check a hand-written `cap * 4` forgets. And the layout has to be remembered: `dealloc` and `realloc` must be given the same layout the block was allocated with, one more contract that `Vec` keeps for you. A thousand `u64` would be 8 000 bytes aligned to 8.",
        )
        .with(fig("unsafe-vec").set("len", 4))
        .hint("The new capacity is 8, and the layout of an array is the count times the size of one element.")
        .figure(
            fig("unsafe-vec"),
            "The same vector, with three of its four slots filled. Push twice and watch it grow. Then press slots to read them through the raw pointer, as `ptr.add(i).read()` would: one inside `len`, the spare one, and one past the capacity.",
        )
        .goal(
            "uninit",
            "`Vec` has an unsafe method, `set_len`, that changes `len` and touches nothing else. Use it to break the invariant, and then make a read *inside* `len` take uninitialised memory.",
            fig("unsafe-vec"),
            "ub=uninit&inside=1",
            "`set_len(4)` wrote no memory. It only made the vector claim a fourth element. From then on it is the *safe* code that goes wrong: `v[3]`, `pop()`, an iterator and `println!` all trust `len` and read slot 3, four bytes nobody wrote. The mistake is at the `set_len` and the UB happens somewhere else, later, which is why the `// SAFETY:` comment belongs where the promise is made.

The contract of the real `set_len`: the new length is at most the capacity, and every element up to it is initialised. Its honest use is with foreign code: reserve capacity, hand `as_mut_ptr()` to a C function that fills n elements, then `set_len(n)`.

The read past the capacity is the other half. Slot 6 of a 16-byte block starts at byte 24, 8 bytes past the end: the buffer overflow of C. The bounds check in `v[6]` is all that stands between safe code and it.",
        )
        .hint("Press set_len once. Which slot does the vector now count as an element although nobody wrote it? Read that one, or pop.")
        .text(
            r#"The last rule on the list is the one raw pointers break most quietly: **aliasing**. A `&mut T` promises the optimiser that nothing else uses its target while it is live. `both` printed 1 because of that promise. A raw pointer promises nothing itself, but it lives among references that do, and it must not be used in a way that breaks theirs.

How do you tell? The working model, the one Miri checks, gives every location in memory a **borrow stack**:

- the owner is at the bottom;
- a pointer or reference derived from another is pushed on top of the one it came from;
- **using** one pops everything above it: those were borrowed from it, and their time is over;
- using one that is no longer in the stack is undefined behaviour.

In safe Rust the borrow checker proves at compile time that you never use a popped reference. That proof is what E0499 and E0502 report on. A raw pointer has no lifetime, so nothing is proved, and the stack is kept in your head, or by Miri at run time.

> The exact rules are not final. Miri's default model is called Stacked Borrows, and the figure follows it. A newer one, Tree Borrows, is more forgiving when a conflicting reference is made but never used. Write for the strict one."#,
        )
        .figure(
            fig("unsafe-alias"),
            "Build a program one line at a time. Run `p = a.as_mut_ptr()`, then `left`, then the `right` that starts at `p.add(1)`, and write through `left`: read which line the model blames. Then start again and put `a[1] = 5` between making `left` and using it.",
        )
        .goal(
            "halves",
            "Safe Rust refuses `&mut a[..2]` together with `&mut a[2..]` (E0499): it cannot see that the two ranges share nothing. Build the two halves by hand: `left` and `right` both live, each written through, and no violation.",
            fig("unsafe-alias").set("std", 0),
            "halves=1",
            "One raw pointer `p` to the whole array, and two slices made from it that share no element: a[0] and a[1] have `left` on top of `p`, a[2] and a[3] have `right`. No use of one can pop the other, because no element has both in its stack.

The overlapping `right` fails for the same reason turned round: a[1] would have to hold two `&mut` at once, and making the second pops the first. So does `a[1] = 5` in the middle: the owner is at the bottom of the stack, and using it pops every pointer above. The compiler accepts both programs, because a slice made from a raw pointer carries no lifetime that ties it to `a`.",
        )
        .hint("Make p, then left from p, then the right that starts at p.add(2). Then write through each of them.")
        .text(
            r#"What you built by hand is in the standard library, as a safe function with the unsafe inside. In essence:

```rust
fn split_at_mut(values: &mut [u32], mid: usize) -> (&mut [u32], &mut [u32]) {
    let len = values.len();
    let p = values.as_mut_ptr();
    assert!(mid <= len);
    // SAFETY: mid <= len, so both parts lie inside the one slice, and
    // [0, mid) and [mid, len) share no element.
    unsafe {
        (
            slice::from_raw_parts_mut(p, mid),
            slice::from_raw_parts_mut(p.add(mid), len - mid),
        )
    }
}
```

It is sound. The `assert!` makes every `mid` harmless, and the two halves borrow from `values`, so the borrow checker keeps the caller's hands off the array while they live. In the figure, `a[1] = 5` after the hand-made halves compiles and kills `left`; after `a.split_at_mut(2)` the same line is refused with E0506. Unsafe inside, a safe interface outside, the invariant written down: that is the shape of all good unsafe Rust.

Two **unsafe traits** return in the threads lesson: `Send` (a value may move to another thread) and `Sync` (it may be shared between threads). The compiler implements them for any type whose parts all have them. A raw pointer has neither, so `MyVec` is not `Send` until you write `unsafe impl Send for MyVec {}`, and that line is your promise that moving it is safe.

Where you will meet `unsafe` in ML and data infrastructure: calls into C, since CUDA, BLAS, MPI and Python's own API are all C interfaces (the next two lessons); SIMD intrinsics in `std::arch`, where code compiled for a processor feature must not run on a processor without it; and the insides of allocators and lock-free structures, which are this course's build. Most Rust needs none. This app's own workspace sets `unsafe_code = "forbid"` in its root `Cargo.toml`, and the builds live outside the workspace because they need it."#,
        )
        .text(
            "**What you can do now**

- Name the five things `unsafe` allows, and say what it leaves checked.
- Decide whether a raw read is defined: in bounds, aligned, initialised. Compute where `add` lands and which bytes a slice made from raw parts covers.
- Judge whether a function is sound, state the invariant of a type, and write the `// SAFETY:` comment that leans on it.
- Follow a borrow stack to see which use kills which pointer, and split a slice into two mutable halves without a violation.
- Pick the tool: a debug build for null and misaligned pointers, Miri for nearly everything in pure Rust, AddressSanitizer when C is involved.

Next: reading C, the language on the other side of every foreign call.",
        )
}

/// An address the way a debugger prints it.
fn hex(address: i64) -> String {
    format!("0x{address:04X}")
}

// A raw pointer walked over a block of bytes.

/// Where the block of the pointer figure starts.
const BASE: i64 = 0x1000;
/// Its size in bytes: room for four `u32`.
const BLOCK: i64 = 16;
/// The bytes drawn, as offsets from [`BASE`]: four before the block to
/// four after it.
const WINDOW: Range<i64> = -4..20;
/// What the block's slots hold once written.
const VALUES: [u32; 4] = [0x1122_3344, 0x5566_7788, 0x99AA_BBCC, 0xDDEE_FF00];

/// The type a pointer points to. For these four the alignment is the
/// size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ty {
    U8,
    U16,
    U32,
    U64,
}

impl Ty {
    const ALL: [Self; 4] = [Self::U8, Self::U16, Self::U32, Self::U64];

    fn size(self) -> i64 {
        match self {
            Self::U8 => 1,
            Self::U16 => 2,
            Self::U32 => 4,
            Self::U64 => 8,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }
}

/// What last changed the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moved {
    Add,
    Sub,
    Cast,
}

/// A raw pointer over a 16-byte block: `add`, `sub` and casts move it,
/// and a read through it is judged for bounds, alignment and
/// initialisation.
#[derive(Clone, Debug)]
pub struct PtrWalk {
    /// The pointer's address, as an offset from [`BASE`] in bytes.
    at: i64,
    ty: Ty,
    /// How many bytes of the block were written, from its start.
    written: i64,
    last: Option<Moved>,
    start: (i64, Ty),
}

impl PtrWalk {
    /// `type` is the pointee (`u8`, `u16`, `u32`, `u64`), `at` the offset
    /// in bytes from the start of the block, and `written` how many of
    /// the four slots hold a value.
    pub fn new(spec: &FigureSpec) -> Self {
        let ty = Ty::ALL
            .into_iter()
            .find(|t| t.name() == spec.text("type", "u32"))
            .unwrap_or(Ty::U32);
        let at = spec.whole("at", 0).clamp(WINDOW.start, BLOCK);
        Self {
            at,
            ty,
            written: spec.whole("written", 3).clamp(0, 4) * 4,
            last: None,
            start: (at, ty),
        }
    }

    fn address(&self) -> i64 {
        BASE + self.at
    }

    /// The bytes a read through the pointer takes.
    fn covered(&self) -> Range<i64> {
        self.at..self.at + self.ty.size()
    }

    /// How many of those bytes lie outside the block.
    fn outside(&self) -> usize {
        self.covered().filter(|b| !(0..BLOCK).contains(b)).count()
    }

    /// How many of them are in the block but were never written.
    fn unwritten(&self) -> usize {
        self.covered()
            .filter(|b| (self.written..BLOCK).contains(b))
            .count()
    }

    fn in_bounds(&self) -> bool {
        self.outside() == 0
    }

    fn aligned(&self) -> bool {
        self.address() % self.ty.size() == 0
    }

    fn initialised(&self) -> bool {
        self.in_bounds() && self.unwritten() == 0
    }

    fn ok(&self) -> bool {
        self.in_bounds() && self.aligned() && self.initialised()
    }

    /// Whether the pointer itself has left the block: only one past the
    /// end is allowed, even with no read.
    fn stray(&self) -> bool {
        !(0..=BLOCK).contains(&self.at)
    }

    /// The byte at an offset, when it is a written byte of the block.
    /// The machine is little-endian: the low byte comes first.
    fn byte(&self, offset: i64) -> Option<u8> {
        if !(0..self.written).contains(&offset) {
            return None;
        }
        let slot = usize::try_from(offset / 4).ok()?;
        let within = usize::try_from(offset % 4).ok()?;
        Some(VALUES.get(slot)?.to_le_bytes()[within])
    }

    /// What the read gives, when it is defined.
    fn value(&self) -> Option<u64> {
        if !self.ok() {
            return None;
        }
        self.covered().rev().try_fold(0_u64, |value, b| {
            Some(value << 8 | u64::from(self.byte(b)?))
        })
    }

    fn value_text(&self, value: u64) -> String {
        let digits = usize::try_from(self.ty.size() * 2).unwrap_or(2);
        format!("0x{value:0digits$X}")
    }

    fn can_step(&self, sign: i64) -> bool {
        (WINDOW.start..=BLOCK).contains(&(self.at + sign * self.ty.size()))
    }

    fn step(&mut self, sign: i64) {
        if self.can_step(sign) {
            self.at += sign * self.ty.size();
            self.last = Some(if sign > 0 { Moved::Add } else { Moved::Sub });
        }
    }

    /// The addresses a read takes, in words.
    fn span(&self) -> String {
        if self.ty.size() == 1 {
            format!("{} is", hex(self.address()))
        } else {
            format!(
                "{} to {} are",
                hex(self.address()),
                hex(self.address() + self.ty.size() - 1)
            )
        }
    }

    /// Each of the three checks: its name, whether it holds (`None` when
    /// it cannot be judged) and why.
    fn checks(&self) -> [(&'static str, Option<bool>, String); 3] {
        let size = self.ty.size();
        let bounds = if self.in_bounds() {
            format!("{} inside the block", self.span())
        } else if self.stray() {
            "p left the block: moving it there was already UB".to_owned()
        } else {
            format!(
                "{} of its {} are outside the block",
                self.outside(),
                counted(usize::try_from(size).unwrap_or(1), "byte", "bytes")
            )
        };
        let aligned = if size == 1 {
            "a u8 may sit at any address".to_owned()
        } else if self.aligned() {
            format!("{} is a multiple of {size}", hex(self.address()))
        } else {
            format!(
                "{} mod {size} = {}, and a {} needs 0",
                hex(self.address()),
                self.address() % size,
                self.ty.name()
            )
        };
        let (init, why) = if self.unwritten() > 0 {
            (
                Some(false),
                format!(
                    "{} it reads {} never written",
                    counted(self.unwritten(), "byte", "bytes"),
                    if self.unwritten() == 1 { "was" } else { "were" }
                ),
            )
        } else if self.in_bounds() {
            (Some(true), "every byte it reads was written".to_owned())
        } else {
            (None, "nobody knows what lies outside the block".to_owned())
        };
        [
            ("in bounds", Some(self.in_bounds()), bounds),
            ("aligned", Some(self.aligned()), aligned),
            ("initialised", init, why),
        ]
    }

    /// What is wrong with the read, as a list.
    fn faults(&self) -> Vec<&'static str> {
        let mut faults = Vec::new();
        if !self.in_bounds() {
            faults.push("out of bounds");
        }
        if !self.aligned() {
            faults.push("unaligned");
        }
        if self.unwritten() > 0 {
            faults.push("uninitialised");
        }
        faults
    }

    fn moved_text(&self) -> String {
        let size = self.ty.size();
        let bytes = counted(usize::try_from(size).unwrap_or(1), "byte", "bytes");
        match self.last {
            Some(Moved::Add) => format!("add(1) moved it {bytes}"),
            Some(Moved::Sub) => format!("sub(1) moved it {bytes}"),
            Some(Moved::Cast) => "the cast kept the address".to_owned(),
            None => format!("add(1) moves it {bytes}"),
        }
    }
}

impl Figure for PtrWalk {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (left, cell) = (8.0, 16.0);
        let x_of = |offset: i64| left + (offset - WINDOW.start) as f64 * cell;
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "one allocation of 16 bytes at 0x1000: room for four u32",
        );
        // The slots, as values.
        for slot in -1..=4_i64 {
            let x = x_of(slot * 4);
            let mid = x + 2.0 * cell;
            if !(0..4).contains(&slot) {
                svg.rect((x + 1.0, 20.0, 4.0 * cell - 2.0, 30.0), 4.0, "lf-soft");
                svg.text((mid, 39.0), "lf-mid lf-small lf-muted", "not yours");
                continue;
            }
            let written = slot * 4 < self.written;
            svg.rect(
                (x + 1.0, 20.0, 4.0 * cell - 2.0, 30.0),
                4.0,
                if written { "lf-c1" } else { "lf-box" },
            );
            svg.text((mid, 32.0), "lf-mid lf-small lf-bold", &format!("[{slot}]"));
            let value = usize::try_from(slot).ok().and_then(|s| VALUES.get(s));
            match value.filter(|_| written) {
                Some(value) => {
                    svg.text(
                        (mid, 44.0),
                        "lf-mid lf-tiny lf-mono",
                        &format!("0x{value:08X}"),
                    );
                }
                None => {
                    svg.text((mid, 44.0), "lf-mid lf-tiny lf-muted", "not written");
                }
            }
        }
        // The same memory, byte by byte.
        let ok = self.ok();
        for offset in WINDOW {
            let x = x_of(offset);
            let inside = (0..BLOCK).contains(&offset);
            let class = match (self.covered().contains(&offset), ok, inside) {
                (true, true, _) => "lf-fill-good",
                (true, false, _) => "lf-fill-bad",
                (false, _, true) => "lf-box",
                (false, _, false) => "lf-soft",
            };
            svg.rect((x + 1.0, 54.0, cell - 2.0, 24.0), 3.0, class);
            if inside {
                let text = self
                    .byte(offset)
                    .map_or_else(|| "??".to_owned(), |b| format!("{b:02X}"));
                svg.text((x + cell / 2.0, 70.0), "lf-mid lf-small lf-mono", &text);
            }
            if offset % 4 == 0 {
                svg.line((x, 78.0), (x, 84.0), "lf-line lf-thin");
                svg.text(
                    (x + 2.0, 94.0),
                    "lf-small lf-mono lf-muted",
                    &hex(BASE + offset),
                );
            }
        }
        // The pointer: a bar under the bytes a read takes, and an arrow
        // at its address.
        let end = self.covered().end.min(WINDOW.end);
        let bar = (end - self.at) as f64 * cell;
        svg.rect((x_of(self.at) + 1.0, 99.0, bar - 2.0, 5.0), 2.0, "lf-on");
        let px = x_of(self.at) + cell / 2.0;
        svg.arrow((px, 122.0), (px, 106.0), "lf-accent-line");
        svg.text((px, 135.0), "lf-mid lf-bold", "p");
        svg.text(
            (200.0, 154.0),
            "lf-mid",
            &format!(
                "p is a *const {} at {} · {}",
                self.ty.name(),
                hex(self.address()),
                self.moved_text()
            ),
        );
        for (row, (name, holds, why)) in self.checks().into_iter().enumerate() {
            let y = 174.0 + row as f64 * 16.0;
            svg.text((8.0, y), "lf-small lf-bold", name);
            let (word, class) = match holds {
                Some(true) => ("yes", "lf-small lf-bold lf-good"),
                Some(false) => ("no", "lf-small lf-bold lf-bad"),
                None => ("?", "lf-small lf-bold lf-muted"),
            };
            svg.text((82.0, y), class, word);
            svg.text((108.0, y), "lf-small", &why);
        }
        match self.value() {
            Some(value) => {
                let bytes: Vec<String> = self
                    .covered()
                    .filter_map(|b| self.byte(b))
                    .map(|b| format!("{b:02X}"))
                    .collect();
                svg.text(
                    (200.0, 228.0),
                    "lf-mid lf-small",
                    &format!("the read takes {}, lowest address first", bytes.join(" ")),
                );
                svg.text(
                    (200.0, 245.0),
                    "lf-mid lf-bold lf-good",
                    &format!("as a {} that is {}", self.ty.name(), self.value_text(value)),
                );
            }
            None => {
                svg.text(
                    (200.0, 228.0),
                    "lf-mid lf-bold lf-bad",
                    "undefined behaviour: this read must not happen",
                );
                svg.text(
                    (200.0, 245.0),
                    "lf-mid lf-small",
                    &format!("the read is {}", listed(&self.faults())),
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "cast",
                "Cast p to *const",
                &["u8", "u16", "u32", "u64"],
                self.ty.index(),
            ),
            button("sub", "p.sub(1)", self.can_step(-1)),
            button("add", "p.add(1)", self.can_step(1)),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("cast") {
            let ty = Ty::ALL[option.min(Ty::ALL.len() - 1)];
            if ty != self.ty {
                self.ty = ty;
                self.last = Some(Moved::Cast);
            }
        }
        match action.pressed() {
            Some("add") => self.step(1),
            Some("sub") => self.step(-1),
            Some("reset") => {
                (self.at, self.ty) = self.start;
                self.last = None;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let size = usize::try_from(self.ty.size()).unwrap_or(1);
        let what = format!(
            "p is a *const {} at {}",
            self.ty.name(),
            hex(self.address())
        );
        match self.value() {
            Some(value) => format!(
                "{what}: a read takes {}, in bounds, aligned and initialised, and gives {}.",
                counted(size, "byte", "bytes"),
                self.value_text(value)
            ),
            None => {
                let reasons: Vec<String> = self
                    .checks()
                    .into_iter()
                    .filter(|(_, holds, _)| *holds != Some(true))
                    .map(|(_, _, why)| why)
                    .collect();
                format!(
                    "{what}: a read of {} is undefined behaviour, because {}.",
                    counted(size, "byte", "bytes"),
                    reasons.join(", and ")
                )
            }
        }
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |want: &str, holds: bool| (want == "1") == holds;
        let number = |want: &str| {
            let digits = want.trim_start_matches("0x");
            if digits.len() == want.len() {
                want.parse::<u64>().ok()
            } else {
                u64::from_str_radix(digits, 16).ok()
            }
        };
        all_wanted(goal, |key, want| match key {
            "type" => want == self.ty.name(),
            "addr" => number(want) == u64::try_from(self.address()).ok(),
            "value" => self.value().is_some() && number(want) == self.value(),
            "ok" => flag(want, self.ok()),
            "bounds" => flag(want, self.in_bounds()),
            "aligned" => flag(want, self.aligned()),
            "init" => flag(want, self.initialised()),
            _ => false,
        })
    }
}

// A hand-made vector.

/// How many slots the vector figure draws: the largest capacity.
const SLOTS: usize = 8;

/// What a read through the vector's raw pointer met.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Got {
    /// An element: inside `len` and written.
    Live(u32),
    /// A value `pop` left behind, past `len`.
    Stale(u32),
    /// A slot of the block nobody wrote.
    Uninit,
    /// A slot outside the block.
    Past,
}

/// The last thing done to the vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Start,
    Pushed {
        value: u32,
        slot: usize,
        grew: bool,
    },
    /// A push that wrote outside the block, because `len` was past `cap`.
    PushedPast {
        slot: usize,
    },
    Popped {
        slot: usize,
        got: Got,
    },
    PoppedEmpty,
    SetLen {
        sound: bool,
    },
    Read {
        slot: usize,
        got: Got,
        inside: bool,
    },
}

/// A vector made by hand: a block, a pointer, a length and a capacity,
/// with the ways its invariant can be kept and broken.
#[derive(Clone, Debug)]
pub struct RawVec {
    /// What each slot holds: `None` until it is written. A slot at or
    /// past `cap` is not in the block at all.
    slots: [Option<u32>; SLOTS],
    len: usize,
    cap: usize,
    /// Where the block is.
    base: i64,
    event: Event,
    /// Whether undefined behaviour has happened since the start.
    hurt: bool,
    start: (usize, usize),
}

impl RawVec {
    /// `len` values to start with, in a capacity of `cap` (4 or 8).
    pub fn new(spec: &FigureSpec) -> Self {
        let cap = if spec.whole("cap", 4) >= 8 { 8 } else { 4 };
        let len = usize::try_from(spec.whole("len", 3)).unwrap_or(0).min(cap);
        let mut me = Self {
            slots: [None; SLOTS],
            len,
            cap,
            base: 0x5000,
            event: Event::Start,
            hurt: false,
            start: (len, cap),
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        (self.len, self.cap) = self.start;
        self.slots = [None; SLOTS];
        for slot in 0..self.len {
            self.slots[slot] = Some(Self::value_for(slot));
        }
        self.base = 0x5000;
        self.event = Event::Start;
        self.hurt = false;
    }

    /// The value a push into `slot` writes: 10, 20, 30 and so on.
    fn value_for(slot: usize) -> u32 {
        u32::try_from(slot + 1).unwrap_or(0) * 10
    }

    /// The size of the block in bytes: `Layout::array::<u32>(cap)`.
    fn block_bytes(&self) -> usize {
        self.cap * 4
    }

    /// Why the invariant is broken, when it is.
    fn broken(&self) -> Option<String> {
        if self.len > self.cap {
            return Some(format!("len is {} but cap is {}", self.len, self.cap));
        }
        (0..self.len)
            .find(|slot| self.slots[*slot].is_none())
            .map(|slot| format!("len is {} but slot {slot} was never written", self.len))
    }

    fn can_push(&self) -> bool {
        self.len < SLOTS
    }

    fn push(&mut self) {
        if !self.can_push() {
            return;
        }
        let mut grew = false;
        if self.len == self.cap {
            // `realloc`: a block twice the size with the old bytes in it.
            self.cap *= 2;
            self.base += 0x1000;
            grew = true;
        }
        let slot = self.len;
        self.len += 1;
        if slot >= self.cap {
            self.hurt = true;
            self.event = Event::PushedPast { slot };
            return;
        }
        let value = Self::value_for(slot);
        self.slots[slot] = Some(value);
        self.event = Event::Pushed { value, slot, grew };
    }

    /// What a read of `slot` through the raw pointer meets.
    fn look(&self, slot: usize) -> Got {
        if slot >= self.cap {
            return Got::Past;
        }
        match self.slots[slot] {
            Some(value) if slot < self.len => Got::Live(value),
            Some(value) => Got::Stale(value),
            None => Got::Uninit,
        }
    }

    fn pop(&mut self) {
        if self.len == 0 {
            self.event = Event::PoppedEmpty;
            return;
        }
        let slot = self.len - 1;
        let got = self.look(slot);
        self.len = slot;
        if matches!(got, Got::Uninit | Got::Past) {
            self.hurt = true;
        }
        self.event = Event::Popped { slot, got };
    }

    fn set_len(&mut self) {
        if self.len >= SLOTS {
            return;
        }
        self.len += 1;
        self.event = Event::SetLen {
            sound: self.broken().is_none(),
        };
    }

    fn read(&mut self, slot: usize) {
        if slot >= SLOTS {
            return;
        }
        let got = self.look(slot);
        if matches!(got, Got::Uninit | Got::Past) {
            self.hurt = true;
        }
        self.event = Event::Read {
            slot,
            got,
            inside: slot < self.len,
        };
    }

    /// How far past the end of the block `slot` starts, in words.
    fn past_text(&self, slot: usize) -> String {
        let past = (slot * 4).saturating_sub(self.block_bytes());
        if past == 0 {
            format!(
                "slot {slot} starts right at the end of the {}-byte block",
                self.block_bytes()
            )
        } else {
            format!(
                "slot {slot} starts {past} bytes past the end of the {}-byte block",
                self.block_bytes()
            )
        }
    }

    /// Which rule the last event broke, if any.
    fn ub(&self) -> Option<&'static str> {
        match self.event {
            Event::PushedPast { .. } => Some("past"),
            Event::Popped { got, .. } | Event::Read { got, .. } => match got {
                Got::Uninit => Some("uninit"),
                Got::Past => Some("past"),
                Got::Live(_) | Got::Stale(_) => None,
            },
            _ => None,
        }
    }

    /// Whether the last event read a slot the vector counts as an
    /// element.
    fn inside(&self) -> bool {
        match self.event {
            Event::Popped { .. } => true,
            Event::Read { inside, .. } => inside,
            _ => false,
        }
    }

    /// How many bytes past the block the last event reached, when it did.
    fn past_bytes(&self) -> Option<usize> {
        match self.event {
            Event::PushedPast { slot }
            | Event::Popped {
                slot,
                got: Got::Past,
            }
            | Event::Read {
                slot,
                got: Got::Past,
                ..
            } => Some((slot * 4).saturating_sub(self.block_bytes())),
            _ => None,
        }
    }

    /// The last event in two lines: what happened, and what it means.
    fn told(&self) -> (String, String) {
        let (len, cap) = (self.len, self.cap);
        match self.event {
            Event::Start => (
                format!("{} in a capacity of {cap}", counted(len, "value", "values")),
                "push, pop, or press a slot to read it through the raw pointer".to_owned(),
            ),
            Event::Pushed {
                value,
                slot,
                grew: false,
            } => (
                format!("push({value}) wrote slot {slot}: len is now {len}"),
                format!(
                    "ptr.add({slot}).write({value}): inside the block, and write reads nothing"
                ),
            ),
            Event::Pushed { value, .. } => (
                format!("push({value}) found len == cap and grew to {cap} slots"),
                format!(
                    "realloc: {} bytes at {}, the old {} copied, the old block freed",
                    self.block_bytes(),
                    hex(self.base),
                    self.block_bytes() / 2
                ),
            ),
            Event::PushedPast { slot } => (
                "undefined behaviour: push writes past the block".to_owned(),
                self.past_text(slot),
            ),
            Event::PoppedEmpty => (
                "pop() returned None: len is 0".to_owned(),
                "the check on len is what makes pop safe to call".to_owned(),
            ),
            Event::Popped { slot, got } => match got {
                Got::Live(value) | Got::Stale(value) => (
                    format!("pop() returned Some({value}): len is now {len}"),
                    format!("the {value} is still in slot {slot}, but it is no longer an element"),
                ),
                Got::Uninit => (
                    "undefined behaviour: pop reads 4 uninitialised bytes".to_owned(),
                    format!(
                        "slot {slot} was inside len, so pop trusted it: the bug was the set_len"
                    ),
                ),
                Got::Past => (
                    "undefined behaviour: pop reads past the block".to_owned(),
                    self.past_text(slot),
                ),
            },
            Event::SetLen { sound: true } => (
                format!("set_len({len}): sound here, slot {} holds a value", len - 1),
                "a u32 owns nothing; for a String this would make a second owner".to_owned(),
            ),
            Event::SetLen { sound: false } if len > cap => (
                format!("set_len({len}) broke the invariant: len is past cap"),
                "nothing was touched yet; the next push or pop will be".to_owned(),
            ),
            Event::SetLen { sound: false } => (
                format!("set_len({len}) broke the invariant: no UB yet"),
                format!(
                    "nothing was read, but slot {} now counts as an element",
                    len - 1
                ),
            ),
            Event::Read { slot, got, inside } => match got {
                Got::Live(value) => (
                    format!("ptr.add({slot}).read() gives {value}"),
                    format!("slot {slot} is inside len: in bounds, aligned, initialised"),
                ),
                Got::Stale(value) => (
                    format!("ptr.add({slot}).read() gives {value}, a stale value"),
                    format!("defined for a u32, but slot {slot} is past len: not an element"),
                ),
                Got::Uninit if inside => (
                    "undefined behaviour: reads 4 uninitialised bytes".to_owned(),
                    format!(
                        "slot {slot} is inside len, so safe code such as v[{slot}] reads it too"
                    ),
                ),
                Got::Uninit => (
                    "undefined behaviour: reads 4 uninitialised bytes".to_owned(),
                    format!("slot {slot} is in the block but past len: nobody ever wrote it"),
                ),
                Got::Past => (
                    "undefined behaviour: reads past the allocation".to_owned(),
                    self.past_text(slot),
                ),
            },
        }
    }

    /// The slot the last event touched.
    fn touched(&self) -> Option<usize> {
        match self.event {
            Event::Pushed { slot, .. }
            | Event::PushedPast { slot }
            | Event::Popped { slot, .. }
            | Event::Read { slot, .. } => Some(slot),
            Event::SetLen { .. } => self.len.checked_sub(1),
            Event::Start | Event::PoppedEmpty => None,
        }
    }
}

impl Figure for RawVec {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    #[allow(clippy::too_many_lines)]
    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (left, width) = (20.0, 45.0);
        let x_of = |slot: usize| left + slot as f64 * width;
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-small lf-muted",
            "MyVec { ptr, cap, len } of u32 · press a slot to read ptr.add(i)",
        );
        let fields = [
            format!("ptr = {}", hex(self.base)),
            format!("cap = {}", self.cap),
            format!("len = {}", self.len),
        ];
        for (i, field) in fields.iter().enumerate() {
            let x = 20.0 + i as f64 * 122.0;
            svg.rect((x, 20.0, 116.0, 26.0), 5.0, "lf-box");
            svg.text((x + 58.0, 38.0), "lf-mid lf-mono", field);
        }
        svg.arrow((38.0, 46.0), (38.0, 59.0), "lf-line");
        let touched = self.touched();
        for slot in 0..SLOTS {
            let x = x_of(slot);
            let in_block = slot < self.cap;
            let counted_in = slot < self.len;
            let (class, word) = match (in_block, counted_in, self.slots[slot]) {
                (false, true, _) => ("lf-fill-bad", "outside"),
                (false, false, _) => ("lf-soft", "outside"),
                (true, true, Some(_)) => ("lf-fill-good", "live"),
                (true, true, None) => ("lf-fill-bad", "unset"),
                (true, false, Some(_)) => ("lf-box", "stale"),
                (true, false, None) => ("lf-box", "spare"),
            };
            let class = if touched == Some(slot) {
                format!("{class} lf-flash")
            } else {
                class.to_owned()
            };
            let label = format!("Read slot {slot} through the raw pointer: it is {word}");
            svg.hit(&format!("slot:{slot}"), &label, |s| {
                s.rect((x + 2.0, 60.0, width - 4.0, 40.0), 5.0, &class);
                let text = match self.slots[slot].filter(|_| in_block) {
                    Some(value) => value.to_string(),
                    None if in_block => "?".to_owned(),
                    None => String::new(),
                };
                s.text(
                    (x + width / 2.0, 87.0),
                    if counted_in {
                        "lf-mid lf-digit"
                    } else {
                        "lf-mid lf-digit lf-muted"
                    },
                    &text,
                );
            });
            svg.text(
                (x + width / 2.0, 113.0),
                "lf-mid lf-small lf-mono lf-muted",
                &format!("+{}", slot * 4),
            );
            svg.text((x + width / 2.0, 127.0), "lf-mid lf-small", word);
        }
        // What `len` claims, and what the block is.
        if self.len > 0 {
            svg.path(
                &format!("M{} 133 v5 H{} v-5", x_of(0) + 2.0, x_of(self.len) - 2.0),
                "lf-none lf-line",
            );
        }
        svg.text(
            (22.0, 152.0),
            "lf-small",
            &if self.len == 0 {
                "len = 0: no slot has to be initialised".to_owned()
            } else {
                format!(
                    "the first len = {}: the invariant says these are initialised",
                    self.len
                )
            },
        );
        svg.path(
            &format!("M{} 160 v5 H{} v-5", x_of(0) + 2.0, x_of(self.cap) - 2.0),
            "lf-none lf-line",
        );
        svg.text(
            (22.0, 179.0),
            "lf-small",
            &format!(
                "the block: Layout::array::<u32>({}), {} bytes, align 4",
                self.cap,
                self.block_bytes()
            ),
        );
        let (title, detail) = self.told();
        svg.text(
            (200.0, 204.0),
            if self.ub().is_some() {
                "lf-mid lf-bold lf-bad"
            } else {
                "lf-mid lf-bold"
            },
            &title,
        );
        svg.text((200.0, 221.0), "lf-mid lf-small", &detail);
        match self.broken() {
            Some(why) => {
                svg.text(
                    (200.0, 243.0),
                    "lf-mid lf-small lf-bad",
                    &format!("invariant broken: {why}"),
                );
            }
            None => {
                svg.text(
                    (200.0, 243.0),
                    "lf-mid lf-small lf-good",
                    "invariant holds: len ≤ cap and the first len slots are written",
                );
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let next = Self::value_for(self.len);
        vec![
            button("push", &format!("push({next})"), self.can_push()),
            button("pop", "pop()", true),
            button(
                "set_len",
                &format!("set_len({})", (self.len + 1).min(SLOTS)),
                self.len < SLOTS,
            ),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(slot) = action.hit("slot:").and_then(|s| s.parse::<usize>().ok()) {
            self.read(slot);
        }
        match action.pressed() {
            Some("push") => self.push(),
            Some("pop") => self.pop(),
            Some("set_len") => self.set_len(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let (title, detail) = self.told();
        let invariant = match self.broken() {
            Some(why) => format!("its invariant is broken, because {why}"),
            None => "its invariant holds".to_owned(),
        };
        format!(
            "The vector has len {} and cap {} in a block of {} bytes at {}, and {invariant}. Last: {title}; {detail}.",
            self.len,
            self.cap,
            self.block_bytes(),
            hex(self.base)
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |want: &str, holds: bool| (want == "1") == holds;
        all_wanted(goal, |key, want| match key {
            "len" => want.parse() == Ok(self.len),
            "cap" => want.parse() == Ok(self.cap),
            "clean" => flag(want, !self.hurt && self.broken().is_none()),
            "broken" => flag(want, self.broken().is_some()),
            "ub" => want == self.ub().unwrap_or("none"),
            "inside" => flag(want, self.inside()),
            "past" => want.parse().ok() == self.past_bytes(),
            _ => false,
        })
    }
}

// A borrow stack for each element of an array.

/// How many elements the array of the borrow figure has.
const ELEMENTS: usize = 4;
/// The most lines its program may have.
const LINES: usize = 7;

/// Who may use an element: the names in a borrow stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag {
    /// The array `a` itself.
    Owner,
    /// The raw pointer `p`.
    Raw,
    Left,
    Right,
}

impl Tag {
    fn name(self) -> &'static str {
        match self {
            Self::Owner => "a",
            Self::Raw => "p",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Owner => "a (owner)",
            Self::Raw => "p (raw)",
            Self::Left => "left (&mut)",
            Self::Right => "right (&mut)",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Owner => "lf-c1",
            Self::Raw => "lf-c3",
            Self::Left => "lf-c2",
            Self::Right => "lf-c4",
        }
    }
}

/// A line the owner can add to the program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stmt {
    MakeRaw,
    LeftRaw,
    RightRaw,
    /// A right half that starts one element early and overlaps the left.
    RightOver,
    UseLeft,
    UseRight,
    UseOwner,
    Split,
}

impl Stmt {
    const BY_HAND: [Self; 7] = [
        Self::MakeRaw,
        Self::LeftRaw,
        Self::RightRaw,
        Self::RightOver,
        Self::UseLeft,
        Self::UseRight,
        Self::UseOwner,
    ];

    /// The line as it is written in a program.
    fn code(self) -> &'static str {
        match self {
            Self::MakeRaw => "let p = a.as_mut_ptr();",
            Self::LeftRaw => "let left = unsafe { from_raw_parts_mut(p, 2) };",
            Self::RightRaw => "let right = unsafe { from_raw_parts_mut(p.add(2), 2) };",
            Self::RightOver => "let right = unsafe { from_raw_parts_mut(p.add(1), 3) };",
            Self::UseLeft => "left[1] = 7;",
            Self::UseRight => "right[0] = 9;",
            Self::UseOwner => "a[1] = 5;",
            Self::Split => "let (left, right) = a.split_at_mut(2);",
        }
    }

    /// The line as an option to pick.
    fn chip(self) -> &'static str {
        match self {
            Self::MakeRaw => "p = a.as_mut_ptr()",
            Self::LeftRaw => "left = from_raw_parts_mut(p, 2)",
            Self::RightRaw => "right = from_raw_parts_mut(p.add(2), 2)",
            Self::RightOver => "right = from_raw_parts_mut(p.add(1), 3)",
            Self::UseLeft => "left[1] = 7",
            Self::UseRight => "right[0] = 9",
            Self::UseOwner => "a[1] = 5",
            Self::Split => "(left, right) = a.split_at_mut(2)",
        }
    }
}

/// How a half was made: from a raw pointer, which the compiler cannot
/// follow, or by `split_at_mut`, whose result borrows from `a`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Raw,
    Split,
}

/// One of the two mutable slices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Half {
    origin: Origin,
    start: usize,
    end: usize,
    /// For a half that borrows from `a`: the line that used `a` since,
    /// and the error the compiler gives if the half is used after it.
    ended: Option<(usize, &'static str)>,
    wrote: bool,
}

/// A line the compiler would not accept.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Refusal {
    stmt: Stmt,
    error: &'static str,
    why: String,
}

const E0425_P: &str = "error[E0425]: cannot find value `p` in this scope";
const E0425_LEFT: &str = "error[E0425]: cannot find value `left` in this scope";
const E0425_RIGHT: &str = "error[E0425]: cannot find value `right` in this scope";
const E0499: &str = "error[E0499]: cannot borrow `a` as mutable more than once at a time";
const E0506: &str = "error[E0506]: cannot assign to `a[_]` because it is borrowed";

/// The memory and names of the borrow figure's program, as its lines
/// have left them.
#[derive(Clone, Debug, Default)]
struct Machine {
    /// Each element's borrow stack, the owner first.
    stacks: [Vec<Tag>; ELEMENTS],
    /// What was popped from each, and by which line.
    popped: [Vec<(Tag, usize)>; ELEMENTS],
    values: [u32; ELEMENTS],
    raw: bool,
    left: Option<Half>,
    right: Option<Half>,
    /// The line that was undefined behaviour, and why.
    ub: Option<(usize, String)>,
    /// What the last line popped: who, and from which element.
    last_popped: Vec<(Tag, usize)>,
}

impl Machine {
    fn new() -> Self {
        Self {
            stacks: std::array::from_fn(|_| vec![Tag::Owner]),
            values: [1, 2, 3, 4],
            ..Self::default()
        }
    }

    /// Uses `tag` on the elements of `range`: everything above it in
    /// their stacks is popped. Fails with the first element whose stack
    /// no longer holds it, and the line that popped it.
    fn touch(
        &mut self,
        tag: Tag,
        range: Range<usize>,
        line: usize,
    ) -> Result<(), (usize, Option<usize>)> {
        for element in range.clone() {
            if !self.stacks[element].contains(&tag) {
                let killer = self.popped[element]
                    .iter()
                    .rev()
                    .find(|(popped, _)| *popped == tag)
                    .map(|(_, by)| *by);
                return Err((element, killer));
            }
        }
        for element in range {
            let at = self.stacks[element]
                .iter()
                .position(|held| *held == tag)
                .unwrap_or(0);
            for gone in self.stacks[element].split_off(at + 1) {
                self.popped[element].push((gone, line));
                self.last_popped.push((gone, element));
            }
        }
        Ok(())
    }

    /// Drops every trace of an older pointer of the same name: a new
    /// `let` shadows it, and it can never be used again.
    fn forget(&mut self, tag: Tag) {
        for element in 0..ELEMENTS {
            self.stacks[element].retain(|held| *held != tag);
            self.popped[element].retain(|(popped, _)| *popped != tag);
        }
        self.last_popped.retain(|(popped, _)| *popped != tag);
    }

    fn push(&mut self, tag: Tag, range: Range<usize>) {
        for element in range {
            self.stacks[element].push(tag);
        }
    }

    /// The compiler's view: a use of `a` ends the borrows that
    /// `split_at_mut` made from it.
    fn end_checked(&mut self, line: usize, error: &'static str) {
        for half in [&mut self.left, &mut self.right].into_iter().flatten() {
            if half.origin == Origin::Split && half.ended.is_none() {
                half.ended = Some((line, error));
            }
        }
    }

    fn who(killer: Option<usize>) -> String {
        killer.map_or_else(
            || "an earlier line".to_owned(),
            |line| format!("line {line}"),
        )
    }

    /// Makes `left` or `right` from the raw pointer.
    fn make_half(
        &mut self,
        stmt: Stmt,
        tag: Tag,
        range: Range<usize>,
        line: usize,
    ) -> Result<(), Refusal> {
        if !self.raw {
            return Err(Refusal {
                stmt,
                error: E0425_P,
                why: "no line has made p yet".to_owned(),
            });
        }
        let half = Half {
            origin: Origin::Raw,
            start: range.start,
            end: range.end,
            ended: None,
            wrote: false,
        };
        match self.touch(Tag::Raw, range.clone(), line) {
            Ok(()) => {
                self.forget(tag);
                self.push(tag, range);
            }
            Err((element, killer)) => {
                self.ub = Some((
                    line,
                    format!(
                        "it makes {} from p, which {} popped from a[{element}]'s stack",
                        tag.name(),
                        Self::who(killer)
                    ),
                ));
            }
        }
        match tag {
            Tag::Left => self.left = Some(half),
            _ => self.right = Some(half),
        }
        Ok(())
    }

    /// Writes one element through `left` or `right`.
    fn write(&mut self, stmt: Stmt, tag: Tag, line: usize) -> Result<(), Refusal> {
        let (half, missing) = match tag {
            Tag::Left => (self.left, E0425_LEFT),
            _ => (self.right, E0425_RIGHT),
        };
        let Some(half) = half else {
            return Err(Refusal {
                stmt,
                error: missing,
                why: format!("no line has made {} yet", tag.name()),
            });
        };
        if let Some((by, error)) = half.ended {
            return Err(Refusal {
                stmt,
                error,
                why: format!(
                    "line {by} used a while {} still borrows from it",
                    tag.name()
                ),
            });
        }
        // `left[1]` is a[1]; `right[0]` is the element `right` starts at.
        let (element, value) = match tag {
            Tag::Left => (1, 7),
            _ => (half.start, 9),
        };
        match self.touch(tag, element..element + 1, line) {
            Ok(()) => {
                self.values[element] = value;
                let slot = match tag {
                    Tag::Left => &mut self.left,
                    _ => &mut self.right,
                };
                if let Some(half) = slot {
                    half.wrote = true;
                }
            }
            Err((_, killer)) => {
                self.ub = Some((
                    line,
                    format!(
                        "it writes a[{element}] through {}, which {} popped from a[{element}]'s stack",
                        tag.name(),
                        Self::who(killer)
                    ),
                ));
            }
        }
        Ok(())
    }

    /// Runs one line. A line the compiler refuses changes nothing.
    fn run(&mut self, stmt: Stmt, line: usize) -> Result<(), Refusal> {
        let before = std::mem::take(&mut self.last_popped);
        let done = match stmt {
            Stmt::MakeRaw => {
                self.end_checked(line, E0499);
                // The owner is in every stack, so this cannot fail.
                let _ = self.touch(Tag::Owner, 0..ELEMENTS, line);
                self.forget(Tag::Raw);
                self.push(Tag::Raw, 0..ELEMENTS);
                self.raw = true;
                Ok(())
            }
            Stmt::LeftRaw => self.make_half(stmt, Tag::Left, 0..2, line),
            Stmt::RightRaw => self.make_half(stmt, Tag::Right, 2..ELEMENTS, line),
            Stmt::RightOver => self.make_half(stmt, Tag::Right, 1..ELEMENTS, line),
            Stmt::UseLeft => self.write(stmt, Tag::Left, line),
            Stmt::UseRight => self.write(stmt, Tag::Right, line),
            Stmt::UseOwner => {
                self.end_checked(line, E0506);
                let _ = self.touch(Tag::Owner, 1..2, line);
                self.values[1] = 5;
                Ok(())
            }
            Stmt::Split => {
                let _ = self.touch(Tag::Owner, 0..ELEMENTS, line);
                self.forget(Tag::Left);
                self.forget(Tag::Right);
                self.push(Tag::Left, 0..2);
                self.push(Tag::Right, 2..ELEMENTS);
                let half = |start, end| Half {
                    origin: Origin::Split,
                    start,
                    end,
                    ended: None,
                    wrote: false,
                };
                self.left = Some(half(0, 2));
                self.right = Some(half(2, ELEMENTS));
                Ok(())
            }
        };
        if done.is_err() {
            self.last_popped = before;
        }
        done
    }

    /// Whether a half is still in the stack of each of its elements.
    fn live(&self, tag: Tag, half: Half) -> bool {
        half.ended.is_none() && (half.start..half.end).all(|e| self.stacks[e].contains(&tag))
    }

    /// Two mutable halves that share nothing, both still usable and both
    /// written through, with no violation.
    fn halves(&self) -> bool {
        let (Some(left), Some(right)) = (self.left, self.right) else {
            return false;
        };
        self.ub.is_none()
            && left.end <= right.start
            && self.live(Tag::Left, left)
            && self.live(Tag::Right, right)
            && left.wrote
            && right.wrote
    }

    /// What the last line popped, in words.
    fn popped_text(&self, line: usize) -> String {
        if self.last_popped.is_empty() {
            return format!("line {line} popped nothing");
        }
        let mut who: Vec<&str> = Vec::new();
        let mut elements: Vec<usize> = Vec::new();
        for (tag, element) in &self.last_popped {
            if !who.contains(&tag.name()) {
                who.push(tag.name());
            }
            if !elements.contains(element) {
                elements.push(*element);
            }
        }
        elements.sort_unstable();
        let place = if elements.len() == ELEMENTS {
            "every element".to_owned()
        } else {
            let names: Vec<String> = elements.iter().map(|e| format!("a[{e}]")).collect();
            listed(&names)
        };
        format!("line {line} popped {} from {place}", listed(&who))
    }
}

/// Words as a list in a sentence: "p", "p and left", "p, left and right".
fn listed<T: AsRef<str>>(words: &[T]) -> String {
    let words: Vec<&str> = words.iter().map(AsRef::as_ref).collect();
    match words.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// A program built a line at a time over an array, with the borrow stack
/// of each element: which use pops which pointer, and which use comes too
/// late.
#[derive(Clone, Debug)]
pub struct Borrows {
    palette: Vec<Stmt>,
    chosen: usize,
    program: Vec<Stmt>,
    machine: Machine,
    refused: Option<Refusal>,
}

impl Borrows {
    /// `std=0` leaves `split_at_mut` out of the lines to pick from.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut palette = Stmt::BY_HAND.to_vec();
        if spec.whole("std", 1) != 0 {
            palette.push(Stmt::Split);
        }
        Self {
            palette,
            chosen: 0,
            program: Vec::new(),
            machine: Machine::new(),
            refused: None,
        }
    }

    fn can_run(&self) -> bool {
        self.machine.ub.is_none() && self.program.len() < LINES
    }

    fn run(&mut self) {
        if !self.can_run() {
            return;
        }
        let stmt = self.palette[self.chosen.min(self.palette.len() - 1)];
        match self.machine.run(stmt, self.program.len() + 1) {
            Ok(()) => {
                self.program.push(stmt);
                self.refused = None;
            }
            Err(refusal) => self.refused = Some(refusal),
        }
    }

    /// Runs the program again from the start without its last line.
    fn undo(&mut self) {
        self.program.pop();
        self.machine = Machine::new();
        for (at, stmt) in self.program.iter().enumerate() {
            let _ = self.machine.run(*stmt, at + 1);
        }
        self.refused = None;
    }

    /// The state in two lines, and whether it is good, bad or neither.
    fn told(&self) -> (String, String, &'static str) {
        if let Some(refusal) = &self.refused {
            return (
                format!(
                    "line {} does not compile, so nothing ran",
                    self.program.len() + 1
                ),
                refusal.error.to_owned(),
                "lf-warn",
            );
        }
        if let Some((line, why)) = &self.machine.ub {
            return (
                format!("undefined behaviour at line {line}"),
                why.clone(),
                "lf-bad",
            );
        }
        let lines = self.program.len();
        if lines == 0 {
            return (
                "nothing has run yet".to_owned(),
                "only the owner, a, is in each stack".to_owned(),
                "",
            );
        }
        let title = format!("no violation in {}", counted(lines, "line", "lines"));
        if self.machine.halves() {
            (
                title,
                "left and right are both live and both written through".to_owned(),
                "lf-good",
            )
        } else {
            (title, self.machine.popped_text(lines), "")
        }
    }
}

impl Figure for Borrows {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (6.0, 13.0),
            "lf-small lf-mono",
            "let mut a = [1u32, 2, 3, 4];",
        );
        svg.text(
            (394.0, 13.0),
            "lf-end lf-small lf-muted",
            "one borrow stack per element",
        );
        for element in 0..ELEMENTS {
            let x = 16.0 + element as f64 * 93.0;
            let mid = x + 44.5;
            svg.text(
                (mid, 34.0),
                "lf-mid lf-bold",
                &format!("a[{element}] = {}", self.machine.values[element]),
            );
            for (level, tag) in self.machine.stacks[element].iter().enumerate() {
                let y = 98.0 - level as f64 * 22.0;
                svg.rect((x, y, 89.0, 20.0), 4.0, tag.class());
                svg.text((mid, y + 14.0), "lf-mid lf-small", tag.label());
            }
            let gone: Vec<&str> = self.machine.popped[element]
                .iter()
                .map(|(tag, _)| tag.name())
                .collect();
            if !gone.is_empty() {
                svg.text((mid, 131.0), "lf-mid lf-tiny lf-muted", "popped:");
                svg.text((mid, 144.0), "lf-mid lf-small lf-bad", &gone.join(", "));
            }
        }
        svg.text((6.0, 164.0), "lf-small lf-muted", "the program so far");
        if self.program.is_empty() && self.refused.is_none() {
            svg.text(
                (6.0, 180.0),
                "lf-small lf-muted",
                "pick a line below and run it",
            );
        }
        if let Some(refusal) = &self.refused {
            // The refused line, where it would have gone.
            let at = self.program.len();
            svg.text(
                (6.0, 180.0 + at as f64 * 15.0),
                "lf-small lf-mono lf-warn",
                &format!("{}  {}", at + 1, refusal.stmt.code()),
            );
        }
        let bad = self.machine.ub.as_ref().map(|(line, _)| *line);
        for (at, stmt) in self.program.iter().enumerate() {
            let line = at + 1;
            svg.text(
                (6.0, 180.0 + at as f64 * 15.0),
                if bad == Some(line) {
                    "lf-small lf-mono lf-bold lf-bad"
                } else {
                    "lf-small lf-mono"
                },
                &format!("{line}  {}", stmt.code()),
            );
        }
        let (title, detail, colour) = self.told();
        svg.text((200.0, 292.0), &format!("lf-mid lf-bold {colour}"), &title);
        svg.text((200.0, 309.0), "lf-mid lf-small", &detail);
        if let Some(refusal) = &self.refused {
            svg.text((200.0, 324.0), "lf-mid lf-small lf-muted", &refusal.why);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let chips: Vec<&str> = self.palette.iter().map(|s| s.chip()).collect();
        vec![
            pick("next", "Next line", &chips, self.chosen),
            button("run", "Run it", self.can_run()),
            button("undo", "Take the last line back", !self.program.is_empty()),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("next") {
            self.chosen = option.min(self.palette.len() - 1);
        }
        match action.pressed() {
            Some("run") => self.run(),
            Some("undo") => self.undo(),
            Some("reset") => {
                self.program.clear();
                self.machine = Machine::new();
                self.refused = None;
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        if let Some(refusal) = &self.refused {
            return format!(
                "The compiler refuses `{}`: {}, because {}.",
                refusal.stmt.code(),
                refusal.error,
                refusal.why
            );
        }
        let lines = counted(self.program.len(), "line", "lines");
        if let Some((line, why)) = &self.machine.ub {
            return format!("After {lines}, line {line} is undefined behaviour: {why}.");
        }
        if self.program.is_empty() {
            return "No line has run yet: the owner, a, is alone in the borrow stack of each of the 4 elements.".to_owned();
        }
        let tops: Vec<String> = (0..ELEMENTS)
            .map(|e| {
                let top = self.machine.stacks[e].last().map_or("a", |tag| tag.name());
                format!("a[{e}] has {top} on top")
            })
            .collect();
        format!(
            "After {lines} there is no violation: {}{}.",
            tops.join(", "),
            if self.machine.halves() {
                "; left and right are two live mutable halves, both written through"
            } else {
                ""
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |want: &str, holds: bool| (want == "1") == holds;
        all_wanted(goal, |key, want| match key {
            "halves" => flag(want, self.machine.halves()),
            "ub" => flag(want, self.machine.ub.is_some()),
            "refused" => flag(want, self.refused.is_some()),
            "lines" => want.parse() == Ok(self.program.len()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::alloc::Layout;

    use learn_types::{Answer, Step};

    use super::*;

    fn press(id: &str) -> Action {
        Action::Press(id.to_owned())
    }

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn question<'a>(lesson: &'a Lesson, key: &str) -> &'a learn_types::Question {
        let id = format!("rust.unsafe.{key}");
        lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"))
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        match &question(lesson, key).answer {
            Answer::Number { value, .. } => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let q = question(lesson, key);
        let Answer::Goal { goal } = &q.answer else {
            panic!("{key} is not a goal");
        };
        let spec = q.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    /// Adds a line to the borrow figure's program.
    fn line(figure: &mut dyn Figure, stmt: Stmt) {
        let at = Stmt::BY_HAND
            .iter()
            .position(|s| *s == stmt)
            .unwrap_or(Stmt::BY_HAND.len());
        figure.act(&choose("next", at));
        figure.act(&press("run"));
    }

    #[test]
    fn the_lesson_has_the_shape_asked_for() {
        let lesson = unsafe_rust();
        assert_eq!(lesson.id, "rust.unsafe");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let mut texts = 0;
        let mut figures = std::collections::BTreeSet::new();
        for step in &lesson.steps {
            match step {
                Step::Text { .. } => {
                    texts += 1;
                    assert!(texts <= 2, "three text steps in a row");
                }
                Step::Figure { figure, .. } => {
                    texts = 0;
                    assert!(figure.id.starts_with("unsafe-"));
                    figures.insert(figure.id.clone());
                }
                _ => texts = 0,
            }
        }
        assert_eq!(figures.len(), 3);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        for step in &lesson.steps {
            if let Step::Text { body } = step {
                assert!(!body.contains('—'), "an em dash");
            }
        }
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = unsafe_rust();
        // p.add(3) on a *const u32 at 0x1000.
        let landed = 0x1000 + 3 * size_of::<u32>();
        assert_eq!(landed, 0x100C);
        let Answer::Word { accepted } = &question(&lesson, "add3").answer else {
            panic!("add3 is a word");
        };
        assert_eq!(accepted[0], format!("0x{landed:X}"));
        // The first address at or after 0x1005 aligned for a u64.
        let align = align_of::<u64>();
        assert_eq!(align, 8);
        let forward = (align - 0x1005 % align) % align;
        assert_eq!(asked(&lesson, "aligned"), forward as f64);
        assert_eq!(0x1005 + forward, 0x1008);
        // from_raw_parts(w.add(1), 4) of u16.
        assert_eq!(asked(&lesson, "parts"), (4 * size_of::<u16>()) as f64);
        // The block a vector of u32 asks for when it grows from 4 to 8.
        let layout = Layout::array::<u32>(8).expect("a small layout");
        assert_eq!((layout.size(), layout.align()), (32, 4));
        assert_eq!(asked(&lesson, "grow"), layout.size() as f64);
        let thousand = Layout::array::<u64>(1000).expect("a small layout");
        assert_eq!((thousand.size(), thousand.align()), (8000, 8));
        // What the text says of a cast and of a niche.
        assert_eq!(300_u32 as u8, 44);
        assert_eq!(size_of::<Option<std::ptr::NonNull<u32>>>(), 8);
        assert_eq!(size_of::<Option<*const u32>>(), 16);
        assert_eq!(0x1122_3344_u32.to_le_bytes(), [0x44, 0x33, 0x22, 0x11]);
    }

    #[test]
    fn add_moves_by_the_size_of_the_pointee() {
        let mut p = PtrWalk::new(&fig("unsafe-ptr"));
        assert!(p.reached("type=u32&addr=0x1000&ok=1&value=0x11223344"));
        p.act(&press("add"));
        assert!(p.reached("addr=0x1004&value=0x55667788"));
        assert!(p.draw().contains("add(1) moved it 4 bytes"));
        p.act(&press("add"));
        p.act(&press("add"));
        // The fourth slot was never written.
        assert!(p.reached("addr=0x100C&bounds=1&aligned=1&init=0&ok=0"));
        assert!(p.readout().contains("4 bytes it reads were never written"));
        assert!(p.draw().contains("the read is uninitialised"));
        p.act(&press("add"));
        // One past the end: a fine pointer, and no read.
        assert!(p.reached("addr=0x1010&bounds=0&ok=0"));
        assert!(!p.stray());
        assert!(!p.can_step(1), "nothing further is drawn");
        p.act(&press("add"));
        assert!(p.reached("addr=0x1010"));
        p.act(&press("reset"));
        p.act(&press("sub"));
        assert!(p.reached("addr=0x0FFC&bounds=0") && p.stray());
        assert!(p.readout().contains("moving it there was already UB"));
        assert!(!p.can_step(-1));
    }

    #[test]
    fn a_cast_keeps_the_address_and_changes_the_step() {
        let mut p = PtrWalk::new(&fig("unsafe-ptr"));
        p.act(&choose("cast", 0));
        assert!(p.reached("type=u8&addr=0x1000&value=0x44"), "little-endian");
        assert!(p.draw().contains("the cast kept the address"));
        p.act(&press("add"));
        assert!(p.reached("addr=0x1001&value=0x33"));
        // Back to a u32 at an odd address: in bounds, not aligned.
        p.act(&choose("cast", 2));
        assert!(p.reached("type=u32&addr=0x1001&bounds=1&aligned=0&ok=0"));
        assert!(p.readout().contains("0x1001 mod 4 = 1"));
        // A u64 over the first two slots.
        p.act(&press("reset"));
        p.act(&choose("cast", 3));
        assert!(p.reached("value=0x5566778811223344&ok=1"));
        p.act(&press("add"));
        assert!(p.reached("addr=0x1008&aligned=1&bounds=1&init=0"));
        // A u64 at 0x100C runs past the end and is unaligned.
        let wide = PtrWalk::new(&fig("unsafe-ptr").set("type", "u64").set("at", 12));
        assert_eq!(wide.outside(), 4);
        assert!(wide.reached("bounds=0&aligned=0&ok=0"));
        assert!(
            wide.readout()
                .contains("4 of its 8 bytes are outside the block")
        );
        assert_eq!(
            wide.faults(),
            ["out of bounds", "unaligned", "uninitialised"]
        );
    }

    #[test]
    fn the_high_half_is_two_bytes_on() {
        let lesson = unsafe_rust();
        let (mut p, want) = goal(&lesson, "high");
        assert!(!p.reached(&want));
        p.act(&choose("cast", 1));
        assert!(!p.reached(&want), "the low half is 0x3344");
        p.act(&press("add"));
        assert!(p.reached(&want), "{}", p.readout());
        assert!(p.readout().contains("p is a *const u16 at 0x1002"));
        assert!(p.draw().contains("as a u16 that is 0x1122"));
        assert!(
            p.draw()
                .contains("the read takes 22 11, lowest address first")
        );
        // The figure beside the alignment question: three bytes on, then
        // a u64.
        let spec = question(&lesson, "aligned")
            .figure
            .clone()
            .expect("a figure to work it out on");
        let mut q = figure(&spec).expect("the figure exists");
        assert!(q.reached("type=u8&addr=0x1005"));
        for _ in 0..3 {
            q.act(&press("add"));
        }
        q.act(&choose("cast", 3));
        assert!(q.reached("addr=0x1008&aligned=1&bounds=1&init=0"));
    }

    #[test]
    fn the_pointer_drawing_says_what_each_thing_is() {
        let p = PtrWalk::new(&fig("unsafe-ptr"));
        let drawn = p.draw();
        for text in [
            "not yours",
            "not written",
            "0x11223344",
            "0x0FFC",
            "0x1010",
            "in bounds",
            "aligned",
            "initialised",
            "p is a *const u32 at 0x1000",
        ] {
            assert!(drawn.contains(text), "{text}");
        }
        assert_eq!(drawn.matches("lf-fill-good").count(), 4, "four bytes read");
    }

    #[test]
    fn the_vector_grows_and_keeps_its_invariant() {
        let mut v = RawVec::new(&fig("unsafe-vec"));
        assert!(v.reached("len=3&cap=4&clean=1&ub=none"));
        v.act(&press("push"));
        assert!(v.reached("len=4&cap=4&clean=1"));
        assert!(v.readout().contains("push(40) wrote slot 3"));
        v.act(&press("push"));
        assert!(v.reached("len=5&cap=8&clean=1"));
        let drawn = v.draw();
        assert!(drawn.contains("push(50) found len == cap and grew to 8 slots"));
        assert!(drawn.contains("realloc: 32 bytes at 0x6000, the old 16 copied"));
        assert!(drawn.contains("Layout::array::&lt;u32&gt;(8), 32 bytes, align 4"));
        // The figure beside the question starts full.
        let lesson = unsafe_rust();
        let spec = question(&lesson, "grow").figure.clone().expect("a figure");
        let mut full = figure(&spec).expect("the figure exists");
        assert!(full.reached("len=4&cap=4"));
        full.act(&press("push"));
        assert!(full.reached("len=5&cap=8&clean=1"));
        // Pop to nothing, and once more.
        for _ in 0..5 {
            v.act(&press("pop"));
        }
        assert!(v.reached("len=0&clean=1"));
        v.act(&press("pop"));
        assert!(v.readout().contains("pop() returned None"));
        assert!(v.reached("len=0&clean=1&ub=none"));
        // Push to the figure's limit.
        for _ in 0..9 {
            v.act(&press("push"));
        }
        assert!(v.reached("len=8&cap=8&clean=1"));
        assert!(!v.can_push());
    }

    #[test]
    fn reads_through_the_raw_pointer_are_named() {
        let mut v = RawVec::new(&fig("unsafe-vec"));
        v.act(&hit("slot:1"));
        assert!(v.reached("ub=none&clean=1"));
        assert!(v.readout().contains("ptr.add(1).read() gives 20"));
        // The spare slot: in the block, never written.
        v.act(&hit("slot:3"));
        assert!(v.reached("ub=uninit&inside=0&clean=0"));
        assert!(
            v.draw()
                .contains("undefined behaviour: reads 4 uninitialised bytes")
        );
        // Past the capacity: slot 6 starts at byte 24 of a 16-byte block.
        v.act(&hit("slot:6"));
        assert!(v.reached("ub=past&past=8"));
        assert!(
            v.readout()
                .contains("slot 6 starts 8 bytes past the end of the 16-byte block")
        );
        v.act(&hit("slot:4"));
        assert!(v.reached("ub=past&past=0"));
        v.act(&press("reset"));
        assert!(v.reached("len=3&clean=1&ub=none"));
        // A popped value is stale: defined for a u32, not an element.
        v.act(&press("pop"));
        v.act(&hit("slot:2"));
        assert!(v.reached("ub=none&clean=1"));
        assert!(v.readout().contains("gives 30, a stale value"));
        // And set_len over it is sound.
        v.act(&press("set_len"));
        assert!(v.reached("len=3&clean=1&broken=0"));
        assert!(v.readout().contains("set_len(3): sound here"));
    }

    #[test]
    fn set_len_breaks_the_invariant_and_safe_code_pays() {
        let lesson = unsafe_rust();
        let (mut v, want) = goal(&lesson, "uninit");
        assert!(!v.reached(&want));
        v.act(&press("set_len"));
        assert!(v.reached("len=4&broken=1&ub=none"), "no UB yet");
        assert!(!v.reached(&want));
        assert!(
            v.draw()
                .contains("invariant broken: len is 4 but slot 3 was never written")
        );
        v.act(&hit("slot:3"));
        assert!(v.reached(&want), "{}", v.readout());
        assert!(v.readout().contains("safe code such as v[3] reads it too"));
        // Or by pop, which trusts len.
        let (mut v, want) = goal(&lesson, "uninit");
        v.act(&press("set_len"));
        v.act(&press("pop"));
        assert!(v.reached(&want), "{}", v.readout());
        // Reading the spare slot without set_len is not inside len.
        let (mut v, want) = goal(&lesson, "uninit");
        v.act(&hit("slot:3"));
        assert!(!v.reached(&want));
        // A len past cap makes push write outside the block.
        let mut v = RawVec::new(&fig("unsafe-vec"));
        v.act(&press("set_len"));
        v.act(&press("set_len"));
        assert!(v.reached("len=5&cap=4&broken=1"));
        assert!(v.readout().contains("len is 5 but cap is 4"));
        v.act(&press("push"));
        assert!(v.reached("ub=past&past=4&cap=4"), "{}", v.readout());
    }

    #[test]
    fn two_halves_by_hand_share_no_element() {
        let lesson = unsafe_rust();
        let (mut b, want) = goal(&lesson, "halves");
        assert!(!b.reached(&want));
        for stmt in [Stmt::MakeRaw, Stmt::LeftRaw, Stmt::RightRaw, Stmt::UseLeft] {
            line(b.as_mut(), stmt);
            assert!(!b.reached(&want));
        }
        line(b.as_mut(), Stmt::UseRight);
        assert!(b.reached(&want), "{}", b.readout());
        assert!(b.reached("ub=0&lines=5"));
        let drawn = b.draw();
        assert!(drawn.contains("a[1] = 7") && drawn.contains("a[2] = 9"));
        assert!(drawn.contains("left and right are both live and both written through"));
        // The order of the writes does not matter, nor a second write.
        line(b.as_mut(), Stmt::UseLeft);
        assert!(b.reached(&want));
        // The owner in between ends it.
        line(b.as_mut(), Stmt::UseOwner);
        assert!(!b.reached(&want));
        assert!(b.readout().contains("a[1] has a on top"));
    }

    #[test]
    fn an_overlapping_half_pops_the_other() {
        let mut b = Borrows::new(&fig("unsafe-alias"));
        for stmt in [Stmt::MakeRaw, Stmt::LeftRaw, Stmt::RightOver] {
            line(&mut b, stmt);
        }
        assert!(b.reached("ub=0&lines=3"));
        assert!(b.draw().contains("line 3 popped left from a[1]"));
        assert_eq!(b.machine.stacks[1], [Tag::Owner, Tag::Raw, Tag::Right]);
        assert_eq!(b.machine.stacks[0], [Tag::Owner, Tag::Raw, Tag::Left]);
        line(&mut b, Stmt::UseRight);
        assert!(b.reached("ub=0") && b.machine.values[1] == 9);
        line(&mut b, Stmt::UseLeft);
        assert!(b.reached("ub=1&halves=0&lines=5"));
        assert!(b.readout().contains(
            "line 5 is undefined behaviour: it writes a[1] through left, which line 3 popped"
        ));
        assert!(b.draw().contains("lf-small lf-mono lf-bold lf-bad"));
        // Nothing runs after it, until the line is taken back.
        line(&mut b, Stmt::UseRight);
        assert!(b.reached("lines=5"));
        b.act(&press("undo"));
        assert!(b.reached("ub=0&lines=4"));
        assert_eq!(b.machine.values, [1, 9, 3, 4]);
    }

    #[test]
    fn using_the_owner_pops_what_was_borrowed_from_it() {
        let mut b = Borrows::new(&fig("unsafe-alias"));
        for stmt in [Stmt::MakeRaw, Stmt::LeftRaw, Stmt::UseOwner] {
            line(&mut b, stmt);
        }
        assert!(b.draw().contains("line 3 popped p and left from a[1]"));
        assert_eq!(b.machine.stacks[1], [Tag::Owner]);
        line(&mut b, Stmt::UseLeft);
        assert!(b.reached("ub=1"));
        assert!(
            b.readout()
                .contains("which line 3 popped from a[1]'s stack")
        );
        // The raw pointer is dead there too.
        b.act(&press("undo"));
        line(&mut b, Stmt::RightOver);
        assert!(b.reached("ub=1"));
        assert!(
            b.readout()
                .contains("it makes right from p, which line 3 popped")
        );
        // A new p from the owner starts afresh and kills the old left.
        b.act(&press("undo"));
        line(&mut b, Stmt::MakeRaw);
        assert!(b.reached("ub=0"));
        assert!(b.draw().contains("line 4 popped left from a[0]"));
        line(&mut b, Stmt::UseLeft);
        assert!(b.reached("ub=1"));
    }

    #[test]
    fn the_compiler_follows_split_at_mut() {
        let mut b = Borrows::new(&fig("unsafe-alias"));
        // A name that was never made.
        line(&mut b, Stmt::UseLeft);
        assert!(b.reached("refused=1&lines=0"));
        assert!(b.readout().contains("E0425"));
        line(&mut b, Stmt::LeftRaw);
        assert!(b.draw().contains("cannot find value `p` in this scope"));
        line(&mut b, Stmt::Split);
        assert!(b.reached("refused=0&lines=1"));
        line(&mut b, Stmt::UseLeft);
        line(&mut b, Stmt::UseRight);
        assert!(b.reached("halves=1&ub=0&lines=3"));
        // Using the owner compiles as long as the halves are not used
        // again; then it is the compiler that objects, not the stack.
        line(&mut b, Stmt::UseOwner);
        assert!(b.reached("lines=4&refused=0&halves=0"));
        line(&mut b, Stmt::UseLeft);
        assert!(b.reached("refused=1&ub=0&lines=4"));
        assert!(
            b.draw()
                .contains("error[E0506]: cannot assign to `a[_]` because it is borrowed")
        );
        let drawn = b.draw();
        assert!(drawn.contains("line 5 does not compile, so nothing ran"));
        assert!(drawn.contains("5  left[1] = 7;"));
        assert!(drawn.contains("line 4 used a while left still borrows from it"));
        line(&mut b, Stmt::UseRight);
        assert!(b.reached("refused=1&lines=4"), "right borrows from a too");
        assert_eq!(listed(&["p"]), "p");
        assert_eq!(listed(&["p", "left", "right"]), "p, left and right");
        // A second mutable borrow of the whole array is E0499.
        b.act(&press("reset"));
        line(&mut b, Stmt::Split);
        line(&mut b, Stmt::MakeRaw);
        line(&mut b, Stmt::UseRight);
        assert!(b.reached("refused=1&lines=2"));
        assert!(b.readout().contains("E0499"));
        // Without the standard function the line is not offered.
        let by_hand = Borrows::new(&fig("unsafe-alias").set("std", 0));
        assert_eq!(by_hand.palette.len(), 7);
        assert_eq!(b.palette.len(), 8);
    }

    #[test]
    fn the_program_stops_at_seven_lines() {
        let mut b = Borrows::new(&fig("unsafe-alias"));
        for _ in 0..9 {
            line(&mut b, Stmt::MakeRaw);
        }
        assert!(b.reached("lines=7&ub=0"));
        assert!(!b.can_run());
        let drawn = b.draw();
        assert!(drawn.contains("7  let p = a.as_mut_ptr();"));
        assert!(drawn.contains("one borrow stack per element"));
        assert!(drawn.contains("a (owner)") && drawn.contains("p (raw)"));
        b.act(&press("reset"));
        assert!(b.reached("lines=0"));
        assert!(b.draw().contains("pick a line below and run it"));
    }
}
