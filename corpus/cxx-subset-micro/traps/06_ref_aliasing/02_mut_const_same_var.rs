fn add_from(dst: &mut i32, src: &i32) { *dst += *src; *dst += *src; }
fn main() {
    let mut x: i32 = 10;
    add_from(&mut x, &x);
    println!("{}", x);
}
