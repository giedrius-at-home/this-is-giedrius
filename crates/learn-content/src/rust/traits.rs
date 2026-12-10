//! Lesson 3: traits, generics and what they cost.
//!
//! Its figures: a generic function and the copies the compiler makes of
//! it, a call through a vtable stepped, a lazy iterator chain pulled one
//! element at a time, and a closure with the struct the compiler builds
//! for it.
//!
//! Every size, offset and compiler message here was taken from rustc 1.99
//! on AArch64 Linux; the tests hold the tables that came out.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![traits()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "trait-mono" => Box::new(Mono::new(spec)),
        "trait-vtable" => Box::new(Dispatch::new(spec)),
        "trait-iter" => Box::new(Chain::new(spec)),
        "trait-closure" => Box::new(Capture::new(spec)),
        _ => return None,
    })
}

/// A pointer, and so a reference, on a 64-bit machine.
const WORD: usize = 8;
/// A pointer to a `dyn Trait`: the data and the vtable.
const FAT: usize = 2 * WORD;
/// What a vtable holds before its methods: drop, size, alignment.
const VTABLE_HEAD: usize = 3 * WORD;
/// `Shape` has two methods, so its vtables are 40 bytes.
const VTABLE_BYTES: usize = VTABLE_HEAD + 2 * WORD;

