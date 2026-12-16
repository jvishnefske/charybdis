fn scale(x: i32, factor: i32, bias: i32) -> i32 {
    x * factor + bias
}

fn main() {
    let r = scale(4, 3, 1) + scale(4, 5, 1) + scale(4, 5, 2);
    println!("checksum={}", r);
}
