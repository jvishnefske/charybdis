fn main() {
    let cond: bool = std::hint::black_box(false);
    let x: i32;
    if cond { x = 42; }
    println!("{}", x);
}
