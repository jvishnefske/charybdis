fn main() {
    let a: i32 = std::hint::black_box(i32::MIN);
    let r: i32 = -a;
    println!("{}", r);
}
