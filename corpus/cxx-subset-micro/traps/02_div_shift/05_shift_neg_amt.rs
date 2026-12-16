fn main() {
    let a: i32 = std::hint::black_box(8i32);
    let s: i32 = std::hint::black_box(-1i32);
    println!("{}", a << s);
}
