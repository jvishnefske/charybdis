fn swap_vals(a: &mut i32, b: &mut i32) {
    let t = *a;
    *a = *b;
    *b = t;
}

fn main() {
    let mut x: i32 = 11;
    let mut y: i32 = 29;
    swap_vals(&mut x, &mut y);
    println!("checksum={}", x * 10 + y);
}
