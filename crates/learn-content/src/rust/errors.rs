//! Errors, panics and unwinding.
//!
//! Its figures: an error travelling up three functions through `?`, a
//! stack unwinding after a panic, and one integer operation under every
//! overflow rule. What the first two show was taken from real runs of the
//! programs in the lesson's text (rustc 1.99, Linux).

use learn_types::{FigureSpec, Lesson, fig};

use crate::bits::register::minus;
use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, slider,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![errors()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "err-chain" => Box::new(Chain::new(spec)),
        "err-unwind" => Box::new(Unwind::new(spec)),
        "err-overflow" => Box::new(Overflow::new(spec)),
        _ => return None,
    })
}

fn errors() -> Lesson {
    Lesson::new("rust", "errors", "Errors, panics and unwinding", 20)
        .summary("Design a function's error type, follow an error through `?` and a panic through the stack, and predict the exit status, what was cleaned up and what an integer overflow gives.")
        .text(
            r"A program meets two kinds of trouble. Some is **expected**: the file is not there, the port is taken, the input is not a number. Some is a **bug**: an index past the end, a state the code said could not happen. Rust keeps the two apart. An expected failure is an ordinary **value** that a function returns. A bug is a **panic**, which stops the thread.

Python has one mechanism for both, the exception, and nothing in `def load(path):` says what it may raise. C returns −1 and leaves the reason in `errno`, as you saw with system calls, and nothing makes the caller look. In Rust the failure is in the signature, and the compiler warns when a `Result` is thrown away unread: `unused Result that must be used`.

The two types are plain enums from the standard library:

```rust
enum Option<T> {
    None,
    Some(T),
}

enum Result<T, E> {
    Ok(T),
    Err(E),
}
```

So everything from the layout lesson holds. `Option<Box<T>>` is 8 bytes, because the null pointer is the niche for `None`. `Result<u16, ParseIntError>` is 4 bytes: a tag beside the payload. There is no hidden table of handlers and nothing to pay when nothing fails: returning an `Err` is returning a value, and to reach the `T` you must say what happens in the other case, with a `match`.",
        )
        .text(
            r"A `match` on every call would bury the logic, so Rust has the `?` operator. After an expression of type `Result` it means: if this is `Ok`, give me the value inside; if it is `Err`, **return** from this function now, with the error. This line

```rust
let text = fs::read_to_string(path)?;
```

stands for this `match`:

```rust
let text = match fs::read_to_string(path) {
    Ok(value) => value,
    Err(e) => return Err(From::from(e)),
};
```

Look at `From::from(e)`. The error is **converted** into the error type the enclosing function returns, by the `From` implementation between the two types. So one function can use `?` on calls that fail in different ways, once it has said how each failure becomes its own error:

```rust
#[derive(Debug)]
enum ConfigError {
    Io(io::Error),
    Parse(ParseIntError),
}

impl From<io::Error> for ConfigError {
    fn from(e: io::Error) -> Self {
        ConfigError::Io(e)
    }
}

impl From<ParseIntError> for ConfigError {
    fn from(e: ParseIntError) -> Self {
        ConfigError::Parse(e)
    }
}

fn read_port(path: &str) -> Result<u16, ConfigError> {
    let text = fs::read_to_string(path)?;
    let port = text.trim().parse::<u16>()?;
    Ok(port)
}
```

Take the first `impl` away and the first `?` no longer compiles. The error is E0277: the `?` could not convert the error to `ConfigError`, and under the `?` the compiler says why: `the trait From<std::io::Error> is not implemented for ConfigError`. On an `Option`, `?` does the same with `None`.",
        )
        .choice(
            "toobig",
            "The file `port.txt` holds the text `70000`. What does `read_port(\"port.txt\")` return?",
            &[
                "`Ok(4464)`: 70 000 wraps round in 16 bits",
                "`Ok(65535)`: the largest `u16`",
                "`Err(ConfigError::Parse(..))`",
                "Nothing: `parse` panics",
            ],
            2,
            "A `u16` stops at 65 535, and `parse` never wraps or clamps: a number that does not fit is an error, `ParseIntError { kind: PosOverflow }`. The second `?` passes it to `From::from`, which wraps it as `ConfigError::Parse`, and `read_port` returns that. 4 464 is what 70 000 would be modulo 65 536, and it is exactly the silent damage a `Result` is there to prevent. Nothing panics either: a wrong number in a file is an expected failure, so it comes back as a value.",
        )
        .hint("What is the largest `u16`? And what does the second `?` do with an `Err`?")
        .text(
            r#"The rest of the program:

```rust
fn start(path: &str) -> Result<u16, Box<dyn Error>> {
    let port = read_port(path)?;
    println!("listening on port {port}");
    Ok(port)
}

fn main() -> Result<(), Box<dyn Error>> {
    start("port.txt")?;
    Ok(())
}
```

`Box<dyn Error>` is a trait object, as in the traits lesson: a 16-byte fat pointer to a value of *any* type that implements `std::error::Error`. That trait asks for `Debug` and `Display` and offers `source()`, the error underneath this one. The standard library converts every such type into the box, so the `?` in `start` accepts a `ConfigError` once you have written `impl Error for ConfigError {}` and a `Display` for it.

Which error type should a function have?

- A **library** returns its own enum, one variant for each way of failing, so that a caller can `match` on it and react: try again on `Io`, tell the user on `Parse`.
- An **application** mostly wants to report and stop. `Box<dyn Error>` is enough there: the caller can print it, but can no longer `match` on it without a downcast.

Two crates take the typing away: **thiserror** derives `Display`, `Error` and the `From` implementations for your enum, and **anyhow** gives you a better `Box<dyn Error>` that can carry a note about what you were doing.

When `main` returns `Err(e)`, the runtime prints `Error: ` and the error's `Debug` form to stderr, and the process exits with status **1**."#,
        )
        .figure(
            fig("err-chain").set("fault", "nofile"),
            "The whole program, and no file called port.txt. Press Step and follow the error up: each `?` converts it with `From::from` and returns it. Then try the other failures, and press a `?` in the drawing to write `.unwrap()` there.",
        )
        .goal(
            "bare",
            "Make the program die with exit status 101 and a panic message that shows a bare `ParseIntError`, not one wrapped in `ConfigError`.",
            fig("err-chain"),
            "done=1&status=101&carried=parse",
            "Only `.unwrap()` on the `parse` call itself does it. It panics before any `?` has run, so the message shows the error as `parse` made it: `called Result::unwrap() on an Err value: ParseIntError { kind: InvalidDigit }`. One call further up, in `start`, the same failure prints `Parse(ParseIntError { kind: InvalidDigit })`: by then it has passed one `?` and `From::from` has wrapped it.

The two statuses are worth knowing apart. 1 is what Rust's runtime exits with when `main` returns an `Err`. 101 is what it exits with when the main thread panics. And count the conversions on the path without any `unwrap`: three `?`, three calls of `From::from`, the last of them from `Box<dyn Error>` to itself, which changes nothing.",
        )
        .hint("An error is wrapped by the first `?` it passes. Which call makes the `ParseIntError`, and what must stand there in place of `?`? The file has to hold something that is not a port, too.")
        .text(
            r#"`match` and `?` are the base. For the common shapes there are methods, called **combinators**, that take the value apart for you:

```rust
let some: Option<u32> = Some(20);
let none: Option<u32> = None;

some.map(|n| n + 1);                   // Some(21)
none.map(|n| n + 1);                   // None
some.and_then(|n| n.checked_sub(30));  // None
some.ok_or("missing");                 // Ok(20)
none.ok_or("missing");                 // Err("missing")
none.unwrap_or(0);                     // 0
```

- `map` changes the value inside and leaves a `None` or an `Err` alone.
- `and_then` is for a step that can fail too: the closure returns an `Option` (or a `Result`), and the two layers become one.
- `ok_or` turns an `Option` into a `Result` by naming the error; `.ok()` goes the other way and forgets the error.
- `unwrap_or` ends the chain with a default.

Each is a `match` you could have written yourself. A typical line reads a setting and falls back:

```rust
let workers = std::env::var("WORKERS")
    .ok()
    .and_then(|v| v.parse::<usize>().ok())
    .unwrap_or(1);
```

And `.ok()?`, in a function that returns an `Option`, says "if this failed, I have no answer":

```rust
fn port(text: &str) -> Option<u16> {
    let n = text.trim().parse::<u16>().ok()?;
    Some(n)
}
```"#,
        )
        .number(
            "combine",
            r#"What is `total`?

```rust
let total: u32 = ["8", "x", "300"]
    .iter()
    .map(|s| s.parse::<u8>().map(u32::from).unwrap_or(1))
    .sum();
```"#,
            10.0,
            "",
            "`\"8\"` parses: `Ok(8)`, widened by `map` to a `u32`, so 8. `\"x\"` is an `Err`, so `map` does nothing and `unwrap_or` gives 1. `\"300\"` is an `Err` as well, because a `u8` stops at 255 and `parse` does not wrap: 1 again. 8 + 1 + 1 = 10.

Had you counted 300, or 44 (300 modulo 256), you were trusting `parse` to do something it refuses to do. And notice what the line hides: two of three inputs were bad and nothing says so. A default is right for a setting that may be absent; for data it is usually a bug you will look for later.",
        )
        .hint("`parse::<u8>()` gives an `Err` for anything that is not a whole number from 0 to 255.")
        .text(
            r#"`unwrap()` takes the value out of a `Some` or an `Ok`, and **panics** on a `None` or an `Err`. `expect("...")` does the same with your message in front. Both say: *I claim this cannot fail here; if I am wrong, stop.* That is honest in three places:

- in tests, examples and throwaway scripts, where stopping is the right reaction;
- where the code proves it, as in `"127.0.0.1".parse::<IpAddr>().unwrap()` on a constant;
- where going on would be worse than stopping and no caller could do anything with an error.

It is dishonest on anything that comes from outside: a file, the network, an environment variable, a user. That failure is expected, so it belongs in a `Result`. Prefer `expect` with the reason the value must be there: its message is all the person reading the crash will have.

A panic is also what the language raises for a bug: an index out of bounds, a division by zero, a `RefCell` borrowed mutably twice. This program

```rust
fn main() {
    let v = vec![1, 2, 3];
    let i = v.len();
    println!("{}", v[i]);
}
```

prints this to stderr (the number in brackets is the kernel's id for the thread, different on every run; for the main thread it is the process id):

```
thread 'main' (1403793) panicked at src/main.rs:4:21:
index out of bounds: the len is 3 but the index is 3
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```"#,
        )
        .text(
            r#"A panic does not kill the process on the spot. By default it **unwinds** the stack:

1. The **panic hook** runs and prints the message.
2. The function that panicked stops. Every value it still owns is **dropped**, as if it had returned.
3. The same happens in its caller, and in that one's caller, frame by frame, until the thread's stack is empty.
4. The thread ends. If it was the main thread, the process exits with status **101**.

Step 2 is the point of it. Because `Drop` runs, a panic still closes files, flushes a `BufWriter`, frees memory and releases locks: the RAII of the ownership lesson holds on this path as well. Python's `with` and `finally` give you the same on an exception, but you have to write them; here the cleaning up belongs to the type.

The order of drops: a function's **locals** go in the **reverse** of the order they were declared, because a later one may borrow from an earlier one. A struct's **fields** go in the order they are **declared**, after the struct's own `drop` has run.

The next figure is this program at the moment `step` panics. `STATS` is a `static Mutex<Stats>`, and `epoch` holds its guard.

```rust
fn run() -> io::Result<()> {
    let mut out = BufWriter::new(File::create("run.log")?);
    out.write_all(b"epoch 1 started\n")?;
    epoch()
}

fn epoch() -> io::Result<()> {
    let batch = vec![0.0_f32; 1024];
    let mut stats = STATS.lock().unwrap();
    stats.steps += 1;
    step(&batch)
}

fn step(batch: &[f32]) -> io::Result<()> {
    let grads = vec![0.0_f32; batch.len()];
    let mut ckpt = BufWriter::new(File::create("ckpt.tmp")?);
    ckpt.write_all(b"weights of step 1\n")?;
    let last = grads[batch.len()];   // the bug: one past the end
    writeln!(ckpt, "{last}")
}
```"#,
        )
        .figure(
            fig("err-unwind"),
            "Three frames, five values, and outside the stack the things they stand for. Before you press Step, say which value goes first. Press a frame to move the panic there: `epoch` and `run` panic after the call below them has returned.",
        )
        .order(
            "droporder",
            "`step` panics as in the figure: on the main thread, with unwinding and nothing to catch it. Put the drops in the order they happen.",
            &[
                "`ckpt` in `step`: 18 bytes reach ckpt.tmp",
                "`grads` in `step`: its heap block is freed",
                "`stats` in `epoch`: the mutex is unlocked",
                "`batch` in `epoch`: its heap block is freed",
                "`out` in `run`: 16 bytes reach run.log",
            ],
            "The innermost frame goes first, and inside a frame the last value declared goes first. `step` declared `grads` and then `ckpt`, so `ckpt` is dropped before `grads`. `epoch` declared `batch` and then `stats`, so the guard goes before the batch. `run` comes last, with `out`. Five drops, and both files end complete: 18 and 16 bytes, exactly as a normal return would leave them. Only then does the process exit, with status 101.",
        )
        .hint("Frames unwind from the inside out. Within one frame, the value declared last is dropped first.")
        .text(
            r#"Unwinding stops at the bottom of the **thread's** stack, not the process's. When a spawned thread panics, that thread ends and the others run on. Whoever holds its `JoinHandle` hears of it: `join()` returns `Err` with the panic's payload (its message) where a normal end gives `Ok` with the closure's result.

```rust
let handle = thread::spawn(move || {
    let mut total = theirs.lock().unwrap();
    *total += 1;
    panic!("the worker gives up");
});
let joined = handle.join();   // Err(..), and main goes on
```

The unwinding dropped the worker's guard, so the mutex is unlocked. But the worker died in the middle of changing the data and may have left it half done. A `Mutex` remembers that: a guard dropped during a panic marks the mutex **poisoned**, and from then on `lock()` returns `Err(PoisonError)` to everyone. This is why `lock()` returns a `Result` at all, and why `lock().unwrap()` is the usual and honest call: *if another thread died holding this, I should not go on either*. If you know the data is still good, `into_inner()` on that error hands you the guard anyway.

You can stop an unwinding yourself: `std::panic::catch_unwind(|| ...)` runs a closure and returns `Err(payload)` if it panicked. It is not an everyday `try` and `except`. It is for boundaries: a thread pool that must outlive a job that panics (you write one in this course's build), a server that answers 500 and keeps serving, and the edge between Rust and C."#,
        )
        .choice(
            "poison",
            "A worker thread panics while it holds the guard of a shared `Mutex`. The program unwinds on panic. Afterwards the main thread calls `total.lock().unwrap()` on the same mutex. What happens?",
            &[
                "It blocks for ever: the worker died holding the lock",
                "It gets the guard, as if nothing had happened",
                "`lock()` returns `Err(PoisonError)`, so `unwrap()` panics in main too: exit status 101",
                "Nothing: the process ended when the worker panicked",
            ],
            2,
            "The unwinding dropped the worker's guard, so the lock is free: no deadlock. But a guard dropped during a panic poisons the mutex, and `lock()` then returns `Err(PoisonError)`. `unwrap()` turns that into a second panic, this time on the main thread, which ends the process with status 101: `called Result::unwrap() on an Err value: PoisonError { .. }`. The panic of a spawned thread alone ends only that thread, which is the last option's mistake.

A PyTorch `DataLoader` gets the same isolation by other means: its workers are processes, so one that dies cannot corrupt the parent's memory, and the parent raises an error when it notices.",
        )
        .goal(
            "survive",
            "`step` panics. Arrange things so that the process still ends with status 0 and `STATS` is **not** poisoned.",
            fig("err-unwind"),
            "done=1&from=step&status=0&poisoned=0",
            "`catch_unwind` in `epoch`, round the call of `step`. The unwinding drops `ckpt` and `grads` and stops there. The guard lives in `epoch`'s frame, which is never unwound: it is dropped later, on an ordinary return, so nothing is poisoned.

Catch one frame further out, in `run`, and the unwinding passes through `epoch`: four drops, one of them the guard, and the mutex is poisoned although the process survives. Running on a spawned thread ends the same way. Where you catch decides which state you must distrust afterwards.",
        )
        .hint("The guard is a local of `epoch`. The mutex is poisoned only if that frame is unwound.")
        .text(
            r#"Unwinding is the default, not a law. Four things end the process at once, and **no further destructor runs**.

**A panic while panicking.** If a `drop` panics while the stack is already unwinding, the runtime gives up: `panic in a destructor during cleanup`, then `abort()`. So a `Drop` must never panic.

**The profile says so.** In `Cargo.toml`:

```toml
[profile.release]
panic = "abort"
```

Every panic then prints its message and calls `abort()`. The compiler leaves out the unwinding code in your own crates, so the binary is a little smaller, and a bug cannot leave a half-dead process behind. The price: nothing is cleaned up, and `catch_unwind` catches nothing, so one panicking job takes the whole server down.

**A panic that reaches the edge of an `extern "C"` function.** C knows nothing of unwinding, and a panic travelling through C frames would be undefined behaviour. Rust aborts instead: `panic in a function that cannot unwind`. A Rust function that C calls must catch its panics and return an error code, as the lesson on calling C shows.

**Out of memory.** A failed allocation prints `memory allocation of ... bytes failed` and aborts; `Vec::try_reserve` is how you get a `Result` instead. On Linux you will more often meet the other ending: the allocation succeeds, and the OOM killer sends SIGKILL when the pages are touched (status 137).

`abort()` raises the signal **SIGABRT**, number 6. From the processes lesson: a shell reports a process killed by signal n as 128 + n. So an aborted Rust program shows status **134**, against 101 for a panic that unwound and 1 for an `Err` returned from `main`.

One more way out skips every destructor: `std::process::exit(code)` ends the process where it stands. No `drop` runs, on any thread. Return from `main` when you can."#,
        )
        .goal(
            "released",
            "This build has `panic = \"abort\"`. Step it to the end and read what was lost. Then change one thing so that the same panic ends with the lock released and exit status 101.",
            fig("err-unwind").set("abort", 1),
            "done=1&from=step&status=101&lock=free",
            "With `abort` the status is 134 and nothing is dropped. The 16 bytes for run.log and the 18 for ckpt.tmp were still in their `BufWriter`s, in the process's own memory, and they die with it: both files are left empty. The kernel does close the file descriptors and take the memory back, as it does for any dead process. What is lost is everything your destructors would have done: flushing, removing a temporary file, sending a last message.

Switch to `unwind` and the same bug drops all five values, writes both files and exits with 101. This is the usual reason the last lines of a log are missing after a crash, in any language: they were in a buffer.",
        )
        .hint("Only one control decides whether destructors run at all.")
        .number(
            "status",
            "A release build has `panic = \"abort\"` in its profile. Its `main` starts four worker threads and joins them. Worker 3 indexes past the end of a slice. What does `echo $?` print after the program?",
            134.0,
            "",
            "134. With `abort` a panic on any thread ends the whole process through SIGABRT, signal 6, and the shell shows 128 + 6. `join()` never returns.

With unwinding only worker 3 would have ended. `join()` would have returned `Err`, and the status would be whatever `main` did next: 0 if it ignored the result, 101 if it called `unwrap()` on it.",
        )
        .hint("`abort()` raises SIGABRT, signal 6. How does a shell report a death by signal?")
        .text(
            r"One panic deserves a closer look, because whether it happens depends on how you build. From the first course: a `u8` holds 0 to 255, and the adder simply goes round the wheel. Rust's rule for `+`, `-` and `*` on integers:

- in a **debug** build (`cargo build`, `cargo test`) an overflow **panics**: `attempt to add with overflow`;
- in a **release** build (`--release`) the check is left out and the result **wraps** in two's complement. That is defined behaviour, unlike signed overflow in C, but it is almost never what you meant.

(`overflow-checks = true` in a profile keeps the check in a release build. And when both operands are constants the compiler refuses outright: `this arithmetic operation will overflow`.)

Where an overflow can really happen, say what you want with a method, and the build no longer matters:

- `a.checked_add(b)` gives an `Option`, `None` on overflow. For sizes and offsets read from a file or the network.
- `a.wrapping_add(b)` wraps, on purpose. For hashes, checksums and sequence numbers.
- `a.saturating_add(b)` stops at the type's largest or smallest value. For counters and pixel values.
- `a.overflowing_add(b)` gives the wrapped value and a `bool` saying whether it wrapped. For building wide arithmetic from narrow.

The same four exist for `sub`, `mul` and the rest. The classic bug they prevent is `len - 1` on a `usize` that is 0: in a release build that is 18 446 744 073 709 551 615, and the index after it is far outside everything.",
        )
        .number(
            "wrap250",
            "`a` and `b` are `u8` values read at run time: 250 and 10. What does `a.wrapping_add(b)` give?",
            4.0,
            "",
            "250 + 10 = 260, and a `u8` counts modulo 256: 260 − 256 = 4. In bits, 260 is 1 0000 0100; the ninth bit has nowhere to go and the low eight are 0000 0100.

The other three: `checked_add` gives `None`, `saturating_add` gives 255, and `overflowing_add` gives `(4, true)`. A plain `a + b` panics in a debug build and gives 4 in a release build.",
        )
        .hint("A `u8` counts modulo 256.")
        .figure(
            fig("err-overflow"),
            "Your answer, checked: the exact result in bits, the eight that are kept, and what each way of writing the operation gives. Try 250 − 251, then 16 × 16.",
        )
        .goal(
            "minwrap",
            "Switch to `i8` and build a subtraction that overflows and wraps round to exactly 127.",
            fig("err-overflow"),
            "type=i8&op=sub&overflow=1&wrapped=127",
            "−128 − 1 is the simplest: −129 does not fit, and in bits 1000 0000 minus 1 is 0111 1111, which reads as 127. That is the seam of the two's complement wheel crossed backwards: `i8::MIN.wrapping_sub(1) == i8::MAX`. Any pair with an exact result of −129 does the same.

For that pair `checked_sub` gives `None`, `saturating_sub` stays at −128 and `overflowing_sub` gives `(127, true)`. A loss that wraps from very negative to very positive, or a counter that goes from 0 to the largest value, is how this shows up in real code, and only the debug build tells you.",
        )
        .hint("The smallest `i8` is −128. Which exact result is one step below it?")
        .text(
            "**What you can do now**

- Write out the `match` a `?` stands for, and say which `From` implementation it calls.
- Choose an error type: an enum for a library, `Box<dyn Error>` for an application, and say when `unwrap` and `expect` are honest.
- Follow a panic through the stack: the order of the drops, where a thread's end or a `catch_unwind` stops it, and when a mutex is poisoned.
- Give the exit status: 1 for an `Err` from `main`, 101 for a panic that unwound, 134 for an abort.
- Predict an integer overflow in a debug and a release build, and pick `checked_`, `wrapping_`, `saturating_` or `overflowing_`.

Next: unsafe Rust and the rules it must keep.",
        )
}

/// `text` cut into lines of at most `width` characters, at its spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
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

/// "1st", "2nd", "3rd", "4th".
fn ordinal(n: usize) -> String {
    let end = match (n % 10, n % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

// An error travelling up through `?`.

/// What is wrong with the file the program reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// Nothing: the file holds `8080`.
    None,
    /// There is no file.
    NoFile,
    /// The file holds `http`.
    NotNumber,
    /// The file holds `70000`, too large for a `u16`.
    TooLarge,
}

impl Fault {
    const ALL: [Self; 4] = [Self::None, Self::NoFile, Self::NotNumber, Self::TooLarge];

    fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::NoFile => "nofile",
            Self::NotNumber => "text",
            Self::TooLarge => "big",
        }
    }

    /// What is on disk, in words.
    fn disk(self) -> &'static str {
        match self {
            Self::None => "port.txt holds 8080",
            Self::NoFile => "there is no file called port.txt",
            Self::NotNumber => "port.txt holds http",
            Self::TooLarge => "port.txt holds 70000",
        }
    }

    /// The call that fails: 0 reads the file, 1 parses it.
    fn origin(self) -> Option<usize> {
        match self {
            Self::None => None,
            Self::NoFile => Some(0),
            Self::NotNumber | Self::TooLarge => Some(1),
        }
    }

    /// The error as the failing call makes it, in its `Debug` form.
    fn raw(self) -> &'static str {
        match self {
            Self::None => "",
            Self::NoFile => {
                "Os { code: 2, kind: NotFound, message: \"No such file or directory\" }"
            }
            Self::NotNumber => "ParseIntError { kind: InvalidDigit }",
            Self::TooLarge => "ParseIntError { kind: PosOverflow }",
        }
    }

    /// The variant of `ConfigError` the error is wrapped in.
    fn variant(self) -> &'static str {
        if self == Self::NoFile { "Io" } else { "Parse" }
    }
}

