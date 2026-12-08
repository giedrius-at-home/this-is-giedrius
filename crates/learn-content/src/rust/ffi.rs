//! Calling C from Rust and Rust from C.
//!
//! Its figures: a call's arguments placed in registers and on the stack
//! under two ABIs, a string crossing the boundary with its allocation,
//! and the life of an opaque handle.
//!
//! This crate forbids `unsafe`, so the figures model the boundary in safe
//! Rust. The FFI code in the lesson's text was compiled and run apart
//! from the crate (rustc 1.99, gcc 15, AArch64 Linux).

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![ffi()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "ffi-call" => Box::new(Call::new(spec)),
        "ffi-string" => Box::new(Strings::new(spec)),
        "ffi-handle" => Box::new(Handles::new(spec)),
        _ => return None,
    })
}

fn ffi() -> Lesson {
    Lesson::new("rust", "ffi", "Across the boundary: Rust and C", 18)
        .summary("Call C from Rust and Rust from C or Python: say which register carries each argument, match the types and layouts on both sides, and decide who frees every byte that crosses.")
        .text(
            r#"The libraries under your work have C interfaces: the kernel, BLAS, CUDA, CPython itself. Rust reaches them, and Python reaches Rust, through a **foreign function interface** (FFI): a call from code built by one compiler into code built by another.

No compiler sees both sides. What makes the call work is an agreement called the **ABI** (application binary interface), fixed for each processor and operating system:

- the **calling convention**: which register or stack slot carries each argument and the result;
- the **layout** of every type that crosses: size, alignment, order of fields;
- the **symbol name** the linker matches.

Nothing checks that the two sides agree. The linker matches names and nothing else, as the Reading C lesson showed. A wrong type on one side gives no error message. It gives a wrong register read at run time."#,
        )
        .text(
            r#"Take this C function:

```c
#include <stddef.h>

void scale(double *data, size_t len, double factor) {
    for (size_t i = 0; i < len; i++) {
        data[i] *= factor;
    }
}
```

On your ARM server, `cc -O2 -S scale.c` writes this to `scale.s` (directives left out):

```
scale:
    cbz   x1, .L1
    add   x1, x0, x1, lsl 3
.L3:
    ldr   d31, [x0]
    fmul  d31, d31, d0
    str   d31, [x0], 8
    cmp   x0, x1
    bne   .L3
.L1:
    ret
```

The function never asks where its arguments are. It takes the pointer from `x0`, the length from `x1` and the factor from `d0`, because the ABI says so, and every caller in any language must have put them there.

The two conventions you will meet:

- **AArch64** (your server, and Apple silicon): integers and pointers go in `x0` to `x7`, in order; floating-point values in `d0` to `d7`, the low halves of the vector registers `v0` to `v7`. An integer result comes back in `x0`, a floating-point one in `d0`.
- **x86-64 System V** (Linux and macOS on Intel and AMD): integers and pointers in `rdi`, `rsi`, `rdx`, `rcx`, `r8`, `r9`; floating-point values in `xmm0` to `xmm7`. Results in `rax` or `xmm0`.

The two kinds are counted separately: `factor` is the third argument and still gets the *first* floating-point register. What does not fit in registers goes on the stack. C knows nothing of a Rust slice or a `Vec`, which is why the function takes a pointer and a length.

(Windows on x86-64 has a third convention, with four registers. Rust's `extern "C"` means "whatever C uses on this target", so you rarely write the names yourself.)"#,
        )
        .figure(
            fig("ffi-call"),
            "The call to scale, argument by argument. Switch the ABI and watch the same call use other registers. Press an argument to change its type: Pair is a struct of two uint64_t (16 bytes) passed by value, Big one of three (24 bytes).",
        )
        .word(
            "third",
            "A C function is declared `long f(long a, double b, long c, long d);`. On AArch64, which register carries `d`?",
            &["x2"],
            "`d` is the fourth argument but the third *integer* one: `a` is in `x0`, `c` in `x1` and `d` in `x2`, while `b` travels alone in `d0`. On x86-64 the same counting gives `rdx`: `rdi`, `rsi`, `rdx`, with `b` in `xmm0`. Build the call in the figure to check both.",
        )
        .hint("Integers and floating-point values are counted separately. Count only the integers.")
        .goal(
            "spill",
            "This call has six integer arguments, and on x86-64 they fill the six integer registers. Change the call so that on x86-64 an argument has to travel on the stack, while the same call on AArch64 still fits in registers.",
            fig("ffi-call").set("abi", "x86").set("args", "llllll").set("ret", "long"),
            "spill=x86",
            "A seventh integer does it. x86-64 has six integer registers, so the seventh goes on the stack, where the callee finds it just above its return address; AArch64 has eight. A stack argument costs the caller a store and the callee a load, which is one reason busy C interfaces pass a pointer to a struct in place of ten loose arguments.

A `Pair` after five integers spills on x86-64 too: it needs two registers, only `r9` is left, and a struct is never split between a register and the stack.",
        )
        .hint("How many integer registers does each ABI have?")
        .text(
            r#"A struct crosses the boundary in one of two ways.

**By pointer**: one address in one integer register, and both sides read the fields through it. This is the common case, and it works only if both sides agree where each field is. Rust may reorder the fields of an ordinary struct, as the layout lesson showed, so a struct that C will read is declared `#[repr(C)]`: fields in the order written, each at the next offset that suits its alignment.

```rust
#[repr(C)]
pub struct Hit {
    kind: u8,
    score: f64,
    id: u32,
}
```

```c
struct Hit {
    uint8_t kind;
    double score;
    uint32_t id;
};
```

**By value**: the bytes themselves are passed, and the ABI has rules for that as well. A struct of integers of up to 16 bytes travels in registers: a `Pair` takes two. A larger one does not: AArch64 has the caller make a copy and pass the copy's address, x86-64 copies the whole struct onto the stack. A large *result* is written into a buffer the caller provides. Its address goes in `x8` on AArch64; on x86-64 it takes `rdi`, which pushes the first real argument to `rsi`. Go back to the figure, make the function return a `Big` on x86-64 and watch every integer argument move over by one.

You never work this out by hand when writing code. You declare the types truthfully and the compiler follows the ABI. It is here so that the registers in a debugger, or a crash from a wrong declaration, make sense."#,
        )
        .number(
            "hit",
            "How many bytes is `struct Hit` above, in C and in Rust with `#[repr(C)]`? On both of your machines a `double` is 8 bytes and is aligned to 8.",
            24.0,
            "bytes",
            "`kind` is at offset 0. `score` needs a multiple of 8, so 7 bytes of padding follow `kind` and `score` sits at 8. `id` is at 16 and ends at 20. The size must be a multiple of the largest alignment, 8, so 4 more bytes of padding make 24.

Without `repr(C)` Rust is free to reorder the fields, and today's rustc makes the same struct 16 bytes. That is exactly why a struct shared with C carries the attribute: C would look for `id` at offset 16 and find something else.",
        )
        .hint("Lay the fields out in the order written, each at the next multiple of its alignment, then round the total up to a multiple of 8.")
        .text(
            r#"To call C, Rust needs the function's signature. You write it in an `extern` block:

```rust
#[link(name = "scale", kind = "static")]
unsafe extern "C" {
    fn scale(data: *mut f64, len: usize, factor: f64);
}

/// Multiplies every element by `factor`.
pub fn scale_in_place(values: &mut [f64], factor: f64) {
    // SAFETY: the pointer and the length describe one live slice that
    // nothing else can touch, and scale keeps neither after it returns.
    unsafe { scale(values.as_mut_ptr(), values.len(), factor) }
}

fn main() {
    let mut v = vec![1.0, 2.0, 3.0];
    scale_in_place(&mut v, 10.0);
    println!("{v:?}");
}
```

```bash
cc -O2 -c scale.c
ar rcs libscale.a scale.o
rustc --edition 2024 -L . main.rs
./main
```

It prints `[10.0, 20.0, 30.0]`. Reading from the top:

- `"C"` chooses the calling convention. `#[link]` tells the linker to add `libscale.a`, which `-L .` lets it find.
- The block is `unsafe extern`, and edition 2024 insists on the word, because it is a promise the compiler cannot check: you copied the signature from the header by hand. Declare `len: u32` by mistake and it still compiles and links.
- Calling the function is `unsafe` for the reason the Unsafe Rust lesson gave: C will follow that pointer for `len` elements, whatever you pass. The small safe function around it is where the promise is kept, once, so that the rest of the program cannot break it.

The types must match in size and meaning. `std::ffi` names C's: `c_int` (32 bits on your machines), `c_long` (64 on Linux and macOS, 32 on Windows), `c_char`, `c_void`. `size_t` is `usize`, `double` is `f64`, `uint32_t` is `u32`, and a C pointer is `*const T` or `*mut T`.

> `c_char` is `i8` on x86-64 and on your Mac, and `u8` on your ARM Linux server, because C leaves the sign of `char` to the platform. Write `c_char` and the code compiles on both; write `i8` and it compiles on one."#,
        )
        .text(
            r#"The other direction: Rust that C, or Python, can call.

```rust
use std::slice;

/// The mean of the `len` doubles at `data`, or NaN when there are none.
///
/// # Safety
///
/// `data` must point to `len` readable `f64` values.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mean(data: *const f64, len: usize) -> f64 {
    if data.is_null() || len == 0 {
        return f64::NAN;
    }
    // SAFETY: the caller promises `len` readable values at `data`.
    let values = unsafe { slice::from_raw_parts(data, len) };
    values.iter().sum::<f64>() / len as f64
}
```

Two things make it callable. `extern "C"` gives it C's calling convention. `#[unsafe(no_mangle)]` keeps its name: Rust normally **mangles** a symbol, packing the crate and the path into it so that two functions called `mean` can live in one program. In the program before, `nm main` lists the Rust function as something like `_RNvCsg11J4KvFuHP_4main14scale_in_place` and the C one as plain `scale`. A name that C must find has to stay as written, and the attribute is `unsafe` because you now answer for that name being the only one in the whole program.

The crate type decides what comes out:

```bash
rustc --edition 2024 -O --crate-type cdylib mean.rs
rustc --edition 2024 -O --crate-type staticlib mean.rs
```

The first writes `libmean.so`, a shared library (`libmean.dylib` on macOS). The second writes `libmean.a`, an archive that carries Rust's standard library with it: about 24 MB here, of which the linker keeps only what is used. In Cargo it is `crate-type = ["cdylib"]` under `[lib]`. C needs a declaration, which you write or let `cbindgen` generate:

```c
double mean(const double *data, size_t len);
```

```bash
cc main.c libmean.a -o main
```

Python needs only the shared library:

```python
import ctypes

lib = ctypes.CDLL("./libmean.so")
lib.mean.argtypes = [ctypes.POINTER(ctypes.c_double), ctypes.c_size_t]
lib.mean.restype = ctypes.c_double

xs = (ctypes.c_double * 3)(1.0, 2.0, 6.0)
print(lib.mean(xs, 3))
```

This prints `3.0`. `ctypes` does at run time what the `extern` block did at compile time, with the same lack of checking: leave out `restype` and Python takes the result from the integer register."#,
        )
        .choice(
            "mangle",
            "You remove `#[unsafe(no_mangle)]` from `mean`, rebuild `libmean.a`, and run `cc main.c libmean.a -o main` again. What happens?",
            &[
                "It links and runs: `pub extern \"C\"` is enough to export the function.",
                "The linker stops with an undefined reference to `mean`.",
                "rustc refuses to build a `staticlib` that exports no unmangled function.",
                "It links, but the call crashes because the calling convention changed.",
            ],
            1,
            r#"`extern "C"` fixes how the function is called, not what it is called. Without `no_mangle` its symbol would be a mangled name that `main.c` never asks for, and since nothing exported refers to it, rustc leaves the function out of the archive altogether. The linker, which matches names only, reports the error you met in the Reading C lesson:

```
main.c:(.text+0x44): undefined reference to `mean'
collect2: error: ld returned 1 exit status
```

The calling convention did not change, so the last option is wrong for the same reason: had the name matched, the call would have worked."#,
        )
        .text(
            r#"Strings are where the two languages differ most.

- A Rust `String` is a pointer, a length and a capacity. The bytes are UTF-8, there is **no NUL** at the end, and a NUL may sit in the middle like any other byte.
- A C string is one pointer. Its length is wherever the first NUL byte is, as the Reading C lesson showed.

So a `&str` cannot go to C as it is: C would read past its end, looking for a NUL. `CString` is the owned bridge. `CString::new(text)` allocates the length plus one byte, copies the text and writes the NUL. It returns a `Result`, because text with a NUL inside has no C form: C would stop reading there.

```rust
use std::ffi::{CString, c_char};

unsafe extern "C" {
    fn strlen(s: *const c_char) -> usize;
}

fn main() {
    let name = String::from("café");
    let c = CString::new(name.as_str()).expect("no NUL inside");
    // SAFETY: c is a live, NUL-terminated string for the whole call.
    let n = unsafe { strlen(c.as_ptr()) };
    println!("{} bytes, strlen {}", name.len(), n);
    println!("{:?}", CString::new("a\0b"));
}
```

```
5 bytes, strlen 5
Err(NulError(1, [97, 0, 98]))
```

The é is two bytes in UTF-8, so the text is 5 bytes and the C string's allocation is 6. The second line is the refusal: a NUL at position 1.

Then the question that decides everything: **who frees it?**

- `c.as_ptr()` *lends*. C may use the pointer while `c` lives, and `c` frees the bytes when it is dropped.
- `c.into_raw()` *gives*. `c` is consumed without freeing, and the bytes live until the pointer comes back to `CString::from_raw`, whose drop frees them.

The rule for every allocation that crosses: **the side that allocated it frees it, with the same allocator.** Rust's allocator and C's `malloc` keep separate books. Handing one's block to the other's `free` is undefined behaviour. It often appears to work, because Rust's default allocator calls `malloc` underneath, until the day a program installs another global allocator.

Coming the other way, `CStr::from_ptr(p)` borrows a C string where it lies (walking to the NUL to find its length), `.to_str()` checks that it is UTF-8, and `.to_owned()` copies it into a `String` of your own.

The classic bug is one line. The `CString` is a temporary, dropped at the end of the statement, so `p` dangles before C ever sees it, and rustc says so:

```rust
let p = CString::new(name).unwrap().as_ptr();
```

```
warning: this creates a dangling pointer because temporary `CString` is dropped at end of statement
```"#,
        )
        .figure(
            fig("ffi-string").set("text", "cafe"),
            "A string going from Rust to C. Press the calls in a sensible order: make it, lend or give it, let C read it, free it, then end the program and read the verdict. Then do it wrong on purpose: lend it, drop(c), and let C read.",
        )
        .number(
            "euro",
            "How many bytes does `CString::new(\"€ 9,95\")` allocate? The euro sign is U+20AC, three bytes in UTF-8; the other characters are ASCII.",
            9.0,
            "bytes",
            "Three bytes for €, then a space, `9`, a comma, `9` and `5`: 8 bytes of UTF-8, and one more for the NUL makes 9. Python's `len(\"€ 9,95\")` says 6 because it counts characters; `len(\"€ 9,95\".encode())` says 8. Sizes at the boundary are always bytes, and a C string always costs one more than `strlen` reports. Pick this text in the figure to see the nine cells.",
        )
        .hint("Count bytes, not characters, and remember what ends a C string.")
        .goal(
            "roundtrip",
            "Give this string to C for keeps with `into_raw`, let C read it, and reach the end of the program with every allocation freed by its own allocator.",
            fig("ffi-string").set("text", "cafe"),
            "origin=rust&gave=1&read=1&verdict=clean",
            "`into_raw` hands over the 6 bytes without freeing them, C reads them, and `CString::from_raw` takes the pointer back so that Rust's allocator frees what Rust's allocator made. Two allocations, the `String` and the C string, and two frees. C's `free(p)` at that point is the mismatched allocator, and doing nothing leaks 6 bytes.

A library that gives strings away like this must also export the function that takes them back, such as `void name_free(char *)`: its caller has no other correct way to free them.",
        )
        .hint("After C has read it, the pointer has to come back to the side that allocated it.")
        .goal(
            "theirs",
            "Now C makes the string and Rust gets its address. End the program with an owned Rust `String` holding the text, and with no leak and no undefined behaviour.",
            fig("ffi-string").set("text", "cafe").set("origin", "c"),
            "origin=c&copied=1&verdict=clean",
            "The copy is what makes the text yours. `CStr::from_ptr(p)` only borrows C's bytes; `.to_str()?.to_owned()` allocates 5 bytes on Rust's heap, without the NUL. C's block still belongs to C's allocator, so it goes back through `free`, or through the library's own function for it, after the copy and never before.

`CString::from_raw(p)` looks tidy and is wrong: it is only for a pointer that came from `into_raw`.",
        )
        .hint("Copy first. Then free C's block with C's allocator.")
        .text(
            r#"The same rule covers whole objects. Rust keeps a value alive across the boundary by moving it to the heap and giving away the pointer:

- `Box::into_raw(Box::new(value))` returns a raw pointer and runs no destructor. As far as the compiler knows, the value is now nobody's.
- `Box::from_raw(ptr)` takes it back. Dropping that `Box` runs the destructor and frees the memory.

Around the pair grows the **opaque handle** pattern that nearly every C interface uses (`FILE *`, from `fopen` to `fclose`, is one): a function that creates and returns a pointer, functions that take the pointer, and one that destroys. The caller never sees the fields.

```rust
pub struct Tally {
    count: u64,
    sum: f64,
}

#[unsafe(no_mangle)]
pub extern "C" fn tally_new() -> *mut Tally {
    Box::into_raw(Box::new(Tally { count: 0, sum: 0.0 }))
}

/// # Safety
///
/// `t` came from `tally_new` and has not been passed to `tally_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tally_add(t: *mut Tally, x: f64) {
    // SAFETY: by the contract, t points to a live Tally nobody else uses.
    let t = unsafe { &mut *t };
    t.count += 1;
    t.sum += x;
}

/// # Safety
///
/// `t` is null, or came from `tally_new` and is freed here for the only time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tally_free(t: *mut Tally) {
    if !t.is_null() {
        // SAFETY: t came from Box::into_raw, so a Box may take it back.
        drop(unsafe { Box::from_raw(t) });
    }
}
```

```c
typedef struct Tally Tally; /* opaque: C never sees the fields */

Tally *tally_new(void);
void tally_add(Tally *t, double x);
void tally_free(Tally *t);
```

Look at what the contract leaves to the caller: use only what `tally_new` returned, never after `tally_free`, and free exactly once. These are the bugs that ownership ruled out in Rust. On the C side of the boundary nothing rules them out."#,
        )
        .figure(
            fig("ffi-handle"),
            "Two pointers, a and b, and a small heap. First do it right: create, add, free, end the program. Then press in the wrong order and read what each mistake is called. The heap hands out the block freed last, as glibc does.",
        )
        .goal(
            "stale",
            "Make a call through `a` change the object that belongs to `b`.",
            fig("ffi-handle"),
            "fault=stale",
            "Create through `a`, free it, create through `b`, then `tally_add(a, 1)`. After the free, `a` still holds the address. The allocator hands the same block to the next `tally_new`, so `a` and `b` point at one object and the write through `a` lands in `b`'s tally. Nothing crashes, which is what makes a use after free worse than a crash.

A real program on your server does the same: free a block, ask for one of the same size, and `malloc` returns the same address. A second `tally_free(a)` is caught only when glibc happens to notice: `free(): double free detected in tcache 2`, then SIGABRT.",
        )
        .hint("A freed block is handed out again by the next tally_new. Which pointer still remembers its address?")
        .text(
            r#"When the C library is the foreign side, you give those rules back to the compiler by wrapping the handle in a type that owns it.

```rust
use std::ptr::NonNull;

/// The C library's type: its fields are not ours to know.
#[repr(C)]
pub struct RawTally {
    _private: [u8; 0],
}

unsafe extern "C" {
    fn tally_new() -> *mut RawTally;
    fn tally_add(t: *mut RawTally, x: f64);
    fn tally_free(t: *mut RawTally);
}

/// A tally that frees itself.
pub struct Tally {
    raw: NonNull<RawTally>,
}

impl Tally {
    pub fn new() -> Option<Self> {
        // SAFETY: tally_new has no preconditions.
        let raw = unsafe { tally_new() };
        NonNull::new(raw).map(|raw| Self { raw })
    }

    pub fn add(&mut self, x: f64) {
        // SAFETY: raw is live until drop, and &mut self means no other user.
        unsafe { tally_add(self.raw.as_ptr(), x) }
    }
}

impl Drop for Tally {
    fn drop(&mut self) {
        // SAFETY: raw came from tally_new and is freed here, once.
        unsafe { tally_free(self.raw.as_ptr()) }
    }
}
```

Each rule of the C contract has become a rule of the type. The pointer is private, so only `new` can make one. `Drop` frees it exactly once, when the owner goes away. After `drop(t)` the value has moved, and `t.add(1.0)` is refused: `error[E0382]: borrow of moved value`. `&mut self` on `add` keeps two callers from changing it at once. And because the struct holds a raw pointer, it is neither `Send` nor `Sync` until you say so, which the next lesson explains.

Crates split this work by convention. One named `something-sys` holds only the raw `extern` declarations, usually generated from the C header by **bindgen**. A second crate holds the safe wrapper. The `-sys` crate's **`build.rs`**, a program Cargo runs before it compiles the crate, finds or builds the C library, often with the **`cc`** crate, and prints the `cargo::rustc-link-lib` lines that do what `#[link]` did above."#,
        )
        .multi(
            "wrapper",
            "Switch the figure to the safe wrapper and try the wrong orders again. Which of these does the wrapper make impossible in safe Rust? Tick every one.",
            &[
                "Using a tally after it was freed.",
                "Freeing a tally twice.",
                "Forgetting to call `tally_free` at the end of a function.",
                "A wrong argument type in the `extern` block.",
                "Leaking a tally on purpose with `std::mem::forget(t)`.",
            ],
            &[0, 1, 2],
            "Use after free and double free both need a second use of a value that has moved, and the compiler refuses it (E0382). Forgetting cannot happen because there is nothing to remember: `Drop` runs when the owner goes out of scope, on every path, an early return with `?` and an unwinding panic included.

The wrapper cannot check the `extern` declarations it stands on. A wrong type there is still undefined behaviour, now hidden under a safe-looking method, which is why those few lines deserve the most careful review in the crate. And `mem::forget` is safe Rust: a leak breaks no rule of memory safety, so the language allows it.",
        )
        .with(fig("ffi-handle").set("safe", 1))
        .text(
            r#"Three more things cross the boundary.

**Callbacks.** C cannot call a closure, which is a struct of captured values with a method. It can call a plain function pointer, and C interfaces pair one with a `void *` of **user data** that is passed back untouched, as the Reading C lesson showed. From Rust the function is an `extern "C" fn`, and the user data is a pointer to whatever state you need:

```rust
use std::ffi::c_void;

#[link(name = "each", kind = "static")]
unsafe extern "C" {
    fn for_each(
        xs: *const f64,
        n: usize,
        f: extern "C" fn(x: f64, user: *mut c_void),
        user: *mut c_void,
    );
}

extern "C" fn add_to(x: f64, user: *mut c_void) {
    // SAFETY: user is the &mut f64 handed to for_each below.
    let total = unsafe { &mut *user.cast::<f64>() };
    *total += x;
}

fn main() {
    let xs = [1.5, 2.5, 4.0];
    let mut total = 0.0_f64;
    // SAFETY: xs is live for the call, add_to expects a *mut f64 as its
    // user pointer, and for_each keeps nothing.
    unsafe { for_each(xs.as_ptr(), xs.len(), add_to, (&raw mut total).cast()) };
    println!("{total}");
}
```

**Errors.** `Result` has no C layout, and C has no exceptions. An exported function reports failure the C way: an integer status as its return value, 0 for success, and the real result written through a pointer the caller passed in.

**Panics.** Unwinding, from the Errors, panics and unwinding lesson, walks Rust frames. C frames are not built for it, so a panic must not travel into them, and Rust enforces that bluntly: a panic that reaches the edge of an `extern "C" fn` aborts the process. Put a `panic!` inside `add_to` and the program prints the panic's message, then a second panic from inside the standard library with a backtrace, and a last line:

```
panic in a function that cannot unwind
...
thread caused non-unwinding panic. aborting.
```

It dies of SIGABRT, exit status 134. A library that must survive wraps the body of each exported function in `std::panic::catch_unwind` and turns a caught panic into one more error code."#,
        )
        .text(
            r#"Whether foreign code is linked **statically** (copied into your binary: one file to ship, a rebuild to update) or **dynamically** (found at run time, with `ldd`, `LD_LIBRARY_PATH` and the *cannot open shared object file* error of the Reading C lesson) is the same choice as in C, made in `#[link]` or in `build.rs`.

All of this sits under the Python you already use. A Python extension module is a shared library with one exported C function, which CPython calls on `import`. **PyO3** is a Rust crate that writes that C interface for you from annotated Rust functions, and **maturin** builds the `cdylib` and packs it into a wheel. Polars, Hugging Face's `tokenizers`, `pydantic-core` and `safetensors` are Rust shipped this way.

Two things make them fast beyond the language itself. A long Rust call can release the GIL, since it touches no Python object while it runs, so other Python threads carry on and the Rust code may use every core. And a NumPy array crosses without a copy. An array is one block of bytes with a little metadata, and what Rust receives is the pointer, the shape and the **strides**: how many bytes to step to reach the next element along each axis. For a `float64` array of shape (1000, 3) in the usual row order the strides are (24, 8). It is `scale(ptr, len, factor)` from the start of this lesson again, with the buffer owned by Python and lent for the length of the call."#,
        )
        .number(
            "stride",
            "A Rust function receives the base pointer of that array: `float64`, shape (1000, 3), strides (24, 8). At which byte offset from the pointer does element `[2, 1]` start?",
            56.0,
            "bytes",
            "2 × 24 + 1 × 8 = 56. Row 2 starts 48 bytes in, because each row is three 8-byte values, and column 1 is one value further.

Strides are what let a slice such as `a[:, ::2]` or a transpose be a view: the same bytes with other strides, and still no copy. They are also why the Rust side must use the strides it is given and not assume the values are packed: for `a.T` they are (8, 24).",
        )
        .hint("Multiply each index by the stride of its axis, and add.")
        .text(
            "**What you can do now**

- Say where each argument of a C call travels on AArch64 and on x86-64, and what happens when the registers run out.
- Declare a C function in Rust, export a Rust function to C and to Python, and name the matching type on each side.
- Size a `repr(C)` struct from its C declaration.
- Move a string across with `CString` and `CStr`, count its bytes, and say who frees them and with which allocator.
- Wrap an opaque handle in a type whose `Drop` destroys it, and say which bugs that removes and which it cannot.
- Keep panics, `Result` and closures on the Rust side of an exported function.

Next: threads, locks and channels.",
        )
}

/// The items of a list as people say them: "a, b and c".
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// `text` cut into lines of at most `width` characters, at spaces.
fn wrapped(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

/// Undefined behaviour in one line of a drawing: the first fault by its
/// short name, and how many more there were.
fn undefined(shorts: &[&str]) -> String {
    match shorts {
        [] => String::new(),
        [one] => format!("Undefined behaviour: {one}"),
        [first, more @ ..] => format!("Undefined behaviour: {first}, +{} more", more.len()),
    }
}

/// How many characters of small text fit across a drawing.
const LINE: usize = 64;

/// Draws `text` as small lines from `y` down, at most `most` of them.
fn say(svg: &mut Svg, text: &str, y: f64, most: usize) {
    for (i, line) in wrapped(text, LINE).iter().take(most).enumerate() {
        svg.text((4.0, y + i as f64 * 14.0), "lf-small", line);
    }
}

// A call's arguments, placed by the ABI.

/// A calling convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Abi {
    /// AArch64 (AAPCS64), as on Linux.
    Arm,
    /// x86-64 System V.
    X86,
}

impl Abi {
    const ALL: [Self; 2] = [Self::Arm, Self::X86];

    fn key(self) -> &'static str {
        match self {
            Self::Arm => "arm",
            Self::X86 => "x86",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Arm => "AArch64",
            Self::X86 => "x86-64 System V",
        }
    }

    /// The registers that carry integers and pointers, in order.
    fn int_regs(self) -> &'static [&'static str] {
        match self {
            Self::Arm => &["x0", "x1", "x2", "x3", "x4", "x5", "x6", "x7"],
            Self::X86 => &["rdi", "rsi", "rdx", "rcx", "r8", "r9"],
        }
    }

    /// The registers that carry floating-point values, in order.
    fn float_regs(self) -> &'static [&'static str] {
        match self {
            Self::Arm => &["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7"],
            Self::X86 => &[
                "xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7",
            ],
        }
    }

    /// Where an integer result comes back, and a floating-point one.
    fn result_regs(self) -> (&'static str, &'static str) {
        match self {
            Self::Arm => ("x0", "d0"),
            Self::X86 => ("rax", "xmm0"),
        }
    }
}

