//! Exercise 3: a generic function, used with four types.
//!
//! ```text
//! cargo run --release --bin mono
//! ```

use std::hint::black_box;

use rust_lab::e3_shapes::{Circle, Rect, Shape, Square, Triangle};

/// Prints the area of each shape and returns their sum.
///
/// It is generic: the compiler makes one copy of it for every type `S` it
/// is called with. `inline(never)` keeps each copy a function of its own,
/// so that `nm` can count them.
#[inline(never)]
fn tabulate<S: Shape>(shapes: &[S]) -> f64 {
    let mut total = 0.0;
    for shape in shapes {
        let area = shape.area();
        println!("{:>9} {area:8.3}", shape.name());
        total += area;
    }
    println!("{:>9} {total:8.3}", "sum");
    total
}

fn main() {
    // `black_box` hides the numbers from the compiler, as real input is
    // hidden: without it the whole program could be worked out in advance.
    let unit = black_box(1.0);
    let circles = [Circle { r: unit }, Circle { r: 2.0 * unit }];
    let squares = [Square { side: unit }, Square { side: 3.0 * unit }];
    let rects = [Rect {
        width: 2.0 * unit,
        height: 5.0 * unit,
    }];
    let triangles = [Triangle {
        base: 4.0 * unit,
        height: 3.0 * unit,
    }];

    let mut sum = tabulate(&circles);
    sum += tabulate(&squares);
    sum += tabulate(&rects);
    sum += tabulate(&triangles);
    // A second call with a type already used: no new copy.
    sum += tabulate(&circles[..1]);
    println!("everything: {sum:.3}");
}
