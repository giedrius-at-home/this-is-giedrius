//! Reading C: declarations and headers, the preprocessor, compiling and
//! linking, pointers and arrays, strings, `malloc`, callbacks, `errno`,
//! and Makefiles.
//!
//! Its figures: a link line read left to right, an array with two
//! pointers, a string copied into a buffer that is too small, and a
//! Makefile's graph of timestamps.
//!
//! Every command, output and number in the text was produced with gcc 15
//! and GNU Make 4.4 on 64-bit ARM Linux.

use learn_types::{FigureSpec, Lesson, fig};

use crate::kit::{
    Action, Control, Figure, Svg, all_wanted, button, counted, grouped, pick, toggle,
};

/// This file's lessons, in order.
pub fn lessons() -> Vec<Lesson> {
    vec![reading_c()]
}

/// The figure `spec` names, when it is one of this file's.
pub fn figure(spec: &FigureSpec) -> Option<Box<dyn Figure>> {
    Some(match spec.id.as_str() {
        "c-link" => Box::new(Link::new(spec)),
        "c-pointers" => Box::new(Pointers::new(spec)),
        "c-string" => Box::new(Strings::new(spec)),
        "c-make" => Box::new(Make::new(spec)),
        _ => return None,
    })
}

#[allow(clippy::too_many_lines)]
fn reading_c() -> Lesson {
    Lesson::new("rust", "c", "Reading C", 20)
        .summary("Read a C header, a prototype and a Makefile, and say what a compiler, a linker and a loader error each mean.")
        .text(
            r##"Rust is the language you will write. C is the one you will have to read. The Linux kernel's interface is described as C functions and C structs. CUDA, MPI and BLAS each come as a C header and a library, and Python's extension API, through which NumPy and PyTorch plug in, is C as well. Whatever sits on top, the boundary between two pieces of software is nearly always written down in C.

So this lesson teaches reading: a header, a build log, a linker error. Here is a whole program in three files.

```c
/* stats.h */
#ifndef STATS_H
#define STATS_H

#include <stddef.h>

double mean(const double *x, size_t n);
double stddev(const double *x, size_t n);

#endif
```

```c
/* stats.c */
#include <math.h>
#include "stats.h"

double mean(const double *x, size_t n) {
    double sum = 0.0;
    for (size_t i = 0; i < n; i++) {
        sum += x[i];
    }
    return sum / n;
}

double stddev(const double *x, size_t n) {
    double m = mean(x, n);
    double sum = 0.0;
    for (size_t i = 0; i < n; i++) {
        sum += (x[i] - m) * (x[i] - m);
    }
    return sqrt(sum / n);
}
```

```c
/* main.c */
#include <stdio.h>
#include "stats.h"

int main(void) {
    double x[] = {2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0};
    printf("%.1f\n", stddev(x, 8));
    return 0;
}
```

In a function's first line the return type comes first, and each parameter is written type, then name. `double mean(const double *x, size_t n)` is what Rust writes as `fn mean(x: *const f64, n: usize) -> f64`.

Two words matter from here on. A **declaration** says that a thing exists and what its types are: the two lines ending in `;` in `stats.h`. A **definition** is the thing itself: the functions with bodies in `stats.c`. The compiler reads one `.c` file at a time, from the top, and knows nothing of the others. To compile the call in `main.c` it needs only the declaration of `stddev`.

C has no modules. A **header** (`.h`) is a file of declarations, and `#include "stats.h"` pastes its text into the file at that line. Lines that start with `#` are for the **preprocessor**, a rewriter of text that runs before the compiler proper. `cc -E main.c` prints what comes out of it: 873 lines here, nearly all pasted from `<stdio.h>`. The lines `#ifndef STATS_H`, `#define STATS_H` and `#endif` are an **include guard**: if the header is pasted twice into one file, the second copy is skipped, because `STATS_H` is already defined."##,
        )
        .text(
            r##"Building takes two separate steps.

**Compile** each `.c` file by itself into an **object file** of machine code:

```bash
cc -c main.c stats.c
```

That writes `main.o` and `stats.o`. Neither can run. `main.o` calls `stddev` but holds no code for it, only a note that it needs something of that name. Such names are **symbols**, and `nm` lists them:

```bash
nm main.o stats.o
```

```
main.o:
                 U __stack_chk_fail
                 U __stack_chk_guard
0000000000000000 T main
                 U printf
                 U stddev

stats.o:
0000000000000000 T mean
                 U sqrt
0000000000000070 T stddev
```

`T` means defined here, in the text (code) section, at that offset. `U` means undefined: needed here, defined somewhere else. (The two `__stack_chk` symbols belong to a stack check that Ubuntu's compiler adds; the C library defines them.)

**Link** the objects and the libraries into one program:

```bash
cc main.o stats.o -lm -o app
```

The **linker** (`ld`, which `cc` runs for you) gives every `U` the address of a matching `T`. It starts with a start-up file, `Scrt1.o`, which needs `main`. `-lm` adds the maths library `libm`, which defines `sqrt`, and the C library `libc`, with `printf`, is always added last. Leave `-lm` out and you meet the most common error in C:

```
/usr/bin/aarch64-linux-gnu-ld.bfd: stats.o: in function `stddev':
stats.c:(.text+0x114): undefined reference to `sqrt'
collect2: error: ld returned 1 exit status
```

This is not a compiler error: every file compiled. An **undefined reference** says that the linker reached the end of its inputs with a `U` nobody answered. A library or an object is missing from the command, or stands in the wrong place on it. (On an x86 machine the first line starts `/usr/bin/ld:`.)

The place matters because the linker reads its inputs once, from left to right, keeping a list of the symbols still undefined:

- an object file (`.o`) is always taken whole;
- a **static library** (`.a`, an archive of object files, made with `ar rcs libstats.a stats.o`) gives up a member only if that member defines a symbol that is undefined *at that moment*;
- a shared library such as `libm` is kept, on Ubuntu, only if it defines a symbol that is undefined at that moment.

So a library goes *after* the files that need it. This is the rule of GNU `ld`, the default on Linux. LLVM's `lld` and `mold` remember every archive they have read, so an order that fails with `ld` can link with them: write the order `ld` needs, and it links everywhere.

> On macOS `sqrt` lives in the system library, so `-lm` is not needed, and Apple's linker searches a library again when a later file needs it. A command that links on your Mac can fail on the server."##,
        )
        .figure(
            fig("c-link").set("out", "m"),
            "The link line, one input to a box. Under each box is what is still undefined once the linker has read it. Here -lm is left out: press its box and put it back. Then move it to the front and read the error.",
        )
        .goal(
            "link",
            "Somebody wrote the libraries first: `cc -lm libstats.a main.o -o app`. Rearrange the line until it links, with all three inputs on it.",
            fig("c-link").set("order", "m,stats,main"),
            "linked=1&inputs=3",
            "Only `main.o libstats.a -lm` links. At the start the one undefined symbol is `main`, so `-lm` and `libstats.a` have nothing to offer and are passed over. `main.o` then asks for `stddev`, but the archive has already been read. With `main.o` first, the archive's `stats.o` is pulled in for `stddev`, it asks for `sqrt`, and `-lm` after it answers.

Now switch on the `mean` in `main.c`. The archive's member comes whole, with its own `mean`, and the linker stops with a `multiple definition` of `mean`. That is the third linker error after the missing object and the missing library: one name, two definitions. It is also why a header must hold declarations only. A function or variable *defined* in a header is pasted into every `.c` file that includes it, and the link fails the same way.",
        )
        .hint("Under each box is what is undefined after it. A library helps only with what is undefined when the linker reaches it.")
        .text(
            r##"`libstats.a` is a **static** library: the linker copies the code it needs into `app`, and the program never needs the file again. A **shared** library (`.so`, a shared object) is not copied. The program records only the library's name, and a second linker, the **dynamic loader** (`ld-linux`), finds the file and maps it into the process every time the program starts.

```bash
cc -fPIC -shared stats.c -lm -o libstats.so
cc main.o -L. -lstats -o app
```

`-L.` adds a directory to search at link time, and `-lstats` asks for `libstats.so` or `libstats.a` in the directories searched; the `.so` wins when both are there. It links. Then:

```bash
./app
```

```
./app: error while loading shared libraries: libstats.so: cannot open shared object file: No such file or directory
```

`-L` told the linker where the file was. Nobody told the loader, which looks in the system's directories, in directories recorded inside the program (an *rpath*), and in those named by the variable `LD_LIBRARY_PATH`. `ldd` asks the loader what it would find:

```bash
ldd app
```

```
	linux-vdso.so.1 (0x0000fd75100df000)
	libstats.so => not found
	libc.so.6 => /usr/lib/aarch64-linux-gnu/libc.so.6 (0x0000fd750fe90000)
	/lib/ld-linux-aarch64.so.1 (0x0000fd7510090000)
```

`LD_LIBRARY_PATH=. ./app` runs and prints `2.0`. (The addresses differ from run to run.)

A shared library is on disk and in memory once for all the programs that use it, and can be replaced without rebuilding them. The price is that the program depends on what is installed where it runs. Linked with `-static`, the same program needs nothing at run time and is about ten times the size here: about 700 KB against 70 KB.

> On macOS the files end in `.dylib`, `ldd` is `otool -L`, and the variable is `DYLD_LIBRARY_PATH`."##,
        )
        .choice(
            "loader",
            "A training script stops at `import torch` with `ImportError: libcudart.so.12: cannot open shared object file: No such file or directory`. What is this telling you?",
            &[
                "PyTorch was built wrongly: the linker could not resolve a symbol.",
                "The dynamic loader could not find a shared library that PyTorch's compiled code names: it is not installed, or it is in a directory the loader does not search.",
                "Python cannot find the `torch` package: `PYTHONPATH` is wrong.",
                "The library is there, but this user may not read it.",
            ],
            1,
            "\"Cannot open shared object file\" is the loader's sentence, word for word what `./app` printed for `libstats.so`. Importing `torch` loads compiled extensions, which are shared objects themselves, and one of them names `libcudart.so.12`, the CUDA runtime. The loader looked where it looks and did not find it.

A link error would read \"undefined reference\" and would have happened on the machine that built PyTorch, not on yours. A missing package gives `ModuleNotFoundError`. A file that may not be read gives the same line ending in \"Permission denied\".

The cure is the same as for `app`: install the library the name asks for (here, the CUDA 12 runtime), or add its directory to `LD_LIBRARY_PATH`. `ldd` on the `.so` that failed lists every name the loader cannot find.",
        )
        .text(
            r##"Two more things the preprocessor does fill every real header.

`#define MAX_JOBS 64` makes a **macro**: from that line on, the text `MAX_JOBS` is replaced by `64`. Most constants in C are spelt this way. A macro can take arguments, and it still replaces text, not values: after `#define SQUARE(x) x * x`, the call `SQUARE(1 + 2)` becomes `1 + 2 * 1 + 2`, which is 5. Hence the brackets round everything in real macros: `((x) * (x))`.

`#ifdef DEBUG` to `#endif` keeps the lines between only if `DEBUG` is defined, in the file or on the command line with `-DDEBUG`. One header serves Linux, macOS and Windows this way, which is why system headers are hard on the eyes.

Then the types. The sizes of C's own integer types depend on the platform:

- `char` is 1 byte, `short` 2, `int` 4, `long` 8 and `long long` 8 on 64-bit Linux and macOS. On 64-bit Windows `long` is 4.
- `float` is `f32`, `double` is `f64`, and every pointer is 8 bytes.
- `size_t` is the unsigned type of sizes and counts, Rust's `usize`. `ssize_t` is its signed twin, `isize`.
- `<stdint.h>` gives names with the size in them: `int32_t`, `uint8_t` and `uint64_t` are `i32`, `u8` and `u64`. Code that stores or sends data uses these.

`sizeof(x)` is a size in bytes, worked out by the compiler.

A `struct` is laid out as the layout lesson's `#[repr(C)]`: the fields in the order written, each at the next offset that is a multiple of its alignment, and the whole padded to a multiple of the largest alignment. C never reorders.

```c
struct sample {
    char tag;
    double value;
    int count;
};
```"##,
        )
        .number(
            "structsize",
            "What is `sizeof(struct sample)` on 64-bit Linux, in bytes?",
            24.0,
            "bytes",
            "`tag` is at offset 0. `value` must start at a multiple of 8, so 7 bytes of padding follow `tag` and `value` fills 8 to 15. `count` fills 16 to 19. That is 20 bytes, and the size must be a multiple of the largest alignment, 8: four more bytes of padding make 24.

The fields themselves need 13. Rust's default layout may reorder them and gets 16 for the same three; in C you get 16 only by writing the largest field first yourself. NumPy counts the same way when asked: a structured dtype of `u1`, `f8`, `i4` has an item size of 13, and with `align=True` 24.",
        )
        .hint("Each field starts at a multiple of its own size, and the total is rounded up to a multiple of 8.")
        .text(
            r##"A **pointer** is a variable that holds an address, 8 bytes of it. `int *p` declares `p` as a pointer to `int`. Two operators go with it: `&x` is the address of `x`, and `*p` is the thing at the address `p` holds, to read or to write. There is no borrow checker: any number of pointers may point at one thing and write through it.

```c
int a[5] = {3, 1, 4, 1, 5};
int *p = a;        /* the address of a[0] */
int *q = &a[3];
```

An array is its elements side by side and nothing else: no length, no header. Arithmetic on a pointer counts in elements, not bytes: `p + 1` is the address `sizeof(int)`, 4 bytes, further on. **Indexing is that arithmetic**: `a[i]` means `*(a + i)`, for arrays and pointers alike, so `p[2]` works too. `q - p` is the distance in elements, here 3.

Nothing checks an index. The only addresses you may form are those of the elements and the one just **past the end**, `a + 5`, which may be held and compared but not read or written. Anything else is **undefined behaviour**, the unsafe lesson's term: the C standard promises nothing about a program that does it.

Passed to a function, an array turns into a pointer to its first element, and its length is lost:

```c
int total(int a[], int n);   /* the same as: int total(int *a, int n) */
```

Inside `total`, `sizeof(a)` is 8, the size of a pointer, where the caller's `sizeof(a)` was 20. So every C interface passes a pointer *and* a length, as `mean(x, n)` does, and the wrong length is the classic C bug. A Rust slice `&[i32]` is that same pair in one value. The dot product in BLAS reads `double cblas_ddot(const int n, const double *x, const int incx, const double *y, const int incy)`: two pointers, one length, and for each array a stride, which is where NumPy's strides go."##,
        )
        .figure(
            fig("c-pointers"),
            "The array a at address 0x1000, and two pointers. Pick a statement and run it. Walk p to the end and one step further, and try a statement with q in it before q has a value.",
        )
        .word(
            "padd",
            "`int *p` holds the address `0x1000`. What address is `p + 3`? Answer in hex.",
            &["0x100c", "100c"],
            "Pointer arithmetic counts elements: 3 × `sizeof(int)` = 12 bytes, and 12 is 0xc, so `p + 3` is 0x100c, the address of `a[3]`. The compiler does the multiplication from the pointer's type. Were `p` a `double *`, `p + 3` would be 0x1018, and a `char *` gives 0x1003, which is why code that wants to count bytes casts to `char *` first.",
        )
        .hint("How many bytes is one int? The pointer moves that many for each 1 you add.")
        .goal(
            "nine",
            "Make `a[2]` hold 9 using only `p`: no statement with `q` in it.",
            fig("c-pointers"),
            "a2=9&onlyp=1",
            "`p++` twice moves `p` by 8 bytes, to 0x1008, the address of `a[2]`, and `*p = 9` writes through it. From the start, `a[2] = 9`, `*(a + 2) = 9` and `p[2] = 9` are three more spellings of the same store.

Walking a pointer is how C loops over an array: `for (p = a; p < a + 5; p++)`. The address one past the end is allowed precisely so that this loop has something to stop at. A Rust slice iterator compiles to the same two pointers; the difference is that you cannot step one of them yourself.",
        )
        .hint("p starts at a[0]. Move it first, then write through it.")
        .text(
            r##"C has no string type. A string is a pointer to `char`, plus the convention that the text ends at the first byte whose value is zero: the **NUL** terminator, written `'\0'`.

```c
char city[] = "Delft";
```

`city` is 6 bytes: `D`, `e`, `l`, `f`, `t` and the NUL. `sizeof(city)` is 6. `strlen(city)` is 5, and it finds that out by walking from the pointer until it meets a zero byte. The length is stored nowhere, so every `strlen` is a pass over the text, and a string cannot contain a zero byte.

The room in a buffer is stored nowhere either. `strcpy(dst, src)` copies bytes until it has copied the NUL of `src`. It is handed two pointers and cannot know how many bytes `dst` has. If the text is longer, it goes on writing into whatever lies after `dst`. This **buffer overflow** is the oldest security hole there is.

A Rust `&str` is a pointer and a length, with no terminator, and every copy is checked against the length. The next lesson converts between the two.

A `char` holds a byte, not a character: in UTF-8 anything outside ASCII takes two to four of them."##,
        )
        .number(
            "strbytes",
            "`char name[N]` must hold the text `Belgi\u{eb}` in UTF-8 as a C string. What is the smallest N that is safe?",
            8.0,
            "bytes",
            "The five plain letters take a byte each and `\u{eb}` takes two (0xC3 0xAB), so `strlen` says 7. The terminator needs one more: 8. The rule is always room = `strlen` + 1, in bytes, not characters. Forgetting the 1 writes a single zero byte past the buffer, which tests rarely notice. The next figure shows where it lands.",
        )
        .hint("Count bytes, not letters, and remember what marks the end.")
        .figure(
            fig("c-string"),
            "A struct of 12 bytes: name, and straight after it uid, holding 1 000. Each pick runs the call on a fresh struct. Try the names in order of length and watch where the \\0 lands. Then give Stroustrup to the other two functions.",
        )
        .goal(
            "nul",
            "Change `uid` without a single letter landing in it.",
            fig("c-string"),
            "uid=768",
            "`Thompson` has 8 letters, which fill `name` exactly, and `strcpy` then writes a ninth byte, the terminator, on the first byte of `uid`. The machine is little-endian, so that is the low byte: 1 000 is 0x03E8, stored `e8 03 00 00`, and with the `e8` zeroed it reads 0x0300 = 768. One name longer, `Kernighan` puts its `n` (0x6e) and the NUL there, and `uid` reads 110.

The other two functions take a size. `strncpy(dst, src, 8)` stops after 8 bytes but then writes no terminator at all, so `strlen` walks on into `uid`. `snprintf(dst, 8, \"%s\", src)` always terminates, cutting the text to 7 letters, and returns the length it wanted, so the caller can tell that it was cut. That is the one to use.

Ubuntu's gcc adds a check of its own when optimising: built with `-O2`, the overflowing `strcpy` ends the program with `*** buffer overflow detected ***: terminated` and status 134, the errors lesson's 128 + SIGABRT. It can do that only where the compiler can see the buffer's size.",
        )
        .hint("strcpy always writes one byte more than the letters. Which name puts exactly that byte in uid?")
        .text(
            r##"Memory that must outlive a function call comes from the heap, by hand:

```c
double *x = malloc(1000 * sizeof(double));
if (x == NULL) {
    return 1;
}
x[0] = 1.5;
free(x);
```

`malloc` takes a number of bytes and returns a `void *`, a pointer to no type in particular, to that many uninitialised bytes, or `NULL` if it cannot. `free` gives the block back. Nothing in the language ties the two together, which leaves four bugs to the programmer. Safe Rust rules each of them out:

- **use after free**: reading or writing through a pointer after `free`. Ownership forbids it.
- **double free**: freeing a block twice. glibc sometimes notices and aborts the process: `free(): double free detected in tcache 2`.
- **out of bounds**: `x[1000]`. Rust checks the index.
- **uninitialised read**: using `x[1]` before writing it. Rust will not compile a read of a variable that has no value yet.

A fifth, the **leak** (never calling `free`), `Drop` makes rare rather than impossible. In C you hunt these with tools: built with `-g -fsanitize=address`, a program stops at the first access out of bounds, use after free or double free and reports the line, and lists its leaks when it exits. Uninitialised reads need Valgrind or clang's `-fsanitize=memory`.

Functions can be passed too. A **function pointer** is the address of a function, and its type is read from the name outwards:

```c
void qsort(void *base, size_t nmemb, size_t size,
           int (*compar)(const void *, const void *));
```

`compar` is a pointer (`*compar`) to a function that takes two `const void *` and returns `int`. `void *` is how C does generics: `qsort` sorts any array, because all it sees is bytes, an element size and your comparison.

A C function pointer captures nothing, unlike a Rust closure. So an interface that takes a **callback** takes one argument more, a `void *` that it hands back untouched, for your own data:

```c
typedef void (*visit_fn)(double value, void *user);

void each(const double *x, size_t n, visit_fn visit, void *user);
```

`each(x, n, add, &sum)` gives `add` the pointer `&sum` on every call. A closure is this same pair, a function and a pointer to what it captured, and that is how the next lesson hands a Rust closure to C. `pthread_create` takes its thread function and a `void *arg` in the same way."##,
        )
        .text(
            r##"C has no exceptions and no `Result`. A function reports failure through its return value, and for system calls the reason is put in a variable each thread has, `errno`, which the system calls lesson met from the kernel's side:

```c
int fd = open("/no/such/file", O_RDONLY);
if (fd == -1) {
    printf("open returned %d, errno %d: %s\n", fd, errno, strerror(errno));
}
```

```
open returned -1, errno 2: No such file or directory
```

Nothing makes the caller look. An unchecked −1 carries on as a file descriptor and fails somewhere else. And `errno` means something only straight after a call that said it failed.

You can now read a whole **prototype**:

```c
ssize_t read(int fd, void *buf, size_t count);
```

Read up to `count` bytes from the file descriptor `fd` into the memory at `buf`, and return how many were read, 0 at the end of the file, or −1 with `errno` set. What the types do not say is in the manual: `man 2 read` (section 2 is system calls, section 3 library functions) opens with a **synopsis**, the `#include` lines and the prototype, and has the sections RETURN VALUE and ERRORS. Recent Linux pages mark the length in the prototype as well, as `void buf[.count]` or `void buf[count]` depending on the release: both say that `buf` has room for at least `count` bytes. A minimised server image has no manual pages, and `man` says so; read them on man7.org, or on the Mac, whose BSD pages differ in small ways.

Rust's `fn read(&mut self, buf: &mut [u8]) -> io::Result<usize>` puts into types what C leaves to the manual: the slice carries the length, `&mut` says who may write, and a `Result` cannot be dropped without the compiler remarking on it.

Last, **undefined behaviour** in C covers far more than bad pointers. Overflow of a signed integer is undefined (an unsigned one wraps), so the compiler may assume it never happens:

```c
int bigger(int x) {
    return x + 1 > x;
}
```

gcc compiles this to `return 1`. It prints 1 even for the largest `int`, where arithmetic that wraps would give 0. The rules the unsafe lesson listed for `unsafe` Rust are C's rules everywhere."##,
        )
        .multi(
            "read",
            "`ssize_t read(int fd, void *buf, size_t count);` Tick every statement that is true.",
            &[
                "It may return fewer bytes than `count` without anything having gone wrong.",
                "`read` checks that `buf` has room for `count` bytes.",
                "A return of −1 means failure, and `errno` says which.",
                "`buf` may be the address of an array of any type, because any pointer converts to `void *`.",
                "After the call `read` owns `buf` and will free it.",
            ],
            &[0, 2, 3],
            "The return value is how many bytes arrived: a pipe, a socket or the end of a file gives fewer than asked, and the caller loops. It is `ssize_t`, the signed type, exactly so that −1 can mean failure, with the reason in `errno`.

`read` gets an address and a number and cannot check one against the other: a `count` larger than the buffer is the overflow of the string figure again, done by the kernel. And nothing passes ownership in C unless the manual says so. `buf` is the caller's before and after; `read` only writes into it. Both facts are what a Rust `&mut [u8]` states in its type.",
        )
        .hint("Which of these could a function that receives only an address and a number know or do?")
        .text(
            "Nobody types `cc` lines by hand for long. **make** reads a `Makefile` of rules:

```make
CC = cc
CFLAGS = -O2 -g -Wall

app: main.o stats.o
\t$(CC) main.o stats.o -lm -o app

main.o: main.c stats.h
\t$(CC) $(CFLAGS) -c main.c

stats.o: stats.c stats.h
\t$(CC) $(CFLAGS) -c stats.c
```

A rule is a **target** (the file to make), a colon, its **prerequisites** (the files it is made from), and under it a **recipe**: shell commands, each line starting with a tab character. Spaces there give `*** missing separator.  Stop.` (with a hint about the tab when there are exactly eight).

`make` builds the first target, `app`. For a target it first brings each prerequisite up to date, in the order listed, and then applies one test: **run the recipe if the target does not exist, or if any prerequisite was modified later than it**. Otherwise it leaves the target alone, and when nothing at all needed doing it prints `make: 'app' is up to date.` It compares times only, never contents.

`CC` and `CFLAGS` are variables, used as `$(CC)`, and can be set from outside: `make CFLAGS=-O0`. `make -n` prints what would run without running it, and `make -j2` runs two recipes at a time where the rules allow.

The flags you will see in every build log:

- `-c` compile to an object and do not link; `-o name` names the output;
- `-O2` optimise (`-O0` not at all, `-O3` harder); `-g` keep debugging information; `-Wall` turn on the usual warnings;
- `-I dir` search `dir` for headers; `-D NAME` define a macro;
- `-L dir` search `dir` for libraries; `-l name` link `libname.so` or `libname.a`.

Larger projects generate their build files. **CMake** reads a `CMakeLists.txt` and writes the Makefiles: `cmake -B build`, then `cmake --build build`. **pkg-config** prints the `-I`, `-L` and `-l` flags an installed library needs: `pkg-config --cflags --libs libcrypt` prints `-lcrypt` on Ubuntu.",
        )
        .number(
            "header",
            "Everything is built with the Makefile above. You edit `stats.h` and run `make`. How many recipes run?",
            3.0,
            "recipes",
            "All three. `main.o` and `stats.o` both list `stats.h`, which is now newer than either, so both are compiled again, in the order `app` lists them. That makes both newer than `app`, so the link runs too. `make` prints:

```
cc -O2 -g -Wall -c main.c
cc -O2 -g -Wall -c stats.c
cc main.o stats.o -lm -o app
```

A header reaches every file that includes it. In a large C or C++ project, a change to a header everything includes is a full rebuild.",
        )
        .hint("Which targets name stats.h among their prerequisites? And what happens to app once they are new?")
        .figure(
            fig("c-make"),
            "The Makefile as a graph, with the time each file was last written. Press a source file to edit it, and a built file to delete it; then run make and read what it prints. Check your count for stats.h.",
        )
        .goal(
            "one",
            "From the built state, get one run of `make` to do exactly one compile and the link.",
            fig("c-make"),
            "compiled=1&linked=1",
            "Edit `main.c` (or `stats.c`): its object is now older than it and is compiled again, the other object is left alone, and `app`, older than the new object, is linked again. Deleting one object does the same, by the other half of the test. This is all make is for: after a change, do the least that makes every target newer than what it is built from.

The prerequisites are a promise that make cannot check. Switch off \"main.o's rule lists stats.h\", edit `stats.h` and run `make`: `stats.o` is rebuilt, and `main.o` is not, although it was compiled against the old header. If the header changed a struct, the two objects now disagree about its layout, and the program is wrong with no error from anyone. So the list is not written by hand: `cc -MMD -c main.c` writes `main.d`, holding `main.o: main.c stats.h`, for the Makefile to include, and CMake does this for you. When a C build behaves strangely, `make clean` and a full build rule this out.",
        )
        .hint("Press one .c file, then make.")
        .text(
            "**What you can do now**

- Read a C declaration, a prototype and a struct, and write the Rust that says the same.
- Say what the preprocessor, the compiler, the linker and the loader each do, and tell their errors apart: \"undefined reference\" when linking, \"cannot open shared object file\" when starting.
- Work out the address a pointer holds after arithmetic, the bytes a string needs and the size of a struct.
- Name the bug: out of bounds, a missing terminator, use after free, double free, a return value nobody checked.
- Read a Makefile and predict which recipes a change sets off.

Next: calling C from Rust and Rust from C.",
        )
}

/// The names in a comma-separated parameter.
fn listed<'a>(spec: &'a FigureSpec, name: &str, default: &'a str) -> Vec<&'a str> {
    spec.text(name, default)
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

// The link line.

/// One input on the link line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    /// `main.o`: defines `main`, needs `stddev` and `printf`.
    Main,
    /// `libstats.a`, whose one member `stats.o` defines `mean` and
    /// `stddev` and needs `sqrt`.
    Stats,
    /// `-lm`, the shared `libm`: defines `sqrt`.
    Math,
}

impl Input {
    const ALL: [Self; 3] = [Self::Main, Self::Stats, Self::Math];

    fn key(self) -> &'static str {
        match self {
            Self::Main => "main",
            Self::Stats => "stats",
            Self::Math => "m",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Main => "main.o",
            Self::Stats => "libstats.a",
            Self::Math => "-lm",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::Main => "object file",
            Self::Stats => "static archive",
            Self::Math => "shared library",
        }
    }

    fn class(self) -> &'static str {
        match self {
            Self::Main => "lf-c1",
            Self::Stats => "lf-c2",
            Self::Math => "lf-c4",
        }
    }
}