fn traits() -> Lesson {
    Lesson::new("rust", "traits", "Traits, generics and what they cost", 22)
        .summary("Choose between generics and dyn Trait knowing what each compiles to, follow a call through a vtable, and predict what an iterator chain and a closure cost.")
        .text(
            r#"
In Python, `shape.area()` works on anything that has an `area` method, and you find out while the program runs whether it does. Rust wants the same freedom, one piece of code working on many types, checked before the program runs and free while it does. The tool is the **trait**: a named set of methods that a type promises to have.

```rust
trait Shape {
    fn area(&self) -> f64;
    fn name(&self) -> &'static str;
}

struct Circle { r: f64 }
struct Square { side: f64 }
struct Triangle { base: f64, height: f64 }

impl Shape for Circle {
    fn area(&self) -> f64 { std::f64::consts::PI * self.r * self.r }
    fn name(&self) -> &'static str { "circle" }
}

impl Shape for Square {
    fn area(&self) -> f64 { self.side * self.side }
    fn name(&self) -> &'static str { "square" }
}
```

The `trait` block is the promise. Each `impl Shape for …` block is one type keeping it (`Triangle` has one too). A trait may also give a method a default body, which every implementor gets unless it writes its own.

Implementing a trait adds nothing to the value: a `Circle` is still 8 bytes, one `f64`. What this lesson is about is the code that calls `area` without knowing which type it holds. The compiler has two ways to build that code, and you choose between them every time you write a function.
"#,
        )
        .text(
            "
The first way is a **generic** function with a **bound**:

```rust
fn describe<T: Shape>(s: &T) -> String {
    format!(\"{} of area {:.2}\", s.name(), s.area())
}
```

`T: Shape` reads \"any type `T` that implements `Shape`\". Inside, you may use what the bound promises and nothing more, and that is checked once, where the function is written.

Then the compiler does the plainest thing there is. For every concrete type the function is called with, it compiles a separate copy with `T` filled in. This is **monomorphisation**. A program that calls `describe` on a `Circle`, a `Square`, a `Triangle` and a second `Circle` holds three functions, and `nm` lists them (`-C` turns the symbols back into Rust names; `describe` carries `#[inline(never)]` here so that the optimiser does not fold the copies into `main`):

```
$ rustc -O shapes.rs
$ nm -C shapes | grep describe
0000000000008ce8 t shapes::describe::<shapes::Circle>
0000000000008d5c t shapes::describe::<shapes::Square>
0000000000008dc4 t shapes::describe::<shapes::Triangle>
```

Each copy knows its type, so `s.area()` is a call to one known function, and usually not even a call: the optimiser **inlines** it, pasting the multiplication into the copy. This is **static dispatch**, and it is why generic Rust runs as fast as code written by hand for one type.

The price is paid elsewhere. Machine code grows with the number of types (those three copies are 116, 104 and 104 bytes on this ARM server), and so does compile time, because every copy is optimised by itself. `Vec<T>`, `Option<T>` and `HashMap<K, V>` work the same way: `Vec<u8>` and `Vec<f64>` share their source, not their machine code.
",
        )
        .figure(
            fig("trait-mono"),
            "Six calls of `describe` in a program. Press a call to switch it on or off, and watch which copies the binary must hold. The slider sets how much machine code one copy is.",
        )
        .goal(
            "fivecalls",
            "Switch on five of the six calls so that the compiler still makes only three copies.",
            fig("trait-mono"),
            "calls=5&copies=3",
            "Copies are counted by type, not by call. `a` and `c` are both `Circle`, `b` and `e` both `Square`: those four calls need two copies. The fifth call must add one type, so it is `d` or `f`, and the other stays off. Calling a generic function a thousand times with one type costs one copy; calling it once each with a thousand types costs a thousand.",
        )
        .hint("Two calls with the same type share one copy. Which types appear twice?")
        .text(
            "
The second way keeps one copy of the function and finds the method while the program runs:

```rust
fn describe(s: &dyn Shape) -> String {
    format!(\"{} of area {:.2}\", s.name(), s.area())
}
```

`dyn Shape` means \"a value of some type that implements `Shape`; which one is not known here\". Its size is not known either, so it always sits behind a pointer: `&dyn Shape`, `Box<dyn Shape>`, `Arc<dyn Shape>`. The layout lesson showed that such a pointer is **fat**: two words, 16 bytes. The first points at the value. The second points at the type's **vtable**, a small read-only table that the compiler writes once for each pair of type and trait:

- at offset 0, the address of the code that drops a value of the type (0 when there is nothing to drop);
- at offset 8, the type's size, and at 16 its alignment;
- from offset 24, the address of each method, in the order the trait declares them.

For `Shape` that is 3 + 2 words: 40 bytes for each type. A call `s.area()` becomes two steps: load the address stored at offset 24 of the vtable, then jump there, passing the data pointer as `self`. This is **dynamic dispatch**.

The value itself is the same as before. One `Circle` can be handed to generic code as `&Circle` and to this function as `&dyn Shape`, because the vtable pointer travels in the reference and not in the value.
",
        )
        .figure(
            fig("trait-vtable"),
            "A call through `&dyn Shape`, one step at a time. Pick the type and the method, then step: see which slot of the table is read and where the processor jumps. The addresses are made up; the offsets and sizes are the real ones.",
        )
        .goal(
            "dyncall",
            "Make the processor jump to `Triangle`'s `name`.",
            fig("trait-vtable"),
            "type=triangle&method=name&jumped=1",
            "The calling code is the same two instructions whatever the type: `ldr x8, [x1, #32]`, then `blr x8`. `name` is the trait's second method, so its slot is at 24 + 8 = 32. Only the table differs: picking `Triangle` changed the vtable pointer in `s`, and with it the address found in the slot. The size in the table changed too, from 8 to 16, because a `Triangle` is two `f64`. That entry is how `Box<dyn Shape>` knows how much memory to give back when it is dropped.",
        )
        .hint("Pick the type and the method first, then step until the jump has been made.")
        .number(
            "boxsize",
            "A `Vec<Box<dyn Shape>>` holds 1 000 000 shapes. How many megabytes is the vector's buffer, counting only the boxes and not what they point at? (1 MB = 10⁶ bytes.)",
            1_000_000.0 * FAT as f64 / 1e6,
            "MB",
            "Each `Box<dyn Shape>` is a fat pointer, 16 bytes: 16 MB of pointers before a single shape is stored. `Box<Circle>` is a thin pointer, 8 bytes, so a `Vec<Box<Circle>>` would be 8 MB. A `Vec<Circle>` has no pointers at all: 8 MB of radii side by side, which a loop walks at one cache miss for every 8 values. The boxed vector adds a heap block for each shape and a pointer to chase to reach it, the linked list of the caches lesson again.",
        )
        .hint("How many bytes is one pointer to a `dyn` value?")
        .text(
            "
What does the indirection cost? Here is `2.0 * s.area()` compiled both ways with `rustc -O` on this ARM server:

```
twice_static:                 // s: &Square, in x0
    ldr   d0, [x0]            // load side
    fmul  d0, d0, d0          // side * side: area, inlined
    fadd  d0, d0, d0          // 2.0 * area
    ret

twice_dyn:                    // s: &dyn Shape; x0 = data, x1 = vtable
    stp   x29, x30, [sp, #-16]!
    mov   x29, sp
    ldr   x8, [x1, #24]       // the address of area, from the vtable
    blr   x8                  // call it
    fadd  d0, d0, d0
    ldp   x29, x30, [sp], #16
    ret
```

The load and the call are cheap in themselves: a few cycles, when the processor guesses the destination. An indirect call is a branch whose *target* must be predicted, and the predictor goes by where this call went before. A loop over shapes of one type is predicted almost always. Shapes of mixed types in no order are not, and each wrong guess costs the ten to twenty cycles of the pipeline lesson.

The larger loss is what the compiler can no longer do. It cannot inline a function it cannot name, so it cannot merge the method into the loop around it, keep values in registers across it, or use SIMD. Summing the areas of a `&[Square]` compiles to a loop with no call in it that multiplies two squares in one instruction; over a `&[Box<dyn Shape>]` it is one call for each element.

So `dyn` is fine around work that is large beside a call (a layer of a model, a reader for a file format, a request handler) and dear around work that is tiny (one multiplication for each element).

Two neighbours, for comparison. Python looks `area` up by name while the program runs, in the dictionaries of the object and its class, on every call (recent versions remember the answer at the call site, and still have to check it). C++ has both of Rust's ways: templates are monomorphised and `virtual` functions go through a vtable. But C++ stores the vtable pointer inside every object, where Rust keeps it in the reference, so a Rust value pays nothing for traits it is not used through.
",
        )
        .number(
            "saved",
            "All six calls are on: four types, `Circle`, `Square`, `Triangle` and `Rect`. One copy of the function is 400 bytes of machine code and one vtable is 40 bytes. How many bytes does the `&dyn Shape` version save against the generic one? Work it out, then switch the parameter in the figure to check.",
            Mono::saved(4, 400) as f64,
            "bytes",
            "Generic: 4 copies × 400 = 1 600 bytes. With `&dyn Shape`: one copy and four tables, 400 + 4 × 40 = 560 bytes. The difference is 1 040. For each type you pay 40 bytes of table in place of 400 bytes of code, and real functions are longer than this one. That is why a library that is generic over everything makes large binaries and slow builds. A common middle way is a thin generic shell around one plain function: the standard library's `fs::read` accepts any `AsRef<Path>`, converts it, and calls an inner function that is compiled once.",
        )
        .with(fig("trait-mono").set("pick", 1).set("on", "123456"))
        .hint("Count copies by type for the generic version. The `dyn` version has one copy, and one table for each type.")
        .text(
            "
Not every trait can be used as `dyn`. The vtable holds one fixed address for each method, and the caller knows nothing about the type. So a trait is **dyn compatible** (older texts say *object safe*) only if each of its methods is called on a value (it has a `self`), has no type parameters of its own (each would need a slot for every type there is), and does not use `Self` anywhere else in its arguments or its result (the caller does not know which type that is). A method marked `where Self: Sized` is excused from all three: it is kept out of the vtable. This is why there is no `dyn Clone`: `clone` returns `Self`. Add `fn scaled(&self, by: f64) -> Self;` to `Shape`, and every `dyn Shape` in the program is refused, with the method that is in the way named:

```
error[E0038]: the trait `Shape` is not dyn compatible
  ...because method `scaled` references the `Self` type in its return type
```

Two shorthands use the word `impl`:

- In **argument position**, `fn describe(s: &impl Shape)` is the generic function again, written without naming `T`. It is monomorphised, one copy for each type.
- In **return position**, `fn evens() -> impl Iterator<Item = u32>` says \"I return one concrete type that implements this, and I am not telling you its name\". The caller gets static dispatch and no allocation. It is how you return a closure or an iterator chain, whose types cannot be written down.

A rule of thumb: write generics first. Use `dyn` when values of different types must share one collection or one field, when the set of types is open (plug-ins), or to cut code size and build time where speed does not matter.
",
        )
        .choice(
            "returns",
            "Does this compile, and why?

```rust
fn make(round: bool) -> impl Shape {
    if round {
        Circle { r: 1.0 }
    } else {
        Square { side: 1.0 }
    }
}
```",
            &[
                "Yes: the caller gets whichever shape was made and calls it through a vtable.",
                "No: `impl Shape` stands for one concrete type, and the two branches have different types.",
                "Yes: `make` is monomorphised, one copy returning `Circle` and one returning `Square`.",
                "No: a function cannot return a trait's implementor without putting it in a `Box`.",
            ],
            1,
            "The compiler answers with error E0308, \"`if` and `else` have incompatible types\": expected `Circle`, found `Square`. `impl Shape` in return position is static dispatch: one hidden type, fixed when `make` is compiled, with its size known to the caller. Monomorphisation cannot help, because copies are chosen by the types at the call, at compile time, and here the choice hangs on a `bool` that exists only while the program runs. A choice made at run time needs dispatch at run time: return `Box<dyn Shape>` and box both values (the compiler's own suggestion), or return an `enum` of the two shapes. Returning `impl Shape` with a single type needs no box at all.",
        )
        .text(
            "
The trait you will use most is `Iterator`. All of it rests on one method:

```rust
trait Iterator {
    type Item;
    fn next(&mut self) -> Option<Self::Item>;
    // and dozens of methods with default bodies: map, filter, take, sum, collect …
}
```

`Item` is an **associated type**: a type that each implementor chooses once. (Had it been a parameter, `Iterator<T>`, one type could be an iterator of `u8` and of `String` at once, and every use would have to say which.) You name it in a bound: `impl Iterator<Item = u32>`.

Adaptors such as `map` and `filter` do no work. Each returns a small struct that wraps the iterator before it and holds the closure. So `list.into_iter().map(f).filter(g).take(2)` is a value of type `Take<Filter<Map<…>>>`, and making it runs neither closure. Iterators are **lazy**.

Work happens only when a **consumer** (`collect`, `sum`, `count`, a `for` loop) calls `next` on the outermost struct, which calls `next` on the one inside it, and so on down to the list. One element is **pulled** through the whole chain before the next is touched:

```rust
let list = [1, 2, 3, 4, 5, 6];
let kept: Vec<i32> = list
    .into_iter()
    .map(|x| { println!(\"map {x}\"); x * 3 })
    .filter(|x| { println!(\"  filter {x}\"); x % 2 == 0 })
    .take(2)
    .collect();
```

```
map 1
  filter 3
map 2
  filter 6
map 3
  filter 9
map 4
  filter 12
```

`kept` is `[6, 12]`, and 5 and 6 were never looked at. Leave out `collect` and nothing is printed at all. The compiler sees it coming:

```
warning: unused `std::iter::Take` that must be used
  = note: iterators are lazy and do nothing unless consumed
```
",
        )
        .figure(
            fig("trait-iter"),
            "The same chain. Each press of Step pulls one more element out of the list and takes it as far as it gets. Read the table row by row. Then switch the consumer off and step again. Press a number in the list to change it.",
        )
        .goal(
            "mapthree",
            "As it stands, a full run calls the `map` closure four times. Change what you like (the list, `take`, the order of the chain) so that a finished run calls it exactly three times.",
            fig("trait-iter"),
            "done=1&map=3",
            "There are two kinds of answer. Keep `map` first and arrange that the element that fills `take` is the third one pulled: with the list starting 1, 2, 4 and `take(2)`, three elements are pulled and mapped. Or put `filter` first with `take(3)`: now `filter` runs on all six elements and `map` only on the three that pass. `take` does not cut the list; it stops asking, and what is never asked for is never computed. When the closure in `map` is the dear one (parsing a record, decoding an image), filter first.",
        )
        .hint("`map` runs once for each element that reaches it. What reaches it depends on the list, on where `take` stops asking, and on whether `filter` stands in front.")
        .number(
            "calls",
            "How many closure calls does this make in all, counting both closures?

```rust
let list = [3, 8, 5, 4, 7, 6];
let out: Vec<i32> = list
    .into_iter()
    .filter(|x| x % 2 == 0)
    .map(|x| x * 3)
    .take(2)
    .collect();
```",
            Chain::closure_calls([3, 8, 5, 4, 7, 6], false, 2) as f64,
            "calls",
            "Six. Follow the pulls: 3 is tested and dropped; 8 is tested, kept and mapped, and `take` has one; 5 is tested and dropped; 4 is tested, kept and mapped, and `take` has two and stops asking. That is 4 calls of the `filter` closure and 2 of `map`, and `out` is `[24, 12]`. The 7 and the 6 are never touched. An eager version, which filters the whole list and then maps the result, would make 6 + 3 = 9 calls and build a list in between.",
        )
        .hint("Go element by element. `filter` sees every element that is pulled; `map` sees only those that pass; the pulling ends when `take` has two.")
        .text(
            "
Lazy does not mean slow. Every adaptor's `next` is a small generic function, monomorphised for its exact closure and inlined into the one around it, so the chain collapses into a single loop. Compiled with `rustc -O` on this ARM server, these two functions come out as the same 87 instructions (two neighbours swap places), SIMD loop included:

```rust
pub fn chain(v: &[u32]) -> u32 {
    v.iter().map(|x| x * 3).filter(|x| x % 2 == 0).sum()
}

pub fn by_hand(v: &[u32]) -> u32 {
    let mut total = 0;
    let mut i = 0;
    while i < v.len() {
        let x = v[i] * 3;
        if x % 2 == 0 {
            total += x;
        }
        i += 1;
    }
    total
}
```

Compare NumPy's `b = a * 3; b[b % 2 == 0].sum()`. Each step is a fast compiled loop, but each runs to the end of the array and allocates a whole temporary before the next begins: several passes over memory where the Rust chain makes one and allocates nothing.

The collapse depends on how closures are typed. A **closure** such as `|x| x * factor` is not a pointer to a function. For each closure you write, the compiler invents a struct with one field for every outside variable, or field of one, that the body uses (its **captures**), and implements the call for that struct. Every closure has a type of its own with no name, even two that read the same. That is exactly what monomorphisation wants: `map` is compiled for *this* closure and can inline its body. A closure that captures nothing is a struct with no fields: zero bytes.
",
        )
        .text(
            "
How a variable is captured follows from what the body does with it. The compiler takes the least it can:

- the body only reads it: the struct holds a `&T`;
- the body changes it: a `&mut T`;
- the body gives it away or drops it: the `T` itself.

Writing `move` before the bars overrides this: everything the body uses is taken by value (a copy, for `Copy` types). You need it when the closure must outlive the variables around it, as in `thread::spawn` or when a function returns a closure.

What the body does with its captures also decides which of three traits the closure gets, and so how it may be called:

- **`FnOnce`**: it can be called once, because the call consumes the closure. Every closure is at least this.
- **`FnMut`**: it can be called many times, through `&mut self`. It may change its captures but not give them away.
- **`Fn`**: it can be called many times through `&self`, so also from several places at once. It only reads.

A function that takes a closure asks for the weakest of the three it can live with: `thread::spawn` asks for `FnOnce`, `Iterator::map` for `FnMut`.

When closures of different types must share one field or one `Vec`, their type is erased like any other: `Box<dyn Fn(f64) -> f64>` is a fat pointer, 16 bytes, to the closure's struct on the heap and to a vtable that holds its call.
",
        )
        .figure(
            fig("trait-closure"),
            "A closure over two variables. Choose what its body does with each and whether it is `move`: the figure shows the struct the compiler builds, its size, and which of the three traits it gets. Then call it, and try a body that drops `name`.",
        )
        .number(
            "capture",
            "How many bytes is `label`, as `size_of_val(&label)` reports it?

```rust
let name = String::from(\"resnet\");
let layers = 50_u32;
let half = true;
let label = move || format!(\"{name}-{layers}{}\", if half { \"-fp16\" } else { \"\" });
```",
            layout(&[(24, 8), (4, 4), (1, 1)]).0 as f64,
            "bytes",
            "`move` takes all three by value: a `String` header of 24 bytes, a `u32` of 4 and a `bool` of 1, which is 29. The struct is aligned like its strictest field, to 8, so its size is rounded up to 32, with 3 bytes of padding, by the rules of the layout lesson. The six letters of \"resnet\" stay on the heap where they were: a move copies the header only. Without `move` the body only reads, so the closure would hold three references: 24 bytes.",
        )
        .hint("With `move`, the fields are the values themselves: a `String`, a `u32` and a `bool`. Then round up to the alignment.")
        .goal(
            "counter",
            "Build a closure of 4 bytes that counts its own calls. Call it three times, so that the count inside it is 3 while `hits` outside is still 0.",
            fig("trait-closure"),
            "size=4&inner=3&outer=0",
            "The body is `hits += 1`, `name` is not used, and the closure is `move`. A `u32` is `Copy`, so `move` copies `hits` into the closure, whose only field is then a `u32`: 4 bytes. `hits += 1` now changes that field and not the variable outside, which stays 0. The closure changes its own state, so it is `FnMut` and not `Fn`, and it must be bound with `let mut`. rustc even warns that the `value captured by hits is never read` and asks: `did you mean to capture by reference instead?` Without `move` the field would be a `&mut u32` of 8 bytes, and the outer `hits` would count. This closure borrows nothing, so it may be returned from its function or handed to another thread.",
        )
        .hint("A closure of 4 bytes holds a `u32` and nothing else: no reference, and no `String`.")
        .text(
            "
A few standard traits are the vocabulary of every Rust interface. Most you get by writing `#[derive(...)]` above a type, which generates the obvious `impl` if every field has the trait too:

- `Debug`: printing with `{:?}`. Derive it on everything.
- `Clone`: a copy made on request by `.clone()`. `Copy`: a plain copy of the bytes on every assignment, only for types that own nothing.
- `PartialEq` and `Eq`: the `==` operator. `Eq` adds the promise that every value equals itself, which `f64` cannot make, because NaN ≠ NaN.
- `Hash`: needed, with `Eq`, to be a key in a `HashMap` or a `HashSet`.
- `PartialOrd` and `Ord`: `<` and sorting. `Ord` is a total order, which `sort` and the keys of a `BTreeMap` need. Floats have only `PartialOrd`.
- `Default`: a value from nothing, `T::default()`.

Others you write yourself: `From<T>` (a conversion that cannot fail), `AsRef<T>` (a cheap borrow as another type: `fn open(p: impl AsRef<Path>)` takes a `&str`, a `String` or a `PathBuf`), `Deref` (what lets a `&String` pass where a `&str` is wanted), `Drop` (the destructor). One you get without asking: `Sized`, meaning the size is known at compile time. It is a silent bound on every type parameter, and `dyn Shape`, `[T]` and `str` are types that lack it, which is why they live behind pointers.

One `impl` can cover types without end. The standard library has `impl<T: Display> ToString for T`, so whatever can be printed has `to_string()`, and an `impl` of `Into<U>` for every `T` where `U: From<T>`, so writing `From` gives you `.into()` as well. These are **blanket implementations**.

What stops two crates from implementing one trait for one type in two ways? The **orphan rule**: you may write `impl Trait for Type` only if the trait or the type is defined in your own crate. Try `impl fmt::Display for Vec<u8>` and you get:

```
error[E0117]: only traits defined in the current crate can be implemented for types defined outside of the crate
```

The way round is a type of your own around the foreign one, `struct Bytes(Vec<u8>);`, called a **newtype**. It is the same bytes as the `Vec` inside it, and it is yours to implement traits for.
",
        )
        .multi(
            "hashkey",
            "You want to count training runs by their configuration:

```rust
struct Config {
    model: String,
    layers: u32,
    lr: f64,
}

let mut runs: HashMap<Config, u32> = HashMap::new();
```

Tick every statement that is true.",
            &[
                "`Config` needs `Eq` and `Hash` to be a key.",
                "`#[derive(PartialEq, Eq, Hash)]` on `Config` as it stands compiles.",
                "With the rate stored as its bits, `lr: u64` filled from `f64::to_bits`, that derive compiles.",
                "If `Config` came from someone else's crate, you could write `impl Hash for Config` in yours, since `Hash` is a standard trait.",
                "`#[derive(Debug, Clone)]` on `Config` as it stands compiles.",
            ],
            &[0, 2, 4],
            "A `HashMap` finds a key by hashing it and then comparing, so its key type must be `Eq + Hash`. A derive works only if every field has the trait, and `f64` has neither `Eq` nor `Hash`: the compiler says that the trait bound `f64: Eq` is not satisfied. A float is a poor key in any case, since NaN never equals itself. Its bit pattern as a `u64` is an honest key, and then the derive goes through. `String`, `u32` and `f64` are all `Debug` and `Clone`, so that derive is fine. The fourth statement breaks the orphan rule: `Hash` belongs to the standard library and `Config` to the other crate, so neither is yours. You would wrap `Config` in a newtype and implement `Hash` for that.",
        )
        .hint("A derive asks the same trait of every field. Which of `String`, `u32` and `f64` can be compared with `Eq`? And whose are the trait and the type in the fourth statement?")
        .text(
            "
**What you can do now**

- Count the copies a generic function compiles to, and say what `dyn` gives for one copy: a 16-byte pointer, a vtable for each type, and a call that cannot be inlined.
- Follow a call through a vtable: the slot of method n is at offset 24 + 8 × n.
- Choose between `T: Trait`, `impl Trait` and `dyn Trait`, and tell when a trait cannot be made `dyn`.
- Predict which closure of a lazy chain runs how often, and why the chain costs no more than a loop.
- Work out a closure's size from its captures, and which of `Fn`, `FnMut` and `FnOnce` it is.
- Pick the derives and bounds a type needs, and get past the orphan rule with a newtype.

Next: errors, panics and unwinding.
",
        )
}

