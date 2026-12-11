// [ERR-MODEL-SEVEN-EXAMPLES] Rust's standard-library spelling of `try a * b + intDiv(c, d) ?: 0`.
// `checked_div` returns `None` for both a zero divisor and MIN / -1, so the fault kind is already gone.
use std::time::Instant;

const N: u64 = 100_000_000;

#[inline]
fn price(a: i64, b: i64, c: i64, d: i64) -> i64 {
    a.checked_mul(b)
        .and_then(|p| c.checked_div(d).and_then(|q| p.checked_add(q)))
        .unwrap_or(0)
}

fn main() {
    let (mut best, mut sum, mut zeros) = (f64::MAX, 0u64, 0u64);
    for _ in 0..5 {
        let mut x: u64 = 42;
        sum = 0;
        zeros = 0;
        let t0 = Instant::now();
        for _ in 0..N {
            x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let (a, b) = ((x as i64) >> 20, (x >> 44) as i64);
            let (c, d) = ((x >> 3) as i64, ((x >> 8) & 1023) as i64);
            let v = std::hint::black_box(price(a, b, c, d)); // keeps LLVM from folding the whole loop away
            sum = sum.wrapping_add(v as u64);
            zeros += (v == 0) as u64;
        }
        best = best.min(t0.elapsed().as_secs_f64());
    }
    println!("{:<22} {:.2} ns/iter  sum={}  zeros={}", "rust-checked-chain", best * 1e9 / N as f64, sum, zeros);
}
