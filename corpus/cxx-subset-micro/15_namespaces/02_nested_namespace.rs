mod a {
    pub mod b {
        pub fn mul(x: i32, y: i32) -> i32 { x * y }
    }
}

fn main() {
    println!("checksum={}", a::b::mul(6, 9));
}
