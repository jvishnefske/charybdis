fn main() {
    let a: i32 = std::hint::black_box(-7i32);
    let b: i32 = std::hint::black_box(3i32);
    println!("{}", a % b);
}
