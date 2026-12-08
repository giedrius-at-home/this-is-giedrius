//! The memory layout lesson: the stack, the heap and what a value looks
//! like in bytes.
//!
//! Its figures: a struct's fields laid into bytes, an enum's tag and
//! niche, pointers thin and fat with what they point at, and a stack
//! filling with frames.

use std::cmp::Reverse;

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, bytes, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![layout()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "lay-struct" => Box::new(StructLayout::new(spec)),
        "lay-enum" => Box::new(EnumLayout::new(spec)),
        "lay-pointers" => Box::new(Pointers::new(spec)),
        "lay-stack" => Box::new(Stack::new(spec)),
        _ => return None,
    })
}

fn layout() -> Lesson {
    Lesson::new("rust", "layout", "What a value looks like in bytes", 18)
        .summary("Work out the size, alignment and padding of any struct or enum, say where each part of a Vec, a String or a trait object lives, and choose the layout the cache likes.")
        .text(
            r#"
In Python, `sys.getsizeof(1)` says 28. An integer there is an object: a reference count, a pointer to its type, and then the digits. In Rust a `u32` is its four bytes and nothing else: no header, no count, no type tag. That is what lets you say exactly what a value costs, and this lesson is how.

Two numbers describe every type, and the compiler tells you both:

```rust
fn main() {
    println!("{} {}", size_of::<u32>(), align_of::<u32>()); // 4 4
    println!("{} {}", size_of::<f64>(), align_of::<f64>()); // 8 8
    println!("{} {}", size_of::<[u16; 3]>(), align_of::<[u16; 3]>()); // 6 2
}
```

- The **size** is how many bytes one value takes.
- The **alignment** is a power of two that the address of every such value must be a multiple of. A `u32` has alignment 4: it may start at address 0x1000 or 0x1004, never at 0x1002.

Alignment exists for the processor. A value at a multiple of its own size never straddles two cache lines or two pages, so one load fetches it. For the integers and floats on your machines the alignment is the size: 1, 2, 4 or 8 (and 16 for `u128`). An array has the alignment of its element.
"#,
        )
        .text(
            "A struct is its fields one after another, and alignment decides where each may start. Take them in the order written, which is what `#[repr(C)]` asks for:

```rust
#[repr(C)]
struct Pair {
    a: u8,  // byte 0
    b: u32, // bytes 4 to 7
}
```

`a` takes byte 0. `b` needs a multiple of 4, so bytes 1, 2 and 3 are skipped. That is **padding**: bytes that belong to the struct and hold nothing. Three rules give every layout:

1. each field goes at the next offset that is a multiple of its alignment;
2. the struct's alignment is the largest alignment among its fields;
3. the struct's size is rounded up to a multiple of its alignment, so that every element of an array of them is aligned too.

`Pair` is 8 bytes with alignment 4: five bytes of data and three of padding.",
        )
        .number(
            "corder",
            "Lay this one out by hand. What does `size_of::<Row>()` return?

```rust
#[repr(C)]
struct Row {
    a: u8,
    b: u32,
    c: u16,
}
```",
            12.0,
            "bytes",
            "`a` is byte 0. `b` waits for offset 4 and takes bytes 4 to 7. `c` has alignment 2 and offset 8 is free, so it takes bytes 8 and 9. The data ends at byte 10, but rule 3 rounds the size up to a multiple of the alignment, 4: 12 bytes. Seven bytes of data, five of padding. Adding the sizes gives 7 and stopping after `c` gives 10: both forget that the next `Row` in an array must start on a multiple of 4.",
        )
        .hint("After `c` the data ends at byte 10. Then apply rule 3.")
        .text(
            "The same three fields need less in another order. Put the `u32` first, then the `u16`, then the `u8`: offsets 0, 4 and 6, seven bytes, rounded up to 8. A third smaller, from the order alone.

In C you do this by hand, because C lays fields out exactly as written: a header file is a contract with every compiler and language that reads it. Rust makes no such promise for a plain struct. Its default, `repr(Rust)`, leaves the order to the compiler, and rustc picks one that wastes least, roughly the largest alignment first:

```rust
struct Row { a: u8, b: u32, c: u16 } // 8 bytes: rustc reorders

#[repr(C)]
struct RowC { a: u8, b: u32, c: u16 } // 12 bytes: the order as written
```

So in Rust the order you declare fields in costs nothing, and you write `#[repr(C)]` only when the bytes must match something outside your program: a C struct, a file format, a network packet. The price of the default is that you may assume no order at all. It is not written down, and it may differ from one compiler version to the next.",
        )
        .figure(
            fig("lay-struct"),
            "Press a field, then move it up or down, and watch the padding come and go. Then switch to repr(Rust) and move fields again: what changes now?",
        )
        .goal(
            "sixteen",
            "As written, this struct takes 24 bytes in `repr(C)`. Keep `repr(C)` and reorder the fields until it takes 16.",
            fig("lay-struct").set("fields", "a:u8,b:u64,c:u16,d:u32"),
            "repr=c&size=16",
            "Largest alignment first always works: `b: u64` at 0, `d: u32` at 8, `c: u16` at 12, `a: u8` at 14. Each field starts where the one before ended, because every size so far is a multiple of the next, smaller alignment. That is 15 bytes, rounded up to 16, with the one byte of padding at the end. It is the order rustc 1.99 happens to pick for itself. Other orders reach 16 too, for example a, c, d, b: the three small fields fill exactly the eight bytes in front of the `u64`.",
        )
        .hint("Sort by alignment, largest first: the u64, then the u32, the u16 and the u8.")
        .number(
            "saved",
            "A pipeline keeps sensor readings as

```rust
struct Reading {
    ok: bool,
    value: f64,
    station: u16,
    kind: u8,
}
```

Someone adds `#[repr(C)]` to it \"to be safe\". How many megabytes more does a `Vec` of 10 million readings take afterwards? (1 MB = 10⁶ bytes.)",
            80.0,
            "MB",
            "As written: `ok` at 0, seven bytes of padding, `value` at 8 to 15, `station` at 16 and 17, `kind` at 18, and five more bytes of padding to reach a multiple of 8: 24 bytes. Left alone, rustc puts the `f64` first: 8 + 2 + 1 + 1 = 12, rounded up to 16. The difference is 8 bytes × 10 000 000 = 80 MB: 240 MB against 160 MB. The cache feels it as well: four readings of 16 bytes fit a 64-byte line and only two of 24 do, so a scan pulls half as many lines again through the cache.",
        )
        .hint("Lay it out twice: in the order written, and with the f64 first.")
        .text(
            r#"
Three more `repr`s, each for one job.

`#[repr(transparent)]` on a struct with one field promises that the struct is laid out and passed exactly as that field is. `struct Metres(f64);` with it can stand wherever C expects a `double`.

`#[repr(align(64))]` raises the alignment, and the size with it. It is the cure for the **false sharing** of the first course: eight threads that each bump their own counter in a `[AtomicU64; 8]` all write to the same 64 bytes, one cache line or at most two. Wrap each counter in `#[repr(align(64))] struct Padded(AtomicU64);` and `size_of::<Padded>()` is 64. The array is 512 bytes, each counter has a line to itself, and no line travels between cores.

`#[repr(C, packed)]` removes all padding by setting the alignment to 1:

```rust
#[repr(C, packed)]
struct Header {
    kind: u8,
    len: u32,
}

fn main() {
    let h = Header { kind: 1, len: 500 };
    let r = &h.len;
    println!("{r}");
}
```

`Header` is 5 bytes and `len` sits at offset 1, misaligned. Copying it out (`let len = h.len;`) is fine: the compiler emits a load that works at any address. A reference is refused, because a `&u32` promises an aligned address to everyone it is handed to:

```
error[E0793]: reference to field of packed struct is unaligned
 --> src/main.rs:9:13
  |
9 |     let r = &h.len;
  |             ^^^^^^
  |
  = note: this struct is 1-byte aligned, but the type of this field may require higher alignment
  = note: creating a misaligned reference is undefined behavior (even if that reference is never dereferenced)
```

A size can also be zero. `()`, a struct with no fields and `[u8; 0]` are **zero-sized types**: they exist for the type checker and take no memory. A `Vec<()>` never allocates, and the standard library's `HashSet<T>` is a `HashMap<T, ()>` whose values cost nothing.
"#,
        )
        .text(
            "An `enum` value is one of several variants, and something must record which. The plain way is a **tag**: a small integer in front, then room for the largest payload.

```rust
enum Msg {
    Quit,
    Move(u32),
    Key(u8),
}
```

Three variants fit a one-byte tag: 0, 1 or 2. `Move`'s `u32` needs alignment 4, so it sits at offset 4, and the enum is 8 bytes with alignment 4. `Key`'s byte sits at offset 1, and `Quit` uses the tag alone. Every `Msg` is 8 bytes whichever variant it holds, because each slot of a `Vec<Msg>` must have room for any of them.

This is C's idiom of a tag beside a `union`, with one difference: the compiler keeps the two in step. A `match` reads the tag, and you cannot read `Move`'s number out of a `Key`.

`Option<T>` is an ordinary enum of this kind: `None`, or `Some(T)`.",
        )
        .choice(
            "tagged",
            "Predict: what is `size_of::<Option<u32>>()`?",
            &["4", "5", "8", "16"],
            2,
            "Every one of the 2³² patterns of a `u32` is a valid number, so none is left over to mean `None`: a tag is needed, which rules out 4. The tag is one byte, but the payload must sit at a multiple of 4 and the size must be a multiple of 4 too: tag at 0, three bytes of padding, the number at 4. That is 8 bytes, so a column of optional ids kept as `Vec<Option<u32>>` is twice the size of the ids. Arrow spends far less on the same problem: the values in one buffer, and one validity *bit* per value in another.",
        )
        .text(
            "A type whose bit patterns are not all valid values has room to spare, and rustc uses it. A reference is never null, so in `Option<&T>` the all-zero pattern is free to mean `None`. No tag is needed, and the option is 8 bytes, the same as the reference. A spare pattern used this way is a **niche**.

```rust
size_of::<Option<&u32>>()       // 8, the same as &u32
size_of::<Option<Box<u32>>>()   // 8, the same as Box<u32>
size_of::<Option<NonZeroU32>>() // 4, the same as u32
size_of::<Option<bool>>()       // 1: a bool is 0 or 1, so 2 can mean None
size_of::<Option<u32>>()        // 8: no pattern to spare
```

So the null pointer still exists in a Rust program, as the bytes of a `None`. What changed is that the type says so: a plain `&T` is never null, and an `Option<&T>` cannot be used without a check. The check costs no memory, which is also why Rust can hand an `Option<&T>` to C where C expects a pointer that may be NULL.

`NonZeroU32`, in `std::num`, is a `u32` that promises never to be 0. It was made for this: ids that start at 1 and leave 0 to mean absent, in 4 bytes.",
        )
        .figure(
            fig("lay-enum"),
            "Each row is one variant and the bytes it uses. Press Some, then try each payload. With &T in place, add a third variant: why does the tag come back?",
        )
        .goal(
            "niche",
            "This `Option<u64>` takes 16 bytes: a tag, seven bytes of padding and the number. Change the payload so that the option still carries 8 bytes but takes only 8 in all.",
            fig("lay-enum").set("variants", "None,Some:u64"),
            "size=8&tag=0",
            "`&T` or `Box<T>`. A pointer's eight bytes are never all zero, so that one pattern stands for `None` and the tag is gone. A `u64` uses all 2⁶⁴ patterns and has nothing to spare. The same holds for ids: `Option<NonZeroU64>` is 8 bytes where `Option<u64>` is 16.

And the third variant: a reference has exactly one spare pattern, null. Two variants without a payload need two, so rustc falls back to a tag and the enum grows to 16 bytes. A `bool` has 254 spare patterns and can absorb that many.",
        )
        .hint("Which 8-byte types can never be all zeros?")
        .text(
            "A reference `&T` or a `Box<T>`, to a type whose size is known, is one machine word: 8 bytes holding an address. That is a **thin pointer**.

Some types have no single size. A slice `[u32]` may have any number of elements, a `str` any number of bytes, and behind a `dyn Shape` may be any type that implements `Shape`. A pointer to one of these carries the missing fact beside the address. It is two words, 16 bytes: a **fat pointer**.

- `&[T]` and `&str` carry the **length**: in elements for a slice, in bytes for a `str`. This is why a slice can check its bounds and a `&str` needs no NUL at its end.
- `&dyn Trait` and `Box<dyn Trait>` carry a pointer to a **vtable**: a table in the binary with the concrete type's size, alignment, destructor and methods. The next lesson opens it.

The owning containers add a third word. A `Vec<T>` is 24 bytes wherever it lives: pointer, length and **capacity**, the number of elements its heap block has room for. A `String` is a `Vec<u8>` that promises valid UTF-8, so it is the same 24 bytes. A `Box<T>` is the pointer alone: 8 bytes, with the `T` on the heap.

`size_of` reports only the value itself: `size_of::<Vec<u32>>()` is 24 for a vector of a million numbers. The heap block is counted apart: capacity × `size_of::<T>()`.",
        )
        .figure(
            fig("lay-pointers").set("type", "str"),
            "Pick a type and read its words. On &str and String, move the slider: len counts bytes, and é takes two. Then compare &[u32] with Vec<u32>: which of them owns its block?",
        )
        .multi(
            "fat",
            "Which of these take 16 bytes on a 64-bit machine? Tick every one.",
            &[
                "`&[u8]`",
                "`&str`",
                "`&[u8; 4]`",
                "`&Vec<u8>`",
                "`Box<dyn Fn()>`",
                "`String`",
            ],
            &[0, 1, 4],
            "A slice and a `str` have no size of their own, so a pointer to one carries the length; a pointer to a `dyn` carries a vtable pointer. Those are 16 bytes each. `&[u8; 4]` is thin: the length 4 is part of the type, known to the compiler and stored nowhere. `&Vec<u8>` is a thin pointer to the vector's 24-byte header, which is one reason a function that only reads should take `&[u8]`: one hop to the data where `&Vec<u8>` needs two, and it accepts arrays and parts of vectors as well. `String` is 24: pointer, length and capacity.",
        )
        .text(
            "Now the layout decision you will make most often. A matrix of 1 000 × 1 000 `f32` can be a vector of rows:

```rust
let rows: Vec<Vec<f32>> = vec![vec![0.0; 1000]; 1000];
let x = rows[i][j];
```

or one flat vector, with the index computed:

```rust
struct Matrix {
    data: Vec<f32>, // rows × cols values, row after row
    cols: usize,
}

impl Matrix {
    fn get(&self, i: usize, j: usize) -> f32 {
        self.data[i * self.cols + j]
    }
}
```

Both hold the same 4 MB of numbers. The nested one adds a header for every row, makes a separate allocation for every row, and leaves the rows wherever the allocator found room. Reading `rows[i][j]` loads the row's header first and then follows its pointer: the pointer chasing of the caches lesson, once for each row. The flat one is a single block that the prefetcher runs through, and `i * cols + j` is one multiply and one add.

This is the difference between a Python list of lists and a NumPy array. NumPy's array is the flat one: a pointer, a shape and the strides, which play the part of `cols`.",
        )
        .number(
            "headers",
            "For the 1 000 × 1 000 `Vec<Vec<f32>>`, how many bytes of `Vec` headers are there in all, counting the outer one? (The flat matrix has 24.) The figure shows the same shape with 3 rows.",
            24_024.0,
            "bytes",
            "The outer `Vec` is 24 bytes, and its heap block holds 1 000 inner headers of 24 bytes each: 24 + 24 000 = 24 024, about a thousand times the flat version's 24. Beside 4 MB of data that is little. The real costs are the 1 001 allocations against 1, and a dependent load for every row. Make the rows shorter and it gets worse: a million rows of one `f32` spend 24 bytes of header on each 4 bytes of data.",
        )
        .with(fig("lay-pointers").set("type", "nested").set("n", 3))
        .hint("One header for the outer vector, and one for each of its 1 000 rows. A header is 24 bytes.")
        .text(
            "Where do the bytes go? Two places, with very different rules.

The **stack** is one block of memory for each thread. A call pushes a **frame**: the function's locals, the registers it must restore and the address to return to. Returning pops it. Allocating is one subtraction from the stack pointer, and the top of the stack is nearly always in the L1 cache. The price: a frame's size is fixed when the function is compiled, so everything in it needs a size known then, and it is gone when the function returns.

The stack is also small. On Linux the main thread gets 8 MiB by default (`ulimit -s` prints 8192, in KiB), and a thread started with `std::thread::spawn` gets 2 MiB. Below it lies a **guard page** that no access may touch. Recurse too deep, or declare a local such as `[0u8; 16 * 1024 * 1024]`, and the stack pointer lands there:

```
thread 'main' (1364437) has overflowed its stack
fatal runtime error: stack overflow, aborting
```

The number is the thread's id. The process dies of SIGABRT, exit status 134. This is not a panic: nothing is unwound and no destructor runs.

The **heap** is for everything whose size or lifetime does not fit a frame. `Box::new`, `Vec` and `String` call the allocator, which has to find a free block of the right size: typically tens of nanoseconds when it has one to hand, far more when it must ask the kernel for fresh pages. Blocks are freed in any order, so the free space ends up in pieces, which is **fragmentation**. A fast inner loop therefore does not allocate: it reuses a buffer.",
        )
        .about(
            "depth",
            "This function keeps a 1 KiB buffer in every frame:

```rust
fn depth(n: u64) -> u64 {
    let buf = [0u8; 1024];
    if n == 0 {
        return u64::from(buf[0]);
    }
    1 + depth(n - 1) + u64::from(buf[0])
}
```

In a debug build on the ARM server its frame is 1 104 bytes: the buffer, and 80 bytes for saved registers, the return address and the argument. How many calls deep can it go on a spawned thread, whose stack is 2 MiB = 2 097 152 bytes?",
            1899.0,
            1.0,
            "calls",
            "2 097 152 ÷ 1 104 = 1 899.6, so 1 899 whole frames fit and the next call reaches the guard page. On the server it overflowed a little sooner, at 1 893 deep: a few KiB of a spawned thread's stack are taken before your function starts, by the thread's own bookkeeping and its start-up frames. On the main thread, with 8 MiB, the same function gets four times as far, about 7 600 calls. Count on \"about\": a little of each stack is in use before your function starts, a release build may shrink the frame or remove the buffer, and another processor saves other registers.",
        )
        .hint("Divide the stack's bytes by the bytes of one frame, and round down.")
        .goal(
            "fits",
            "Here is that function, asked to go 5 000 calls deep on a spawned thread. It overflows. Keep the depth and stay on the spawned thread, and make it fit.",
            fig("lay-stack").set("thread", "spawned").set("local", 1024).set("depth", 5000),
            "depth=5000&thread=spawned&overflow=0",
            "The frame is what must shrink. Without the buffer the figure counts a frame as its 80 bytes of overhead (the real one on the server is 64), and 5 000 of them are 400 000 bytes, a fifth of the 2 MiB. In code you move the buffer to the heap, `let buf = vec![0u8; 1024];`, so that the frame holds only the 24-byte header, or better, you turn the recursion into a loop that keeps its own `Vec` as the stack.

The other way out is a bigger stack: `std::thread::Builder::new().stack_size(64 * 1024 * 1024).spawn(...)`. That is right for a parser or a tree walk whose depth follows the input. One trap remains: in a debug build `Box::new([0u8; 16 * 1024 * 1024])` still overflows, because the array is built in the frame before it is moved to the heap. `vec![0u8; n]` allocates on the heap directly.",
        )
        .hint("Three things decide it: the depth, the stack and the frame. You may change only one of them.")
        .text(
            "The last piece is the way in: bytes from a file or a socket becoming values. A record of a `u32` id and an `f32` price, written little-endian, is read field by field:

```rust
struct Record {
    id: u32,
    price: f32,
}

fn parse(buf: &[u8; 8]) -> Record {
    Record {
        id: u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]),
        price: f32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]),
    }
}
```

`from_le_bytes` says the byte order out loud, works at any alignment, and compiles to a plain load on a little-endian machine. `from_be_bytes` reads network order, and `to_le_bytes` writes.

The tempting shortcut is to point a `&Record` at the buffer and copy nothing. That is sound only when all of this holds:

- the layout is fixed with `#[repr(C)]`, because rustc may reorder a plain struct;
- the buffer starts at a multiple of the struct's alignment, which a slice of file bytes does not promise;
- every bit pattern is a valid value of every field: true of integers and floats, false of a `bool`, a `char`, an enum or a reference;
- and, to view the struct as bytes in the other direction, it has no padding, because padding bytes are uninitialised and may not be read.

The same four questions decide the formats you already use. A **NumPy structured dtype** is a struct layout written as data: `np.dtype([('a', 'u1'), ('b', '<u4'), ('c', '<u2')])` has an `itemsize` of 7, packed, and with `align=True` it is 12, the `repr(C)` layout of this lesson's `Row`. An **Arrow record batch** lays no structs side by side: each column is a contiguous buffer of its own, the struct of arrays of the caches lesson. A **C header** is the `repr(C)` contract in its own language.",
        )
        .number(
            "le",
            "A file starts with the bytes `10 27 00 00` (in hex). What number is `u32::from_le_bytes([0x10, 0x27, 0x00, 0x00])`?",
            10_000.0,
            "",
            "Little-endian puts the least significant byte first, so the number is 0x00002710: 2 × 4 096 + 7 × 256 + 1 × 16 = 10 000. Read with `from_be_bytes`, the same four bytes are 0x10270000 = 270 991 360. Nothing in the bytes says which is meant. The format's specification does, and your code should say it too.",
        )
        .hint("The first byte is the least significant: write the number as 0x00002710.")
        .text(
            "**What you can do now**

- Work out the size, alignment and padding of a struct as written, shrink it by reordering, and say what rustc does when you leave the order to it.
- Say what an enum costs, a tag and its largest payload, and when a niche makes an `Option` free.
- Tell a thin pointer from a fat one, and say where each part of a `Vec`, a `String`, a `Box` and a trait object lives.
- Estimate how deep a recursion can go in 8 MiB or 2 MiB, and move what does not fit to the heap.
- Choose a flat layout over a nested one, and read bytes into values with the byte order spelt out.

Next: traits, generics and what they cost.",
        )
}

