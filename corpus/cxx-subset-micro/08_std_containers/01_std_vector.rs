fn main() {
    let mut v: Vec<i32> = vec![1, 2, 3];
    v.push(4);
    v.push(5);
    let mut s: i32 = 0;
    for i in 0..v.len() {
        s += v[i];
    }
    println!("checksum={}", s);
}