/// The type of an argument, as C names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Long,
    Double,
    Pointer,
    /// A struct of two `uint64_t`, by value: 16 bytes.
    Pair,
    /// A struct of three `uint64_t`, by value: 24 bytes.
    Big,
}

impl Kind {
    const ALL: [Self; 5] = [
        Self::Long,
        Self::Double,
        Self::Pointer,
        Self::Pair,
        Self::Big,
    ];

    fn letter(self) -> char {
        match self {
            Self::Long => 'l',
            Self::Double => 'd',
            Self::Pointer => 'p',
            Self::Pair => 's',
            Self::Big => 'b',
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Long => "long",
            Self::Double => "double",
            Self::Pointer => "double *",
            Self::Pair => "Pair",
            Self::Big => "Big",
        }
    }

    fn bytes(self) -> usize {
        match self {
            Self::Long | Self::Double | Self::Pointer => 8,
            Self::Pair => 16,
            Self::Big => 24,
        }
    }

    /// The kind a press changes this one to.
    fn next(self) -> Self {
        let at = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// What a function returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ret {
    Nothing,
    Long,
    Double,
    /// A 24-byte struct: too large for registers.
    Big,
}

impl Ret {
    const ALL: [Self; 4] = [Self::Nothing, Self::Long, Self::Double, Self::Big];