/// How far the error has been wrapped on its way up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrap {
    /// As the failing call made it: an `io::Error` or a `ParseIntError`.
    Raw,
    /// Inside a `ConfigError`.
    Config,
    /// That `ConfigError` inside a `Box<dyn Error>`.
    Boxed,
}

/// One press of Step in the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Happened {
    /// The call at a site gave `Ok` and the value was taken out.
    Passed(usize),
    /// The call at a site made the error.
    Failed(usize),
    /// The `?` at a site converted the error and returned it.
    Returned { site: usize, wrap: Wrap },
    /// The `unwrap` at a site panicked on the error.
    Panicked { site: usize, wrap: Wrap },
    /// `main` returned and the process exited with this status.
    Exited(u8),
}

/// The four calls that can fail, innermost first: the function each is in
/// and the call as it is written.
const SITES: [(&str, &str); 4] = [
    ("read_port", "fs::read_to_string(path)"),
    ("read_port", "text.trim().parse::<u16>()"),
    ("start", "read_port(path)"),
    ("main", "start(\"port.txt\")"),
];

/// Where each site's row is drawn.
const SITE_Y: [f64; 4] = [172.0, 192.0, 106.0, 40.0];

/// Three functions calling each other with `?`, and an error on its way up.
#[derive(Clone, Debug)]
pub struct Chain {
    fault: Fault,
    /// The sites written `.unwrap()` in place of `?`.
    unwrap: [bool; 4],
    /// How many steps of the run have been taken.
    at: usize,
}

