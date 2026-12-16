#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
enum Color {
    Red = 0,
    Green = 1,
    Blue = 2,
}

fn weight(c: Color) -> i32 {
    match c {
        Color::Red => 10,
        Color::Green => 20,
        Color::Blue => 30,
    }
}

fn main() {
    let s = weight(Color::Red) + weight(Color::Green) + weight(Color::Blue);
    println!("checksum={}", s);
}
