fn main() {
    let a: i32 = std::hint::black_box(100000i32);
    let r: i32 = a * a;
    println!("{}", r);
}
