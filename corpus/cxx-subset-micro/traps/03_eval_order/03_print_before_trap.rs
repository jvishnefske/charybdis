fn log1() -> i32 { println!("first"); 1 }
fn boom() -> i32 { panic!("boom"); }
fn add2(a: i32, b: i32) -> i32 { a + b }
fn main() {
    println!("{}", add2(log1(), boom()));
}
