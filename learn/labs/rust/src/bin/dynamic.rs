//! Exercise 3: the same program through `dyn Shape`.
//!
//! As it stands this file is a copy of `mono.rs`. Change `tabulate` so that
//! it takes `&[&dyn Shape]` and is compiled once, and change the calls to
//! match. The program must print exactly what `mono` prints.
//!
//! ```text
//! cargo test --test e3
//! ```

use std::hint::black_box;

use rust_lab::e3_shapes::{Circle, Rect, Shape, Square, Triangle};

/// Prints the area of each shape and returns their sum.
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
    sum += tabulate(&circles[..1]);
    println!("everything: {sum:.3}");
}
