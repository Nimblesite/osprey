// Two screenshots' worth of pixels: fill two lists element by element, then count the
// positions that differ.
use std::hint::black_box;

fn build(n: i64, k: i64) -> Vec<i64> {
    let mut out = Vec::new();
    let mut i: i64 = 0;
    while i < n {
        out.push(i.saturating_mul(k));
        i = i.saturating_add(1);
    }
    out
}

fn differing(a: &[i64], b: &[i64], n: i64) -> i64 {
    let mut count: i64 = 0;
    let mut i: i64 = 0;
    while i < n {
        let x = a.get(i as usize).copied().unwrap_or(0);
        let y = b.get(i as usize).copied().unwrap_or(0);
        if x != y {
            count = count.saturating_add(1);
        }
        i = i.saturating_add(1);
    }
    count
}

fn main() {
    let n: i64 = black_box(2_000_000);
    let a = black_box(build(n, black_box(7)));
    let b = black_box(build(n, black_box(7)));
    let c = black_box(build(n, black_box(3)));
    println!("{} {}", differing(&a, &b, n), differing(&a, &c, n));
}
