struct Pair { a: i32, b: i32 }

fn dot(p: &Pair, q: &Pair) -> i32 {
    p.a * q.a + p.b * q.b
}

fn main() {
    let p = Pair { a: 3, b: 4 };
    let q = Pair { a: 5, b: 6 };
    println!("checksum={}", dot(&p, &q));
}