    fn key(self) -> &'static str {
        match self {
            Self::Nothing => "none",
            Self::Long => "long",
            Self::Double => "double",
            Self::Big => "big",
        }
    }
}

/// Where one argument travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// `count` integer registers, from the one numbered `first`.
    Int { first: usize, count: usize },
    /// A floating-point register.
    Float(usize),
    /// The value itself on the stack, `offset` bytes above the stack
    /// pointer at the moment of the call.
    Stack { offset: usize, bytes: usize },
    /// The address of a copy the caller made, in an integer register.
    CopyInt(usize),
    /// That address on the stack.
    CopyStack { offset: usize },
}

impl Place {
    fn on_stack(self) -> bool {
        matches!(self, Self::Stack { .. } | Self::CopyStack { .. })
    }

    /// A few characters for the argument's own row.
    fn short(self, abi: Abi) -> String {
        let ints = abi.int_regs();
        match self {
            Self::Int { first, count } => ints[first..first + count].join(" "),
            Self::Float(reg) => abi.float_regs()[reg].to_owned(),
            Self::Stack { offset, .. } => format!("stack+{offset}"),
            Self::CopyInt(reg) => format!("&copy: {}", ints[reg]),
            Self::CopyStack { offset } => format!("&copy: stack+{offset}"),
        }
    }

    /// The same in words, after "argument n".
    fn said(self, abi: Abi) -> String {
        let ints = abi.int_regs();
        match self {
            Self::Int { first, count: 1 } => format!("in {}", ints[first]),
            Self::Int { first, count } => {
                format!("in {}", ints[first..first + count].join(" and "))
            }
            Self::Float(reg) => format!("in {}", abi.float_regs()[reg]),
            Self::Stack { offset, bytes } => {
                format!("on the stack ({bytes} bytes at +{offset})")
            }
            Self::CopyInt(reg) => format!("as the address of a copy, in {}", ints[reg]),
            Self::CopyStack { offset } => {
                format!("as the address of a copy, on the stack at +{offset}")
            }
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Int { .. } => "lf-c1",
            Self::Float(_) => "lf-c2",
            Self::CopyInt(_) => "lf-c3",
            Self::Stack { .. } | Self::CopyStack { .. } => "lf-c4",
        }
    }
}

/// How a whole call travels.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Passing {
    /// One place for each argument, in order.
    places: Vec<Place>,
    /// The address of the caller's buffer for a large result takes the
    /// first integer register (x86-64 only; AArch64 uses `x8`).
    hidden: bool,
    /// Bytes of arguments on the stack.
    stack: usize,
}

/// Places the arguments of a call as the ABI's rules do.
///
/// Integers and pointers take the next integer register, doubles the next
/// of eight floating-point registers, and the stack takes what is left.
/// A 16-byte struct of integers needs two integer registers together or
/// goes whole on the stack; on AArch64 that also closes the integer
/// registers to later arguments, on x86-64 it does not. A 24-byte struct
/// is passed on AArch64 as the address of a copy and on x86-64 on the
/// stack. A 24-byte result on x86-64 takes the first integer register for
/// its address. (Each rule was checked against compiled code; see the
/// tests.)
fn assign(abi: Abi, ret: Ret, args: &[Kind]) -> Passing {
    let ints = abi.int_regs().len();
    let floats = abi.float_regs().len();
    let hidden = abi == Abi::X86 && ret == Ret::Big;
    let (mut int, mut float, mut stack) = (usize::from(hidden), 0, 0);
    let mut push = |bytes: usize| {
        let offset = stack;
        stack += bytes;
        offset
    };
    let places = args
        .iter()
        .map(|kind| match kind {
            Kind::Long | Kind::Pointer if int < ints => {
                int += 1;
                Place::Int {
                    first: int - 1,
                    count: 1,
                }
            }
            Kind::Double if float < floats => {
                float += 1;
                Place::Float(float - 1)
            }
            Kind::Pair if int + 2 <= ints => {
                int += 2;
                Place::Int {
                    first: int - 2,
                    count: 2,
                }
            }
            Kind::Pair => {
                if abi == Abi::Arm {
                    int = ints;
                }
                Place::Stack {
                    offset: push(16),
                    bytes: 16,
                }
            }
            Kind::Big if abi == Abi::Arm => {
                if int < ints {
                    int += 1;
                    Place::CopyInt(int - 1)
                } else {
                    Place::CopyStack { offset: push(8) }
                }
            }
            Kind::Long | Kind::Pointer | Kind::Double | Kind::Big => Place::Stack {
                offset: push(kind.bytes()),
                bytes: kind.bytes(),
            },
        })
        .collect();
    Passing {
        places,
        hidden,
        stack,
    }
}

/// A C call: its arguments' types, what it returns, and the ABI.
#[derive(Clone, Debug)]
pub struct Call {
    abi: Abi,
    args: Vec<Kind>,
    ret: Ret,
}

impl Call {
    const MOST: usize = 9;

    /// `abi` is `arm` or `x86`; `args` a letter for each argument (`l`
    /// long, `d` double, `p` pointer, `s` a 16-byte struct, `b` a 24-byte
    /// one); `ret` is `none`, `long`, `double` or `big`.
    pub fn new(spec: &FigureSpec) -> Self {
        let abi = Abi::ALL
            .into_iter()
            .find(|a| a.key() == spec.text("abi", "arm"))
            .unwrap_or(Abi::Arm);
        let args = spec
            .text("args", "pld")
            .chars()
            .filter_map(|c| Kind::ALL.into_iter().find(|k| k.letter() == c))
            .take(Self::MOST)
            .collect();
        let ret = Ret::ALL
            .into_iter()
            .find(|r| r.key() == spec.text("ret", "none"))
            .unwrap_or(Ret::Nothing);
        Self { abi, args, ret }
    }

    fn passing(&self) -> Passing {
        assign(self.abi, self.ret, &self.args)
    }

    /// How many arguments travel on the stack under `abi`.
    fn stacked(&self, abi: Abi) -> usize {
        assign(abi, self.ret, &self.args)
            .places
            .iter()
            .filter(|p| p.on_stack())
            .count()
    }

    /// The prototype, as C writes it.
    fn prototype(&self) -> String {
        let ret = match self.ret {
            Ret::Nothing => "void",
            Ret::Long => "long",
            Ret::Double => "double",
            Ret::Big => "Big",
        };
        let args: Vec<&str> = self.args.iter().map(|k| k.name()).collect();
        if args.is_empty() {
            format!("{ret} f(void)")
        } else {
            format!("{ret} f({})", args.join(", "))
        }
    }

    /// What the function returns and where, in two lines.
    fn returns(&self) -> (String, String) {
        let (int, float) = self.abi.result_regs();
        match (self.ret, self.abi) {
            (Ret::Nothing, _) => ("returns nothing".to_owned(), String::new()),
            (Ret::Long, _) => (format!("returns a long in {int}"), String::new()),
            (Ret::Double, _) => (format!("returns a double in {float}"), String::new()),
            (Ret::Big, Abi::Arm) => (
                "returns a Big (24 bytes): too large for registers".to_owned(),
                "the caller passes the address of a buffer for it in x8".to_owned(),
            ),
            (Ret::Big, Abi::X86) => (
                "returns a Big (24 bytes): too large for registers".to_owned(),
                "the caller passes a buffer's address in rdi, before argument 1".to_owned(),
            ),
        }
    }
}

impl Figure for Call {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        const ROW: f64 = 25.0;
        let mut svg = Svg::new();
        let passing = self.passing();
        let (ints, floats) = (self.abi.int_regs(), self.abi.float_regs());
        // Who sits in each register and stack slot.
        let mut in_int: Vec<Option<(String, &str)>> = vec![None; ints.len()];
        let mut in_float: Vec<Option<String>> = vec![None; floats.len()];
        let mut on_stack: Vec<(usize, String)> = Vec::new();
        if passing.hidden {
            in_int[0] = Some(("&result".to_owned(), "lf-c5"));
        }
        for (i, place) in passing.places.iter().enumerate() {
            let n = i + 1;
            match *place {
                Place::Int { first, count } => {
                    for slot in &mut in_int[first..first + count] {
                        *slot = Some((format!("arg {n}"), "lf-c1"));
                    }
                }
                Place::Float(reg) => in_float[reg] = Some(format!("arg {n}")),
                Place::Stack { offset, .. } => on_stack.push((offset, format!("arg {n}"))),
                Place::CopyInt(reg) => in_int[reg] = Some((format!("&arg {n}"), "lf-c3")),
                Place::CopyStack { offset } => on_stack.push((offset, format!("&arg {n}"))),
            }
        }
        svg.text((4.0, 13.0), "lf-small lf-muted", "arguments: press one");
        svg.text((152.0, 13.0), "lf-small lf-muted", "integer regs");
        svg.text((236.0, 13.0), "lf-small lf-muted", "float regs");
        let stack = if passing.stack == 0 {
            "stack: empty".to_owned()
        } else {
            format!("stack: {} B", passing.stack)
        };
        svg.text((320.0, 13.0), "lf-small lf-muted", &stack);
        if self.args.is_empty() {
            svg.text((74.0, 35.0), "lf-mid lf-small lf-muted", "no arguments");
        }
        for (i, (kind, place)) in self.args.iter().zip(&passing.places).enumerate() {
            let y = 20.0 + i as f64 * ROW;
            let label = format!(
                "Argument {}, a {}, {}. Press to change its type.",
                i + 1,
                kind.name(),
                place.said(self.abi)
            );
            svg.hit(&format!("arg:{i}"), &label, |s| {
                s.rect((4.0, y, 140.0, 21.0), 4.0, place.class());
                s.text(
                    (9.0, y + 15.0),
                    "lf-small lf-mono",
                    &format!("{} {}", i + 1, kind.name()),
                );
                s.text(
                    (140.0, y + 15.0),
                    "lf-end lf-small lf-bold",
                    &place.short(self.abi),
                );
            });
        }
        for (i, name) in ints.iter().enumerate() {
            let y = 20.0 + i as f64 * ROW;
            match &in_int[i] {
                Some((who, class)) => {
                    svg.rect((152.0, y, 76.0, 21.0), 4.0, class);
                    svg.text((157.0, y + 15.0), "lf-small lf-mono lf-bold", name);
                    svg.text((224.0, y + 15.0), "lf-end lf-small", who);
                }
                None => {
                    svg.rect((152.0, y, 76.0, 21.0), 4.0, "lf-box");
                    svg.text((157.0, y + 15.0), "lf-small lf-mono lf-muted", name);
                }
            }
        }
        for (i, name) in floats.iter().enumerate() {
            let y = 20.0 + i as f64 * ROW;
            match &in_float[i] {
                Some(who) => {
                    svg.rect((236.0, y, 76.0, 21.0), 4.0, "lf-c2");
                    svg.text((241.0, y + 15.0), "lf-small lf-mono lf-bold", name);
                    svg.text((308.0, y + 15.0), "lf-end lf-small", who);
                }
                None => {
                    svg.rect((236.0, y, 76.0, 21.0), 4.0, "lf-box");
                    svg.text((241.0, y + 15.0), "lf-small lf-mono lf-muted", name);
                }
            }
        }
        for (i, (offset, who)) in on_stack.iter().enumerate() {
            let y = 20.0 + i as f64 * ROW;
            svg.rect((320.0, y, 76.0, 21.0), 4.0, "lf-c4");
            svg.text(
                (325.0, y + 15.0),
                "lf-small lf-mono lf-bold",
                &format!("+{offset}"),
            );
            svg.text((392.0, y + 15.0), "lf-end lf-small", who);
        }
        let (first, second) = self.returns();
        svg.text((4.0, 264.0), "lf-bold", &first);
        if !second.is_empty() {
            svg.text((4.0, 282.0), "lf-small", &second);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let abi = Abi::ALL.iter().position(|a| *a == self.abi).unwrap_or(0);
        let ret = Ret::ALL.iter().position(|r| *r == self.ret).unwrap_or(0);
        vec![
            pick("abi", "ABI", &["AArch64", "x86-64 System V"], abi),
            pick(
                "ret",
                "Returns",
                &["nothing", "long", "double", "Big (24 bytes)"],
                ret,
            ),
            button("add", "Add an argument", self.args.len() < Self::MOST),
            button("remove", "Remove the last", !self.args.is_empty()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(abi) = action.picked("abi") {
            self.abi = Abi::ALL[abi.min(Abi::ALL.len() - 1)];
        }
        if let Some(ret) = action.picked("ret") {
            self.ret = Ret::ALL[ret.min(Ret::ALL.len() - 1)];
        }
        if let Some(arg) = action
            .hit("arg:")
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| self.args.get_mut(i))
        {
            *arg = arg.next();
        }
        match action.pressed() {
            Some("add") if self.args.len() < Self::MOST => self.args.push(Kind::Long),
            Some("remove") => {
                self.args.pop();
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let passing = self.passing();
        let parts: Vec<String> = passing
            .places
            .iter()
            .enumerate()
            .map(|(i, place)| format!("argument {} {}", i + 1, place.said(self.abi)))
            .collect();
        let passes = if parts.is_empty() {
            "takes no arguments".to_owned()
        } else {
            format!("passes {}", listed(&parts))
        };
        let (first, second) = self.returns();
        let returns = if second.is_empty() {
            first
        } else {
            format!("{first}, so {second}")
        };
        format!(
            "On {}, {} {passes}, with {} of arguments on the stack; it {returns}.",
            self.abi.name(),
            self.prototype(),
            counted(passing.stack, "byte", "bytes"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let passing = self.passing();
        all_wanted(goal, |key, want| match key {
            "abi" => want == self.abi.key(),
            "ret" => want == self.ret.key(),
            "args" => want.parse() == Ok(self.args.len()),
            "stack" => want.parse() == Ok(self.stacked(self.abi)),
            // Something on the stack under the named ABI, and nothing
            // under the other, for the same call.
            "spill" => Abi::ALL.into_iter().all(|abi| {
                let stacked = self.stacked(abi);
                if abi.key() == want {
                    stacked > 0
                } else {
                    stacked == 0
                }
            }),
            // The register (or registers) of the first argument.
            "first" => passing
                .places
                .first()
                .is_some_and(|p| !p.on_stack() && p.short(self.abi) == want),
            _ => false,
        })
    }
}

// A string crossing the boundary.

/// One side of the boundary, and its allocator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Rust,
    C,
}

impl Side {
    fn key(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::C => "c",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::C => "C",
        }
    }
}

/// What went wrong with an allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// Freed by the other side's allocator.
    Mismatch,
    /// Freed twice.
    Double,
    /// Read after it was freed.
    Dangling,
    /// Never freed.
    Leak,
}

impl Fault {
    fn key(self) -> &'static str {
        match self {
            Self::Mismatch => "mismatch",
            Self::Double => "double",
            Self::Dangling => "dangling",
            Self::Leak => "leak",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Mismatch => "a block freed by the wrong allocator",
            Self::Double => "a double free",
            Self::Dangling => "a use after free",
            Self::Leak => "a leak",
        }
    }

    /// The name in the fewest words, for the drawing.
    fn short(self) -> &'static str {
        match self {
            Self::Mismatch => "wrong allocator",
            Self::Double => "double free",
            Self::Dangling => "use after free",
            Self::Leak => "leak",
        }
    }
}

