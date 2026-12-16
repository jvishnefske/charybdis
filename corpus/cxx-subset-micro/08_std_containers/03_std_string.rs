fn main() {
    let mut s = String::from("hello");
    s.push_str("_rust");
    let mut sum: i32 = 0;
    for b in s.as_bytes() {
        sum += *b as i32;
    }
    println!("checksum={}", sum);
}
