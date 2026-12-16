trait Shape {
    fn area(&self) -> i32;
}

struct Square { s: i32 }

impl Shape for Square {
    fn area(&self) -> i32 { self.s * self.s }
}

fn main() {
    let p: Box<dyn Shape> = Box::new(Square { s: 6 });
    println!("checksum={}", p.area());
}
