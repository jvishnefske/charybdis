fn read_or_zero(p: Option<&i32>) -> i32 {
    match p {
        None => 0,
        Some(v) => *v,
    }
}

fn main() {
    let v: i32 = 77;
    println!("checksum={}", read_or_zero(Some(&v)) + read_or_zero(None));
}