/// What the linker did with one input when it reached it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Took {
    /// Not on the command line.
    LeftOut,
    /// An object file: always taken.
    Whole,
    /// An archive's member, pulled in because it defines this symbol.
    Pulled(&'static str),
    /// A shared library, kept because it defines this symbol.
    Resolved(&'static str),
    /// A library that defined nothing wanted at that moment.
    Skipped,
}

/// One thing the linker complains of.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fault {
    /// A symbol needed and never defined, with who first needed it.
    Undefined {
        symbol: &'static str,
        file: &'static str,
        function: &'static str,
    },
    /// A symbol defined by two of the files taken.
    Duplicate {
        symbol: &'static str,
        first: &'static str,
        second: &'static str,
    },
}

impl Fault {
    /// The two lines `ld` prints for it, without the linker's own path
    /// and the offset into the section.
    fn lines(&self) -> [String; 2] {
        match self {
            Self::Undefined {
                symbol,
                file,
                function,
            } => [
                format!("ld: {file}: in function `{function}':"),
                format!("undefined reference to `{symbol}'"),
            ],
            Self::Duplicate {
                symbol,
                first,
                second,
            } => [
                format!("ld: {second}: in function `{symbol}':"),
                format!("multiple definition of `{symbol}'; {first}: first defined here"),
            ],
        }
    }