// Shared by the figures.

/// `n` rounded up to a multiple of `to`.
fn round_up(n: u64, to: u64) -> u64 {
    n.div_ceil(to) * to
}

/// A type a field or a payload can have, as a 64-bit machine holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ty {
    name: &'static str,
    size: u64,
    align: u64,
    /// How many patterns of its bytes are not a value of the type (the
    /// room for a niche), and the first of them.
    spare: u64,
    first_spare: u64,
}

/// A type whose alignment is its size, as every one here is.
const fn ty(name: &'static str, size: u64, spare: u64, first_spare: u64) -> Ty {
    Ty {
        name,
        size,
        align: size,
        spare,
        first_spare,
    }
}

const TYPES: [Ty; 16] = [
    ty("u8", 1, 0, 0),
    ty("i8", 1, 0, 0),
    ty("bool", 1, 254, 2),
    ty("u16", 2, 0, 0),
    ty("i16", 2, 0, 0),
    ty("u32", 4, 0, 0),
    ty("i32", 4, 0, 0),
    ty("f32", 4, 0, 0),
    ty("NonZeroU32", 4, 1, 0),
    ty("u64", 8, 0, 0),
    ty("i64", 8, 0, 0),
    ty("f64", 8, 0, 0),
    ty("usize", 8, 0, 0),
    ty("NonZeroU64", 8, 1, 0),
    ty("&T", 8, 1, 0),
    ty("Box<T>", 8, 1, 0),
];

/// The type called `name`.
fn named(name: &str) -> Option<Ty> {
    TYPES.iter().copied().find(|t| t.name == name)
}

/// A count, its thousands apart, with its noun: "1 frame", "4 997 frames".
fn many(n: u64, one: &str, more: &str) -> String {
    format!(
        "{} {}",
        grouped(u128::from(n)),
        if n == 1 { one } else { more }
    )
}

