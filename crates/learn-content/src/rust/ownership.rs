//! Lesson 1: ownership and borrowing as a model of memory.
//!
//! Its figures: a program stepped over its stack and heap, borrows drawn as
//! bars over the lines they live for, a vector that grows under a
//! reference, and the counts of an `Rc`.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{Action, Control, Figure, Svg, all_wanted, button, counted, pick, toggle};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![ownership()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "own-moves" => Box::new(Moves::new(spec)),
        "own-borrows" => Box::new(Borrows::new(spec)),
        "own-vec" => Box::new(Growth::new(spec)),
        "own-rc" => Box::new(Counts::new(spec)),
        _ => return None,
    })
}

fn ownership() -> Lesson {
    Lesson::new("rust", "ownership", "Ownership is a model of memory", 20)
        .summary("Say for any line of Rust who owns each value, what a move copies, when memory is freed, and why the borrow checker refuses what it refuses.")
        .text(
            "Every program that puts data on the heap has to answer one question: **who frees this memory, and when?**

- In **C** you do, by hand. Free too early and some pointer still reads the block (**use after free**); free twice (**double free**) and the allocator's own records are corrupted; never free and the program **leaks**. Microsoft has reported that about 70% of the vulnerabilities it fixes each year are memory-safety bugs, and the Chromium project about 70% of its high-severity security bugs: these, together with reads and writes past the end of a block.
- In **Python** the runtime does. Every object carries a reference count that is adjusted on every assignment, and a garbage collector looks for cycles. It is safe, and it is paid for while the program runs.
- In **Rust** the compiler does. **Every value has exactly one owner**: a variable, or a field of another value. When the owner goes out of scope the value is **dropped** on that line and its memory is freed. There is no count and no collector: where each free goes is decided at compile time.

The example throughout is a `String`. On the stack it is a **header** of three 8-byte words, 24 bytes: a pointer, a length and a capacity. The text itself is a block on the heap, which the pointer leads to.",
        )
        .text(
            r#"What should `let b = a;` do when `a` is a `String`? If it copied the header and left both names usable, two owners would each free the same block: a double free. If it copied the heap bytes as well, every assignment would cost an allocation. Rust does neither. Assignment is a **move**: the 24 bytes of the header are copied into `b`, the heap block is not touched, and `a` stops being usable.

```rust
fn main() {
    let a = String::from("hello");
    let b = a;
    println!("{a} {b}");
}
```

```
error[E0382]: borrow of moved value: `a`
 --> src/main.rs:4:16
  |
2 |     let a = String::from("hello");
  |         - move occurs because `a` has type `String`, which does not implement the `Copy` trait
3 |     let b = a;
  |             - value moved here
4 |     println!("{a} {b}");
  |                ^ value borrowed here after move
```

The move costs nothing at run time beyond those 24 bytes: that `a` is dead is a fact the compiler keeps, not a flag in memory. In Python `b = a` gives one object two names and a count of 2. Rust keeps no count, so it allows one name."#,
        )
        .figure(
            fig("own-moves"),
            "Step through `let b = a` and watch what is copied and what is not. Then pick the other programs, and before each step say which heap block will be freed, and on which line.",
        )
        .number(
            "movebytes",
            "A `String` holds 1 MB of text: 1 000 000 bytes on the heap. `let b = a;` moves it. How many bytes are copied?",
            24.0,
            "bytes",
            "Only the header moves: pointer, length and capacity, 3 × 8 = 24 bytes, whatever the length. The megabyte stays where it is and `b`'s pointer leads to it. Passing the string to a function or returning it from one costs the same 24 bytes. To copy the megabyte you must write `.clone()`, and then you can see it in the source.",
        )
        .hint("What does the figure say was copied on the heap when `b` took over from `a`?")
        .text(
            "Three more cases follow from the same rule.

**`Copy`**. For some types the bytes on the stack are the whole value: integers, floats, `bool`, `char`, shared references, and tuples or arrays of those. They are marked `Copy`: assignment copies the bytes and the old name stays usable, because there is nothing that could be freed twice. A type that owns a heap block, or has any clean-up of its own, cannot be `Copy`.

**`Clone`**. A second, independent value is made by asking for one: `a.clone()`. For a `String` that is a new heap block and a copy of every byte. Rust never does this behind your back, so each `.clone()` in a source file is an allocation you can see.

**Functions**. Passing an argument is an assignment to the parameter, and returning is an assignment to the caller's variable. So `count(a)` moves `a` into the function, which then owns it and drops it at its closing brace. A function that builds a `String` and returns it moves the header out to the caller, with no copy of the text.",
        )
        .number(
            "allocs",
            r#"How many heap allocations does this program make? Work it out, then step the figure to check.

```rust
fn main() {
    let a = String::from("hello");
    let b = a.clone();
    let c = b;
    let n = count(c);
    let m = a.len();
}

fn count(s: String) -> usize {
    s.len()
}
```"#,
            2.0,
            "allocations",
            "Two: `String::from` and `.clone()`. `let c = b` and the call `count(c)` are moves of a 24-byte header, and `len()` gives a plain integer. Each block is freed exactly once, by whoever owns it at the end: the clone inside `count`, when `s` goes out of scope, and the original at the end of `main`. Two allocations, two frees, no leak, and no line of the program says `free`.

(Counted with an allocator that counts, on a build without optimisation. An optimising build may remove an allocation it can prove nobody needs.)",
        )
        .with(fig("own-moves").set("program", "mix"))
        .hint("Go line by line: does this line need a new heap block, or does it only hand an existing header to another name?")
        .text(
            "The free at the end of a scope is one case of something general. When an owner goes out of scope the compiler calls the value's **`drop`**, and a type says what that does by implementing the `Drop` trait. Locals are dropped in **reverse order of declaration**, because a later one may hold a reference to an earlier one. A variable that was moved from is not dropped: its value has another owner now.

So anything that must be given back can be tied to an owner:

- a `String`, a `Vec` or a `Box` frees its memory;
- a `std::fs::File` closes its file descriptor;
- a `MutexGuard` unlocks its mutex.

C++ named this **RAII**. Python needs `with open(path) as f:` to make the same promise, because nothing else says when an object dies. In Rust every pair of braces is a `with` block. To end a value early, move it into `drop(x)`: a function of the standard library with an empty body. It takes ownership, and its parameter goes out of scope.",
        )
        .order(
            "drops",
            r#"`Noisy` prints a line when it is dropped. Put the five lines this program prints in order.

```rust
struct Noisy(&'static str);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

fn main() {
    let _a = Noisy("a");
    let b = Noisy("b");
    {
        let _c = Noisy("c");
        println!("inner");
    }
    drop(b);
    println!("end");
}
```"#,
            &["inner", "drop c", "drop b", "end", "drop a"],
            "`_c` belongs to the inner block, so it is dropped at that block's closing brace, after `inner` was printed. `drop(b)` moves `b` into a function that ends at once, so `b` is dropped there, before `end`. `_a` lives to the end of `main` and goes last. `b` is not dropped a second time at the end: it was moved from. Swap the `Noisy` for a file or a lock and you have read, from the braces alone, when the file is closed and for how long the lock is held.",
        )
        .hint("Each value is dropped where its owner's scope ends. `drop(b)` is an ordinary call that takes ownership of `b`.")
        .text(
            "Moving a value into every function that wants to look at it, and back out again, would be unbearable. So a value can be lent. A **reference** is a pointer to a value that someone else owns: 8 bytes for most types, and it frees nothing when it goes. Making one is called **borrowing**.

- `&T` is a **shared** reference: you may read through it. Any number may exist at once.
- `&mut T` is an **exclusive** reference: you may read and write through it, and while it is alive nothing else may touch the value, not even its owner.

The whole borrow checker is two rules:

1. At any point a value has either any number of `&T` or exactly one `&mut T`, never both.
2. No reference outlives the value it points to.

\"At any point\" is exact. A borrow lasts from the line that makes it to the **last line that uses it**, not to the end of the block. The compiler works that stretch out for every reference, and then looks for two that overlap and conflict. The figure does the same.",
        )
        .figure(
            fig("own-borrows"),
            "Each bar is a borrow, from the line that makes it to its last use. Two shared borrows overlap and nothing is wrong. Now move `v.push(4);` up one line and read the error. Then comment out the `println!` under it, and say why the error has gone.",
        )
        .goal(
            "compiles",
            "This program does not compile: `v.push(4)` needs `v` to itself while `last`, which is exclusive too, is still alive. Make it compile with every line switched on.",
            fig("own-borrows").set("program", "mut"),
            "ok=1&off=0",
            "Move `*last += 10;` above the push (or the push below it). `last` is then used for the last time on line 3, its borrow ends there, and the push on line 4 has `v` to itself. Nothing was added: no clone, no extra braces. The two exclusive borrows no longer overlap, and that is all the compiler asked.

The error, E0499, was protecting something real. `push` may move the vector's elements to another block, and `last` would then point into freed memory. Commenting the push out compiles as well, which is why the goal asks for every line.",
        )
        .hint("A borrow ends at its last use. Which line is the last use of `last`, and where is it now?")
        .text(
            r#"Here is the bug that rule 1 exists to stop. A `Vec` is a header like a `String`'s: pointer, length, capacity. `push` writes into spare capacity when there is some. When the length equals the capacity it first **reallocates**: it asks the allocator for twice the room, and unless the allocator can stretch the block where it stands, the elements are copied to a new block and the old one is freed.

Now hold a reference to an element across a `push`:

```rust
fn main() {
    let mut v = vec![1, 2, 3];
    let first = &v[0];
    v.push(4);
    println!("{first}");
}
```

- **C++** compiles the same lines with `std::vector` and `push_back`. `first` then points into a freed block, and reading it is undefined behaviour: often the old value, sometimes garbage, now and then a security hole.
- **Python** has no such bug, at a price. A list holds pointers to separately allocated objects, each with its count; `first = v[0]` copies one of those pointers and adds 1 to the object's count. Nothing ever points into the list's own buffer.
- **Rust** refuses to compile it:

```
error[E0502]: cannot borrow `v` as mutable because it is also borrowed as immutable
 --> src/main.rs:4:5
  |
3 |     let first = &v[0];
  |                  - immutable borrow occurs here
4 |     v.push(4);
  |     ^^^^^^^^^ mutable borrow occurs here
5 |     println!("{first}");
  |                ----- immutable borrow later used here
```

Three lines, three labels: where the shared borrow starts, where the exclusive one is needed, and the later use that keeps the first one alive. Every borrow error has this shape."#,
        )
        .figure(
            fig("own-vec"),
            "The same program with the check switched off, as C++ would run it. The figure always shows the case where the block has to move. Push five times and watch the fifth. Then take the reference and push until it dangles.",
        )
        .goal(
            "dangle",
            "This vector holds 3 elements and has room for 4. Take the reference `first`, and make it dangle with the very next push.",
            fig("own-vec").set("len", 3).set("cap", 4),
            "dangling=1&since=1",
            "Push once before taking the reference, so that the length equals the capacity: 4 of 4. The next push finds no room, moves the four elements to a block of 8 and frees the old block, with `first` still pointing into it.

Had you taken the reference straight away, the next push would have been harmless. That is the trap: the same two lines are fine or fatal depending on a number that exists only while the program runs. The compiler cannot know the capacity, so it refuses every `push` while `first` is alive. Switch the borrow checker on in the figure and try.",
        )
        .hint("A push moves the block only when the length equals the capacity. Releasing the reference and taking it again starts the count of pushes afresh.")
        .number(
            "copied",
            "An empty `Vec<u64>` gets room for 4 elements on its first push and doubles its capacity each time it is full: 4, 8, 16 and so on. You push 100 elements, and every reallocation has to move the block. How many elements do the reallocations copy in total?",
            f64::from(u32::try_from(growth(100).1).unwrap_or(0)),
            "elements",
            "The block is full at 4, 8, 16, 32 and 64 elements, and each time all of them are copied: 4 + 8 + 16 + 32 + 64 = 124. The capacity ends at 128. So 100 pushes cost 124 extra copies, about one each. Doubling keeps that total below twice the final length however long the vector grows, which is why `push` is called constant time on average. If you know the size beforehand, `Vec::with_capacity(100)` allocates once and copies nothing.

(Room for 4 is what today's standard library chooses for elements of this size; its documentation promises no particular growth. Where the allocator can stretch a block in place, that growth copies nothing, so 124 is the most it can be.)",
        )
        .with(fig("own-vec"))
        .hint("List the lengths at which the block is full. Each of those moves copies that many elements.")
        .text(
            "That one pair of rules removes four families of bugs at once. None of them needs a rule of its own.

- **Use after free.** A value cannot be dropped or moved while a borrow of it is alive (E0505), and a reference cannot leave the scope of its owner (E0597).
- **Double free.** One owner means one `drop`, and a variable that was moved from is not dropped.
- **Iterator invalidation.** `for x in &v { v.push(*x); }` is E0502 again: the loop holds a shared borrow of `v` until it ends, and `push` needs an exclusive one. Python finds this while the program runs, and only for some types: a `dict` raises `RuntimeError: dictionary changed size during iteration`, and a list says nothing: appending inside the loop simply never ends.
- **Data races.** Two threads that touch one value, with at least one of them writing, would need a `&mut` in one thread and some reference in another. Rule 1 makes no exception for threads. The threads lesson builds on this.

What the rules do not remove: leaks, deadlocks and plain wrong logic. An index out of range is caught while the program runs, by a check that stops it with a panic before any wrong memory is read.",
        )
        .text(
            "The stretch of code a reference is alive for is its **lifetime**: the bars you moved a moment ago. They end at the last use and not at the closing brace, which is called **non-lexical lifetimes** and has been so since Rust 1.31 in 2018. Older tutorials that wrap borrows in extra braces were written before it.

Inside one function the compiler sees every line, and you never write a lifetime. Across a call it looks only at the **signature**, so the signature must say which input a returned reference borrows from. Three **elision** rules fill that in for most functions: each reference parameter gets a lifetime of its own; if there is exactly one, the result gets it; and if one parameter is `&self` or `&mut self`, the result gets that one's.

When the rules do not decide, you name the lifetime:

```rust
fn longest<'a>(a: &'a str, b: &'a str) -> &'a str {
    if a.len() >= b.len() { a } else { b }
}
```

Read `'a` as: the result may be used only while both `a` and `b` are still alive. Without it the compiler stops with `error[E0106]: missing lifetime specifier`, and explains that the signature \"does not say whether it is borrowed from `a` or `b`\". An annotation never makes anything live longer. It is a promise, and the compiler checks it at every call.

One lifetime has a name of its own: **`'static`**, the whole run of the program. A string literal is a `&'static str`, because its bytes are part of the executable file.",
        )
        .multi(
            "elision",
            "Tick every signature the compiler accepts as it is written, with no lifetime named.",
            &[
                "`fn first_word(s: &str) -> &str`",
                "`fn name(&self) -> &str` (a method)",
                "`fn longest(a: &str, b: &str) -> &str`",
                "`fn total(a: &str, b: &str) -> usize`",
                "`fn greeting() -> &str`",
            ],
            &[0, 1, 3],
            "`first_word` has one reference coming in, so the result borrows from it. `name` is a method, so the result borrows from `self`. `total` takes two references and returns none, so there is nothing to tie together.

`longest` has two inputs and the rules cannot choose between them: E0106. `greeting` has none at all, so there is nothing its result could borrow from. It compiles only as `-> &'static str`, and the compiler's help says so.",
        )
        .hint("For each: how many references come in, and does one go out? The rules need exactly one input lifetime, or a `self`.")
        .text(
            "A tree of single owners covers most programs. Where it does not, the standard library has types that each relax one part of the rule, and say so in the type.

- **`Box<T>`** is one owner with the value on the heap: an 8-byte pointer on the stack (16 bytes for a trait object or a slice, which also carry a vtable pointer or a length). For large values, recursive types and trait objects.
- **`Rc<T>`** is several owners. Its heap block holds a **strong count**, a weak count and the value. `Rc::clone` adds 1 to the strong count and copies nothing else; dropping an `Rc` takes 1 away; at 0 the value is dropped. It is Python's model, asked for one value at a time. **`Arc<T>`** is the same with atomic counts, so it may be shared between threads. `Rc` may not, and the compiler enforces that.
- Two `Rc` that point at each other keep each other's count above 0 for ever: a **cycle** leaks. A **`Weak<T>`** is a pointer that does not own. It counts in the weak count, does not keep the value alive, and `upgrade()` gives `Some(Rc)` while the value exists and `None` afterwards.
- An `Rc` hands out only `&T`, since it cannot know that you are alone. To change shared data you add **`RefCell<T>`**: the borrow rule, checked while the program runs. `borrow()` and `borrow_mut()` keep count, and a second `borrow_mut()` panics with `RefCell already borrowed`. Between threads the same job is done by **`Mutex<T>`**, whose `lock()` waits where `RefCell` panics.

You will meet them as pairs: `Rc<RefCell<T>>` in one thread, `Arc<Mutex<T>>` across several. A PyTorch tensor works the same way: a small handle on storage that is counted, so a view is another handle and no copy.",
        )
        .goal(
            "free",
            "Two nodes on the heap, each with a handle on the stack. Make A point to B and B point back to A, then drop every handle. First try an `Rc` each way and see what is left. Then start again and find the way that frees both blocks.",
            fig("own-rc"),
            "freed=2&forward=rc&back=weak",
            "With an `Rc` each way, dropping the handles leaves each node with a strong count of 1, held by the other. Neither count can reach 0, and no handle is left with which to break the cycle: the memory is leaked until the process ends.

Make the link back a `Weak` and it owns nothing. When `a` goes, A's strong count reaches 0: its value is dropped, and with it its `Rc` to B. When `b` goes, B reaches 0 too. A's block itself is kept until the last `Weak` to it has gone, so that `upgrade()` can answer `None` safely. The pattern is general: ownership points one way, down the tree, and the pointers back up are `Weak`.",
        )
        .hint("One of the two links must not own what it points to. Press a handle in the drawing to drop it.")
        .number(
            "strong",
            r#"What does the last line print?

```rust
use std::rc::Rc;

fn main() {
    let a = Rc::new(String::from("weights"));
    let b = Rc::clone(&a);
    let c = Rc::clone(&b);
    drop(a);
    {
        let d = Rc::clone(&c);
        println!("{}", Rc::strong_count(&d));
    }
    let w = Rc::downgrade(&c);
    println!("{}", Rc::strong_count(&b));
}
```"#,
            2.0,
            "",
            "The count goes 1 (`a`), 2 (`b`), 3 (`c`), back to 2 when `a` is dropped, 3 inside the block (the first `println!` prints 3), and 2 again when `d` goes out of scope at the closing brace. `Rc::downgrade` makes a `Weak`, which adds to the weak count and leaves the strong count alone. So the last line prints 2: `b` and `c`.

It does not matter which handle you ask, nor which was made from which: there is one block, and every handle reads the same count. All this time there was one `String` and one copy of its bytes.",
        )
        .hint("Follow one number through the program: + 1 for each `Rc::clone`, − 1 for each handle that is dropped or goes out of scope. A `Weak` is counted elsewhere.")
        .text(
            "Decide the ownership of a program before you write it, as you would decide a schema. For each piece of data ask two things: **who owns it** (one place, which also decides when it dies) and **who only looks**.

The types spell out the answer:

- `String` owns text. `&str` looks: a pointer and a length, 16 bytes, at all of a `String`, at part of one, or at a literal.
- `Vec<T>` owns elements. `&[T]`, a **slice**, looks at all or part of them, and `&mut [T]` may change elements but cannot grow the vector.

`&v[2..5]` copies no element. It is like a NumPy view, `a[2:5]`, except that a NumPy view keeps its array alive by holding a counted reference to it, while a Rust slice holds nothing and the compiler proves it cannot outlive the vector.

Rules that hold up:

- A parameter borrows (`&str`, `&[T]`) unless the function keeps the value, by storing it or sending it to a thread. Then it takes the value itself, and the caller sees the cost.
- A function that makes a value returns it owned.
- A struct owns its fields (`String`, not `&str`) until a measurement says otherwise.
- Data that several long-lived parts need goes behind an `Arc`. Arrow's Rust implementation keeps each column's bytes in a buffer behind an `Arc`, so slicing a column or handing it to another thread copies a pointer, not the data.
- A graph is one `Vec` that owns every node, with indices for the edges.
- A `.clone()` that quiets the borrow checker is a decision to allocate and copy. That is fine for a path, and not for a batch of a gigabyte.",
        )
        .choice(
            "design",
            "A training loop keeps each batch in a `Vec<f32>`, needs its mean, and goes on using the batch. Which signature should `mean` have?",
            &[
                "`fn mean(xs: Vec<f32>) -> f32`",
                "`fn mean(xs: &Vec<f32>) -> f32`",
                "`fn mean(xs: &[f32]) -> f32`",
                "`fn mean(xs: &mut [f32]) -> f32`",
            ],
            2,
            "`mean` only looks, so it borrows, and it needs the elements and nothing else: `&[f32]`. Call it as `mean(&batch)`, or on half of the batch as `mean(&batch[..n])`.

Taking `Vec<f32>` moves the batch in, and it is freed when `mean` returns: the loop would have to clone every batch to keep it. `&Vec<f32>` works, but it accepts only a whole `Vec`, and neither a part of one nor an array. `&mut [f32]` asks for exclusive access to data it never changes, so nothing else could read the batch during the call.",
        )
        .text(
            "**What you can do now**

- Say what a move copies (the header, 24 bytes for a `String`) and what it leaves alone, and count the allocations and frees of a function by reading it.
- Tell `Copy` from `Clone`, and say on which line each value is dropped.
- State the borrow rule, find the three lines of a borrow error, and fix one by ending a borrow sooner.
- Explain why a `push` under a live reference is refused, and how a growing vector's copies add up.
- Choose between `T`, `&T`, `&mut T`, `Box`, `Rc` or `Arc` with `Weak`, and `RefCell` or `Mutex`, by asking who owns and who only looks.

Next: what a value looks like in bytes.",
        )
}

/// The bytes of a `String`'s header on the stack: pointer, length, capacity.
const HEADER: usize = 24;
/// The bytes of a `usize`.
const WORD: usize = 8;
/// The text every string of the stepped programs holds.
const HELLO: &str = "hello";
/// The width of one character of code, in the drawing's units.
const CHAR: f64 = 6.6;

/// A block's name: A, B, C.
fn letter(block: usize) -> char {
    char::from(b'A' + u8::try_from(block.min(25)).unwrap_or(25))
}

// A program stepped over its stack and heap.

/// What one line of a stepped program does.
#[derive(Clone, Copy, Debug)]
enum Op {
    /// `let to = String::from("hello");`
    New { to: &'static str },
    /// `let to = from;` for a `String`.
    Move {
        from: &'static str,
        to: &'static str,
    },
    /// `let to = from.clone();`
    Clone {
        from: &'static str,
        to: &'static str,
    },
    /// `let to = x.len() + …;` over the strings `of`.
    Len {
        to: &'static str,
        of: &'static [&'static str],
    },
    /// `let to = from + plus;` for an integer.
    Copy {
        from: &'static str,
        to: &'static str,
        plus: usize,
    },
    /// A call: a new frame, and `arg` moves into the parameter.
    Call {
        func: &'static str,
        arg: Option<(&'static str, &'static str)>,
    },
    /// A tail expression that hands a `String` back.
    Yield { from: &'static str },
    /// A tail expression `of.len()`.
    YieldLen { of: &'static str },
    /// The closing brace of a called function; its result lands in `into`.
    Return { into: &'static str },
    /// The closing brace of `main`.
    End,
}

/// A short program and the order its lines run in.
#[derive(Debug)]
struct Program {
    key: &'static str,
    name: &'static str,
    lines: &'static [&'static str],
    /// Each step: the line it runs, and what that does.
    steps: &'static [(usize, Op)],
}

const PROGRAMS: [Program; 5] = [
    Program {
        key: "move",
        name: "let b = a",
        lines: &[
            "fn main() {",
            "    let a = String::from(\"hello\");",
            "    let b = a;",
            "    let n = b.len();",
            "    let m = n;",
            "}",
        ],
        steps: &[
            (1, Op::New { to: "a" }),
            (2, Op::Move { from: "a", to: "b" }),
            (
                3,
                Op::Len {
                    to: "n",
                    of: &["b"],
                },
            ),
            (
                4,
                Op::Copy {
                    from: "n",
                    to: "m",
                    plus: 0,
                },
            ),
            (5, Op::End),
        ],
    },
    Program {
        key: "clone",
        name: "a.clone()",
        lines: &[
            "fn main() {",
            "    let a = String::from(\"hello\");",
            "    let b = a.clone();",
            "    let n = a.len() + b.len();",
            "}",
        ],
        steps: &[
            (1, Op::New { to: "a" }),
            (2, Op::Clone { from: "a", to: "b" }),
            (
                3,
                Op::Len {
                    to: "n",
                    of: &["a", "b"],
                },
            ),
            (4, Op::End),
        ],
    },
    Program {
        key: "call",
        name: "Pass to a function",
        lines: &[
            "fn main() {",
            "    let a = String::from(\"hello\");",
            "    let n = count(a);",
            "    let m = n + 1;",
            "}",
            "fn count(s: String) -> usize {",
            "    s.len()",
            "}",
        ],
        steps: &[
            (1, Op::New { to: "a" }),
            (
                2,
                Op::Call {
                    func: "count",
                    arg: Some(("a", "s")),
                },
            ),
            (6, Op::YieldLen { of: "s" }),
            (7, Op::Return { into: "n" }),
            (
                3,
                Op::Copy {
                    from: "n",
                    to: "m",
                    plus: 1,
                },
            ),
            (4, Op::End),
        ],
    },
    Program {
        key: "return",
        name: "Return",
        lines: &[
            "fn main() {",
            "    let a = make();",
            "    let n = a.len();",
            "}",
            "fn make() -> String {",
            "    let s = String::from(\"hello\");",
            "    s",
            "}",
        ],
        steps: &[
            (
                1,
                Op::Call {
                    func: "make",
                    arg: None,
                },
            ),
            (5, Op::New { to: "s" }),
            (6, Op::Yield { from: "s" }),
            (7, Op::Return { into: "a" }),
            (
                2,
                Op::Len {
                    to: "n",
                    of: &["a"],
                },
            ),
            (3, Op::End),
        ],
    },
    Program {
        key: "mix",
        name: "All four",
        lines: &[
            "fn main() {",
            "    let a = String::from(\"hello\");",
            "    let b = a.clone();",
            "    let c = b;",
            "    let n = count(c);",
            "    let m = a.len();",
            "}",
            "fn count(s: String) -> usize {",
            "    s.len()",
            "}",
        ],
        steps: &[
            (1, Op::New { to: "a" }),
            (2, Op::Clone { from: "a", to: "b" }),
            (3, Op::Move { from: "b", to: "c" }),
            (
                4,
                Op::Call {
                    func: "count",
                    arg: Some(("c", "s")),
                },
            ),
            (8, Op::YieldLen { of: "s" }),
            (9, Op::Return { into: "n" }),
            (
                5,
                Op::Len {
                    to: "m",
                    of: &["a"],
                },
            ),
            (6, Op::End),
        ],
    },
];

/// What a stack slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Value {
    /// A `String`'s header, pointing at this heap block.
    Text(usize),
    Int(usize),
}

#[derive(Clone, Debug)]
struct Slot {
    name: &'static str,
    value: Value,
    /// Its value went to another owner: the name is dead.
    moved: bool,
}

#[derive(Clone, Debug)]
struct Frame {
    func: &'static str,
    slots: Vec<Slot>,
    /// What the function is about to hand back.
    result: Option<Value>,
}

/// The stack and the heap of a stepped program.
#[derive(Clone, Debug, Default)]
struct Memory {
    frames: Vec<Frame>,
    /// Every block ever allocated: whether it is still live.
    heap: Vec<bool>,
    allocs: usize,
    frees: usize,
    /// What the last step copied, on the stack and on the heap.
    stack_bytes: usize,
    heap_bytes: usize,
    /// What the last step did: in a few words, and in full.
    short: String,
    told: String,
}

impl Memory {
    fn started() -> Self {
        Self {
            frames: vec![Frame {
                func: "main",
                slots: Vec::new(),
                result: None,
            }],
            ..Self::default()
        }
    }

    fn live(&self) -> usize {
        self.heap.iter().filter(|live| **live).count()
    }

    fn bind(&mut self, name: &'static str, value: Value) {
        if let Some(frame) = self.frames.last_mut() {
            frame.slots.push(Slot {
                name,
                value,
                moved: false,
            });
        }
    }

    /// The value of `name` in the running function.
    fn value(&self, name: &str) -> Option<Value> {
        let slot = self
            .frames
            .last()?
            .slots
            .iter()
            .rev()
            .find(|s| s.name == name)?;
        (!slot.moved).then_some(slot.value)
    }

    /// The value of `name`, which is dead from here on.
    fn take(&mut self, name: &str) -> Option<Value> {
        let slot = self
            .frames
            .last_mut()?
            .slots
            .iter_mut()
            .rev()
            .find(|s| s.name == name && !s.moved)?;
        slot.moved = true;
        Some(slot.value)
    }

    fn allocate(&mut self) -> usize {
        self.heap.push(true);
        self.allocs += 1;
        self.heap.len() - 1
    }

    /// Ends the running function: its locals are dropped in reverse order
    /// of declaration. Says what each drop did.
    fn unwind(&mut self) -> String {
        let Some(frame) = self.frames.pop() else {
            return String::new();
        };
        let mut told = Vec::new();
        for slot in frame.slots.iter().rev() {
            let what = match slot.value {
                Value::Int(_) => "an integer: nothing to free",
                Value::Text(_) if slot.moved => "moved from: nothing to drop",
                Value::Text(block) => {
                    self.heap[block] = false;
                    self.frees += 1;
                    "frees its block"
                }
            };
            told.push(format!("{} ({what})", slot.name));
        }
        told.join(", ")
    }

    fn apply(&mut self, op: Op) {
        let len = HELLO.len();
        self.stack_bytes = 0;
        self.heap_bytes = 0;
        match op {
            Op::New { to } => {
                let block = self.allocate();
                self.bind(to, Value::Text(block));
                self.stack_bytes = HEADER;
                self.heap_bytes = len;
                self.short =
                    format!("new: {len} bytes on the heap, a {HEADER}-byte header on the stack");
                self.told = format!(
                    "{to} owns a new heap block with the {len} bytes of \"{HELLO}\"; its header (pointer, length {len}, capacity {len}) is {HEADER} bytes on the stack."
                );
            }
            Op::Move { from, to } => {
                if let Some(value) = self.take(from) {
                    self.bind(to, value);
                }
                self.stack_bytes = HEADER;
                self.short =
                    format!("move: {HEADER} header bytes copied, 0 heap bytes; {from} is dead");
                self.told = format!(
                    "The move copied the {HEADER} bytes of the header from {from} to {to} and not one heap byte. {from} is dead: the compiler rejects any later use of it, and it will not be dropped."
                );
            }
            Op::Clone { from, to } => {
                if self.value(from).is_some() {
                    let block = self.allocate();
                    self.bind(to, Value::Text(block));
                }
                self.stack_bytes = HEADER;
                self.heap_bytes = len;
                self.short = format!("clone: a new block, {len} heap bytes copied, a new header");
                self.told = format!(
                    "clone() allocated a second block and copied the {len} bytes into it: {from} and {to} each own one."
                );
            }
            Op::Len { to, of } => {
                let total = of
                    .iter()
                    .filter(|name| matches!(self.value(name), Some(Value::Text(_))))
                    .count()
                    * len;
                self.bind(to, Value::Int(total));
                self.stack_bytes = WORD;
                self.short = format!("{to} = {total}: an {WORD}-byte integer, nothing on the heap");
                self.told = format!(
                    "{to} is {total}: a plain integer, {WORD} bytes on the stack and nothing on the heap."
                );
            }
            Op::Copy { from, to, plus } => {
                let base = match self.value(from) {
                    Some(Value::Int(n)) => n,
                    _ => 0,
                };
                self.bind(to, Value::Int(base + plus));
                self.stack_bytes = WORD;
                self.short = format!("copy: {WORD} bytes; {from} stays usable");
                self.told = format!(
                    "{to} is {}. An integer is Copy: its {WORD} bytes were copied and {from} stays usable.",
                    base + plus
                );
            }
            Op::Call { func, arg } => {
                let value = arg.and_then(|(from, _)| self.take(from));
                self.frames.push(Frame {
                    func,
                    slots: Vec::new(),
                    result: None,
                });
                if let (Some((from, param)), Some(value)) = (arg, value) {
                    self.bind(param, value);
                    self.stack_bytes = HEADER;
                    self.short = format!("call: the header moves from {from} into {param}");
                    self.told = format!(
                        "{func} gets a frame of its own. The header moved from {from} into the parameter {param}, {HEADER} bytes, and {from} is dead in main."
                    );
                } else {
                    self.short = format!("call: a new frame for {func}");
                    self.told = format!("{func} gets a frame of its own, with no locals yet.");
                }
            }
            Op::Yield { from } => {
                let value = self.take(from);
                if let Some(frame) = self.frames.last_mut() {
                    frame.result = value;
                }
                self.short = format!("the result is {from}: it moves out, so {from} is dead");
                self.told = format!(
                    "{from} moves out as the result: {from} is dead here, and its block will outlive this function."
                );
            }
            Op::YieldLen { of } => {
                let value = matches!(self.value(of), Some(Value::Text(_))).then_some(len);
                if let Some(frame) = self.frames.last_mut() {
                    frame.result = value.map(Value::Int);
                }
                self.short = format!("the result is {len}, a plain integer");
                self.told = format!("{of}.len() is {len}: the integer this function hands back.");
            }
            Op::Return { into } => {
                let (func, result) = self
                    .frames
                    .last()
                    .map_or(("", None), |f| (f.func, f.result));
                let before = self.frees;
                let dropped = self.unwind();
                let freed = self.frees - before;
                if let Some(value) = result {
                    self.bind(into, value);
                    self.stack_bytes = match value {
                        Value::Text(_) => HEADER,
                        Value::Int(_) => WORD,
                    };
                }
                self.short = if freed > 0 {
                    format!(
                        "{func} ends: {} freed while main still runs",
                        counted(freed, "block", "blocks")
                    )
                } else {
                    format!("{func} ends: nothing is freed, the header lands in {into}")
                };
                self.told = format!(
                    "{func} returns and its locals are dropped in reverse order of declaration: {dropped}. The result lands in {into} of main."
                );
            }
            Op::End => {
                let dropped = self.unwind();
                self.short =
                    "main ends: its locals are dropped, the last declared first".to_owned();
                self.told = format!(
                    "main ends and its locals are dropped in reverse order of declaration: {dropped}."
                );
            }
        }
    }
}

/// A short program stepped line by line over its stack and heap.
#[derive(Clone, Debug)]
struct Moves {
    program: usize,
    /// How many steps have run.
    at: usize,
}

impl Moves {
    /// `program` is `move`, `clone`, `call`, `return` or `mix`.
    fn new(spec: &FigureSpec) -> Self {
        let key = spec.text("program", "move");
        Self {
            program: PROGRAMS.iter().position(|p| p.key == key).unwrap_or(0),
            at: 0,
        }
    }

    fn program(&self) -> &'static Program {
        &PROGRAMS[self.program]
    }

    fn done(&self) -> bool {
        self.at >= self.program().steps.len()
    }

    /// The stack and heap after the steps run so far.
    fn memory(&self) -> Memory {
        let mut memory = Memory::started();
        for (_, op) in &self.program().steps[..self.at] {
            memory.apply(*op);
        }
        memory
    }

    fn draw_code(&self, svg: &mut Svg) {
        const LINE: f64 = 13.5;
        let program = self.program();
        svg.rect((6.0, 4.0, 388.0, 142.0), 6.0, "lf-soft");
        let top = 4.0 + (142.0 - program.lines.len() as f64 * LINE) / 2.0;
        let ran = self.at.checked_sub(1).map(|i| program.steps[i].0);
        let next = program.steps.get(self.at).map(|step| step.0);
        for (i, line) in program.lines.iter().enumerate() {
            let y = top + i as f64 * LINE;
            if ran == Some(i) {
                svg.rect((28.0, y + 0.5, 362.0, LINE - 1.0), 3.0, "lf-fill-accent");
            }
            if next == Some(i) {
                let mid = y + LINE / 2.0;
                svg.arrow((10.0, mid), (25.0, mid), "lf-accent-line");
            }
            let code = line.trim_start();
            let indent = (line.len() - code.len()) as f64 * CHAR;
            svg.text((32.0 + indent, y + 10.5), "lf-small lf-mono", code);
        }
        svg.text((386.0, 16.0), "lf-end lf-tiny lf-muted", "→ runs next");
    }

    /// One row of a frame: a name and what it holds. Gives back where an
    /// arrow to the heap starts, when the row owns a block.
    fn draw_slot(svg: &mut Svg, y: f64, name: &str, value: Value, moved: bool) -> Option<usize> {
        svg.rect((10.0, y, 44.0, 17.0), 3.0, "lf-box");
        svg.text(
            (32.0, y + 12.5),
            if moved {
                "lf-mid lf-small lf-mono lf-muted"
            } else {
                "lf-mid lf-small lf-mono lf-bold"
            },
            name,
        );
        if moved {
            let half = name.len() as f64 * CHAR / 2.0 + 2.0;
            svg.line((32.0 - half, y + 8.5), (32.0 + half, y + 8.5), "lf-line");
        }
        match value {
            Value::Text(block) => {
                let len = HELLO.len();
                let cells = ["ptr".to_owned(), format!("len {len}"), format!("cap {len}")];
                for (i, cell) in cells.iter().enumerate() {
                    let x = 58.0 + 48.0 * i as f64;
                    svg.rect(
                        (x, y, 46.0, 17.0),
                        3.0,
                        if moved { "lf-box lf-dash" } else { "lf-c2" },
                    );
                    svg.text(
                        (x + 23.0, y + 12.5),
                        if moved {
                            "lf-mid lf-small lf-muted"
                        } else {
                            "lf-mid lf-small"
                        },
                        cell,
                    );
                }
                if moved {
                    svg.text((206.0, y + 12.0), "lf-tiny lf-muted", "moved");
                    None
                } else {
                    Some(block)
                }
            }
            Value::Int(n) => {
                svg.rect((58.0, y, 46.0, 17.0), 3.0, "lf-c5");
                svg.text((81.0, y + 12.5), "lf-mid lf-small", &n.to_string());
                svg.text((110.0, y + 12.0), "lf-tiny lf-muted", "usize: 8 bytes");
                None
            }
        }
    }

    fn draw_memory(memory: &Memory, svg: &mut Svg) {
        svg.text(
            (10.0, 162.0),
            "lf-small lf-muted",
            "stack: a String is a 24-byte header",
        );
        svg.text((262.0, 162.0), "lf-small lf-muted", "heap");
        let block_y = |block: usize| 170.0 + 46.0 * block as f64;
        let mut y = 168.0;
        let mut arrows = Vec::new();
        for frame in &memory.frames {
            svg.text(
                (10.0, y + 10.5),
                "lf-small lf-bold",
                &format!("{}'s frame", frame.func),
            );
            y += 14.0;
            if frame.slots.is_empty() && frame.result.is_none() {
                svg.text((104.0, y - 3.5), "lf-small lf-muted", "no locals yet");
            }
            for slot in &frame.slots {
                if let Some(block) = Self::draw_slot(svg, y, slot.name, slot.value, slot.moved) {
                    arrows.push((y + 8.5, block));
                }
                y += 19.0;
            }
            if let Some(result) = frame.result {
                if let Some(block) = Self::draw_slot(svg, y, "result", result, false) {
                    arrows.push((y + 8.5, block));
                }
                y += 19.0;
            }
        }
        if memory.frames.is_empty() {
            svg.text(
                (10.0, 182.0),
                "lf-small lf-muted",
                "empty: main has returned",
            );
        }
        if memory.heap.is_empty() {
            svg.text((262.0, 182.0), "lf-small lf-muted", "nothing allocated");
        }
        for (block, live) in memory.heap.iter().enumerate() {
            let top = block_y(block);
            for (i, byte) in HELLO.chars().enumerate() {
                let x = 270.0 + 20.0 * i as f64;
                svg.rect(
                    (x, top, 19.0, 20.0),
                    3.0,
                    if *live { "lf-c2" } else { "lf-box lf-dash" },
                );
                svg.text(
                    (x + 9.5, top + 14.0),
                    if *live {
                        "lf-mid lf-small lf-mono"
                    } else {
                        "lf-mid lf-small lf-mono lf-muted"
                    },
                    &byte.to_string(),
                );
            }
            svg.text(
                (270.0, top + 32.0),
                if *live {
                    "lf-tiny lf-muted"
                } else {
                    "lf-tiny lf-bad"
                },
                &if *live {
                    format!("block {}: {} bytes", block + 1, HELLO.len())
                } else {
                    format!("block {}: freed", block + 1)
                },
            );
        }
        for (from, block) in arrows {
            svg.arrow((202.0, from), (268.0, block_y(block) + 10.0), "lf-line");
        }
    }
}

impl Figure for Moves {
    fn size(&self) -> (u32, u32) {
        (400, 338)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let memory = self.memory();
        self.draw_code(&mut svg);
        Self::draw_memory(&memory, &mut svg);
        let short = if self.at == 0 {
            "press Step: the arrow marks the line that runs next"
        } else {
            memory.short.as_str()
        };
        svg.text((200.0, 312.0), "lf-mid lf-small", short);
        svg.text(
            (200.0, 330.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} · {} · {} live",
                counted(memory.allocs, "allocation", "allocations"),
                counted(memory.frees, "free", "frees"),
                counted(memory.live(), "block", "blocks")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = PROGRAMS.iter().map(|p| p.name).collect();
        vec![
            pick("program", "Program", &names, self.program),
            button("step", "Step", !self.done()),
            button("back", "Back", self.at > 0),
            button("reset", "Start again", self.at > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(program) = action.picked("program") {
            self.program = program.min(PROGRAMS.len() - 1);
            self.at = 0;
        }
        match action.pressed() {
            Some("step") if !self.done() => self.at += 1,
            Some("back") => self.at = self.at.saturating_sub(1),
            Some("reset") => self.at = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let steps = self.program().steps.len();
        if self.at == 0 {
            return format!(
                "None of the {steps} steps of this program has run: the stack holds main's empty frame and the heap holds nothing."
            );
        }
        let memory = self.memory();
        format!(
            "Step {} of {steps}. {} So far {} and {}, with {} live; this step copied {} on the stack and {} on the heap.",
            self.at,
            memory.told,
            counted(memory.allocs, "allocation", "allocations"),
            counted(memory.frees, "free", "frees"),
            counted(memory.live(), "block", "blocks"),
            counted(memory.stack_bytes, "byte", "bytes"),
            counted(memory.heap_bytes, "byte", "bytes"),
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let memory = self.memory();
        all_wanted(goal, |key, want| match key {
            "program" => want == self.program().key,
            "at" => want.parse() == Ok(self.at),
            "done" => (want == "1") == self.done(),
            "allocs" => want.parse() == Ok(memory.allocs),
            "frees" => want.parse() == Ok(memory.frees),
            "live" => want.parse() == Ok(memory.live()),
            // A block was freed while main still had lines to run.
            "early" => (want == "1") == (memory.frees > 0 && !self.done()),
            _ => false,
        })
    }
}

// Borrows as bars over the lines they live for.

/// What a line does to the owner, `v`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touch {
    Shared,
    Mut,
    Move,
}

impl Touch {
    fn sign(self) -> &'static str {
        match self {
            Self::Shared => "&",
            Self::Mut => "&mut",
            Self::Move => "move",
        }
    }
}

/// One line of a program whose borrows are checked.
#[derive(Clone, Copy, Debug)]
struct Stmt {
    text: &'static str,
    /// The name it declares.
    defines: Option<&'static str>,
    /// The names it reads, which must have been declared above it.
    uses: &'static [&'static str],
    touch: Option<Touch>,
    /// The borrow it makes is kept in `defines`, and lives until that
    /// name's last use. Otherwise the borrow is over when the line is.
    kept: bool,
}

/// A line that keeps a reference into `v` under `name`.
const fn keeps(text: &'static str, name: &'static str, touch: Touch) -> Stmt {
    Stmt {
        text,
        defines: Some(name),
        uses: &[],
        touch: Some(touch),
        kept: true,
    }
}

/// A line that uses references made earlier.
const fn reads(text: &'static str, uses: &'static [&'static str]) -> Stmt {
    Stmt {
        text,
        defines: None,
        uses,
        touch: None,
        kept: false,
    }
}

/// A line that goes to `v` itself.
const fn touches(text: &'static str, touch: Touch) -> Stmt {
    Stmt {
        text,
        defines: None,
        uses: &[],
        touch: Some(touch),
        kept: false,
    }
}

/// A program for the borrow figure: a first line that declares `v`, and
/// lines that can be moved and switched off.
#[derive(Debug)]
struct Listing {
    key: &'static str,
    name: &'static str,
    declaration: &'static str,
    stmts: &'static [Stmt],
    /// The line chosen at the start.
    selected: usize,
}

const LISTINGS: [Listing; 3] = [
    Listing {
        key: "push",
        name: "& and push",
        declaration: "let mut v = vec![1, 2, 3];",
        stmts: &[
            keeps("let first = &v[0];", "first", Touch::Shared),
            keeps("let second = &v[1];", "second", Touch::Shared),
            reads("println!(\"{first} {second}\");", &["first", "second"]),
            touches("v.push(4);", Touch::Mut),
            touches("println!(\"{v:?}\");", Touch::Shared),
        ],
        selected: 3,
    },
    Listing {
        key: "mut",
        name: "&mut and push",
        declaration: "let mut v = vec![1, 2, 3];",
        stmts: &[
            keeps("let last = &mut v[2];", "last", Touch::Mut),
            touches("v.push(4);", Touch::Mut),
            reads("*last += 10;", &["last"]),
            touches("println!(\"{v:?}\");", Touch::Shared),
        ],
        selected: 2,
    },
    Listing {
        key: "drop",
        name: "Drop the owner",
        declaration: "let v = vec![1, 2, 3];",
        stmts: &[
            keeps("let first = &v[0];", "first", Touch::Shared),
            touches("drop(v);", Touch::Move),
            reads("println!(\"{first}\");", &["first"]),
        ],
        selected: 2,
    },
];

/// A borrow kept in a name: from the line that makes it to its last use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Loan {
    name: &'static str,
    mutable: bool,
    start: usize,
    end: usize,
}

/// One error the compiler would report.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fault {
    code: &'static str,
    /// The message, in two parts that each fit a line of the drawing.
    what: String,
    why: &'static str,
    /// Where it is reported: a position among the movable lines.
    at: usize,
    /// The reference whose borrow is in the way.
    with: Option<&'static str>,
    /// The other lines the compiler points at, and what it says of each.
    notes: Vec<(usize, &'static str)>,
}

impl Fault {
    fn message(&self) -> String {
        if self.why.is_empty() {
            self.what.clone()
        } else {
            format!("{} {}", self.what, self.why)
        }
    }
}

/// The line number of a position: the declaration is line 1.
fn line_of(position: usize) -> usize {
    position + 2
}

/// A program's lines with each borrow drawn over the lines it lives for,
/// and what the borrow checker says of them.
#[derive(Clone, Debug)]
struct Borrows {
    listing: usize,
    /// The movable lines, in the order they stand now.
    order: Vec<usize>,
    /// Whether each line is switched on.
    on: Vec<bool>,
    selected: usize,
}

impl Borrows {
    /// `program` is `push`, `mut` or `drop`.
    fn new(spec: &FigureSpec) -> Self {
        let key = spec.text("program", "push");
        let mut me = Self {
            listing: LISTINGS.iter().position(|l| l.key == key).unwrap_or(0),
            order: Vec::new(),
            on: Vec::new(),
            selected: 0,
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        let listing = self.listing();
        self.order = (0..listing.stmts.len()).collect();
        self.on = vec![true; listing.stmts.len()];
        self.selected = listing.selected;
    }

    fn listing(&self) -> &'static Listing {
        &LISTINGS[self.listing]
    }

    /// The lines that are switched on, each with its position.
    fn lines(&self) -> Vec<(usize, &'static Stmt)> {
        let stmts = self.listing().stmts;
        self.order
            .iter()
            .enumerate()
            .filter(|(_, stmt)| self.on[**stmt])
            .map(|(position, stmt)| (position, &stmts[*stmt]))
            .collect()
    }

    fn position(&self, stmt: usize) -> usize {
        self.order.iter().position(|s| *s == stmt).unwrap_or(0)
    }

    fn loans(lines: &[(usize, &'static Stmt)]) -> Vec<Loan> {
        lines
            .iter()
            .filter_map(|(start, stmt)| {
                let name = stmt.defines.filter(|_| stmt.kept)?;
                let end = lines
                    .iter()
                    .filter(|(position, other)| position > start && other.uses.contains(&name))
                    .map(|(position, _)| *position)
                    .max()
                    .unwrap_or(*start);
                Some(Loan {
                    name,
                    mutable: stmt.touch == Some(Touch::Mut),
                    start: *start,
                    end,
                })
            })
            .collect()
    }

    /// Every error the compiler would report, in the order of the lines.
    fn check(&self) -> Vec<Fault> {
        let lines = self.lines();
        // Names first: the compiler does not check borrows in a program
        // whose names it cannot find.
        let mut faults = Vec::new();
        let mut declared: Vec<&str> = Vec::new();
        for (position, stmt) in &lines {
            for name in stmt.uses {
                if !declared.contains(name) {
                    faults.push(Fault {
                        code: "E0425",
                        what: format!("cannot find value `{name}` in this scope"),
                        why: "",
                        at: *position,
                        with: None,
                        notes: Vec::new(),
                    });
                }
            }
            declared.extend(stmt.defines);
        }
        if !faults.is_empty() {
            return faults;
        }
        let loans = Self::loans(&lines);
        let mut moved = None;
        for (position, stmt) in &lines {
            let Some(touch) = stmt.touch else {
                continue;
            };
            if let Some(gone) = moved {
                faults.push(Fault {
                    code: "E0382",
                    what: "borrow of moved value: `v`".to_owned(),
                    why: "",
                    at: *position,
                    with: None,
                    notes: vec![(gone, "value moved here")],
                });
            } else if let Some(fault) = loans
                .iter()
                .filter(|loan| loan.start < *position && *position < loan.end)
                .find_map(|loan| Self::conflict(&lines, loan, *position, touch))
            {
                faults.push(fault);
            }
            if touch == Touch::Move && moved.is_none() {
                moved = Some(*position);
            }
        }
        faults
    }

    /// The error when `touch` at `position` meets the live `loan`, if the
    /// two cannot stand together.
    fn conflict(
        lines: &[(usize, &'static Stmt)],
        loan: &Loan,
        position: usize,
        touch: Touch,
    ) -> Option<Fault> {
        let (code, what, why, first, later) = match (loan.mutable, touch) {
            (false, Touch::Shared) => return None,
            (false, Touch::Mut) => (
                "E0502",
                "cannot borrow `v` as mutable",
                "because it is also borrowed as immutable",
                "immutable borrow occurs here",
                "immutable borrow later used here",
            ),
            (true, Touch::Shared) => (
                "E0502",
                "cannot borrow `v` as immutable",
                "because it is also borrowed as mutable",
                "mutable borrow occurs here",
                "mutable borrow later used here",
            ),
            (true, Touch::Mut) => (
                "E0499",
                "cannot borrow `v` as mutable",
                "more than once at a time",
                "first mutable borrow occurs here",
                "first borrow later used here",
            ),
            (_, Touch::Move) => (
                "E0505",
                "cannot move out of `v`",
                "because it is borrowed",
                "borrow of `v` occurs here",
                "borrow later used here",
            ),
        };
        let mut notes = vec![(loan.start, first)];
        if let Some((used, _)) = lines
            .iter()
            .find(|(at, stmt)| *at > position && stmt.uses.contains(&loan.name))
        {
            notes.push((*used, later));
        }
        Some(Fault {
            code,
            what: what.to_owned(),
            why,
            at: position,
            with: Some(loan.name),
            notes,
        })
    }

    /// The names that keep a borrow, in the order of the columns.
    fn columns(&self) -> Vec<&'static str> {
        self.listing()
            .stmts
            .iter()
            .filter(|stmt| stmt.kept)
            .filter_map(|stmt| stmt.defines)
            .collect()
    }

    fn step(&mut self, up: bool) {
        let at = self.position(self.selected);
        let to = if up {
            at.checked_sub(1)
        } else {
            Some(at + 1).filter(|to| *to < self.order.len())
        };
        if let Some(to) = to {
            self.order.swap(at, to);
        }
    }

    fn draw_bars(&self, svg: &mut Svg, row: impl Fn(usize) -> f64, fault: Option<&Fault>) {
        let columns = self.columns();
        let centre = |column: usize| 256.0 + 48.0 * column as f64;
        for (column, name) in columns.iter().enumerate() {
            svg.text(
                (centre(column), 14.0),
                "lf-mid lf-small lf-mono lf-muted",
                name,
            );
        }
        svg.text(
            (centre(columns.len()), 14.0),
            "lf-mid lf-small lf-mono lf-muted",
            "v",
        );
        let lines = self.lines();
        for loan in Self::loans(&lines) {
            let column = columns.iter().position(|c| *c == loan.name).unwrap_or(0);
            let bad = fault.is_some_and(|f| f.with == Some(loan.name));
            let top = row(loan.start) + 3.0;
            let height = row(loan.end) - row(loan.start) + 18.0;
            svg.rect(
                (centre(column) - 15.0, top, 30.0, height),
                4.0,
                match (bad, loan.mutable) {
                    (true, _) => "lf-fill-bad",
                    (false, true) => "lf-c4",
                    (false, false) => "lf-c1",
                },
            );
            svg.text(
                (centre(column), top + 12.5),
                "lf-mid lf-tiny lf-bold",
                if loan.mutable { "&mut" } else { "&" },
            );
        }
        // What a line does to `v` and does not keep.
        let own = centre(columns.len());
        for (position, stmt) in &lines {
            let Some(touch) = stmt.touch.filter(|_| !stmt.kept) else {
                continue;
            };
            let bad = fault.is_some_and(|f| f.at == *position);
            let top = row(*position) + 3.0;
            if let Some(with) = fault.filter(|_| bad).and_then(|f| f.with) {
                let column = columns.iter().position(|c| *c == with).unwrap_or(0);
                svg.line(
                    (centre(column) + 15.0, top + 9.0),
                    (own - 15.0, top + 9.0),
                    "lf-bad-line",
                );
            }
            svg.rect(
                (own - 15.0, top, 30.0, 18.0),
                4.0,
                match (bad, touch) {
                    (true, _) => "lf-fill-bad",
                    (false, Touch::Shared) => "lf-c1",
                    (false, Touch::Mut) => "lf-c4",
                    (false, Touch::Move) => "lf-c6",
                },
            );
            svg.text((own, top + 12.5), "lf-mid lf-tiny lf-bold", touch.sign());
        }
    }

    fn draw_verdict(svg: &mut Svg, top: f64, faults: &[Fault]) {
        let Some(fault) = faults.first() else {
            svg.text((200.0, top + 12.0), "lf-mid lf-big lf-good", "compiles");
            svg.text(
                (200.0, top + 32.0),
                "lf-mid lf-small lf-muted",
                "no line touches v while a borrow that conflicts is alive",
            );
            return;
        };
        let more = if faults.len() > 1 {
            format!(
                " (and {})",
                counted(faults.len() - 1, "more error", "more errors")
            )
        } else {
            String::new()
        };
        svg.text(
            (14.0, top + 4.0),
            "lf-small lf-bold lf-bad",
            &format!("error[{}] on line {}{more}", fault.code, line_of(fault.at)),
        );
        svg.text((14.0, top + 19.0), "lf-small", &fault.what);
        let mut y = top + 34.0;
        if !fault.why.is_empty() {
            svg.text((14.0, y), "lf-small", fault.why);
            y += 15.0;
        }
        for (position, note) in &fault.notes {
            svg.text(
                (14.0, y),
                "lf-small lf-muted",
                &format!("line {}: {note}", line_of(*position)),
            );
            y += 15.0;
        }
    }
}

impl Figure for Borrows {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        const ROW: f64 = 24.0;
        let mut svg = Svg::new();
        let listing = self.listing();
        let faults = self.check();
        let fault = faults.first();
        // The declaration is line 1; the movable lines follow.
        let row = |position: usize| 22.0 + ROW * (position + 1) as f64;
        svg.text(
            (22.0, 14.0),
            "lf-small lf-muted",
            "press a line to choose it",
        );
        svg.text((16.0, 38.0), "lf-end lf-tiny lf-muted", "1");
        svg.text((22.0, 38.0), "lf-small lf-mono", listing.declaration);
        for (position, stmt) in self.order.iter().enumerate() {
            let line = &listing.stmts[*stmt];
            let y = row(position);
            let on = self.on[*stmt];
            let bad = fault.is_some_and(|f| f.at == position) && on;
            svg.text(
                (16.0, y + 16.0),
                if bad {
                    "lf-end lf-tiny lf-bold lf-bad"
                } else {
                    "lf-end lf-tiny lf-muted"
                },
                &line_of(position).to_string(),
            );
            let label = format!(
                "Line {}, {}: choose it",
                line_of(position),
                if on { line.text } else { "commented out" }
            );
            svg.hit(&format!("line:{stmt}"), &label, |s| {
                s.rect(
                    (19.0, y + 1.0, 216.0, ROW - 2.0),
                    4.0,
                    if self.selected == *stmt {
                        "lf-clear lf-chosen"
                    } else {
                        "lf-clear"
                    },
                );
                if on {
                    s.text((22.0, y + 16.0), "lf-small lf-mono", line.text);
                } else {
                    s.text(
                        (22.0, y + 16.0),
                        "lf-small lf-mono lf-muted",
                        &format!("// {}", line.text),
                    );
                }
            });
        }
        self.draw_bars(&mut svg, row, fault);
        let top = row(self.order.len()) + 18.0;
        svg.line((10.0, top - 12.0), (390.0, top - 12.0), "lf-rule");
        Self::draw_verdict(&mut svg, top, &faults);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let names: Vec<&str> = LISTINGS.iter().map(|l| l.name).collect();
        let at = self.position(self.selected);
        vec![
            pick("program", "Program", &names, self.listing),
            button("up", "Move line up", at > 0),
            button("down", "Move line down", at + 1 < self.order.len()),
            button(
                "switch",
                if self.on[self.selected] {
                    "Comment line out"
                } else {
                    "Put line back"
                },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(listing) = action.picked("program") {
            self.listing = listing.min(LISTINGS.len() - 1);
            self.reset();
        }
        if let Some(stmt) = action.hit("line:").and_then(|s| s.parse::<usize>().ok())
            && stmt < self.order.len()
        {
            self.selected = stmt;
        }
        match action.pressed() {
            Some("up") => self.step(true),
            Some("down") => self.step(false),
            Some("switch") => self.on[self.selected] = !self.on[self.selected],
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let faults = self.check();
        let lines = self.lines();
        let chosen = format!("line {} is chosen", line_of(self.position(self.selected)));
        let Some(fault) = faults.first() else {
            let kept = Self::loans(&lines)
                .iter()
                .filter(|loan| loan.end > loan.start)
                .count();
            return format!(
                "The {} in this order compile: {}, and no line touches v in a way a live borrow forbids; {chosen}.",
                counted(lines.len() + 1, "line", "lines"),
                match kept {
                    0 => "no borrow outlives the line that makes it".to_owned(),
                    1 => "1 borrow outlives the line that makes it".to_owned(),
                    n => format!("{n} borrows outlive the lines that make them"),
                },
            );
        };
        let notes: Vec<String> = fault
            .notes
            .iter()
            .map(|(position, note)| format!("line {}: {note}", line_of(*position)))
            .collect();
        format!(
            "The compiler reports error[{}] on line {}: {}{}{}; {chosen}.",
            fault.code,
            line_of(fault.at),
            fault.message(),
            if notes.is_empty() {
                String::new()
            } else {
                format!(" ({})", notes.join(", "))
            },
            if faults.len() > 1 {
                format!(
                    ", and {}",
                    counted(faults.len() - 1, "more error", "more errors")
                )
            } else {
                String::new()
            },
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let faults = self.check();
        all_wanted(goal, |key, want| match key {
            "program" => want == self.listing().key,
            "ok" => (want == "1") == faults.is_empty(),
            "error" => faults.first().is_some_and(|f| f.code == want),
            "off" => want.parse() == Ok(self.on.iter().filter(|on| !**on).count()),
            _ => false,
        })
    }
}

// A vector that grows under a reference.

/// The capacity a full vector of `cap` grows to: twice, and at least 4.
fn grown(cap: usize) -> usize {
    (cap * 2).max(4)
}

/// The capacity after `pushes` onto an empty vector, and how many elements
/// its reallocations copied when each had to move the block.
fn growth(pushes: usize) -> (usize, usize) {
    let (mut cap, mut copied) = (0, 0);
    for len in 0..pushes {
        if len == cap {
            copied += len;
            cap = grown(cap);
        }
    }
    (cap, copied)
}

/// What the last press did to the vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pushed {
    Nothing,
    /// There was room.
    InPlace,
    /// The first block was allocated.
    First,
    /// The block moved, and this many elements were copied.
    Moved(usize),
    /// The borrow checker refused the push.
    Refused,
}

/// A `Vec` with a length and a capacity, and a reference to its first
/// element that a reallocation leaves dangling.
#[derive(Clone, Debug)]
struct Growth {
    /// The length and capacity it starts with.
    start: (usize, usize),
    len: usize,
    cap: usize,
    /// How many blocks it has had; it is in the last.
    blocks: usize,
    /// How many elements each freed block held, the first block first.
    stale: Vec<usize>,
    /// The reference: the block it points into, and the pushes since.
    held: Option<(usize, usize)>,
    /// The borrow checker is on.
    checked: bool,
    pushes: usize,
    reallocs: usize,
    copied: usize,
    refused: usize,
    last: Pushed,
}

impl Growth {
    /// The most elements the drawing has room for.
    const MOST: usize = 16;

    /// `len` and `cap` are what it starts with; `checked` switches the
    /// borrow checker on.
    fn new(spec: &FigureSpec) -> Self {
        let len = usize::try_from(spec.whole("len", 0).clamp(0, 16)).unwrap_or(0);
        let room = [0, 4, 8, 16]
            .into_iter()
            .find(|cap| *cap >= len)
            .unwrap_or(Self::MOST);
        let cap = if spec.params.contains_key("cap") {
            usize::try_from(spec.whole("cap", 0).clamp(0, 16))
                .unwrap_or(0)
                .max(len)
        } else {
            room
        };
        let mut me = Self {
            start: (len, cap),
            len,
            cap,
            blocks: 0,
            stale: Vec::new(),
            held: None,
            checked: spec.flag("checked"),
            pushes: 0,
            reallocs: 0,
            copied: 0,
            refused: 0,
            last: Pushed::Nothing,
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        (self.len, self.cap) = self.start;
        self.blocks = usize::from(self.cap > 0);
        self.stale.clear();
        self.held = None;
        self.pushes = 0;
        self.reallocs = 0;
        self.copied = 0;
        self.refused = 0;
        self.last = Pushed::Nothing;
    }

    /// The block the vector is in now.
    fn block(&self) -> Option<usize> {
        self.blocks.checked_sub(1)
    }

    fn dangling(&self) -> bool {
        self.held
            .is_some_and(|(block, _)| Some(block) != self.block())
    }

    fn can_push(&self) -> bool {
        self.len < self.cap || grown(self.cap) <= Self::MOST
    }

    fn push(&mut self) {
        if self.checked && self.held.is_some() {
            self.refused += 1;
            self.last = Pushed::Refused;
            return;
        }
        if !self.can_push() {
            return;
        }
        if self.len < self.cap {
            self.last = Pushed::InPlace;
        } else {
            if self.cap == 0 {
                self.last = Pushed::First;
            } else {
                self.reallocs += 1;
                self.copied += self.len;
                self.stale.push(self.len);
                self.last = Pushed::Moved(self.len);
            }
            self.cap = grown(self.cap);
            self.blocks += 1;
        }
        self.len += 1;
        self.pushes += 1;
        if let Some((_, since)) = &mut self.held {
            *since += 1;
        }
    }

    fn draw_block(svg: &mut Svg, top: f64, used: usize, room: usize, live: bool) {
        for i in 0..room {
            let x = 30.0 + 22.0 * i as f64;
            let full = i < used;
            svg.rect(
                (x, top, 20.0, 22.0),
                3.0,
                match (live, full) {
                    (true, true) => "lf-c2",
                    _ => "lf-box lf-dash",
                },
            );
            if full {
                svg.text(
                    (x + 10.0, top + 15.0),
                    if live {
                        "lf-mid lf-small"
                    } else {
                        "lf-mid lf-small lf-muted"
                    },
                    &(i + 1).to_string(),
                );
            }
        }
    }

    /// The state of the reference, in a few words.
    fn status(&self) -> (String, &'static str) {
        let name = letter;
        if self.last == Pushed::Refused {
            return (
                "error[E0502]: the push is refused while first is alive".to_owned(),
                "lf-mid lf-small lf-bold lf-bad",
            );
        }
        match (self.held, self.block()) {
            (Some((block, _)), Some(now)) if block != now => (
                format!("first dangles: block {} was freed", name(block)),
                "lf-mid lf-big lf-bad",
            ),
            (Some((block, _)), _) => (
                format!("first points at v[0] in block {}", name(block)),
                "lf-mid lf-big lf-good",
            ),
            (None, _) => (
                format!("{} of {} places in use", self.len, self.cap),
                "lf-mid lf-big",
            ),
        }
    }
}

impl Figure for Growth {
    fn size(&self) -> (u32, u32) {
        (400, 244)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        // The header on the stack.
        svg.rect((10.0, 8.0, 26.0, 22.0), 3.0, "lf-box");
        svg.text((23.0, 23.0), "lf-mid lf-small lf-mono lf-bold", "v");
        let cells = [
            ("ptr".to_owned(), 44.0),
            (format!("len {}", self.len), 54.0),
            (format!("cap {}", self.cap), 54.0),
        ];
        let mut x = 40.0;
        for (cell, width) in &cells {
            svg.rect((x, 8.0, *width, 22.0), 3.0, "lf-c2");
            svg.text((x + width / 2.0, 23.0), "lf-mid lf-small", cell);
            x += width + 2.0;
        }
        svg.text(
            (x + 6.0, 23.0),
            "lf-small lf-muted",
            "24 bytes on the stack",
        );
        // The block the vector is in.
        match self.block() {
            Some(block) => {
                svg.text(
                    (78.0, 54.0),
                    "lf-small lf-muted",
                    &format!(
                        "block {} on the heap: room for {}, {} in use",
                        letter(block),
                        self.cap,
                        self.len
                    ),
                );
                Self::draw_block(&mut svg, 60.0, self.len, self.cap, true);
                svg.arrow((62.0, 30.0), (42.0, 59.0), "lf-line");
            }
            None => {
                svg.text(
                    (30.0, 74.0),
                    "lf-small lf-muted",
                    "no heap block yet: an empty Vec allocates nothing",
                );
            }
        }
        // A block it was in before: the one the reference still points
        // into, or else the last one freed.
        let dangling = self.dangling();
        let old = match self.held {
            Some((block, _)) if dangling => Some(block),
            _ => self.blocks.checked_sub(2),
        };
        if let Some((old, stale)) = old.and_then(|old| Some((old, *self.stale.get(old)?))) {
            svg.text(
                (30.0, 108.0),
                "lf-small lf-bad",
                &format!(
                    "block {}: freed after its {} were copied out",
                    letter(old),
                    counted(stale, "element", "elements")
                ),
            );
            Self::draw_block(&mut svg, 114.0, stale, stale, false);
        }
        // The reference.
        match self.held {
            Some((block, _)) => {
                svg.rect(
                    (30.0, 158.0, 124.0, 22.0),
                    3.0,
                    if dangling { "lf-fill-bad" } else { "lf-c1" },
                );
                svg.text((38.0, 173.0), "lf-small lf-mono", "first = &v[0]");
                svg.text(
                    (162.0, 173.0),
                    "lf-small lf-muted",
                    &format!("8 bytes: an address in block {}", letter(block)),
                );
                let row = if dangling { 125.0 } else { 71.0 };
                let class = if dangling { "lf-bad-line" } else { "lf-line" };
                svg.path(&format!("M30 169 H14 V{row}"), &format!("lf-none {class}"));
                svg.arrow((14.0, row), (29.0, row), class);
            }
            None => {
                svg.rect((30.0, 158.0, 124.0, 22.0), 3.0, "lf-box lf-dash");
                svg.text((38.0, 173.0), "lf-small lf-muted", "no reference held");
            }
        }
        let (status, class) = self.status();
        svg.text((200.0, 208.0), class, &status);
        svg.text(
            (200.0, 232.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} · {} · {} copied",
                counted(self.pushes, "push", "pushes"),
                counted(self.reallocs, "reallocation", "reallocations"),
                counted(self.copied, "element", "elements")
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("push", "v.push(…)", self.can_push()),
            button(
                "ref",
                if self.held.is_some() {
                    "Stop using first"
                } else {
                    "let first = &v[0]"
                },
                self.held.is_some() || self.len > 0,
            ),
            toggle("check", "Borrow checker", self.checked),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        match action.pressed() {
            Some("push") => self.push(),
            Some("ref") => {
                self.last = Pushed::Nothing;
                self.held = match (self.held, self.block()) {
                    (None, Some(block)) if self.len > 0 => Some((block, 0)),
                    _ => None,
                };
            }
            Some("check") => {
                self.checked = !self.checked;
                self.reset();
            }
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let place = match self.block() {
            Some(block) => format!(
                "The vector holds {} of {} in block {}",
                self.len,
                counted(self.cap, "place", "places"),
                letter(block)
            ),
            None => "The vector is empty and has no heap block".to_owned(),
        };
        let counts = format!(
            "after {}: {} copied {} in all",
            counted(self.pushes, "push", "pushes"),
            counted(self.reallocs, "reallocation", "reallocations"),
            counted(self.copied, "element", "elements")
        );
        let last = match self.last {
            Pushed::Moved(n) => format!(
                " The last push found the block full, so {} moved to a block of {} and the old block was freed.",
                counted(n, "element", "elements"),
                self.cap
            ),
            Pushed::Refused => " The compiler refused the last push with E0502: first is still alive, and it cannot know whether the block would move.".to_owned(),
            _ => String::new(),
        };
        let reference = match self.held {
            Some((block, _)) if self.dangling() => format!(
                " first dangles: it holds an address in block {}, which was freed.",
                letter(block)
            ),
            Some((block, since)) => format!(
                " first points at v[0] in block {}, with {} since it was taken.",
                letter(block),
                counted(since, "push", "pushes")
            ),
            None => String::new(),
        };
        format!(
            "{place} {counts}, with the borrow checker {}.{last}{reference}",
            if self.checked { "on" } else { "off" }
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "dangling" => (want == "1") == self.dangling(),
            "since" => self
                .held
                .is_some_and(|(_, since)| want.parse() == Ok(since)),
            "held" => (want == "1") == self.held.is_some(),
            "len" => want.parse() == Ok(self.len),
            "cap" => want.parse() == Ok(self.cap),
            "copied" => want.parse() == Ok(self.copied),
            "reallocs" => want.parse() == Ok(self.reallocs),
            "refused" => want.parse() == Ok(self.refused),
            "checked" => (want == "1") == self.checked,
            _ => false,
        })
    }
}

// The counts of an `Rc`.

/// What a node's field holds: nothing, or a pointer to the other node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Link {
    None,
    Strong,
    Weak,
}

impl Link {
    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Strong => "rc",
            Self::Weak => "weak",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "rc" => Self::Strong,
            "weak" => Self::Weak,
            _ => Self::None,
        }
    }
}

/// The heap block of an `Rc`: its two counts and its value.
#[derive(Clone, Copy, Debug)]
struct Shared {
    strong: u32,
    weak: u32,
    /// The value has not been dropped.
    alive: bool,
    link: Link,
}

/// An `Rc` on the stack.
#[derive(Clone, Copy, Debug)]
struct Handle {
    name: &'static str,
    node: usize,
    live: bool,
}

/// Two nodes behind `Rc`s, the handles on the stack, and the links between
/// the nodes: the counts as handles are cloned and dropped.
#[derive(Clone, Debug)]
struct Counts {
    /// The links it starts with: A's to B, and B's to A.
    start: [Link; 2],
    nodes: [Shared; 2],
    handles: Vec<Handle>,
    /// What each node's field was last set to.
    chosen: [Link; 2],
    /// Why the last press changed nothing, when it did not.
    told: &'static str,
}

impl Counts {
    const NAMES: [&'static str; 2] = ["A", "B"];

    /// `forward` (`rc`) and `back` (`rc` or `weak`) are the links it
    /// starts with: A's to B, and B's to A.
    fn new(spec: &FigureSpec) -> Self {
        let forward = match Link::from_key(spec.text("forward", "none")) {
            Link::Weak => Link::None,
            link => link,
        };
        let mut me = Self {
            start: [forward, Link::from_key(spec.text("back", "none"))],
            nodes: [Shared {
                strong: 1,
                weak: 0,
                alive: true,
                link: Link::None,
            }; 2],
            handles: Vec::new(),
            chosen: [Link::None; 2],
            told: "",
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        self.nodes = [Shared {
            strong: 1,
            weak: 0,
            alive: true,
            link: Link::None,
        }; 2];
        self.handles = vec![
            Handle {
                name: "a",
                node: 0,
                live: true,
            },
            Handle {
                name: "b",
                node: 1,
                live: true,
            },
        ];
        self.chosen = [Link::None; 2];
        for node in 0..2 {
            self.link(node, self.start[node]);
        }
        self.told = "";
    }

    fn held(&self, node: usize) -> bool {
        self.handles.iter().any(|h| h.live && h.node == node)
    }

    /// Whether the program can still get to `node`: through a handle, or
    /// through the other node's `Rc` to it.
    fn reachable(&self, node: usize) -> bool {
        let other = 1 - node;
        self.nodes[node].alive
            && (self.held(node)
                || (self.held(other)
                    && self.nodes[other].alive
                    && self.nodes[other].link == Link::Strong))
    }

    /// Alive, and out of the program's reach for good.
    fn leaked(&self, node: usize) -> bool {
        self.nodes[node].alive && !self.reachable(node)
    }

    /// The value is dropped and the block given back.
    fn freed(&self, node: usize) -> bool {
        !self.nodes[node].alive && self.nodes[node].weak == 0
    }

    /// One strong owner of `node` goes away. At zero its value is dropped,
    /// and what the value pointed to loses an owner in turn.
    fn release(&mut self, node: usize) {
        let shared = &mut self.nodes[node];
        shared.strong = shared.strong.saturating_sub(1);
        if shared.strong > 0 || !shared.alive {
            return;
        }
        shared.alive = false;
        let link = std::mem::replace(&mut shared.link, Link::None);
        self.unlink(1 - node, link);
    }

    /// A pointer of kind `link` to `node` goes away.
    fn unlink(&mut self, node: usize, link: Link) {
        match link {
            Link::Strong => self.release(node),
            Link::Weak => self.nodes[node].weak = self.nodes[node].weak.saturating_sub(1),
            Link::None => {}
        }
    }

    /// Sets the field of `node` to a pointer of kind `to` to the other.
    fn link(&mut self, node: usize, to: Link) {
        let other = 1 - node;
        if !self.reachable(node) {
            self.told = if self.nodes[node].alive {
                "No handle leads to that node any more, so its field cannot be changed."
            } else {
                "That node's value has been dropped: it has no field left to set."
            };
            return;
        }
        if to != Link::None && !self.nodes[other].alive {
            self.told = "The other node's value has been dropped: there is nothing left to clone a pointer from.";
            return;
        }
        self.told = "";
        self.chosen[node] = to;
        // The new pointer is made before the old one is dropped, as in an
        // assignment.
        match to {
            Link::Strong => self.nodes[other].strong += 1,
            Link::Weak => self.nodes[other].weak += 1,
            Link::None => {}
        }
        let old = std::mem::replace(&mut self.nodes[node].link, to);
        self.unlink(other, old);
    }

    fn can_clone(&self) -> bool {
        self.held(0) && self.handles.iter().filter(|h| h.node == 0).count() < 3
    }

    fn clone_handle(&mut self) {
        if !self.can_clone() {
            return;
        }
        let name = if self.handles.iter().any(|h| h.name == "a2") {
            "a3"
        } else {
            "a2"
        };
        self.handles.push(Handle {
            name,
            node: 0,
            live: true,
        });
        self.nodes[0].strong += 1;
        self.told = "";
    }

    fn drop_handle(&mut self, name: &str) {
        let Some(handle) = self.handles.iter_mut().find(|h| h.name == name && h.live) else {
            return;
        };
        handle.live = false;
        let node = handle.node;
        self.release(node);
        self.told = "";
    }

    fn live_handles(&self) -> usize {
        self.handles.iter().filter(|h| h.live).count()
    }

    fn draw_node(&self, svg: &mut Svg, node: usize, top: f64) {
        let shared = self.nodes[node];
        let (class, state) = if self.freed(node) {
            ("lf-box lf-dash", "freed")
        } else if !shared.alive {
            ("lf-fill-warn", "value dropped")
        } else if self.leaked(node) {
            ("lf-fill-bad", "leaked")
        } else {
            ("lf-c2", "alive")
        };
        svg.rect((170.0, top, 220.0, 78.0), 6.0, class);
        svg.text(
            (182.0, top + 20.0),
            "lf-bold",
            &format!("Node {}", Self::NAMES[node]),
        );
        svg.text((380.0, top + 20.0), "lf-end lf-small lf-bold", state);
        if self.freed(node) {
            svg.text(
                (182.0, top + 44.0),
                "lf-small lf-muted",
                "the block went back to the allocator",
            );
            return;
        }
        svg.text(
            (182.0, top + 44.0),
            "lf-big",
            &format!("strong {} · weak {}", shared.strong, shared.weak),
        );
        let other = Self::NAMES[1 - node];
        if !shared.alive {
            svg.text(
                (182.0, top + 66.0),
                "lf-small",
                &format!("block kept until {other}'s Weak is gone"),
            );
            return;
        }
        let field = match shared.link {
            Link::None => "link: None".to_owned(),
            Link::Strong => format!("link: Some(Rc to {other})"),
            Link::Weak => format!("link: Weak to {other}"),
        };
        svg.text((182.0, top + 66.0), "lf-small lf-mono", &field);
    }

    fn draw_handles(&self, svg: &mut Svg) {
        let mut row = 0.0;
        for handle in &self.handles {
            let y = if handle.node == 0 {
                row += 1.0;
                26.0 * row
            } else {
                178.0
            };
            if handle.live {
                let label = format!(
                    "Drop the handle {}, an Rc to node {}",
                    handle.name,
                    Self::NAMES[handle.node]
                );
                svg.hit(&format!("drop:{}", handle.name), &label, |s| {
                    s.rect((10.0, y, 90.0, 22.0), 4.0, "lf-bit");
                    s.text(
                        (55.0, y + 15.0),
                        "lf-mid lf-small lf-mono lf-bold",
                        handle.name,
                    );
                });
                svg.arrow((100.0, y + 11.0), (169.0, y + 11.0), "lf-line");
            } else {
                svg.rect((10.0, y, 90.0, 22.0), 4.0, "lf-box lf-dash");
                svg.text(
                    (55.0, y + 15.0),
                    "lf-mid lf-small lf-muted",
                    &format!("{} dropped", handle.name),
                );
            }
        }
    }
}

impl Figure for Counts {
    fn size(&self) -> (u32, u32) {
        (400, 256)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((10.0, 14.0), "lf-small lf-muted", "stack: Rc handles");
        svg.text(
            (170.0, 14.0),
            "lf-small lf-muted",
            "heap: two counts and a value each",
        );
        self.draw_node(&mut svg, 0, 22.0);
        self.draw_node(&mut svg, 1, 150.0);
        self.draw_handles(&mut svg);
        // The links between the nodes.
        if self.nodes[0].alive && self.nodes[0].link == Link::Strong {
            svg.arrow((240.0, 100.0), (240.0, 149.0), "lf-line");
            svg.text((246.0, 129.0), "lf-small", "Rc");
        }
        if self.nodes[1].alive && self.nodes[1].link != Link::None {
            let weak = self.nodes[1].link == Link::Weak;
            svg.arrow(
                (330.0, 150.0),
                (330.0, 101.0),
                if weak { "lf-line lf-dash" } else { "lf-line" },
            );
            svg.text((336.0, 129.0), "lf-small", if weak { "Weak" } else { "Rc" });
        }
        svg.text(
            (200.0, 248.0),
            "lf-mid lf-small lf-muted",
            "press a handle on the stack to drop it",
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "forward",
                "A's link",
                &["None", "Rc to B"],
                usize::from(self.chosen[0] == Link::Strong),
            ),
            pick(
                "back",
                "B's link",
                &["None", "Rc to A", "Weak to A"],
                match self.chosen[1] {
                    Link::None => 0,
                    Link::Strong => 1,
                    Link::Weak => 2,
                },
            ),
            button("clone", "Rc::clone a handle to A", self.can_clone()),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(option) = action.picked("forward") {
            self.link(0, [Link::None, Link::Strong][option.min(1)]);
        }
        if let Some(option) = action.picked("back") {
            self.link(1, [Link::None, Link::Strong, Link::Weak][option.min(2)]);
        }
        if let Some(name) = action.hit("drop:") {
            self.drop_handle(name);
        }
        match action.pressed() {
            Some("clone") => self.clone_handle(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let [a, b] = self.nodes;
        let leaked = (0..2).filter(|node| self.leaked(*node)).count();
        let freed = (0..2).filter(|node| self.freed(*node)).count();
        let kept = self.nodes.iter().any(|n| !n.alive && n.weak > 0);
        let state = match (leaked, freed) {
            _ if kept => {
                " A's value was dropped at a strong count of 0; its block is kept until the last Weak to it has gone."
            }
            (2, _) => {
                " Both nodes are leaked: each keeps the other's strong count at 1, and no handle can reach them."
            }
            (1, _) => {
                " One node is leaked: nothing can reach it, and its count will never fall to 0."
            }
            (_, 2) => " Both values were dropped and both blocks are freed.",
            (_, 1) => " One block is freed.",
            _ => "",
        };
        format!(
            "Node A has a strong count of {} and a weak count of {}, node B has {} and {}, and {} on the stack.{state}{}{}",
            a.strong,
            a.weak,
            b.strong,
            b.weak,
            match self.live_handles() {
                1 => "1 handle is left".to_owned(),
                n => format!("{n} handles are left"),
            },
            if self.told.is_empty() { "" } else { " " },
            self.told
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let count = |holds: fn(&Self, usize) -> bool| (0..2).filter(|n| holds(self, *n)).count();
        all_wanted(goal, |key, want| match key {
            "leaked" => want.parse() == Ok(count(Self::leaked)),
            "freed" => want.parse() == Ok(count(Self::freed)),
            "handles" => want.parse() == Ok(self.live_handles()),
            "strong_a" => want.parse() == Ok(self.nodes[0].strong),
            "strong_b" => want.parse() == Ok(self.nodes[1].strong),
            "weak_a" => want.parse() == Ok(self.nodes[0].weak),
            "weak_b" => want.parse() == Ok(self.nodes[1].weak),
            "forward" => want == self.chosen[0].key(),
            "back" => want == self.chosen[1].key(),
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

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// The number a question of the lesson asks for.
    fn asked(key: &str) -> f64 {
        let lesson = ownership();
        let id = format!("rust.ownership.{key}");
        let question = lesson
            .questions()
            .find(|q| q.id == id)
            .unwrap_or_else(|| panic!("no question {key}"));
        match question.answer {
            Answer::Number { value, .. } => value,
            _ => panic!("{key} is not a number"),
        }
    }

    #[test]
    fn the_lesson_is_the_size_asked_for() {
        let lesson = ownership();
        assert_eq!(lesson.id, "rust.ownership");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions}");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        assert!(goals >= 2);
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(numbers >= 3);
        // Never more than two text steps in a row, and it ends on text.
        let mut run = 0;
        for step in &lesson.steps {
            run = if matches!(step, Step::Text { .. }) {
                run + 1
            } else {
                0
            };
            assert!(run <= 2);
        }
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.contains("What you can do now"))
        );
    }

    #[test]
    fn every_program_frees_what_it_allocates() {
        for (at, program) in PROGRAMS.iter().enumerate() {
            let mut moves = Moves::new(&fig("own-moves").set("program", program.key));
            assert_eq!(moves.program, at);
            assert!(
                program
                    .steps
                    .iter()
                    .all(|(line, _)| *line < program.lines.len())
            );
            assert!(program.lines.len() <= 10, "{} is too long", program.key);
            assert!(moves.readout().contains("None of the"));
            while !moves.done() {
                moves.act(&press("step"));
                assert!(!moves.draw().is_empty());
                assert!(moves.readout().starts_with("Step "));
            }
            let memory = moves.memory();
            assert!(memory.frames.is_empty(), "{}", program.key);
            assert_eq!(memory.allocs, memory.frees, "{}", program.key);
            assert_eq!(memory.live(), 0, "{}", program.key);
            assert!(moves.reached("done=1&live=0"));
        }
    }

    #[test]
    fn a_move_copies_the_header_and_nothing_else() {
        assert_eq!(asked("movebytes"), HEADER as f64);
        let mut moves = Moves::new(&fig("own-moves"));
        moves.act(&press("step"));
        let memory = moves.memory();
        assert_eq!((memory.stack_bytes, memory.heap_bytes), (HEADER, 5));
        moves.act(&press("step"));
        let memory = moves.memory();
        assert_eq!((memory.stack_bytes, memory.heap_bytes), (HEADER, 0));
        assert_eq!((memory.allocs, memory.frees, memory.live()), (1, 0, 1));
        let slots = &memory.frames[0].slots;
        assert!(slots[0].moved && !slots[1].moved);
        assert_eq!(slots[0].value, slots[1].value);
        assert!(moves.draw().contains("moved"));
        assert!(
            moves
                .readout()
                .contains("24 bytes on the stack and 0 bytes on the heap")
        );
        // An integer is copied and stays usable.
        moves.act(&press("step"));
        moves.act(&press("step"));
        let memory = moves.memory();
        let slots = &memory.frames[0].slots;
        assert_eq!(slots[2].value, Value::Int(5));
        assert_eq!(slots[3].value, Value::Int(5));
        assert!(!slots[2].moved);
        moves.act(&press("back"));
        assert!(moves.reached("at=3"));
        moves.act(&press("reset"));
        assert!(moves.reached("at=0&allocs=0"));
    }

    #[test]
    fn a_clone_allocates_and_a_call_frees_early() {
        let mut moves = Moves::new(&fig("own-moves").set("program", "clone"));
        moves.act(&press("step"));
        moves.act(&press("step"));
        let memory = moves.memory();
        assert_eq!((memory.allocs, memory.heap_bytes), (2, 5));
        assert!(moves.reached("live=2"));
        moves.act(&press("step"));
        assert_eq!(moves.memory().frames[0].slots[2].value, Value::Int(10));

        moves.act(&choose("program", 2));
        assert!(moves.reached("program=call&at=0"));
        for _ in 0..4 {
            assert!(!moves.reached("early=1"));
            moves.act(&press("step"));
        }
        // `count` has returned: its parameter freed the block, and `main`
        // goes on with the integer.
        assert!(moves.reached("early=1&frees=1&live=0&done=0"));
        let memory = moves.memory();
        assert_eq!(memory.frames.len(), 1);
        assert_eq!(memory.frames[0].slots[1].value, Value::Int(5));
        assert!(memory.short.contains("1 block freed"));

        moves.act(&choose("program", 3));
        for _ in 0..4 {
            moves.act(&press("step"));
        }
        // The string made in `make` now belongs to `main`: nothing freed.
        assert!(moves.reached("program=return&allocs=1&frees=0&live=1"));
        assert!(moves.draw().contains("main's frame"));
    }

    #[test]
    fn the_program_of_the_question_allocates_twice() {
        let mut moves = Moves::new(&fig("own-moves").set("program", "mix"));
        while !moves.done() {
            moves.act(&press("step"));
        }
        let memory = moves.memory();
        assert_eq!(asked("allocs"), memory.allocs as f64);
        assert_eq!((memory.allocs, memory.frees), (2, 2));
        // The lesson shows the same lines.
        let lesson = ownership();
        let question = lesson
            .questions()
            .find(|q| q.id.ends_with(".allocs"))
            .map(|q| q.prompt.clone())
            .unwrap_or_default();
        for line in PROGRAMS[4].lines {
            assert!(question.contains(line), "{line}");
        }
    }

    #[test]
    fn shared_borrows_overlap_and_a_push_among_them_is_refused() {
        let mut borrows = Borrows::new(&fig("own-borrows"));
        assert!(borrows.reached("ok=1&off=0&program=push"));
        assert!(borrows.draw().contains("compiles"));
        assert!(borrows.readout().contains("2 borrows outlive"));
        // `v.push(4);` is chosen: up one line, between the borrows and
        // their last use.
        borrows.act(&press("up"));
        let faults = borrows.check();
        assert_eq!(faults.len(), 1);
        assert_eq!(faults[0].code, "E0502");
        assert_eq!(
            faults[0].message(),
            "cannot borrow `v` as mutable because it is also borrowed as immutable"
        );
        assert_eq!(line_of(faults[0].at), 4);
        assert_eq!(
            faults[0].notes,
            [
                (0, "immutable borrow occurs here"),
                (3, "immutable borrow later used here")
            ]
        );
        assert!(borrows.reached("error=E0502&ok=0"));
        let drawing = borrows.draw();
        assert!(drawing.contains("error[E0502] on line 4"));
        assert!(drawing.contains("line 2: immutable borrow occurs here"));
        assert!(drawing.contains("lf-fill-bad"));
        // With the later use commented out the borrows end at once.
        borrows.act(&hit("line:2"));
        borrows.act(&press("switch"));
        assert!(borrows.reached("ok=1&off=1"));
        assert!(borrows.draw().contains("// println!"));
        borrows.act(&press("switch"));
        assert!(borrows.reached("ok=0&off=0"));
        // A use above the line that makes the reference finds no name.
        for _ in 0..4 {
            borrows.act(&press("up"));
        }
        assert!(borrows.reached("error=E0425"));
        assert!(borrows.readout().contains("cannot find value `first`"));
    }

    #[test]
    fn two_exclusive_borrows_are_parted_by_moving_one_use() {
        let mut borrows = Borrows::new(&fig("own-borrows").set("program", "mut"));
        let faults = borrows.check();
        assert_eq!(faults[0].code, "E0499");
        assert_eq!(line_of(faults[0].at), 3);
        assert_eq!(
            faults[0].notes,
            [
                (0, "first mutable borrow occurs here"),
                (2, "first borrow later used here")
            ]
        );
        assert!(!borrows.reached("ok=1&off=0"));
        // Switching the push off compiles, but is not what is asked.
        borrows.act(&hit("line:1"));
        borrows.act(&press("switch"));
        assert!(borrows.reached("ok=1") && !borrows.reached("ok=1&off=0"));
        borrows.act(&press("switch"));
        // `*last += 10;` up one line: the borrow ends before the push.
        borrows.act(&hit("line:2"));
        borrows.act(&press("up"));
        assert!(borrows.reached("ok=1&off=0"), "{}", borrows.readout());
        // A read of `v` while `last` is alive is the other E0502.
        borrows.act(&press("down"));
        borrows.act(&hit("line:1"));
        borrows.act(&press("switch"));
        borrows.act(&hit("line:3"));
        borrows.act(&press("up"));
        let faults = borrows.check();
        assert_eq!(
            faults[0].message(),
            "cannot borrow `v` as immutable because it is also borrowed as mutable"
        );
    }

    #[test]
    fn an_owner_cannot_be_moved_under_a_borrow() {
        let mut borrows = Borrows::new(&fig("own-borrows").set("program", "drop"));
        let faults = borrows.check();
        assert_eq!(faults[0].code, "E0505");
        assert_eq!(
            faults[0].message(),
            "cannot move out of `v` because it is borrowed"
        );
        borrows.act(&press("up"));
        assert!(borrows.reached("ok=1&off=0"));
        // Dropped first, `v` cannot be borrowed at all.
        borrows.act(&hit("line:1"));
        borrows.act(&press("up"));
        borrows.act(&press("up"));
        let faults = borrows.check();
        assert_eq!(faults[0].code, "E0382");
        assert_eq!(faults[0].notes, [(0, "value moved here")]);
    }

    #[test]
    fn no_line_both_uses_a_reference_and_touches_the_owner() {
        for listing in &LISTINGS {
            let kept: Vec<&str> = listing
                .stmts
                .iter()
                .filter(|s| s.kept)
                .filter_map(|s| s.defines)
                .collect();
            for stmt in listing.stmts {
                let uses_a_reference = stmt.uses.iter().any(|name| kept.contains(name));
                assert!(!(uses_a_reference && stmt.touch.is_some()), "{}", stmt.text);
                assert!(stmt.text.len() <= 29, "{} is too wide", stmt.text);
            }
            assert!(listing.selected < listing.stmts.len());
            assert!(listing.stmts.len() <= 5);
        }
    }

    #[test]
    fn a_vector_doubles_and_copies() {
        assert_eq!(growth(100), (128, 124));
        assert_eq!(asked("copied"), 124.0);
        assert_eq!(growth(4), (4, 0));
        assert_eq!(growth(5), (8, 4));
        let mut vector = Growth::new(&fig("own-vec"));
        assert!(vector.reached("len=0&cap=0"));
        assert!(vector.readout().contains("no heap block"));
        for pushes in 1..=16 {
            vector.act(&press("push"));
            let (cap, copied) = growth(pushes);
            assert!(vector.reached(&format!("len={pushes}&cap={cap}&copied={copied}")));
        }
        assert!(vector.reached("reallocs=2&copied=12"));
        // The drawing has no room for 32.
        assert!(!vector.can_push());
        vector.act(&press("push"));
        assert!(vector.reached("len=16"));
        assert!(
            vector
                .draw()
                .contains("block C on the heap: room for 16, 16 in use")
        );
        vector.act(&press("reset"));
        assert!(vector.reached("len=0&copied=0"));
    }

    #[test]
    fn a_reference_dangles_when_the_block_moves() {
        let goal = "dangling=1&since=1";
        let start = fig("own-vec").set("len", 3).set("cap", 4);
        let mut vector = Growth::new(&start);
        assert!(vector.reached("len=3&cap=4&held=0") && !vector.reached(goal));
        // Taken too soon, the next push has room.
        vector.act(&press("ref"));
        vector.act(&press("push"));
        assert!(vector.reached("dangling=0&since=1&len=4"));
        vector.act(&press("push"));
        assert!(vector.reached("dangling=1&since=2") && !vector.reached(goal));
        // Taken when the block is full, the next push moves it.
        let mut vector = Growth::new(&start);
        vector.act(&press("push"));
        vector.act(&press("ref"));
        assert!(vector.draw().contains("first points at v[0] in block A"));
        vector.act(&press("push"));
        assert!(vector.reached(goal), "{}", vector.readout());
        assert!(vector.reached("cap=8&len=5&copied=4&reallocs=1"));
        let drawing = vector.draw();
        assert!(drawing.contains("first dangles: block A was freed"));
        assert!(drawing.contains("block A: freed after its 4 elements were copied out"));
        assert!(vector.readout().contains("first dangles"));
        // After a second move it still points into the first block.
        let mut later = vector.clone();
        for _ in 0..4 {
            later.act(&press("push"));
        }
        assert!(later.reached("cap=16&reallocs=2&copied=12&dangling=1"));
        assert!(
            later
                .draw()
                .contains("block A: freed after its 4 elements were copied out")
        );
        // Letting go of it and taking it again gives a good one.
        vector.act(&press("ref"));
        vector.act(&press("ref"));
        assert!(vector.reached("dangling=0&since=0&held=1"));
    }

    #[test]
    fn the_borrow_checker_refuses_every_push_under_a_reference() {
        let mut vector = Growth::new(&fig("own-vec").set("len", 3).set("cap", 4));
        vector.act(&press("check"));
        assert!(vector.reached("checked=1&len=3"));
        vector.act(&press("ref"));
        // There is room, and it is refused all the same.
        vector.act(&press("push"));
        assert!(vector.reached("refused=1&len=3&dangling=0"));
        assert!(vector.draw().contains("error[E0502]"));
        assert!(vector.readout().contains("E0502"));
        vector.act(&press("ref"));
        vector.act(&press("push"));
        vector.act(&press("push"));
        assert!(vector.reached("refused=1&len=5&cap=8&held=0"));
    }

    #[test]
    fn a_cycle_of_rc_leaks_and_a_weak_link_does_not() {
        let goal = "freed=2&forward=rc&back=weak";
        let mut counts = Counts::new(&fig("own-rc"));
        assert!(counts.reached("strong_a=1&strong_b=1&handles=2&leaked=0&freed=0"));
        assert!(!counts.reached(goal));
        counts.act(&choose("forward", 1));
        counts.act(&choose("back", 1));
        assert!(counts.reached("strong_a=2&strong_b=2&forward=rc&back=rc"));
        counts.act(&hit("drop:a"));
        counts.act(&hit("drop:b"));
        assert!(counts.reached("leaked=2&handles=0&strong_a=1&strong_b=1&freed=0"));
        assert!(counts.draw().contains("leaked"));
        assert!(counts.readout().contains("Both nodes are leaked"));
        // Nothing can reach them now.
        counts.act(&choose("back", 2));
        assert!(counts.reached("leaked=2&back=rc"));
        assert!(counts.readout().contains("No handle leads to that node"));
        assert!(!counts.can_clone());

        counts.act(&press("reset"));
        counts.act(&choose("forward", 1));
        counts.act(&choose("back", 2));
        assert!(counts.reached("strong_a=1&weak_a=1&strong_b=2&weak_b=0"));
        counts.act(&hit("drop:a"));
        // A's value is gone, its block waits for B's Weak.
        assert!(counts.reached("strong_a=0&weak_a=1&strong_b=1&freed=0&leaked=0"));
        assert!(counts.draw().contains("value dropped"));
        counts.act(&hit("drop:b"));
        assert!(counts.reached(goal), "{}", counts.readout());
        assert!(counts.readout().contains("both blocks are freed"));
    }

    #[test]
    fn counts_follow_clones_and_drops() {
        let mut counts = Counts::new(&fig("own-rc"));
        counts.act(&press("clone"));
        counts.act(&press("clone"));
        assert!(counts.reached("strong_a=3&handles=4"));
        assert!(!counts.can_clone());
        assert!(counts.draw().contains("data-hit=\"drop:a3\""));
        counts.act(&hit("drop:a"));
        counts.act(&hit("drop:a"));
        assert!(counts.reached("strong_a=2&handles=3"));
        // B is kept alive through A alone, and goes when A goes.
        counts.act(&choose("forward", 1));
        counts.act(&hit("drop:b"));
        assert!(counts.reached("strong_b=1&freed=0&leaked=0"));
        counts.act(&hit("drop:a2"));
        counts.act(&hit("drop:a3"));
        assert!(counts.reached("freed=2&handles=0&leaked=0"));
        // A figure can start with its links made.
        let cycle = Counts::new(&fig("own-rc").set("forward", "rc").set("back", "weak"));
        assert!(cycle.reached("strong_b=2&weak_a=1&forward=rc&back=weak"));
    }
}