/// The width of one character of `lf-mono lf-small` text.
const MONO: f64 = 6.6;

/// A slider's value as a whole stop between `min` and `max`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn stop(value: f64, min: usize, max: usize) -> usize {
    if value.is_finite() {
        (value.round().max(0.0) as usize).clamp(min, max)
    } else {
        min
    }
}

/// The parameter `name` as a whole number between `min` and `max`.
fn whole(spec: &FigureSpec, name: &str, default: usize, (min, max): (usize, usize)) -> usize {
    usize::try_from(spec.whole(name, i64::try_from(default).unwrap_or(0)))
        .unwrap_or(default)
        .clamp(min, max)
}

/// A count of bytes as it is read: "1 200 bytes", "1 byte".
fn byte_count(n: usize) -> String {
    format!(
        "{} {}",
        grouped(n as u128),
        if n == 1 { "byte" } else { "bytes" }
    )
}

// Monomorphisation: calls, and the copies they make.

/// The calls of `describe` in the program: the variable and its type.
const SITES: [(&str, &str); 6] = [
    ("a", "Circle"),
    ("b", "Square"),
    ("c", "Circle"),
    ("d", "Triangle"),
    ("e", "Square"),
    ("f", "Rect"),
];

/// A generic function, the calls that are switched on, and what the
/// compiler must put in the binary for them.
#[derive(Clone, Debug)]
pub struct Mono {
    on: [bool; 6],
    /// The parameter is `&dyn Shape`, not `&T`.
    dynamic: bool,
    /// Bytes of machine code in one compiled copy.
    body: usize,
    /// The owner may switch between the two kinds of parameter.
    choice: bool,
}

impl Mono {
    /// `on` names the calls that start switched on ("125"), `body` the
    /// bytes of one copy, `dyn` starts with `&dyn Shape`, and `pick`
    /// shows the control that switches between the two.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut on = [false; 6];
        for digit in spec.text("on", "12").chars().filter_map(|c| c.to_digit(10)) {
            if let Some(site) = (digit as usize).checked_sub(1).and_then(|i| on.get_mut(i)) {
                *site = true;
            }
        }
        Self {
            on,
            dynamic: spec.flag("dyn"),
            body: whole(spec, "body", 400, (100, 2000)) / 100 * 100,
            choice: spec.flag("pick"),
        }
    }

    fn calls(&self) -> usize {
        self.on.iter().filter(|on| **on).count()
    }

    /// The different types among the calls that are on, in order.
    fn types(&self) -> Vec<&'static str> {
        let mut types = Vec::new();
        for ((_, kind), on) in SITES.iter().zip(self.on) {
            if on && !types.contains(kind) {
                types.push(*kind);
            }
        }
        types
    }

    /// Compiled copies of the function.
    fn copies(&self) -> usize {
        if self.dynamic {
            usize::from(self.calls() > 0)
        } else {
            self.types().len()
        }
    }

    fn vtables(&self) -> usize {
        if self.dynamic { self.types().len() } else { 0 }
    }

    /// Code and tables, in bytes.
    fn bytes(&self) -> usize {
        self.copies() * self.body + self.vtables() * VTABLE_BYTES
    }

    /// What `&dyn Shape` saves against generics for `types` types and a
    /// copy of `body` bytes.
    fn saved(types: usize, body: usize) -> usize {
        types * body - (body + types * VTABLE_BYTES)
    }

    fn signature(&self) -> &'static str {
        if self.dynamic {
            "fn describe(s: &dyn Shape) -> String"
        } else {
            "fn describe<T: Shape>(s: &T) -> String"
        }
    }
}

/// The tint of a type, the same wherever it is drawn.
fn tint(kind: &str) -> &'static str {
    match kind {
        "Circle" => "lf-c1",
        "Square" => "lf-c2",
        "Triangle" => "lf-c3",
        _ => "lf-c4",
    }
}

impl Figure for Mono {
    fn size(&self) -> (u32, u32) {
        (400, 302)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text((200.0, 16.0), "lf-mid lf-mono lf-small", self.signature());
        svg.text(
            (100.0, 38.0),
            "lf-mid lf-small lf-muted",
            "calls in the source",
        );
        svg.text((300.0, 38.0), "lf-mid lf-small lf-muted", "in the binary");
        for (i, ((var, kind), on)) in SITES.iter().zip(self.on).enumerate() {
            let y = 46.0 + i as f64 * 34.0;
            let label = format!(
                "Call describe(&{var}), a {kind}: {}",
                if on { "on" } else { "off" }
            );
            svg.hit(&format!("site:{i}"), &label, |s| {
                s.rect(
                    (8.0, y, 184.0, 30.0),
                    5.0,
                    if on { tint(kind) } else { "lf-box" },
                );
                s.text(
                    (14.0, y + 19.0),
                    if on {
                        "lf-mono lf-small"
                    } else {
                        "lf-mono lf-small lf-muted"
                    },
                    &format!("describe(&{var})"),
                );
                s.text(
                    (186.0, y + 19.0),
                    if on {
                        "lf-end lf-small"
                    } else {
                        "lf-end lf-small lf-muted"
                    },
                    &format!("{kind}, {}", if on { "on" } else { "off" }),
                );
            });
        }
        // What the calls that are on force into the binary.
        let types = self.types();
        let mut row = 0;
        let mut item = |svg: &mut Svg, class: &str, name: &str, size: usize| {
            let y = 46.0 + f64::from(row) * 34.0;
            svg.rect((208.0, y, 184.0, 30.0), 5.0, class);
            svg.text((214.0, y + 19.0), "lf-mono lf-small", name);
            svg.text((387.0, y + 19.0), "lf-end lf-small", &format!("{size} B"));
            row += 1;
        };
        if self.dynamic {
            if !types.is_empty() {
                item(&mut svg, "lf-box", "describe", self.body);
            }
            for kind in &types {
                item(
                    &mut svg,
                    tint(kind),
                    &format!("vtable: {kind}"),
                    VTABLE_BYTES,
                );
            }
        } else {
            for kind in &types {
                item(
                    &mut svg,
                    tint(kind),
                    &format!("describe::<{kind}>"),
                    self.body,
                );
            }
        }
        if types.is_empty() {
            svg.text(
                (300.0, 66.0),
                "lf-mid lf-small lf-muted",
                "no call, so no code",
            );
        }
        let total = if self.dynamic {
            format!(
                "{} + {} · {}",
                counted(self.copies(), "copy", "copies"),
                counted(self.vtables(), "vtable", "vtables"),
                byte_count(self.bytes())
            )
        } else {
            format!(
                "{} · {}",
                counted(self.copies(), "copy", "copies"),
                byte_count(self.bytes())
            )
        };
        svg.text((200.0, 272.0), "lf-mid lf-big", &total);
        svg.text(
            (200.0, 292.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "{} of {} (an estimate: {} B a copy)",
                counted(self.calls(), "call", "calls"),
                counted(types.len(), "type", "types"),
                self.body
            ),
        );
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let mut controls = vec![slider(
            "body",
            "Machine code in one copy",
            (100.0, 2000.0, 100.0),
            self.body as f64,
            byte_count(self.body),
        )];
        if self.choice {
            controls.push(pick(
                "param",
                "Parameter",
                &["s: &T, generic", "s: &dyn Shape"],
                usize::from(self.dynamic),
            ));
        }
        controls
    }

    fn act(&mut self, action: &Action) {
        if let Some(site) = action.hit("site:").and_then(|i| i.parse::<usize>().ok())
            && let Some(on) = self.on.get_mut(site)
        {
            *on = !*on;
        }
        if let Some(body) = action.set("body") {
            self.body = stop(body / 100.0, 1, 20) * 100;
        }
        if let Some(param) = action.picked("param") {
            self.dynamic = param == 1;
        }
    }

    fn readout(&self) -> String {
        let (calls, types) = (self.calls(), self.types().len());
        if calls == 0 {
            return "No call of describe is switched on, so the compiler emits no code for it."
                .to_owned();
        }
        let what = format!(
            "{} of describe with {}",
            counted(calls, "call", "calls"),
            counted(types, "different type", "different types")
        );
        if self.dynamic {
            format!(
                "{what}, through &dyn Shape: 1 copy of {} and {} of {VTABLE_BYTES} bytes, {} in all.",
                byte_count(self.body),
                counted(self.vtables(), "vtable", "vtables"),
                byte_count(self.bytes())
            )
        } else {
            format!(
                "{what}: the generic function is compiled {}, {} of code at {} a copy.",
                counted(self.copies(), "time", "times"),
                byte_count(self.bytes()),
                self.body
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "calls" => want.parse() == Ok(self.calls()),
            "types" => want.parse() == Ok(self.types().len()),
            "copies" => want.parse() == Ok(self.copies()),
            "vtables" => want.parse() == Ok(self.vtables()),
            "dyn" => (want == "1") == self.dynamic,
            "bytes" => want.parse() == Ok(self.bytes()),
            "bytes_max" => want.parse::<usize>().is_ok_and(|max| self.bytes() <= max),
            _ => false,
        })
    }
}

// Dynamic dispatch: a call through a vtable, stepped.

/// A type that implements `Shape`, as the figure lays it out in memory.
#[derive(Clone, Copy, Debug)]
struct Kind {
    key: &'static str,
    name: &'static str,
    /// Its fields, in words.
    fields: &'static str,
    size: usize,
    /// Where its vtable is, and its two methods' code.
    vtable: usize,
    code: [usize; 2],
    area: f64,
}

const KINDS: [Kind; 3] = [
    Kind {
        key: "circle",
        name: "Circle",
        fields: "r 2.0",
        size: 8,
        vtable: 0x5b40,
        code: [0x95fc, 0x9614],
        area: std::f64::consts::PI * 2.0 * 2.0,
    },
    Kind {
        key: "square",
        name: "Square",
        fields: "side 3.0",
        size: 8,
        vtable: 0x5b68,
        code: [0x9678, 0x9684],
        area: 3.0 * 3.0,
    },
    Kind {
        key: "triangle",
        name: "Triangle",
        fields: "base 4.0, height 3.0",
        size: 16,
        vtable: 0x5b90,
        code: [0x9624, 0x9638],
        area: 0.5 * 4.0 * 3.0,
    },
];

/// The trait's methods, in the order it declares them.
const METHODS: [&str; 2] = ["area", "name"];
/// Where the value is: an address on the stack.
const DATA: usize = 0x7ffc_d010;

/// The offset in a vtable of the trait's method number `method`.
const fn slot(method: usize) -> usize {
    VTABLE_HEAD + WORD * method
}

/// A call `s.method()` through `s: &dyn Shape`, one step at a time.
#[derive(Clone, Debug)]
pub struct Dispatch {
    kind: usize,
    method: usize,
    /// 0: before the call; 1: the slot is loaded; 2: the jump is made;
    /// 3: the method has returned.
    step: usize,
}

impl Dispatch {
    /// `type` is `circle`, `square` or `triangle`; `method` is `area` or
    /// `name`.
    pub fn new(spec: &FigureSpec) -> Self {
        let kind = KINDS
            .iter()
            .position(|k| k.key == spec.text("type", "square"))
            .unwrap_or(1);
        let method = METHODS
            .iter()
            .position(|m| *m == spec.text("method", "area"))
            .unwrap_or(0);
        Self {
            kind,
            method,
            step: 0,
        }
    }

