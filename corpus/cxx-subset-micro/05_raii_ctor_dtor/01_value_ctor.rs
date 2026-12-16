struct Acc { v: i32 }

impl Acc {
    fn new(x: i32) -> Acc { Acc { v: x * 2 } }
}

fn main() {
    let a = Acc::new(19);
    println!("checksum={}", a.v);
}
