fn swap2(a: &mut i32, b: &mut i32) { let t = *a; *a = *b; *b = t; }
fn main() {
    let mut x: i32 = 10;
    let mut y: i32 = 20;
    swap2(&mut x, &mut y);
    println!("{}", x * 100 + y);
}
