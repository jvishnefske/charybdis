fn swap2(a: &mut i32, b: &mut i32) { let t = *a; *a = *b; *b = t; }
fn main() {
    let mut v: Vec<i32> = vec![10, 20, 30];
    swap2(&mut v[0], &mut v[2]);
    println!("{}", v[0] * 100 + v[2]);
}
