struct S { a: i32, b: i32 }
fn main() {
    let mut s: S;
    s.a = 1;
    println!("{}", s.a + s.b);
}