    /// The fault in one line, for the drawing.
    fn short(&self) -> String {
        match self {
            Self::Undefined { symbol, file, .. } => {
                format!("{file}: undefined reference to `{symbol}'")
            }
            Self::Duplicate { .. } => self.lines()[1].clone(),
        }
    }

    /// The fault in words, for the readout.
    fn told(&self) -> String {
        match self {
            Self::Undefined { symbol, file, .. } => {
                format!("{symbol} is needed by {file} and nothing after it defines it")
            }
            Self::Duplicate {
                symbol,
                first,
                second,
            } => format!("{symbol} is defined twice, by {first} and by {second}"),
        }
    }
}

/// The linker's two lists while it reads its inputs.
#[derive(Clone, Debug, Default)]
struct Table {
    /// Each symbol still needed, with the file and function that first
    /// needed it.
    undefined: Vec<(&'static str, &'static str, &'static str)>,
    /// Each symbol defined, and by which file.
    defined: Vec<(&'static str, &'static str)>,
    faults: Vec<Fault>,
}

impl Table {
    /// Takes an object file in: what it defines is defined, what it needs
    /// and nobody has defined yet is undefined.
    fn take(
        &mut self,
        file: &'static str,
        defines: &[&'static str],
        needs: &[(&'static str, &'static str)],
    ) {
        for &symbol in defines {
            if let Some(&(_, first)) = self.defined.iter().find(|(s, _)| *s == symbol) {
                self.faults.push(Fault::Duplicate {
                    symbol,
                    first,
                    second: file,
                });
            } else {
                self.defined.push((symbol, file));
                self.undefined.retain(|(s, ..)| *s != symbol);
            }
        }
        for &(symbol, function) in needs {
            let known = self.defined.iter().any(|(s, _)| *s == symbol)
                || self.undefined.iter().any(|(s, ..)| *s == symbol);
            if !known {
                self.undefined.push((symbol, file, function));
            }
        }
    }

    /// The first of `symbols` that is undefined now.
    fn wants(&self, symbols: &[&'static str]) -> Option<&'static str> {
        symbols
            .iter()
            .copied()
            .find(|symbol| self.undefined.iter().any(|(s, ..)| s == symbol))
    }

    /// A shared library answers for `symbol`.
    fn resolve(&mut self, symbol: &'static str, library: &'static str) {
        self.undefined.retain(|(s, ..)| *s != symbol);
        if !self.defined.iter().any(|(s, _)| *s == symbol) {
            self.defined.push((symbol, library));
        }
    }

    fn names(&self) -> Vec<&'static str> {
        self.undefined.iter().map(|(symbol, ..)| *symbol).collect()
    }
}

/// What one run of the linker over a command line came to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Scan {
    /// For each input of the line: what was done with it, and what was
    /// undefined once it had been read.
    stages: Vec<(Took, Vec<&'static str>)>,
    faults: Vec<Fault>,
}

/// Links as GNU `ld` does when Ubuntu's `cc` runs it (`--as-needed`):
/// once through the inputs from left to right, between the start-up file
/// that needs `main` and the C library that comes last. `own` is whether
/// `main.c` defines a `mean` of its own.
fn link(line: &[(Input, bool)], own: bool) -> Scan {
    const STATS: [&str; 2] = ["mean", "stddev"];
    let mut table = Table::default();
    table.take("Scrt1.o", &[], &[("main", "_start")]);
    let mut stages = Vec::new();
    for (input, on) in line {
        let took = if !on {
            Took::LeftOut
        } else {
            match input {
                Input::Main => {
                    let defines: &[&str] = if own { &["main", "mean"] } else { &["main"] };
                    table.take("main.o", defines, &[("stddev", "main"), ("printf", "main")]);
                    Took::Whole
                }
                Input::Stats => match table.wants(&STATS) {
                    Some(symbol) => {
                        table.take("libstats.a(stats.o)", &STATS, &[("sqrt", "stddev")]);
                        Took::Pulled(symbol)
                    }
                    None => Took::Skipped,
                },
                Input::Math => match table.wants(&["sqrt"]) {
                    Some(symbol) => {
                        table.resolve(symbol, "libm.so.6");
                        Took::Resolved(symbol)
                    }
                    None => Took::Skipped,
                },
            }
        };
        stages.push((took, table.names()));
    }
    // The C library closes every command line.
    table.resolve("printf", "libc.so.6");
    let mut faults = table.faults;
    faults.extend(
        table
            .undefined
            .iter()
            .map(|(symbol, file, function)| Fault::Undefined {
                symbol,
                file,
                function,
            }),
    );
    Scan { stages, faults }
}

/// A link line to arrange: which inputs are on it and in what order, read
/// by a model of the linker.
#[derive(Clone, Debug)]
pub struct Link {
    /// The inputs from left to right, each on the line or left out.
    line: Vec<(Input, bool)>,
    /// `main.c` defines a `mean` of its own.
    own: bool,
    /// Which place of the line the buttons act on.
    chosen: usize,
}

impl Link {
    /// `order` is the inputs from left to right (`main`, `stats`, `m`,
    /// separated by commas), `out` those left off the line, and `own`
    /// gives `main.c` its own `mean`.
    pub fn new(spec: &FigureSpec) -> Self {
        let mut line: Vec<(Input, bool)> = Vec::new();
        for key in listed(spec, "order", "main,stats,m") {
            if let Some(input) = Input::ALL.into_iter().find(|i| i.key() == key)
                && !line.iter().any(|(i, _)| *i == input)
            {
                line.push((input, true));
            }
        }
        for input in Input::ALL {
            if !line.iter().any(|(i, _)| *i == input) {
                line.push((input, true));
            }
        }
        let out = listed(spec, "out", "");
        for (input, on) in &mut line {
            *on = !out.contains(&input.key());
        }
        Self {
            line,
            own: spec.flag("own"),
            chosen: 0,
        }
    }

    fn scan(&self) -> Scan {
        link(&self.line, self.own)
    }

    /// The command as it would be typed.
    fn command(&self) -> String {
        let mut command = String::from("cc");
        for (input, on) in &self.line {
            if *on {
                command.push(' ');
                command.push_str(input.name());
            }
        }
        command.push_str(" -o app");
        command
    }

    fn inputs(&self) -> usize {
        self.line.iter().filter(|(_, on)| *on).count()
    }

    fn defines(&self, input: Input) -> &'static str {
        match (input, self.own) {
            (Input::Main, false) => "main",
            (Input::Main, true) => "main mean",
            (Input::Stats, _) => "mean stddev",
            (Input::Math, _) => "sqrt",
        }
    }
}

impl Figure for Link {
    fn size(&self) -> (u32, u32) {
        (400, 292)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let scan = self.scan();
        svg.text((200.0, 15.0), "lf-mid lf-mono lf-bold", &self.command());
        svg.text(
            (200.0, 31.0),
            "lf-mid lf-small lf-muted",
            "read once, left to right, after Scrt1.o, which needs main",
        );
        for (at, ((input, on), (took, undefined))) in self.line.iter().zip(&scan.stages).enumerate()
        {
            let x = 6.0 + at as f64 * 132.0;
            let mut class = if *on { input.class() } else { "lf-box" }.to_owned();
            if at == self.chosen {
                class.push_str(" lf-chosen");
            }
            let label = format!(
                "{}, {}, {}: select it",
                input.name(),
                input.kind(),
                if *on { "on the line" } else { "left out" }
            );
            svg.hit(&format!("in:{}", input.key()), &label, |s| {
                s.rect((x, 40.0, 124.0, 112.0), 6.0, &class);
                s.text((x + 8.0, 57.0), "lf-mono lf-bold", input.name());
                s.text((x + 8.0, 71.0), "lf-tiny lf-muted", input.kind());
                s.text((x + 8.0, 88.0), "lf-tiny lf-muted", "defines");
                s.text((x + 8.0, 101.0), "lf-mono lf-small", self.defines(*input));
                s.text((x + 8.0, 117.0), "lf-tiny lf-muted", "needs");
                let needs = match input {
                    Input::Main => "stddev printf",
                    Input::Stats => "sqrt",
                    Input::Math => "nothing here",
                };
                s.text((x + 8.0, 130.0), "lf-mono lf-small", needs);
                let (status, tone) = match took {
                    Took::LeftOut => ("left out".to_owned(), "lf-muted"),
                    Took::Whole => ("taken whole".to_owned(), "lf-good"),
                    Took::Pulled(symbol) => (format!("taken for {symbol}"), "lf-good"),
                    Took::Resolved(symbol) => (format!("kept for {symbol}"), "lf-good"),
                    Took::Skipped => ("passed over".to_owned(), "lf-warn"),
                };
                s.text(
                    (x + 8.0, 146.0),
                    &format!("lf-small lf-bold {tone}"),
                    &status,
                );
            });
            let after = if !*on {
                "–".to_owned()
            } else if undefined.is_empty() {
                "nothing".to_owned()
            } else {
                undefined.join(" ")
            };
            svg.text((x + 62.0, 186.0), "lf-mid lf-mono lf-small", &after);
        }
        svg.text(
            (200.0, 169.0),
            "lf-mid lf-small lf-muted",
            "still undefined after it:",
        );
        svg.text(
            (200.0, 204.0),
            "lf-mid lf-small lf-muted",
            "libc comes last and defines printf",
        );
        svg.line((8.0, 214.0), (392.0, 214.0), "lf-rule");
        if scan.faults.is_empty() {
            svg.text(
                (200.0, 236.0),
                "lf-mid lf-big lf-good",
                "It links: app is written",
            );
            svg.text(
                (200.0, 256.0),
                "lf-mid lf-small",
                "every symbol needed has exactly one definition",
            );
            svg.text(
                (200.0, 274.0),
                "lf-mid lf-small lf-muted",
                "at each start the loader will fetch libm.so.6 and libc.so.6",
            );
        } else {
            svg.text(
                (200.0, 234.0),
                "lf-mid lf-big lf-bad",
                &format!(
                    "The link fails: {}",
                    counted(scan.faults.len(), "error", "errors")
                ),
            );
            let mut y = 252.0;
            for fault in &scan.faults {
                svg.text((8.0, y), "lf-mono lf-small lf-bad", &fault.short());
                y += 14.0;
            }
            svg.text(
                (8.0, y),
                "lf-mono lf-small lf-muted",
                "collect2: error: ld returned 1 exit status",
            );
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let on = self.line.get(self.chosen).is_some_and(|(_, on)| *on);
        vec![
            button("left", "Move left", self.chosen > 0),
            button("right", "Move right", self.chosen + 1 < self.line.len()),
            button("drop", if on { "Leave out" } else { "Put back" }, true),
            toggle("own", "main.c defines its own mean()", self.own),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(key) = action.hit("in:")
            && let Some(at) = self.line.iter().position(|(i, _)| i.key() == key)
        {
            self.chosen = at;
        }
        match action.pressed() {
            Some("left") if self.chosen > 0 => {
                self.line.swap(self.chosen, self.chosen - 1);
                self.chosen -= 1;
            }
            Some("right") if self.chosen + 1 < self.line.len() => {
                self.line.swap(self.chosen, self.chosen + 1);
                self.chosen += 1;
            }
            Some("drop") => {
                if let Some((_, on)) = self.line.get_mut(self.chosen) {
                    *on = !*on;
                }
            }
            Some("own") => self.own = !self.own,
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let scan = self.scan();
        let chosen = self
            .line
            .get(self.chosen)
            .map_or("nothing", |(input, _)| input.name());
        let outcome = if scan.faults.is_empty() {
            "it links, and app is written".to_owned()
        } else {
            let told: Vec<String> = scan.faults.iter().map(Fault::told).collect();
            format!(
                "the link fails with {}: {}",
                counted(scan.faults.len(), "error", "errors"),
                told.join("; ")
            )
        };
        format!(
            "The command is {}: {outcome}. The buttons act on {chosen}.",
            self.command()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        let scan = self.scan();
        let named = |wanted: fn(&Fault) -> Option<&'static str>| {
            let symbols: Vec<&str> = scan.faults.iter().filter_map(wanted).collect();
            if symbols.is_empty() {
                "none".to_owned()
            } else {
                symbols.join("+")
            }
        };
        all_wanted(goal, |key, want| match key {
            "linked" => (want == "1") == scan.faults.is_empty(),
            "inputs" => want.parse() == Ok(self.inputs()),
            "own" => (want == "1") == self.own,
            "undefined" => {
                want == named(|fault| match fault {
                    Fault::Undefined { symbol, .. } => Some(symbol),
                    Fault::Duplicate { .. } => None,
                })
            }
            "duplicate" => {
                want == named(|fault| match fault {
                    Fault::Duplicate { symbol, .. } => Some(symbol),
                    Fault::Undefined { .. } => None,
                })
            }
            "order" => {
                let keys: Vec<&str> = self
                    .line
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(input, _)| input.key())
                    .collect();
                want == keys.join(",")
            }
            _ => false,
        })
    }
}

// An array and two pointers.

/// Where the array starts, and how many `int`s of 4 bytes it has.
const ARRAY_AT: i64 = 0x1000;
const ARRAY_LEN: i64 = 5;
const INT_BYTES: i64 = 4;

/// The statements on offer. Those from [`FIRST_WITH_Q`] on name `q`.
const STATEMENTS: [&str; 7] = [
    "p++",
    "p--",
    "*p = 9",
    "q = &a[3]",
    "q++",
    "*q = *p",
    "p = q",
];
const FIRST_WITH_Q: usize = 3;

/// The address of element `index` of the array (5 is one past the end).
fn address(index: i64) -> String {
    format!("{:#06x}", ARRAY_AT + INT_BYTES * index)
}

/// What a pointer at `index` points at, in C.
fn target(index: i64) -> String {
    if index == ARRAY_LEN {
        format!("a + {ARRAY_LEN}, one past the end")
    } else {
        format!("&a[{index}]")
    }
}

/// `int a[5]` and two pointers into it, moved and written through one C
/// statement at a time. A statement whose behaviour C leaves undefined is
/// named and not run.
#[derive(Clone, Debug)]
pub struct Pointers {
    a: [i32; 5],
    /// The element `p` points at; 5 is one past the end.
    p: i64,
    /// The same for `q`, which starts with no value unless the spec gives
    /// one.
    q: Option<i64>,
    /// As the figure started, for "Start again".
    start: (i64, Option<i64>),
    /// Which of [`STATEMENTS`] is picked.
    statement: usize,
    /// The last statement run, and what it did or why it was refused.
    last: Option<(usize, Result<String, String>)>,
    /// The element the last statement wrote.
    written: Option<usize>,
    /// Whether a statement naming `q` has been tried.
    used_q: bool,
    /// How many statements were refused as undefined.
    faults: usize,
}

impl Pointers {
    const START: [i32; 5] = [3, 1, 4, 1, 5];

    /// `p` and `q` are the elements the pointers start at (0 to 5; `q`
    /// has no value when it is not given).
    pub fn new(spec: &FigureSpec) -> Self {
        let p = spec.whole("p", 0).clamp(0, ARRAY_LEN);
        let q = Some(spec.whole("q", -1)).filter(|q| (0..=ARRAY_LEN).contains(q));
        Self {
            a: Self::START,
            p,
            q,
            start: (p, q),
            statement: 0,
            last: None,
            written: None,
            used_q: false,
            faults: 0,
        }
    }

    fn reset(&mut self) {
        let statement = self.statement;
        *self = Self {
            a: Self::START,
            p: self.start.0,
            q: self.start.1,
            start: self.start,
            statement,
            last: None,
            written: None,
            used_q: false,
            faults: 0,
        };
    }

    /// The element a pointer at `index` may be read or written through.
    fn element(index: i64) -> Option<usize> {
        usize::try_from(index)
            .ok()
            .filter(|_| (0..ARRAY_LEN).contains(&index))
    }

    /// Runs the picked statement, or refuses it and says why.
    fn run(&mut self) {
        let statement = self.statement;
        self.written = None;
        let outcome = self.apply(statement);
        if statement >= FIRST_WITH_Q {
            self.used_q = true;
        }
        if outcome.is_err() {
            self.faults += 1;
        }
        self.last = Some((statement, outcome));
    }

    /// What C says of statement `statement` in this state: `Ok` with what
    /// it did, or `Err` with the rule it would break.
    fn apply(&mut self, statement: usize) -> Result<String, String> {
        const UNSET: &str = "q was never given a value, so reading it is undefined";
        match statement {
            0 => {
                if self.p >= ARRAY_LEN {
                    return Err("p is already one past the end: no address lies beyond".to_owned());
                }
                self.p += 1;
                Ok(format!(
                    "p moved one int, 4 bytes, from {} to {}",
                    address(self.p - 1),
                    address(self.p)
                ))
            }
            1 => {
                if self.p <= 0 {
                    return Err("p is at the start of a: no address lies before it".to_owned());
                }
                self.p -= 1;
                Ok(format!(
                    "p moved back one int, from {} to {}",
                    address(self.p + 1),
                    address(self.p)
                ))
            }
            2 => {
                let Some(at) = Self::element(self.p) else {
                    return Err(
                        "p is one past the end: it may be held, not written through".to_owned()
                    );
                };
                self.a[at] = 9;
                self.written = Some(at);
                Ok(format!("wrote 9 at {}, which is a[{at}]", address(self.p)))
            }
            3 => {
                self.q = Some(3);
                Ok(format!("q now holds {}, the address of a[3]", address(3)))
            }
            4 => {
                let q = self.q.ok_or_else(|| UNSET.to_owned())?;
                if q >= ARRAY_LEN {
                    return Err("q is already one past the end: no address lies beyond".to_owned());
                }
                self.q = Some(q + 1);
                Ok(format!(
                    "q moved one int, 4 bytes, from {} to {}",
                    address(q),
                    address(q + 1)
                ))
            }
            5 => {
                let q = self.q.ok_or_else(|| UNSET.to_owned())?;
                let Some(to) = Self::element(q) else {
                    return Err("q is one past the end: writing there is out of bounds".to_owned());
                };
                let Some(from) = Self::element(self.p) else {
                    return Err("p is one past the end: reading there is out of bounds".to_owned());
                };
                self.a[to] = self.a[from];
                self.written = Some(to);
                Ok(format!(
                    "read {} from a[{from}] and wrote it to a[{to}]",
                    self.a[from]
                ))
            }
            _ => {
                let q = self.q.ok_or_else(|| UNSET.to_owned())?;
                self.p = q;
                Ok(format!("p now holds what q holds, {}", address(q)))
            }
        }
    }

    /// What `*p`, `p[1]` and `q - p` are now.
    fn derived(&self) -> Vec<String> {
        let mut parts = Vec::new();
        match Self::element(self.p) {
            Some(at) => parts.push(format!("*p is {}", self.a[at])),
            None => parts.push("*p is out of bounds".to_owned()),
        }
        if let Some(next) = Self::element(self.p + 1) {
            parts.push(format!("p[1] is {}", self.a[next]));
        }
        match self.q {
            Some(q) => {
                let apart = q - self.p;
                parts.push(format!(
                    "q − p is {} ({} bytes)",
                    signed(apart),
                    signed(apart * INT_BYTES)
                ));
            }
            None => parts.push("q − p: q has no value".to_owned()),
        }
        parts
    }
}

/// A number with a real minus sign.
fn signed(value: i64) -> String {
    value.to_string().replace('-', "−")
}

impl Figure for Pointers {
    fn size(&self) -> (u32, u32) {
        (400, 266)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (left, cell) = (8.0, 64.0);
        svg.text(
            (left, 13.0),
            "lf-small lf-muted",
            "int a[5]: five ints of 4 bytes, side by side",
        );
        for slot in 0..=ARRAY_LEN {
            let x = left + slot as f64 * cell;
            let middle = x + cell / 2.0;
            if let Some(at) = Self::element(slot) {
                svg.text(
                    (middle, 30.0),
                    "lf-mid lf-mono lf-small",
                    &format!("a[{at}]"),
                );
                let class = if self.written == Some(at) {
                    "lf-c1 lf-flash"
                } else {
                    "lf-c1"
                };
                svg.rect((x + 2.0, 36.0, cell - 4.0, 44.0), 5.0, class);
                svg.text((middle, 66.0), "lf-mid lf-digit", &self.a[at].to_string());
            } else {
                svg.text((middle, 30.0), "lf-mid lf-mono lf-small lf-muted", "a + 5");
                svg.rect((x + 2.0, 36.0, cell - 4.0, 44.0), 5.0, "lf-soft");
                svg.text((middle, 55.0), "lf-mid lf-tiny lf-muted", "one past");
                svg.text((middle, 68.0), "lf-mid lf-tiny lf-muted", "the end");
            }
            svg.text(
                (middle, 95.0),
                "lf-mid lf-mono lf-small lf-muted",
                &address(slot),
            );
        }
        // The two pointers: variables of their own, each holding an address.
        for (name, holds, x, tone, line, lean) in [
            (
                "p",
                Some(self.p),
                8.0,
                "lf-fill-accent",
                "lf-accent-line",
                -9.0,
            ),
            ("q", self.q, 208.0, "lf-c5", "lf-line", 9.0),
        ] {
            svg.rect((x, 150.0, 184.0, 46.0), 6.0, tone);
            svg.text(
                (x + 10.0, 168.0),
                "lf-mono lf-small lf-bold",
                &format!("int *{name}"),
            );
            svg.text(
                (x + 174.0, 168.0),
                "lf-end lf-tiny lf-muted",
                "a variable of 8 bytes",
            );
            match holds {
                Some(index) => {
                    let holds = if index == ARRAY_LEN {
                        format!("{}: one past the end", address(index))
                    } else {
                        format!("{} = {}", address(index), target(index))
                    };
                    svg.text((x + 10.0, 187.0), "lf-mono lf-small", &holds);
                    let tip = left + index as f64 * cell + cell / 2.0 + lean;
                    svg.arrow((x + 92.0, 150.0), (tip, 101.0), line);
                }
                None => {
                    svg.text(
                        (x + 10.0, 187.0),
                        "lf-small lf-warn",
                        "no value yet: garbage",
                    );
                }
            }
        }
        svg.text(
            (200.0, 216.0),
            "lf-mid lf-mono lf-small",
            &self.derived().join("   "),
        );
        match &self.last {
            None => {
                svg.text(
                    (200.0, 240.0),
                    "lf-mid lf-small lf-muted",
                    "pick a statement and run it",
                );
            }
            Some((statement, Ok(did))) => {
                svg.text(
                    (200.0, 238.0),
                    "lf-mid lf-small lf-bold lf-good",
                    &format!("{} ran", STATEMENTS[*statement]),
                );
                svg.text((200.0, 255.0), "lf-mid lf-small", did);
            }
            Some((statement, Err(why))) => {
                svg.text(
                    (200.0, 238.0),
                    "lf-mid lf-small lf-bold lf-bad",
                    &format!(
                        "{} is undefined behaviour here: not run",
                        STATEMENTS[*statement]
                    ),
                );
                svg.text((200.0, 255.0), "lf-mid lf-small lf-bad", why);
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            pick("statement", "Statement", &STATEMENTS, self.statement),
            button("do", "Run it", true),
            button("reset", "Start again", self.last.is_some()),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(statement) = action.picked("statement") {
            self.statement = statement.min(STATEMENTS.len() - 1);
        }
        match action.pressed() {
            Some("do") => self.run(),
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let values: Vec<String> = self.a.iter().map(ToString::to_string).collect();
        let q = self.q.map_or_else(
            || "q has no value yet".to_owned(),
            |q| format!("q holds {}, which is {}", address(q), target(q)),
        );
        let last = match &self.last {
            None => "No statement has run yet".to_owned(),
            Some((statement, Ok(did))) => format!("Last, {} ran: {did}", STATEMENTS[*statement]),
            Some((statement, Err(why))) => format!(
                "Last, {} was refused as undefined behaviour: {why}",
                STATEMENTS[*statement]
            ),
        };
        format!(
            "The array holds {}; p holds {}, which is {}, and {q}; {}. {last}.",
            values.join(", "),
            address(self.p),
            target(self.p),
            self.derived().join(", ")
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "p" => want.parse() == Ok(self.p),
            "q" => match self.q {
                Some(q) => want.parse() == Ok(q),
                None => want == "unset",
            },
            "diff" => self.q.is_some_and(|q| want.parse() == Ok(q - self.p)),
            "onlyp" => (want == "1") != self.used_q,
            "faults" => want.parse() == Ok(self.faults),
            _ => key
                .strip_prefix('a')
                .and_then(|at| at.parse::<usize>().ok())
                .and_then(|at| self.a.get(at))
                .is_some_and(|value| want.parse() == Ok(*value)),
        })
    }
}

// A string copied into eight bytes.

/// The names on offer, from one that fits to one that is far too long.
const NAMES: [&str; 6] = [
    "Ken",
    "Dennis",
    "Ritchie",
    "Thompson",
    "Kernighan",
    "Stroustrup",
];

/// `struct user { char name[8]; int uid; }`: the bytes of `name`, the
/// bytes of the whole struct, and what `uid` starts as.
const NAME_ROOM: usize = 8;
const STRUCT_BYTES: usize = 12;
const UID: u32 = 1000;

/// The call that copies the name in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    /// `strcpy(u.name, s)`: every byte of `s` and its NUL, whatever the room.
    Strcpy,
    /// `strncpy(u.name, s, 8)`: exactly 8 bytes, padded with NULs when
    /// `s` is shorter, and with no NUL when it is not.
    Strncpy,
    /// `snprintf(u.name, 8, "%s", s)`: at most 7 bytes and always a NUL.
    Snprintf,
}

impl How {
    const ALL: [Self; 3] = [Self::Strcpy, Self::Strncpy, Self::Snprintf];

    fn key(self) -> &'static str {
        match self {
            Self::Strcpy => "strcpy",
            Self::Strncpy => "strncpy",
            Self::Snprintf => "snprintf",
        }
    }

    /// The call as it is written in C.
    fn call(self, name: &str) -> String {
        match self {
            Self::Strcpy => format!("strcpy(u.name, \"{name}\");"),
            Self::Strncpy => format!("strncpy(u.name, \"{name}\", 8);"),
            Self::Snprintf => format!("snprintf(u.name, 8, \"%s\", \"{name}\");"),
        }
    }
}

/// The struct as a fresh one starts: `name` all zero, `uid` 1 000 with
/// its low byte first.
fn fresh() -> [u8; STRUCT_BYTES] {
    let mut bytes = [0; STRUCT_BYTES];
    bytes[NAME_ROOM..].copy_from_slice(&UID.to_le_bytes());
    bytes
}

/// The struct after `how` copied `name` into a fresh one, and which of
/// its bytes the call wrote.
fn copied(name: &str, how: How) -> ([u8; STRUCT_BYTES], [bool; STRUCT_BYTES]) {
    let source = name.as_bytes();
    let mut bytes = fresh();
    let mut wrote = [false; STRUCT_BYTES];
    let mut put = |at: usize, byte: u8| {
        // Names longer than the whole struct are not on offer.
        if at < STRUCT_BYTES {
            bytes[at] = byte;
            wrote[at] = true;
        }
    };
    match how {
        How::Strcpy => {
            for (at, byte) in source.iter().enumerate() {
                put(at, *byte);
            }
            put(source.len(), 0);
        }
        How::Strncpy => {
            for at in 0..NAME_ROOM {
                put(at, source.get(at).copied().unwrap_or(0));
            }
        }
        How::Snprintf => {
            let kept = source.len().min(NAME_ROOM - 1);
            for (at, byte) in source[..kept].iter().enumerate() {
                put(at, *byte);
            }
            put(kept, 0);
        }
    }
    (bytes, wrote)
}

/// What `strlen` returns for a string starting at byte 0: the bytes it
/// walks before the first zero, wherever that is.
fn strlen(bytes: &[u8]) -> usize {
    bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())
}

/// A name copied into `char name[8]`, with an `int` straight after it.
#[derive(Clone, Debug)]
pub struct Strings {
    /// Which of [`NAMES`].
    name: usize,
    how: How,
    /// Built as Ubuntu's gcc builds with `-O2`: `strcpy` is checked
    /// against the size of `name` and the program killed instead.
    fortified: bool,
}

impl Strings {
    /// `name` is which name (0 to 5), `how` is `strcpy`, `strncpy` or
    /// `snprintf`, and `fortified` switches the checked build on.
    pub fn new(spec: &FigureSpec) -> Self {
        let name = usize::try_from(spec.whole("name", 0))
            .unwrap_or(0)
            .min(NAMES.len() - 1);
        let how = How::ALL
            .into_iter()
            .find(|h| h.key() == spec.text("how", "strcpy"))
            .unwrap_or(How::Strcpy);
        Self {
            name,
            how,
            fortified: spec.flag("fortified"),
        }
    }