/// A count of bytes with its noun: "1 byte", "12 bytes".
fn byte_count(n: u64) -> String {
    many(n, "byte", "bytes")
}

/// A slider's value as a whole stop between `min` and `max`.
fn stop(value: f64, min: usize, max: usize) -> usize {
    if value.is_nan() {
        return min;
    }
    (value.round().clamp(min as f64, max as f64)) as usize
}

/// "a, b and c".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// The tint of the `i`th thing of a kind.
/// A run of bytes with one owner: one box, with a tick at each byte
/// boundary top and bottom, so that a name in its middle crosses no line.
fn run(svg: &mut Svg, (x, y): (f64, f64), count: f64, (cell, high): (f64, f64), class: &str) {
    svg.rect(
        (x + 1.0, y + 1.0, count * cell - 2.0, high - 2.0),
        3.0,
        class,
    );
    let mut at = x + cell;
    while at < x + count * cell - 0.5 {
        svg.line((at, y + 1.0), (at, y + 5.0), "lf-line lf-thin");
        svg.line(
            (at, y + high - 5.0),
            (at, y + high - 1.0),
            "lf-line lf-thin",
        );
        at += cell;
    }
}

fn tint(i: usize) -> &'static str {
    ["lf-c1", "lf-c2", "lf-c3", "lf-c4", "lf-c5", "lf-c6"][i % 6]
}

// A struct's fields laid into bytes.

/// Where a struct's fields land: each field's offset (by its place in the
/// declaration), the order they are placed in, and the whole's size and
/// alignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub offsets: Vec<u64>,
    pub order: Vec<usize>,
    pub size: u64,
    pub align: u64,
}

/// Lays fields of `types` out. In C order they go as declared; otherwise
/// the largest alignment goes first, which is what rustc does with these
/// types (the order among equals is its own choice).
pub fn place(types: &[Ty], c_order: bool) -> Placed {
    let mut order: Vec<usize> = (0..types.len()).collect();
    if !c_order {
        order.sort_by_key(|i| Reverse(types[*i].align));
    }
    let mut offsets = vec![0; types.len()];
    let (mut end, mut align) = (0, 1);
    for &i in &order {
        let at = round_up(end, types[i].align);
        offsets[i] = at;
        end = at + types[i].size;
        align = align.max(types[i].align);
    }
    Placed {
        offsets,
        order,
        size: round_up(end, align),
        align,
    }
}

impl Placed {
    /// The bytes that hold no field.
    pub fn padding(&self, types: &[Ty]) -> u64 {
        self.size - types.iter().map(|t| t.size).sum::<u64>()
    }

    /// The field that `byte` belongs to; none when it is padding.
    fn owner(&self, types: &[Ty], byte: u64) -> Option<usize> {
        (0..types.len())
            .find(|i| (self.offsets[*i]..self.offsets[*i] + types[*i].size).contains(&byte))
    }

    /// How many whole values fit one 64-byte cache line.
    pub fn per_line(&self) -> u64 {
        64 / self.size.max(1)
    }
}

const DEFAULT_FIELDS: &str = "a:u8,b:u32,c:u16";

/// Fields from "a:u8,b:u32" (or "u8,u32", named a, b, …): six at most.
fn parse_fields(text: &str) -> Vec<(String, Ty)> {
    const LETTERS: [&str; 6] = ["a", "b", "c", "d", "e", "f"];
    text.split(',')
        .take(6)
        .enumerate()
        .filter_map(|(i, part)| {
            let (name, kind) = match part.split_once(':') {
                Some((name, kind)) => (name.trim(), kind.trim()),
                None => (LETTERS[i], part.trim()),
            };
            Some((name.to_owned(), named(kind)?))
        })
        .collect()
}

/// A struct whose fields are reordered and laid out as C or as Rust does.
#[derive(Clone, Debug)]
pub struct StructLayout {
    name: String,
    /// The fields in the order they are declared.
    fields: Vec<(String, Ty)>,
    /// `repr(C)`: lay them out as declared.
    c_order: bool,
    /// The field the buttons move.
    chosen: usize,
}

impl StructLayout {
    /// `fields` is the declaration ("a:u8,b:u32,c:u16"), `repr` is `c`
    /// or `rust`, `name` the struct's name.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut fields = parse_fields(spec.text("fields", DEFAULT_FIELDS));
        if fields.is_empty() {
            fields = parse_fields(DEFAULT_FIELDS);
        }
        Self {
            name: spec.text("name", "Row").to_owned(),
            fields,
            c_order: spec.text("repr", "c") != "rust",
            chosen: 0,
        }
    }

    fn types(&self) -> Vec<Ty> {
        self.fields.iter().map(|(_, t)| *t).collect()
    }

    fn placed(&self) -> Placed {
        place(&self.types(), self.c_order)
    }

    /// Rows of eight bytes the drawing keeps room for: no order of these
    /// fields takes more than one slot of the largest alignment each.
    fn rows(&self) -> u64 {
        let widest = self.fields.iter().map(|(_, t)| t.align).max().unwrap_or(1);
        (self.fields.len() as u64 * widest).div_ceil(8)
    }

    /// The baseline of the line of totals.
    fn base(&self) -> f64 {
        let source = 42.0 + self.fields.len() as f64 * 26.0 + 20.0;
        let grid = 24.0 + self.rows() as f64 * 30.0;
        source.max(grid) + 28.0
    }

    fn move_chosen(&mut self, down: bool) {
        let to = if down {
            self.chosen + 1
        } else {
            self.chosen.wrapping_sub(1)
        };
        if to < self.fields.len() {
            self.fields.swap(self.chosen, to);
            self.chosen = to;
        }
    }
}

