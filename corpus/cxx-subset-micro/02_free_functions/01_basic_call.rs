fn mul_add(a: i32, b: i32, c: i32) -> i32 {
    a * b + c
}

fn main() {
    println!("checksum={}", mul_add(6, 7, 11));
}