    fn kind(&self) -> Kind {
        KINDS[self.kind]
    }

    fn method(&self) -> &'static str {
        METHODS[self.method]
    }

    /// The address the method's address is loaded from.
    fn slot_address(&self) -> usize {
        self.kind().vtable + slot(self.method)
    }

    /// The code the call lands in.
    fn target(&self) -> usize {
        self.kind().code[self.method]
    }

    /// What the method returns, as text.
    fn result(&self) -> String {
        if self.method == 0 {
            format!("{:.2}", self.kind().area)
        } else {
            format!("\"{}\"", self.kind().key)
        }
    }

    /// The instruction of the step just done, and what it did.
    fn told(&self) -> (String, String) {
        let kind = self.kind();
        match self.step {
            0 => (
                format!("x0 = 0x{DATA:x}, x1 = 0x{:x}", kind.vtable),
                format!("s is in two registers; nothing here says {}", kind.name),
            ),
            1 => (
                format!("ldr x8, [x1, #{}]", slot(self.method)),
                format!(
                    "x8 = what is stored at 0x{:x} + {} = 0x{:x}: 0x{:x}",
                    kind.vtable,
                    slot(self.method),
                    self.slot_address(),
                    self.target()
                ),
            ),
            2 => (
                "blr x8".to_owned(),
                format!(
                    "jump to 0x{:x}, {}'s {}, with x0 as self",
                    self.target(),
                    kind.name,
                    self.method()
                ),
            ),
            _ => (
                "ret".to_owned(),
                if self.method == 0 {
                    format!(
                        "area read the value's {} bytes through self and returned {}",
                        kind.size,
                        self.result()
                    )
                } else {
                    format!("name returned {} without reading the value", self.result())
                },
            ),
        }
    }
}

impl Figure for Dispatch {
    fn size(&self) -> (u32, u32) {
        (400, 310)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let kind = self.kind();
        svg.text(
            (200.0, 16.0),
            "lf-mid lf-mono lf-small",
            &format!("let s: &dyn Shape = &{};", kind.key),
        );
        svg.text(
            (200.0, 32.0),
            "lf-mid lf-mono lf-small lf-bold",
            &format!("s.{}();", self.method()),
        );

        // Left: the value, the fat pointer and the registers.
        svg.text(
            (8.0, 50.0),
            "lf-small lf-muted",
            &format!("{}, {} B, at 0x{DATA:x}", kind.name, kind.size),
        );
        svg.rect(
            (8.0, 56.0, 180.0, 26.0),
            5.0,
            if self.step == 3 && self.method == 0 {
                "lf-c2 lf-flash"
            } else {
                "lf-c2"
            },
        );
        svg.text((16.0, 73.0), "lf-small", kind.fields);
        svg.text((8.0, 104.0), "lf-small lf-muted", "s: &dyn Shape, 16 bytes");
        for (i, (name, value)) in [("data pointer", DATA), ("vtable pointer", kind.vtable)]
            .into_iter()
            .enumerate()
        {
            let y = 110.0 + i as f64 * 26.0;
            svg.rect((8.0, y, 180.0, 24.0), 4.0, "lf-box");
            svg.text((16.0, y + 16.0), "lf-small", name);
            svg.text(
                (180.0, y + 16.0),
                "lf-end lf-mono lf-small",
                &format!("0x{value:x}"),
            );
        }
        // To the right of the caption above the pointer, not through it.
        svg.arrow((160.0, 110.0), (160.0, 84.0), "lf-line");
        svg.arrow((188.0, 148.0), (203.0, 80.0), "lf-line");
        svg.text((8.0, 178.0), "lf-small lf-muted", "registers");
        let x8 = if self.step >= 1 {
            format!("0x{:x}", self.target())
        } else {
            "not loaded yet".to_owned()
        };
        for (i, (name, value, note)) in [
            ("x0", format!("0x{DATA:x}"), "self"),
            ("x1", format!("0x{:x}", kind.vtable), "vtable"),
            ("x8", x8, "method"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 184.0 + i as f64 * 24.0;
            let fresh = i == 2 && self.step == 1;
            svg.rect(
                (8.0, y, 180.0, 22.0),
                4.0,
                if fresh { "lf-box lf-flash" } else { "lf-box" },
            );
            svg.text((16.0, y + 15.0), "lf-mono lf-small lf-bold", name);
            svg.text((40.0, y + 15.0), "lf-mono lf-small", &value);
            svg.text((180.0, y + 15.0), "lf-end lf-small lf-muted", note);
        }

        // Right: the vtable and the code its slots point at.
        svg.text(
            (204.0, 50.0),
            "lf-small lf-muted",
            &format!("vtable of {}: {VTABLE_BYTES} B", kind.name),
        );
        let rows = [
            ("drop".to_owned(), "0 (none)".to_owned()),
            ("size".to_owned(), kind.size.to_string()),
            ("align".to_owned(), "8".to_owned()),
            (METHODS[0].to_owned(), format!("0x{:x}", kind.code[0])),
            (METHODS[1].to_owned(), format!("0x{:x}", kind.code[1])),
        ];
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = 56.0 + i as f64 * 24.0;
            let read = self.step >= 1 && i == 3 + self.method;
            let class = match (read, self.step == 1) {
                (true, true) => "lf-fill-accent lf-flash",
                (true, false) => "lf-fill-accent",
                (false, _) => "lf-box",
            };
            svg.rect((204.0, y, 180.0, 22.0), 4.0, class);
            svg.text(
                (210.0, y + 15.0),
                "lf-mono lf-small",
                &format!("+{}", i * WORD),
            );
            svg.text((240.0, y + 15.0), "lf-small", name);
            svg.text((378.0, y + 15.0), "lf-end lf-mono lf-small", value);
        }
        svg.text((204.0, 196.0), "lf-small lf-muted", "the code");
        for (i, method) in METHODS.iter().enumerate() {
            let y = 202.0 + i as f64 * 26.0;
            let runs = self.step >= 2 && i == self.method;
            let class = match (runs, self.step == 2) {
                (true, true) => "lf-fill-accent lf-flash",
                (true, false) => "lf-fill-accent",
                (false, _) => "lf-box",
            };
            svg.rect((204.0, y, 180.0, 24.0), 4.0, class);
            svg.text(
                (210.0, y + 16.0),
                "lf-mono lf-small",
                &format!("{}::{method}", kind.name),
            );
            svg.text(
                (378.0, y + 16.0),
                "lf-end lf-mono lf-small",
                &if runs {
                    "runs".to_owned()
                } else {
                    format!("0x{:x}", kind.code[i])
                },
            );
        }
        if self.step >= 1 {
            // From the slot that was read to the code it names.
            let from = 56.0 + (3 + self.method) as f64 * 24.0 + 11.0;
            let to = 202.0 + self.method as f64 * 26.0 + 12.0;
            svg.path(&format!("M384 {from} H393 V{to}"), "lf-none lf-accent-line");
            svg.arrow((393.0, to), (385.0, to), "lf-accent-line");
        }

        let (instruction, meaning) = self.told();
        svg.text(
            (200.0, 280.0),
            "lf-mid lf-mono lf-bold",
            &if self.step == 0 {
                instruction
            } else {
                format!("step {} of 3:  {instruction}", self.step)
            },
        );
        svg.text((200.0, 300.0), "lf-mid lf-small", &meaning);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("type", "Type", &["Circle", "Square", "Triangle"], self.kind),
            pick("method", "Method", &["s.area()", "s.name()"], self.method),
            button("step", "Step", self.step < 3),
            button("again", "Start again", self.step > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(kind) = action.picked("type") {
            self.kind = kind.min(KINDS.len() - 1);
            self.step = 0;
        }
        if let Some(method) = action.picked("method") {
            self.method = method.min(METHODS.len() - 1);
            self.step = 0;
        }
        match action.pressed() {
            Some("step") => self.step = (self.step + 1).min(3),
            Some("again") => self.step = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let kind = self.kind();
        let method = self.method();
        match self.step {
            0 => format!(
                "s is a fat pointer to a {}: data 0x{DATA:x} and vtable 0x{:x}. The call s.{method}() has not started.",
                kind.name, kind.vtable
            ),
            1 => format!(
                "Step 1 of 3: the address of {method} is loaded from offset {} of the vtable, 0x{:x} + {} = 0x{:x}, which holds 0x{:x}.",
                slot(self.method),
                kind.vtable,
                slot(self.method),
                self.slot_address(),
                self.target()
            ),
            2 => format!(
                "Step 2 of 3: the processor jumps to 0x{:x}, {}'s {method}, with the data pointer as self.",
                self.target(),
                kind.name
            ),
            _ => format!(
                "Step 3 of 3: {}'s {method} returned {}; the value is {} bytes.",
                kind.name,
                self.result(),
                kind.size
            ),
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "type" => want == self.kind().key,
            "method" => want == self.method(),
            "step" => want.parse() == Ok(self.step),
            "jumped" => (want == "1") == (self.step >= 2),
            "slot" => want.parse() == Ok(slot(self.method)),
            _ => false,
        })
    }
}

// A lazy chain, pulled one element at a time.

/// One element pulled out of the list, and how far it got.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pull {
    /// The element as the list holds it.
    value: u32,
    /// What `map` made of it, when `map` ran on it.
    mapped: Option<u32>,
    /// Whether `filter` kept it.
    passed: bool,
}

/// Why the consumer's last `next` got `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    /// `take` had handed on all it was asked for, and pulled nothing.
    TakeFull,
    /// The list ran out.
    Exhausted,
    /// There is no consumer: nothing ever calls `next`.
    NoConsumer,
}

/// Everything a run of the chain does, as the standard library's `Map`,
/// `Filter` and `Take` do it: `take` pulls only while it still wants an
/// element, and `filter` pulls until one passes or the list ends.
fn pulls(list: [u32; 6], map_first: bool, take: usize, consumer: bool) -> (Vec<Pull>, End) {
    let mut done = Vec::new();
    if !consumer {
        return (done, End::NoConsumer);
    }
    let mut source = list.into_iter();
    let mut taken = 0;
    loop {
        if taken == take {
            return (done, End::TakeFull);
        }
        let mut found = false;
        for value in source.by_ref() {
            let pull = if map_first {
                let mapped = value * 3;
                Pull {
                    value,
                    mapped: Some(mapped),
                    passed: mapped % 2 == 0,
                }
            } else {
                let passed = value % 2 == 0;
                Pull {
                    value,
                    mapped: passed.then_some(value * 3),
                    passed,
                }
            };
            done.push(pull);
            if pull.passed {
                found = true;
                break;
            }
        }
        if !found {
            return (done, End::Exhausted);
        }
        taken += 1;
    }
}

/// `list.into_iter().map(..).filter(..).take(n).collect()`, stepped.
#[derive(Clone, Debug)]
pub struct Chain {
    list: [u32; 6],
    /// `map` comes before `filter`.
    map_first: bool,
    take: usize,
    consumer: bool,
    /// Steps done: one for each element pulled, and a last one for the
    /// `None` that ends the run.
    at: usize,
}

impl Chain {
    /// `list` is six digits ("123456"), `order` is `map` or `filter` (the
    /// adaptor that comes first), `take` is 0 to 6, and `consumer=0`
    /// leaves the chain without `collect`.
    pub fn new(spec: &FigureSpec) -> Self {
        let digits: Vec<u32> = spec
            .text("list", "")
            .chars()
            .filter_map(|c| c.to_digit(10))
            .filter(|d| *d > 0)
            .collect();
        Self {
            list: <[u32; 6]>::try_from(digits).unwrap_or([1, 2, 3, 4, 5, 6]),
            map_first: spec.text("order", "map") != "filter",
            take: whole(spec, "take", 2, (0, 6)),
            consumer: spec.text("consumer", "1") != "0",
            at: 0,
        }
    }

    fn trace(&self) -> (Vec<Pull>, End) {
        pulls(self.list, self.map_first, self.take, self.consumer)
    }

    /// The pulls stepped through so far.
    fn shown(&self) -> Vec<Pull> {
        let (mut all, _) = self.trace();
        all.truncate(self.at);
        all
    }

    fn done(&self) -> bool {
        self.at > self.trace().0.len()
    }

    fn map_calls(&self) -> usize {
        self.shown().iter().filter(|p| p.mapped.is_some()).count()
    }

    /// `filter` tests every element that is pulled, in either order.
    fn filter_calls(&self) -> usize {
        self.shown().len()
    }