/// A call that can be pressed in the string figure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StrOp {
    /// Make the C string.
    New,
    /// `c.as_ptr()`: C may look, Rust still owns.
    Lend,
    /// `c.into_raw()`: Rust lets go.
    Give,
    /// Walk to the NUL.
    Read,
    /// `drop(c)`.
    DropOwner,
    /// `drop(CString::from_raw(p))`.
    Retake,
    /// C's `free(p)`.
    Free,
    /// Copy C's string into a Rust `String`.
    Copy,
}

impl StrOp {
    const ALL: [Self; 8] = [
        Self::New,
        Self::Lend,
        Self::Give,
        Self::Read,
        Self::DropOwner,
        Self::Retake,
        Self::Free,
        Self::Copy,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Lend => "lend",
            Self::Give => "give",
            Self::Read => "read",
            Self::DropOwner => "drop",
            Self::Retake => "retake",
            Self::Free => "free",
            Self::Copy => "copy",
        }
    }
}

/// The texts to choose from: a key and the text. The last has a NUL in
/// the middle, which Rust allows and C cannot represent.
const TEXTS: [(&str, &str); 4] = [
    ("data", "data"),
    ("cafe", "caf\u{e9}"),
    ("euro", "\u{20ac} 9,95"),
    ("nul", "a\0b"),
];

/// The C string's allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Block {
    bytes: usize,
    /// Whose allocator made it.
    by: Side,
    /// Whose allocator freed it, once it is freed.
    freed: Option<Side>,
}

/// A string made on one side of the boundary and read on the other, with
/// every allocation and free counted.
#[derive(Clone, Debug)]
pub struct Strings {
    text: usize,
    /// The side that makes the C string.
    origin: Side,
    block: Option<Block>,
    /// A Rust `CString` named `c` owns the block and frees it when dropped.
    owner: bool,
    /// The raw pointer `p` is held: by C when Rust made the string, by
    /// Rust when C did.
    pointer: bool,
    /// `into_raw` was used.
    gave: bool,
    /// How many bytes the last successful read found before the NUL.
    read: Option<usize>,
    /// Rust made its own `String` from C's bytes.
    copied: bool,
    /// Where `CString::new` found a NUL inside the text.
    refused: Option<usize>,
    faults: Vec<Fault>,
    allocations: usize,
    frees: usize,
    ended: bool,
    /// What the last press did.
    said: String,
}

impl Strings {
    /// `text` is `data`, `cafe`, `euro` or `nul`; `origin` is `rust` (Rust
    /// makes the C string and C reads it) or `c`.
    pub fn new(spec: &FigureSpec) -> Self {
        let text = TEXTS
            .iter()
            .position(|(key, _)| *key == spec.text("text", "data"))
            .unwrap_or(0);
        let origin = if spec.text("origin", "rust") == "c" {
            Side::C
        } else {
            Side::Rust
        };
        let mut me = Self {
            text,
            origin,
            block: None,
            owner: false,
            pointer: false,
            gave: false,
            read: None,
            copied: false,
            refused: None,
            faults: Vec::new(),
            allocations: 0,
            frees: 0,
            ended: false,
            said: String::new(),
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        self.block = None;
        self.owner = false;
        self.pointer = false;
        self.gave = false;
        self.read = None;
        self.copied = false;
        self.refused = None;
        self.faults.clear();
        self.frees = 0;
        self.ended = false;
        match self.origin {
            Side::Rust => {
                // The String `s` itself.
                self.allocations = 1;
                self.said = format!(
                    "s is a String: {} on Rust's heap and no NUL after them. C cannot read it as it is.",
                    counted(self.bytes().len(), "byte", "bytes")
                );
            }
            Side::C => {
                self.allocations = 0;
                self.said =
                    "A C function is about to make a string and hand Rust its address.".to_owned();
            }
        }
    }

    /// The text's UTF-8 bytes, as Rust holds them.
    fn bytes(&self) -> &'static [u8] {
        TEXTS[self.text].1.as_bytes()
    }

    /// The text with its NUL made visible.
    fn shown(&self) -> String {
        TEXTS[self.text].1.replace('\0', "\\0")
    }

    /// Where the first NUL is inside the text, if there is one.
    fn nul_at(&self) -> Option<usize> {
        self.bytes().iter().position(|b| *b == 0)
    }

