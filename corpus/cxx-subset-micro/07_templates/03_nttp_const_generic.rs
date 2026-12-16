fn sum_arr<const N: usize>(a: &[i32; N]) -> i32 {
    let mut s: i32 = 0;
    let mut i: usize = 0;
    while i < N {
        s += a[i];
        i += 1;
    }
    s
}

fn main() {
    let a: [i32; 3] = [1, 2, 3];
    let b: [i32; 5] = [10, 20, 30, 40, 50];
    println!("checksum={}", sum_arr(&a) + sum_arr(&b));
}