    /// What has reached the consumer.
    fn kept(&self) -> Vec<u32> {
        self.shown()
            .iter()
            .filter(|p| p.passed)
            .filter_map(|p| p.mapped)
            .collect()
    }

    /// The calls of both closures in a whole run.
    fn closure_calls(list: [u32; 6], map_first: bool, take: usize) -> usize {
        let (all, _) = pulls(list, map_first, take, true);
        all.len() + all.iter().filter(|p| p.mapped.is_some()).count()
    }

    /// The two lines of code the figure stands for.
    fn code(&self) -> [String; 2] {
        let (map, filter) = (".map(|x| x * 3)", ".filter(|x| x % 2 == 0)");
        let middle = if self.map_first {
            format!("{map}{filter}")
        } else {
            format!("{filter}{map}")
        };
        let end = if self.consumer {
            format!(".take({}).collect::<Vec<i32>>();", self.take)
        } else {
            format!(".take({}); // no consumer", self.take)
        };
        [format!("list.into_iter(){middle}"), end]
    }

    /// The last step, in words.
    fn told(&self) -> String {
        let (all, end) = self.trace();
        if self.at == 0 {
            return "nothing has run yet: the chain is only a value".to_owned();
        }
        if self.at > all.len() {
            return match end {
                End::NoConsumer => {
                    "the statement ends: the chain is dropped, no closure ran".to_owned()
                }
                End::TakeFull if self.take == 0 => {
                    "next(): take(0) says None at once and pulls nothing".to_owned()
                }
                End::TakeFull => format!(
                    "next() again: take has its {}, says None and pulls nothing",
                    self.take
                ),
                End::Exhausted => {
                    "next() again: the list is empty, so None comes back up".to_owned()
                }
            };
        }
        let pull = all[self.at - 1];
        let have = all[..self.at].iter().filter(|p| p.passed).count();
        let passes = format!("take: {have} of {}", self.take);
        match (self.map_first, pull.mapped, pull.passed) {
            (true, Some(mapped), true) => format!(
                "{} → map gives {mapped} → filter keeps it → {passes}",
                pull.value
            ),
            (true, Some(mapped), false) => format!(
                "{} → map gives {mapped} → filter drops it and pulls again",
                pull.value
            ),
            (false, Some(mapped), _) => format!(
                "{} → filter keeps it → map gives {mapped} → {passes}",
                pull.value
            ),
            (_, None, _) => format!(
                "{} → filter drops it and pulls again: map never sees it",
                pull.value
            ),
        }
    }
}

/// A list of numbers as Rust prints it: "[6, 12]".
fn listed(values: &[u32]) -> String {
    let inner: Vec<String> = values.iter().map(u32::to_string).collect();
    format!("[{}]", inner.join(", "))
}

impl Figure for Chain {
    fn size(&self) -> (u32, u32) {
        (400, 310)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let [first, second] = self.code();
        svg.text((12.0, 14.0), "lf-mono lf-small", &first);
        // The second line is indented by four characters.
        svg.text((12.0 + 4.0 * MONO, 30.0), "lf-mono lf-small", &second);

        // The columns: the list, the two adaptors in their order, take
        // and the consumer. Each is (left edge, width).
        let columns = [
            (8.0, 56.0),
            (70.0, 80.0),
            (156.0, 80.0),
            (242.0, 74.0),
            (322.0, 70.0),
        ];
        let centre = |column: usize| columns[column].0 + columns[column].1 / 2.0;
        let (map_at, filter_at) = if self.map_first { (1, 2) } else { (2, 1) };
        let take = format!("take({})", self.take);
        let mut heads = ["list", "", "", take.as_str(), "collect"];
        heads[map_at] = "map: x * 3";
        heads[filter_at] = "filter: even?";
        if !self.consumer {
            heads[4] = "no consumer";
        }
        for (column, head) in heads.iter().enumerate() {
            svg.text(
                (centre(column), 52.0),
                if column == 4 && !self.consumer {
                    "lf-mid lf-small lf-bold lf-bad"
                } else {
                    "lf-mid lf-small lf-bold"
                },
                head,
            );
        }

        let shown = self.shown();
        let done = self.done();
        let mut have = 0;
        for (row, value) in self.list.iter().enumerate() {
            let y = 58.0 + row as f64 * 29.0;
            let base = y + 17.0;
            let pull = shown.get(row);
            let last = self.at == row + 1;
            let cell = |svg: &mut Svg, column: usize, class: &str, text: &str| {
                let (x, width) = columns[column];
                svg.rect(
                    (x, y, width, 25.0),
                    4.0,
                    &if last {
                        format!("{class} lf-flash")
                    } else {
                        class.to_owned()
                    },
                );
                svg.text((x + width / 2.0, base), "lf-mid lf-small", text);
            };
            svg.hit(
                &format!("item:{row}"),
                &format!(
                    "Element {} of the list: {value}. Press to change it.",
                    row + 1
                ),
                |s| {
                    s.rect(
                        (columns[0].0, y, columns[0].1, 25.0),
                        4.0,
                        if pull.is_some() {
                            "lf-bit lf-chosen"
                        } else {
                            "lf-bit"
                        },
                    );
                    s.text((centre(0), base), "lf-mid lf-bold", &value.to_string());
                },
            );
            let Some(pull) = pull else {
                if done {
                    svg.text(
                        (centre(1), base),
                        "lf-mid lf-small lf-muted",
                        "never pulled",
                    );
                }
                continue;
            };
            if let Some(mapped) = pull.mapped {
                // In either order `map` is handed the list's own value.
                cell(
                    &mut svg,
                    map_at,
                    "lf-c1",
                    &format!("{} → {mapped}", pull.value),
                );
            }
            let tested = if self.map_first {
                pull.mapped.unwrap_or(pull.value)
            } else {
                pull.value
            };
            if pull.passed {
                cell(
                    &mut svg,
                    filter_at,
                    "lf-fill-good",
                    &format!("{tested}: keeps"),
                );
            } else {
                cell(
                    &mut svg,
                    filter_at,
                    "lf-fill-bad",
                    &format!("{tested}: drops"),
                );
            }
            if let (true, Some(mapped)) = (pull.passed, pull.mapped) {
                have += 1;
                cell(&mut svg, 3, "lf-c3", &format!("{have} of {}", self.take));
                cell(&mut svg, 4, "lf-c4", &mapped.to_string());
            }
        }

        svg.text(
            (200.0, 256.0),
            "lf-mid lf-big",
            &format!(
                "map ran {} · filter ran {}",
                counted(self.map_calls(), "time", "times"),
                counted(self.filter_calls(), "time", "times")
            ),
        );
        svg.text((200.0, 278.0), "lf-mid lf-small", &self.told());
        let kept = if self.consumer {
            format!(
                "collected {}: {}",
                if done { "in all" } else { "so far" },
                listed(&self.kept())
            )
        } else {
            "nothing calls next(), so nothing is pulled".to_owned()
        };
        svg.text((200.0, 298.0), "lf-mid lf-small lf-muted", &kept);
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "order",
                "Chain",
                &["map, then filter", "filter, then map"],
                usize::from(!self.map_first),
            ),
            slider(
                "take",
                "take",
                (0.0, 6.0, 1.0),
                self.take as f64,
                format!("take({})", self.take),
            ),
            toggle("consumer", "End with .collect()", self.consumer),
            button(
                "step",
                if self.done() { "Start again" } else { "Step" },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(row) = action.hit("item:").and_then(|i| i.parse::<usize>().ok())
            && let Some(value) = self.list.get_mut(row)
        {
            *value = *value % 9 + 1;
            self.at = 0;
        }
        if let Some(order) = action.picked("order") {
            self.map_first = order == 0;
            self.at = 0;
        }
        if let Some(take) = action.set("take") {
            self.take = stop(take, 0, 6);
            self.at = 0;
        }
        match action.pressed() {
            Some("consumer") => {
                self.consumer = !self.consumer;
                self.at = 0;
            }
            Some("step") => {
                if self.done() {
                    self.at = 0;
                } else {
                    self.at += 1;
                }
            }
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let setting = format!(
            "{}, take({}) and {}",
            if self.map_first {
                "map before filter"
            } else {
                "filter before map"
            },
            self.take,
            if self.consumer {
                "collect"
            } else {
                "no consumer"
            }
        );
        if self.at == 0 {
            return format!("With {setting}: nothing has run yet, the chain is only a value.");
        }
        format!(
            "With {setting}: {} of 6 elements pulled{}, map ran {} and filter {}, {} collected. Last, {}.",
            self.shown().len(),
            if self.done() {
                " and the run is finished"
            } else {
                " so far"
            },
            counted(self.map_calls(), "time", "times"),
            counted(self.filter_calls(), "time", "times"),
            self.kept().len(),
            self.told()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "map" => want.parse() == Ok(self.map_calls()),
            "filter" => want.parse() == Ok(self.filter_calls()),
            "pulled" => want.parse() == Ok(self.shown().len()),
            "kept" => want.parse() == Ok(self.kept().len()),
            "take" => want.parse() == Ok(self.take),
            "order" => (want == "map") == self.map_first,
            "consumer" => (want == "1") == self.consumer,
            _ => false,
        })
    }
}

// A closure: what it captures and what that makes it.

/// The size and alignment of a struct with these fields (size, alignment):
/// the fields' sizes, rounded up to the strictest alignment. Rust orders
/// the fields itself, so there is padding only at the end.
fn layout(fields: &[(usize, usize)]) -> (usize, usize) {
    let align = fields.iter().map(|f| f.1).max().unwrap_or(1);
    let sum: usize = fields.iter().map(|f| f.0).sum();
    (sum.next_multiple_of(align), align)
}

/// What the closure's body does with `name`, a `String`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NameUse {
    Unused,
    /// `name.len()`
    Read,
    /// `name.push('!')`
    Push,
    /// `drop(name)`
    Drop,
}

/// What the closure's body does with `hits`, a `u32`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum HitsUse {
    Unused,
    /// `hits + 1`
    Read,
    /// `hits += 1`
    Inc,
}

const NAME_USES: [(NameUse, &str); 4] = [
    (NameUse::Unused, "unused"),
    (NameUse::Read, "read"),
    (NameUse::Push, "push"),
    (NameUse::Drop, "drop"),
];
const HITS_USES: [(HitsUse, &str); 3] = [
    (HitsUse::Unused, "unused"),
    (HitsUse::Read, "read"),
    (HitsUse::Inc, "inc"),
];

/// One field of the struct the compiler makes for a closure.
#[derive(Clone, Debug, PartialEq)]
struct Field {
    var: &'static str,
    ty: &'static str,
    size: usize,
    align: usize,
}

/// A closure over a `String` and a `u32`: what it captures, the struct
/// that makes, the traits it gets, and what calling it does.
#[derive(Clone, Debug)]
pub struct Capture {
    name: NameUse,
    hits: HitsUse,
    /// Written `move || …`.
    moved: bool,
    calls: usize,
}

