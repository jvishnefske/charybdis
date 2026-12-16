mod secret {
    pub struct Secret { x: i32 }
    impl Secret {
        pub fn new(x: i32) -> Secret { Secret { x } }
        pub fn get(&self) -> i32 { self.x }
    }
}

fn main() {
    let s = secret::Secret::new(33);
    println!("checksum={}", s.get());
}
