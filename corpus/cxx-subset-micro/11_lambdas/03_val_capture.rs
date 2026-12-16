fn main() {
    let mut k: i32 = 4;
    let mul_k = move |x: i32| -> i32 { x * k };
    k = 99;
    let _ = k;
    println!("checksum={}", mul_k(6));
}