impl Chain {
    /// `fault` is what is wrong (`none`, `nofile`, `text` or `big`) and
    /// `unwrap` the site, 0 to 3, written with `.unwrap()`.
    pub fn new(spec: &FigureSpec) -> Self {
        let fault = Fault::ALL
            .into_iter()
            .find(|f| f.key() == spec.text("fault", "none"))
            .unwrap_or(Fault::None);
        let mut unwrap = [false; 4];
        if let Ok(site) = usize::try_from(spec.whole("unwrap", -1))
            && site < 4
        {
            unwrap[site] = true;
        }
        Self {
            fault,
            unwrap,
            at: 0,
        }
    }

    /// The whole run, one entry for each press of Step.
    fn script(&self) -> Vec<Happened> {
        let Some(origin) = self.fault.origin() else {
            let mut all: Vec<Happened> = (0..4).map(Happened::Passed).collect();
            all.push(Happened::Exited(0));
            return all;
        };
        let mut all: Vec<Happened> = (0..origin).map(Happened::Passed).collect();
        all.push(Happened::Failed(origin));
        let mut wrap = Wrap::Raw;
        for site in [origin, 2, 3] {
            if self.unwrap[site] {
                all.push(Happened::Panicked { site, wrap });
                return all;
            }
            wrap = if site < 2 { Wrap::Config } else { Wrap::Boxed };
            all.push(Happened::Returned { site, wrap });
        }
        all.push(Happened::Exited(1));
        all
    }

    fn seen(&self) -> Vec<Happened> {
        let mut all = self.script();
        all.truncate(self.at);
        all
    }

    fn done(&self) -> bool {
        self.at >= self.script().len()
    }

    /// The exit status, once the run is over.
    fn status(&self) -> Option<u8> {
        if !self.done() {
            return None;
        }
        match self.script().last() {
            Some(Happened::Exited(status)) => Some(*status),
            Some(Happened::Panicked { .. }) => Some(101),
            _ => None,
        }
    }

    /// How many times `From::from` has run so far.
    fn froms(&self) -> usize {
        self.seen()
            .iter()
            .filter(|h| matches!(h, Happened::Returned { .. }))
            .count()
    }

    /// How far the error is wrapped now, if there is one.
    fn wrap_now(&self) -> Option<Wrap> {
        self.seen().iter().rev().find_map(|h| match h {
            Happened::Failed(_) => Some(Wrap::Raw),
            Happened::Returned { wrap, .. } | Happened::Panicked { wrap, .. } => Some(*wrap),
            _ => None,
        })
    }

    /// The error's `Debug` form at a stage of wrapping.
    fn debug(&self, wrap: Wrap) -> String {
        match wrap {
            Wrap::Raw => self.fault.raw().to_owned(),
            Wrap::Config | Wrap::Boxed => {
                format!("{}({})", self.fault.variant(), self.fault.raw())
            }
        }
    }

    /// The error's type at a stage of wrapping.
    fn type_of(&self, wrap: Wrap) -> String {
        match wrap {
            Wrap::Raw if self.fault == Fault::NoFile => "io::Error".to_owned(),
            Wrap::Raw => "ParseIntError".to_owned(),
            Wrap::Config => format!("ConfigError::{}(..)", self.fault.variant()),
            Wrap::Boxed => "Box<dyn Error>".to_owned(),
        }
    }

    /// The value in hand after the last step.
    fn value_now(&self) -> String {
        match self.seen().last() {
            None => "nothing yet".to_owned(),
            Some(Happened::Passed(0)) => "Ok(\"8080\\n\")".to_owned(),
            Some(Happened::Passed(_)) => "Ok(8080)".to_owned(),
            Some(Happened::Exited(0)) => "Ok(())".to_owned(),
            Some(_) => self
                .wrap_now()
                .map_or_else(String::new, |w| format!("Err({})", self.type_of(w))),
        }
    }

    /// How a site is written: `?` or `.unwrap()`.
    fn written(&self, site: usize) -> &'static str {
        if self.unwrap[site] { ".unwrap()" } else { "?" }
    }

    /// What a step did, in a sentence.
    fn told(&self, happened: Happened) -> String {
        match happened {
            Happened::Passed(0) => format!(
                "fs::read_to_string returns Ok(\"8080\\n\"), and the {} takes the text out.",
                self.written(0)
            ),
            Happened::Passed(1) => format!(
                "parse returns Ok(8080), the {} takes the number out, and read_port returns Ok(8080).",
                self.written(1)
            ),
            Happened::Passed(2) => {
                "read_port gave Ok(8080): start prints its line and returns Ok(8080).".to_owned()
            }
            Happened::Passed(_) => "start gave Ok(8080): main has nothing left to do.".to_owned(),
            Happened::Failed(0) => {
                "fs::read_to_string returns Err(io::Error): the kernel answered ENOENT, error 2."
                    .to_owned()
            }
            Happened::Failed(_) if self.fault == Fault::TooLarge => {
                "parse returns Err(ParseIntError): 70000 is past 65 535, the largest u16."
                    .to_owned()
            }
            Happened::Failed(_) => {
                "parse returns Err(ParseIntError): the h of http is not a digit.".to_owned()
            }
            Happened::Returned { site: 2, .. } => {
                "The ? in start calls From::from: the ConfigError goes into a Box<dyn Error>, and start returns Err."
                    .to_owned()
            }
            Happened::Returned { site: 3, .. } => {
                "The ? in main calls From::from, here from Box<dyn Error> to itself: no change, and main returns Err."
                    .to_owned()
            }
            Happened::Returned { .. } => format!(
                "The ? in read_port calls From::from: the {} becomes ConfigError::{}, and read_port returns Err.",
                self.type_of(Wrap::Raw),
                self.fault.variant()
            ),
            Happened::Panicked { site, wrap } => format!(
                "In {}, .unwrap() panics with the {} it found. The main thread unwinds: status 101.",
                SITES[site].0,
                self.type_of(wrap)
            ),
            Happened::Exited(0) => "main returns Ok(()): the process exits with status 0.".to_owned(),
            Happened::Exited(_) => {
                "main returned Err: the runtime prints it in its Debug form and exits with status 1."
                    .to_owned()
            }
        }
    }

    /// What the terminal shows once the run is over.
    fn terminal(&self) -> Option<String> {
        if !self.done() {
            return None;
        }
        match self.script().last() {
            Some(Happened::Exited(0)) => Some("listening on port 8080".to_owned()),
            Some(Happened::Exited(_)) => Some(format!("Error: {}", self.debug(Wrap::Boxed))),
            Some(Happened::Panicked { wrap, .. }) => Some(format!(
                "called `Result::unwrap()` on an `Err` value: {}",
                self.debug(*wrap)
            )),
            _ => None,
        }
    }

    /// A site's outcome so far: the word and its class.
    fn mark(seen: &[Happened], site: usize) -> Option<(&'static str, &'static str)> {
        seen.iter().rev().find_map(|h| match *h {
            Happened::Passed(s) if s == site => Some(("Ok", "lf-good")),
            Happened::Failed(s) if s == site => Some(("Err", "lf-bad lf-bold")),
            Happened::Returned { site: s, .. } if s == site => Some(("Err, returned", "lf-bad")),
            Happened::Panicked { site: s, .. } if s == site => Some(("panic", "lf-bad lf-bold")),
            _ => None,
        })
    }

    fn draw_site(&self, svg: &mut Svg, site: usize, seen: &[Happened]) {
        let y = SITE_Y[site];
        let current = match seen.last() {
            Some(
                Happened::Passed(s)
                | Happened::Failed(s)
                | Happened::Returned { site: s, .. }
                | Happened::Panicked { site: s, .. },
            ) => *s == site,
            _ => false,
        };
        if current {
            svg.rect((12.0, y - 14.0, 376.0, 20.0), 4.0, "lf-soft");
        }
        svg.text((20.0, y), "lf-mono lf-small", SITES[site].1);
        let on = self.unwrap[site];
        let label = format!(
            "{} in {}: written {}, press to change",
            SITES[site].1,
            SITES[site].0,
            self.written(site)
        );
        svg.hit(&format!("site:{site}"), &label, |s| {
            s.rect(
                (214.0, y - 13.0, 74.0, 18.0),
                5.0,
                match (on, current) {
                    (true, true) => "lf-bit lf-on lf-flash",
                    (true, false) => "lf-bit lf-on",
                    (false, true) => "lf-bit lf-flash",
                    (false, false) => "lf-bit",
                },
            );
            s.text(
                (251.0, y),
                if on {
                    "lf-mid lf-mono lf-small lf-on-ink"
                } else {
                    "lf-mid lf-mono lf-small lf-bold"
                },
                self.written(site),
            );
        });
        if let Some((word, class)) = Self::mark(seen, site) {
            svg.text((384.0, y), &format!("lf-end lf-small {class}"), word);
        }
    }
}

