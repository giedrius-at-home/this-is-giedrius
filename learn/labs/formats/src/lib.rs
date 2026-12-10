//! What the lab's programs share. Each module is short and stands by
//! itself; read one when the step that uses it tells you to.
//!
//! - [`table`]: the table `trips` and its fixed generator.
//! - [`layouts`]: the table as CSV, as rows of bytes and as columns of bytes.
//! - [`encode`]: varints, bit-packing, the hybrid runs and delta encoding.
//! - [`thrift`]: Thrift's compact protocol, read and written.
//! - [`parquet`]: a small Parquet writer, and the 16 rows of the lesson.
//! - [`read`]: finding a footer, and the byte range of each column chunk.
//! - [`names`] and [`dump`]: a footer printed with its fields' names.

pub mod dump;
pub mod encode;
pub mod layouts;
pub mod names;
pub mod parquet;
pub mod read;
pub mod table;
pub mod thrift;

/// The argument `name=value` of the command line as a number, or
/// `default` when it is absent.
pub fn arg(name: &str, default: u64) -> u64 {
    match text_arg(name) {
        Some(value) => value.replace('_', "").parse().unwrap_or_else(|_| {
            eprintln!("{name}={value} is not a number");
            std::process::exit(2);
        }),
        None => default,
    }
}

/// The argument `name=value` of the command line, as text.
pub fn text_arg(name: &str) -> Option<String> {
    std::env::args()
        .skip(1)
        .find_map(|a| a.strip_prefix(&format!("{name}=")).map(str::to_owned))
}

/// A number with a space between each three digits: 16 777 216.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let threes = digits.as_bytes().rchunks(3).rev();
    let threes: Vec<&str> = threes.filter_map(|g| std::str::from_utf8(g).ok()).collect();
    threes.join(" ")
}
