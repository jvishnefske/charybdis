fn step(x: &mut i32, d: i32, res: bool) -> bool { *x += d; res }
fn main() {
    let mut x: i32 = 0;
    let ok = step(&mut x, 10, false) && step(&mut x, 100, true);
    println!("{}:{}", if ok { 1 } else { 0 }, x);
}
