const N: usize = 5;

fn main() {
    let a: [i32; N] = [1, 2, 3, 4, 5];
    let mut s: i32 = 0;
    for i in 0..N {
        s += a[i];
    }
    println!("checksum={}", s);
}