impl Figure for Chain {
    fn size(&self) -> (u32, u32) {
        (400, 340)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let seen = self.seen();
        let boxes = [
            ("fn main() -> Result<(), Box<dyn Error>>", 4.0, 46.0),
            (
                "fn start(path: &str) -> Result<u16, Box<dyn Error>>",
                70.0,
                46.0,
            ),
            (
                "fn read_port(path: &str) -> Result<u16, ConfigError>",
                136.0,
                84.0,
            ),
        ];
        for (signature, y, height) in boxes {
            svg.rect((8.0, y, 384.0, height), 6.0, "lf-box");
            svg.text((16.0, y + 16.0), "lf-mono lf-small lf-bold", signature);
        }
        for site in 0..4 {
            self.draw_site(&mut svg, site, &seen);
        }
        svg.text(
            (20.0, 212.0),
            "lf-small lf-muted",
            &format!("on disk: {}", self.fault.disk()),
        );
        // What has crossed each boundary between two functions.
        let crossings = [
            (
                130.0,
                "start",
                seen.iter().find_map(|h| match h {
                    Happened::Passed(1) => Some(Ok(())),
                    Happened::Returned { site: 0 | 1, .. } => Some(Err(Wrap::Config)),
                    _ => None,
                }),
            ),
            (
                64.0,
                "main",
                seen.iter().find_map(|h| match h {
                    Happened::Passed(2) => Some(Ok(())),
                    Happened::Returned { site: 2, .. } => Some(Err(Wrap::Boxed)),
                    _ => None,
                }),
            ),
        ];
        for (y, to, crossed) in crossings {
            let Some(crossed) = crossed else { continue };
            let (line, class, text) = match crossed {
                Ok(()) => (
                    "lf-good-line",
                    "lf-good",
                    format!("Ok(8080) returned to {to}"),
                ),
                Err(wrap) => (
                    "lf-bad-line",
                    "lf-bad",
                    format!("Err({}) returned to {to}", self.type_of(wrap)),
                ),
            };
            svg.arrow((22.0, y + 4.0), (22.0, y - 12.0), line);
            svg.text((34.0, y), &format!("lf-small {class}"), &text);
        }
        // What is in hand, what the last step did, and the terminal.
        svg.rect((8.0, 226.0, 384.0, 110.0), 6.0, "lf-soft");
        svg.text((16.0, 244.0), "lf-small lf-muted", "value now:");
        svg.text((84.0, 244.0), "lf-mono lf-small lf-bold", &self.value_now());
        if let Some(status) = self.status() {
            svg.text(
                (384.0, 244.0),
                if status == 0 {
                    "lf-end lf-bold lf-good"
                } else {
                    "lf-end lf-bold lf-bad"
                },
                &format!("exit status {status}"),
            );
        }
        let told = seen.last().map_or_else(
            || "Nothing has run. Press Step, or press a ? to write .unwrap() there.".to_owned(),
            |h| self.told(*h),
        );
        for (i, line) in wrap(&told, 60).iter().enumerate() {
            svg.text((16.0, 262.0 + 15.0 * i as f64), "lf-small", line);
        }
        if let Some(terminal) = self.terminal() {
            let class = if self.status() == Some(0) {
                "lf-mono lf-small"
            } else {
                "lf-mono lf-small lf-bad"
            };
            for (i, line) in wrap(&terminal, 54).iter().enumerate() {
                svg.text((16.0, 298.0 + 14.0 * i as f64), class, line);
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let fault = Fault::ALL
            .iter()
            .position(|f| *f == self.fault)
            .unwrap_or(0);
        vec![
            pick(
                "fault",
                "port.txt",
                &["8080", "Missing", "http", "70000"],
                fault,
            ),
            button("step", "Step", !self.done()),
            button("again", "Start again", self.at > 0),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(fault) = action.picked("fault") {
            self.fault = Fault::ALL[fault.min(Fault::ALL.len() - 1)];
            self.at = 0;
        }
        if let Some(site) = action.hit("site:").and_then(|s| s.parse::<usize>().ok())
            && site < 4
        {
            self.unwrap[site] = !self.unwrap[site];
            self.at = 0;
        }
        match action.pressed() {
            Some("step") if !self.done() => self.at += 1,
            Some("again") => self.at = 0,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let unwraps: Vec<&str> = (0..4)
            .filter(|site| self.unwrap[*site])
            .map(|site| SITES[site].1)
            .collect();
        let setting = if unwraps.is_empty() {
            format!("On disk {}, and every call ends in ?", self.fault.disk())
        } else {
            format!(
                "On disk {}, and .unwrap() follows {}",
                self.fault.disk(),
                unwraps.join(" and ")
            )
        };
        let Some(last) = self.seen().last().copied() else {
            return format!("{setting}: nothing has run yet.");
        };
        let mut out = format!(
            "{setting}: step {} of {}. {} From::from has run {}.",
            self.at,
            self.script().len(),
            self.told(last),
            counted(self.froms(), "time", "times")
        );
        if let Some(terminal) = self.terminal() {
            out.push_str(&format!(" The terminal shows: {terminal}"));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "status" => self.status().is_some_and(|s| want.parse() == Ok(s)),
            "froms" => want.parse() == Ok(self.froms()),
            "fault" => want == self.fault.key(),
            // What the error is at the end: `io` or `parse` when nothing
            // has wrapped it, else `config` or `boxed`.
            "carried" => self.wrap_now().is_some_and(|wrap| {
                want == match wrap {
                    Wrap::Raw if self.fault == Fault::NoFile => "io",
                    Wrap::Raw => "parse",
                    Wrap::Config => "config",
                    Wrap::Boxed => "boxed",
                }
            }),
            _ => false,
        })
    }
}

// A stack unwinding after a panic.

/// What a local value is, for what its drop does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A `BufWriter<File>` with bytes still in its buffer.
    Writer { file: &'static str, bytes: u32 },
    /// A `Vec<f32>` of 1 024 values: 4 096 bytes of heap.
    Heap,
    /// The `MutexGuard` of `STATS`.
    Guard,
}

/// A value a frame owns.
#[derive(Clone, Copy, Debug)]
struct Local {
    frame: usize,
    name: &'static str,
    ty: &'static str,
    kind: Kind,
}

/// The functions on the stack, outermost first.
const FRAMES: [&str; 3] = ["run", "epoch", "step"];

/// Every local, frame by frame, in the order it is declared.
const LOCALS: [Local; 5] = [
    Local {
        frame: 0,
        name: "out",
        ty: "BufWriter",
        kind: Kind::Writer {
            file: "run.log",
            bytes: 16,
        },
    },
    Local {
        frame: 1,
        name: "batch",
        ty: "Vec<f32>",
        kind: Kind::Heap,
    },
    Local {
        frame: 1,
        name: "stats",
        ty: "MutexGuard",
        kind: Kind::Guard,
    },
    Local {
        frame: 2,
        name: "grads",
        ty: "Vec<f32>",
        kind: Kind::Heap,
    },
    Local {
        frame: 2,
        name: "ckpt",
        ty: "BufWriter",
        kind: Kind::Writer {
            file: "ckpt.tmp",
            bytes: 18,
        },
    },
];

/// The guard's place in [`LOCALS`].
const GUARD: usize = 2;

/// The line that panics in each frame, and the message it gives.
const PANICS: [(&str, &str); 3] = [
    ("panic!(\"run gave up\")", "run gave up"),
    (
        "batch[1024]",
        "index out of bounds: the len is 1024 but the index is 1024",
    ),
    (
        "grads[1024]",
        "index out of bounds: the len is 1024 but the index is 1024",
    ),
];

/// One press of Step while the stack unwinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    /// The panic hook printed the message.
    Panic,
    /// A local (its place in [`LOCALS`]) was dropped by the unwinding.
    Drop(usize),
    /// `catch_unwind` in this frame returned `Err`; the rest runs on.
    Caught(usize),
    /// The spawned thread ended; `join` returned `Err` in `main`.
    ThreadEnds,
    /// The main thread ended: status 101.
    Exit,
    /// `abort()`: status 134.
    Abort,
}

/// What has become of a local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    /// Its frame returned before the panic, and dropped it then.
    Returned,
    /// Still owned by a frame on the stack.
    Alive,
    /// Dropped by the unwinding, as the nth drop.
    Unwound(usize),
    /// The process was aborted with it still alive.
    Leaked,
    /// Dropped by an ordinary return, after the panic was caught.
    Later,
}

/// A panic in one of three frames, stepped through to the process's end.
#[derive(Clone, Debug)]
pub struct Unwind {
    /// The frame that panics.
    from: usize,
    /// The frame that wraps its call of the next one in `catch_unwind`.
    catch: Option<usize>,
    /// `panic = "abort"`.
    abort: bool,
    /// The stack is a spawned thread's, joined by `main`.
    spawned: bool,
    /// How many steps have been taken.
    at: usize,
}

impl Unwind {
    /// `from` is the frame that panics (`run`, `epoch` or `step`), `catch`
    /// the frame that catches (`run` or `epoch`); `abort` and `spawned`
    /// are flags.
    pub fn new(spec: &FigureSpec) -> Self {
        let frame = |name: &str| FRAMES.iter().position(|f| *f == name);
        Self {
            from: frame(spec.text("from", "step")).unwrap_or(2),
            catch: frame(spec.text("catch", "none")).filter(|c| *c < 2),
            abort: spec.flag("abort"),
            spawned: spec.flag("spawned"),
            at: 0,
        }
    }

    /// The frame whose `catch_unwind` stops this panic, if one does: it
    /// must be above the frame that panics, and the build must unwind.
    fn caught(&self) -> Option<usize> {
        self.catch.filter(|c| *c < self.from && !self.abort)
    }

    /// The whole run, one entry for each press of Step.
    fn script(&self) -> Vec<Event> {
        let mut all = vec![Event::Panic];
        if self.abort {
            all.push(Event::Abort);
            return all;
        }
        let caught = self.caught();
        let stop = caught.map_or(0, |c| c + 1);
        for frame in (stop..=self.from).rev() {
            for (i, local) in LOCALS.iter().enumerate().rev() {
                if local.frame == frame {
                    all.push(Event::Drop(i));
                }
            }
        }
        all.push(match caught {
            Some(frame) => Event::Caught(frame),
            None if self.spawned => Event::ThreadEnds,
            None => Event::Exit,
        });
        all
    }

    fn seen(&self) -> Vec<Event> {
        let mut all = self.script();
        all.truncate(self.at);
        all
    }

    fn done(&self) -> bool {
        self.at >= self.script().len()
    }

    /// The exit status, once the run is over.
    fn status(&self) -> Option<u8> {
        if !self.done() {
            return None;
        }
        match self.script().last() {
            Some(Event::Abort) => Some(134),
            Some(Event::Exit) => Some(101),
            Some(_) => Some(0),
            None => None,
        }
    }

