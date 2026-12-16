struct Counter { n: i32 }

impl Counter {
    fn doubled(&self) -> i32 { self.n * 2 }
}

fn main() {
    let c = Counter { n: 21 };
    println!("checksum={}", c.doubled());
}
