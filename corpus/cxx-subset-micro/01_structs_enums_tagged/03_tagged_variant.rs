struct Circle { r: i32 }
struct BoxShape { w: i32, h: i32 }

enum Shape {
    Circle(Circle),
    Box(BoxShape),
}

fn score(s: &Shape) -> i32 {
    match s {
        Shape::Circle(c) => c.r * c.r * 3,
        Shape::Box(b) => b.w * b.h,
    }
}

fn main() {
    let a = Shape::Circle(Circle { r: 5 });
    let b = Shape::Box(BoxShape { w: 4, h: 7 });
    println!("checksum={}", score(&a) + score(&b));
}
