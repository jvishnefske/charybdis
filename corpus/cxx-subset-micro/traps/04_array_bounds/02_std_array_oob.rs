fn main() {
    let a: [i32; 4] = [10, 20, 30, 40];
    let idx: usize = std::hint::black_box(4usize);
    println!("{}", if a[idx] == 999999 { 1 } else { 0 });
}
