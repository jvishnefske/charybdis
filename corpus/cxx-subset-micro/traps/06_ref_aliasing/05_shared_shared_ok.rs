fn sum2(a: &i32, b: &i32) -> i32 { *a + *b }
fn main() {
    let x: i32 = 15;
    println!("{}", sum2(&x, &x));
}