    /// How many values the unwinding has dropped so far.
    fn drops(&self) -> usize {
        self.seen()
            .iter()
            .filter(|e| matches!(e, Event::Drop(_)))
            .count()
    }

    fn fate(&self, local: usize) -> Fate {
        if LOCALS[local].frame > self.from {
            return Fate::Returned;
        }
        let seen = self.seen();
        let mut nth = 0;
        for event in &seen {
            if let Event::Drop(i) = event {
                nth += 1;
                if *i == local {
                    return Fate::Unwound(nth);
                }
            }
        }
        match seen.last() {
            Some(Event::Abort) => Fate::Leaked,
            Some(Event::Caught(_)) => Fate::Later,
            _ => Fate::Alive,
        }
    }

    fn lock_free(&self) -> bool {
        !matches!(self.fate(GUARD), Fate::Alive | Fate::Leaked)
    }

    fn poisoned(&self) -> bool {
        matches!(self.fate(GUARD), Fate::Unwound(_))
    }

    /// The bytes that were in a buffer when the process was aborted.
    fn lost(&self) -> u32 {
        LOCALS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.fate(*i) == Fate::Leaked)
            .map(|(_, local)| match local.kind {
                Kind::Writer { bytes, .. } => bytes,
                _ => 0,
            })
            .sum()
    }

    fn thread(&self) -> &'static str {
        if self.spawned { "worker" } else { "main" }
    }

    /// What a step did, in a sentence.
    fn told(&self, event: Event) -> String {
        match event {
            Event::Panic if self.abort => {
                "The panic hook prints the message. With panic = \"abort\" nothing is unwound."
                    .to_owned()
            }
            Event::Panic => format!(
                "The panic hook prints the message. Unwinding starts in {}: its values go, the last declared first.",
                FRAMES[self.from]
            ),
            Event::Drop(i) => {
                let local = LOCALS[i];
                let frame = FRAMES[local.frame];
                match local.kind {
                    Kind::Writer { file, bytes } => format!(
                        "{} is dropped in {frame}: its {bytes} buffered bytes are written to {file} and the file is closed.",
                        local.name
                    ),
                    Kind::Heap => format!(
                        "{} is dropped in {frame}: its {} bytes of heap are freed.",
                        local.name,
                        grouped(4096)
                    ),
                    Kind::Guard => format!(
                        "{}, the guard, is dropped in {frame}: STATS is unlocked, and poisoned because a panic is passing.",
                        local.name
                    ),
                }
            }
            Event::Caught(frame) => format!(
                "catch_unwind in {} returns Err(payload) and the unwinding stops. The rest runs on and returns as usual: status 0.",
                FRAMES[frame]
            ),
            Event::ThreadEnds => {
                "The stack is empty, so thread 'worker' ends. In main, join() returns Err(payload); main goes on to status 0."
                    .to_owned()
            }
            Event::Exit => {
                "The stack is empty, so the main thread ends: the process exits with status 101."
                    .to_owned()
            }
            Event::Abort => format!(
                "abort() raises SIGABRT and the process dies at once: status 128 + 6 = 134. No drop ran, and {} buffered bytes are lost.",
                self.lost()
            ),
        }
    }

    /// The state of the mutex: the words and the card's class.
    fn lock_told(&self) -> (&'static str, &'static str) {
        match self.fate(GUARD) {
            Fate::Alive => ("locked by epoch", "lf-box"),
            Fate::Leaked => ("never unlocked", "lf-fill-bad"),
            Fate::Unwound(_) => ("unlocked, poisoned", "lf-fill-warn"),
            Fate::Returned | Fate::Later => ("unlocked", "lf-fill-good"),
        }
    }

    fn draw_frame(&self, svg: &mut Svg, frame: usize, top: f64) {
        const ROW: f64 = 17.0;
        let locals: Vec<usize> = (0..LOCALS.len())
            .filter(|i| LOCALS[*i].frame == frame)
            .collect();
        let rows = locals.len() + 2;
        let height = ROW * rows as f64 + 8.0;
        let gone = frame > self.from;
        let label = format!("Make {} the function that panics", FRAMES[frame]);
        svg.hit(&format!("frame:{frame}"), &label, |s| {
            s.rect(
                (8.0, top, 240.0, height),
                6.0,
                match (gone, frame == self.from) {
                    (true, _) => "lf-soft",
                    (false, true) => "lf-box lf-chosen",
                    (false, false) => "lf-box",
                },
            );
            let mut y = top + 16.0;
            s.text(
                (16.0, y),
                "lf-mono lf-small lf-bold",
                &format!("fn {}()", FRAMES[frame]),
            );
            if gone {
                s.text(
                    (242.0, y),
                    "lf-end lf-small lf-muted",
                    "returned before the panic",
                );
            }
            for local in locals {
                y += ROW;
                let fate = self.fate(local);
                let flash = matches!(self.seen().last(), Some(Event::Drop(i)) if *i == local);
                let (state, class) = match fate {
                    Fate::Returned | Fate::Later => ("dropped on return".to_owned(), "lf-soft"),
                    Fate::Alive => ("alive".to_owned(), "lf-c2"),
                    Fate::Unwound(n) => (format!("dropped {}", ordinal(n)), "lf-fill-good"),
                    Fate::Leaked => ("never dropped".to_owned(), "lf-fill-bad"),
                };
                let class = if flash {
                    format!("{class} lf-flash")
                } else {
                    class.to_owned()
                };
                // In a group of its own, so that hovering the frame
                // outlines the frame and not every row in it.
                s.at((0.0, 0.0), |row| {
                    row.rect((13.0, y - 12.0, 230.0, 15.0), 3.0, &class);
                });
                s.text(
                    (18.0, y),
                    "lf-mono lf-small",
                    &format!("{}: {}", LOCALS[local].name, LOCALS[local].ty),
                );
                s.text((239.0, y), "lf-end lf-small", &state);
            }
            y += ROW;
            // The frame's last line: the call below it, or the panic.
            if frame == self.from {
                s.text((16.0, y), "lf-mono lf-small lf-bad", PANICS[frame].0);
                s.text((242.0, y), "lf-end lf-small lf-bad lf-bold", "panics here");
            } else if frame < 2 {
                let callee = if frame == 0 {
                    "epoch()"
                } else {
                    "step(&batch)"
                };
                if self.catch == Some(frame) {
                    s.text(
                        (16.0, y),
                        "lf-mono lf-small lf-accent",
                        &format!("catch_unwind(|| {callee})"),
                    );
                    if matches!(self.seen().last(), Some(Event::Caught(f)) if *f == frame) {
                        s.text((242.0, y), "lf-end lf-small lf-accent lf-bold", "Err");
                    }
                } else if !gone {
                    s.text((16.0, y), "lf-mono lf-small lf-muted", callee);
                }
            }
        });
    }

    fn draw_world(&self, svg: &mut Svg) {
        let file = |local: usize| -> (String, &'static str) {
            let Kind::Writer { bytes, .. } = LOCALS[local].kind else {
                return (String::new(), "lf-box");
            };
            match self.fate(local) {
                Fate::Alive => (format!("{bytes} bytes buffered"), "lf-box"),
                Fate::Leaked => (format!("{bytes} bytes lost"), "lf-fill-bad"),
                _ => (format!("{bytes} bytes written"), "lf-fill-good"),
            }
        };
        let (lock, lock_class) = self.lock_told();
        let (log, log_class) = file(0);
        let (ckpt, ckpt_class) = file(4);
        let (process, process_class) = match self.status() {
            None => ("running".to_owned(), "lf-box"),
            Some(0) => ("exit status 0".to_owned(), "lf-fill-good"),
            Some(134) => ("SIGABRT: status 134".to_owned(), "lf-fill-bad"),
            Some(status) => (format!("exit status {status}"), "lf-fill-warn"),
        };
        let cards = [
            ("STATS, a Mutex", lock.to_owned(), lock_class),
            ("run.log", log, log_class),
            ("ckpt.tmp", ckpt, ckpt_class),
            ("the process", process, process_class),
        ];
        for (i, (title, value, class)) in cards.iter().enumerate() {
            let y = 20.0 + 56.0 * i as f64;
            svg.rect((256.0, y, 136.0, 50.0), 6.0, class);
            svg.text((264.0, y + 19.0), "lf-small lf-muted", title);
            svg.text((264.0, y + 38.0), "lf-small lf-bold", value);
        }
    }
}

impl Figure for Unwind {
    fn size(&self) -> (u32, u32) {
        (400, 306)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        svg.text(
            (8.0, 13.0),
            "lf-small lf-muted",
            &if self.spawned {
                "stack of thread 'worker', spawned by main".to_owned()
            } else {
                "stack of the main thread".to_owned()
            },
        );
        svg.text(
            (392.0, 13.0),
            "lf-end lf-small lf-muted",
            "outside the stack",
        );
        let mut top = 20.0;
        for frame in 0..FRAMES.len() {
            self.draw_frame(&mut svg, frame, top);
            let rows = LOCALS.iter().filter(|l| l.frame == frame).count() + 2;
            top += 17.0 * rows as f64 + 8.0 + 5.0;
        }
        self.draw_world(&mut svg);
        let seen = self.seen();
        if seen.is_empty() {
            svg.text((8.0, 258.0), "lf-small lf-muted", "stderr: nothing yet");
        } else {
            svg.text((8.0, 258.0), "lf-mono lf-small lf-bad", PANICS[self.from].1);
        }
        let told = seen.last().map_or_else(
            || {
                format!(
                    "{} is about to run {}. Press Step.",
                    FRAMES[self.from], PANICS[self.from].0
                )
            },
            |event| self.told(*event),
        );
        for (i, line) in wrap(&told, 62).iter().enumerate() {
            svg.text((8.0, 277.0 + 15.0 * i as f64), "lf-small", line);
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick(
                "catch",
                "catch_unwind",
                &["None", "In run", "In epoch"],
                self.catch.map_or(0, |c| c + 1),
            ),
            pick(
                "strategy",
                "panic =",
                &["unwind", "abort"],
                usize::from(self.abort),
            ),
            pick(
                "thread",
                "Thread",
                &["Main", "Spawned"],
                usize::from(self.spawned),
            ),
            button(
                "step",
                if self.done() { "Start again" } else { "Step" },
                true,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(catch) = action.picked("catch") {
            self.catch = catch.min(2).checked_sub(1);
            self.at = 0;
        }
        if let Some(strategy) = action.picked("strategy") {
            self.abort = strategy >= 1;
            self.at = 0;
        }
        if let Some(thread) = action.picked("thread") {
            self.spawned = thread >= 1;
            self.at = 0;
        }
        if let Some(frame) = action.hit("frame:").and_then(|f| f.parse::<usize>().ok())
            && frame < FRAMES.len()
        {
            self.from = frame;
            self.at = 0;
        }
        if action.pressed() == Some("step") {
            self.at = if self.done() { 0 } else { self.at + 1 };
        }
    }

    fn readout(&self) -> String {
        let mut setting = format!(
            "{} panics on the {} thread with panic = \"{}\"",
            FRAMES[self.from],
            if self.spawned { "spawned" } else { "main" },
            if self.abort { "abort" } else { "unwind" }
        );
        if let Some(frame) = self.catch {
            setting.push_str(&format!(" and catch_unwind in {}", FRAMES[frame]));
        }
        let Some(last) = self.seen().last().copied() else {
            return format!("{setting}: nothing has happened yet.");
        };
        let mut out = format!(
            "{setting}: step {} of {}. {} So far the unwinding has dropped {}, and STATS is {}.",
            self.at,
            self.script().len(),
            self.told(last),
            counted(self.drops(), "value", "values"),
            self.lock_told().0
        );
        if let Some(status) = self.status() {
            out.push_str(&format!(" The exit status is {status}."));
        }
        out
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "done" => (want == "1") == self.done(),
            "status" => self.status().is_some_and(|s| want.parse() == Ok(s)),
            "lock" => (want == "free") == self.lock_free(),
            "poisoned" => (want == "1") == self.poisoned(),
            "drops" => want.parse() == Ok(self.drops()),
            "lost" => want.parse() == Ok(self.lost()),
            "caught" => (want == "1") == (self.done() && self.caught().is_some()),
            "from" => want == FRAMES[self.from],
            "thread" => want == self.thread(),
            "strategy" => (want == "abort") == self.abort,
            _ => false,
        })
    }
}

