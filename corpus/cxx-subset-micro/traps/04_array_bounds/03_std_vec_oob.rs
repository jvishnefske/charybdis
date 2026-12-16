fn main() {
    let v: Vec<i32> = vec![10, 20, 30];
    let idx: usize = std::hint::black_box(3usize);
    println!("{}", if v[idx] == 999999 { 1 } else { 0 });
}