    fn source(&self) -> &'static str {
        NAMES[self.name]
    }

    /// Whether the checked `strcpy` ends the program: it does when the
    /// name and its NUL do not fit.
    fn killed(&self) -> bool {
        self.fortified && self.how == How::Strcpy && self.source().len() >= NAME_ROOM
    }

    /// The struct's bytes now, and which of them the call wrote.
    fn bytes(&self) -> ([u8; STRUCT_BYTES], [bool; STRUCT_BYTES]) {
        if self.killed() {
            (fresh(), [false; STRUCT_BYTES])
        } else {
            copied(self.source(), self.how)
        }
    }

    fn uid(&self) -> u32 {
        let (bytes, _) = self.bytes();
        u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]])
    }

    fn length(&self) -> usize {
        strlen(&self.bytes().0)
    }

    /// How many bytes the call wrote after the end of `name`.
    fn spilled(&self) -> usize {
        self.bytes().1[NAME_ROOM..].iter().filter(|w| **w).count()
    }

    /// What the call did, in a line.
    fn told(&self) -> String {
        let letters = self.source().len();
        match self.how {
            How::Strcpy => {
                let spilled = self.spilled();
                if spilled == 0 {
                    format!(
                        "{} and the \\0: {} bytes into 8, it fits",
                        counted(letters, "letter", "letters"),
                        letters + 1
                    )
                } else {
                    format!(
                        "{letters} letters and the \\0: {} bytes into 8, {spilled} past the end",
                        letters + 1
                    )
                }
            }
            How::Strncpy => {
                if letters < NAME_ROOM {
                    format!("{letters} letters, then \\0 up to the 8th byte")
                } else {
                    "8 bytes copied and no \\0 written: this is not a string".to_owned()
                }
            }
            How::Snprintf => {
                if letters < NAME_ROOM {
                    format!("{letters} letters and the \\0; it returned {letters}")
                } else {
                    format!(
                        "cut to 7 letters and the \\0; it returned {letters}, the length wanted"
                    )
                }
            }
        }
    }
}

