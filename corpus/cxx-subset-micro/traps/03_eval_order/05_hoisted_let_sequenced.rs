fn bump(x: &mut i32, d: i32) -> i32 { *x = *x * 10 + d; *x }
fn combine(a: i32, b: i32) -> i32 { a * 100 + b }
fn main() {
    let mut g: i32 = 0;
    let a = bump(&mut g, 1);
    let b = bump(&mut g, 2);
    println!("{}", combine(a, b));
}