// One integer operation under every overflow rule.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
}

impl Op {
    const ALL: [Self; 3] = [Self::Add, Self::Sub, Self::Mul];

    /// Its name in a method (`checked_add`) and in a goal.
    fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "sub",
            Self::Mul => "mul",
        }
    }

    /// As it is written in Rust.
    fn code(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "-",
            Self::Mul => "*",
        }
    }

    /// As it is written in arithmetic.
    fn sign(self) -> &'static str {
        match self {
            Self::Add => "+",
            Self::Sub => "−",
            Self::Mul => "×",
        }
    }

    /// The verb of the panic message.
    fn verb(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Sub => "subtract",
            Self::Mul => "multiply",
        }
    }
}

/// `a op b` on 8-bit integers: the exact result, and what each of Rust's
/// ways of writing the operation gives.
#[derive(Clone, Debug)]
pub struct Overflow {
    /// Read the bits as `i8`, not `u8`.
    signed: bool,
    op: Op,
    /// The operands, as their eight bits.
    a: u8,
    b: u8,
}

impl Overflow {
    /// `type` is `u8` or `i8`, `op` is `add`, `sub` or `mul`, and `a` and
    /// `b` are the operands as they are read.
    pub fn new(spec: &FigureSpec) -> Self {
        let low = |name: &str, default: i64| spec.whole(name, default).to_le_bytes()[0];
        Self {
            signed: spec.text("type", "u8") == "i8",
            op: Op::ALL
                .into_iter()
                .find(|op| op.name() == spec.text("op", "add"))
                .unwrap_or(Op::Add),
            a: low("a", 250),
            b: low("b", 10),
        }
    }

    /// Eight bits as the type reads them.
    fn read(&self, bits: u8) -> i32 {
        if self.signed {
            i32::from(i8::from_le_bytes([bits]))
        } else {
            i32::from(bits)
        }
    }

    /// The smallest and the largest value of the type.
    fn range(&self) -> (i32, i32) {
        if self.signed {
            (i32::from(i8::MIN), i32::from(i8::MAX))
        } else {
            (0, i32::from(u8::MAX))
        }
    }

    /// The result in exact arithmetic.
    fn exact(&self) -> i32 {
        let (a, b) = (self.read(self.a), self.read(self.b));
        match self.op {
            Op::Add => a + b,
            Op::Sub => a - b,
            Op::Mul => a * b,
        }
    }

    fn overflows(&self) -> bool {
        let (min, max) = self.range();
        !(min..=max).contains(&self.exact())
    }

    /// The low eight bits of the exact result, read as the type.
    fn wrapped(&self) -> i32 {
        self.read(self.exact().to_le_bytes()[0])
    }

    fn saturated(&self) -> i32 {
        let (min, max) = self.range();
        self.exact().clamp(min, max)
    }

    fn ty(&self) -> &'static str {
        if self.signed { "i8" } else { "u8" }
    }

    /// What each way of writing the operation gives: the code, a note,
    /// the result, and whether the result is a panic.
    fn rows(&self) -> [(String, &'static str, String, bool); 6] {
        let (name, code) = (self.op.name(), self.op.code());
        let over = self.overflows();
        let wrapped = self.wrapped().to_string();
        [
            (
                format!("a {code} b"),
                "in debug",
                if over {
                    format!("panic: attempt to {} with overflow", self.op.verb())
                } else {
                    wrapped.clone()
                },
                over,
            ),
            (format!("a {code} b"), "in release", wrapped.clone(), false),
            (
                format!("a.checked_{name}(b)"),
                "",
                if over {
                    "None".to_owned()
                } else {
                    format!("Some({wrapped})")
                },
                false,
            ),
            (format!("a.wrapping_{name}(b)"), "", wrapped.clone(), false),
            (
                format!("a.saturating_{name}(b)"),
                "",
                self.saturated().to_string(),
                false,
            ),
            (
                format!("a.overflowing_{name}(b)"),
                "",
                format!("({wrapped}, {over})"),
                false,
            ),
        ]
    }

    /// The sum as it is written in arithmetic: "250 + 10 = 260".
    fn sum(&self) -> String {
        let (a, b) = (self.read(self.a), self.read(self.b));
        let b = if b < 0 {
            format!("({})", minus(i64::from(b)))
        } else {
            b.to_string()
        };
        format!(
            "{} {} {b} = {}",
            minus(i64::from(a)),
            self.op.sign(),
            minus(i64::from(self.exact()))
        )
    }
}

