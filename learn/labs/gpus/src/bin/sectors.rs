//! `sectors [--bandwidth GBS]`
//!
//! The 32-byte sectors a warp's 32 loads of a `float` touch, for a stride, a
//! misaligned start, a scatter, and the two layouts of a particle (an array
//! of structures of 8 floats, a structure of arrays), with the useful GB/s
//! each predicts if the memory moves GBS of whatever it moves.

use gpus_lab::{Args, scattered, sectors, strided};

fn main() {
    let args = Args::read();
    let bw: f64 = args.get("bandwidth", 180.0);
    println!("a warp's load of 32 floats (128 useful bytes); memory moving {bw} GB/s");
    println!(
        "out[i] = in[i * stride]: the read below, the write 4 sectors; 256 useful bytes a warp"
    );
    let gather = |name: String, s: usize| {
        let moved = 32 * s + 128;
        println!(
            "  {name:26} {s:>2} sectors, {:>4} bytes moved for 256 useful: {:5.1} GB/s useful",
            moved,
            bw * 256.0 / moved as f64
        );
    };
    for stride in [1, 2, 3, 4, 8, 16, 32] {
        gather(format!("stride {stride}"), sectors(&strided(stride, 0)));
    }
    gather("stride 1, one word late".into(), sectors(&strided(1, 1)));
    let worst = (0..1024)
        .map(|w| sectors(&scattered(w, 1 << 22)))
        .max()
        .unwrap();
    gather("scattered (worst of 1024)".into(), worst);

    println!("p.x += p.vx * dt on particles of 8 floats (32 bytes); 12 useful bytes a particle");
    let (x, vx) = (strided(8, 0), strided(8, 3));
    let soa = strided(1, 0);
    println!(
        "  array of structures: load x {} sectors, load vx {} (the same ones), store x {}",
        sectors(&x),
        sectors(&vx),
        sectors(&x)
    );
    println!(
        "    if each particle's 32 bytes cross once in and once out: 64 bytes for 12, {:.1} GB/s useful",
        bw * 12.0 / 64.0
    );
    println!(
        "  structure of arrays: load x {} sectors, load vx {}, store x {}: 12 bytes for 12, {:.1} GB/s useful",
        sectors(&soa),
        sectors(&soa),
        sectors(&soa),
        bw
    );
}
