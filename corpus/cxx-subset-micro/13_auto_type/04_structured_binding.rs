struct Pair { a: i32, b: i32 }

fn main() {
    let p = Pair { a: 9, b: 14 };
    let Pair { a: x, b: y } = p;
    println!("checksum={}", x + y);
}
