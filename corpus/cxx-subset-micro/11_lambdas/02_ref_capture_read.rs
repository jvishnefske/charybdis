fn main() {
    let k: i32 = 10;
    let add_k = |x: i32| -> i32 { x + k };
    println!("checksum={}", add_k(5) + add_k(8));
}
