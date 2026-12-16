use std::time::Instant;

fn main() {
    let n: i64 = 200_000_000;
    let s: i32 = std::hint::black_box(3i32);

    let t0 = Instant::now();
    let mut acc1: i32 = 0;
    for _ in 0..n {
        acc1 = (acc1 + s) & 0x3fff_ffff;
    }
    let ms1 = t0.elapsed().as_millis();

    let t1 = Instant::now();
    let mut acc2: i32 = 0;
    for _ in 0..n {
        acc2 = acc2.wrapping_add(s) & 0x3fff_ffff;
    }
    let ms2 = t1.elapsed().as_millis();

    println!("rs_checked_ms={} rs_wrapping_ms={} acc={},{}", ms1, ms2, acc1, acc2);
}