impl Figure for Strings {
    fn size(&self) -> (u32, u32) {
        (400, 214)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let (bytes, wrote) = self.bytes();
        let length = self.length();
        let (left, cell) = (8.0, 32.0);
        svg.text(
            (200.0, 13.0),
            "lf-mid lf-mono lf-small lf-muted",
            "struct user { char name[8]; int uid; } u;",
        );
        svg.text(
            (200.0, 31.0),
            "lf-mid lf-mono lf-bold",
            &self.how.call(self.source()),
        );
        // What each run of bytes is.
        for (label, first, count) in [("name: 8 bytes", 0.0, 8.0), ("uid: 4 bytes", 8.0, 4.0)] {
            let (x1, x2) = (
                left + first * cell + 3.0,
                left + (first + count) * cell - 3.0,
            );
            svg.text(((x1 + x2) / 2.0, 47.0), "lf-mid lf-small lf-muted", label);
            svg.path(&format!("M{x1} 57 v-5 H{x2} v5"), "lf-none lf-line lf-thin");
        }
        for (at, byte) in bytes.iter().enumerate() {
            let x = left + at as f64 * cell;
            let in_name = at < NAME_ROOM;
            let stops = at == length;
            let class = if stops {
                "lf-on"
            } else if !in_name && wrote[at] {
                "lf-fill-bad"
            } else if !in_name {
                "lf-c4"
            } else if *byte == 0 {
                "lf-box"
            } else {
                "lf-c1"
            };
            svg.rect((x + 1.5, 60.0, cell - 3.0, 44.0), 4.0, class);
            let shown = if *byte == 0 {
                "\\0".to_owned()
            } else if (in_name || wrote[at]) && byte.is_ascii_graphic() {
                char::from(*byte).to_string()
            } else {
                String::new()
            };
            let ink = if stops { " lf-on-ink" } else { "" };
            svg.text(
                (x + cell / 2.0, 79.0),
                &format!("lf-mid lf-mono lf-bold{ink}"),
                &shown,
            );
            svg.text(
                (x + cell / 2.0, 97.0),
                &format!("lf-mid lf-mono lf-tiny{ink}"),
                &format!("{byte:02x}"),
            );
            svg.text(
                (x + cell / 2.0, 116.0),
                "lf-mid lf-tiny lf-muted",
                &at.to_string(),
            );
        }
        // strlen walks from byte 0 to the first zero byte.
        let stop = left + length as f64 * cell + cell / 2.0;
        let overran = length >= NAME_ROOM;
        if self.killed() {
            svg.text(
                (200.0, 140.0),
                "lf-mid lf-small lf-bad",
                "the check ended the program before a byte was copied: status 134",
            );
        } else {
            svg.arrow(
                (left + 2.0, 128.0),
                (stop, 128.0),
                if overran { "lf-bad-line" } else { "lf-line" },
            );
            svg.text(
                (200.0, 146.0),
                if overran {
                    "lf-mid lf-small lf-bad"
                } else {
                    "lf-mid lf-small"
                },
                &if overran {
                    format!("strlen(u.name) is {length}: it ran past name to a zero byte in uid")
                } else {
                    format!("strlen(u.name) is {length}: it walks to the first zero byte")
                },
            );
        }
        let uid = self.uid();
        let hex: Vec<String> = bytes[NAME_ROOM..]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        svg.text(
            (200.0, 172.0),
            if uid == UID {
                "lf-mid lf-big"
            } else {
                "lf-mid lf-big lf-bad"
            },
            &format!(
                "uid is {}{}",
                grouped(u128::from(uid)),
                if uid == UID {
                    ""
                } else {
                    ", and was 1\u{202f}000"
                }
            ),
        );
        svg.text(
            (200.0, 189.0),
            "lf-mid lf-small lf-muted",
            &format!("its bytes {}, low byte first", hex.join(" ")),
        );
        if self.killed() {
            svg.text(
                (200.0, 206.0),
                "lf-mid lf-mono lf-small lf-bad",
                "*** buffer overflow detected ***: terminated",
            );
        } else {
            svg.text((200.0, 206.0), "lf-mid lf-small", &self.told());
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        let how = How::ALL.iter().position(|h| *h == self.how).unwrap_or(0);
        vec![
            pick("name", "The name", &NAMES, self.name),
            pick(
                "how",
                "Copied with",
                &["strcpy", "strncpy", "snprintf"],
                how,
            ),
            toggle(
                "fortified",
                "Built with -O2 on Ubuntu: strcpy is checked",
                self.fortified,
            ),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(name) = action.picked("name") {
            self.name = name.min(NAMES.len() - 1);
        }
        if let Some(how) = action.picked("how") {
            self.how = How::ALL[how.min(How::ALL.len() - 1)];
        }
        if action.pressed() == Some("fortified") {
            self.fortified = !self.fortified;
        }
    }

    fn readout(&self) -> String {
        let uid = self.uid();
        let changed = if uid == UID {
            "uid is still 1\u{202f}000".to_owned()
        } else {
            format!(
                "uid, which was 1\u{202f}000, now reads {}",
                grouped(u128::from(uid))
            )
        };
        if self.killed() {
            return format!(
                "{} was stopped by the check before it wrote a byte: the program ends with \"buffer overflow detected\" and status 134, and {changed}.",
                self.how.call(self.source())
            );
        }
        format!(
            "After {} ({}), strlen(u.name) is {}, and {changed}.",
            self.how.call(self.source()),
            self.told(),
            self.length()
        )
    }

    fn reached(&self, goal: &str) -> bool {
        all_wanted(goal, |key, want| match key {
            "uid" => want.parse() == Ok(self.uid()),
            "strlen" => want.parse() == Ok(self.length()),
            "letters" => want.parse() == Ok(self.source().len()),
            "spilled" => want.parse() == Ok(self.spilled()),
            "how" => want == self.how.key(),
            "killed" => (want == "1") == self.killed(),
            "terminated" => (want == "1") == (self.length() < NAME_ROOM),
            _ => false,
        })
    }
}

// A Makefile's graph.

/// A file of the small project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum File {
    MainC,
    StatsH,
    StatsC,
    MainO,
    StatsO,
    App,
}

impl File {
    const ALL: [Self; 6] = [
        Self::MainC,
        Self::StatsH,
        Self::StatsC,
        Self::MainO,
        Self::StatsO,
        Self::App,
    ];
    /// The targets, in the order `make` reaches their recipes.
    const TARGETS: [Self; 3] = [Self::MainO, Self::StatsO, Self::App];

    fn at(self) -> usize {
        Self::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    fn name(self) -> &'static str {
        match self {
            Self::MainC => "main.c",
            Self::StatsH => "stats.h",
            Self::StatsC => "stats.c",
            Self::MainO => "main.o",
            Self::StatsO => "stats.o",
            Self::App => "app",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::MainC => "mainc",
            Self::StatsH => "statsh",
            Self::StatsC => "statsc",
            Self::MainO => "maino",
            Self::StatsO => "statso",
            Self::App => "app",
        }
    }

    fn kind(self) -> &'static str {
        match self {
            Self::MainC | Self::StatsC => "source",
            Self::StatsH => "header",
            Self::MainO | Self::StatsO => "object",
            Self::App => "program",
        }
    }

    fn is_target(self) -> bool {
        Self::TARGETS.contains(&self)
    }

    /// The line `make` prints and runs to build it.
    fn recipe(self) -> &'static str {
        match self {
            Self::MainO => "cc -O2 -g -Wall -c main.c",
            Self::StatsO => "cc -O2 -g -Wall -c stats.c",
            Self::App => "cc main.o stats.o -lm -o app",
            _ => "",
        }
    }

    /// What the file is really built from.
    fn made_from(self) -> &'static [Self] {
        match self {
            Self::MainO => &[Self::MainC, Self::StatsH],
            Self::StatsO => &[Self::StatsC, Self::StatsH],
            Self::App => &[Self::MainO, Self::StatsO],
            _ => &[],
        }
    }

    /// The left edge and the top of its box.
    fn place(self) -> (f64, f64) {
        match self {
            Self::MainC => (8.0, 176.0),
            Self::StatsH => (140.0, 176.0),
            Self::StatsC => (272.0, 176.0),
            Self::MainO => (44.0, 92.0),
            Self::StatsO => (236.0, 92.0),
            Self::App => (140.0, 8.0),
        }
    }
}

/// A time of the figure's clock: minutes after ten.
fn clock(minutes: u32) -> String {
    format!("{}:{:02}", 10 + minutes / 60, minutes % 60)
}

