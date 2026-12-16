struct Pair<T> { a: T, b: T }

fn main() {
    let p = Pair::<i32> { a: 7, b: 8 };
    let q = Pair::<i64> { a: 100, b: 200 };
    println!("checksum={}", ((p.a + p.b) as i64) + q.a + q.b);
}
