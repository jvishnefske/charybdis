fn main() {
    let mut v: Vec<i32> = vec![1, 2, 3, 4];
    for x in v.iter_mut() {
        *x = *x * 3;
    }
    let mut s: i32 = 0;
    for x in v.iter() {
        s += *x;
    }
    println!("checksum={}", s);
}
