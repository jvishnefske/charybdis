fn main() {
    let a: Vec<i32> = vec![1, 2, 3];
    let b: Vec<i32> = a;
    println!("{}", a.len() + b.len());
}
