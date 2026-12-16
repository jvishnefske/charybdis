fn main() {
    let sq = |x: i32| -> i32 { x * x };
    println!("checksum={}", sq(7) + sq(3));
}
