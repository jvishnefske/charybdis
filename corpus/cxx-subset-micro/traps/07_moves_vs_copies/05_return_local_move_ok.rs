fn make_v() -> Vec<i32> {
    let v: Vec<i32> = vec![4, 5, 6];
    v
}
fn main() {
    let r: Vec<i32> = make_v();
    println!("{}", r.len());
}