/// What one run of `make` did.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Run {
    /// The command typed.
    command: &'static str,
    /// What it printed.
    lines: Vec<String>,
    compiled: usize,
    linked: bool,
}

/// The project's files with the time each was last written, and a `make`
/// that applies the timestamp rule to them.
#[derive(Clone, Debug)]
pub struct Make {
    /// When each of [`File::ALL`] was last written, in minutes after ten;
    /// `None` for a target that does not exist.
    written: [Option<u32>; 6],
    now: u32,
    /// Whether `main.o`'s rule lists `stats.h`.
    header: bool,
    /// The last `make` or `make clean`.
    last: Option<Run>,
    /// The files the last action wrote.
    fresh: Vec<File>,
    /// As the figure started, for "Start again".
    start: (bool, bool),
}

impl Make {
    /// `unbuilt` starts with no object files and no program; `forgot`
    /// starts with `stats.h` missing from `main.o`'s rule.
    pub fn new(spec: &FigureSpec) -> Self {
        let (unbuilt, forgot) = (spec.flag("unbuilt"), spec.flag("forgot"));
        let mut me = Self {
            written: [None; 6],
            now: 0,
            header: !forgot,
            last: None,
            fresh: Vec::new(),
            start: (unbuilt, forgot),
        };
        me.reset();
        me
    }

    fn reset(&mut self) {
        let (unbuilt, forgot) = self.start;
        // The sources were written at 10:00, 10:01 and 10:02, and the
        // first build ran straight after.
        self.written = [Some(0), Some(1), Some(2), None, None, None];
        self.now = 2;
        self.header = true;
        if !unbuilt {
            self.make();
        }
        self.header = !forgot;
        self.last = None;
        self.fresh.clear();
    }

    fn time(&self, file: File) -> Option<u32> {
        self.written[file.at()]
    }

    /// The prerequisites the Makefile lists for `target`.
    fn listed(&self, target: File) -> Vec<File> {
        target
            .made_from()
            .iter()
            .copied()
            .filter(|file| self.header || !(target == File::MainO && *file == File::StatsH))
            .collect()
    }

    /// The listed prerequisite that makes `target` out of date, if any:
    /// the newest of those written after it.
    fn newer(&self, target: File) -> Option<File> {
        let built = self.time(target)?;
        self.listed(target)
            .into_iter()
            .filter(|file| self.time(*file).is_some_and(|t| t > built))
            .max_by_key(|file| self.time(*file))
    }

    /// The timestamp rule: the target does not exist, or a prerequisite
    /// is newer.
    fn out_of_date(&self, target: File) -> bool {
        self.time(target).is_none() || self.newer(target).is_some()
    }

    fn write(&mut self, file: File) {
        self.now += 1;
        self.written[file.at()] = Some(self.now);
        self.fresh.push(file);
    }

    /// Runs `make`: each target in turn, its prerequisites first.
    fn make(&mut self) {
        self.fresh.clear();
        let mut run = Run {
            command: "make",
            lines: Vec::new(),
            compiled: 0,
            linked: false,
        };
        for target in File::TARGETS {
            if self.out_of_date(target) {
                self.write(target);
                run.lines.push(target.recipe().to_owned());
                if target == File::App {
                    run.linked = true;
                } else {
                    run.compiled += 1;
                }
            }
        }
        if run.lines.is_empty() {
            run.lines.push("make: 'app' is up to date.".to_owned());
        }
        self.last = Some(run);
    }

    fn clean(&mut self) {
        self.fresh.clear();
        for target in File::TARGETS {
            self.written[target.at()] = None;
        }
        self.last = Some(Run {
            command: "make clean",
            lines: vec!["rm -f app main.o stats.o".to_owned()],
            compiled: 0,
            linked: false,
        });
    }

    /// The targets `make` would rebuild now, in order (`make -n`).
    fn plan(&self) -> Vec<File> {
        let mut trial = self.clone();
        trial.make();
        trial.fresh
    }

    /// An object that `make` calls up to date although a file it was
    /// really built from has changed since.
    fn stale(&self) -> Option<File> {
        [File::MainO, File::StatsO].into_iter().find(|object| {
            let Some(built) = self.time(*object) else {
                return false;
            };
            !self.out_of_date(*object)
                && object
                    .made_from()
                    .iter()
                    .any(|file| self.time(*file).is_some_and(|t| t > built))
        })
    }

    /// What a target's box says under its time.
    fn status(&self, target: File, plan: &[File]) -> (String, &'static str) {
        if self.time(target).is_none() {
            ("does not exist".to_owned(), "lf-bad")
        } else if let Some(newer) = self.newer(target) {
            (format!("older than {}", newer.name()), "lf-bad")
        } else if plan.contains(&target) {
            ("must be linked again".to_owned(), "lf-bad")
        } else if self.stale() == Some(target) {
            ("stale: old stats.h".to_owned(), "lf-warn")
        } else {
            ("up to date".to_owned(), "lf-good")
        }
    }
}

impl Figure for Make {
    fn size(&self) -> (u32, u32) {
        (400, 318)
    }

    fn draw(&self) -> String {
        let mut svg = Svg::new();
        let plan = self.plan();
        let (width, height) = (120.0, 50.0);
        svg.text((8.0, 20.0), "lf-small lf-muted", "an arrow reads");
        svg.text((8.0, 34.0), "lf-small lf-muted", "\"goes into\"");
        // The arrows: from each prerequisite up into what it makes.
        for (from, to, start, end) in [
            (File::MainC, File::MainO, 68.0, 84.0),
            (File::StatsH, File::MainO, 180.0, 134.0),
            (File::StatsH, File::StatsO, 220.0, 266.0),
            (File::StatsC, File::StatsO, 332.0, 316.0),
            (File::MainO, File::App, 124.0, 176.0),
            (File::StatsO, File::App, 276.0, 224.0),
        ] {
            let (y1, y2) = (from.place().1, to.place().1 + height);
            if !self.listed(to).contains(&from) {
                // Really a prerequisite, but the rule does not say so.
                svg.line((start, y1), (end, y2), "lf-line lf-thin lf-dash");
                svg.text(
                    ((start + end) / 2.0 + 10.0, (y1 + y2) / 2.0 + 4.0),
                    "lf-tiny lf-warn",
                    "not listed",
                );
                continue;
            }
            let newer = match (self.time(from), self.time(to)) {
                (Some(source), Some(built)) => source > built,
                _ => false,
            };
            svg.arrow(
                (start, y1),
                (end, y2),
                if newer { "lf-bad-line" } else { "lf-line" },
            );
        }
        for file in File::ALL {
            let (x, y) = file.place();
            let fresh = self.fresh.contains(&file);
            let exists = self.time(file).is_some();
            let mut class = match (file.is_target(), exists) {
                (false, _) => "lf-c1",
                (true, true) => "lf-c2",
                (true, false) => "lf-box",
            }
            .to_owned();
            if fresh {
                class.push_str(" lf-flash");
            }
            let label = if file.is_target() {
                format!("{}: delete it", file.name())
            } else {
                format!("{}: edit and save it", file.name())
            };
            svg.hit(&format!("file:{}", file.key()), &label, |s| {
                s.rect((x, y, width, height), 6.0, &class);
                s.text((x + 8.0, y + 17.0), "lf-mono lf-bold", file.name());
                let when = self.time(file).map_or_else(|| "missing".to_owned(), clock);
                s.text(
                    (x + 8.0, y + 32.0),
                    "lf-small",
                    &format!("{} · {when}", file.kind()),
                );
                let (status, tone) = if file.is_target() {
                    self.status(file, &plan)
                } else if fresh {
                    ("just saved".to_owned(), "lf-accent")
                } else {
                    (String::new(), "lf-muted")
                };
                if !status.is_empty() {
                    s.text((x + 8.0, y + 45.0), &format!("lf-tiny {tone}"), &status);
                }
            });
        }
        svg.text(
            (200.0, 243.0),
            "lf-mid lf-small lf-muted",
            &format!(
                "it is {}: press a source to edit it, a built file to delete it",
                clock(self.now)
            ),
        );
        svg.line((8.0, 251.0), (392.0, 251.0), "lf-rule");
        match &self.last {
            None => {
                svg.text(
                    (8.0, 268.0),
                    "lf-mono lf-small lf-muted",
                    "no command has been run yet",
                );
            }
            Some(run) => {
                svg.text(
                    (8.0, 268.0),
                    "lf-mono lf-small lf-muted",
                    &format!("$ {}", run.command),
                );
                for (at, line) in run.lines.iter().enumerate() {
                    svg.text((8.0, 283.0 + at as f64 * 14.0), "lf-mono lf-small", line);
                }
            }
        }
        svg.done()
    }

    fn controls(&self) -> Vec<Control> {
        vec![
            button("make", "make", true),
            button("clean", "make clean", true),
            toggle("header", "main.o's rule lists stats.h", self.header),
            button("reset", "Start again", true),
        ]
    }

    fn act(&mut self, action: &Action) {
        if let Some(key) = action.hit("file:")
            && let Some(file) = File::ALL.into_iter().find(|f| f.key() == key)
        {
            self.fresh.clear();
            if file.is_target() {
                self.written[file.at()] = None;
            } else {
                self.write(file);
            }
        }
        match action.pressed() {
            Some("make") => self.make(),
            Some("clean") => self.clean(),
            Some("header") => self.header = !self.header,
            Some("reset") => self.reset(),
            _ => {}
        }
    }

    fn readout(&self) -> String {
        let plan = self.plan();
        let ahead = if plan.is_empty() {
            match self.stale() {
                Some(object) => format!(
                    "make would do nothing now, although {} was built before stats.h last changed",
                    object.name()
                ),
                None => {
                    "every target is newer than what it is built from, so make would do nothing"
                        .to_owned()
                }
            }
        } else {
            let names: Vec<&str> = plan.iter().map(|file| file.name()).collect();
            format!(
                "make would now run {}, for {}",
                counted(plan.len(), "recipe", "recipes"),
                names.join(", then ")
            )
        };
        let before = match &self.last {
            None => String::new(),
            Some(run) if run.command == "make clean" => {
                "The last command, make clean, deleted the three built files. ".to_owned()
            }
            Some(run) => format!(
                "The last make ran {} and {}. ",
                counted(run.compiled, "compile", "compiles"),
                if run.linked { "the link" } else { "no link" }
            ),
        };
        format!("{before}At {}, {ahead}.", clock(self.now))
    }

