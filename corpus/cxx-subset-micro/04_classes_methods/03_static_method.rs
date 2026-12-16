struct Seed { v: i32 }

impl Seed {
    fn make(x: i32) -> Seed { Seed { v: x + 1 } }
}

fn main() {
    let s = Seed::make(99);
    println!("checksum={}", s.v);
}
