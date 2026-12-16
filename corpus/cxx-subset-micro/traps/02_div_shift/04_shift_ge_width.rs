fn main() {
    let a: u32 = std::hint::black_box(1u32);
    let s: u32 = std::hint::black_box(32u32);
    println!("{}", a << s);
}