impl Figure for StructLayout {
    fn size(&self) -> (u32, u32) {
        (400, self.base() as u32 + 32)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let types = self.types();
        let placed = self.placed();
        // Left: the declaration, a field to a line.
        svg.text(
            (8.0, 16.0),
            "lf-mono lf-small lf-muted",
            if self.c_order {
                "#[repr(C)]"
            } else {
                "// rustc orders them"
            },
        );
        svg.text(
            (8.0, 34.0),
            "lf-mono lf-small",
            &format!("struct {} {{", self.name),
        );
        for (i, (name, kind)) in self.fields.iter().enumerate() {
            let y = 42.0 + i as f64 * 26.0;
            let chosen = i == self.chosen;
            let label = format!(
                "Field {name}, a {}{}",
                kind.name,
                if chosen { ": picked" } else { "" }
            );
            svg.hit(&format!("field:{i}"), &label, |s| {
                s.rect(
                    (8.0, y, 142.0, 22.0),
                    5.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.path(&format!("M14 {} h12 v12 h-12 z", y + 5.0), tint(i));
                s.text(
                    (34.0, y + 15.0),
                    "lf-mono lf-small",
                    &format!("{name}: {},", kind.name),
                );
            });
        }
        svg.text(
            (8.0, 42.0 + self.fields.len() as f64 * 26.0 + 14.0),
            "lf-mono lf-small",
            "}",
        );
        // Right: the bytes, eight to a row.
        let (left, top, cell, row) = (184.0, 24.0, 26.0, 30.0);
        svg.text(
            (left + 4.0 * cell, 14.0),
            "lf-mid lf-small lf-muted",
            "its bytes, 8 to a row",
        );
        for r in 0..placed.size.div_ceil(8) {
            svg.text(
                (left - 6.0, top + r as f64 * row + 19.0),
                "lf-end lf-tiny lf-muted",
                &(r * 8).to_string(),
            );
        }
        let mut byte = 0;
        while byte < placed.size {
            let owner = placed.owner(&types, byte);
            let row_end = ((byte / 8 + 1) * 8).min(placed.size);
            let mut end = byte + 1;
            while end < row_end && placed.owner(&types, end) == owner {
                end += 1;
            }
            let y = top + (byte / 8) as f64 * row;
            run(
                &mut svg,
                (left + (byte % 8) as f64 * cell, y),
                (end - byte) as f64,
                (cell, row),
                owner.map_or("lf-soft", tint),
            );
            let middle = left + ((byte % 8) as f64 + (end - byte) as f64 / 2.0) * cell;
            let one = end - byte == 1;
            match owner {
                Some(i) => {
                    let name: String = self.fields[i]
                        .0
                        .chars()
                        .take(if one { 4 } else { 12 })
                        .collect();
                    svg.text(
                        (middle, y + 19.0),
                        if one {
                            "lf-mid lf-tiny lf-bold"
                        } else {
                            "lf-mid lf-small lf-bold"
                        },
                        &name,
                    );
                }
                None => {
                    svg.text((middle, y + 19.0), "lf-mid lf-tiny lf-muted", "pad");
                }
            }
            byte = end;
        }
        let padding = placed.padding(&types);
        let base = self.base();
        svg.text(
            (200.0, base),
            "lf-mid lf-big",
            &format!(
                "{} · alignment {} · {}",
                byte_count(placed.size),
                placed.align,
                if padding == 0 {
                    "no padding".to_owned()
                } else {
                    format!("{padding} of padding")
                }
            ),
        );
        svg.text(
            (200.0, base + 20.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} one 64-byte cache line",
                counted(
                    placed.per_line() as usize,
                    "whole value fits",
                    "whole values fit"
                )
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "repr",
                "Layout",
                &["repr(C)", "repr(Rust)"],
                usize::from(!self.c_order),
            ),
            button("up", "Move up", self.chosen > 0),
            button("down", "Move down", self.chosen + 1 < self.fields.len()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("field:").and_then(|i| i.parse::<usize>().ok())
            && i < self.fields.len()
        {
            self.chosen = i;
        }
        if let Some(repr) = action.picked("repr") {
            self.c_order = repr == 0;
        }
        match action.pressed() {
            Some("up") => self.move_chosen(false),
            Some("down") => self.move_chosen(true),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let types = self.types();
        let placed = self.placed();
        let at: Vec<String> = placed
            .order
            .iter()
            .enumerate()
            .map(|(nth, &i)| {
                let (name, kind) = &self.fields[i];
                format!(
                    "{name}: {} at {}{}",
                    kind.name,
                    if nth == 0 { "byte " } else { "" },
                    placed.offsets[i]
                )
            })
            .collect();
        let padding = placed.padding(&types);
        format!(
            "{} {}: {}, alignment {}, {}, so {} a 64-byte cache line.",
            if self.c_order {
                format!("As written with repr(C), {} has", self.name)
            } else {
                format!("With the default repr(Rust), rustc may give {}", self.name)
            },
            listed(&at),
            byte_count(placed.size),
            placed.align,
            if padding == 0 {
                "no padding".to_owned()
            } else {
                format!("{} of padding", byte_count(padding))
            },
            counted(placed.per_line() as usize, "value fits", "values fit"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let types = self.types();
        let placed = self.placed();
        all_wanted(goal, |key, want| match key {
            "repr" => want == if self.c_order { "c" } else { "rust" },
            "size" => want.parse() == Ok(placed.size),
            "align" => want.parse() == Ok(placed.align),
            "padding" => want.parse() == Ok(placed.padding(&types)),
            "perline" => want.parse() == Ok(placed.per_line()),
            "order" => {
                let names: Vec<&str> = self.fields.iter().map(|(n, _)| n.as_str()).collect();
                want == names.join(",")
            }
            _ => false,
        })
    }
}

// An enum's tag, payloads and niche.

/// How an enum is laid out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnumShape {
    pub size: u64,
    pub align: u64,
    /// Bytes of tag at the front: none when a niche tells the variants
    /// apart, or when there is only one variant.
    pub tag: u64,
    /// The variant whose payload's spare patterns stand for the others.
    pub niche: Option<usize>,
    /// Where each variant's payload starts.
    pub at: Vec<Option<u64>>,
}

/// Lays out an enum whose variants carry one value or none, as rustc
/// does: a niche when exactly one variant has a payload and that type has
/// a spare pattern for every other variant; otherwise a one-byte tag and
/// each payload at the next multiple of its alignment.
pub fn enum_shape(payloads: &[Option<Ty>]) -> EnumShape {
    let n = payloads.len() as u64;
    let with_data: Vec<(usize, Ty)> = payloads
        .iter()
        .enumerate()
        .filter_map(|(i, p)| p.map(|p| (i, p)))
        .collect();
    if let [(only, p)] = with_data[..]
        && (n == 1 || p.spare >= n - 1)
    {
        let mut at = vec![None; payloads.len()];
        at[only] = Some(0);
        return EnumShape {
            size: p.size,
            align: p.align,
            tag: 0,
            niche: (n > 1).then_some(only),
            at,
        };
    }
    let tag = u64::from(n > 1);
    let align = with_data.iter().map(|(_, p)| p.align).max().unwrap_or(1);
    let at: Vec<Option<u64>> = payloads
        .iter()
        .map(|p| p.map(|p| round_up(tag, p.align)))
        .collect();
    let end = with_data
        .iter()
        .map(|(i, p)| at[*i].unwrap_or(0) + p.size)
        .max()
        .unwrap_or(0)
        .max(tag);
    EnumShape {
        size: round_up(end, align),
        align,
        tag,
        niche: None,
        at,
    }
}

/// What a byte of a variant is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Tag,
    Padding,
    Payload,
    Unused,
    /// Part of a pattern the payload's type can never hold.
    Spare,
}

/// The payloads the pick offers; the first is "no payload".
const PAYLOADS: [&str; 8] = [
    "none",
    "u8",
    "bool",
    "u32",
    "NonZeroU32",
    "u64",
    "&T",
    "Box<T>",
];

/// The names of the variants that are added.
const EXTRA: [&str; 4] = ["First", "Second", "Other", "Extra"];

/// An enum whose variants and payloads are changed, with its bytes.
#[derive(Clone, Debug)]
pub struct EnumLayout {
    variants: Vec<(String, Option<Ty>)>,
    /// The variant the payload pick changes.
    chosen: usize,
}

impl EnumLayout {
    /// `variants` is the declaration ("None,Some:u32"): two to four,
    /// each with one payload type or none.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut variants: Vec<(String, Option<Ty>)> = spec
            .text("variants", "None,Some:u32")
            .split(',')
            .take(4)
            .map(|part| match part.split_once(':') {
                Some((name, kind)) => (name.trim().to_owned(), named(kind.trim())),
                None => (part.trim().to_owned(), None),
            })
            .collect();
        while variants.len() < 2 {
            variants.push((EXTRA[variants.len()].to_owned(), None));
        }
        let chosen = variants
            .iter()
            .position(|(_, p)| p.is_some())
            .unwrap_or(variants.len() - 1);
        Self { variants, chosen }
    }

    fn shape(&self) -> EnumShape {
        let payloads: Vec<Option<Ty>> = self.variants.iter().map(|(_, p)| *p).collect();
        enum_shape(&payloads)
    }

    /// A variant as it is written: `Some(u32)`, `None`.
    fn written(&self, i: usize) -> String {
        let (name, payload) = &self.variants[i];
        match payload {
            Some(p) => format!("{name}({})", p.name),
            None => name.clone(),
        }
    }

    /// The type's name: `Option<u32>` when it has that shape.
    fn title(&self) -> String {
        match &self.variants[..] {
            [(none, None), (some, Some(p))] if none == "None" && some == "Some" => {
                format!("Option<{}>", p.name)
            }
            _ => format!("an enum of {} variants", self.variants.len()),
        }
    }

    /// The pattern that stands for variant `i` when variant `holder`'s
    /// payload has the niche.
    fn spare_value(&self, holder: usize, i: usize) -> u64 {
        let before = (0..i).filter(|v| *v != holder).count() as u64;
        self.variants[holder].1.map_or(0, |p| p.first_spare) + before
    }

    fn role(&self, shape: &EnumShape, variant: usize, byte: u64) -> Role {
        if let Some(holder) = shape.niche {
            return if variant == holder {
                Role::Payload
            } else {
                Role::Spare
            };
        }
        if byte < shape.tag {
            return Role::Tag;
        }
        match (shape.at[variant], self.variants[variant].1) {
            (Some(at), Some(_)) if byte < at => Role::Padding,
            (Some(at), Some(p)) if byte < at + p.size => Role::Payload,
            _ => Role::Unused,
        }
    }

    /// How the variants are told apart, in a line: `short` to fit the
    /// drawing's width.
    fn told(&self, shape: &EnumShape, short: bool) -> String {
        match shape.niche {
            Some(holder) => {
                let kind = self.variants[holder].1.map_or("", |p| p.name);
                let others: Vec<String> = (0..self.variants.len())
                    .filter(|i| *i != holder)
                    .map(|i| {
                        format!(
                            "{} is {}{}",
                            self.variants[i].0,
                            if short { "" } else { "the pattern " },
                            self.spare_value(holder, i)
                        )
                    })
                    .collect();
                if !short {
                    format!("no tag: {}, which no {kind} holds", listed(&others))
                } else if others.len() == 1 {
                    format!("no tag: {}, a pattern no {kind} holds", others[0])
                } else {
                    format!("no tag: {}, patterns no {kind} holds", others.join(", "))
                }
            }
            None if shape.tag == 0 => "one variant: nothing to tell apart".to_owned(),
            None if shape.at.iter().all(Option::is_none) => {
                "only a tag: no variant carries a value".to_owned()
            }
            None => "byte 0 is the tag: it says which variant this is".to_owned(),
        }
    }

    fn payload_index(&self) -> usize {
        self.variants[self.chosen]
            .1
            .and_then(|p| PAYLOADS.iter().position(|name| *name == p.name))
            .unwrap_or(0)
    }
}

impl Figure for EnumLayout {
    fn size(&self) -> (u32, u32) {
        (400, 252)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let shape = self.shape();
        let n = self.variants.len();
        svg.text((8.0, 16.0), "lf-mono lf-bold", &self.title());
        svg.text(
            (392.0, 16.0),
            "lf-end lf-small lf-muted",
            "a row for each variant's bytes",
        );
        let pitch = (152.0 / n as f64).min(50.0);
        let (top, high) = (26.0, pitch - 8.0);
        let (left, wide) = (144.0, 248.0);
        let cell = (wide / shape.size.max(1) as f64).min(31.0);
        for i in 0..n {
            let y = top + i as f64 * pitch;
            let chosen = i == self.chosen;
            let label = format!(
                "Variant {}{}",
                self.written(i),
                if chosen { ": picked" } else { "" }
            );
            svg.hit(&format!("variant:{i}"), &label, |s| {
                s.rect(
                    (8.0, y, 126.0, high),
                    5.0,
                    if chosen { "lf-bit lf-chosen" } else { "lf-bit" },
                );
                s.text(
                    (16.0, y + high / 2.0 + 4.0),
                    "lf-mono lf-small",
                    &self.written(i),
                );
            });
            let mut byte = 0;
            while byte < shape.size {
                let role = self.role(&shape, i, byte);
                let mut end = byte + 1;
                while end < shape.size && self.role(&shape, i, end) == role {
                    end += 1;
                }
                let class = match role {
                    Role::Tag => "lf-on",
                    Role::Padding => "lf-soft",
                    Role::Payload => "lf-c2",
                    Role::Unused => "lf-box",
                    Role::Spare => "lf-c4",
                };
                run(
                    &mut svg,
                    (left + byte as f64 * cell, y),
                    (end - byte) as f64,
                    (cell, high),
                    class,
                );
                let width = (end - byte) as f64 * cell;
                let middle = left + byte as f64 * cell + width / 2.0;
                let (text, class) = match role {
                    Role::Tag => (i.to_string(), "lf-mid lf-mono lf-small lf-on-ink"),
                    Role::Padding => ("pad".to_owned(), "lf-mid lf-tiny lf-muted"),
                    Role::Payload => (
                        self.variants[i].1.map_or("", |p| p.name).to_owned(),
                        "lf-mid lf-mono lf-small",
                    ),
                    Role::Unused => ("unused".to_owned(), "lf-mid lf-tiny lf-muted"),
                    Role::Spare => {
                        let value = self.spare_value(shape.niche.unwrap_or(0), i);
                        (
                            if width >= 70.0 {
                                format!("holds {value}")
                            } else {
                                value.to_string()
                            },
                            "lf-mid lf-mono lf-small",
                        )
                    }
                };
                // A label only where it fits its run of bytes.
                let per_char = if class.contains("lf-tiny") { 5.2 } else { 6.8 };
                if text.chars().count() as f64 * per_char <= width - 2.0 {
                    svg.text((middle, y + high / 2.0 + 4.0), class, &text);
                }
                byte = end;
            }
        }
        // The byte offsets under the last row.
        let below = top + n as f64 * pitch;
        let every = if shape.size > 8 { 4 } else { 1 };
        for b in (0..shape.size).step_by(every) {
            svg.text(
                (left + (b as f64 + 0.5) * cell, below + 4.0),
                "lf-mid lf-tiny lf-muted",
                &b.to_string(),
            );
        }
        svg.text((8.0, below + 4.0), "lf-tiny lf-muted", "byte offsets →");
        svg.text((200.0, 208.0), "lf-mid lf-small", &self.told(&shape, true));
        svg.text(
            (200.0, 236.0),
            "lf-mid lf-big",
            &format!(
                "{} · alignment {} · {}",
                byte_count(shape.size),
                shape.align,
                if shape.tag == 0 {
                    "no tag".to_owned()
                } else {
                    format!("{} of tag", byte_count(shape.tag))
                }
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "payload",
                &format!("What {} carries", self.variants[self.chosen].0),
                &PAYLOADS,
                self.payload_index(),
            ),
            button("add", "Add a variant", self.variants.len() < 4),
            button("remove", "Remove the last", self.variants.len() > 2),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(i) = action.hit("variant:").and_then(|i| i.parse::<usize>().ok())
            && i < self.variants.len()
        {
            self.chosen = i;
        }
        if let Some(payload) = action.picked("payload") {
            self.variants[self.chosen].1 = PAYLOADS.get(payload).and_then(|name| named(name));
        }
        match action.pressed() {
            Some("add") if self.variants.len() < 4 => {
                self.variants
                    .push((EXTRA[self.variants.len()].to_owned(), None));
            }
            Some("remove") if self.variants.len() > 2 => {
                self.variants.pop();
                self.chosen = self.chosen.min(self.variants.len() - 1);
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let shape = self.shape();
        let variants: Vec<String> = (0..self.variants.len()).map(|i| self.written(i)).collect();
        let how = match shape.niche {
            Some(_) => self.told(&shape, false),
            None if shape.tag == 0 => "there is no tag".to_owned(),
            None => {
                let at: Vec<String> = (0..self.variants.len())
                    .filter_map(|i| {
                        shape.at[i]
                            .map(|at| format!("{}'s payload at byte {at}", self.variants[i].0))
                    })
                    .collect();
                if at.is_empty() {
                    "a 1-byte tag is all of it".to_owned()
                } else {
                    format!("a 1-byte tag at byte 0, then {}", listed(&at))
                }
            }
        };
        format!(
            "{} with the variants {} takes {}, alignment {}: {how}.",
            capital(&self.title()),
            listed(&variants),
            byte_count(shape.size),
            shape.align,
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let shape = self.shape();
        all_wanted(goal, |key, want| match key {
            "size" => want.parse() == Ok(shape.size),
            "align" => want.parse() == Ok(shape.align),
            "tag" => want.parse() == Ok(shape.tag),
            "niche" => (want == "1") == shape.niche.is_some(),
            "variants" => want.parse() == Ok(self.variants.len()),
            _ => false,
        })
    }
}

/// `text` with its first letter a capital.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

// Pointers thin and fat, and what they point at.

/// The type the pointers figure shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Ref,
    Slice,
    Str,
    Boxed,
    Vector,
    Text,
    Dyn,
    Nested,
}

impl Kind {
    const ALL: [Self; 8] = [
        Self::Ref,
        Self::Slice,
        Self::Str,
        Self::Boxed,
        Self::Vector,
        Self::Text,
        Self::Dyn,
        Self::Nested,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Ref => "ref",
            Self::Slice => "slice",
            Self::Str => "str",
            Self::Boxed => "box",
            Self::Vector => "vec",
            Self::Text => "string",
            Self::Dyn => "dyn",
            Self::Nested => "nested",
        }
    }

    /// The type as it is written.
    fn name(self) -> &'static str {
        match self {
            Self::Ref => "&u32",
            Self::Slice => "&[u32]",
            Self::Str => "&str",
            Self::Boxed => "Box<u32>",
            Self::Vector => "Vec<u32>",
            Self::Text => "String",
            Self::Dyn => "&dyn Shape",
            Self::Nested => "Vec<Vec<u32>>",
        }
    }
}

/// The text the string types show the start of: é is two bytes in UTF-8.
const SAMPLE: &str = "één dag";
/// The elements of the array that the borrowing types look into.
const BACKING: usize = 6;
/// The elements of each inner row of the nested vector.
const ROW: u64 = 4;
/// A machine word, and so a pointer, a length or a capacity.
const WORD: u64 = 8;
/// A `Vec`'s three words.
const HEADER: u64 = 3 * WORD;
/// Addresses for the drawing: someone's array, a heap block, the binary.
const ELSEWHERE: u64 = 0x7f40;
const HEAP: u64 = 0x5a00;
const BINARY: u64 = 0x1040;

/// What a value of the chosen type is made of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts {
    /// The words of the value itself, each with what it holds.
    pub words: Vec<(&'static str, String)>,
    /// The bytes of heap the value owns, and in how many allocations.
    pub heap: u64,
    pub allocations: u64,
    /// What its length word says, when it has one.
    pub len: Option<u64>,
}

impl Parts {
    /// The size of the value itself, which is what `size_of` reports.
    pub fn value(&self) -> u64 {
        self.words.len() as u64 * WORD
    }
}

fn address(at: u64) -> String {
    format!("{at:#06x}")
}

/// A pointer type, the words it is made of and the memory they refer to.
#[derive(Clone, Debug)]
pub struct Pointers {
    kind: Kind,
    /// Elements, characters or rows, by the type.
    n: usize,
}

impl Pointers {
    /// `type` is one of `ref`, `slice`, `str`, `box`, `vec`, `string`,
    /// `dyn` and `nested`; `n` (1 to 6) the elements, characters or rows.
    pub fn new(spec: &FigureSpec) -> Self {
        let kind = Kind::ALL
            .into_iter()
            .find(|k| k.key() == spec.text("type", "ref"))
            .unwrap_or(Kind::Ref);
        Self {
            kind,
            n: usize::try_from(spec.whole("n", 3).clamp(1, BACKING as i64)).unwrap_or(3),
        }
    }

    /// The first `n` characters of the sample.
    fn text(&self) -> &'static str {
        let end = SAMPLE
            .char_indices()
            .nth(self.n)
            .map_or(SAMPLE.len(), |(at, _)| at);
        &SAMPLE[..end]
    }

    pub fn parts(&self) -> Parts {
        let n = self.n as u64;
        let text = self.text().len() as u64;
        let word = |name, value: u64| (name, value.to_string());
        let (words, heap, allocations, len) = match self.kind {
            Kind::Ref => (vec![("ptr", address(ELSEWHERE + 4 * (n - 1)))], 0, 0, None),
            Kind::Slice => (
                vec![("ptr", address(ELSEWHERE)), word("len", n)],
                0,
                0,
                Some(n),
            ),
            Kind::Str => (
                vec![("ptr", address(BINARY)), word("len", text)],
                0,
                0,
                Some(text),
            ),
            Kind::Boxed => (vec![("ptr", address(HEAP))], 4, 1, None),
            Kind::Vector => (
                vec![("ptr", address(HEAP)), word("len", n), word("cap", n)],
                4 * n,
                1,
                Some(n),
            ),
            Kind::Text => (
                vec![("ptr", address(HEAP)), word("len", text), word("cap", text)],
                text,
                1,
                Some(text),
            ),
            Kind::Dyn => (
                vec![("data", address(ELSEWHERE)), ("vtable", address(BINARY))],
                0,
                0,
                None,
            ),
            Kind::Nested => (
                vec![("ptr", address(HEAP)), word("len", n), word("cap", n)],
                n * HEADER + n * ROW * 4,
                1 + n,
                Some(n),
            ),
        };
        Parts {
            words,
            heap,
            allocations,
            len,
        }
    }

    /// The bytes of `Vec` headers in the nested vector, the outer one
    /// counted.
    fn headers(&self) -> u64 {
        HEADER + self.n as u64 * HEADER
    }

    /// What to notice about this type, in a line.
    fn note(&self) -> String {
        match self.kind {
            Kind::Ref => "a thin pointer: the address of one u32 and nothing more".to_owned(),
            Kind::Slice => "a fat pointer: len says how many elements it may look at".to_owned(),
            Kind::Str => format!(
                "a fat pointer: len is {} for {} (é takes 2)",
                byte_count(self.text().len() as u64),
                counted(self.n, "character", "characters")
            ),
            Kind::Boxed => {
                "a thin pointer that owns its block and frees it when dropped".to_owned()
            }
            Kind::Vector => {
                "len elements are in use; cap is the room before it must grow".to_owned()
            }
            Kind::Text => "a Vec<u8> that is valid UTF-8: len and cap count bytes".to_owned(),
            Kind::Dyn => "a fat pointer: the vtable says what the data is and does".to_owned(),
            Kind::Nested => format!(
                "{} of headers and {} allocations for {} of numbers",
                byte_count(self.headers()),
                1 + self.n,
                byte_count(self.n as u64 * ROW * 4)
            ),
        }
    }

    /// The slider's label and what it shows, by the type.
    fn slider_says(&self) -> (&'static str, String) {
        match self.kind {
            Kind::Ref => ("Element pointed at", format!("element {}", self.n - 1)),
            Kind::Slice | Kind::Vector => ("Elements", self.n.to_string()),
            Kind::Str | Kind::Text => ("Characters", format!("\"{}\"", self.text())),
            Kind::Nested => ("Rows", self.n.to_string()),
            Kind::Boxed | Kind::Dyn => ("Elements", "not used by this type".to_owned()),
        }
    }

    /// A row of `u32` cells: `count` of them, those in `lit` tinted.
    fn draw_elements(&self, svg: &mut Svg, count: usize, lit: std::ops::Range<usize>, says: &str) {
        let (left, top, cell) = (176.0, 84.0, 36.0);
        for i in 0..count {
            let x = left + i as f64 * cell;
            let on = lit.contains(&i);
            svg.rect(
                (x + 1.0, top, cell - 2.0, 30.0),
                3.0,
                if on { "lf-c2" } else { "lf-box" },
            );
            svg.text(
                (x + cell / 2.0, top + 19.0),
                if on {
                    "lf-mid lf-mono lf-small"
                } else {
                    "lf-mid lf-mono lf-small lf-muted"
                },
                &((i + 1) * 10).to_string(),
            );
        }
        svg.arrow(
            (136.0, 37.0),
            (left + (lit.start as f64 + 0.5) * cell, top - 2.0),
            "lf-line",
        );
        svg.text((left, top + 46.0), "lf-small", says);
        svg.text(
            (left, top + 62.0),
            "lf-small lf-muted",
            "each cell is one u32: 4 bytes",
        );
    }

    /// The bytes of a text, a character to a box: `lit` bytes tinted.
    fn draw_text(&self, svg: &mut Svg, text: &str, lit: usize, says: &str) {
        let (left, top, cell) = (176.0, 84.0, 24.0);
        for (at, c) in text.char_indices() {
            let x = left + at as f64 * cell;
            let on = at < lit;
            svg.rect(
                (x + 1.0, top, cell * c.len_utf8() as f64 - 2.0, 30.0),
                3.0,
                if on { "lf-c2" } else { "lf-box" },
            );
            svg.text(
                (x + cell * c.len_utf8() as f64 / 2.0, top + 20.0),
                if on {
                    "lf-mid lf-mono"
                } else {
                    "lf-mid lf-mono lf-muted"
                },
                &c.to_string(),
            );
        }
        for (at, byte) in text.bytes().enumerate() {
            svg.text(
                (left + (at as f64 + 0.5) * cell, top + 42.0),
                "lf-mid lf-mono lf-tiny lf-muted",
                &format!("{byte:02X}"),
            );
        }
        svg.arrow((136.0, 37.0), (left + cell / 2.0, top - 2.0), "lf-line");
        svg.text((left, top + 60.0), "lf-small", says);
    }

    fn draw_dyn(svg: &mut Svg) {
        svg.rect((176.0, 84.0, 132.0, 30.0), 3.0, "lf-c2");
        svg.text((184.0, 103.0), "lf-mono lf-small", "Circle { r: f32 }");
        svg.text((316.0, 103.0), "lf-small lf-muted", "4 bytes");
        svg.arrow((136.0, 37.0), (194.0, 82.0), "lf-line");
        svg.text(
            (176.0, 132.0),
            "lf-small",
            "the vtable for Circle, in the binary",
        );
        svg.rect((176.0, 138.0, 216.0, 66.0), 4.0, "lf-c5");
        for (i, line) in [
            "drop: how to destroy a Circle",
            "size: 4, align: 4",
            "area: the code of Circle::area",
        ]
        .iter()
        .enumerate()
        {
            svg.text((184.0, 156.0 + i as f64 * 18.0), "lf-mono lf-small", line);
        }
        svg.arrow((136.0, 71.0), (174.0, 150.0), "lf-line");
    }

    fn draw_nested(&self, svg: &mut Svg) {
        let n = self.n as u64;
        svg.text(
            (221.0, 54.0),
            "lf-mid lf-small",
            &format!("{n} × 24 B of headers"),
        );
        svg.text((346.0, 54.0), "lf-mid lf-small", &format!("{n} × 16 B"));
        for i in 0..self.n {
            let y = 62.0 + i as f64 * 22.0;
            svg.rect((176.0, y, 90.0, 18.0), 3.0, "lf-c1");
            svg.text((221.0, y + 13.0), "lf-mid lf-mono lf-tiny", "ptr len cap");
            svg.rect((300.0, y, 92.0, 18.0), 3.0, "lf-c2");
            svg.text((346.0, y + 13.0), "lf-mid lf-mono lf-tiny", "4 × u32");
            svg.arrow((266.0, y + 9.0), (298.0, y + 9.0), "lf-line");
        }
        svg.arrow((136.0, 37.0), (174.0, 70.0), "lf-line");
    }
}

impl Figure for Pointers {
    fn size(&self) -> (u32, u32) {
        (400, 250)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let parts = self.parts();
        svg.text(
            (8.0, 14.0),
            "lf-small lf-muted",
            &format!("the value: a {}", self.kind.name()),
        );
        for (i, (name, value)) in parts.words.iter().enumerate() {
            let y = 22.0 + i as f64 * 34.0;
            svg.rect((8.0, y, 128.0, 30.0), 5.0, "lf-c1");
            svg.text((16.0, y + 19.0), "lf-small lf-bold", name);
            svg.text((128.0, y + 19.0), "lf-end lf-mono lf-small", value);
        }
        svg.text(
            (8.0, 22.0 + parts.words.len() as f64 * 34.0 + 12.0),
            "lf-small lf-muted",
            &format!(
                "{}, 8 bytes each",
                counted(parts.words.len(), "word", "words")
            ),
        );
        let n = self.n;
        match self.kind {
            Kind::Ref => self.draw_elements(
                &mut svg,
                BACKING,
                n - 1..n,
                "an array that someone else owns",
            ),
            Kind::Slice => {
                self.draw_elements(&mut svg, BACKING, 0..n, "an array that someone else owns")
            }
            Kind::Boxed => self.draw_elements(&mut svg, 1, 0..1, "a heap block the Box owns"),
            Kind::Vector => self.draw_elements(&mut svg, n, 0..n, "a heap block the Vec owns"),
            Kind::Str => self.draw_text(
                &mut svg,
                SAMPLE,
                self.text().len(),
                "a literal's bytes, in the binary",
            ),
            Kind::Text => self.draw_text(
                &mut svg,
                self.text(),
                self.text().len(),
                "a heap block the String owns",
            ),
            Kind::Dyn => Self::draw_dyn(&mut svg),
            Kind::Nested => self.draw_nested(&mut svg),
        }
        svg.text(
            (200.0, 222.0),
            "lf-mid lf-big",
            &if parts.heap == 0 {
                format!("{}, and it owns no heap", byte_count(parts.value()))
            } else {
                format!(
                    "{} + {} on the heap",
                    byte_count(parts.value()),
                    grouped(u128::from(parts.heap))
                )
            },
        );
        svg.text((200.0, 240.0), "lf-mid lf-small", &self.note());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = Kind::ALL.iter().map(|k| k.name()).collect();
        let (label, shown) = self.slider_says();
        vec![
            pick(
                "type",
                "Type",
                &names,
                Kind::ALL.iter().position(|k| *k == self.kind).unwrap_or(0),
            ),
            slider("n", label, (1.0, BACKING as f64, 1.0), self.n as f64, shown),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(kind) = action.picked("type") {
            self.kind = Kind::ALL[kind.min(Kind::ALL.len() - 1)];
        }
        if let Some(n) = action.set("n") {
            self.n = stop(n, 1, BACKING);
        }
    }

    fn readout(&self) -> String {
        let parts = self.parts();
        let words: Vec<String> = parts
            .words
            .iter()
            .map(|(name, value)| format!("{name} {value}"))
            .collect();
        format!(
            "A {} is {} ({}), {}: {}; {}.",
            self.kind.name(),
            counted(parts.words.len(), "word", "words"),
            listed(&words),
            byte_count(parts.value()),
            if parts.heap == 0 {
                "it owns no heap".to_owned()
            } else {
                format!(
                    "it owns {} of heap in {}",
                    byte_count(parts.heap),
                    counted(parts.allocations as usize, "allocation", "allocations")
                )
            },
            self.note(),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let parts = self.parts();
        all_wanted(goal, |key, want| match key {
            "type" => want == self.kind.key(),
            "n" => want.parse() == Ok(self.n),
            "value" => want.parse() == Ok(parts.value()),
            "heap" => want.parse() == Ok(parts.heap),
            "allocs" => want.parse() == Ok(parts.allocations),
            "len" => want.parse().ok() == parts.len,
            _ => false,
        })
    }
}

// A stack filling with frames.

/// How deep the slider can ask the recursion to go.
const DEPTHS: [u64; 17] = [
    1, 2, 5, 10, 20, 50, 100, 200, 500, 1_000, 2_000, 5_000, 10_000, 20_000, 50_000, 100_000,
    200_000,
];
/// The local each frame can hold: its bytes and how it is written.
const LOCALS: [(u64, &str); 4] = [
    (0, "no buffer"),
    (1024, "[u8; 1024]"),
    (65_536, "[u8; 65536]"),
    (1 << 20, "[u8; 1 << 20]"),
];
/// What a frame holds besides the local: the saved registers, the return
/// address and the argument. Measured for the lesson's function in a
/// debug build on AArch64; it differs by function and by machine.
const OVERHEAD: u64 = 80;
/// The default stacks: the main thread's on Linux, and a spawned Rust
/// thread's.
const MAIN_STACK: u64 = 8 << 20;
const SPAWNED_STACK: u64 = 2 << 20;

/// How many frames of `frame` bytes fit a stack of `stack` bytes.
pub fn frames_that_fit(stack: u64, frame: u64) -> u64 {
    stack / frame.max(1)
}

/// A recursion's frames against a thread's stack.
#[derive(Clone, Debug)]
pub struct Stack {
    /// Which of [`DEPTHS`] and of [`LOCALS`].
    depth: usize,
    local: usize,
    spawned: bool,
}

impl Stack {
    /// `depth` is how many calls deep (the nearest the slider has),
    /// `local` the bytes of the buffer in each frame, `thread` is `main`
    /// or `spawned`.
    pub fn new(spec: &FigureSpec) -> Self {
        let depth = u64::try_from(spec.whole("depth", 100)).unwrap_or(100);
        let local = u64::try_from(spec.whole("local", 1024)).unwrap_or(1024);
        Self {
            depth: DEPTHS.iter().rposition(|d| *d <= depth).unwrap_or(0),
            local: LOCALS.iter().rposition(|(l, _)| *l <= local).unwrap_or(0),
            spawned: spec.text("thread", "main") == "spawned",
        }
    }

    fn depth(&self) -> u64 {
        DEPTHS[self.depth]
    }

    fn frame(&self) -> u64 {
        LOCALS[self.local].0 + OVERHEAD
    }

    fn limit(&self) -> u64 {
        if self.spawned {
            SPAWNED_STACK
        } else {
            MAIN_STACK
        }
    }

    fn used(&self) -> u64 {
        self.depth() * self.frame()
    }

    fn room(&self) -> u64 {
        frames_that_fit(self.limit(), self.frame())
    }

    fn overflows(&self) -> bool {
        self.used() > self.limit()
    }

    fn thread(&self) -> &'static str {
        if self.spawned {
            "a spawned thread"
        } else {
            "the main thread"
        }
    }
}

impl Figure for Stack {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let over = self.overflows();
        // Left: the stack as a column that fills from the top down.
        svg.text(
            (66.0, 14.0),
            "lf-mid lf-small lf-muted",
            &format!("stack of {}", bytes(self.limit() as f64)),
        );
        svg.rect((16.0, 22.0, 100.0, 170.0), 4.0, "lf-box");
        let share = (self.used() as f64 / self.limit() as f64).min(1.0);
        svg.rect(
            (16.0, 22.0, 100.0, (170.0 * share).max(3.0)),
            4.0,
            if over { "lf-fill-bad" } else { "lf-fill-good" },
        );
        svg.text(
            (66.0, 112.0),
            "lf-mid lf-bold",
            &if over {
                "overflow".to_owned()
            } else if share < 0.001 {
                "under 0.1% used".to_owned()
            } else {
                format!("{:.1}% used", share * 100.0)
            },
        );
        svg.rect(
            (16.0, 194.0, 100.0, 14.0),
            3.0,
            if over {
                "lf-fill-bad lf-flash"
            } else {
                "lf-fill-warn"
            },
        );
        svg.text((66.0, 204.5), "lf-mid lf-tiny", "guard page");
        svg.text(
            (66.0, 226.0),
            "lf-mid lf-small lf-muted",
            "it grows downwards",
        );
        // Right: the deepest frames, and the sums.
        let depth = self.depth();
        let shown = depth.min(3);
        if depth > shown {
            svg.text(
                (132.0, 34.0),
                "lf-small lf-muted",
                &format!("… {} above these", many(depth - shown, "frame", "frames")),
            );
        }
        for k in 0..shown {
            let call = depth - shown + k + 1;
            let y = 42.0 + k as f64 * 30.0;
            let last = k + 1 == shown;
            svg.rect(
                (132.0, y, 260.0, 26.0),
                4.0,
                match (last, over) {
                    (true, true) => "lf-fill-bad",
                    (true, false) => "lf-c3 lf-flash",
                    _ => "lf-c3",
                },
            );
            svg.text(
                (140.0, y + 17.0),
                "lf-mono lf-small",
                &format!("call {} of depth()", grouped(u128::from(call))),
            );
            svg.text(
                (384.0, y + 17.0),
                "lf-end lf-small",
                &format!("{} B", grouped(u128::from(self.frame()))),
            );
        }
        let local = LOCALS[self.local].0;
        svg.text(
            (132.0, 148.0),
            "lf-small",
            &format!(
                "a frame: {} + {OVERHEAD} = {} B",
                grouped(u128::from(local)),
                grouped(u128::from(self.frame()))
            ),
        );
        svg.text(
            (132.0, 162.0),
            "lf-tiny lf-muted",
            "(the local, then saved registers and return address)",
        );
        svg.text(
            (132.0, 180.0),
            "lf-small",
            &format!(
                "in use: {} × {} B = {}",
                grouped(u128::from(depth)),
                grouped(u128::from(self.frame())),
                bytes(self.used() as f64)
            ),
        );
        svg.text(
            (132.0, 196.0),
            "lf-small",
            &format!("room for {} such frames", grouped(u128::from(self.room()))),
        );
        svg.text(
            (262.0, 226.0),
            if over {
                "lf-mid lf-big lf-bad"
            } else {
                "lf-mid lf-big lf-good"
            },
            &if over {
                format!("overflows at call {}", grouped(u128::from(self.room() + 1)))
            } else {
                "it fits".to_owned()
            },
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let locals: Vec<&str> = LOCALS.iter().map(|(_, name)| *name).collect();
        vec![
            slider(
                "depth",
                "Calls deep",
                (0.0, (DEPTHS.len() - 1) as f64, 1.0),
                self.depth as f64,
                grouped(u128::from(self.depth())),
            ),
            pick("local", "A local in each frame", &locals, self.local),
            pick(
                "thread",
                "Thread",
                &["main: 8 MiB", "spawned: 2 MiB"],
                usize::from(self.spawned),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(depth) = action.set("depth") {
            self.depth = stop(depth, 0, DEPTHS.len() - 1);
        }
        if let Some(local) = action.picked("local") {
            self.local = local.min(LOCALS.len() - 1);
        }
        if let Some(thread) = action.picked("thread") {
            self.spawned = thread == 1;
        }
    }

    fn readout(&self) -> String {
        format!(
            "On {}, with {} of stack, {} deep at {} a frame uses {}: {}.",
            self.thread(),
            bytes(self.limit() as f64),
            many(self.depth(), "call", "calls"),
            byte_count(self.frame()),
            bytes(self.used() as f64),
            if self.overflows() {
                format!(
                    "the stack overflows at call {}",
                    grouped(u128::from(self.room() + 1))
                )
            } else {
                format!(
                    "it fits, with room for {} frames in all",
                    grouped(u128::from(self.room()))
                )
            }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "overflow" => (want == "1") == self.overflows(),
            "depth" => want.parse() == Ok(self.depth()),
            "local" => want.parse() == Ok(LOCALS[self.local].0),
            "thread" => want == if self.spawned { "spawned" } else { "main" },
            "room" => want.parse() == Ok(self.room()),
            _ => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU32, NonZeroU64};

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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    fn types(names: &[&str]) -> Vec<Ty> {
        names
            .iter()
            .map(|n| named(n).unwrap_or_else(|| panic!("no type {n}")))
            .collect()
    }

    fn payloads(names: &[&str]) -> Vec<Option<Ty>> {
        names.iter().map(|n| named(n)).collect()
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("rust.layout.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.layout.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        let Answer::Goal { goal } = &question.answer else {
            panic!("{key} is not a goal");
        };
        let spec = question.figure.as_ref().expect("a goal has a figure");
        (figure(spec).expect("the figure exists"), goal.clone())
    }

    // The lesson's own structs, for the compiler to lay out.

    #[allow(dead_code)]
    #[repr(C)]
    struct PairC {
        a: u8,
        b: u32,
    }

    #[allow(dead_code)]
    struct Row {
        a: u8,
        b: u32,
        c: u16,
    }

    #[allow(dead_code)]
    #[repr(C)]
    struct RowC {
        a: u8,
        b: u32,
        c: u16,
    }

    #[allow(dead_code)]
    struct Wide {
        a: u8,
        b: u64,
        c: u16,
        d: u32,
    }

    #[allow(dead_code)]
    #[repr(C)]
    struct WideC {
        a: u8,
        b: u64,
        c: u16,
        d: u32,
    }

    #[allow(dead_code)]
    #[repr(C)]
    struct WideSorted {
        b: u64,
        d: u32,
        c: u16,
        a: u8,
    }

    #[allow(dead_code)]
    struct Reading {
        ok: bool,
        value: f64,
        station: u16,
        kind: u8,
    }

    #[allow(dead_code)]
    #[repr(C)]
    struct ReadingC {
        ok: bool,
        value: f64,
        station: u16,
        kind: u8,
    }

    #[allow(dead_code)]
    #[repr(transparent)]
    struct Metres(f64);

    #[allow(dead_code)]
    #[repr(align(64))]
    struct Padded(std::sync::atomic::AtomicU64);

    #[allow(dead_code)]
    #[repr(C, packed)]
    struct Header {
        kind: u8,
        len: u32,
    }

    struct Marker;

    #[allow(dead_code)]
    trait Shape {
        fn area(&self) -> f32;
    }

    fn real<T>() -> (u64, u64) {
        (size_of::<T>() as u64, align_of::<T>() as u64)
    }

    fn model(names: &[&str], c_order: bool) -> (u64, u64) {
        let placed = place(&types(names), c_order);
        (placed.size, placed.align)
    }

    #[test]
    fn structs_are_laid_out_as_the_compiler_does() {
        assert_eq!(model(&["u8", "u32"], true), real::<PairC>());
        assert_eq!(model(&["u8", "u32", "u16"], true), real::<RowC>());
        assert_eq!(model(&["u8", "u32", "u16"], false), real::<Row>());
        assert_eq!(model(&["u8", "u64", "u16", "u32"], true), real::<WideC>());
        assert_eq!(model(&["u8", "u64", "u16", "u32"], false), real::<Wide>());
        assert_eq!(
            model(&["u64", "u32", "u16", "u8"], true),
            real::<WideSorted>()
        );
        assert_eq!(
            model(&["bool", "f64", "u16", "u8"], true),
            real::<ReadingC>()
        );
        assert_eq!(
            model(&["bool", "f64", "u16", "u8"], false),
            real::<Reading>()
        );
        // The numbers the lesson's text gives.
        assert_eq!(real::<PairC>(), (8, 4));
        assert_eq!(real::<RowC>(), (12, 4));
        assert_eq!(real::<Row>(), (8, 4));
        assert_eq!(real::<WideC>(), (24, 8));
        assert_eq!(real::<Wide>(), (16, 8));
        assert_eq!(real::<ReadingC>(), (24, 8));
        assert_eq!(real::<Reading>(), (16, 8));
        // Offsets in C order are the language's promise.
        let placed = place(&types(&["u8", "u32", "u16"]), true);
        assert_eq!(
            placed.offsets,
            [
                std::mem::offset_of!(RowC, a) as u64,
                std::mem::offset_of!(RowC, b) as u64,
                std::mem::offset_of!(RowC, c) as u64
            ]
        );
        assert_eq!(placed.padding(&types(&["u8", "u32", "u16"])), 5);
        assert_eq!(placed.per_line(), 5);
        let sorted = place(&types(&["u8", "u32", "u16"]), false);
        assert_eq!(sorted.offsets, [6, 0, 4]);
        assert_eq!(sorted.order, [1, 2, 0]);
    }

    #[test]
    fn the_other_reprs_are_as_the_text_says() {
        assert_eq!(real::<Metres>(), real::<f64>());
        assert_eq!(real::<Padded>(), (64, 64));
        assert_eq!(size_of::<[std::sync::atomic::AtomicU64; 8]>(), 64);
        assert_eq!(size_of::<[Padded; 8]>(), 512);
        assert_eq!(real::<Header>(), (5, 1));
        assert_eq!(std::mem::offset_of!(Header, len), 1);
        assert_eq!(size_of::<()>(), 0);
        assert_eq!(size_of::<Marker>(), 0);
        assert_eq!(size_of::<[u8; 0]>(), 0);
        assert_eq!(real::<[u16; 3]>(), (6, 2));
        let nothing: Vec<()> = vec![(); 1000];
        assert_eq!(nothing.capacity(), usize::MAX, "it never allocates");
    }

    #[allow(dead_code)]
    enum Msg {
        Quit,
        Move(u32),
        Key(u8),
    }

    #[allow(dead_code)]
    enum RefAndTwo {
        A(&'static u8),
        B,
        C,
    }

    #[allow(dead_code)]
    enum NonZeroAndTwo {
        A(NonZeroU32),
        B,
        C,
    }

    #[allow(dead_code)]
    enum BoolAndThree {
        A(bool),
        B,
        C,
        D,
    }

    #[allow(dead_code)]
    enum TwoPayloads {
        A(u32),
        B(u8),
    }

    #[allow(dead_code)]
    enum TwoBools {
        A(bool),
        B(bool),
    }

    #[allow(dead_code)]
    enum BoxAndByte {
        A(Box<u64>),
        B(u8),
    }

    #[allow(dead_code)]
    enum Mixed {
        A(u64),
        B(u32),
        C(u8),
        D,
    }

    #[allow(dead_code)]
    enum Plain {
        A,
        B,
        C,
    }

    fn enum_model(names: &[&str]) -> (u64, u64) {
        let shape = enum_shape(&payloads(names));
        (shape.size, shape.align)
    }

    #[test]
    fn enums_are_laid_out_as_the_compiler_does() {
        assert_eq!(enum_model(&["none", "u32"]), real::<Option<u32>>());
        assert_eq!(enum_model(&["none", "u8"]), real::<Option<u8>>());
        assert_eq!(enum_model(&["none", "u16"]), real::<Option<u16>>());
        assert_eq!(enum_model(&["none", "u64"]), real::<Option<u64>>());
        assert_eq!(enum_model(&["none", "f64"]), real::<Option<f64>>());
        assert_eq!(enum_model(&["none", "bool"]), real::<Option<bool>>());
        assert_eq!(enum_model(&["none", "&T"]), real::<Option<&u32>>());
        assert_eq!(enum_model(&["none", "Box<T>"]), real::<Option<Box<u32>>>());
        assert_eq!(
            enum_model(&["none", "NonZeroU32"]),
            real::<Option<NonZeroU32>>()
        );
        assert_eq!(
            enum_model(&["none", "NonZeroU64"]),
            real::<Option<NonZeroU64>>()
        );
        assert_eq!(enum_model(&["none", "u32", "u8"]), real::<Msg>());
        assert_eq!(enum_model(&["&T", "none", "none"]), real::<RefAndTwo>());
        assert_eq!(
            enum_model(&["NonZeroU32", "none", "none"]),
            real::<NonZeroAndTwo>()
        );
        assert_eq!(
            enum_model(&["bool", "none", "none", "none"]),
            real::<BoolAndThree>()
        );
        assert_eq!(enum_model(&["u32", "u8"]), real::<TwoPayloads>());
        assert_eq!(enum_model(&["bool", "bool"]), real::<TwoBools>());
        assert_eq!(enum_model(&["Box<T>", "u8"]), real::<BoxAndByte>());
        assert_eq!(enum_model(&["u64", "u32", "u8", "none"]), real::<Mixed>());
        assert_eq!(enum_model(&["none", "none", "none"]), real::<Plain>());
        // The numbers the lesson's text gives.
        assert_eq!(real::<Msg>(), (8, 4));
        assert_eq!(real::<Option<u32>>(), (8, 4));
        assert_eq!(size_of::<Option<&u32>>(), 8);
        assert_eq!(size_of::<Option<Box<u32>>>(), 8);
        assert_eq!(size_of::<Option<NonZeroU32>>(), 4);
        assert_eq!(size_of::<Option<bool>>(), 1);
        assert_eq!(size_of::<Option<u64>>(), 16);
        assert_eq!(size_of::<Option<NonZeroU64>>(), 8);
        assert_eq!(real::<RefAndTwo>(), (16, 8));
        let msg = enum_shape(&payloads(&["none", "u32", "u8"]));
        assert_eq!(msg.at, [None, Some(4), Some(1)]);
        assert_eq!((msg.tag, msg.niche), (1, None));
        let option = enum_shape(&payloads(&["none", "&T"]));
        assert_eq!((option.tag, option.niche), (0, Some(1)));
    }

    #[test]
    fn pointers_are_the_sizes_the_compiler_gives() {
        let value = |key: &str| {
            Pointers::new(&fig("lay-pointers").set("type", key))
                .parts()
                .value() as usize
        };
        assert_eq!(value("ref"), size_of::<&u32>());
        assert_eq!(value("slice"), size_of::<&[u32]>());
        assert_eq!(value("str"), size_of::<&str>());
        assert_eq!(value("box"), size_of::<Box<u32>>());
        assert_eq!(value("vec"), size_of::<Vec<u32>>());
        assert_eq!(value("string"), size_of::<String>());
        assert_eq!(value("dyn"), size_of::<&dyn Shape>());
        assert_eq!(value("nested"), size_of::<Vec<Vec<u32>>>());
        // The question on fat pointers.
        assert_eq!(size_of::<&[u8]>(), 16);
        assert_eq!(size_of::<&[u8; 4]>(), 8);
        assert_eq!(size_of::<&Vec<u8>>(), 8);
        assert_eq!(size_of::<Box<dyn Fn()>>(), 16);
        assert_eq!(size_of::<Box<dyn Shape>>(), 16);
        assert_eq!(size_of::<String>(), 24);
        assert_eq!(HEADER as usize, size_of::<Vec<f32>>());
        // What the figure says of its own values is true of real ones.
        let text = Pointers::new(&fig("lay-pointers").set("type", "string").set("n", 3));
        assert_eq!(text.text(), "één");
        let real = String::from("één");
        assert_eq!(text.parts().len, Some(real.len() as u64));
        assert_eq!(text.parts().heap, real.capacity() as u64);
        assert_eq!((real.len(), real.chars().count()), (5, 3));
        let vector = Pointers::new(&fig("lay-pointers").set("type", "vec").set("n", 3));
        let real = vec![0_u32; 3];
        assert_eq!(
            vector.parts().heap as usize,
            real.capacity() * size_of::<u32>()
        );
        let nested = Pointers::new(&fig("lay-pointers").set("type", "nested").set("n", 3));
        assert_eq!(nested.headers(), 96);
        assert_eq!(nested.parts().allocations, 4);
        assert_eq!(nested.parts().heap, 3 * 24 + 3 * 16);
        assert!(nested.reached("type=nested&allocs=4&value=24"));
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = layout();
        assert_eq!(asked(&lesson, "corder"), size_of::<RowC>() as f64);
        let more = (size_of::<ReadingC>() - size_of::<Reading>()) * 10_000_000;
        assert_eq!(asked(&lesson, "saved"), more as f64 / 1e6);
        assert_eq!(64 / size_of::<Reading>(), 4);
        assert_eq!(64 / size_of::<ReadingC>(), 2);
        let headers = size_of::<Vec<Vec<f32>>>() + 1000 * size_of::<Vec<f32>>();
        assert_eq!(asked(&lesson, "headers"), headers as f64);
        let frame = LOCALS[1].0 + OVERHEAD;
        assert_eq!(frame, 1104);
        assert_eq!(
            asked(&lesson, "depth"),
            frames_that_fit(SPAWNED_STACK, frame) as f64
        );
        assert_eq!(frames_that_fit(SPAWNED_STACK, frame), 1899);
        assert_eq!(frames_that_fit(MAIN_STACK, frame), 7598);
        assert_eq!(5000 * OVERHEAD, 400_000);
        assert_eq!(
            asked(&lesson, "le"),
            f64::from(u32::from_le_bytes([0x10, 0x27, 0x00, 0x00]))
        );
        assert_eq!(u32::from_be_bytes([0x10, 0x27, 0x00, 0x00]), 270_991_360);
        assert_eq!(2 * 4096 + 7 * 256 + 16, 10_000);
    }

    #[test]
    fn the_lesson_keeps_the_rules() {
        let lesson = layout();
        assert_eq!(lesson.id, "rust.layout");
        assert_eq!(lesson.steps.len(), 24);
        assert_eq!(lesson.questions().count(), 10);
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert_eq!(goals, 3);
        let mut texts = 0;
        let mut ids = std::collections::BTreeSet::new();
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                    assert!(!body.contains('—'), "an em dash at step {at}");
                }
                Step::Figure { figure: spec, .. } => {
                    texts = 0;
                    ids.insert(spec.id.clone());
                    assert!(
                        !matches!(lesson.steps.get(at + 1), Some(Step::Text { .. })),
                        "nothing to do after the figure at step {at}"
                    );
                }
                Step::Question(q) => {
                    texts = 0;
                    assert!(!q.explain.contains('—') && !q.prompt.contains('—'));
                    ids.extend(q.figure.iter().map(|spec| spec.id.clone()));
                }
                Step::Do { .. } => texts = 0,
            }
        }
        assert_eq!(ids.len(), 4, "{ids:?}");
        assert!(ids.iter().all(|id| id.starts_with("lay-")));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("it does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
    }

    #[test]
    fn the_struct_is_reordered_to_sixteen_bytes() {
        let lesson = layout();
        let (mut f, goal) = goal(&lesson, "sixteen");
        assert!(f.reached("repr=c&size=24&padding=9"));
        assert!(!f.reached(&goal));
        // b to the top, then d above c and a to the bottom.
        f.act(&hit("field:1"));
        f.act(&press("up"));
        assert!(f.reached("order=b,a,c,d&size=16"));
        assert!(f.reached(&goal));
        f.act(&hit("field:3"));
        f.act(&press("up"));
        f.act(&press("up"));
        f.act(&hit("field:2"));
        f.act(&press("down"));
        assert!(f.reached("order=b,d,c,a&size=16&padding=1&align=8&perline=4"));
        assert!(f.reached(&goal));
        // Switching to rustc's order is not the answer asked for.
        let (mut f, goal) = self::goal(&lesson, "sixteen");
        f.act(&choose("repr", 1));
        assert!(f.reached("repr=rust&size=16"));
        assert!(!f.reached(&goal));
    }

    #[test]
    fn the_struct_figure_draws_its_bytes() {
        let mut f = StructLayout::new(&fig("lay-struct"));
        let drawn = f.draw();
        assert!(drawn.contains("#[repr(C)]"));
        assert!(drawn.contains("struct Row {"));
        assert!(drawn.contains("b: u32,"));
        assert!(drawn.contains("12 bytes · alignment 4 · 5 of padding"));
        assert!(drawn.contains("5 whole values fit one 64-byte cache line"));
        assert_eq!(drawn.matches(">pad<").count(), 2);
        assert_eq!(drawn.matches(r#"data-hit="field:"#).count(), 3);
        assert!(
            f.readout()
                .contains("a: u8 at byte 0, b: u32 at 4 and c: u16 at 8")
        );
        assert!(f.readout().contains("5 bytes of padding"));
        f.act(&choose("repr", 1));
        let drawn = f.draw();
        assert!(drawn.contains("8 bytes · alignment 4 · 1 of padding"));
        assert!(drawn.contains("8 whole values fit"));
        assert!(
            f.readout()
                .contains("b: u32 at byte 0, c: u16 at 4 and a: u8 at 6")
        );
        assert!(f.readout().contains("1 byte of padding"));
        // Moving a field changes nothing when rustc orders them.
        f.act(&hit("field:0"));
        f.act(&press("down"));
        assert!(f.reached("order=b,a,c&size=8"));
        // The first cannot go up, nor the last down.
        f.act(&hit("field:0"));
        assert!(matches!(
            f.controls()[1],
            Control::Button { enabled: false, .. }
        ));
        f.act(&press("up"));
        assert!(f.reached("order=b,a,c"));
        // A struct with no padding says so.
        let tight = StructLayout::new(&fig("lay-struct").set("fields", "u32,u16,u8,u8"));
        assert!(tight.draw().contains("8 bytes · alignment 4 · no padding"));
        assert!(tight.reached("padding=0&order=a,b,c,d"));
        // The height holds any order of the fields.
        let wide = StructLayout::new(&fig("lay-struct").set("fields", "a:u8,b:u64,c:u16,d:u32"));
        assert!(wide.rows() * 8 >= 24);
        // A type that is not known is left out.
        let odd = StructLayout::new(&fig("lay-struct").set("fields", "x:u8,y:nonsense"));
        assert!(odd.reached("size=1&order=x"));
    }

    #[test]
    fn the_option_loses_its_tag() {
        let lesson = layout();
        let (mut f, goal) = goal(&lesson, "niche");
        assert!(f.reached("size=16&tag=1&niche=0"));
        assert!(!f.reached(&goal));
        // A u32 makes it 8 bytes, but with a tag.
        f.act(&choose("payload", 3));
        assert!(f.reached("size=8&tag=1"));
        assert!(!f.reached(&goal));
        for payload in [6, 7] {
            f.act(&choose("payload", payload));
            assert!(f.reached(&goal), "{}", PAYLOADS[payload]);
        }
        // A third variant needs a second spare pattern: the tag is back.
        f.act(&press("add"));
        assert!(f.reached("size=16&tag=1&variants=3"));
        f.act(&press("remove"));
        assert!(f.reached(&goal));
    }

    #[test]
    fn the_enum_figure_draws_tags_and_niches() {
        let mut f = EnumLayout::new(&fig("lay-enum"));
        let drawn = f.draw();
        assert!(drawn.contains("Option&lt;u32&gt;"));
        assert!(drawn.contains("Some(u32)"));
        assert!(drawn.contains(">pad<") && drawn.contains(">unused<"));
        assert!(drawn.contains("8 bytes · alignment 4 · 1 byte of tag"));
        assert!(drawn.contains("byte 0 is the tag"));
        assert!(
            f.readout()
                .contains("a 1-byte tag at byte 0, then Some's payload at byte 4")
        );
        // Some is picked at the start, so the pick changes its payload.
        f.act(&choose("payload", 6));
        let drawn = f.draw();
        assert!(drawn.contains("Option&lt;&amp;T&gt;"));
        assert!(drawn.contains("8 bytes · alignment 8 · no tag"));
        assert!(drawn.contains("no tag: None is 0, a pattern no &amp;T holds"));
        assert!(drawn.contains("holds 0"));
        f.act(&choose("payload", 2));
        assert!(f.reached("size=1&tag=0&niche=1"));
        assert!(f.draw().contains("None is 2, a pattern no bool holds"));
        // A bool has room for more variants without a tag.
        f.act(&press("add"));
        f.act(&press("add"));
        assert!(f.reached("size=1&tag=0&variants=4"));
        assert!(
            f.draw()
                .contains("no tag: None is 2, Other is 3, Extra is 4, patterns no bool holds")
        );
        assert!(
            f.readout()
                .contains("Other is the pattern 3 and Extra is the pattern 4")
        );
        assert!(matches!(
            f.controls()[1],
            Control::Button { enabled: false, .. }
        ));
        // Taking the payload away leaves only a tag.
        f.act(&choose("payload", 0));
        assert!(f.reached("size=1&tag=1&niche=0"));
        assert!(f.draw().contains("only a tag"));
        // Another variant can be given a payload.
        f.act(&hit("variant:0"));
        f.act(&choose("payload", 5));
        assert!(f.reached("size=16&align=8"));
        assert!(f.draw().contains("None(u64)"));
        // Removing the picked variant keeps a variant picked.
        f.act(&hit("variant:3"));
        f.act(&press("remove"));
        f.act(&press("remove"));
        f.act(&press("remove"));
        assert!(f.reached("variants=2"));
        assert!(!f.draw().is_empty());
    }

    #[test]
    fn the_pointers_figure_draws_each_type() {
        let mut f = Pointers::new(&fig("lay-pointers").set("type", "str"));
        let drawn = f.draw();
        assert!(drawn.contains("the value: a &amp;str"));
        assert!(drawn.contains(">ptr<") && drawn.contains(">len<"));
        assert!(!drawn.contains(">cap<"));
        assert!(drawn.contains(">C3<") && drawn.contains(">A9<"));
        assert!(drawn.contains("16 bytes, and it owns no heap"));
        assert!(drawn.contains("len is 5 bytes for 3 characters"));
        f.act(&set("n", 1.0));
        assert!(f.reached("type=str&len=2&value=16&heap=0"));
        f.act(&choose("type", 5));
        f.act(&set("n", 4.0));
        assert!(f.reached("type=string&len=6&value=24&heap=6&allocs=1"));
        assert!(f.draw().contains("24 bytes + 6 on the heap"));
        f.act(&choose("type", 4));
        assert!(f.reached("type=vec&len=4&heap=16"));
        assert!(f.draw().contains(">cap<"));
        f.act(&choose("type", 0));
        assert!(f.reached("type=ref&value=8&heap=0"));
        assert!(f.draw().contains("0x7f4c"), "the fourth element's address");
        f.act(&choose("type", 6));
        let drawn = f.draw();
        assert!(drawn.contains(">vtable<") && drawn.contains("Circle::area"));
        assert!(f.reached("type=dyn&value=16"));
        f.act(&choose("type", 7));
        f.act(&set("n", 6.0));
        let drawn = f.draw();
        assert_eq!(drawn.matches(">ptr len cap<").count(), 6);
        assert!(drawn.contains("168 bytes of headers and 7 allocations for 96 bytes of numbers"));
        assert!(
            f.readout()
                .contains("it owns 240 bytes of heap in 7 allocations")
        );
        f.act(&choose("type", 3));
        assert!(f.reached("type=box&value=8&heap=4&allocs=1"));
        // The slider cannot leave the six elements.
        f.act(&set("n", 99.0));
        assert!(f.reached("n=6"));
        f.act(&set("n", f64::NAN));
        assert!(f.reached("n=1"));
    }

    #[test]
    fn the_recursion_is_made_to_fit() {
        let lesson = layout();
        let (mut f, goal) = goal(&lesson, "fits");
        assert!(f.reached("overflow=1&depth=5000&thread=spawned&local=1024&room=1899"));
        assert!(!f.reached(&goal));
        // The main thread's stack holds it, but that is not what is asked.
        f.act(&choose("thread", 0));
        assert!(f.reached("overflow=0&room=7598"));
        assert!(!f.reached(&goal));
        f.act(&choose("thread", 1));
        // Nor is going less deep.
        f.act(&set("depth", 9.0));
        assert!(f.reached("overflow=0&depth=1000"));
        assert!(!f.reached(&goal));
        f.act(&set("depth", 11.0));
        f.act(&choose("local", 0));
        assert!(f.reached(&goal));
        assert!(f.readout().contains("it fits"));
    }

    #[test]
    fn the_stack_figure_counts_frames() {
        let mut f = Stack::new(&fig("lay-stack"));
        assert!(f.reached("thread=main&local=1024&depth=100&overflow=0"));
        let drawn = f.draw();
        assert!(drawn.contains("stack of 8 MiB"));
        assert!(drawn.contains("guard page"));
        assert!(drawn.contains("a frame: 1\u{202f}024 + 80 = 1\u{202f}104 B"));
        assert!(drawn.contains("room for 7\u{202f}598 such frames"));
        assert!(drawn.contains("it fits"));
        assert!(drawn.contains("call 100 of depth()"));
        assert!(drawn.contains("… 97 frames above these"));
        f.act(&set("depth", 12.0));
        let drawn = f.draw();
        assert!(drawn.contains("overflows at call 7\u{202f}599"));
        assert!(drawn.contains(">overflow<"));
        assert!(f.readout().contains("10\u{202f}000 calls deep"));
        assert!(
            f.readout()
                .contains("the stack overflows at call 7\u{202f}599")
        );
        // Every local against both stacks: the slider's neighbours of the
        // limit fall on the right sides of it.
        for spawned in 0..2 {
            for (local, (size, _)) in LOCALS.iter().enumerate() {
                f.act(&choose("thread", spawned));
                f.act(&choose("local", local));
                let room = f.room();
                assert_eq!(room, f.limit() / (size + OVERHEAD));
                for (stop, depth) in DEPTHS.iter().enumerate() {
                    f.act(&set("depth", stop as f64));
                    assert_eq!(f.overflows(), *depth > room, "{depth} of {room}");
                    assert_ne!(*depth * f.frame(), f.limit(), "an exact fit");
                    assert!(!f.draw().is_empty());
                }
            }
        }
        // One frame says so in the singular.
        f.act(&set("depth", 0.0));
        assert!(f.readout().contains("1 call deep"));
        // A megabyte local leaves a spawned thread one frame.
        assert!(f.reached("thread=spawned&local=1048576&room=1&overflow=0"));
        f.act(&set("depth", 1.0));
        assert!(f.reached("overflow=1"));
        assert!(f.draw().contains("overflows at call 2"));
    }
}
