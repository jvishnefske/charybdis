fn max_val<T: PartialOrd>(a: T, b: T) -> T {
    if a > b { a } else { b }
}

fn main() {
    let m1: i32 = max_val::<i32>(12, 25);
    let m2: i64 = max_val::<i64>(100, 40);
    println!("checksum={}", (m1 as i64) + m2);
}
