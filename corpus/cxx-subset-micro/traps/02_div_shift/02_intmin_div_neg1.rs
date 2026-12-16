fn main() {
    let a: i32 = std::hint::black_box(i32::MIN);
    let b: i32 = std::hint::black_box(-1i32);
    println!("{}", a / b);
}
