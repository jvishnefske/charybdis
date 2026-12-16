fn pick_max<'a>(a: &'a i32, b: &'a i32) -> &'a i32 {
    if *a > *b { a } else { b }
}

fn main() {
    let x: i32 = 14;
    let y: i32 = 27;
    println!("checksum={}", *pick_max(&x, &y));
}
