fn main() {
    let a: [i32; 4] = [3, 6, 9, 12];
    let mut s: i32 = 0;
    for i in 0..a.len() {
        s += a[i];
    }
    println!("checksum={}", s);
}
