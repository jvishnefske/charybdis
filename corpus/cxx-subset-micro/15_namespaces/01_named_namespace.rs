mod math {
    pub fn add(a: i32, b: i32) -> i32 { a + b }
}

fn main() {
    println!("checksum={}", math::add(18, 24));
}
