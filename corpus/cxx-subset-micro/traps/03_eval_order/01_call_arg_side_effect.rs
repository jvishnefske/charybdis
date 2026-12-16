fn combine(a: i32, b: i32) -> i32 { a * 100 + b }
fn main() {
    let mut g: i32 = 0;
    let a = { g = g * 10 + 1; g };
    let b = { g = g * 10 + 2; g };
    println!("{}", combine(a, b));
}
