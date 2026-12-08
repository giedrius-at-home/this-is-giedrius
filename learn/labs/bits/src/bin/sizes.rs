//! How wide each number type is, and how values lie in this machine's
//! memory.
//!
//! Lessons: binary, bytes, negative numbers.

use std::mem::size_of;

/// Bytes as two hex digits each, lowest address first.
fn hex(bytes: &[u8]) -> String {
    let digits: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    digits.join(" ")
}

fn main() {
    println!("Size of each type, in bytes");
    println!("  u8   i8    {}", size_of::<u8>());
    println!("  u16  i16   {}", size_of::<u16>());
    println!("  u32  i32   {}", size_of::<u32>());
    println!("  u64  i64   {}", size_of::<u64>());
    println!("  u128 i128  {}", size_of::<u128>());
    println!("  f32        {}", size_of::<f32>());
    println!("  f64        {}", size_of::<f64>());
    println!("  bool       {}", size_of::<bool>());
    println!(
        "  char       {}   (any Unicode character)",
        size_of::<char>()
    );
    // `usize` is as wide as an address: 8 bytes on a 64-bit machine.
    println!("  usize      {}", size_of::<usize>());
    println!(
        "  &u8        {}   (a reference is an address)",
        size_of::<&u8>()
    );

    // `to_ne_bytes` gives a value's bytes in "native" order: exactly as
    // they lie in memory here, lowest address first.
    println!();
    println!("Bytes in memory, lowest address first");
    println!("  1u32             {}", hex(&1u32.to_ne_bytes()));
    println!("  0x0A0B0C0Du32    {}", hex(&0x0A0B_0C0Du32.to_ne_bytes()));
    println!("  258u16           {}", hex(&258u16.to_ne_bytes()));
    println!("  -1i32            {}", hex(&(-1i32).to_ne_bytes()));
    println!("  -3i8             {}", hex(&(-3i8).to_ne_bytes()));
    println!("  -3i8 as i16      {}", hex(&i16::from(-3i8).to_ne_bytes()));
    println!("  1.0f32           {}", hex(&1.0f32.to_ne_bytes()));
    println!("  0.1f32           {}", hex(&0.1f32.to_ne_bytes()));
    println!("  \"OK\"             {}", hex("OK".as_bytes()));

    // The order is a property of the processor. The compiler knows it.
    println!();
    if cfg!(target_endian = "little") {
        println!("This machine is little-endian: the least significant byte comes first.");
    } else {
        println!("This machine is big-endian: the most significant byte comes first.");
    }

    // The same four bytes, read three ways. Memory does not record which
    // reading is meant: the type does.
    let bytes = [0x00, 0x00, 0x80, 0xBF];
    println!();
    println!("The bytes {} read as", hex(&bytes));
    println!("  u32   {}", u32::from_ne_bytes(bytes));
    println!("  i32   {}", i32::from_ne_bytes(bytes));
    println!("  f32   {:?}", f32::from_ne_bytes(bytes));
}
