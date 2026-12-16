fn add_both(a: &mut i32, b: &mut i32) { *a += 5; *b += 7; }
fn main() {
    let mut x: i32 = 10;
    add_both(&mut x, &mut x);
    println!("{}", x);
}
