struct Counter { n: i32 }

impl Counter {
    fn add(&mut self, d: i32) { self.n += d; }
}

fn main() {
    let mut c = Counter { n: 5 };
    c.add(10);
    c.add(7);
    println!("checksum={}", c.n);
}
