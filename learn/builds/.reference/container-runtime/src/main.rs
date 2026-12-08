//! `box`: the runtime as a command. Everything it does is in the library.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(container_runtime::main_with(&args));
}