    /// The bytes C sees: everything before the first NUL.
    fn c_bytes(&self) -> &'static [u8] {
        let bytes = self.bytes();
        &bytes[..self.nul_at().unwrap_or(bytes.len())]
    }

    fn live(&self) -> bool {
        self.block.is_some_and(|b| b.freed.is_none())
    }

    fn fault(&mut self, fault: Fault) {
        if !self.faults.contains(&fault) {
            self.faults.push(fault);
        }
    }

    /// The calls on Rust's side and on C's, in the order they are drawn.
    fn ops(&self) -> (&'static [StrOp], &'static [StrOp]) {
        match self.origin {
            Side::Rust => (
                &[
                    StrOp::New,
                    StrOp::Lend,
                    StrOp::Give,
                    StrOp::DropOwner,
                    StrOp::Retake,
                ],
                &[StrOp::Read, StrOp::Free],
            ),
            Side::C => (
                &[StrOp::Read, StrOp::Copy, StrOp::Free, StrOp::Retake],
                &[StrOp::New],
            ),
        }
    }

    /// The call as it is written.
    fn code(&self, op: StrOp) -> &'static str {
        match (self.origin, op) {
            (Side::Rust, StrOp::New) => "CString::new(s.as_str())?",
            (Side::C, StrOp::New) => "p = strdup(text)",
            (_, StrOp::Lend) => "p = c.as_ptr()",
            (_, StrOp::Give) => "p = c.into_raw()",
            (Side::Rust, StrOp::Read) => "strlen(p)",
            (Side::C, StrOp::Read) => "CStr::from_ptr(p)",
            (_, StrOp::DropOwner) => "drop(c)",
            (_, StrOp::Retake) => "drop(CString::from_raw(p))",
            (_, StrOp::Free) => "free(p)",
            (_, StrOp::Copy) => "s = \u{2026}to_str()?.to_owned()",
        }
    }

    fn enabled(&self, op: StrOp) -> bool {
        if self.ended {
            return false;
        }
        match (self.origin, op) {
            (_, StrOp::New) => self.block.is_none(),
            (Side::Rust, StrOp::Lend) => self.owner && !self.pointer,
            (Side::Rust, StrOp::Give | StrOp::DropOwner) => self.owner,
            (_, StrOp::Read | StrOp::Retake | StrOp::Free) => self.pointer,
            (Side::C, StrOp::Copy) => self.pointer && !self.copied,
            (Side::C, StrOp::Lend | StrOp::Give | StrOp::DropOwner) | (Side::Rust, StrOp::Copy) => {
                false
            }
        }
    }

    /// Frees the block with `side`'s allocator, through the call `how`.
    fn free_with(&mut self, side: Side, how: &str) {
        let Some(block) = &mut self.block else {
            return;
        };
        if block.freed.is_some() {
            self.said = format!(
                "{how} freed a block that was already freed: a double free, undefined behaviour."
            );
            self.fault(Fault::Double);
            return;
        }
        block.freed = Some(side);
        self.frees += 1;
        let (bytes, by) = (block.bytes, block.by);
        if by == side {
            self.said = format!("{how} freed the {bytes} bytes with the allocator that made them.");
        } else {
            self.said = format!(
                "{how} gave {}'s allocator a block that {}'s allocator made: undefined behaviour, even when it seems to work.",
                side.name(),
                by.name()
            );
            self.fault(Fault::Mismatch);
        }
    }

    fn make(&mut self) {
        let n = self.bytes().len();
        match (self.origin, self.nul_at()) {
            (Side::Rust, Some(at)) => {
                self.refused = Some(at);
                self.said = format!(
                    "CString::new returned Err(NulError): a NUL at position {at}. C would stop reading there, so no C string is made."
                );
            }
            (Side::Rust, None) => {
                self.block = Some(Block {
                    bytes: n + 1,
                    by: Side::Rust,
                    freed: None,
                });
                self.owner = true;
                self.allocations += 1;
                self.said = format!(
                    "Rust allocated {} bytes, copied the {} of the text and wrote a NUL after them. c owns them.",
                    n + 1,
                    counted(n, "byte", "bytes")
                );
            }
            (Side::C, nul) => {
                let seen = self.c_bytes().len();
                self.block = Some(Block {
                    bytes: seen + 1,
                    by: Side::C,
                    freed: None,
                });
                self.pointer = true;
                self.allocations += 1;
                self.said = if nul.is_some() {
                    format!(
                        "For C the text ends at its first NUL: malloc gave {} bytes for {} and the NUL. The rest is lost.",
                        seen + 1,
                        counted(seen, "byte", "bytes")
                    )
                } else {
                    format!(
                        "C's malloc gave {} bytes: the {} of the text and the NUL. Rust holds the address p.",
                        seen + 1,
                        counted(seen, "byte", "bytes")
                    )
                };
            }
        }
    }

    /// Walks the C string to its NUL, for the call `how`. False when the
    /// block is gone.
    fn walk(&mut self, how: &str) -> bool {
        if self.live() {
            self.read = Some(self.c_bytes().len());
            true
        } else {
            self.said = format!(
                "{how} read memory that was already freed: a use after free, undefined behaviour."
            );
            self.fault(Fault::Dangling);
            false
        }
    }

    fn press(&mut self, op: StrOp) {
        if !self.enabled(op) {
            return;
        }
        let n = self.c_bytes().len();
        let walked = counted(n, "byte", "bytes");
        match op {
            StrOp::New => self.make(),
            StrOp::Lend => {
                self.pointer = true;
                self.said =
                    "C has the address, and c still owns the bytes: a loan, good while c lives."
                        .to_owned();
            }
            StrOp::Give => {
                self.pointer = true;
                self.owner = false;
                self.gave = true;
                self.said = "c is consumed without freeing. The bytes now live until someone frees them through p.".to_owned();
            }
            StrOp::Read => {
                let how = self.code(StrOp::Read);
                if self.walk(how) {
                    self.said = match self.origin {
                        Side::Rust => format!("strlen walked {walked} and stopped at the NUL."),
                        Side::C => format!(
                            "CStr::from_ptr walked {walked} to the NUL and borrowed them where they lie: no copy."
                        ),
                    };
                }
            }
            StrOp::Copy => {
                if self.walk("The copy") {
                    self.copied = true;
                    self.allocations += 1;
                    self.said = format!(
                        "Rust checked that the {walked} are UTF-8 and copied them into a String of its own: no NUL, and Rust's allocator."
                    );
                }
            }
            StrOp::DropOwner => {
                self.owner = false;
                self.free_with(Side::Rust, "drop(c)");
            }
            StrOp::Retake => self.free_with(Side::Rust, "CString::from_raw(p)"),
            StrOp::Free => self.free_with(Side::C, "free(p)"),
        }
    }

    fn end(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        let mut told = Vec::new();
        if self.owner {
            self.owner = false;
            self.free_with(Side::Rust, "Dropping c at the end of its scope");
            told.push(self.said.clone());
        }
        // The Rust String: `s` itself, or the copy made from C's bytes.
        if self.origin == Side::Rust || self.copied {
            self.frees += 1;
        }
        if self.live() {
            let bytes = self.block.map_or(0, |b| b.bytes);
            self.fault(Fault::Leak);
            told.push(format!(
                "The program ended with the C string's {bytes} bytes never freed: a leak."
            ));
        } else if self.faults.is_empty() {
            told.push(
                "The program ended with every allocation freed once, by its own allocator."
                    .to_owned(),
            );
        } else {
            told.push("The program ended.".to_owned());
        }
        self.said = told.join(" ");
    }

    /// `clean`, `leak`, `ub` or `running`.
    fn verdict(&self) -> &'static str {
        if self.faults.iter().any(|f| *f != Fault::Leak) {
            "ub"
        } else if self.faults.contains(&Fault::Leak) {
            "leak"
        } else if self.ended {
            "clean"
        } else {
            "running"
        }
    }

    fn verdict_line(&self) -> String {
        let counts = format!(
            "{} and {}",
            counted(self.allocations, "allocation", "allocations"),
            counted(self.frees, "free", "frees")
        );
        match self.verdict() {
            "ub" => {
                let names: Vec<String> = self
                    .faults
                    .iter()
                    .filter(|f| **f != Fault::Leak)
                    .map(|f| f.name().to_owned())
                    .collect();
                format!("Undefined behaviour: {}.", listed(&names))
            }
            "leak" => format!("A leak: {counts}."),
            "clean" => format!("Clean: {counts}, each by its own allocator."),
            _ => format!("Running: {counts} so far."),
        }
    }

    /// The verdict in a few words, for the drawing.
    fn headline(&self) -> String {
        let counts = format!(
            "{}, {}",
            counted(self.allocations, "allocation", "allocations"),
            counted(self.frees, "free", "frees")
        );
        match self.verdict() {
            "ub" => {
                let shorts: Vec<&str> = self
                    .faults
                    .iter()
                    .filter(|f| **f != Fault::Leak)
                    .map(|f| f.short())
                    .collect();
                undefined(&shorts)
            }
            "leak" => format!("A leak: {counts}"),
            "clean" => format!("Clean: {counts}"),
            _ => format!("Running: {counts}"),
        }
    }

    fn draw_string(&self, svg: &mut Svg) {
        let bytes = self.bytes();
        let has = self.origin == Side::Rust || self.copied;
        let shown = if self.origin == Side::Rust {
            bytes
        } else {
            self.c_bytes()
        };
        let label = match (self.origin, self.copied) {
            (Side::Rust, _) => format!(
                "s: String \"{}\", {} on Rust's heap, no NUL",
                self.shown(),
                counted(bytes.len(), "byte", "bytes")
            ),
            (Side::C, true) => format!(
                "s: String, Rust's own copy: {}, no NUL",
                counted(shown.len(), "byte", "bytes")
            ),
            (Side::C, false) => "Rust has no String of its own yet".to_owned(),
        };
        svg.text((4.0, 13.0), "lf-small lf-muted", &label);
        if !has {
            return;
        }
        for (i, word) in ["ptr", "len", "cap"].iter().enumerate() {
            let x = 4.0 + i as f64 * 44.0;
            svg.rect((x, 20.0, 42.0, 24.0), 4.0, "lf-box");
            let text = if i == 0 {
                (*word).to_owned()
            } else {
                format!("{word} {}", shown.len())
            };
            svg.text((x + 21.0, 36.0), "lf-mid lf-small", &text);
        }
        svg.arrow((136.0, 32.0), (149.0, 32.0), "lf-line");
        for (i, byte) in shown.iter().enumerate() {
            let x = 150.0 + i as f64 * 22.0;
            svg.rect((x, 20.0, 21.0, 24.0), 3.0, "lf-c1");
            svg.text(
                (x + 10.5, 36.0),
                "lf-mid lf-small lf-mono",
                &format!("{byte:02X}"),
            );
        }
    }

    fn draw_block(&self, svg: &mut Svg) {
        let Some(block) = self.block else {
            let (class, label) = match self.refused {
                Some(at) => (
                    "lf-small lf-bad",
                    format!("CString::new refused: a NUL inside, at position {at}"),
                ),
                None => ("lf-small lf-muted", "no C string yet".to_owned()),
            };
            svg.text((4.0, 67.0), class, &label);
            return;
        };
        let state = match block.freed {
            None => "live".to_owned(),
            Some(Side::Rust) => "freed by Rust".to_owned(),
            Some(Side::C) => "freed by C's free()".to_owned(),
        };
        svg.text(
            (4.0, 67.0),
            "lf-small lf-muted",
            &format!(
                "C string: {} bytes from {}'s allocator, {state}",
                block.bytes,
                block.by.name()
            ),
        );
        if self.owner {
            svg.text((4.0, 86.0), "lf-small", "c: CString owns it");
        }
        if self.pointer {
            let holder = match self.origin {
                Side::Rust => "p: C has the address",
                Side::C => "p: Rust has the address",
            };
            svg.text((4.0, 101.0), "lf-small", holder);
        }
        let live = block.freed.is_none();
        let bytes = self.c_bytes();
        for (i, byte) in bytes.iter().chain(&[0]).enumerate() {
            let x = 150.0 + i as f64 * 22.0;
            let nul = i == bytes.len();
            let class = match (live, nul) {
                (false, _) => "lf-soft",
                (true, true) => "lf-fill-accent",
                (true, false) => "lf-c2",
            };
            svg.rect((x, 76.0, 21.0, 24.0), 3.0, class);
            svg.text(
                (x + 10.5, 92.0),
                if live {
                    "lf-mid lf-small lf-mono"
                } else {
                    "lf-mid lf-small lf-mono lf-muted"
                },
                &format!("{byte:02X}"),
            );
            if nul {
                svg.text((x + 10.5, 112.0), "lf-mid lf-small lf-muted", "NUL");
            }
        }
    }

    fn draw_ops(&self, svg: &mut Svg) {
        let (rust, c) = self.ops();
        for (x, title, ops) in [(4.0, "Rust does", rust), (204.0, "C does", c)] {
            svg.text((x, 132.0), "lf-small lf-muted", title);
            for (i, op) in ops.iter().enumerate() {
                let y = 138.0 + i as f64 * 25.0;
                let code = self.code(*op);
                if self.enabled(*op) {
                    svg.hit(&format!("op:{}", op.key()), code, |s| {
                        s.rect((x, y, 192.0, 21.0), 4.0, "lf-bit");
                        s.text((x + 6.0, y + 15.0), "lf-small lf-mono", code);
                    });
                } else {
                    svg.rect((x, y, 192.0, 21.0), 4.0, "lf-soft");
                    svg.text((x + 6.0, y + 15.0), "lf-small lf-mono lf-muted", code);
                }
            }
        }
    }
}

impl Figure for Strings {
    fn size(&self) -> (u32, u32) {
        (400, 332)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        self.draw_string(&mut svg);
        self.draw_block(&mut svg);
        self.draw_ops(&mut svg);
        say(&mut svg, &self.said, 280.0, 3);
        let class = match self.verdict() {
            "ub" => "lf-bold lf-bad",
            "leak" => "lf-bold lf-warn",
            "clean" => "lf-bold lf-good",
            _ => "lf-bold",
        };
        svg.text((4.0, 325.0), class, &self.headline());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "text",
                "Text",
                &["data", "caf\u{e9}", "\u{20ac} 9,95", "a\\0b"],
                self.text,
            ),
            pick(
                "origin",
                "Made by",
                &["Rust", "C"],
                usize::from(self.origin == Side::C),
            ),
            button("end", "End the program", !self.ended),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(text) = action.picked("text") {
            self.text = text.min(TEXTS.len() - 1);
            self.reset();
        }
        if let Some(origin) = action.picked("origin") {
            self.origin = if origin == 0 { Side::Rust } else { Side::C };
            self.reset();
        }
        if let Some(op) = action
            .hit("op:")
            .and_then(|key| StrOp::ALL.into_iter().find(|op| op.key() == key))
        {
            self.press(op);
        }
        match action.pressed() {
            Some("end") => self.end(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let state = match self.block {
            None if self.refused.is_some() => {
                "CString::new refused it, so no C string exists".to_owned()
            }
            None => "no C string exists yet".to_owned(),
            Some(block) => format!(
                "its C string is {} bytes from {}'s allocator, {}",
                block.bytes,
                block.by.name(),
                match block.freed {
                    None => "still live".to_owned(),
                    Some(side) => format!("freed by {}", side.name()),
                }
            ),
        };
        format!(
            "The text \"{}\" is {} of UTF-8, and {state}. {} {}",
            self.shown(),
            counted(self.bytes().len(), "byte", "bytes"),
            self.verdict_line(),
            self.said
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |want: &str, is: bool| (want == "1") == is;
        all_wanted(goal, |key, want| match key {
            "origin" => want == self.origin.key(),
            "text" => want == TEXTS[self.text].0,
            "verdict" => want == self.verdict(),
            "fault" => self.faults.iter().any(|f| f.key() == want),
            "gave" => flag(want, self.gave),
            "read" => flag(want, self.read.is_some()),
            "copied" => flag(want, self.copied),
            "refused" => flag(want, self.refused.is_some()),
            "ended" => flag(want, self.ended),
            "bytes" => self.block.is_some_and(|b| want.parse() == Ok(b.bytes)),
            _ => false,
        })
    }
}

// The life of an opaque handle.

/// What a handle variable holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Var {
    Unset,
    /// The address of block `slot`, got when object `id` was made there.
    Holds {
        slot: usize,
        id: u32,
    },
    /// Moved out by `drop` (the safe wrapper only).
    Moved,
}

/// An object on the figure's heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Object {
    /// Objects are numbered as they are made: #1, #2, …
    id: u32,
    /// How many values were added to it.
    count: u32,
}

/// What went wrong with a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slip {
    /// A write into freed memory.
    UseAfterFree,
    /// A write through a stale pointer that landed in a newer object.
    Stale,
    DoubleFree,
    Leak,
}

impl Slip {
    fn key(self) -> &'static str {
        match self {
            Self::UseAfterFree => "uaf",
            Self::Stale => "stale",
            Self::DoubleFree => "double",
            Self::Leak => "leak",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::UseAfterFree => "a use after free",
            Self::Stale => "a use after free that changed another object",
            Self::DoubleFree => "a double free",
            Self::Leak => "a leak",
        }
    }

    /// The name in the fewest words, for the drawing.
    fn short(self) -> &'static str {
        match self {
            Self::UseAfterFree => "use after free",
            Self::Stale => "stale pointer write",
            Self::DoubleFree => "double free",
            Self::Leak => "leak",
        }
    }
}

/// A call on a handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HandleOp {
    New,
    Add,
    Free,
}

impl HandleOp {
    const ALL: [Self; 3] = [Self::New, Self::Add, Self::Free];

    fn key(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Add => "add",
            Self::Free => "free",
        }
    }
}

/// The names of the two handle variables.
const NAMES: [&str; 2] = ["a", "b"];
/// The addresses of the heap's blocks.
const ADDRESSES: [&str; 3] = ["0x5000", "0x5020", "0x5040"];
/// The size of one object, a `u64` and an `f64`.
const OBJECT_BYTES: usize = 16;

/// Two handles to objects on a small heap, created, used and destroyed
/// in any order, as raw pointers or through a safe wrapper.
#[derive(Clone, Debug)]
pub struct Handles {
    /// The variables are wrapper values that own their object.
    safe: bool,
    vars: [Var; 2],
    slots: [Option<Object>; 3],
    /// The free blocks: the last one pushed is handed out first.
    free: Vec<usize>,
    /// The object that was last freed in each block.
    was: [Option<u32>; 3],
    made: u32,
    freed: u32,
    slips: Vec<Slip>,
    ended: bool,
    said: String,
}

