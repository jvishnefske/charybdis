fn safe_div(a: i32, b: i32) -> Option<i32> {
    if b == 0 { None } else { Some(a / b) }
}

fn main() {
    let x = safe_div(42, 6);
    let y = safe_div(42, 0);
    println!("checksum={}", x.unwrap_or(0) + y.unwrap_or(99));
}
