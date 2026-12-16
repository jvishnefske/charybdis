use std::ops::Add;

#[derive(Clone, Copy)]
struct Vec2 { x: i32, y: i32 }

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        Vec2 { x: self.x + o.x, y: self.y + o.y }
    }
}

fn main() {
    let r = Vec2 { x: 3, y: 4 } + Vec2 { x: 5, y: 6 };
    println!("checksum={}", r.x * 100 + r.y);
}
