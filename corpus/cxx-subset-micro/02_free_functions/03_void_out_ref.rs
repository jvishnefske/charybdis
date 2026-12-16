fn accumulate(acc: &mut i32, x: i32) {
    *acc = *acc + x * 2;
}

fn main() {
    let mut total: i32 = 5;
    accumulate(&mut total, 10);
    accumulate(&mut total, 7);
    println!("checksum={}", total);
}