impl Figure for Overflow {
    fn size(&self) -> (u32, u32) {
        (400, 290)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (min, max) = self.range();
        let over = self.overflows();
        svg.text((200.0, 20.0), "lf-mid lf-big lf-mono", &self.sum());
        svg.text(
            (200.0, 38.0),
            if over {
                "lf-mid lf-small lf-bad"
            } else {
                "lf-mid lf-small lf-muted"
            },
            &format!(
                "exactly; {} {} holds {} to {max}, so it {}",
                if self.signed { "an" } else { "a" },
                self.ty(),
                minus(i64::from(min)),
                if over { "does not fit" } else { "fits" }
            ),
        );
        // The exact result in sixteen bits: the low eight are kept.
        let bits = self.exact().to_le_bytes();
        let pattern = u16::from_le_bytes([bits[0], bits[1]]);
        for i in (0..16_u32).rev() {
            let kept = i < 8;
            let x = 21.0 + f64::from(15 - i) * 22.0 + if kept { 6.0 } else { 0.0 };
            let on = pattern >> i & 1 == 1;
            svg.rect(
                (x + 1.0, 48.0, 20.0, 24.0),
                4.0,
                match (kept, on) {
                    (true, true) => "lf-bit lf-on",
                    (true, false) => "lf-bit",
                    (false, _) => "lf-box",
                },
            );
            svg.text(
                (x + 11.0, 65.0),
                match (kept, on) {
                    (true, true) => "lf-mid lf-mono lf-bold lf-on-ink",
                    (true, false) => "lf-mid lf-mono lf-bold",
                    (false, _) => "lf-mid lf-mono lf-muted",
                },
                if on { "1" } else { "0" },
            );
        }
        svg.text(
            (109.0, 88.0),
            if over {
                "lf-mid lf-small lf-bad"
            } else {
                "lf-mid lf-small lf-muted"
            },
            if over {
                "the higher bits: lost"
            } else {
                "the higher bits: nothing lost"
            },
        );
        svg.text(
            (291.0, 88.0),
            "lf-mid lf-small",
            &format!("the 8 bits kept: {}", minus(i64::from(self.wrapped()))),
        );
        for (i, (code, note, result, panics)) in self.rows().iter().enumerate() {
            let y = 118.0 + 28.0 * i as f64;
            svg.line((8.0, y - 18.0), (392.0, y - 18.0), "lf-rule");
            svg.text((12.0, y), "lf-mono lf-small", code);
            if !note.is_empty() {
                svg.text((56.0, y), "lf-small lf-muted", note);
            }
            svg.text(
                (388.0, y),
                if *panics {
                    "lf-end lf-small lf-bold lf-bad"
                } else {
                    "lf-end lf-mono lf-bold"
                },
                &result.replace('-', "−"),
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let (min, max) = self.range();
        let stops = (f64::from(min), f64::from(max), 1.0);
        let (a, b) = (self.read(self.a), self.read(self.b));
        vec![
            slider("a", "a", stops, f64::from(a), minus(i64::from(a))),
            slider("b", "b", stops, f64::from(b), minus(i64::from(b))),
            pick(
                "op",
                "Operation",
                &["+", "−", "×"],
                Op::ALL.iter().position(|op| *op == self.op).unwrap_or(0),
            ),
            pick("type", "Type", &["u8", "i8"], usize::from(self.signed)),
        ]
    }

    fn act(&mut self, action: &Action) {
        let (min, max) = self.range();
        // A slider's value as the type's eight bits.
        #[allow(clippy::cast_possible_truncation)]
        let bits = |value: f64| {
            let value = if value.is_nan() { 0.0 } else { value.round() };
            (value.clamp(f64::from(min), f64::from(max)) as i32).to_le_bytes()[0]
        };
        if let Some(a) = action.set("a") {
            self.a = bits(a);
        }
        if let Some(b) = action.set("b") {
            self.b = bits(b);
        }
        if let Some(op) = action.picked("op") {
            self.op = Op::ALL[op.min(Op::ALL.len() - 1)];
        }
        if let Some(ty) = action.picked("type") {
            // The bits stay; only their reading changes.
            self.signed = ty >= 1;
        }
    }

    fn readout(&self) -> String {
        let (min, max) = self.range();
        let name = self.op.name();
        let wrapped = minus(i64::from(self.wrapped()));
        if self.overflows() {
            format!(
                "As {}, {} exactly, which does not fit in {} to {max}: a debug build panics, a release build and wrapping_{name} give {wrapped}, checked_{name} gives None, saturating_{name} gives {} and overflowing_{name} gives ({wrapped}, true).",
                self.ty(),
                self.sum(),
                minus(i64::from(min)),
                minus(i64::from(self.saturated()))
            )
        } else {
            format!(
                "As {}, {}, which fits in {} to {max}: every way of writing it gives {wrapped}, as Some({wrapped}) from checked_{name} and ({wrapped}, false) from overflowing_{name}.",
                self.ty(),
                self.sum(),
                minus(i64::from(min))
            )
        }
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "type" => want == self.ty(),
            "op" => want == self.op.name(),
            "a" => want.parse() == Ok(self.read(self.a)),
            "b" => want.parse() == Ok(self.read(self.b)),
            "exact" => want.parse() == Ok(self.exact()),
            "wrapped" => want.parse() == Ok(self.wrapped()),
            "saturated" => want.parse() == Ok(self.saturated()),
            "overflow" => (want == "1") == self.overflows(),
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

    fn choose(id: &str, option: usize) -> Action {
        Action::Pick(id.to_owned(), option)
    }

    /// Presses Step until the figure says it is done.
    fn finish(figure: &mut dyn Figure) {
        let mut presses = 0;
        while !figure.reached("done=1") {
            figure.act(&press("step"));
            presses += 1;
            assert!(presses <= 20, "it never ends");
        }
    }

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("rust.errors.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.errors.{key}");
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

    #[test]
    fn the_lesson_has_its_shape() {
        let lesson = errors();
        assert_eq!(lesson.id, "rust.errors");
        assert!((18..=24).contains(&lesson.steps.len()));
        let questions = lesson.questions().count();
        assert!((8..=10).contains(&questions), "{questions} questions");
        let goals = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Goal { .. }))
            .count();
        let numbers = lesson
            .questions()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(goals >= 2 && numbers >= 3);
        // Never three texts in a row, and a figure is followed by a question.
        for window in lesson.steps.windows(3) {
            assert!(!window.iter().all(|s| matches!(s, Step::Text { .. })));
        }
        for pair in lesson.steps.windows(2) {
            if matches!(pair[0], Step::Figure { .. }) {
                assert!(matches!(pair[1], Step::Question(_)));
            }
        }
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        for step in &lesson.steps {
            let text = match step {
                Step::Text { body } | Step::Do { body } => body.clone(),
                Step::Figure { caption, .. } => caption.clone(),
                Step::Question(q) => format!("{} {} {}", q.prompt, q.explain, q.hint),
            };
            assert!(!text.contains('—'), "an em dash in: {text}");
        }
    }

    /// The numbers the lesson asks for, worked out by the machine.
    #[test]
    fn the_numbers_are_right() {
        let lesson = errors();
        let total: u32 = ["8", "x", "300"]
            .iter()
            .map(|s| s.parse::<u8>().map(u32::from).unwrap_or(1))
            .sum();
        assert_eq!(asked(&lesson, "combine"), f64::from(total));
        // A shell shows 128 + n for a death by signal n; SIGABRT is 6.
        assert_eq!(asked(&lesson, "status"), f64::from(128 + 6));
        assert_eq!(
            asked(&lesson, "wrap250"),
            f64::from(250_u8.wrapping_add(10))
        );
        // The facts its explanations state.
        assert_eq!(250_u8.checked_add(10), None);
        assert_eq!(250_u8.saturating_add(10), 255);
        assert_eq!(250_u8.overflowing_add(10), (4, true));
        assert_eq!(i8::MIN.wrapping_sub(1), i8::MAX);
        assert_eq!(i8::MIN.saturating_sub(1), -128);
        assert_eq!(i8::MIN.overflowing_sub(1), (127, true));
        assert_eq!(70_000 % 65_536, 4464);
        assert_eq!(300 % 256, 44);
        assert!("70000".parse::<u16>().is_err());
        assert_eq!(0_usize.wrapping_sub(1), 18_446_744_073_709_551_615);
        assert_eq!(128 + 9, 137);
        // The sizes of the first step, on a 64-bit machine.
        assert_eq!(size_of::<Option<Box<u32>>>(), size_of::<usize>());
        assert_eq!(size_of::<Result<u16, std::num::ParseIntError>>(), 4);
        assert_eq!(
            size_of::<Box<dyn std::error::Error>>(),
            2 * size_of::<usize>()
        );
    }

    /// The `?` written out as the lesson writes it.
    #[test]
    fn a_question_mark_is_a_match() {
        #[derive(Debug, PartialEq)]
        struct Wrapped(String);
        impl From<std::num::ParseIntError> for Wrapped {
            fn from(e: std::num::ParseIntError) -> Self {
                Self(e.to_string())
            }
        }
        fn short(text: &str) -> Result<u16, Wrapped> {
            let port = text.trim().parse::<u16>()?;
            Ok(port)
        }
        fn long(text: &str) -> Result<u16, Wrapped> {
            let port = match text.trim().parse::<u16>() {
                Ok(value) => value,
                Err(e) => return Err(From::from(e)),
            };
            Ok(port)
        }
        for text in ["8080\n", "http", "70000", ""] {
            assert_eq!(short(text), long(text));
        }
        assert_eq!(short("8080\n"), Ok(8080));
    }

    /// Each failure against what the real program printed (rustc 1.99).
    #[test]
    fn the_chain_ends_as_the_program_does() {
        let run = |fault: &str, unwrap: i64| {
            let mut chain = Chain::new(&fig("err-chain").set("fault", fault).set("unwrap", unwrap));
            finish(&mut chain);
            (
                chain.status(),
                chain.terminal().unwrap_or_default(),
                chain.froms(),
            )
        };
        assert_eq!(
            run("none", -1),
            (Some(0), "listening on port 8080".to_owned(), 0)
        );
        assert_eq!(
            run("nofile", -1),
            (
                Some(1),
                "Error: Io(Os { code: 2, kind: NotFound, message: \"No such file or directory\" })"
                    .to_owned(),
                3
            )
        );
        assert_eq!(
            run("text", -1),
            (
                Some(1),
                "Error: Parse(ParseIntError { kind: InvalidDigit })".to_owned(),
                3
            )
        );
        assert_eq!(
            run("big", -1),
            (
                Some(1),
                "Error: Parse(ParseIntError { kind: PosOverflow })".to_owned(),
                3
            )
        );
        assert_eq!(
            run("nofile", 0),
            (
                Some(101),
                "called `Result::unwrap()` on an `Err` value: Os { code: 2, kind: NotFound, message: \"No such file or directory\" }"
                    .to_owned(),
                0
            )
        );
        assert_eq!(
            run("big", 1),
            (
                Some(101),
                "called `Result::unwrap()` on an `Err` value: ParseIntError { kind: PosOverflow }"
                    .to_owned(),
                0
            )
        );
        assert_eq!(
            run("text", 2),
            (
                Some(101),
                "called `Result::unwrap()` on an `Err` value: Parse(ParseIntError { kind: InvalidDigit })"
                    .to_owned(),
                1
            )
        );
        assert_eq!(
            run("nofile", 3),
            (
                Some(101),
                "called `Result::unwrap()` on an `Err` value: Io(Os { code: 2, kind: NotFound, message: \"No such file or directory\" })"
                    .to_owned(),
                2
            )
        );
        // An unwrap on a call that succeeds changes nothing.
        assert_eq!(run("text", 0).0, Some(1));
        assert_eq!(run("none", 2).0, Some(0));
    }

    #[test]
    fn the_chain_is_stepped_and_drawn() {
        let mut chain = Chain::new(&fig("err-chain").set("fault", "nofile"));
        assert!(chain.readout().ends_with("nothing has run yet."));
        assert!(chain.draw().contains("data-hit=\"site:1\""));
        chain.act(&press("step"));
        assert!(chain.draw().contains("Err(io::Error)"));
        chain.act(&press("step"));
        assert!(chain.reached("froms=1&carried=config&done=0"));
        assert!(
            chain
                .draw()
                .contains("Err(ConfigError::Io(..)) returned to start")
        );
        chain.act(&press("step"));
        chain.act(&press("step"));
        assert!(chain.reached("froms=3&carried=boxed&done=0"));
        chain.act(&press("step"));
        assert!(chain.reached("done=1&status=1&fault=nofile"));
        assert!(chain.draw().contains("exit status 1"));
        assert!(chain.readout().contains("From::from has run 3 times."));
        // A further press does nothing; Start again goes back.
        chain.act(&press("step"));
        assert_eq!(chain.at, 5);
        chain.act(&press("again"));
        assert_eq!(chain.at, 0);
        // Pressing a `?` twice puts it back.
        chain.act(&hit("site:2"));
        assert!(chain.draw().contains(">.unwrap()</text>"));
        chain.act(&hit("site:2"));
        assert!(!chain.draw().contains(">.unwrap()</text>"));
        chain.act(&hit("site:9"));
        assert_eq!(chain.unwrap, [false; 4]);
    }

    /// Nothing the chain says runs past its lines in the drawing.
    #[test]
    fn the_chain_keeps_to_its_lines() {
        for fault in Fault::ALL {
            for site in -1..4 {
                let mut chain = Chain::new(
                    &fig("err-chain")
                        .set("fault", fault.key())
                        .set("unwrap", site),
                );
                for happened in chain.script() {
                    let told = chain.told(happened);
                    assert!(wrap(&told, 60).len() <= 2, "{told}");
                }
                finish(&mut chain);
                let terminal = chain.terminal().expect("it ended");
                assert!(wrap(&terminal, 54).len() <= 3, "{terminal}");
            }
        }
    }

    #[test]
    fn the_bare_error_goal_is_reached() {
        let lesson = errors();
        let (mut figure, goal) = goal(&lesson, "bare");
        assert!(!figure.reached(&goal));
        figure.act(&choose("fault", 2));
        figure.act(&hit("site:1"));
        finish(figure.as_mut());
        assert!(figure.reached(&goal), "{}", figure.readout());
        // The same unwrap one call later shows the wrapped error.
        figure.act(&hit("site:1"));
        figure.act(&hit("site:2"));
        finish(figure.as_mut());
        assert!(figure.reached("status=101&carried=config"));
        assert!(!figure.reached(&goal));
    }

    /// What the real program did in each setting: the drops in order, the
    /// exit status, whether the mutex was poisoned and the bytes lost.
    #[test]
    fn the_stack_unwinds_as_the_program_does() {
        let run = |from: &str, catch: &str, abort: bool, spawned: bool| {
            let mut unwind = Unwind::new(
                &fig("err-unwind")
                    .set("from", from)
                    .set("catch", catch)
                    .set("abort", u8::from(abort))
                    .set("spawned", u8::from(spawned)),
            );
            finish(&mut unwind);
            let drops: Vec<&str> = unwind
                .script()
                .iter()
                .filter_map(|e| match e {
                    Event::Drop(i) => Some(LOCALS[*i].name),
                    _ => None,
                })
                .collect();
            (
                drops.join(" "),
                unwind.status(),
                unwind.poisoned(),
                unwind.lost(),
            )
        };
        let all = "ckpt grads stats batch out".to_owned();
        assert_eq!(
            run("step", "none", false, false),
            (all.clone(), Some(101), true, 0)
        );
        assert_eq!(
            run("epoch", "none", false, false),
            ("stats batch out".to_owned(), Some(101), true, 0)
        );
        assert_eq!(
            run("run", "none", false, false),
            ("out".to_owned(), Some(101), false, 0)
        );
        assert_eq!(
            run("step", "epoch", false, false),
            ("ckpt grads".to_owned(), Some(0), false, 0)
        );
        assert_eq!(
            run("step", "run", false, false),
            ("ckpt grads stats batch".to_owned(), Some(0), true, 0)
        );
        assert_eq!(
            run("epoch", "run", false, false),
            ("stats batch".to_owned(), Some(0), true, 0)
        );
        // A catch round a call that has already returned catches nothing.
        assert_eq!(
            run("epoch", "epoch", false, false),
            ("stats batch out".to_owned(), Some(101), true, 0)
        );
        // On a spawned thread the process lives on.
        assert_eq!(run("step", "none", false, true), (all, Some(0), true, 0));
        assert_eq!(
            run("run", "none", false, true),
            ("out".to_owned(), Some(0), false, 0)
        );
        assert_eq!(
            run("step", "epoch", false, true),
            ("ckpt grads".to_owned(), Some(0), false, 0)
        );
        // With abort nothing is dropped, on either thread, catch or not.
        assert_eq!(
            run("step", "none", true, false),
            (String::new(), Some(134), false, 34)
        );
        assert_eq!(
            run("step", "epoch", true, true),
            (String::new(), Some(134), false, 34)
        );
        assert_eq!(
            run("epoch", "none", true, false),
            (String::new(), Some(134), false, 16)
        );
        assert_eq!(
            run("run", "run", true, true),
            (String::new(), Some(134), false, 16)
        );
    }

    #[test]
    fn the_unwinding_is_stepped_and_drawn() {
        let mut unwind = Unwind::new(&fig("err-unwind"));
        assert!(unwind.readout().ends_with("nothing has happened yet."));
        let start = unwind.draw();
        assert!(start.contains("data-hit=\"frame:0\"") && start.contains("panics here"));
        assert!(start.contains("locked by epoch") && start.contains("18 bytes buffered"));
        unwind.act(&press("step"));
        assert!(unwind.draw().contains("index out of bounds"));
        unwind.act(&press("step"));
        let drawn = unwind.draw();
        assert!(drawn.contains("dropped 1st") && drawn.contains("18 bytes written"));
        assert!(unwind.reached("drops=1&lock=held&poisoned=0&done=0"));
        unwind.act(&press("step"));
        unwind.act(&press("step"));
        assert!(unwind.reached("drops=3&lock=free&poisoned=1"));
        assert!(unwind.draw().contains("unlocked, poisoned"));
        finish(&mut unwind);
        assert!(unwind.reached("drops=5&status=101&thread=main&strategy=unwind&caught=0"));
        assert!(unwind.readout().contains("The exit status is 101."));
        // The button now starts again.
        unwind.act(&press("step"));
        assert_eq!(unwind.at, 0);
        // A frame pressed is the one that panics; the frames below it
        // have returned.
        unwind.act(&hit("frame:1"));
        assert!(unwind.reached("from=epoch"));
        assert!(unwind.draw().contains("returned before the panic"));
        finish(&mut unwind);
        assert!(unwind.reached("drops=3&status=101"));
        unwind.act(&choose("thread", 1));
        finish(&mut unwind);
        assert!(unwind.reached("status=0&poisoned=1&thread=worker"));
        assert!(
            unwind.draw().contains("thread &#39;worker&#39;")
                || unwind.draw().contains("thread 'worker'")
        );
    }

    /// Nothing the unwinding says runs past its two lines.
    #[test]
    fn the_unwinding_keeps_to_its_lines() {
        for from in FRAMES {
            for catch in ["none", "run", "epoch"] {
                for flags in 0..4_u8 {
                    let mut unwind = Unwind::new(
                        &fig("err-unwind")
                            .set("from", from)
                            .set("catch", catch)
                            .set("abort", flags & 1)
                            .set("spawned", flags >> 1),
                    );
                    finish(&mut unwind);
                    for event in unwind.script() {
                        let told = unwind.told(event);
                        assert!(wrap(&told, 62).len() <= 2, "{told}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_unwinding_goals_are_reached() {
        let lesson = errors();
        let (mut figure, wanted) = goal(&lesson, "survive");
        finish(figure.as_mut());
        assert!(!figure.reached(&wanted), "plain unwinding gives 101");
        figure.act(&choose("catch", 1));
        finish(figure.as_mut());
        assert!(!figure.reached(&wanted), "caught in run, it is poisoned");
        figure.act(&choose("catch", 0));
        figure.act(&choose("thread", 1));
        finish(figure.as_mut());
        assert!(!figure.reached(&wanted), "a thread's end poisons it too");
        figure.act(&choose("thread", 0));
        figure.act(&choose("catch", 2));
        assert!(!figure.reached(&wanted), "not before it has run");
        finish(figure.as_mut());
        assert!(figure.reached(&wanted), "{}", figure.readout());

        let (mut figure, wanted) = goal(&lesson, "released");
        finish(figure.as_mut());
        assert!(figure.reached("status=134&lock=held&lost=34&drops=0"));
        assert!(!figure.reached(&wanted));
        figure.act(&choose("strategy", 0));
        finish(figure.as_mut());
        assert!(figure.reached(&wanted), "{}", figure.readout());
    }

    /// The model against the machine's own arithmetic, for every pair.
    #[test]
    fn overflow_is_what_rust_does() {
        for a in 0..=u8::MAX {
            for b in 0..=u8::MAX {
                for (at, op) in Op::ALL.into_iter().enumerate() {
                    let mut figure = Overflow {
                        signed: false,
                        op,
                        a,
                        b,
                    };
                    let (checked, wrapping, saturating, overflowing) = match at {
                        0 => (
                            a.checked_add(b),
                            a.wrapping_add(b),
                            a.saturating_add(b),
                            a.overflowing_add(b),
                        ),
                        1 => (
                            a.checked_sub(b),
                            a.wrapping_sub(b),
                            a.saturating_sub(b),
                            a.overflowing_sub(b),
                        ),
                        _ => (
                            a.checked_mul(b),
                            a.wrapping_mul(b),
                            a.saturating_mul(b),
                            a.overflowing_mul(b),
                        ),
                    };
                    assert_eq!(figure.overflows(), checked.is_none());
                    assert_eq!(figure.wrapped(), i32::from(wrapping));
                    assert_eq!(figure.saturated(), i32::from(saturating));
                    assert_eq!(figure.overflows(), overflowing.1);
                    figure.signed = true;
                    let (x, y) = (i8::from_le_bytes([a]), i8::from_le_bytes([b]));
                    let (checked, wrapping, saturating, overflowing) = match at {
                        0 => (
                            x.checked_add(y),
                            x.wrapping_add(y),
                            x.saturating_add(y),
                            x.overflowing_add(y),
                        ),
                        1 => (
                            x.checked_sub(y),
                            x.wrapping_sub(y),
                            x.saturating_sub(y),
                            x.overflowing_sub(y),
                        ),
                        _ => (
                            x.checked_mul(y),
                            x.wrapping_mul(y),
                            x.saturating_mul(y),
                            x.overflowing_mul(y),
                        ),
                    };
                    assert_eq!(figure.overflows(), checked.is_none());
                    assert_eq!(figure.wrapped(), i32::from(wrapping));
                    assert_eq!(figure.saturated(), i32::from(saturating));
                    assert_eq!(figure.overflows(), overflowing.1);
                }
            }
        }
    }

    #[test]
    fn overflow_is_read_and_drawn() {
        let mut figure = Overflow::new(&fig("err-overflow"));
        assert!(
            figure
                .reached("type=u8&op=add&a=250&b=10&exact=260&wrapped=4&saturated=255&overflow=1")
        );
        let drawn = figure.draw();
        assert!(drawn.contains("250 + 10 = 260"));
        assert!(drawn.contains("panic: attempt to add with overflow"));
        assert!(drawn.contains("a.checked_add(b)") && drawn.contains("None"));
        assert!(drawn.contains("(4, true)"));
        assert!(figure.readout().contains("overflowing_add gives (4, true)"));
        // 250 − 251 and 16 × 16, as the caption suggests.
        figure.act(&choose("op", 1));
        figure.act(&set("b", 251.0));
        assert!(figure.reached("exact=-1&wrapped=255&saturated=0&overflow=1"));
        assert!(figure.draw().contains("attempt to subtract with overflow"));
        figure.act(&choose("op", 2));
        figure.act(&set("a", 16.0));
        figure.act(&set("b", 16.0));
        assert!(figure.reached("exact=256&wrapped=0&overflow=1"));
        figure.act(&set("b", 15.0));
        assert!(figure.reached("exact=240&wrapped=240&overflow=0"));
        assert!(figure.draw().contains("Some(240)"));
        assert!(figure.readout().contains("(240, false)"));
        // The same bits read as i8: 16 × 15 no longer fits.
        figure.act(&choose("type", 1));
        assert!(figure.reached("type=i8&a=16&b=15&wrapped=-16&overflow=1&saturated=127"));
        figure.act(&set("a", -200.0));
        assert!(figure.reached("a=-128"));
        assert!(figure.draw().contains("−128"));
        let from_spec = Overflow::new(
            &fig("err-overflow")
                .set("type", "i8")
                .set("op", "sub")
                .set("a", -128)
                .set("b", 1),
        );
        assert!(from_spec.reached("exact=-129&wrapped=127"));
    }

    #[test]
    fn the_wrapping_goal_is_reached() {
        let lesson = errors();
        let (mut figure, wanted) = goal(&lesson, "minwrap");
        assert!(!figure.reached(&wanted));
        figure.act(&choose("type", 1));
        figure.act(&choose("op", 1));
        assert!(!figure.reached(&wanted));
        figure.act(&set("a", -128.0));
        figure.act(&set("b", 1.0));
        assert!(figure.reached(&wanted), "{}", figure.readout());
        // Another pair with the same exact result does as well.
        figure.act(&set("a", -100.0));
        figure.act(&set("b", 29.0));
        assert!(figure.reached(&wanted));
    }

    /// Every text of a drawing as (left, right, baseline, words), its
    /// width estimated from its class: 0.6 of the size for each monospace
    /// character, a little under that for the app's sans.
    fn texts(svg: &str) -> Vec<(f64, f64, f64, String)> {
        let attribute = |tag: &str, name: &str| -> String {
            let start = tag.find(&format!("{name}=\"")).expect("the attribute") + name.len() + 2;
            let end = tag[start..].find('"').expect("its end") + start;
            tag[start..end].to_owned()
        };
        let mut all = Vec::new();
        for piece in svg.split("<text ").skip(1) {
            let (tag, rest) = piece.split_once('>').expect("a text tag");
            let words = rest
                .split("</text>")
                .next()
                .unwrap_or_default()
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&amp;", "&");
            let class = attribute(tag, "class");
            let has = |name: &str| class.split(' ').any(|c| c == name);
            let x: f64 = attribute(tag, "x").parse().expect("x");
            let y: f64 = attribute(tag, "y").parse().expect("y");
            let size = if has("lf-tiny") {
                9.5
            } else if has("lf-small") {
                11.0
            } else if has("lf-big") {
                17.0
            } else {
                13.0
            };
            let wide = has("lf-mono") || has("lf-bold") || has("lf-big");
            let each = if wide { 0.6 } else { 0.56 };
            let width = words.chars().count() as f64 * size * each;
            let left = if has("lf-mid") {
                x - width / 2.0
            } else if has("lf-end") {
                x - width
            } else {
                x
            };
            all.push((left, left + width, y, words));
        }
        all
    }

    /// No text leaves the drawing, and no two on one line run together.
    fn laid_out(figure: &dyn Figure) {
        let (width, height) = figure.size();
        let all = texts(&figure.draw());
        assert!(!all.is_empty());
        for (i, (left, right, y, words)) in all.iter().enumerate() {
            assert!(
                *left >= 0.0 && *right <= f64::from(width) && *y <= f64::from(height) - 2.0,
                "\"{words}\" leaves the drawing: {left} to {right} at {y}"
            );
            for (other_left, other_right, other_y, other) in &all[i + 1..] {
                let apart = (y - other_y).abs() >= 10.0
                    || *right + 3.0 <= *other_left
                    || *other_right + 3.0 <= *left;
                assert!(apart, "\"{words}\" and \"{other}\" run together at {y}");
            }
        }
    }

    #[test]
    fn every_state_fits_its_drawing() {
        for fault in Fault::ALL {
            for site in -1..4 {
                let mut chain = Chain::new(
                    &fig("err-chain")
                        .set("fault", fault.key())
                        .set("unwrap", site),
                );
                laid_out(&chain);
                while !chain.done() {
                    chain.act(&press("step"));
                    laid_out(&chain);
                }
            }
        }
        for from in FRAMES {
            for catch in ["none", "run", "epoch"] {
                for flags in 0..4_u8 {
                    let mut unwind = Unwind::new(
                        &fig("err-unwind")
                            .set("from", from)
                            .set("catch", catch)
                            .set("abort", flags & 1)
                            .set("spawned", flags >> 1),
                    );
                    laid_out(&unwind);
                    while !unwind.done() {
                        unwind.act(&press("step"));
                        laid_out(&unwind);
                    }
                }
            }
        }
        for ty in ["u8", "i8"] {
            for op in Op::ALL {
                for (a, b) in [
                    (250, 10),
                    (0, 0),
                    (255, 255),
                    (128, 128),
                    (128, 127),
                    (127, 128),
                ] {
                    laid_out(&Overflow::new(
                        &fig("err-overflow")
                            .set("type", ty)
                            .set("op", op.name())
                            .set("a", a)
                            .set("b", b),
                    ));
                }
            }
        }
    }

    #[test]
    fn words_are_cut_and_counted() {
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("short", 20), ["short"]);
        assert_eq!(
            [1, 2, 3, 4, 11, 12, 13, 21].map(ordinal),
            ["1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st"]
        );
    }
}
