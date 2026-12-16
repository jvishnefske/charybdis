const fn fact(n: i32) -> i32 {
    let mut r: i32 = 1;
    let mut i: i32 = 2;
    while i <= n {
        r *= i;
        i += 1;
    }
    r
}

const F6: i32 = fact(6);

fn main() {
    println!("checksum={}", F6);
}
