fn main() {
    let a: [i32; 4] = [2, 4, 6, 8];
    let mut s: i32 = 0;
    for x in a.iter().copied() {
        s += x;
    }
    println!("checksum={}", s);
}