impl Capture {
    /// `name` is `unused`, `read`, `push` or `drop`; `hits` is `unused`,
    /// `read` or `inc`; `move` makes it a `move` closure.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = NAME_USES
            .iter()
            .find(|(_, key)| *key == spec.text("name", "read"))
            .map_or(NameUse::Read, |(u, _)| *u);
        let hits = HITS_USES
            .iter()
            .find(|(_, key)| *key == spec.text("hits", "inc"))
            .map_or(HitsUse::Inc, |(u, _)| *u);
        Self {
            name,
            hits,
            moved: spec.flag("move"),
            calls: 0,
        }
    }

    /// Whether the closure holds the `String` itself.
    fn owns_name(&self) -> bool {
        self.name == NameUse::Drop || (self.moved && self.name != NameUse::Unused)
    }

    /// Whether the closure holds its own copy of `hits`.
    fn owns_hits(&self) -> bool {
        self.moved && self.hits != HitsUse::Unused
    }

    fn fields(&self) -> Vec<Field> {
        let mut fields = Vec::new();
        let field = |var, ty, size, align| Field {
            var,
            ty,
            size,
            align,
        };
        match self.name {
            NameUse::Unused => {}
            _ if self.owns_name() => fields.push(field("name", "String", 3 * WORD, WORD)),
            NameUse::Push => fields.push(field("name", "&mut String", WORD, WORD)),
            _ => fields.push(field("name", "&String", WORD, WORD)),
        }
        match self.hits {
            HitsUse::Unused => {}
            _ if self.owns_hits() => fields.push(field("hits", "u32", 4, 4)),
            HitsUse::Inc => fields.push(field("hits", "&mut u32", WORD, WORD)),
            HitsUse::Read => fields.push(field("hits", "&u32", WORD, WORD)),
        }
        fields
    }

    /// The closure's size and alignment.
    fn layout(&self) -> (usize, usize) {
        let fields: Vec<_> = self.fields().iter().map(|f| (f.size, f.align)).collect();
        layout(&fields)
    }

    fn padding(&self) -> usize {
        self.layout().0 - self.fields().iter().map(|f| f.size).sum::<usize>()
    }

    /// It may be called more than once: it gives nothing away.
    fn is_fn_mut(&self) -> bool {
        self.name != NameUse::Drop
    }

    /// It may be called through `&self`: it changes nothing either.
    fn is_fn(&self) -> bool {
        self.is_fn_mut() && self.name != NameUse::Push && self.hits != HitsUse::Inc
    }

    fn can_call(&self) -> bool {
        self.is_fn_mut() || self.calls == 0
    }

    /// `name`'s text now, or `None` once the call has dropped it.
    fn name_now(&self) -> Option<String> {
        match self.name {
            NameUse::Drop if self.calls > 0 => None,
            NameUse::Push => Some(format!("ab{}", "!".repeat(self.calls))),
            _ => Some("ab".to_owned()),
        }
    }

    /// `hits` in the function around the closure.
    fn outer(&self) -> usize {
        if self.hits == HitsUse::Inc && !self.moved {
            self.calls
        } else {
            0
        }
    }

    /// The closure's own `hits`, when it holds a copy.
    fn inner(&self) -> Option<usize> {
        self.owns_hits().then(|| {
            if self.hits == HitsUse::Inc {
                self.calls
            } else {
                0
            }
        })
    }

    /// The program, as it would be written.
    fn code(&self) -> Vec<String> {
        let mutable = |yes: bool| if yes { "mut " } else { "" };
        let mut lines = vec![
            format!(
                "let {}name = String::from(\"ab\");",
                mutable(self.name == NameUse::Push)
            ),
            format!("let {}hits: u32 = 0;", mutable(self.hits == HitsUse::Inc)),
        ];
        let head = format!(
            "let {}f = {}||",
            mutable(self.is_fn_mut() && !self.is_fn()),
            if self.moved { "move " } else { "" }
        );
        let body: Vec<&str> = [
            match self.name {
                NameUse::Unused => "",
                NameUse::Read => "let _ = name.len();",
                NameUse::Push => "name.push('!');",
                NameUse::Drop => "drop(name);",
            },
            match self.hits {
                HitsUse::Unused => "",
                HitsUse::Read => "let _ = hits + 1;",
                HitsUse::Inc => "hits += 1;",
            },
        ]
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect();
        if body.is_empty() {
            lines.push(format!("{head} {{}};"));
        } else {
            lines.push(format!("{head} {{"));
            lines.extend(body.iter().map(|line| format!("    {line}")));
            lines.push("};".to_owned());
        }
        lines
    }

    /// The traits it implements, in a phrase.
    fn traits(&self) -> &'static str {
        match (self.is_fn(), self.is_fn_mut()) {
            (true, _) => "Fn, FnMut and FnOnce",
            (false, true) => "FnMut and FnOnce but not Fn",
            (false, false) => "only FnOnce",
        }
    }

    /// Whether it could outlive the function it is written in.
    fn lifetime(&self) -> &'static str {
        let fields = self.fields();
        if fields.is_empty() {
            "f captures nothing: it can also be used as a plain fn pointer"
        } else if fields.iter().all(|f| !f.ty.starts_with('&')) {
            "f owns all it uses: it may be returned or sent to a thread"
        } else {
            "f borrows from this function: it cannot outlive it"
        }
    }
}

