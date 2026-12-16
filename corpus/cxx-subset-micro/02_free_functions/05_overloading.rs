fn mix_1(x: i32) -> i32 { x + 10 }
fn mix_2(x: i32, y: i32) -> i32 { x * y }

fn main() {
    println!("checksum={}", mix_1(5) + mix_2(3, 4));
}
