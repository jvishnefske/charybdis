fn emit(v: i32) -> i32 { print!("e{} ", v); v }
fn sub2(a: i32, b: i32) -> i32 { a - b }
fn main() {
    let r = sub2(emit(1), emit(2));
    println!("r={}", r);
}
