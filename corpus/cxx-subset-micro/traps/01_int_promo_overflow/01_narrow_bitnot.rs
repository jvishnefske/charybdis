fn main() {
    let x: u8 = std::hint::black_box(1u8);
    let r: u8 = !x;
    println!("{}", r);
}
