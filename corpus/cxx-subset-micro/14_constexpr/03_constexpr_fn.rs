const fn sq(x: i32) -> i32 { x * x }

fn main() {
    const V: i32 = sq(9);
    println!("checksum={}", V + sq(4));
}