    fn reached(&self, goal: &str) -> bool {
        let made = self.last.as_ref().filter(|run| run.command == "make");
        all_wanted(goal, |key, want| match key {
            "compiled" => made.is_some_and(|run| want.parse() == Ok(run.compiled)),
            "linked" => made.is_some_and(|run| (want == "1") == run.linked),
            "ran" => {
                made.is_some_and(|run| want.parse() == Ok(run.compiled + usize::from(run.linked)))
            }
            "stale" => (want == "1") == self.stale().is_some(),
            "header" => (want == "1") == self.header,
            "todo" => want.parse() == Ok(self.plan().len()),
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

    /// The number a question of the lesson asks for.
    fn asked(lesson: &Lesson, key: &str) -> f64 {
        let id = format!("rust.c.{key}");
        match lesson.questions().find(|q| q.id == id).map(|q| &q.answer) {
            Some(Answer::Number { value, .. }) => *value,
            other => panic!("{key} is not a number: {other:?}"),
        }
    }

    /// The figure and the goal of a goal question of the lesson.
    fn goal(lesson: &Lesson, key: &str) -> (Box<dyn Figure>, String) {
        let id = format!("rust.c.{key}");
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

    /// Every text of a drawing with where it sits: (x, classes, text).
    fn texts(drawing: &str) -> Vec<(f64, String, String)> {
        drawing
            .split("<text x=\"")
            .skip(1)
            .map(|rest| {
                let (x, rest) = rest.split_once('"').expect("an x");
                let (_, rest) = rest.split_once("class=\"").expect("a class");
                let (class, rest) = rest.split_once("\">").expect("the end of the tag");
                let (text, _) = rest.split_once("</text>").expect("the end of the text");
                let text = text
                    .replace("&amp;", "&")
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"");
                (x.parse().expect("a number"), class.to_owned(), text)
            })
            .collect()
    }

    /// No text of the drawing runs off either side, by a generous guess
    /// at the width of its letters.
    fn fits(figure: &dyn Figure) {
        let (width, _) = figure.size();
        assert!(width <= 400);
        for (x, class, text) in texts(&figure.draw()) {
            let has = |name: &str| class.split(' ').any(|c| c == name);
            let size = if has("lf-tiny") {
                9.5
            } else if has("lf-small") {
                11.0
            } else if has("lf-big") {
                17.0
            } else if has("lf-digit") {
                20.0
            } else {
                13.0
            };
            let per = if has("lf-mono") || has("lf-digit") {
                0.6
            } else {
                0.54
            };
            let long = text.chars().count() as f64 * size * per;
            let (from, to) = if has("lf-mid") {
                (x - long / 2.0, x + long / 2.0)
            } else if has("lf-end") {
                (x - long, x)
            } else {
                (x, x + long)
            };
            assert!(
                from >= -1.0 && to <= f64::from(width) + 1.0,
                "\"{text}\" runs from {from:.0} to {to:.0}"
            );
        }
    }

    /// The marked spans of a run of text, as the UI's markup reads them
    /// (`**`, then a backtick, then `*`, each to its next partner):
    /// (kind, inside), with kind 0 bold, 1 code and 2 emphasis.
    fn marked(text: &str) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let found = [("**", 0), ("`", 1), ("*", 2)]
                .into_iter()
                .find_map(|(mark, kind)| {
                    let inner = rest.strip_prefix(mark)?;
                    let end = inner.find(mark)?;
                    (end > 0).then_some((kind, &inner[..end], &inner[end + mark.len()..]))
                });
            if let Some((kind, inner, after)) = found {
                out.push((kind, inner.to_owned()));
                rest = after;
            } else {
                let mut chars = rest.chars();
                chars.next();
                rest = chars.as_str();
            }
        }
        out
    }

    /// The paragraphs of a text outside its fenced blocks, each joined
    /// into one line as the UI joins it.
    fn paragraphs(text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut para: Vec<&str> = Vec::new();
        let mut fenced = false;
        for line in text.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                out.push(std::mem::take(&mut para).join(" "));
            } else if fenced {
            } else if line.trim().is_empty() {
                out.push(std::mem::take(&mut para).join(" "));
            } else {
                para.push(line.trim());
            }
        }
        assert!(!fenced, "a fence is left open in: {text}");
        out.push(para.join(" "));
        out.retain(|p| !p.is_empty());
        out
    }

    /// A star or a backtick with the wrong partner turns half a paragraph
    /// into emphasis or code: C is full of stars, so check every text.
    #[test]
    fn the_markup_marks_only_what_is_meant() {
        let lesson = reading_c();
        let mut texts: Vec<String> = Vec::new();
        for step in &lesson.steps {
            match step {
                Step::Text { body } | Step::Do { body } => texts.push(body.clone()),
                Step::Question(q) => {
                    texts.push(q.prompt.clone());
                    texts.push(q.explain.clone());
                    match &q.answer {
                        Answer::Choice { options, .. } | Answer::Multi { options, .. } => {
                            texts.extend(options.iter().cloned());
                        }
                        _ => {}
                    }
                }
                Step::Figure { caption, .. } => {
                    assert!(
                        !caption.contains('`') && !caption.contains('*'),
                        "{caption}"
                    );
                }
            }
        }
        let mut emphasis = Vec::new();
        for text in &texts {
            for paragraph in paragraphs(text) {
                let spans = marked(&paragraph);
                let inside: usize = spans.iter().map(|(_, s)| s.matches('`').count()).sum();
                assert_eq!(inside, 0, "a backtick inside a span: {paragraph}");
                // Outside the spans no backtick is left over.
                let ticks = paragraph.matches('`').count();
                let code = spans.iter().filter(|(kind, _)| *kind == 1).count();
                assert_eq!(ticks, code * 2, "an odd backtick: {paragraph}");
                for (kind, text) in spans {
                    match kind {
                        0 => assert!(!text.contains('*'), "bold holds a star: {text}"),
                        1 => assert!(text.len() < 120, "a long code span: {text}"),
                        _ => emphasis.push(text),
                    }
                }
            }
        }
        assert_eq!(
            emphasis,
            ["at that moment", "after", "defined", "rpath", "and"]
        );
    }

    #[test]
    fn the_lesson_is_the_shape_asked_for() {
        let lesson = reading_c();
        assert_eq!(lesson.id, "rust.c");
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
        assert!(goals >= 2);
        let sums = questions
            .iter()
            .filter(|q| matches!(q.answer, Answer::Number { .. }))
            .count();
        assert!(sums >= 3);
        // Never three texts running, and a figure is followed by a question.
        let mut texts = 0;
        for (at, step) in lesson.steps.iter().enumerate() {
            match step {
                Step::Text { body } => {
                    texts += 1;
                    assert!(texts <= 2, "three texts in a row at step {at}");
                    assert!(!body.contains('\u{2014}'), "an em dash at step {at}");
                }
                Step::Figure { figure: spec, .. } => {
                    texts = 0;
                    assert!(spec.id.starts_with("c-"));
                    assert!(matches!(lesson.steps.get(at + 1), Some(Step::Question(_))));
                }
                _ => texts = 0,
            }
        }
        assert!(
            matches!(lesson.steps.last(), Some(Step::Text { body }) if body.starts_with("**What you can do now**"))
        );
        // The Makefile's recipes start with a tab.
        assert!(lesson.steps.iter().any(|step| matches!(
            step,
            Step::Text { body } if body.contains("\n\t$(CC) $(CFLAGS) -c main.c")
        )));
    }

    /// `struct sample` as C lays it out.
    #[repr(C)]
    struct Sample {
        tag: u8,
        value: f64,
        count: i32,
    }

    #[test]
    fn the_numbers_asked_are_computed() {
        let lesson = reading_c();
        // A struct in C order.
        assert_eq!(asked(&lesson, "structsize"), size_of::<Sample>() as f64);
        assert_eq!(size_of::<Sample>(), 24);
        assert_eq!(std::mem::offset_of!(Sample, value), 8);
        assert_eq!(std::mem::offset_of!(Sample, count), 16);
        // The bytes a C string needs: its UTF-8 bytes and the NUL.
        let text = "Belgi\u{eb}";
        assert_eq!(text.chars().count(), 6);
        assert_eq!(text.len(), 7);
        assert_eq!(&text.as_bytes()[5..], [0xC3, 0xAB]);
        assert_eq!(asked(&lesson, "strbytes"), (text.len() + 1) as f64);
        // p + 3 for an int pointer at 0x1000.
        let id = "rust.c.padd";
        let Some(Answer::Word { accepted }) =
            lesson.questions().find(|q| q.id == id).map(|q| &q.answer)
        else {
            panic!("padd is not a word");
        };
        assert_eq!(accepted[0], address(3));
        assert_eq!(address(3), "0x100c");
        assert_eq!(0x1000 + 3 * size_of::<f64>(), 0x1018);
        // Recipes after stats.h changes.
        let mut make = Make::new(&fig("c-make"));
        make.act(&hit("file:statsh"));
        assert_eq!(asked(&lesson, "header"), make.plan().len() as f64);
        make.act(&press("make"));
        assert!(make.reached("ran=3&compiled=2&linked=1"));
        // 1 000 with its low byte zeroed, and with 'n' there.
        assert_eq!(u32::from_le_bytes([0, 0x03, 0, 0]), 768);
        assert_eq!(u32::from_le_bytes([b'n', 0, 0, 0]), 110);
        assert_eq!(UID.to_le_bytes(), [0xe8, 0x03, 0, 0]);
    }

    /// The line as the keys of its inputs, all of them on it.
    fn line(keys: &[&str]) -> Vec<(Input, bool)> {
        keys.iter()
            .map(|key| {
                let input = Input::ALL
                    .into_iter()
                    .find(|i| i.key() == *key)
                    .expect("an input");
                (input, true)
            })
            .collect()
    }

    /// The symbols a scan leaves undefined, and those defined twice.
    fn complaints(scan: &Scan) -> (Vec<&'static str>, Vec<&'static str>) {
        let mut undefined = Vec::new();
        let mut twice = Vec::new();
        for fault in &scan.faults {
            match fault {
                Fault::Undefined { symbol, .. } => undefined.push(*symbol),
                Fault::Duplicate { symbol, .. } => twice.push(*symbol),
            }
        }
        (undefined, twice)
    }

    /// Each row was run with gcc 15 and GNU ld on Ubuntu: the command's
    /// inputs, and the symbols `ld` reported as undefined.
    #[test]
    fn the_linker_model_agrees_with_ld() {
        let real: [(&[&str], &[&str]); 11] = [
            (&["main", "stats", "m"], &[]),
            (&["stats", "main", "m"], &["stddev"]),
            (&["main", "m", "stats"], &["sqrt"]),
            (&["m", "main", "stats"], &["sqrt"]),
            (&["m", "stats", "main"], &["stddev"]),
            (&["stats", "m", "main"], &["stddev"]),
            (&["main", "stats"], &["sqrt"]),
            (&["main", "m"], &["stddev"]),
            (&["stats", "m"], &["main"]),
            (&["main"], &["stddev"]),
            (&[], &["main"]),
        ];
        for (inputs, undefined) in real {
            let scan = link(&line(inputs), false);
            assert_eq!(
                complaints(&scan),
                (undefined.to_vec(), vec![]),
                "{inputs:?}"
            );
        }
        // With a second `mean` in main.c: the archive's member brings its
        // own, and when -lm came too early `sqrt` is missing as well.
        let twice = link(&line(&["main", "stats", "m"]), true);
        assert_eq!(complaints(&twice), (vec![], vec!["mean"]));
        assert_eq!(
            twice.faults[0].lines(),
            [
                "ld: libstats.a(stats.o): in function `mean':",
                "multiple definition of `mean'; main.o: first defined here"
            ]
        );
        let both = link(&line(&["main", "m", "stats"]), true);
        assert_eq!(complaints(&both), (vec!["sqrt"], vec!["mean"]));
        // Before main.o, the archive is passed over and nothing collides.
        let early = link(&line(&["stats", "main", "m"]), true);
        assert_eq!(complaints(&early), (vec!["stddev"], vec![]));
        // The messages name who asked.
        let missing = link(&line(&["main", "stats"]), false);
        assert_eq!(
            missing.faults[0].lines(),
            [
                "ld: libstats.a(stats.o): in function `stddev':",
                "undefined reference to `sqrt'"
            ]
        );
        let headless = link(&line(&["stats", "m"]), false);
        assert_eq!(
            headless.faults[0].short(),
            "Scrt1.o: undefined reference to `main'"
        );
    }

    #[test]
    fn the_linker_reads_left_to_right() {
        let scan = link(&line(&["main", "stats", "m"]), false);
        assert_eq!(
            scan.stages,
            vec![
                (Took::Whole, vec!["stddev", "printf"]),
                (Took::Pulled("stddev"), vec!["printf", "sqrt"]),
                (Took::Resolved("sqrt"), vec!["printf"]),
            ]
        );
        let wrong = link(&line(&["m", "stats", "main"]), false);
        assert_eq!(
            wrong.stages,
            vec![
                (Took::Skipped, vec!["main"]),
                (Took::Skipped, vec!["main"]),
                (Took::Whole, vec!["stddev", "printf"]),
            ]
        );
        let mut left_out = line(&["main", "stats", "m"]);
        left_out[1].1 = false;
        let scan = link(&left_out, false);
        assert_eq!(scan.stages[1], (Took::LeftOut, vec!["stddev", "printf"]));
        assert_eq!(scan.stages[2].0, Took::Skipped);
    }

    #[test]
    fn the_link_figure_is_arranged_by_hand() {
        let lesson = reading_c();
        // The lesson's first figure: -lm is left out, and put back.
        let mut first = Link::new(&fig("c-link").set("out", "m"));
        assert!(first.reached("linked=0&undefined=sqrt&inputs=2"));
        assert_eq!(first.command(), "cc main.o libstats.a -o app");
        assert!(first.draw().contains("undefined reference to `sqrt'"));
        first.act(&hit("in:m"));
        first.act(&press("drop"));
        assert!(first.reached("linked=1&inputs=3&order=main,stats,m"));
        assert!(first.draw().contains("It links"));
        assert!(first.readout().contains("cc main.o libstats.a -lm -o app"));
        // Moved to the front it is passed over.
        first.act(&press("left"));
        first.act(&press("left"));
        first.act(&press("left"));
        assert!(first.reached("linked=0&undefined=sqrt&order=m,main,stats"));
        assert!(first.draw().contains("passed over"));
        // The goal: from the libraries first to the one order that links.
        let (mut figure, goal) = goal(&lesson, "link");
        assert!(!figure.reached(&goal));
        assert!(figure.reached("order=m,stats,main&undefined=stddev"));
        figure.act(&hit("in:main"));
        figure.act(&press("left"));
        assert!(!figure.reached(&goal));
        figure.act(&press("left"));
        assert!(figure.reached("order=main,m,stats&undefined=sqrt"));
        figure.act(&hit("in:m"));
        figure.act(&press("right"));
        assert!(figure.reached(&goal));
        // Leaving an input out is not the way.
        figure.act(&press("drop"));
        assert!(!figure.reached(&goal));
        figure.act(&press("drop"));
        // A second mean.
        figure.act(&press("own"));
        assert!(figure.reached("linked=0&duplicate=mean&undefined=none&own=1"));
        let drawing = figure.draw();
        assert!(drawing.contains("multiple definition of `mean'; main.o: first defined here"));
        assert!(drawing.contains("collect2: error: ld returned 1 exit status"));
        assert!(figure.readout().contains("defined twice"));
    }

    #[test]
    fn every_link_line_is_drawn_inside_the_frame() {
        for order in [
            "main,stats,m",
            "m,stats,main",
            "stats,m,main",
            "main,m,stats",
        ] {
            for out in ["", "m", "stats", "main", "main,stats,m"] {
                for own in [0, 1] {
                    let figure = Link::new(
                        &fig("c-link")
                            .set("order", order)
                            .set("out", out)
                            .set("own", own),
                    );
                    fits(&figure);
                    let drawing = figure.draw();
                    assert_eq!(drawing.matches("data-hit=\"in:").count(), 3);
                    assert!(drawing.contains("libstats.a") && drawing.contains("static archive"));
                    assert!(figure.readout().ends_with('.'));
                }
            }
        }
    }

    #[test]
    fn pointers_move_by_whole_ints() {
        let mut figure = Pointers::new(&fig("c-pointers"));
        assert!(figure.reached("p=0&q=unset&onlyp=1&faults=0&a2=4"));
        assert_eq!(address(0), "0x1000");
        assert_eq!(address(5), "0x1014");
        figure.act(&press("do"));
        assert!(figure.reached("p=1"));
        assert!(figure.draw().contains("from 0x1000 to 0x1004"));
        assert!(figure.readout().contains("p holds 0x1004, which is &a[1]"));
        // q - p counts elements.
        figure.act(&choose("statement", 3));
        figure.act(&press("do"));
        assert!(figure.reached("q=3&diff=2&onlyp=0"));
        assert!(figure.draw().contains("q − p is 2 (8 bytes)"));
        // *q = *p copies a[1] to a[3]; then p = q.
        figure.act(&choose("statement", 5));
        figure.act(&press("do"));
        assert!(figure.reached("a3=1&a1=1"));
        figure.act(&choose("statement", 6));
        figure.act(&press("do"));
        assert!(figure.reached("p=3&diff=0&faults=0"));
        figure.act(&press("reset"));
        assert!(figure.reached("p=0&q=unset&onlyp=1&a3=1"));
    }

    #[test]
    fn undefined_statements_are_named_and_not_run() {
        let mut figure = Pointers::new(&fig("c-pointers"));
        // Before the start.
        figure.act(&choose("statement", 1));
        figure.act(&press("do"));
        assert!(figure.reached("p=0&faults=1"));
        assert!(figure.draw().contains("p-- is undefined behaviour here"));
        // q has no value.
        for statement in [4, 5, 6] {
            figure.act(&choose("statement", statement));
            figure.act(&press("do"));
            assert!(figure.readout().contains("q was never given a value"));
        }
        assert!(figure.reached("faults=4&q=unset&p=0&a0=3"));
        // To one past the end: allowed to hold, not to use or to pass.
        figure.act(&choose("statement", 0));
        for _ in 0..5 {
            figure.act(&press("do"));
        }
        assert!(figure.reached("p=5&faults=4"));
        assert!(figure.draw().contains("0x1014: one past the end"));
        assert!(figure.draw().contains("*p is out of bounds"));
        figure.act(&press("do"));
        assert!(figure.reached("p=5&faults=5"));
        figure.act(&choose("statement", 2));
        figure.act(&press("do"));
        assert!(figure.reached("faults=6"));
        assert_eq!(figure.a, Pointers::START);
        // q walked off the end too, and then written through.
        let mut figure = Pointers::new(&fig("c-pointers").set("q", 4).set("p", 2));
        figure.act(&choose("statement", 4));
        figure.act(&press("do"));
        assert!(figure.reached("q=5&diff=3&faults=0"));
        figure.act(&press("do"));
        figure.act(&choose("statement", 5));
        figure.act(&press("do"));
        assert!(figure.reached("q=5&faults=2"));
        assert_eq!(figure.a, Pointers::START);
    }

    #[test]
    fn the_pointer_goal_is_three_statements() {
        let lesson = reading_c();
        let (mut figure, goal) = goal(&lesson, "nine");
        assert!(!figure.reached(&goal));
        figure.act(&press("do"));
        figure.act(&press("do"));
        figure.act(&choose("statement", 2));
        assert!(!figure.reached(&goal));
        figure.act(&press("do"));
        assert!(figure.reached(&goal));
        assert!(figure.draw().contains("wrote 9 at 0x1008, which is a[2]"));
        // Through q it does not count.
        let mut other = Pointers::new(&fig("c-pointers"));
        for statement in [3, 6, 1, 2] {
            other.act(&choose("statement", statement));
            other.act(&press("do"));
        }
        assert!(other.reached("a2=9&onlyp=0"));
        assert!(!other.reached(&goal));
    }

    #[test]
    fn the_pointer_drawing_stays_inside_the_frame() {
        for p in 0..=5 {
            for q in -1..=5 {
                let mut figure = Pointers::new(&fig("c-pointers").set("p", p).set("q", q));
                fits(&figure);
                for statement in 0..STATEMENTS.len() {
                    figure.act(&choose("statement", statement));
                    figure.act(&press("do"));
                    fits(&figure);
                    assert!(figure.readout().ends_with('.'));
                }
            }
        }
        let drawing = Pointers::new(&fig("c-pointers")).draw();
        for part in [
            "a[0]",
            "a[4]",
            "a + 5",
            "0x1010",
            "int *p",
            "int *q",
            "no value yet",
        ] {
            assert!(drawing.contains(part), "{part}");
        }
    }

    /// Each row is what the real program printed (gcc 15 at -O0, 64-bit
    /// ARM Linux): the name, the call, the twelve bytes, `strlen` and
    /// `uid`.
    #[test]
    fn the_copies_are_those_of_the_c_library() {
        let real: [(&str, How, [u8; 12], usize, u32); 9] = [
            (
                "Ken",
                How::Strcpy,
                [0x4b, 0x65, 0x6e, 0, 0, 0, 0, 0, 0xe8, 0x03, 0, 0],
                3,
                1000,
            ),
            (
                "Ritchie",
                How::Strcpy,
                [
                    0x52, 0x69, 0x74, 0x63, 0x68, 0x69, 0x65, 0, 0xe8, 0x03, 0, 0,
                ],
                7,
                1000,
            ),
            (
                "Thompson",
                How::Strcpy,
                [
                    0x54, 0x68, 0x6f, 0x6d, 0x70, 0x73, 0x6f, 0x6e, 0, 0x03, 0, 0,
                ],
                8,
                768,
            ),
            (
                "Kernighan",
                How::Strcpy,
                [
                    0x4b, 0x65, 0x72, 0x6e, 0x69, 0x67, 0x68, 0x61, 0x6e, 0, 0, 0,
                ],
                9,
                110,
            ),
            (
                "Stroustrup",
                How::Strcpy,
                [
                    0x53, 0x74, 0x72, 0x6f, 0x75, 0x73, 0x74, 0x72, 0x75, 0x70, 0, 0,
                ],
                10,
                28789,
            ),
            (
                "Thompson",
                How::Strncpy,
                [
                    0x54, 0x68, 0x6f, 0x6d, 0x70, 0x73, 0x6f, 0x6e, 0xe8, 0x03, 0, 0,
                ],
                10,
                1000,
            ),
            (
                "Stroustrup",
                How::Strncpy,
                [
                    0x53, 0x74, 0x72, 0x6f, 0x75, 0x73, 0x74, 0x72, 0xe8, 0x03, 0, 0,
                ],
                10,
                1000,
            ),
            (
                "Thompson",
                How::Snprintf,
                [
                    0x54, 0x68, 0x6f, 0x6d, 0x70, 0x73, 0x6f, 0, 0xe8, 0x03, 0, 0,
                ],
                7,
                1000,
            ),
            (
                "Stroustrup",
                How::Snprintf,
                [
                    0x53, 0x74, 0x72, 0x6f, 0x75, 0x73, 0x74, 0, 0xe8, 0x03, 0, 0,
                ],
                7,
                1000,
            ),
        ];
        for (name, how, bytes, length, uid) in real {
            let (got, _) = copied(name, how);
            assert_eq!(got, bytes, "{name} {how:?}");
            assert_eq!(strlen(&got), length, "{name} {how:?}");
            assert_eq!(
                u32::from_le_bytes([got[8], got[9], got[10], got[11]]),
                uid,
                "{name} {how:?}"
            );
        }
        // Short names: all three calls leave the same bytes.
        for name in ["Ken", "Dennis", "Ritchie"] {
            let (plain, _) = copied(name, How::Strcpy);
            assert_eq!(copied(name, How::Strncpy).0, plain);
            assert_eq!(copied(name, How::Snprintf).0, plain);
        }
        // strncpy writes all eight bytes, strcpy only the name and a NUL.
        assert_eq!(
            copied("Ken", How::Strncpy).1.iter().filter(|w| **w).count(),
            8
        );
        assert_eq!(
            copied("Ken", How::Strcpy).1.iter().filter(|w| **w).count(),
            4
        );
    }

    #[test]
    fn the_string_figure_shows_the_overflow() {
        let lesson = reading_c();
        let (mut figure, goal) = goal(&lesson, "nul");
        assert!(!figure.reached(&goal));
        assert!(figure.reached("uid=1000&strlen=3&spilled=0&terminated=1"));
        // The longest name that fits has seven letters.
        figure.act(&choose("name", 2));
        assert!(figure.reached("uid=1000&letters=7&strlen=7&spilled=0"));
        // Eight letters: only the NUL lands in uid.
        figure.act(&choose("name", 3));
        assert!(figure.reached(&goal));
        assert!(figure.reached("spilled=1&strlen=8&terminated=0"));
        assert!(figure.draw().contains("uid is 768, and was 1\u{202f}000"));
        assert!(figure.draw().contains("its bytes 00 03 00 00"));
        // The other names do not reach the goal.
        for (name, uid) in [(4, 110), (5, 28789)] {
            figure.act(&choose("name", name));
            assert!(!figure.reached(&goal));
            assert!(figure.reached(&format!("uid={uid}")));
        }
        assert!(figure.readout().contains("now reads 28\u{202f}789"));
        // strncpy keeps uid and loses the terminator; snprintf keeps both.
        figure.act(&choose("how", 1));
        assert!(figure.reached("uid=1000&strlen=10&terminated=0&how=strncpy"));
        assert!(figure.draw().contains("no \\0 written"));
        figure.act(&choose("how", 2));
        assert!(figure.reached("uid=1000&strlen=7&terminated=1&how=snprintf"));
        assert!(figure.draw().contains("it returned 10"));
        // The fortified build ends the program instead of overflowing.
        figure.act(&choose("how", 0));
        figure.act(&press("fortified"));
        assert!(figure.reached("killed=1&uid=1000&spilled=0"));
        assert!(
            figure
                .draw()
                .contains("*** buffer overflow detected ***: terminated")
        );
        assert!(figure.readout().contains("status 134"));
        figure.act(&choose("name", 2));
        assert!(figure.reached("killed=0&strlen=7"));
        figure.act(&choose("name", 3));
        assert!(figure.reached("killed=1") && !figure.reached(&goal));
    }

    #[test]
    fn every_string_drawing_stays_inside_the_frame() {
        for (name, text) in NAMES.iter().enumerate() {
            for how in How::ALL {
                for fortified in [0, 1] {
                    let figure = Strings::new(
                        &fig("c-string")
                            .set("name", name)
                            .set("how", how.key())
                            .set("fortified", fortified),
                    );
                    fits(&figure);
                    let drawing = figure.draw();
                    assert!(drawing.contains("name: 8 bytes") && drawing.contains("uid: 4 bytes"));
                    assert!(drawing.contains(&how.call(text).replace('"', "&quot;")));
                    assert!(figure.readout().ends_with('.'));
                }
            }
        }
    }

    /// Each row is what GNU Make 4.4 printed for the lesson's Makefile
    /// after the action named.
    #[test]
    fn make_runs_what_gnu_make_runs() {
        const MAIN: &str = "cc -O2 -g -Wall -c main.c";
        const STATS: &str = "cc -O2 -g -Wall -c stats.c";
        const LINK: &str = "cc main.o stats.o -lm -o app";
        let real: [(&str, &[&str]); 6] = [
            ("file:mainc", &[MAIN, LINK]),
            ("file:statsc", &[STATS, LINK]),
            ("file:statsh", &[MAIN, STATS, LINK]),
            ("file:statso", &[STATS, LINK]),
            ("file:app", &[LINK]),
            ("", &["make: 'app' is up to date."]),
        ];
        let mut make = Make::new(&fig("c-make"));
        for (action, lines) in real {
            if !action.is_empty() {
                make.act(&hit(action));
            }
            make.act(&press("make"));
            let run = make.last.clone().expect("make ran");
            assert_eq!(run.lines, lines, "{action}");
            assert!(make.plan().is_empty());
        }
        // From nothing, and after make clean: all three, in order.
        let mut unbuilt = Make::new(&fig("c-make").set("unbuilt", 1));
        assert_eq!(unbuilt.plan(), File::TARGETS);
        unbuilt.act(&press("make"));
        assert_eq!(
            unbuilt.last.clone().expect("make ran").lines,
            [MAIN, STATS, LINK]
        );
        unbuilt.act(&press("clean"));
        assert_eq!(
            unbuilt.last.clone().expect("it ran").lines,
            ["rm -f app main.o stats.o"]
        );
        assert!(!unbuilt.reached("compiled=0"), "make clean is not a make");
        assert!(unbuilt.reached("todo=3"));
        // The rule that forgets the header: only stats.o is rebuilt.
        let mut forgot = Make::new(&fig("c-make").set("forgot", 1));
        assert!(forgot.reached("header=0&stale=0&todo=0"));
        forgot.act(&hit("file:statsh"));
        forgot.act(&press("make"));
        assert_eq!(forgot.last.clone().expect("make ran").lines, [STATS, LINK]);
        assert!(forgot.reached("stale=1&compiled=1&linked=1"));
        assert!(forgot.draw().contains("stale: old stats.h"));
        assert!(forgot.draw().contains("not listed"));
        assert!(
            forgot
                .readout()
                .contains("main.o was built before stats.h last changed")
        );
        // Listing it again makes main.o out of date at once.
        forgot.act(&press("header"));
        assert!(forgot.reached("stale=0&todo=2"));
        assert_eq!(forgot.plan(), [File::MainO, File::App]);
    }

    #[test]
    fn the_make_goal_is_one_edit_away() {
        let lesson = reading_c();
        let (mut figure, goal) = goal(&lesson, "one");
        assert!(!figure.reached(&goal));
        // Nothing to do is not it.
        figure.act(&press("make"));
        assert!(!figure.reached(&goal));
        assert!(figure.draw().contains("make: 'app' is up to date."));
        // The header costs two compiles.
        figure.act(&hit("file:statsh"));
        figure.act(&press("make"));
        assert!(!figure.reached(&goal));
        // One source: one compile and the link.
        figure.act(&hit("file:mainc"));
        assert!(figure.draw().contains("older than main.c"));
        assert!(figure.draw().contains("must be linked again"));
        figure.act(&press("make"));
        assert!(figure.reached(&goal));
        // So does a deleted object.
        figure.act(&press("reset"));
        assert!(!figure.reached(&goal));
        figure.act(&hit("file:statso"));
        assert!(figure.draw().contains("does not exist"));
        figure.act(&press("make"));
        assert!(figure.reached(&goal));
    }

    #[test]
    fn the_make_drawing_stays_inside_the_frame() {
        let mut figure = Make::new(&fig("c-make"));
        let drawing = figure.draw();
        for part in [
            "main.c",
            "stats.h",
            "stats.c",
            "main.o",
            "stats.o",
            "app",
            "source · 10:00",
            "program · 10:05",
            "up to date",
        ] {
            assert!(drawing.contains(part), "{part}");
        }
        assert_eq!(drawing.matches("data-hit=\"file:").count(), 6);
        fits(&figure);
        for action in [
            hit("file:statsh"),
            press("make"),
            press("header"),
            hit("file:statsh"),
            press("make"),
            hit("file:maino"),
            hit("file:app"),
            press("make"),
            press("clean"),
            press("make"),
        ] {
            figure.act(&action);
            fits(&figure);
            assert!(figure.readout().ends_with('.'));
        }
        // The clock moves one minute for each file written.
        assert_eq!(clock(0), "10:00");
        assert_eq!(clock(65), "11:05");
    }
}
