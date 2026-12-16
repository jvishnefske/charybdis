fn main() {
    let a: u8 = std::hint::black_box(200u8);
    let b: u8 = std::hint::black_box(100u8);
    let r: u8 = a + b;
    println!("{}", r);
}