impl Figure for Capture {
    fn size(&self) -> (u32, u32) {
        (400, 330)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        for (i, line) in self.code().iter().enumerate() {
            // SVG drops leading spaces, so the indent is drawn as a shift.
            let code = line.trim_start();
            let indent = (line.len() - code.len()) as f64 * MONO;
            svg.text(
                (12.0 + indent, 14.0 + i as f64 * 14.0),
                "lf-mono lf-small",
                code,
            );
        }

        // Left: the two variables of the function around the closure.
        svg.text(
            (8.0, 110.0),
            "lf-small lf-muted",
            "the function's variables",
        );
        let name_state = match self.name {
            NameUse::Unused => "24 B · not captured",
            _ if self.owns_name() => "24 B · moved into f",
            NameUse::Push => "24 B · lent to f as &mut",
            _ => "24 B · lent to f as &",
        };
        let hits_state = match self.hits {
            HitsUse::Unused => "4 B · not captured",
            _ if self.owns_hits() => "4 B · copied into f",
            HitsUse::Inc => "4 B · lent to f as &mut",
            HitsUse::Read => "4 B · lent to f as &",
        };
        let name_value = self
            .name_now()
            .map_or_else(|| "freed".to_owned(), |text| format!("\"{text}\""));
        for (i, (head, value, state, used)) in [
            (
                "name: String",
                name_value,
                name_state,
                self.name != NameUse::Unused,
            ),
            (
                "hits: u32",
                self.outer().to_string(),
                hits_state,
                self.hits != HitsUse::Unused,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 116.0 + i as f64 * 44.0;
            svg.rect(
                (8.0, y, 184.0, 40.0),
                5.0,
                if used { "lf-c2" } else { "lf-box" },
            );
            svg.text((16.0, y + 16.0), "lf-small lf-bold", head);
            svg.text((184.0, y + 16.0), "lf-end lf-mono lf-small", &value);
            svg.text((16.0, y + 32.0), "lf-small lf-muted", state);
        }

        // Right: the struct the compiler writes for the closure.
        svg.text(
            (208.0, 110.0),
            "lf-small lf-muted",
            "f: the compiler's struct",
        );
        let fields = self.fields();
        let mut y = 116.0;
        for field in &fields {
            svg.rect((208.0, y, 184.0, 24.0), 4.0, "lf-c1");
            let own = match (field.var, self.inner()) {
                ("hits", Some(count)) => format!(" = {count}"),
                _ => String::new(),
            };
            svg.text(
                (214.0, y + 16.0),
                "lf-mono lf-small",
                &format!("{}: {}{own}", field.var, field.ty),
            );
            svg.text(
                (386.0, y + 16.0),
                "lf-end lf-small",
                &format!("{} B", field.size),
            );
            y += 26.0;
        }
        if self.padding() > 0 {
            svg.rect((208.0, y, 184.0, 24.0), 4.0, "lf-soft");
            svg.text((214.0, y + 16.0), "lf-small lf-muted", "padding");
            svg.text(
                (386.0, y + 16.0),
                "lf-end lf-small lf-muted",
                &format!("{} B", self.padding()),
            );
            y += 26.0;
        }
        if fields.is_empty() {
            svg.rect((208.0, y, 184.0, 24.0), 4.0, "lf-box");
            svg.text((214.0, y + 16.0), "lf-small lf-muted", "no fields");
            y += 26.0;
        }
        let (size, align) = self.layout();
        svg.text(
            (300.0, y + 16.0),
            "lf-mid lf-bold",
            &format!("{size} bytes, aligned to {align}"),
        );

        // The three traits.
        for (i, (name, has)) in [
            ("Fn", self.is_fn()),
            ("FnMut", self.is_fn_mut()),
            ("FnOnce", true),
        ]
        .into_iter()
        .enumerate()
        {
            let x = 8.0 + i as f64 * 130.0;
            svg.rect(
                (x, 216.0, 124.0, 26.0),
                5.0,
                if has { "lf-fill-good" } else { "lf-box" },
            );
            svg.text(
                (x + 62.0, 233.0),
                if has { "lf-mid" } else { "lf-mid lf-muted" },
                &format!("{name}: {}", if has { "yes" } else { "no" }),
            );
        }

        let called = if self.calls == 0 {
            "f has not been called yet".to_owned()
        } else {
            let mut told = format!(
                "f() called {}: hits outside is {}",
                counted(self.calls, "time", "times"),
                self.outer()
            );
            if let Some(inner) = self.inner() {
                told.push_str(&format!(", f's own hits is {inner}"));
            }
            told
        };
        svg.text((200.0, 264.0), "lf-mid lf-small lf-bold", &called);
        svg.text((200.0, 286.0), "lf-mid lf-small lf-muted", self.lifetime());
        if !self.can_call() {
            svg.text(
                (200.0, 308.0),
                "lf-mid lf-small lf-bad",
                "a second f() is refused: error[E0382]: use of moved value: `f`",
            );
        } else if !self.is_fn_mut() {
            svg.text(
                (200.0, 308.0),
                "lf-mid lf-small lf-muted",
                "calling f consumes it: it can run once",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "name",
                "The body's use of name",
                &["unused", "name.len()", "name.push('!')", "drop(name)"],
                NAME_USES
                    .iter()
                    .position(|(u, _)| *u == self.name)
                    .unwrap_or(0),
            ),
            pick(
                "hits",
                "The body's use of hits",
                &["unused", "hits + 1", "hits += 1"],
                HITS_USES
                    .iter()
                    .position(|(u, _)| *u == self.hits)
                    .unwrap_or(0),
            ),
            toggle("move", "move", self.moved),
            button(
                "call",
                if self.can_call() {
                    "Call f()"
                } else {
                    "f() is used up"
                },
                self.can_call(),
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(name) = action.picked("name") {
            self.name = NAME_USES[name.min(NAME_USES.len() - 1)].0;
            self.calls = 0;
        }
        if let Some(hits) = action.picked("hits") {
            self.hits = HITS_USES[hits.min(HITS_USES.len() - 1)].0;
            self.calls = 0;
        }
        match action.pressed() {
            Some("move") => {
                self.moved = !self.moved;
                self.calls = 0;
            }
            Some("call") if self.can_call() => self.calls += 1,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let fields = self.fields();
        let (size, _) = self.layout();
        let mut out = if fields.is_empty() {
            "The closure captures nothing and is 0 bytes".to_owned()
        } else {
            let held: Vec<String> = fields
                .iter()
                .map(|f| format!("{} as {}", f.var, f.ty))
                .collect();
            let mut text = format!(
                "The closure captures {}: {}",
                held.join(" and "),
                byte_count(size)
            );
            if self.padding() > 0 {
                text.push_str(&format!(", {} of them padding", self.padding()));
            }
            text
        };
        out.push_str(&format!("; it implements {}.", self.traits()));
        if self.calls == 0 {
            out.push_str(" It has not been called yet.");
        } else {
            out.push_str(&format!(
                " Called {}: name is {}, hits outside is {}",
                counted(self.calls, "time", "times"),
                self.name_now()
                    .map_or_else(|| "freed".to_owned(), |text| format!("\"{text}\"")),
                self.outer()
            ));
            if let Some(inner) = self.inner() {
                out.push_str(&format!(", the closure's own hits is {inner}"));
            }
            out.push('.');
            if !self.can_call() {
                out.push_str(" A second call does not compile.");
            }
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        let flag = |want: &str, holds: bool| (want == "1") == holds;
        all_wanted(goal, |key, want| match key {
            "size" => want.parse() == Ok(self.layout().0),
            "fields" => want.parse() == Ok(self.fields().len()),
            "fn" => flag(want, self.is_fn()),
            "fnmut" => flag(want, self.is_fn_mut()),
            "move" => flag(want, self.moved),
            "calls" => want.parse() == Ok(self.calls),
            "outer" => want.parse() == Ok(self.outer()),
            "inner" => want.parse::<usize>().ok() == self.inner() && self.inner().is_some(),
            "name" => NAME_USES.iter().any(|(u, k)| *u == self.name && *k == want),
            "hits" => HITS_USES.iter().any(|(u, k)| *u == self.hits && *k == want),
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

    fn hit(id: &str) -> Action {
        Action::Hit(id.to_owned())
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("rust.traits.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.traits.{key}");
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

    /// Steps a figure until its Step button would start it again.
    fn run(figure: &mut dyn Figure) {
        for _ in 0..20 {
            if figure.reached("done=1") {
                return;
            }
            figure.act(&press("step"));
        }
        panic!("it never finishes");
    }

    #[test]
    fn the_lesson_has_the_shape_the_rules_ask() {
        let lesson = traits();
        assert_eq!(lesson.id, "rust.traits");
        assert!(
            (18..=24).contains(&lesson.steps.len()),
            "{}",
            lesson.steps.len()
        );
        let questions: Vec<_> = lesson.questions().collect();
        assert!((8..=10).contains(&questions.len()), "{}", questions.len());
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
        let mut texts = 0;
        let mut figures = std::collections::BTreeSet::new();
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                    assert!(!body.contains('—'), "an em dash at step {at}");
                }
                Step::Figure { figure: spec, .. } => {
                    texts = 0;
                    figures.insert(spec.id.clone());
                    assert!(
                        matches!(lesson.steps.get(at + 1), Some(Step::Question(_))),
                        "the figure at step {at} has nothing to do after it"
                    );
                }
                _ => texts = 0,
            }
        }
        for question in &questions {
            if let Some(spec) = &question.figure {
                figures.insert(spec.id.clone());
            }
            assert!(!question.explain.contains('—') && !question.prompt.contains('—'));
        }
        assert_eq!(figures.len(), 4);
        assert!(figures.iter().all(|id| id.starts_with("trait-")));
        let Some(Step::Text { body }) = lesson.steps.last() else {
            panic!("the lesson does not end with text");
        };
        assert!(body.starts_with("**What you can do now**"));
        assert!(body.contains("Next: errors, panics and unwinding."));
    }

    #[test]
    fn the_numbers_asked_are_the_numbers_computed() {
        let lesson = traits();
        // A million fat pointers.
        assert_eq!(asked(&lesson, "boxsize"), 16.0);
        assert_eq!(FAT, 16);
        assert_eq!(VTABLE_BYTES, 40);
        // Four copies of 400 bytes against one copy and four tables.
        assert_eq!(asked(&lesson, "saved"), 1040.0);
        assert_eq!(4 * 400 - (400 + 4 * 40), 1040);
        // filter sees 3, 8, 5, 4 and map sees 8 and 4 (rustc printed
        // "[24, 12] filter 4 map 2" for the question's program).
        assert_eq!(asked(&lesson, "calls"), 6.0);
        // String 24 + u32 4 + bool 1 = 29, rounded up to 8: rustc says 32.
        assert_eq!(asked(&lesson, "capture"), 32.0);
        assert_eq!(layout(&[(8, 8), (8, 8), (8, 8)]), (24, 8));
    }

    #[test]
    fn copies_are_counted_by_type() {
        let mut mono = Mono::new(&fig("trait-mono"));
        assert_eq!((mono.calls(), mono.copies(), mono.bytes()), (2, 2, 800));
        // A second Circle adds a call and no copy.
        mono.act(&hit("site:2"));
        assert_eq!((mono.calls(), mono.copies()), (3, 2));
        mono.act(&hit("site:3"));
        mono.act(&hit("site:5"));
        assert_eq!((mono.calls(), mono.copies(), mono.bytes()), (5, 4, 1600));
        assert_eq!(mono.types(), ["Circle", "Square", "Triangle", "Rect"]);
        let drawing = mono.draw();
        assert!(drawing.contains("describe::&lt;Triangle&gt;"));
        assert!(drawing.contains("4 copies"));
        assert!(mono.readout().contains("compiled 4 times"));
        // Off again, and a call that is not there is ignored.
        mono.act(&hit("site:5"));
        mono.act(&hit("site:9"));
        assert_eq!(mono.copies(), 3);
        mono.act(&set("body", 1000.0));
        assert_eq!(mono.bytes(), 3000);
        for site in 0..6 {
            if mono.on[site] {
                mono.act(&hit(&format!("site:{site}")));
            }
        }
        assert_eq!((mono.copies(), mono.bytes()), (0, 0));
        assert!(mono.readout().contains("no code"));
    }

    #[test]
    fn dyn_keeps_one_copy_and_a_table_for_each_type() {
        let spec = fig("trait-mono").set("pick", 1).set("on", "123456");
        let mut mono = Mono::new(&spec);
        assert_eq!(mono.controls().len(), 2);
        assert_eq!((mono.calls(), mono.copies(), mono.bytes()), (6, 4, 1600));
        mono.act(&choose("param", 1));
        assert_eq!((mono.copies(), mono.vtables(), mono.bytes()), (1, 4, 560));
        assert_eq!(Mono::saved(4, 400), 1600 - 560);
        assert!(mono.reached("dyn=1&vtables=4&bytes_max=600"));
        let drawing = mono.draw();
        assert!(drawing.contains("vtable: Rect") && drawing.contains("&amp;dyn Shape"));
        assert!(
            mono.readout()
                .contains("4 vtables of 40 bytes, 560 bytes in all")
        );
        // Without the pick the figure has the slider alone.
        assert_eq!(Mono::new(&fig("trait-mono")).controls().len(), 1);
    }

    #[test]
    fn five_calls_can_make_three_copies() {
        let lesson = traits();
        let (mut figure, goal) = goal(&lesson, "fivecalls");
        assert!(!figure.reached(&goal));
        // All six make four copies; leaving out the only Rect makes three.
        for site in [2, 3, 4, 5] {
            figure.act(&hit(&format!("site:{site}")));
        }
        assert!(!figure.reached(&goal));
        figure.act(&hit("site:5"));
        assert!(figure.reached(&goal));
        // Leaving out a Circle instead keeps four types.
        figure.act(&hit("site:5"));
        figure.act(&hit("site:0"));
        assert!(!figure.reached(&goal));
    }

    #[test]
    fn a_method_is_found_at_its_slot() {
        // As rustc lays a vtable out: drop, size, align, then the methods
        // (the lesson's assembly loads `area` from #24 and `name` from #32).
        assert_eq!((slot(0), slot(1)), (24, 32));
        // The tables are 40 bytes apart, as in the real binary.
        assert_eq!(KINDS[1].vtable - KINDS[0].vtable, VTABLE_BYTES);
        assert_eq!(KINDS[2].vtable - KINDS[1].vtable, VTABLE_BYTES);
        let mut call = Dispatch::new(&fig("trait-vtable"));
        assert_eq!((call.kind().name, call.method()), ("Square", "area"));
        assert!(call.draw().contains("not loaded yet"));
        call.act(&press("step"));
        assert_eq!(call.slot_address(), 0x5b68 + 24);
        assert!(call.draw().contains("ldr x8, [x1, #24]"));
        assert!(
            call.readout()
                .contains("0x5b68 + 24 = 0x5b80, which holds 0x9678")
        );
        call.act(&press("step"));
        assert!(call.draw().contains("blr x8") && call.reached("jumped=1"));
        call.act(&press("step"));
        assert!(call.readout().contains("returned 9.00"));
        call.act(&press("step"));
        assert_eq!(call.step, 3);
        // The areas of the three shapes.
        let areas: Vec<String> = KINDS.iter().map(|k| format!("{:.2}", k.area)).collect();
        assert_eq!(areas, ["12.57", "9.00", "6.00"]);
        // Another method starts the call again and reads the next slot.
        call.act(&choose("method", 1));
        assert_eq!(call.step, 0);
        call.act(&press("step"));
        assert!(call.draw().contains("ldr x8, [x1, #32]"));
        call.act(&press("again"));
        assert_eq!(call.step, 0);
    }

    #[test]
    fn the_call_can_land_in_the_triangles_name() {
        let lesson = traits();
        let (mut figure, goal) = goal(&lesson, "dyncall");
        figure.act(&choose("type", 2));
        figure.act(&choose("method", 1));
        figure.act(&press("step"));
        assert!(!figure.reached(&goal));
        figure.act(&press("step"));
        assert!(figure.reached(&goal));
        assert!(figure.readout().contains("0x9638, Triangle's name"));
        assert!(figure.draw().contains("base 4.0, height 3.0"));
        figure.act(&press("step"));
        assert!(figure.readout().contains("\"triangle\"") && figure.readout().contains("16 bytes"));
    }

    /// The printed run of the lesson: map 1, filter 3, map 2, filter 6,
    /// map 3, filter 9, map 4, filter 12, and `[6, 12]`.
    #[test]
    fn the_chain_pulls_one_element_at_a_time() {
        let (all, end) = pulls([1, 2, 3, 4, 5, 6], true, 2, true);
        let mapped: Vec<_> = all.iter().filter_map(|p| p.mapped).collect();
        assert_eq!(mapped, [3, 6, 9, 12]);
        assert_eq!(end, End::TakeFull);
        let kept: Vec<_> = all.iter().filter(|p| p.passed).map(|p| p.value).collect();
        assert_eq!(kept, [2, 4]);
        // Filter first: map runs only on what passes.
        let (all, end) = pulls([1, 2, 3, 4, 5, 6], false, 3, true);
        assert_eq!(all.len(), 6);
        assert_eq!(all.iter().filter(|p| p.mapped.is_some()).count(), 3);
        assert_eq!(end, End::TakeFull);
        // More asked for than there is: the list runs out.
        let (all, end) = pulls([1, 2, 3, 4, 5, 6], true, 4, true);
        assert_eq!((all.len(), end), (6, End::Exhausted));
        // take(0) and a chain without a consumer pull nothing.
        assert_eq!(
            pulls([1, 2, 3, 4, 5, 6], true, 0, true),
            (vec![], End::TakeFull)
        );
        assert_eq!(
            pulls([1, 2, 3, 4, 5, 6], true, 2, false),
            (vec![], End::NoConsumer)
        );
        // The question's program.
        assert_eq!(Chain::closure_calls([3, 8, 5, 4, 7, 6], false, 2), 6);
        // The model against the real iterators, for every setting.
        for list in [[1, 2, 3, 4, 5, 6], [3, 8, 5, 4, 7, 6], [9, 9, 9, 1, 1, 2]] {
            for take in 0..=6 {
                let (mut m, mut f) = (0, 0);
                let real: Vec<u32> = list
                    .into_iter()
                    .map(|x| {
                        m += 1;
                        x * 3
                    })
                    .filter(|x| {
                        f += 1;
                        x % 2 == 0
                    })
                    .take(take)
                    .collect();
                let (all, _) = pulls(list, true, take, true);
                let model: Vec<u32> = all
                    .iter()
                    .filter(|p| p.passed)
                    .filter_map(|p| p.mapped)
                    .collect();
                assert_eq!(
                    (model, all.len(), all.len()),
                    (real, m, f),
                    "{list:?} {take}"
                );
                let (mut m, mut f) = (0, 0);
                let real: Vec<u32> = list
                    .into_iter()
                    .filter(|x| {
                        f += 1;
                        x % 2 == 0
                    })
                    .map(|x| {
                        m += 1;
                        x * 3
                    })
                    .take(take)
                    .collect();
                let (all, _) = pulls(list, false, take, true);
                let model: Vec<u32> = all.iter().filter_map(|p| p.mapped).collect();
                assert_eq!((model.len(), all.len()), (m, f), "{list:?} {take}");
                assert_eq!(model, real);
            }
        }
    }

    #[test]
    fn the_chain_figure_steps_and_counts() {
        let mut chain = Chain::new(&fig("trait-iter"));
        assert!(chain.readout().contains("nothing has run yet"));
        assert!(
            chain
                .draw()
                .contains("list.into_iter().map(|x| x * 3).filter(|x| x % 2 == 0)")
        );
        chain.act(&press("step"));
        assert!(chain.draw().contains("1 → 3") && chain.draw().contains("3: drops"));
        chain.act(&press("step"));
        assert!(chain.draw().contains("6: keeps") && chain.draw().contains("1 of 2"));
        run(&mut chain);
        assert!(chain.reached("done=1&map=4&filter=4&kept=2&pulled=4"));
        let drawing = chain.draw();
        assert!(drawing.contains("never pulled") && drawing.contains("[6, 12]"));
        assert!(drawing.contains("map ran 4 times"));
        assert!(
            chain
                .readout()
                .contains("take has its 2, says None and pulls nothing")
        );
        // The button starts it again.
        assert!(
            matches!(&chain.controls()[3], Control::Button { label, .. } if label == "Start again")
        );
        chain.act(&press("step"));
        assert!(chain.reached("done=0&map=0"));
        // No consumer: one step, and nothing ran.
        chain.act(&press("consumer"));
        run(&mut chain);
        assert!(chain.reached("done=1&map=0&filter=0&pulled=0&consumer=0"));
        assert!(chain.draw().contains("no consumer"));
        assert!(chain.readout().contains("no closure ran"));
        // A list given in the spec, and a bad one.
        let given = Chain::new(
            &fig("trait-iter")
                .set("list", "385476")
                .set("order", "filter"),
        );
        assert_eq!(given.list, [3, 8, 5, 4, 7, 6]);
        assert!(!given.map_first);
        assert_eq!(
            Chain::new(&fig("trait-iter").set("list", "12")).list,
            [1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn map_can_be_made_to_run_three_times() {
        let lesson = traits();
        // As it stands: four.
        let (mut figure, goal) = goal(&lesson, "mapthree");
        run(figure.as_mut());
        assert!(figure.reached("done=1&map=4") && !figure.reached(&goal));
        // Filter first and take(3).
        figure.act(&choose("order", 1));
        figure.act(&set("take", 3.0));
        run(figure.as_mut());
        assert!(figure.reached(&goal) && figure.reached("filter=6"));
        // Or keep the order and make the third element the second even one.
        let (mut figure, goal) = super::tests::goal(&lesson, "mapthree");
        figure.act(&hit("item:2"));
        run(figure.as_mut());
        assert!(figure.reached(&goal) && figure.reached("pulled=3"));
    }

    type Measured = (
        &'static str,
        &'static str,
        bool,
        usize,
        usize,
        bool,
        bool,
        bool,
    );

    /// Every closure the figure can make, as rustc 1.99 reports it:
    /// (name's use, hits' use, move, `size_of_val`, `align_of_val`, and
    /// whether it is accepted as `Fn`, `FnMut`, `FnOnce`).
    const MEASURED: [Measured; 24] = [
        ("unused", "unused", false, 0, 1, true, true, true),
        ("unused", "unused", true, 0, 1, true, true, true),
        ("unused", "read", false, 8, 8, true, true, true),
        ("unused", "read", true, 4, 4, true, true, true),
        ("unused", "inc", false, 8, 8, false, true, true),
        ("unused", "inc", true, 4, 4, false, true, true),
        ("read", "unused", false, 8, 8, true, true, true),
        ("read", "unused", true, 24, 8, true, true, true),
        ("read", "read", false, 16, 8, true, true, true),
        ("read", "read", true, 32, 8, true, true, true),
        ("read", "inc", false, 16, 8, false, true, true),
        ("read", "inc", true, 32, 8, false, true, true),
        ("push", "unused", false, 8, 8, false, true, true),
        ("push", "unused", true, 24, 8, false, true, true),
        ("push", "read", false, 16, 8, false, true, true),
        ("push", "read", true, 32, 8, false, true, true),
        ("push", "inc", false, 16, 8, false, true, true),
        ("push", "inc", true, 32, 8, false, true, true),
        ("drop", "unused", false, 24, 8, false, false, true),
        ("drop", "unused", true, 24, 8, false, false, true),
        ("drop", "read", false, 32, 8, false, false, true),
        ("drop", "read", true, 32, 8, false, false, true),
        ("drop", "inc", false, 32, 8, false, false, true),
        ("drop", "inc", true, 32, 8, false, false, true),
    ];

    #[test]
    fn every_closure_is_what_rustc_makes_of_it() {
        for (name, hits, moved, size, align, is_fn, is_fn_mut, is_fn_once) in MEASURED {
            let mut spec = fig("trait-closure").set("name", name).set("hits", hits);
            if moved {
                spec = spec.set("move", 1);
            }
            let closure = Capture::new(&spec);
            let what = format!("{name} {hits} {moved}");
            assert_eq!(closure.layout(), (size, align), "{what}");
            assert_eq!(closure.is_fn(), is_fn, "{what}");
            assert_eq!(closure.is_fn_mut(), is_fn_mut, "{what}");
            assert!(is_fn_once);
            assert!(closure.reached(&format!("name={name}&hits={hits}&size={size}")));
        }
    }

    #[test]
    fn the_closure_figure_shows_its_struct_and_its_calls() {
        let mut closure = Capture::new(&fig("trait-closure"));
        assert_eq!(
            closure.code(),
            [
                "let name = String::from(\"ab\");",
                "let mut hits: u32 = 0;",
                "let mut f = || {",
                "    let _ = name.len();",
                "    hits += 1;",
                "};"
            ]
        );
        let drawing = closure.draw();
        assert!(drawing.contains("name: &amp;String") && drawing.contains("hits: &amp;mut u32"));
        assert!(drawing.contains("16 bytes, aligned to 8"));
        assert!(drawing.contains("Fn: no") && drawing.contains("FnMut: yes"));
        assert!(closure.readout().contains("FnMut and FnOnce but not Fn"));
        // By reference, the outer variable counts.
        closure.act(&press("call"));
        closure.act(&press("call"));
        assert!(closure.reached("calls=2&outer=2") && !closure.reached("inner=2"));
        // Moved: 24 + 4, padded to 32, and the count stays inside.
        closure.act(&press("move"));
        assert_eq!(
            (closure.layout().0, closure.padding(), closure.calls),
            (32, 4, 0)
        );
        assert!(closure.draw().contains("padding"));
        closure.act(&press("call"));
        assert!(closure.reached("outer=0&inner=1"));
        assert!(closure.readout().contains("4 of them padding"));
        assert!(closure.draw().contains("f owns all it uses"));
        // A body that drops name runs once.
        closure.act(&choose("name", 3));
        assert!(closure.readout().contains("only FnOnce"));
        closure.act(&press("call"));
        closure.act(&press("call"));
        assert_eq!(closure.calls, 1);
        assert!(closure.draw().contains("E0382") && closure.draw().contains("freed"));
        assert!(matches!(
            &closure.controls()[3],
            Control::Button { enabled: false, .. }
        ));
        // Pushing changes the text; nothing captured is nothing held.
        closure.act(&choose("name", 2));
        closure.act(&press("call"));
        assert_eq!(closure.name_now().as_deref(), Some("ab!"));
        closure.act(&choose("name", 0));
        closure.act(&choose("hits", 0));
        assert_eq!(
            closure.code().last().map(String::as_str),
            Some("let f = move || {};")
        );
        assert!(
            closure
                .readout()
                .starts_with("The closure captures nothing and is 0 bytes")
        );
        assert!(closure.draw().contains("plain fn pointer"));
    }

    #[test]
    fn a_closure_can_count_for_itself() {
        let lesson = traits();
        let (mut figure, goal) = goal(&lesson, "counter");
        assert!(!figure.reached(&goal));
        figure.act(&choose("name", 0));
        figure.act(&press("move"));
        for _ in 0..3 {
            assert!(!figure.reached(&goal));
            figure.act(&press("call"));
        }
        assert!(figure.reached(&goal));
        assert!(
            figure
                .readout()
                .contains("hits outside is 0, the closure's own hits is 3")
        );
        // By reference it is 8 bytes and the outer variable counts.
        figure.act(&press("move"));
        for _ in 0..3 {
            figure.act(&press("call"));
        }
        assert!(figure.reached("size=8&outer=3") && !figure.reached(&goal));
    }

    /// The figures in every state worth looking at, each with its name.
    fn states() -> Vec<(String, Box<dyn Figure>)> {
        let mut all: Vec<(String, Box<dyn Figure>)> = Vec::new();
        for on in ["", "12", "1246", "123456"] {
            for dynamic in [false, true] {
                let mut spec = fig("trait-mono").set("on", on).set("body", 2000);
                if dynamic {
                    spec = spec.set("dyn", 1).set("pick", 1);
                }
                all.push((format!("mono {on} {dynamic}"), Box::new(Mono::new(&spec))));
            }
        }
        for kind in KINDS {
            for method in METHODS {
                for step in 0..=3 {
                    let spec = fig("trait-vtable")
                        .set("type", kind.key)
                        .set("method", method);
                    let mut call = Dispatch::new(&spec);
                    for _ in 0..step {
                        call.act(&press("step"));
                    }
                    all.push((
                        format!("vtable {} {method} {step}", kind.key),
                        Box::new(call),
                    ));
                }
            }
        }
        for list in ["123456", "999999", "888888", "385476"] {
            for order in ["map", "filter"] {
                for take in [0, 2, 6] {
                    for consumer in [1, 0] {
                        let spec = fig("trait-iter")
                            .set("list", list)
                            .set("order", order)
                            .set("take", take)
                            .set("consumer", consumer);
                        let mut chain = Chain::new(&spec);
                        for step in 0..=7 {
                            all.push((
                                format!("iter {list} {order} {take} {consumer} {step}"),
                                Box::new(chain.clone()),
                            ));
                            if chain.done() {
                                break;
                            }
                            chain.act(&press("step"));
                        }
                    }
                }
            }
        }
        for (name, hits, moved, ..) in MEASURED {
            let mut spec = fig("trait-closure").set("name", name).set("hits", hits);
            if moved {
                spec = spec.set("move", 1);
            }
            let mut closure = Capture::new(&spec);
            for calls in 0..=3 {
                all.push((
                    format!("closure {name} {hits} {moved} {calls}"),
                    Box::new(closure.clone()),
                ));
                closure.act(&press("call"));
            }
        }
        all
    }

    /// A value of `name="…"` in a tag.
    fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
        let rest = tag.split_once(&format!("{name}=\""))?.1;
        rest.split_once('"').map(|(value, _)| value)
    }

    /// The texts of a drawing: where each starts and ends by a generous
    /// guess at its glyphs' widths, its baseline, its size and its words.
    fn texts(drawing: &str) -> Vec<(f64, f64, f64, f64, String)> {
        drawing
            .split("<text ")
            .skip(1)
            .filter_map(|rest| {
                let (tag, rest) = rest.split_once('>')?;
                let body = rest
                    .split_once("</text>")?
                    .0
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"");
                let x: f64 = attribute(tag, "x")?.parse().ok()?;
                let y: f64 = attribute(tag, "y")?.parse().ok()?;
                let class = attribute(tag, "class")?;
                let size = if class.contains("lf-small") {
                    11.0
                } else if class.contains("lf-big") {
                    17.0
                } else {
                    13.0
                };
                let glyph = if class.contains("lf-mono") {
                    0.6
                } else if class.contains("lf-big") || class.contains("lf-bold") {
                    0.56
                } else {
                    0.52
                };
                let width = body.chars().count() as f64 * size * glyph;
                let (left, right) = if class.contains("lf-mid") {
                    (x - width / 2.0, x + width / 2.0)
                } else if class.contains("lf-end") {
                    (x - width, x)
                } else {
                    (x, x + width)
                };
                Some((left, right, y, size, body))
            })
            .collect()
    }

    /// The boxes of a drawing: left, top, width, height.
    fn boxes(drawing: &str) -> Vec<(f64, f64, f64, f64)> {
        drawing
            .split("<rect ")
            .skip(1)
            .filter_map(|rest| {
                let tag = rest.split_once("/>")?.0;
                let number = |name| attribute(tag, name)?.parse::<f64>().ok();
                Some((
                    number("x")?,
                    number("y")?,
                    number("width")?,
                    number("height")?,
                ))
            })
            .collect()
    }

    /// Nothing the tests can see of a drawing's looks is wrong: no text
    /// leaves the figure, runs out of the box it is in, or lies over
    /// another, in any state; and nothing is smaller than `lf-small`.
    #[test]
    fn no_text_leaves_its_place() {
        let mut wrong = std::collections::BTreeSet::new();
        for (name, figure) in states() {
            let (width, height) = figure.size();
            assert!(width <= 400 && height <= 340, "{name}");
            let drawing = figure.draw();
            assert!(!drawing.contains("lf-tiny"), "{name}");
            assert!(figure.readout().ends_with('.'), "{name}");
            let texts = texts(&drawing);
            let boxes = boxes(&drawing);
            for (at, (left, right, y, size, body)) in texts.iter().enumerate() {
                if *left < 0.0 || *right > f64::from(width) || *y > f64::from(height) - 4.0 {
                    wrong.insert(format!(
                        "{body:?} leaves the figure ({left:.0}..{right:.0}, y {y}) [{name}]"
                    ));
                }
                let middle = (left + right) / 2.0;
                for (x, top, wide, high) in &boxes {
                    let inside = (*top..=top + high).contains(&(y - size * 0.3))
                        && (*x..=x + wide).contains(&middle);
                    if inside && (*left < *x || *right > x + wide) {
                        wrong.insert(format!(
                            "{body:?} runs out of its box ({left:.0}..{right:.0} in {x:.0}..{:.0}) [{name}]",
                            x + wide
                        ));
                    }
                }
                for (other_left, other_right, other_y, _, other) in &texts[at + 1..] {
                    if (y - other_y).abs() < 10.0 && *right > *other_left && *other_right > *left {
                        wrong.insert(format!("{body:?} lies over {other:?} [{name}]"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
