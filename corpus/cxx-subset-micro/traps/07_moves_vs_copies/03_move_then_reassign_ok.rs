fn main() {
    let mut a: Vec<i32> = vec![1, 2, 3];
    let b: Vec<i32> = a;
    a = vec![9];
    println!("{}", a.len() + b.len());
}
