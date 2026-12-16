fn main() {
    let a: i32 = std::hint::black_box(i32::MAX);
    let b: i32 = std::hint::black_box(1i32);
    let r: i32 = a + b;
    println!("{}", r);
}
