fn main() {
    let v: Vec<i32> = vec![5, 10, 15];
    let mut s: i32 = 0;
    for x in v.iter() {
        s += *x;
    }
    println!("checksum={}", s);
}
