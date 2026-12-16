#[derive(PartialEq, Eq)]
struct Vec2 { x: i32, y: i32 }

fn main() {
    let a = Vec2 { x: 1, y: 2 };
    let b = Vec2 { x: 1, y: 2 };
    let c = Vec2 { x: 1, y: 3 };
    let s = (if a == b { 10 } else { 0 }) + (if a == c { 1 } else { 0 });
    println!("checksum={}", s);
}
