fn main() {
    let a: i32 = std::hint::black_box(10i32);
    let b: i32 = std::hint::black_box(0i32);
    println!("{}", a / b);
}
