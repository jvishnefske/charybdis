mod util {
    pub fn inc(x: i32) -> i32 { x + 1 }
}

use util::inc;

fn main() {
    println!("checksum={}", inc(41));
}
