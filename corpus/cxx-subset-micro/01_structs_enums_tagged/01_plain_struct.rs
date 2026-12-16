struct Point {
    x: i32,
    y: i32,
}

struct Rect {
    tl: Point,
    br: Point,
}

fn area(r: &Rect) -> i32 {
    let w: i32 = r.br.x - r.tl.x;
    let h: i32 = r.br.y - r.tl.y;
    w * h
}

fn main() {
    let r = Rect {
        tl: Point { x: 2, y: 3 },
        br: Point { x: 12, y: 18 },
    };
    println!("checksum={}", area(&r));
}
