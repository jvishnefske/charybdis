mod ops {
    pub fn sub(a: i32, b: i32) -> i32 { a - b }
}

use ops::*;

fn main() {
    println!("checksum={}", sub(50, 8));
}