impl Handles {
    /// `safe` starts with the wrapper switched on.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut me = Self {
            safe: spec.flag("safe"),
            vars: [Var::Unset; 2],
            slots: [None; 3],
            free: Vec::new(),
            was: [None; 3],
            made: 0,
            freed: 0,
            slips: Vec::new(),
            ended: false,
            said: String::new(),
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        self.vars = [Var::Unset; 2];
        self.slots = [None; 3];
        self.free = vec![2, 1, 0];
        self.was = [None; 3];
        self.made = 0;
        self.freed = 0;
        self.slips.clear();
        self.ended = false;
        self.said = if self.safe {
            "Nothing exists yet. Each variable will own its Tally.".to_owned()
        } else {
            "Nothing exists yet. Each variable is a raw pointer, as C holds it.".to_owned()
        };
    }

    fn live(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    fn slip(&mut self, slip: Slip) {
        if !self.slips.contains(&slip) {
            self.slips.push(slip);
        }
    }

    /// The call as it is written for variable `v`.
    fn code(&self, op: HandleOp, v: usize) -> String {
        let name = NAMES[v];
        match (self.safe, op) {
            (false, HandleOp::New) => format!("{name} = tally_new()"),
            (false, HandleOp::Add) => format!("tally_add({name}, 1)"),
            (false, HandleOp::Free) => format!("tally_free({name})"),
            (true, HandleOp::New) => format!("{name} = Tally::new()"),
            (true, HandleOp::Add) => format!("{name}.add(1.0)"),
            (true, HandleOp::Free) => format!("drop({name})"),
        }
    }

    fn enabled(&self, op: HandleOp, v: usize) -> bool {
        if self.ended {
            return false;
        }
        match op {
            HandleOp::New => !self.free.is_empty(),
            HandleOp::Add | HandleOp::Free => matches!(self.vars[v], Var::Holds { .. }),
        }
    }

    /// Takes a block from the allocator and makes a new object in it.
    fn allocate(&mut self) -> Option<(usize, u32, bool)> {
        let slot = self.free.pop()?;
        self.made += 1;
        self.slots[slot] = Some(Object {
            id: self.made,
            count: 0,
        });
        let reused = self.was[slot].take().is_some();
        Some((slot, self.made, reused))
    }

    /// Gives block `slot` back to the allocator.
    fn release(&mut self, slot: usize) {
        self.was[slot] = self.slots[slot].map(|o| o.id);
        self.slots[slot] = None;
        self.free.push(slot);
        self.freed += 1;
    }

    /// The variable that got object `id` from its own `new`.
    fn holder(&self, id: u32) -> Option<&'static str> {
        (0..NAMES.len())
            .find(|v| matches!(self.vars[*v], Var::Holds { id: held, .. } if held == id))
            .map(|v| NAMES[v])
    }

    fn press_raw(&mut self, op: HandleOp, v: usize) {
        let name = NAMES[v];
        match (op, self.vars[v]) {
            (HandleOp::New, old) => {
                let Some((slot, id, reused)) = self.allocate() else {
                    return;
                };
                self.vars[v] = Var::Holds { slot, id };
                self.said = format!(
                    "tally_new() made object #{id} at {}{}.",
                    ADDRESSES[slot],
                    if reused { ", the block freed last" } else { "" }
                );
                if let Var::Holds {
                    slot: lost,
                    id: old,
                } = old
                    && self.slots[lost].is_some_and(|o| o.id == old)
                {
                    self.slip(Slip::Leak);
                    self.said.push_str(&format!(
                        " Object #{old} lost its only pointer: nobody can free it now. A leak."
                    ));
                }
            }
            (HandleOp::Add, Var::Holds { slot, id }) => {
                let address = ADDRESSES[slot];
                match &mut self.slots[slot] {
                    Some(object) if object.id == id => {
                        object.count += 1;
                        self.said = format!(
                            "tally_add wrote to object #{id} at {address}: {} added.",
                            counted(object.count as usize, "value", "values")
                        );
                    }
                    Some(object) => {
                        object.count += 1;
                        let other = object.id;
                        let whose = self
                            .holder(other)
                            .map_or_else(String::new, |holder| format!("{holder}'s "));
                        self.slip(Slip::Stale);
                        self.said = format!(
                            "{name} still holds {address}, where {whose}object #{other} now lives: the write landed in the wrong object. A use after free, and nothing crashed."
                        );
                    }
                    None => {
                        self.slip(Slip::UseAfterFree);
                        self.said = format!(
                            "{name} points at {address}, which was freed: tally_add wrote into memory the allocator owns. A use after free: undefined behaviour."
                        );
                    }
                }
            }
            (HandleOp::Free, Var::Holds { slot, id }) => {
                let address = ADDRESSES[slot];
                match self.slots[slot] {
                    Some(object) if object.id == id => {
                        self.release(slot);
                        self.said = format!(
                            "tally_free gave the block at {address} back to the allocator. {name} still holds the address: it dangles."
                        );
                    }
                    Some(object) => {
                        self.release(slot);
                        self.slip(Slip::DoubleFree);
                        self.said = format!(
                            "{name} was freed before. This second tally_free({name}) destroyed object #{}, which is still in use. A double free: undefined behaviour.",
                            object.id
                        );
                    }
                    None => {
                        self.slip(Slip::DoubleFree);
                        self.said = format!(
                            "The block at {address} is already free. A double free: undefined behaviour. glibc aborts the process if it notices, and corrupts its lists if it does not."
                        );
                    }
                }
            }
            (HandleOp::Add | HandleOp::Free, Var::Unset | Var::Moved) => {}
        }
    }

    fn press_safe(&mut self, op: HandleOp, v: usize) {
        let name = NAMES[v];
        match (op, self.vars[v]) {
            (HandleOp::New, old) => {
                let Some((slot, id, _)) = self.allocate() else {
                    return;
                };
                self.vars[v] = Var::Holds { slot, id };
                self.said = format!(
                    "Tally::new() called tally_new and wrapped {}: {name} owns object #{id}.",
                    ADDRESSES[slot]
                );
                if let Var::Holds { slot: old, .. } = old {
                    self.release(old);
                    self.said.push_str(&format!(
                        " The assignment dropped the old value of {name}, and its Drop called tally_free."
                    ));
                }
            }
            (HandleOp::Add, Var::Holds { slot, id }) => {
                if let Some(object) = &mut self.slots[slot] {
                    object.count += 1;
                    self.said = format!(
                        "{name}.add(1.0) called tally_add on object #{id}: {} added.",
                        counted(object.count as usize, "value", "values")
                    );
                }
            }
            (HandleOp::Free, Var::Holds { slot, .. }) => {
                self.release(slot);
                self.vars[v] = Var::Moved;
                self.said = format!(
                    "drop({name}) ran Drop, which called tally_free once. {name} is moved out: any later use is error E0382, so it cannot be pressed."
                );
            }
            (HandleOp::Add | HandleOp::Free, Var::Unset | Var::Moved) => {}
        }
    }

    fn press(&mut self, op: HandleOp, v: usize) {
        if v >= NAMES.len() || !self.enabled(op, v) {
            return;
        }
        if self.safe {
            self.press_safe(op, v);
        } else {
            self.press_raw(op, v);
        }
    }

    fn end(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        if self.safe {
            let mut dropped = 0;
            for v in 0..NAMES.len() {
                if let Var::Holds { slot, .. } = self.vars[v] {
                    self.release(slot);
                    self.vars[v] = Var::Moved;
                    dropped += 1;
                }
            }
            self.said = format!(
                "The scope ended and Rust dropped {}: each drop called tally_free. There was nothing to forget.",
                counted(dropped, "value", "values")
            );
            return;
        }
        let live = self.live();
        self.said = if live > 0 {
            self.slip(Slip::Leak);
            format!(
                "The program ended with {} never freed, {OBJECT_BYTES} bytes each. A leak.",
                counted(live, "object", "objects")
            )
        } else if self.slips.is_empty() {
            "The program ended with every object freed exactly once.".to_owned()
        } else {
            "The program ended.".to_owned()
        };
    }

    fn clean(&self) -> bool {
        self.ended && self.slips.is_empty() && self.live() == 0
    }

    /// The verdict as a sentence.
    fn verdict_line(&self) -> String {
        let wrong: Vec<String> = self
            .slips
            .iter()
            .filter(|s| **s != Slip::Leak)
            .map(|s| s.name().to_owned())
            .collect();
        if !wrong.is_empty() {
            format!("Undefined behaviour: {}.", listed(&wrong))
        } else if self.slips.contains(&Slip::Leak) {
            "A leak: an object nobody can free.".to_owned()
        } else if self.ended {
            "Clean: every object was freed exactly once.".to_owned()
        } else {
            "Running: nothing has gone wrong.".to_owned()
        }
    }

    /// The verdict in a few words, for the drawing, and its class.
    fn headline(&self) -> (String, &'static str) {
        let wrong: Vec<&str> = self
            .slips
            .iter()
            .filter(|s| **s != Slip::Leak)
            .map(|s| s.short())
            .collect();
        if !wrong.is_empty() {
            (undefined(&wrong), "lf-bold lf-bad")
        } else if self.slips.contains(&Slip::Leak) {
            (
                "A leak: an object nobody can free".to_owned(),
                "lf-bold lf-warn",
            )
        } else if self.ended {
            (
                "Clean: every object freed exactly once".to_owned(),
                "lf-bold lf-good",
            )
        } else {
            ("Running: nothing has gone wrong".to_owned(), "lf-bold")
        }
    }

    fn counts(&self) -> String {
        format!(
            "{} made, {} freed, {} live",
            self.made,
            self.freed,
            self.live()
        )
    }
}

impl Figure for Handles {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (6.0, 13.0),
            "lf-small lf-muted",
            if self.safe {
                "Tally values (the wrapper)"
            } else {
                "raw pointers"
            },
        );
        svg.text(
            (236.0, 13.0),
            "lf-small lf-muted",
            "the heap: 16-byte blocks",
        );
        for (slot, held) in self.slots.iter().enumerate() {
            let y = 20.0 + slot as f64 * 38.0;
            let (class, text) = match (held, self.was[slot]) {
                (Some(object), _) => (
                    "lf-c2",
                    format!("object #{} \u{b7} {} added", object.id, object.count),
                ),
                (None, Some(id)) => ("lf-box", format!("free (was #{id})")),
                (None, None) => ("lf-box", "free".to_owned()),
            };
            svg.rect((236.0, y, 158.0, 30.0), 4.0, class);
            svg.text((242.0, y + 13.0), "lf-small lf-mono", ADDRESSES[slot]);
            svg.text((242.0, y + 26.0), "lf-small", &text);
        }
        for (v, var) in self.vars.iter().enumerate() {
            let y = 30.0 + v as f64 * 44.0;
            let name = NAMES[v];
            let (class, text) = match var {
                Var::Unset => ("lf-box", format!("{name}: not set")),
                Var::Moved => ("lf-soft", format!("{name}: moved out")),
                Var::Holds { slot, .. } => ("lf-c1", format!("{name} = {}", ADDRESSES[*slot])),
            };
            svg.rect((6.0, y, 124.0, 30.0), 4.0, class);
            svg.text((14.0, y + 20.0), "lf-mono", &text);
            if let Var::Holds { slot, id } = var {
                let valid = self.slots[*slot].is_some_and(|o| o.id == *id);
                svg.arrow(
                    (130.0, y + 15.0),
                    (236.0, 35.0 + *slot as f64 * 38.0),
                    if valid {
                        "lf-line"
                    } else {
                        "lf-bad-line lf-dash"
                    },
                );
                if !valid {
                    svg.text((68.0, y + 41.0), "lf-mid lf-small lf-bad", "dangling");
                }
            }
        }
        for v in 0..NAMES.len() {
            let y = 142.0 + v as f64 * 27.0;
            for (i, op) in HandleOp::ALL.into_iter().enumerate() {
                let x = 4.0 + i as f64 * 132.0;
                let code = self.code(op, v);
                if self.enabled(op, v) {
                    svg.hit(&format!("op:{}:{v}", op.key()), &code, |s| {
                        s.rect((x, y, 128.0, 22.0), 4.0, "lf-bit");
                        s.text((x + 5.0, y + 15.0), "lf-small lf-mono", &code);
                    });
                } else {
                    svg.rect((x, y, 128.0, 22.0), 4.0, "lf-soft");
                    svg.text((x + 5.0, y + 15.0), "lf-small lf-mono lf-muted", &code);
                }
            }
        }
        say(&mut svg, &self.said, 214.0, 3);
        let (verdict, class) = self.headline();
        svg.text((4.0, 264.0), class, &verdict);
        svg.text((4.0, 282.0), "lf-small lf-muted", &self.counts());
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            toggle("safe", "Safe wrapper", self.safe),
            button("end", "End the program", !self.ended),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some((op, v)) = action.hit("op:").and_then(|rest| {
            let (key, v) = rest.split_once(':')?;
            let op = HandleOp::ALL.into_iter().find(|op| op.key() == key)?;
            Some((op, v.parse::<usize>().ok()?))
        }) {
            self.press(op, v);
        }
        match action.pressed() {
            Some("safe") => {
                self.safe = !self.safe;
                self.reset();
            }
            Some("end") => self.end(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let vars: Vec<String> = self
            .vars
            .iter()
            .enumerate()
            .map(|(v, var)| match var {
                Var::Unset => format!("{} is not set", NAMES[v]),
                Var::Moved => format!("{} is moved out", NAMES[v]),
                Var::Holds { slot, .. } => format!("{} holds {}", NAMES[v], ADDRESSES[*slot]),
            })
            .collect();
        format!(
            "With {}, {}; {}. {} {}",
            if self.safe {
                "the safe wrapper"
            } else {
                "raw pointers"
            },
            listed(&vars),
            self.counts(),
            self.verdict_line(),
            self.said
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |want: &str, is: bool| (want == "1") == is;
        all_wanted(goal, |key, want| match key {
            "safe" => flag(want, self.safe),
            "made" => want.parse() == Ok(self.made),
            "freed" => want.parse() == Ok(self.freed),
            "live" => want.parse() == Ok(self.live()),
            "ended" => flag(want, self.ended),
            "clean" => flag(want, self.clean()),
            "faults" => want.parse() == Ok(self.slips.len()),
            "fault" => self.slips.iter().any(|s| s.key() == want),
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

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The kinds a string of letters names.
    fn kinds(letters: &str) -> Vec<Kind> {
        letters
            .chars()
            .map(|c| {
                Kind::ALL
                    .into_iter()
                    .find(|k| k.letter() == c)
                    .expect("a kind's letter")
            })
            .collect()
    }

    /// Where the arguments of a call go, as the figure's rows say it.
    fn places(abi: Abi, ret: Ret, letters: &str) -> Vec<String> {
        assign(abi, ret, &kinds(letters))
            .places
            .iter()
            .map(|p| p.short(abi))
            .collect()
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.ffi.{key}");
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

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("rust.ffi.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = ffi();
        assert_eq!(lesson.id, "rust.ffi");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        assert!((8..=10).contains(&lesson.questions().count()));
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && numbers >= 3);
        // Never more than two text steps in a row, and a figure is
        // followed by a question.
        let mut texts = 0;
        for (i, step) in lesson.steps.iter().enumerate() {
            texts = if matches!(step, Step::Text { .. }) {
                texts + 1
            } else {
                0
            };
            assert!(texts <= 2, "three texts in a row at step {i}");
            if matches!(step, Step::Figure { .. }) {
                assert!(matches!(lesson.steps.get(i + 1), Some(Step::Question(_))));
            }
        }
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson ends with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        // No em dashes and no combining marks anywhere in it.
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
                        all.push_str(&options.concat());
                    }
                }
            }
        }
        assert!(all.len() > 10_000);
        assert!(!all.contains('\u{2014}'));
        assert!(!all.chars().any(|c| ('\u{300}'..='\u{36f}').contains(&c)));
        for spec in lesson.steps.iter().filter_map(|s| match s {
            Step::Figure { figure, .. } => Some(figure),
            Step::Question(q) => q.figure.as_ref(),
            _ => None,
        }) {
            assert!(spec.id.starts_with("ffi-"), "{}", spec.id);
        }
    }

    /// Each line is what compiled code does. On AArch64, gcc 15 with -O2
    /// on this machine; on x86-64, rustc 1.99 emitting assembly for
    /// `x86_64-unknown-linux-gnu`. The functions returned one argument,
    /// so the register it was read from shows where it travelled.
    #[test]
    fn arguments_go_where_compiled_code_looks_for_them() {
        let none = Ret::Nothing;
        // scale(double *, size_t, double): x0, x1, d0.
        assert_eq!(places(Abi::Arm, none, "pld"), ["x0", "x1", "d0"]);
        assert_eq!(places(Abi::X86, none, "pld"), ["rdi", "rsi", "xmm0"]);
        // f(long, double, long, long): the last is the third integer.
        assert_eq!(places(Abi::Arm, none, "ldll")[3], "x2");
        assert_eq!(places(Abi::X86, none, "ldll")[3], "rdx");
        assert_eq!(places(Abi::X86, none, "ldl")[2], "rsi");
        assert_eq!(places(Abi::X86, none, "dld")[2], "xmm1");
        // Nine longs: the ninth is at [sp] on AArch64; on x86-64 the
        // sixth is in r9 and the seventh and eighth on the stack.
        assert_eq!(places(Abi::Arm, none, "lllllllll")[8], "stack+0");
        assert_eq!(places(Abi::Arm, none, "lllllll")[6], "x6");
        assert_eq!(places(Abi::X86, none, "llllll")[5], "r9");
        assert_eq!(places(Abi::X86, none, "lllllll")[6], "stack+0");
        assert_eq!(places(Abi::X86, none, "llllllll")[7], "stack+8");
        // A 16-byte struct takes two registers, and the next argument
        // the one after them.
        assert_eq!(places(Abi::Arm, none, "lsl"), ["x0", "x1 x2", "x3"]);
        assert_eq!(places(Abi::X86, none, "lsl"), ["rdi", "rsi rdx", "rcx"]);
        // It is never split. AArch64, seven longs first: the struct is at
        // [sp] and the long after it at [sp, 16], not in x7.
        assert_eq!(
            places(Abi::Arm, none, "lllllllsl")[7..],
            ["stack+0", "stack+16"]
        );
        // x86-64, five longs first: the struct is on the stack, and the
        // long after it still gets r9; one more goes after the struct.
        assert_eq!(
            places(Abi::X86, none, "lllllsll")[5..],
            ["stack+0", "r9", "stack+16"]
        );
        // A 24-byte struct: AArch64 passes the address of a copy, x86-64
        // puts the struct on the stack and uses no register for it.
        assert_eq!(places(Abi::Arm, none, "bl"), ["&copy: x0", "x1"]);
        assert_eq!(places(Abi::X86, none, "bl"), ["stack+0", "rdi"]);
        // A 24-byte result: x8 on AArch64 leaves the arguments alone;
        // on x86-64 its address takes rdi.
        assert_eq!(places(Abi::Arm, Ret::Big, "l"), ["x0"]);
        assert_eq!(places(Abi::X86, Ret::Big, "l"), ["rsi"]);
        assert!(assign(Abi::X86, Ret::Big, &[]).hidden);
        assert!(!assign(Abi::Arm, Ret::Big, &[]).hidden);
    }

    #[test]
    fn the_stack_is_counted_in_bytes() {
        // Both have eight floating-point registers.
        for abi in Abi::ALL {
            let nine = assign(abi, Ret::Nothing, &kinds("ddddddddd"));
            assert_eq!(nine.places[7], Place::Float(7));
            assert_eq!(
                nine.places[8],
                Place::Stack {
                    offset: 0,
                    bytes: 8
                }
            );
            assert_eq!(nine.stack, 8);
        }
        let big = assign(Abi::X86, Ret::Nothing, &kinds("bsl"));
        assert_eq!(big.stack, 24);
        assert_eq!(big.places[1], Place::Int { first: 0, count: 2 });
        // With the registers full, AArch64 puts a copy's address on the
        // stack: 8 bytes, not 24.
        let full = assign(Abi::Arm, Ret::Nothing, &kinds("llllllllb"));
        assert_eq!(full.places[8], Place::CopyStack { offset: 0 });
        assert_eq!(full.stack, 8);
    }

    #[test]
    fn the_call_figure_starts_as_scale_and_can_be_rebuilt() {
        let mut call = Call::new(&fig("ffi-call"));
        assert!(call.reached("abi=arm&args=3&stack=0&first=x0&ret=none"));
        let drawn = call.draw();
        for text in ["x0", "x7", "d0", "arg 3", "1 double *", "returns nothing"] {
            assert!(drawn.contains(text), "{text}");
        }
        assert!(call.readout().contains("argument 3 in d0"));
        call.act(&choose("abi", 1));
        let drawn = call.draw();
        for text in ["rdi", "r9", "xmm0", "xmm7"] {
            assert!(drawn.contains(text), "{text}");
        }
        assert!(!drawn.contains(">x0<"));
        assert!(
            call.readout()
                .contains("On x86-64 System V, void f(double *, long, double)")
        );
        // The hidden pointer moves every integer argument over by one.
        assert!(call.reached("first=rdi"));
        call.act(&choose("ret", 3));
        assert!(call.reached("first=rsi&ret=big"));
        assert!(call.draw().contains("&amp;result"));
        // Pressing an argument goes round the kinds.
        for kind in ["Pair", "Big", "long", "double", "double *"] {
            call.act(&hit("arg:0"));
            assert!(call.draw().contains(&format!("1 {kind}")), "{kind}");
        }
        // Never more than nine arguments, never fewer than none.
        for _ in 0..20 {
            call.act(&press("add"));
        }
        assert!(call.reached("args=9"));
        for _ in 0..20 {
            call.act(&press("remove"));
        }
        assert!(call.reached("args=0"));
        assert!(call.draw().contains("no arguments"));
        assert!(call.readout().contains("takes no arguments"));
    }

    #[test]
    fn a_seventh_integer_spills_on_x86_only() {
        let lesson = ffi();
        let (mut call, goal) = goal(&lesson, "spill");
        assert!(!call.reached(&goal));
        call.act(&press("add"));
        assert!(call.reached(&goal));
        assert!(
            call.readout()
                .contains("argument 7 on the stack (8 bytes at +0)")
        );
        // An eighth still fits AArch64; a ninth does not.
        call.act(&press("add"));
        assert!(call.reached(&goal));
        call.act(&press("add"));
        assert!(!call.reached(&goal));
        // The other way the explanation names: five integers and a Pair.
        let (mut call, goal) = goal_of("spill");
        for _ in 0..3 {
            call.act(&hit("arg:5"));
        }
        assert!(call.draw().contains("6 Pair"));
        assert!(call.reached(&goal));
        assert!(
            call.readout()
                .contains("argument 6 on the stack (16 bytes at +0)")
        );
        // Four integers and a Pair fit the six registers.
        call.act(&press("remove"));
        call.act(&press("remove"));
        call.act(&press("add"));
        for _ in 0..3 {
            call.act(&hit("arg:4"));
        }
        assert!(call.draw().contains("r8 r9"));
        assert!(!call.reached(&goal));
    }

    fn goal_of(key: &str) -> (Box<dyn Figure>, String) {
        goal(&ffi(), key)
    }

    #[test]
    fn the_register_question_agrees_with_the_model() {
        let lesson = ffi();
        let third = lesson
            .questions()
            .find(|q| q.id == "rust.ffi.third")
            .expect("the question");
        let Answer::Word { accepted } = &third.answer else {
            panic!("a word");
        };
        assert_eq!(accepted[0], places(Abi::Arm, Ret::Nothing, "ldll")[3]);
        assert!(
            third
                .explain
                .contains(&format!("`{}`:", places(Abi::X86, Ret::Nothing, "ldll")[3]))
        );
    }

    /// The sizes the lesson asks for, from the compiler and by hand.
    #[test]
    fn the_numbers_asked_are_right() {
        #[repr(C)]
        struct Hit {
            kind: u8,
            score: f64,
            id: u32,
        }
        struct Reordered {
            kind: u8,
            score: f64,
            id: u32,
        }
        let (c, rust) = (
            Hit {
                kind: 1,
                score: 2.0,
                id: 3,
            },
            Reordered {
                kind: 1,
                score: 2.0,
                id: 3,
            },
        );
        assert!(c.kind == rust.kind && c.score == rust.score && c.id == rust.id);
        let lesson = ffi();
        if align_of::<f64>() == 8 {
            assert_eq!(asked(&lesson, "hit"), size_of::<Hit>() as f64);
            assert_eq!(std::mem::offset_of!(Hit, id), 16);
            assert_eq!(size_of::<Reordered>(), 16);
        }
        // CString::new allocates the text's bytes and one for the NUL.
        let euro = "\u{20ac} 9,95";
        assert_eq!(euro.chars().count(), 6);
        assert_eq!(euro.len(), 8);
        assert_eq!(asked(&lesson, "euro"), (euro.len() + 1) as f64);
        let made = std::ffi::CString::new(euro).expect("no NUL inside");
        assert_eq!(made.as_bytes_with_nul().len(), 9);
        // And refuses a NUL inside, with the message the lesson quotes.
        assert_eq!(
            format!("{:?}", std::ffi::CString::new("a\0b")),
            "Err(NulError(1, [97, 0, 98]))"
        );
        // Element [2, 1] with strides (24, 8); the strides themselves
        // are those of three 8-byte values to a row.
        let strides = (3 * size_of::<f64>(), size_of::<f64>());
        assert_eq!(strides, (24, 8));
        assert_eq!(asked(&lesson, "stride"), (2 * strides.0 + strides.1) as f64);
    }

    /// A string figure with `text`, made by `origin`.
    fn strings(text: &str, origin: &str) -> Strings {
        Strings::new(&fig("ffi-string").set("text", text).set("origin", origin))
    }

    fn ops(figure: &mut dyn Figure, keys: &[&str]) {
        for key in keys {
            if *key == "end" {
                figure.act(&press("end"));
            } else {
                figure.act(&hit(&format!("op:{key}")));
            }
        }
    }

    #[test]
    fn a_c_string_is_the_bytes_and_a_nul() {
        for (text, bytes) in [("data", 5), ("cafe", 6), ("euro", 9)] {
            let mut s = strings(text, "rust");
            assert!(s.reached("verdict=running&refused=0"));
            ops(&mut s, &["new"]);
            assert!(s.reached(&format!("bytes={bytes}")), "{text}");
            assert_eq!(s.allocations, 2, "the String and the C string");
            let drawn = s.draw();
            assert!(drawn.contains("NUL") && drawn.contains(">00<"));
            assert!(drawn.contains(&format!("C string: {bytes} bytes from Rust")));
        }
        // The bytes are UTF-8: é is C3 A9.
        let mut s = strings("cafe", "rust");
        let drawn = s.draw();
        assert!(drawn.contains(">C3<") && drawn.contains(">A9<"));
        assert!(drawn.contains("len 5") && drawn.contains("cap 5"));
        ops(&mut s, &["new", "lend", "read"]);
        assert_eq!(s.read, Some(5));
        assert!(s.said.contains("strlen walked 5 bytes"));
    }

    #[test]
    fn a_nul_inside_is_refused_by_rust_and_ends_the_text_for_c() {
        let mut s = strings("nul", "rust");
        assert!(s.draw().contains("a\\0b"));
        ops(&mut s, &["new"]);
        assert!(s.reached("refused=1&verdict=running"));
        assert!(s.block.is_none());
        assert!(s.said.contains("NUL at position 1"));
        assert!(s.draw().contains("refused"));
        ops(&mut s, &["end"]);
        assert!(
            s.reached("verdict=clean"),
            "nothing was made, nothing leaks"
        );
        // C sees one byte.
        let mut c = strings("nul", "c");
        ops(&mut c, &["new", "read"]);
        assert!(c.reached("bytes=2"));
        assert_eq!(c.read, Some(1));
    }

    /// Counted on a real program with a counting allocator: a String,
    /// `CString::new(s.as_str())`, `into_raw`, `strlen`, `from_raw` make
    /// 2 allocations and 2 frees.
    #[test]
    fn the_round_trip_is_two_allocations_and_two_frees() {
        let (mut s, goal) = goal_of("roundtrip");
        assert!(!s.reached(&goal));
        ops(s.as_mut(), &["new", "give", "read", "retake"]);
        assert!(!s.reached(&goal), "the program has not ended");
        ops(s.as_mut(), &["end"]);
        assert!(s.reached(&goal));
        assert!(s.readout().contains("Clean: 2 allocations and 2 frees"));
        // Lending works too, and is clean, but it is not giving.
        let mut lent = strings("cafe", "rust");
        ops(&mut lent, &["new", "lend", "read", "end"]);
        assert!(lent.reached("verdict=clean&gave=0&read=1"));
        assert_eq!((lent.allocations, lent.frees), (2, 2));
        assert!(!lent.reached(&goal));
    }

    #[test]
    fn each_wrong_order_has_its_name() {
        // Given away and never taken back.
        let mut s = strings("cafe", "rust");
        ops(&mut s, &["new", "give", "read", "end"]);
        assert!(s.reached("verdict=leak&fault=leak"));
        assert!(s.said.contains("6 bytes never freed"));
        // Freed by C.
        let mut s = strings("cafe", "rust");
        ops(&mut s, &["new", "give", "free"]);
        assert!(s.reached("verdict=ub&fault=mismatch"));
        assert!(
            s.said
                .contains("C's allocator a block that Rust's allocator made")
        );
        ops(&mut s, &["end"]);
        assert!(s.reached("verdict=ub"), "ending does not undo it");
        // The temporary: lent, dropped, then read.
        let mut s = strings("cafe", "rust");
        ops(&mut s, &["new", "lend", "drop"]);
        assert!(s.reached("verdict=running"));
        ops(&mut s, &["read"]);
        assert!(s.reached("verdict=ub&fault=dangling&read=0"));
        // Lent, and then taken as if it had been given: c frees it again.
        let mut s = strings("cafe", "rust");
        ops(&mut s, &["new", "lend", "retake"]);
        assert!(s.reached("verdict=running"));
        ops(&mut s, &["end"]);
        assert!(s.reached("verdict=ub&fault=double"));
        // Taken back twice.
        let mut s = strings("data", "rust");
        ops(&mut s, &["new", "give", "retake", "retake"]);
        assert!(s.reached("fault=double"));
        assert!(s.draw().contains("Undefined behaviour: double free<"));
        assert!(s.readout().contains("Undefined behaviour: a double free."));
        ops(&mut s, &["free", "read"]);
        assert!(
            s.draw()
                .contains("Undefined behaviour: double free, +1 more<")
        );
    }

    #[test]
    fn a_string_from_c_is_copied_and_freed_by_c() {
        let (mut s, goal) = goal_of("theirs");
        assert!(!s.reached(&goal));
        assert!(s.draw().contains("p = strdup(text)"));
        ops(s.as_mut(), &["new", "copy", "free"]);
        assert!(!s.reached(&goal));
        ops(s.as_mut(), &["end"]);
        assert!(s.reached(&goal));
        assert!(s.readout().contains("Clean: 2 allocations and 2 frees"));
        // Borrowing alone makes no String.
        let mut s = strings("cafe", "c");
        ops(&mut s, &["new", "read", "free", "end"]);
        assert!(s.reached("verdict=clean&copied=0"));
        assert_eq!((s.allocations, s.frees), (1, 1));
        assert!(!s.reached(&goal));
        // Freed first, the copy reads freed memory.
        let mut s = strings("cafe", "c");
        ops(&mut s, &["new", "free", "copy"]);
        assert!(s.reached("fault=dangling&copied=0"));
        // Rust's allocator must not free it.
        let mut s = strings("cafe", "c");
        ops(&mut s, &["new", "copy", "retake", "end"]);
        assert!(s.reached("fault=mismatch&verdict=ub"));
        // Nobody frees it.
        let mut s = strings("cafe", "c");
        ops(&mut s, &["new", "copy", "end"]);
        assert!(s.reached("verdict=leak"));
    }

    #[test]
    fn the_string_figure_only_takes_what_is_enabled() {
        let mut s = strings("cafe", "rust");
        // Nothing to lend, read or free before the C string exists.
        ops(
            &mut s,
            &["lend", "give", "read", "free", "retake", "drop", "copy"],
        );
        assert!(s.reached("verdict=running"));
        assert!(s.block.is_none() && !s.pointer);
        let drawn = s.draw();
        assert_eq!(drawn.matches("data-hit").count(), 1, "only CString::new");
        ops(&mut s, &["new", "new"]);
        assert_eq!(s.allocations, 2);
        // Picking another text or maker starts again.
        s.act(&choose("text", 2));
        assert!(s.block.is_none() && s.reached("text=euro"));
        s.act(&choose("origin", 1));
        assert!(s.reached("origin=c"));
        assert_eq!(s.allocations, 0);
        ops(&mut s, &["new", "end", "free"]);
        assert!(s.reached("verdict=leak&ended=1"), "nothing after the end");
        s.act(&press("reset"));
        assert!(s.reached("verdict=running&ended=0"));
    }

    fn handles(safe: bool) -> Handles {
        Handles::new(&fig("ffi-handle").set("safe", u8::from(safe)))
    }

    fn calls(figure: &mut dyn Figure, keys: &[&str]) {
        for key in keys {
            if *key == "end" {
                figure.act(&press("end"));
            } else {
                figure.act(&hit(&format!("op:{key}")));
            }
        }
    }

    #[test]
    fn two_handles_made_and_freed_are_clean() {
        let mut h = handles(false);
        assert!(h.reached("safe=0&made=0&live=0&ended=0&clean=0"));
        calls(
            &mut h,
            &[
                "new:0", "new:1", "add:0", "add:0", "add:1", "free:0", "free:1",
            ],
        );
        assert!(h.reached("made=2&freed=2&live=0&faults=0&clean=0"));
        calls(&mut h, &["end"]);
        assert!(h.reached("clean=1&ended=1"));
        assert!(h.draw().contains("Clean: every object freed exactly once"));
        assert!(
            h.readout()
                .contains("Clean: every object was freed exactly once.")
        );
        assert!(h.readout().contains("2 made, 2 freed, 0 live"));
    }

    /// As glibc does for small blocks, checked on this machine: after
    /// `free(p); free(q);` the next two `malloc`s of that size return
    /// `q`, then `p`.
    #[test]
    fn the_block_freed_last_is_handed_out_first() {
        let mut h = handles(false);
        calls(&mut h, &["new:0", "new:1"]);
        assert_eq!(h.vars[0], Var::Holds { slot: 0, id: 1 });
        assert_eq!(h.vars[1], Var::Holds { slot: 1, id: 2 });
        calls(&mut h, &["free:0", "free:1", "new:0"]);
        assert_eq!(h.vars[0], Var::Holds { slot: 1, id: 3 });
        assert!(h.said.contains("the block freed last"));
        calls(&mut h, &["new:1"]);
        assert_eq!(h.vars[1], Var::Holds { slot: 0, id: 4 });
    }

    #[test]
    fn a_stale_pointer_writes_into_the_next_object() {
        let (mut h, goal) = goal_of("stale");
        assert!(!h.reached(&goal));
        calls(h.as_mut(), &["new:0", "free:0"]);
        assert!(h.draw().contains("dangling"));
        calls(h.as_mut(), &["new:1"]);
        assert!(!h.reached(&goal));
        calls(h.as_mut(), &["add:0"]);
        assert!(h.reached(&goal));
        let told = h.readout();
        assert!(told.contains("where b's object #2 now lives"), "{told}");
        assert!(h.draw().contains("object #2 \u{b7} 1 added"));
        // Freeing through it destroys b's object.
        calls(h.as_mut(), &["free:0"]);
        assert!(h.reached("fault=double&live=0"));
        calls(h.as_mut(), &["add:1"]);
        assert!(h.reached("fault=uaf"));
    }

    #[test]
    fn each_handle_mistake_has_its_name() {
        // A write into a freed block.
        let mut h = handles(false);
        calls(&mut h, &["new:0", "free:0", "add:0"]);
        assert!(h.reached("fault=uaf&faults=1"));
        // A second free.
        let mut h = handles(false);
        calls(&mut h, &["new:0", "free:0", "free:0"]);
        assert!(h.reached("fault=double&freed=1"));
        assert!(h.draw().contains("Undefined behaviour: double free<"));
        assert!(h.readout().contains("Undefined behaviour: a double free."));
        // Never freed.
        let mut h = handles(false);
        calls(&mut h, &["new:0", "add:0", "end"]);
        assert!(h.reached("fault=leak&live=1&clean=0"));
        assert!(h.said.contains("1 object never freed, 16 bytes each"));
        // The only pointer overwritten.
        let mut h = handles(false);
        calls(&mut h, &["new:0", "new:0"]);
        assert!(h.reached("fault=leak&live=2"));
        assert!(h.said.contains("Object #1 lost its only pointer"));
        // With every block taken there is nothing to hand out.
        calls(&mut h, &["new:0", "new:0", "new:1"]);
        assert!(h.reached("made=3&live=3"));
        // Nothing can be used before it is made.
        let mut h = handles(false);
        calls(&mut h, &["add:0", "free:1", "add:7", "bogus:0"]);
        assert!(h.reached("made=0&faults=0"));
    }

    /// Every sequence of six presses on the wrapper: nothing goes wrong,
    /// and nothing is left when the scope ends.
    #[test]
    fn the_wrapper_cannot_be_pressed_wrong() {
        const PRESSES: [&str; 6] = ["new:0", "add:0", "free:0", "new:1", "add:1", "free:1"];
        let count = PRESSES.len().pow(6);
        for mut n in 0..count {
            let mut h = handles(true);
            for _ in 0..6 {
                calls(&mut h, &[PRESSES[n % PRESSES.len()]]);
                n /= PRESSES.len();
                assert!(h.slips.is_empty());
            }
            calls(&mut h, &["end"]);
            assert!(h.clean(), "{}", h.readout());
            assert_eq!(h.made, h.freed);
        }
    }

    #[test]
    fn the_wrapper_drops_by_itself() {
        let mut h = handles(true);
        assert!(h.reached("safe=1"));
        assert!(h.draw().contains("a = Tally::new()"));
        calls(&mut h, &["new:0", "add:0", "free:0"]);
        assert_eq!(h.vars[0], Var::Moved);
        assert!(h.said.contains("E0382"));
        // A moved value's calls are not there to press.
        let drawn = h.draw();
        assert!(drawn.contains("a: moved out"));
        assert!(!drawn.contains(r#"data-hit="op:add:0""#));
        assert!(!drawn.contains(r#"data-hit="op:free:0""#));
        calls(&mut h, &["add:0", "free:0"]);
        assert!(h.reached("faults=0&freed=1"));
        // Assigning again drops the old value.
        calls(&mut h, &["new:1", "new:1"]);
        assert!(h.reached("made=3&freed=2&live=1"));
        assert!(h.said.contains("dropped the old value of b"));
        // The end of the scope frees what is left.
        calls(&mut h, &["new:0", "end"]);
        assert!(h.reached("clean=1&made=4&freed=4"));
        assert!(h.said.contains("dropped 2 values"));
        // The toggle starts again, as raw pointers.
        h.act(&press("safe"));
        assert!(h.reached("safe=0&made=0&ended=0"));
        assert!(h.draw().contains("a = tally_new()"));
    }

    /// Where each text of a drawing starts and ends, by a generous guess
    /// at its width: 0.6 of the font size for each monospace or bold
    /// character, 0.55 for the rest.
    fn text_spans(drawn: &str) -> Vec<(f64, f64, String)> {
        let mut out = Vec::new();
        for piece in drawn.split("<text x=\"").skip(1) {
            let (x, rest) = piece.split_once('"').expect("an x");
            let (_, rest) = rest.split_once("class=\"").expect("a class");
            let (class, rest) = rest.split_once("\">").expect("the class ends");
            let (text, _) = rest.split_once("</text>").expect("the text ends");
            let text = text
                .replace("&amp;", "&")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"");
            let size = if class.contains("lf-small") {
                11.0
            } else if class.contains("lf-big") {
                17.0
            } else {
                13.0
            };
            let wide = class.contains("lf-mono") || class.contains("lf-bold");
            let width = text.chars().count() as f64 * size * if wide { 0.6 } else { 0.55 };
            let x: f64 = x.parse().expect("a number");
            let start = if class.contains("lf-mid") {
                x - width / 2.0
            } else if class.contains("lf-end") {
                x - width
            } else {
                x
            };
            assert!(!class.contains("lf-tiny"), "tiny text: {text}");
            out.push((start, start + width, text));
        }
        out
    }

    fn fits(figure: &dyn Figure) {
        let (width, _) = figure.size();
        for (start, end, text) in text_spans(&figure.draw()) {
            assert!(
                start >= 0.0 && end <= f64::from(width),
                "{text:?} runs from {start} to {end}"
            );
        }
    }

    #[test]
    fn no_text_leaves_a_drawing() {
        // The call: every kind in every row, under both ABIs and with
        // each result.
        for abi in 0..2 {
            for ret in 0..4 {
                let mut call = Call::new(&fig("ffi-call").set("args", "lllllllll"));
                call.act(&choose("abi", abi));
                call.act(&choose("ret", ret));
                for _ in 0..Kind::ALL.len() {
                    fits(&call);
                    for arg in 0..9 {
                        call.act(&hit(&format!("arg:{arg}")));
                    }
                }
            }
        }
        // The widest argument row: an address of a copy on the stack must
        // not run into the type's name.
        let call = Call::new(&fig("ffi-call").set("args", "llllllllb"));
        let spans = text_spans(&call.draw());
        let name = spans.iter().find(|s| s.2 == "9 Big").expect("the row");
        let place = spans
            .iter()
            .find(|s| s.2 == "&copy: stack+0")
            .expect("its place");
        assert!(name.1 < place.0, "{name:?} {place:?}");
        // The string and the handles, through right and wrong orders.
        for origin in ["rust", "c"] {
            for text in ["data", "cafe", "euro", "nul"] {
                let mut s = strings(text, origin);
                fits(&s);
                for key in [
                    "new", "lend", "read", "copy", "give", "free", "retake", "drop", "read", "end",
                ] {
                    ops(&mut s, &[key]);
                    fits(&s);
                }
            }
        }
        for safe in [false, true] {
            let mut h = handles(safe);
            fits(&h);
            for key in [
                "new:0", "free:0", "new:1", "add:0", "free:0", "add:1", "new:0", "new:0", "end",
            ] {
                calls(&mut h, &[key]);
                fits(&h);
            }
        }
    }

    #[test]
    fn long_sentences_are_drawn_on_lines_that_fit() {
        assert_eq!(wrapped("one two three", 7), ["one two", "three"]);
        assert_eq!(listed(&[]), "");
        assert_eq!(listed(&["a".into(), "b".into(), "c".into()]), "a, b and c");
        // Every sentence a press can say fits the three lines drawn.
        let mut longest = 0;
        for origin in ["rust", "c"] {
            for text in ["data", "cafe", "euro", "nul"] {
                for order in [
                    &[
                        "new", "lend", "give", "read", "drop", "retake", "free", "end",
                    ][..],
                    &[
                        "new", "copy", "read", "free", "free", "retake", "copy", "end",
                    ],
                    &["new", "give", "free", "read", "end"],
                    &["new", "end"],
                ] {
                    let mut s = strings(text, origin);
                    longest = longest.max(wrapped(&s.said, LINE).len());
                    for key in order {
                        ops(&mut s, &[*key]);
                        longest = longest.max(wrapped(&s.said, LINE).len());
                    }
                }
            }
        }
        for safe in [false, true] {
            for order in [
                &[
                    "new:0", "free:0", "new:1", "add:0", "free:0", "free:0", "add:1", "end",
                ][..],
                &["new:0", "new:0", "add:0", "free:0", "add:0", "end"],
                &["new:0", "new:1", "end"],
            ] {
                let mut h = handles(safe);
                for key in order {
                    calls(&mut h, &[*key]);
                    longest = longest.max(wrapped(&h.said, LINE).len());
                }
            }
        }
        assert!(longest <= 3, "{longest} lines");
    }
}
